//! Held-out benchmark scoring (docs/SCHEMAS.md "M4 additions", docs/
//! M4-DESIGN.md §6 as amended by R2, R3, R4, R7, R9, R10).
//!
//! The corpus's OWN scorer (`cando2` + one runner per case) judges each
//! vector; this module only builds it and runs it, confined:
//!
//! - **Verify what you use (R9).** The locked `heldout/` files are copied into
//!   a fresh snapshot under `<suite>/.bench/snapshot/` and every copy is
//!   re-hashed against `corpus.lock` before anything is built from it.
//! - **Frozen, offline scorer build (R7).** `cargo build --frozen` against the
//!   vendored dependency sources (`<suite>/.scorer-vendor`, checksum-verified
//!   by cargo against the committed `heldout/Cargo.lock`), with an empty
//!   harness-owned `CARGO_HOME`, in a confinement of its own (network denied),
//!   and every process it left ended before what it built is used.
//! - **Confined vector runs (R2).** Each case side gets a fresh run root in
//!   the SYSTEM temp dir holding only copies of the vectors and the one dylib;
//!   the runner runs under the score profile: it may `exec` only itself (cando's
//!   procspawn re-executes itself per vector), read nothing under the home
//!   directory or the suite except its own binary, and write only a fresh
//!   per-run `TMPDIR`, where its report is written. A report is accepted only
//!   after a NORMAL exit (0 = pass, 1 = vector failure) and parsed as a closed
//!   enum with a size cap.
//! - **The platform's C (R4).** The C baseline is `cc -shared -fPIC -O0
//!   -ffp-contract=off` (O0 = CMake's default for an empty build type; no FMA
//!   contraction, as on the reference Linux build).
//!
//! Result strings (closed): `pass`, `skip` (`has_ub`), `timeout` (twice),
//! `fail:<cando ResultType>`, `fail:runner-exit-<code>` / `fail:runner-killed`.
//!
//! **Sanitized C pass (docs/ORACLE-HARDENING.md §A, §A.R authoritative).**
//! A vector the plain C passed but the Rust or candidate did not is re-run
//! against the C built with `-fsanitize=address`, by the corpus's own runner
//! built a second time with the ASan runtime as a LINK dependency (so it is
//! resident before `dlopen`, with no `DYLD_*` variable — SIP's `sandbox-exec`
//! would purge one). cando captures each vector's child stderr into its
//! report; an allow-listed ASan report there excuses the vector as
//! `unmarked-ub`. Results: `clean` | `ub:<kind>` | `sanitizer:<kind>` |
//! `fail:<cando ResultType>` | `timeout` | the infra strings above.

use crate::confine::{self, Collected};
use crate::exec::Runner;
use crate::held::{self, Fence, What};
use crate::sandbox::{self, HostDirs, ProfileSpec, RunSpec};
use harness_core::bench::{is_infra_result, CorpusLock, Suite, SuiteCase, HELDOUT_DIR};
use harness_core::error::Error;
use harness_core::hash;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Wall-clock limit of the scorer build.
const BUILD_TIMEOUT: Duration = Duration::from_secs(1800);
/// Wall-clock limit of one vector run (retried once on expiry).
const VECTOR_TIMEOUT: Duration = Duration::from_secs(30);
/// Largest runner report accepted.
const MAX_REPORT_BYTES: u64 = 1 << 20;
/// The closed set of cando `result` strings.
const RESULT_TYPES: [&str; 9] = [
    "Pass",
    "Skip",
    "VectorComparisonFailed",
    "Panic",
    "SegmentationFault",
    "Timeout",
    "NoCompare",
    "UnknownFailure",
    "Benchmark",
];
/// Every C compile the scorer runs for the baseline.
const BASELINE_CFLAGS: [&str; 4] = ["-shared", "-fPIC", "-O0", "-ffp-contract=off"];
/// The sanitized C baseline (R-A2: ASan, never UBSan — UBSan fires on
/// intentional two's-complement idioms the Rust must reproduce). Tried with
/// [`BOUNDS_SAFETY_CFLAG`] first, then without (R-A13).
const SANITIZED_CFLAGS: [&str; 6] = [
    "-shared",
    "-fPIC",
    "-O0",
    "-ffp-contract=off",
    "-fsanitize=address",
    "-g",
];
/// Apple clang's bounds-carrying local pointers (§A.2): traps on an access
/// out of the bounds a pointer was derived from — inside memory the runner
/// owns, where ASan sees nothing. Unannotated code doing arithmetic on
/// parameter/member pointers does not compile with it (then: ASan only).
const BOUNDS_SAFETY_CFLAG: &str = "-fbounds-safety";
/// The signal a `-fbounds-safety` check raises on macOS arm64 (`brk`).
const SIGTRAP: i64 = 5;
/// The ASan runtime the sanitized runner links (macOS).
const ASAN_RUNTIME: &str = "libclang_rt.asan_osx_dynamic.dylib";
/// Harness-set, never inherited (R-A9): no `log_path` (reports stay on the
/// captured stream); `symbolize=0` (the score profile denies exec of `atos`).
const ASAN_OPTIONS: &str =
    "detect_leaks=0:abort_on_error=1:halt_on_error=1:symbolize=0:print_summary=1";
/// ASan report kinds that excuse a vector (R-A2): memory-access errors.
const EXCUSED_ASAN_KINDS: [&str; 9] = [
    "stack-buffer-overflow",
    "stack-buffer-underflow",
    "heap-buffer-overflow",
    "global-buffer-overflow",
    "dynamic-stack-buffer-overflow",
    "heap-use-after-free",
    "stack-use-after-return",
    "stack-use-after-scope",
    "use-after-poison",
];
/// Longest sanitizer kind recorded.
const MAX_KIND_BYTES: usize = 48;

static RUN_COUNTER: AtomicUsize = AtomicUsize::new(0);
/// Seconds after the epoch of the mtime every snapshot file gets (1970-01-02).
const PINNED_MTIME_SECS: u64 = 86_400;

/// The C side of a case: sources and include dirs (canonical paths).
#[derive(Debug, Clone)]
pub struct CSide {
    /// The case's `.c` files.
    pub sources: Vec<PathBuf>,
    /// `-I` dirs, in order.
    pub include_dirs: Vec<PathBuf>,
}

/// One vector's results (`None` = that side was not scored).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VectorRun {
    /// Vector file name.
    pub name: String,
    /// C baseline result.
    pub c: String,
    /// Verified-Rust result.
    pub rust: Option<String>,
    /// Unverified-candidate result.
    pub candidate: Option<String>,
    /// Sanitized-C result (module docs), when the vector needed one.
    pub c_sanitized: Option<String>,
}

/// A case's runs: per vector, plus which sanitized C build ran (`None` =
/// the pass did not run for this case).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseRuns {
    /// Per vector, by name.
    pub vectors: Vec<VectorRun>,
    /// `asan+bounds-safety` | `asan` | `none` (docs/ORACLE-HARDENING.md §A.2).
    pub sanitized_build: Option<String>,
}

/// The sanitized pass of this scorer (R-A10: the reason is a closed set).
#[derive(Debug)]
enum Sanitized {
    /// Runners linked with the ASan runtime.
    Ready(Built),
    /// Not available here.
    Skipped(&'static str),
}

/// A built scorer: runner binaries plus the verified snapshot they came from.
#[derive(Debug)]
pub struct Scorer {
    /// Held for the scorer's lifetime: one scoring run per suite at a time
    /// (runs share and recreate the verified snapshot).
    _lock: BenchLock,
    suite_dir: PathBuf,
    snapshot: PathBuf,
    built: Built,
    host: Option<HostDirs>,
    tools: Runner,
    environment: Vec<String>,
    sanitized: Sanitized,
}

impl Scorer {
    /// Snapshot + verify the held-out material, then build every case runner
    /// (incremental after the first build).
    pub fn prepare(suite_dir: &Path, suite: &Suite, lock: &CorpusLock) -> Result<Scorer, Error> {
        let suite_dir = suite_dir
            .canonicalize()
            .map_err(|e| Error::io(suite_dir, e))?;
        lock.require_verified(&suite_dir, suite)?;
        let bench = suite_dir.join(".bench");
        let snapshot = bench.join("snapshot");
        // One target dir per corpus.lock: a changed lock can never reuse
        // runners built from other bytes (see the pinned mtimes below).
        let lock_digest = hash::file_hash(&suite_dir.join("corpus.lock"))?;
        let lock_key = lock_digest.trim_start_matches("blake3:");
        let target_dir = bench.join(format!("scorer-target-{}", &lock_key[..12]));
        let asan_dir = bench.join(format!("scorer-target-{}-asan", &lock_key[..12]));
        let cargo_home = bench.join("cargo-home");
        held::marks_lie_outside(
            What::ScorerBuild,
            &[&snapshot, &cargo_home, &target_dir, &asan_dir],
        )?;
        std::fs::create_dir_all(&bench).map_err(|e| Error::io(&bench, e))?;
        let bench_lock = BenchLock::acquire(&bench.join("LOCK"))?;
        crate::clear::remove(&snapshot)?;
        let prefix = format!("{HELDOUT_DIR}/");
        for f in lock.files.iter().filter(|f| f.path.starts_with(&prefix)) {
            let src = suite_dir.join(&f.path);
            let dst = snapshot.join(&f.path);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
            }
            std::fs::copy(&src, &dst).map_err(|e| Error::io(&src, e))?;
            // Pinned mtime: cargo's freshness check for path dependencies is
            // mtime-based, so a fresh snapshot would otherwise rebuild every
            // runner. Safe because the target dir is keyed by the lock hash:
            // within one key the bytes are fixed (verified just below).
            std::fs::File::options()
                .write(true)
                .open(&dst)
                .and_then(|f| {
                    f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(PINNED_MTIME_SECS))
                })
                .map_err(|e| Error::io(&dst, e))?;
            // Verify the COPY: what gets built is exactly what is locked.
            if hash::file_hash(&dst)? != f.hash {
                return Err(Error::Invariant(format!(
                    "snapshot copy of {} does not match corpus.lock",
                    f.path
                )));
            }
        }
        let vendor_raw = suite_dir.join(".scorer-vendor");
        let vendor = vendor_raw.canonicalize().map_err(|_| {
            Error::Invariant(format!(
                "scorer dependencies are not vendored at {} — run the one-time `cargo vendor` \
                 step (targets/tractor/README.md)",
                vendor_raw.display()
            ))
        })?;
        // Both looked at before anything is started.
        for dir in [&target_dir, &asan_dir] {
            is_a_folder(dir)?;
        }
        a_folder(&target_dir)?;
        let host = match crate::sandbox_mode() {
            "sandbox-exec" => Some(HostDirs::from_env()?),
            _ => None,
        };
        let snapshot_root = snapshot.join(HELDOUT_DIR);
        let build = |argv: &[String], target_dir: &Path| {
            build_scorer(argv, target_dir, &cargo_home, &suite_dir, host.as_ref())
        };
        let vendor_str = crate::path_str(&vendor)?;
        build(
            &scorer_build_argv(&snapshot_root, &target_dir, vendor_str)?,
            &target_dir,
        )?;
        // The profile is rendered per case (its run root is the write dir).
        let tools =
            Runner::targetless(&suite_dir, &["cc", "rustc"], Duration::from_secs(120), None)?;
        let mut environment = environment(&tools)?;
        let sanitized = match asan_runtime(&tools, &suite_dir, host.as_ref())? {
            None if !cfg!(target_os = "macos") => Sanitized::Skipped("unsupported-platform"),
            None => Sanitized::Skipped("runtime-not-found"),
            Some(runtime) => match host_triple(&tools) {
                None => Sanitized::Skipped("unsupported-platform"),
                Some(triple) => {
                    a_folder(&asan_dir)?;
                    // Checked by `asan_runtime`: `[A-Za-z0-9._/+-]` only, so the
                    // path cannot break out of the TOML string (R-A6).
                    let runtime_str = crate::path_str(&runtime)?;
                    let runtime_dir = crate::path_str(runtime.parent().unwrap_or(&runtime))?;
                    // `--target` scopes the flags to TARGET artifacts: build
                    // scripts and proc-macros are not linked with the runtime.
                    let mut argv = scorer_build_argv(&snapshot_root, &asan_dir, vendor_str)?;
                    argv.extend([
                        "--target".into(),
                        triple.clone(),
                        "--config".into(),
                        format!(
                            "target.{triple}.rustflags=[\"-C\", \"link-arg={runtime_str}\", \
                         \"-C\", \"link-arg=-Wl,-rpath,{runtime_dir}\"]"
                        ),
                    ]);
                    build(&argv, &asan_dir)?;
                    Sanitized::Ready(Built {
                        runners: asan_dir.join(&triple).join("release"),
                        folder: asan_dir,
                    })
                }
            },
        };
        environment.push(match &sanitized {
            Sanitized::Ready(_) => "sanitized-pass: asan+bounds-safety".to_string(),
            Sanitized::Skipped(reason) => format!("sanitized-pass: skipped ({reason})"),
        });
        Ok(Scorer {
            _lock: bench_lock,
            suite_dir,
            snapshot: snapshot_root,
            built: Built {
                runners: target_dir.join("release"),
                folder: target_dir,
            },
            host,
            tools,
            environment,
            sanitized,
        })
    }

    /// The environment fingerprint scores are bound to (R10).
    pub fn environment(&self) -> &[String] {
        &self.environment
    }

    /// Score one case: the C baseline always; the verified Rust staticlib and
    /// an unverified candidate staticlib when given. Vectors are the regular
    /// `*.json` files of the case's SNAPSHOT `test_vectors/`, by name.
    pub fn score_case(
        &self,
        case: &SuiteCase,
        c: &CSide,
        rust: Option<&Path>,
        candidate: Option<&Path>,
    ) -> Result<CaseRuns, Error> {
        let vectors_dir = self.snapshot.join(&case.path).join("test_vectors");
        if !vectors_dir.is_dir() {
            // No scorable vector upstream (e.g. only a `.bak` file): nothing
            // was vendored, and the case is `unscorable`, not an error.
            return Ok(CaseRuns {
                vectors: Vec::new(),
                sanitized_build: None,
            });
        }
        let mut names: Vec<String> = std::fs::read_dir(&vectors_dir)
            .map_err(|e| Error::io(&vectors_dir, e))?
            .filter_map(|e| e.ok())
            .filter(|e| {
                std::fs::symlink_metadata(e.path())
                    .map(|m| m.file_type().is_file())
                    .unwrap_or(false)
            })
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .filter(|n| n.ends_with(".json"))
            .collect();
        names.sort();
        let runner = self.built.runner(&case.runner)?;

        let c_results = self
            .side(case, &runner, &vectors_dir, &names, Side::C(c))?
            .0;
        let rust_results = match rust {
            Some(lib) => Some(
                self.side(case, &runner, &vectors_dir, &names, Side::Rust(lib))?
                    .0,
            ),
            None => None,
        };
        let cand_results = match candidate {
            Some(lib) => Some(
                self.side(case, &runner, &vectors_dir, &names, Side::Rust(lib))?
                    .0,
            ),
            None => None,
        };
        // R-A1: only a vector the plain C passed and a Rust side did not (on
        // a real outcome) can change a class, so only it is re-run.
        let needs: Vec<usize> = (0..names.len())
            .filter(|&i| {
                c_results[i] == "pass"
                    && [&rust_results, &cand_results].iter().any(|side| {
                        side.as_ref()
                            .is_some_and(|r| r[i] != "pass" && !is_infra_result(&r[i]))
                    })
            })
            .collect();
        let mut sanitized: Vec<Option<String>> = vec![None; names.len()];
        let mut sanitized_build = None;
        if let (Sanitized::Ready(built), false) = (&self.sanitized, needs.is_empty()) {
            let asan_runner = built.runner(&case.runner)?;
            let subset: Vec<String> = needs.iter().map(|&i| names[i].clone()).collect();
            let (results, build) = self.side(
                case,
                &asan_runner,
                &vectors_dir,
                &subset,
                Side::CSanitized(c),
            )?;
            for (&i, result) in needs.iter().zip(results) {
                sanitized[i] = Some(result);
            }
            sanitized_build = Some(build.to_string());
        }
        let vectors = names
            .iter()
            .enumerate()
            .map(|(i, name)| VectorRun {
                name: name.clone(),
                c: c_results[i].clone(),
                rust: rust_results.as_ref().map(|r| r[i].clone()),
                candidate: cand_results.as_ref().map(|r| r[i].clone()),
                c_sanitized: sanitized[i].take(),
            })
            .collect();
        Ok(CaseRuns {
            vectors,
            sanitized_build,
        })
    }

    /// Build one side's dylib into a fresh run root and run every vector.
    /// Also returns which build ran: `plain` for the C and Rust sides; for
    /// the sanitized C `asan+bounds-safety`, `asan`, or `none`.
    fn side(
        &self,
        case: &SuiteCase,
        runner: &Path,
        vectors_dir: &Path,
        names: &[String],
        side: Side<'_>,
    ) -> Result<(Vec<String>, &'static str), Error> {
        let run = RunRoot::create(case.name())?;
        let root = run.case_root();
        let (lib_dir, rust_flag) = match side {
            Side::C(_) | Side::CSanitized(_) => (root.join("build-ninja"), false),
            Side::Rust(_) => (root.join("translated_rust/target/release"), true),
        };
        let sanitized = matches!(side, Side::CSanitized(_));
        std::fs::create_dir_all(&lib_dir).map_err(|e| Error::io(&lib_dir, e))?;
        let tv = root.join("test_vectors");
        std::fs::create_dir_all(&tv).map_err(|e| Error::io(&tv, e))?;
        for name in names {
            let dst = tv.join(name);
            std::fs::copy(vectors_dir.join(name), &dst).map_err(|e| Error::io(&dst, e))?;
        }
        let dylib = lib_dir.join(format!("lib{}.dylib", case.library));
        let argv_with = |extra: &[&str]| -> Result<Vec<String>, Error> {
            let mut argv: Vec<String> = vec!["cc".into()];
            match side {
                Side::C(c) | Side::CSanitized(c) => {
                    let flags: &[&str] = if sanitized {
                        &SANITIZED_CFLAGS
                    } else {
                        &BASELINE_CFLAGS
                    };
                    argv.extend(flags.iter().chain(extra).map(|s| (*s).to_string()));
                    for dir in &c.include_dirs {
                        argv.push(format!("-I{}", crate::path_str(dir)?));
                    }
                    for src in &c.sources {
                        argv.push(crate::path_str(src)?.to_string());
                    }
                }
                Side::Rust(lib) => {
                    argv.push("-shared".into());
                    argv.push(format!("-Wl,-force_load,{}", crate::path_str(lib)?));
                }
            }
            argv.push("-lm".into());
            argv.push("-o".into());
            argv.push(crate::path_str(&dylib)?.to_string());
            Ok(argv)
        };
        let profile = match &self.host {
            Some(host) => Some(sandbox::render_profile(&ProfileSpec {
                host,
                target_root: &self.suite_dir,
                write_dirs: std::slice::from_ref(&lib_dir),
                write_files: &[],
            })?),
            None => None,
        };
        // R-A13: the sanitized C with bounds-safety when it compiles, else
        // ASan alone; `bounds` says which (only then can a SIGTRAP be a
        // bounds check).
        let mut bounds = false;
        let mut built = Err(());
        if sanitized {
            built = self
                .tools
                .tool_with_env(&argv_with(&[BOUNDS_SAFETY_CFLAG])?, profile.as_deref(), &[])
                .map(drop)
                .map_err(drop);
            bounds = built.is_ok();
        }
        if built.is_err() {
            built = self
                .tools
                .tool_with_env(&argv_with(&[])?, profile.as_deref(), &[])
                .map(drop)
                .map_err(drop);
        }
        if built.is_err() {
            // A side that does not even link is a failure of every vector,
            // not a harness error (e.g. a candidate lacking a symbol).
            return Ok((
                names
                    .iter()
                    .map(|_| "fail:dylib-build".to_string())
                    .collect(),
                "none",
            ));
        }
        let build = match (sanitized, bounds) {
            (false, _) => "plain",
            (true, true) => "asan+bounds-safety",
            (true, false) => "asan",
        };
        let mut out = Vec::with_capacity(names.len());
        for name in names {
            let vector = tv.join(name);
            let mode = if sanitized {
                Report::Sanitized { bounds }
            } else {
                Report::Plain
            };
            let mut result = self.run_vector(runner, &root, &vector, rust_flag, mode)?;
            if result == "timeout" {
                result = self.run_vector(runner, &root, &vector, rust_flag, mode)?;
            }
            out.push(result);
        }
        Ok((out, build))
    }

    /// One confined runner invocation for one vector.
    fn run_vector(
        &self,
        runner: &Path,
        root: &Path,
        vector: &Path,
        rust: bool,
        mode: Report,
    ) -> Result<String, Error> {
        let tmp = RunRoot::create("tmp")?;
        let report = tmp.path().join("report.json");
        let mut args: Vec<String> = vec![
            "--log-level".into(),
            "none".into(),
            "--test-root-dir".into(),
            crate::path_str(root)?.into(),
            "--output".into(),
            crate::path_str(&report)?.into(),
            "-v".into(),
            crate::path_str(vector)?.into(),
        ];
        if rust {
            args.push("--rust".into());
        }
        args.push("lib".into());
        let profile = match &self.host {
            Some(host) => Some(sandbox::render_score_profile(&RunSpec {
                host,
                target_root: &self.suite_dir,
                bin: runner,
                read_files: &[],
                tmpdir: tmp.path(),
            })?),
            None => None,
        };
        let fence = match (profile, &self.host) {
            (Some(profile), Some(host)) => Some(Fence::new(profile, host, tmp.path())?),
            _ => None,
        };
        let exec = Runner {
            cwd: tmp.path().to_path_buf(),
            ..Runner::targetless(&self.suite_dir, &[], VECTOR_TIMEOUT, None)?
        };
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut env = vec![("TMPDIR", tmp.path().as_os_str())];
        if matches!(mode, Report::Sanitized { .. }) {
            env.push(("ASAN_OPTIONS", std::ffi::OsStr::new(ASAN_OPTIONS)));
        }
        let status = exec.built_status(runner, &arg_refs, fence.as_ref(), &env)?;
        Ok(match status {
            RunStatus::TimedOut => "timeout".into(),
            RunStatus::Killed => "fail:runner-killed".into(),
            RunStatus::Exited(code) if code == 0 || code == 1 => match mode {
                Report::Plain => parse_report(&report),
                Report::Sanitized { bounds } => parse_sanitized_report(&report, bounds),
            },
            RunStatus::Exited(code) => format!("fail:runner-exit-{code}"),
        })
    }
}

/// An exclusive `flock(2)` on `.bench/LOCK` (a permanent, harness-owned,
/// gitignored file), held on the open file description for the life of the
/// value: the kernel releases it when the holder exits or dies, so a
/// crashed run never leaves a stale lock (docs/CLI-HARDENING.md §1).
#[derive(Debug)]
struct BenchLock(#[allow(dead_code)] std::fs::File);

impl BenchLock {
    fn acquire(path: &Path) -> Result<BenchLock, Error> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|e| Error::io(path, e))?;
        match file.try_lock() {
            Ok(()) => Ok(BenchLock(file)),
            Err(std::fs::TryLockError::WouldBlock) => Err(Error::Invariant(format!(
                "another bench scoring run holds {} (runs share the verified snapshot); wait for \
                 it to finish",
                path.display()
            ))),
            Err(std::fs::TryLockError::Error(e)) => Err(Error::io(path, e)),
        }
    }
}

/// How a vector run's report is read.
#[derive(Debug, Clone, Copy)]
enum Report {
    Plain,
    /// The sanitized C; `bounds` = built with [`BOUNDS_SAFETY_CFLAG`].
    Sanitized {
        bounds: bool,
    },
}

enum Side<'a> {
    C(&'a CSide),
    /// The C built with [`SANITIZED_CFLAGS`], run by the ASan-linked runner.
    CSanitized(&'a CSide),
    Rust(&'a Path),
}

/// How a built binary's run ended (the scorer needs the exit CODE: cando
/// exits 1 when a vector fails, which is a normal outcome, not an error).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunStatus {
    /// Exited with this code.
    Exited(i32),
    /// Terminated by a signal (or no code).
    Killed,
    /// Wall-clock limit hit (process group killed).
    TimedOut,
}

/// Parse a cando report: a JSON object with exactly one entry whose value
/// has a `result` in the closed set.
fn parse_report(path: &Path) -> String {
    match read_report(path) {
        Ok((result, _)) => result_string(&result),
        Err(infra) => infra,
    }
}

/// A sanitized run's report (R-A3, R-A14): `clean` on a pass; on any failure
/// but a timeout, `ub:<kind>` when the child's captured stderr carries a
/// matching ASan ERROR/SUMMARY pair of an allow-listed kind (`sanitizer:
/// <kind>` for another kind); else, for a `bounds` build, `ub:bounds-safety-
/// trap` when cando's `UnknownFailure` wait status says SIGTRAP; else the
/// plain `fail:<ResultType>` — never excused.
fn parse_sanitized_report(path: &Path, bounds: bool) -> String {
    let (result, entry) = match read_report(path) {
        Ok(parsed) => parsed,
        Err(infra) => return infra,
    };
    match result.as_str() {
        "Pass" => return "clean".into(),
        "Skip" | "Timeout" => return result_string(&result),
        _ => {}
    }
    let stderr = entry
        .get("output")
        .and_then(|o| o.get("stderr"))
        .and_then(|e| e.as_str())
        .unwrap_or("");
    match asan_kind(stderr) {
        Some(kind) if EXCUSED_ASAN_KINDS.contains(&kind.as_str()) => format!("ub:{kind}"),
        Some(kind) => format!("sanitizer:{kind}"),
        None if bounds && result == "UnknownFailure" && trapped(&entry) => {
            "ub:bounds-safety-trap".into()
        }
        None => result_string(&result),
    }
}

/// Whether cando's raw `wait_status` says the child was killed by SIGTRAP
/// (`WIFSIGNALED`: the low 7 bits are the signal; the 0x80 core bit aside).
fn trapped(entry: &serde_json::Value) -> bool {
    entry
        .get("wait_status")
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|status| status & 0x7f == SIGTRAP)
}

/// The report's single entry: its `result` (in the closed set) and the entry
/// itself; `Err` = the infra result string.
fn read_report(path: &Path) -> Result<(String, serde_json::Value), String> {
    // Read as every file a run left is: from its own folder, by no link.
    let bytes = match confine::collect(path, MAX_REPORT_BYTES) {
        Collected::Bytes(bytes) => bytes,
        Collected::Missing => return Err("fail:no-report".into()),
        Collected::Invalid => return Err("fail:bad-report".into()),
    };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_slice::<serde_json::Value>(&bytes)
    else {
        return Err("fail:bad-report".into());
    };
    if map.len() != 1 {
        return Err("fail:bad-report".into());
    }
    let Some(entry) = map.into_iter().next().map(|(_, v)| v) else {
        return Err("fail:bad-report".into());
    };
    let result = entry
        .get("result")
        .and_then(|r| r.as_str())
        .unwrap_or("")
        .to_string();
    if RESULT_TYPES.contains(&result.as_str()) {
        Ok((result, entry))
    } else {
        Err("fail:bad-report".into())
    }
}

/// The harness result string of a cando `result` in the closed set.
fn result_string(result: &str) -> String {
    match result {
        "Pass" => "pass".into(),
        "Skip" => "skip".into(),
        r => format!("fail:{r}"),
    }
}

/// The kind of an ASan report in `stderr`: a line `==<pid>==ERROR:
/// AddressSanitizer: <kind> …` AND a line `SUMMARY: AddressSanitizer:
/// <kind> …` naming the same kind. Kinds are `[a-z0-9-]`, at most
/// [`MAX_KIND_BYTES`]; a report whose two lines disagree or whose kind is
/// malformed reads `malformed-report` (recorded, never excused).
fn asan_kind(stderr: &str) -> Option<String> {
    let kind_of = |rest: &str| -> Option<String> {
        let kind = rest.split_whitespace().next()?;
        let ok = !kind.is_empty()
            && kind.len() <= MAX_KIND_BYTES
            && kind
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        Some(if ok { kind } else { "malformed-report" }.to_string())
    };
    let error = stderr.lines().find_map(|line| {
        let rest = line.strip_prefix("==")?;
        let (pid, rest) = rest.split_once("==")?;
        if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        kind_of(rest.strip_prefix("ERROR: AddressSanitizer: ")?)
    })?;
    let summary = stderr
        .lines()
        .find_map(|line| kind_of(line.strip_prefix("SUMMARY: AddressSanitizer: ")?));
    Some(if summary.as_deref() == Some(error.as_str()) {
        error
    } else {
        "malformed-report".to_string()
    })
}

/// One build of the scorer into `target_dir`: `argv`, in a run of its own
/// ([`Fence::for_scorer_build`]), for code of the crates the scorer is made of
/// runs in it. It may write three folders: `target_dir`, a cargo home made anew
/// for it, and a temporary folder of its own, which goes with it. When this
/// returns no process of it is alive, or it is an error that says that some may
/// be. (On a computer without a sandbox nothing confines it, and nothing tells
/// what it left.)
fn build_scorer(
    argv: &[String],
    target_dir: &Path,
    cargo_home: &Path,
    suite_dir: &Path,
    host: Option<&HostDirs>,
) -> Result<(), Error> {
    held::marks_lie_outside(What::ScorerBuild, &[cargo_home, target_dir])?;
    empty_cargo_home(cargo_home)?;
    let tmp = RunRoot::create("tmp")?;
    // cargo starts in the harness's work folder, never in the snapshot: the
    // manifest and every path are given absolute.
    let builder = Runner::targetless(suite_dir, &["cargo", "cc", "rustc"], BUILD_TIMEOUT, None)?;
    let env = [("CARGO_HOME", cargo_home.as_os_str())];
    match host {
        Some(host) => {
            let writes = [cargo_home.to_path_buf(), target_dir.to_path_buf()];
            let fence = scorer_build_fence(&writes, suite_dir, host, tmp.path())?;
            builder.tool_in_fence(argv, &fence, &env)
        }
        None => {
            let tmpdir = ("TMPDIR", tmp.path().as_os_str());
            builder.tool_with_env(argv, None, &[env[0], tmpdir])
        }
    }
    .map(drop)
}

/// The confinement of one build of the scorer: it may write the two folders
/// `kept`, and `tmp`, its own temporary one.
fn scorer_build_fence(
    kept: &[PathBuf; 2],
    suite_dir: &Path,
    host: &HostDirs,
    tmp: &Path,
) -> Result<Fence, Error> {
    let spec = ProfileSpec {
        host,
        target_root: suite_dir,
        write_dirs: kept,
        write_files: &[],
    };
    let profile = sandbox::render_scorer_build_profile(&spec, tmp)?;
    Fence::for_scorer_build(profile, host, tmp, kept)
}

/// Make the `CARGO_HOME` of the scorer's build, `cargo_home`, anew and empty: whatever an earlier build left in its place goes, by its name alone
/// when it is a link, for the crates of that build could write there. Cargo
/// keeps nothing in it that a next build needs. (It is not all that cargo reads:
/// it looks for a `.cargo/config.toml` from its working folder upward too, and
/// the harness's work folder lies under the home folder. So a wrapper that the
/// person's own `~/.cargo/config.toml` names is started in this build as in any
/// other; seen with a stand-in for that folder.)
fn empty_cargo_home(cargo_home: &Path) -> Result<(), Error> {
    crate::clear::remove(cargo_home)?;
    std::fs::create_dir(cargo_home).map_err(|e| Error::io(cargo_home, e))
}

/// Whether the folder `dir`, into which the scorer is built, is there. The
/// harness keeps it from one build to the next, and the crates of a build can
/// write there. A link in its place is not what the next build may write, but
/// what it points to may be (the cargo home; once also a shared temporary
/// folder): then the scorer would be built, and its runner looked up, there; and
/// elsewhere the build would fail with words that say nothing of a link. So what
/// is there and is no folder is an error, and is left for the person to see.
fn is_a_folder(dir: &Path) -> Result<bool, Error> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(meta) => Err(Error::Invariant(format!(
            "the benchmark's scorer is built into the folder {}, and {} is in its place, so \
             nothing was built: remove it, then run this again, and the scorer is built anew",
            dir.display(),
            match meta.file_type().is_symlink() {
                true => "a link",
                false => "something that is no folder",
            }
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::io(dir, e)),
    }
}

/// The folder `dir`, made when it is not there ([`is_a_folder`]).
fn a_folder(dir: &Path) -> Result<(), Error> {
    match is_a_folder(dir)? {
        true => Ok(()),
        false => std::fs::create_dir(dir).map_err(|e| Error::io(dir, e)),
    }
}

/// What one build of the scorer left.
#[derive(Debug)]
struct Built {
    /// The folder it was built into.
    folder: PathBuf,
    /// The folder in it that its runners lie in.
    runners: PathBuf,
}

impl Built {
    /// The runner `name`: a file among the runners, and nothing that a link in
    /// its place, or in that of a folder above it, leads to elsewhere.
    fn runner(&self, name: &str) -> Result<PathBuf, Error> {
        let runner = self.runners.join(name);
        let real = runner.canonicalize().map_err(|e| Error::io(&runner, e))?;
        match real.starts_with(&self.runners) {
            true => Ok(real),
            false => Err(Error::Invariant(format!(
                "the benchmark's scorer is built into the folder {folder}, and a link there leads \
                 from {} to {}, so that is not run: remove the folder {folder}, then run this \
                 again, and the scorer is built anew",
                runner.display(),
                real.display(),
                folder = self.folder.display()
            ))),
        }
    }
}

/// `cargo build` of the scorer workspace (frozen, offline, vendored) into
/// `target_dir`.
fn scorer_build_argv(
    snapshot_root: &Path,
    target_dir: &Path,
    vendor_str: &str,
) -> Result<Vec<String>, Error> {
    Ok(vec![
        "cargo".into(),
        "build".into(),
        "--release".into(),
        "--frozen".into(),
        "--workspace".into(),
        "--bins".into(),
        "--manifest-path".into(),
        crate::path_str(&snapshot_root.join("Cargo.toml"))?.into(),
        "--target-dir".into(),
        crate::path_str(target_dir)?.into(),
        "--config".into(),
        "source.crates-io.replace-with=\"vendored-sources\"".into(),
        "--config".into(),
        format!("source.vendored-sources.directory=\"{vendor_str}\""),
    ])
}

/// The ASan runtime dylib, when this toolchain has one that is safe to
/// splice into cargo config (R-A6): `cc -print-file-name` echoes the bare
/// name when it finds nothing, so the answer must be an absolute, existing,
/// canonical file outside the home dir and the suite, made of
/// `[A-Za-z0-9._/+-]` only. `None` = no usable runtime (macOS only).
fn asan_runtime(
    tools: &Runner,
    suite_dir: &Path,
    host: Option<&HostDirs>,
) -> Result<Option<PathBuf>, Error> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    let out = tools.tool_with_env(
        &["cc".into(), format!("-print-file-name={ASAN_RUNTIME}")],
        None,
        &[],
    )?;
    let printed = String::from_utf8_lossy(&out).trim().to_string();
    let path = PathBuf::from(&printed);
    if !path.is_absolute() {
        return Ok(None);
    }
    let Ok(canonical) = path.canonicalize() else {
        return Ok(None);
    };
    let home = match host {
        Some(h) => Some(h.home.clone()),
        None => std::env::var_os("HOME").map(PathBuf::from),
    };
    let safe = canonical.is_file()
        && canonical.to_str().is_some_and(|s| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._/+-".contains(&b))
        })
        && !canonical.starts_with(suite_dir)
        && !home.is_some_and(|h| canonical.starts_with(h));
    Ok(safe.then_some(canonical))
}

/// The host target triple (`rustc -vV`'s `host:` line), `[a-z0-9_-]` only;
/// `None` when rustc prints none usable (the pass is then skipped).
fn host_triple(tools: &Runner) -> Option<String> {
    let out = tools
        .tool_with_env(&["rustc".into(), "-vV".into()], None, &[])
        .ok()?;
    String::from_utf8_lossy(&out)
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(str::trim)
        .filter(|t| {
            !t.is_empty()
                && t.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        })
        .map(str::to_string)
}

/// The environment fingerprint (R10): toolchain, OS, arch, sandbox, flags.
fn environment(tools: &Runner) -> Result<Vec<String>, Error> {
    let first = |argv: &[&str]| -> Result<String, Error> {
        let argv: Vec<String> = argv.iter().map(|s| (*s).to_string()).collect();
        let out = tools.tool_with_env(&argv, None, &[])?;
        Ok(String::from_utf8_lossy(&out)
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string())
    };
    let os = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
        .ok()
        .and_then(|plist| {
            let key = plist.find("<key>ProductVersion</key>")?;
            let rest = &plist[key..];
            let start = rest.find("<string>")? + "<string>".len();
            let end = rest[start..].find("</string>")?;
            Some(format!("macOS {}", &rest[start..start + end]))
        })
        .unwrap_or_else(|| std::env::consts::OS.to_string());
    Ok(vec![
        first(&["rustc", "-V"])?,
        first(&["cc", "--version"])?,
        format!("os: {os} {}", std::env::consts::ARCH),
        format!("sandbox: {}", crate::sandbox_mode()),
        format!("baseline: cc {}", BASELINE_CFLAGS.join(" ")),
    ])
}

/// A fresh dir under the system temp dir, removed on drop. `case_root()` is
/// `<dir>/<case-name>`: cando derives a default library name from the
/// basename of `--test-root-dir`, so the root carries the case's name.
struct RunRoot {
    dir: PathBuf,
    name: String,
}

impl RunRoot {
    fn create(name: &str) -> Result<RunRoot, Error> {
        let base_raw = std::env::temp_dir();
        let base = base_raw
            .canonicalize()
            .map_err(|e| Error::io(&base_raw, e))?;
        // Registered for the signal's cleanup, as every run's temp folder is
        // (fix pass 3's check).
        let dir = crate::featuremap::make_live_dir(|| {
            for _ in 0..1000 {
                let dir = base.join(format!(
                    "ruharness-score-{}-{}",
                    std::process::id(),
                    RUN_COUNTER.fetch_add(1, Ordering::SeqCst)
                ));
                match std::fs::create_dir(&dir) {
                    Ok(()) => return Ok(dir),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(Error::io(&dir, e)),
                }
            }
            Err(Error::Invariant(
                "could not create a scoring run dir".into(),
            ))
        })?;
        Ok(RunRoot {
            dir,
            name: name.to_string(),
        })
    }
    fn path(&self) -> &Path {
        &self.dir
    }
    fn case_root(&self) -> PathBuf {
        self.dir.join(&self.name)
    }
}

impl Drop for RunRoot {
    fn drop(&mut self) {
        crate::featuremap::drop_live_dir(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scored program may put a link in the place of its temporary folder:
    /// a report behind it, though it has the very name, is not read.
    #[test]
    fn a_report_behind_a_link_is_no_report() {
        let tmp = crate::testutil::TempDir::new("bench-link");
        let (elsewhere, run) = (tmp.path().join("elsewhere"), tmp.path().join("run"));
        std::fs::create_dir(&elsewhere).expect("elsewhere");
        std::fs::write(
            elsewhere.join("report.json"),
            r#"{"v": {"result": "Pass"}}"#,
        )
        .expect("report");
        std::os::unix::fs::symlink(&elsewhere, &run).expect("link");
        assert_eq!(parse_report(&elsewhere.join("report.json")), "pass");
        assert_eq!(parse_report(&run.join("report.json")), "fail:no-report");
    }

    /// What a build put in the place of its cargo home leads the next one
    /// nowhere: a link goes, and what it points to is as it was.
    #[test]
    fn the_cargo_home_is_made_anew_and_no_link_there_is_followed() {
        let tmp = crate::testutil::TempDir::new("bench-cargo-home");
        let (bench, other) = (tmp.path().join("bench"), tmp.path().join("other"));
        for dir in [&bench, &other] {
            std::fs::create_dir(dir).expect("folder");
        }
        let kept = ["config", "config.toml", "credentials", "credentials.toml"];
        for name in kept {
            std::fs::write(other.join(name), name).expect("file");
        }
        let at = bench.join("cargo-home");
        let is_new = |what: &str| {
            empty_cargo_home(&at).expect(what);
            let meta = std::fs::symlink_metadata(&at).expect("there");
            assert!(meta.is_dir(), "{what}: a folder, and no link");
            let holds = std::fs::read_dir(&at).expect("read").count();
            assert_eq!(holds, 0, "{what}: empty");
        };
        is_new("nothing was there");
        std::fs::write(at.join("config.toml"), "x").expect("file");
        is_new("a folder with a setting in it");
        std::fs::rename(&at, bench.join("before")).expect("moved");
        std::os::unix::fs::symlink(&other, &at).expect("link");
        is_new("a link to another folder");
        for name in kept {
            let text = std::fs::read_to_string(other.join(name)).expect("still there");
            assert_eq!(text, name);
        }
    }

    /// A link that a build left in the place of the folder the scorer is built
    /// into, or of the runner, or of a folder above it, is not followed: it is
    /// an error that names it, and it stays.
    #[test]
    fn a_link_in_the_place_of_what_was_built_is_an_error() {
        let tmp = crate::testutil::TempDir::new("bench-links");
        let root = tmp.path();
        let link = |to: &str, at: &str| {
            std::os::unix::fs::symlink(root.join(to), root.join(at)).expect("link");
        };
        a_folder(&root.join("other")).expect("made");
        a_folder(&root.join("other")).expect("there");
        std::fs::write(root.join("other/runner"), "x").expect("file");
        std::fs::write(root.join("file"), "x").expect("file");
        link("other", "link");
        link("nothing", "nowhere");
        for (name, what) in [
            ("link", "a link is in its place"),
            ("nowhere", "a link is in its place"),
            ("file", "something that is no folder"),
        ] {
            let at = root.join(name);
            let words = a_folder(&at).expect_err(name).to_string();
            assert!(words.contains(what), "{words}");
            assert!(words.contains(&at.display().to_string()), "{words}");
            assert!(words.contains("remove it, then run this again"), "{words}");
        }
        assert!(!root.join("nothing").exists(), "nothing was made behind it");

        std::fs::create_dir_all(root.join("built/release")).expect("made");
        std::fs::write(root.join("built/release/runner"), "x").expect("file");
        link("other/runner", "built/release/linked");
        link("other", "built/above");
        let (folder, other) = (root.join("built"), root.join("other/runner"));
        let built = |runners: &str| Built {
            runners: folder.join(runners),
            folder: folder.clone(),
        };
        assert_eq!(
            built("release").runner("runner").expect("it is there"),
            folder.join("release/runner")
        );
        // In the place of the runner, and in that of a folder above it.
        for (runners, name) in [("release", "linked"), ("above", "runner")] {
            let words = built(runners).runner(name).expect_err(name).to_string();
            let (runner, folder) = (folder.join(runners).join(name), folder.display());
            let said = format!(
                "is built into the folder {folder}, and a link there leads from {} to {}, so that \
                 is not run: remove the folder {folder}, then run this again, and the scorer is \
                 built anew",
                runner.display(),
                other.display()
            );
            assert!(words.ends_with(&said), "{words}");
        }
    }

    /// In the place of `cargo`: it writes into the target folder it is given what
    /// it finds, and does what the file `way` there says. A process that it leaves
    /// holds the named pipe `gone` there open.
    const CARGO: &str = r#"
#include <dirent.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
int main(int argc, char **argv) {
  char way[32] = "", link_to[1024] = "", c;
  const char *home = getenv("CARGO_HOME"), *tmp = getenv("TMPDIR");
  int told[2];
  alarm(60);
  for (int i = 1; i + 1 < argc; i++)
    if (strcmp(argv[i], "--target-dir") == 0 && chdir(argv[i + 1]) != 0) return 90;
  FILE *f = fopen("way", "r");
  if (f == NULL || fscanf(f, "%31s %1023s", way, link_to) != 2) return 91;
  struct stat at;
  int entries = -2;
  if (lstat(home, &at) != 0 || !S_ISDIR(at.st_mode)) return 92;
  DIR *dir = opendir(home);
  while (dir != NULL && readdir(dir) != NULL) entries++;
  f = fopen("said", "w");
  if (f == NULL) return 93;
  fprintf(f, "%d\n%s\n", entries, tmp);
  fclose(f);
  /* A link in the place of the cargo home, for the next build to find. */
  if (rmdir(home) != 0 || symlink(link_to, home) != 0) return 94;
  if (strcmp(way, "fails") == 0) {
    fprintf(stderr, "error: it does not build\n");
    return 101;
  }
  int gone = open("gone", O_WRONLY);
  if (gone < 0 || pipe(told) != 0) return 95;
  if (strcmp(way, "nothing") != 0) {
    pid_t pid = fork();
    if (pid < 0) return 96;
    if (pid == 0 && strcmp(way, "session") == 0 && setsid() < 0) _exit(1);
    if (pid == 0 && strcmp(way, "grandchild") == 0) {
      if (setsid() < 0) _exit(1);
      pid = fork();
      if (pid != 0) _exit(pid < 0);
    }
    if (pid == 0) { /* what is left: it says so, and stays */
      alarm(60);
      write(gone, "h", 1);
      write(told[1], "h", 1);
      for (;;) pause();
    }
    if (read(told[0], &c, 1) != 1) return 97;
  }
  return 0;
}
"#;

    /// A suite of no case whose scorer is [`CARGO`]'s to build: the suite's
    /// folder, its two target folders, and the folder a link is to lead to.
    struct StandIn {
        dir: PathBuf,
        targets: [PathBuf; 2],
        other: PathBuf,
        suite: Suite,
        lock: CorpusLock,
    }

    impl StandIn {
        fn new(root: &Path, way: &str) -> StandIn {
            let (dir, other) = (root.join(way), root.join(format!("{way}-other")));
            for folder in [&dir.join("heldout"), &dir.join(".scorer-vendor"), &other] {
                std::fs::create_dir_all(folder).expect("folder");
            }
            std::fs::write(other.join("config.toml"), "kept").expect("file");
            std::fs::write(dir.join("heldout/Cargo.toml"), "x").expect("file");
            let upstream = harness_core::bench::Upstream {
                repo: "none".into(),
                tag: "none".into(),
                commit: "none".into(),
            };
            let lock = CorpusLock {
                upstream: upstream.clone(),
                files: vec![harness_core::bench::LockedFile {
                    k: "file".into(),
                    path: "heldout/Cargo.toml".into(),
                    upstream: String::new(),
                    hash: hash::file_hash(&dir.join("heldout/Cargo.toml")).expect("hash"),
                }],
            };
            lock.store(&dir.join("corpus.lock")).expect("stored");
            let key = hash::file_hash(&dir.join("corpus.lock")).expect("hash");
            let key = &key.trim_start_matches("blake3:")[..12];
            let targets = ["", "-asan"].map(|end| {
                let target = dir.join(format!(".bench/scorer-target-{key}{end}"));
                std::fs::create_dir_all(&target).expect("folder");
                let says = format!("{way} {}", other.display());
                std::fs::write(target.join("way"), says).expect("file");
                let made = std::process::Command::new("/usr/bin/mkfifo")
                    .arg(target.join("gone"))
                    .status();
                assert!(made.expect("mkfifo starts").success());
                target
            });
            let suite = Suite {
                schema_version: 1,
                name: "stand-in".into(),
                upstream,
                batteries: Vec::new(),
                cases: Vec::new(),
                excluded: Vec::new(),
            };
            StandIn {
                dir,
                targets,
                other,
                suite,
                lock,
            }
        }

        fn prepare(&self) -> Result<Scorer, Error> {
            Scorer::prepare(&self.dir, &self.suite, &self.lock)
        }

        /// What `cargo` wrote into the target folder `which`: how much was in
        /// its cargo home, and its temporary folder.
        fn said(&self, which: usize) -> Option<(String, PathBuf)> {
            let said = std::fs::read_to_string(self.targets[which].join("said")).ok()?;
            let (home, tmp) = said.trim_end().split_once('\n').expect("two lines");
            Some((home.to_string(), PathBuf::from(tmp)))
        }
    }

    /// Scoring a case asks for its runner as the test on links does.
    fn no_linked_runner_is_started(one: &StandIn, scorer: &Scorer) {
        let case = SuiteCase {
            path: "case".into(),
            split: "public".into(),
            library: "none".into(),
            symbol: "none".into(),
            runner: "runner".into(),
        };
        let vectors = scorer.snapshot.join("case/test_vectors");
        let release = one.targets[0].join("release");
        for dir in [&vectors, &release] {
            std::fs::create_dir_all(dir).expect("folder");
        }
        std::fs::write(vectors.join("one.json"), "{}").expect("vector");
        std::os::unix::fs::symlink(one.other.join("config.toml"), release.join("runner"))
            .expect("link");
        let c = CSide {
            sources: Vec::new(),
            include_dirs: Vec::new(),
        };
        let words = scorer
            .score_case(&case, &c, None, None)
            .expect_err("a link");
        assert!(words.to_string().contains("so that is not run"), "{words}");
    }

    /// The two folders that stay from one build to the next are the fence's: it
    /// is by them that both are left alone while the build may be alive.
    #[test]
    fn a_build_s_fence_has_the_two_folders_that_stay() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = crate::testutil::TempDir::new("bench-fence");
        let root = tmp.path().canonicalize().expect("canonical");
        let kept = ["cargo-home", "target"].map(|name| root.join(name));
        let host = HostDirs::from_env().expect("HOME is set");
        let fence = scorer_build_fence(&kept, &root, &host, &root.join("tmp")).expect("a fence");
        let folders = fence.folders();
        assert!(kept.iter().all(|dir| folders.contains(dir)), "{folders:?}");
    }

    /// The harness of the test below, for which `cargo` is the stand-in. It does
    /// nothing when it is run as a test of its own.
    #[test]
    fn the_harness_that_builds_a_scorer() {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        let Some(root) = std::env::var_os("RUHARNESS_BENCH_STAND_IN") else {
            return;
        };
        let root = PathBuf::from(root);
        for way in ["nothing", "group", "session", "grandchild"] {
            let one = StandIn::new(&root, way);
            // Twice, for what a build left is there at the next command's start.
            for turn in 0..2 {
                let mut pipes = one.targets.each_ref().map(|target| {
                    std::fs::OpenOptions::new()
                        .read(true)
                        .custom_flags(libc::O_NONBLOCK)
                        .open(target.join("gone"))
                        .expect("the pipe")
                });
                let scorer = one.prepare().expect(way);
                let both = matches!(scorer.sanitized, Sanitized::Ready(_));
                if (way, turn) == ("nothing", 1) {
                    no_linked_runner_is_started(&one, &scorer);
                }
                drop(scorer);
                for (which, pipe) in pipes.iter_mut().enumerate().take(1 + usize::from(both)) {
                    // What it left said that it was there, and is gone.
                    let mut held = Vec::new();
                    let ended = pipe.read_to_end(&mut held).is_ok();
                    let was: &[u8] = if way == "nothing" { b"" } else { b"h" };
                    assert_eq!((&held[..], ended), (was, true), "{way}, build {which}");
                    let (entries, tmp) = one.said(which).expect("cargo ran");
                    assert_eq!(entries, "0", "{way}, build {which}: its cargo home");
                    assert!(tmp.starts_with(std::env::temp_dir().canonicalize().expect("tmp")));
                    assert!(!tmp.exists(), "{way}: its temporary folder went with it");
                }
                let (first, second) = (one.said(0), one.said(1));
                assert!(!both || first.expect("said").1 != second.expect("said").1);
                let kept = std::fs::read_to_string(one.other.join("config.toml"));
                assert_eq!(kept.expect("still there"), "kept", "{way}");
            }
        }

        // One that fails is told as a tool's failure always was.
        let one = StandIn::new(&root, "fails");
        let words = one.prepare().expect_err("it fails").to_string();
        assert!(
            words.contains("`cargo build --release --frozen "),
            "{words}"
        );
        assert!(
            words.ends_with("failed (exit status: 101):\nerror: it does not build\n"),
            "{words}"
        );

        // A link in the place of either target folder: nothing is started.
        for which in [0, 1] {
            let one = StandIn::new(&root, &format!("link-{which}"));
            let at = &one.targets[which];
            std::fs::rename(at, one.dir.join("before")).expect("moved");
            std::os::unix::fs::symlink(&one.other, at).expect("link");
            let words = one.prepare().expect_err("a link").to_string();
            let named = format!("{}, and a link is in its place", at.display());
            assert!(words.contains(&named), "{words}");
            assert!(one.said(0).is_none() && one.said(1).is_none());
            assert_eq!(std::fs::read_dir(&one.other).expect("read").count(), 1);
        }
    }

    /// The harness of the test below. It does nothing when it is run as a test of
    /// its own.
    #[test]
    fn the_harness_whose_temporary_folder_is_in_the_way() {
        let Some(root) = std::env::var_os("RUHARNESS_BENCH_IN_THE_WAY") else {
            return;
        };
        let one = StandIn::new(Path::new(&root), "suite");
        let words = one.prepare().expect_err("refused").to_string();
        let tmp = std::env::temp_dir();
        let (tmp, folder) = (tmp.display(), tmp.parent().expect("above").display());
        for part in [
            "the benchmark's scorer was not built: ".to_string(),
            format!("the temporary folder {tmp} lies in {folder}, "),
            format!("Set TMPDIR to a folder outside {folder}, then run this again"),
        ] {
            assert!(words.contains(&part), "{words}");
        }
    }

    /// Where the person's temporary folder lies in a folder that the harness
    /// empties for the scorer's build, or that the build may write, nothing is
    /// removed, made or started, and it is said what to do.
    #[test]
    fn a_temporary_folder_that_a_build_may_write_is_an_error() {
        let tmp = crate::testutil::TempDir::new("bench-in-the-way");
        // The names of the two target folders: they are the same in every suite of
        // these tests.
        let first = StandIn::new(&tmp.path().join("first"), "suite");
        let [target, asan] = (first.targets.each_ref())
            .map(|dir| dir.file_name().expect("a name").to_str().expect("UTF-8"));
        for name in ["snapshot", "cargo-home", target, asan] {
            let root = tmp.path().join(name);
            let bench = root.join("suite/.bench");
            let person_s = bench.join(name).join("tmp");
            std::fs::create_dir_all(&person_s).expect("folder");
            std::fs::write(person_s.join("file"), "kept").expect("file");
            let test = "bench::tests::the_harness_whose_temporary_folder_is_in_the_way";
            let out = std::process::Command::new(std::env::current_exe().expect("this program"))
                .args(["--exact", test])
                .env("TMPDIR", &person_s)
                .env("RUHARNESS_BENCH_IN_THE_WAY", &root)
                .output()
                .expect("it starts");
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && said.contains("1 passed"), "{said}");
            let holds = |dir: &Path| {
                let mut names: Vec<_> = (std::fs::read_dir(dir).expect("read"))
                    .map(|e| e.expect("entry").file_name())
                    .collect();
                names.sort();
                names
            };
            assert_eq!(holds(&person_s), ["file"], "{name}");
            // The two target folders are the stand-in's; nothing else was made.
            let mut there = vec![target, asan, name];
            there.sort();
            there.dedup();
            assert_eq!(holds(&bench), there, "{name}");
            for (dir, in_it) in [(target, 2), (asan, 2)] {
                let more = usize::from(dir == name);
                assert_eq!(holds(&bench.join(dir)).len(), in_it + more, "{name}");
            }
        }
    }

    /// Both builds of the scorer, with a stand-in for `cargo` that this test
    /// made: what a build starts is gone when it returns, whether it stayed in
    /// the build's group, went to a session of its own, or was left by a process
    /// that ended; each build has a temporary folder of its own and an empty
    /// cargo home, though the one before left a link there; and a target folder
    /// that is a link is an error before `cargo` is started. (No test builds a
    /// real scorer: its crates are not in the repository.)
    #[test]
    fn what_a_scorer_s_build_starts_and_leaves() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = crate::testutil::TempDir::new("bench-stand-in");
        let (tools, suites) = (tmp.path().join("tools"), tmp.path().join("suites"));
        for dir in [&tools, &suites] {
            std::fs::create_dir(dir).expect("folder");
        }
        let source = tmp.path().join("cargo.c");
        std::fs::write(&source, CARGO).expect("source");
        let made = std::process::Command::new("cc")
            .args(["-w", "-o"])
            .args([&tools.join("cargo"), &source])
            .status();
        assert!(made.expect("cc starts").success());
        let path = std::env::var_os("PATH").expect("PATH");
        let path = std::iter::once(tools).chain(std::env::split_paths(&path));
        let out = std::process::Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", "bench::tests::the_harness_that_builds_a_scorer"])
            .env("PATH", std::env::join_paths(path).expect("PATH"))
            .env("RUHARNESS_BENCH_STAND_IN", &suites)
            .output()
            .expect("it starts");
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }

    /// Fix pass 3's check: a scoring run's folder is registered for the
    /// signal's cleanup while it lives, and forgotten when it goes.
    #[test]
    fn a_scoring_runs_folder_is_registered_while_it_lives() {
        let root = RunRoot::create("case").expect("made");
        let path = root.path().to_path_buf();
        assert!(crate::featuremap::is_live_dir(&path));
        drop(root);
        assert!(!crate::featuremap::is_live_dir(&path));
        assert!(!path.exists());
    }

    fn report(text: &str) -> String {
        parsed(text, parse_report)
    }

    fn parsed(text: &str, parse: fn(&Path) -> String) -> String {
        let dir = std::env::temp_dir().join(format!(
            "ruharness-report-{}-{}",
            std::process::id(),
            RUN_COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("r.json");
        std::fs::write(&p, text).unwrap();
        let out = parse(&p);
        let _ = std::fs::remove_dir_all(&dir);
        out
    }

    /// A sanitized report whose child stderr is `stderr`.
    fn sanitized(result: &str, stderr: &str) -> String {
        let entry = serde_json::json!({
            "/x/1.json": {"result": result, "wait_status": 6,
                          "output": {"stdout": "", "stderr": stderr}}
        });
        parsed(&entry.to_string(), |p| parse_sanitized_report(p, false))
    }

    const ASAN: &str = "=================================================================\n\
        ==4242==ERROR: AddressSanitizer: stack-buffer-overflow on address 0x16 at pc 0x1\n\
        WRITE of size 4 at 0x16 thread T0\n\
        SUMMARY: AddressSanitizer: stack-buffer-overflow (libdecorrelate.dylib:arm64+0x3f4)\n";

    /// docs/ORACLE-HARDENING.md R-A2/R-A3: only a matching ERROR/SUMMARY pair
    /// of an allow-listed kind on a non-timeout failure excuses a vector.
    #[test]
    fn sanitized_reports_excuse_only_allow_listed_asan_errors() {
        assert_eq!(
            sanitized("UnknownFailure", ASAN),
            "ub:stack-buffer-overflow"
        );
        assert_eq!(
            sanitized("SegmentationFault", ASAN),
            "ub:stack-buffer-overflow"
        );
        assert_eq!(sanitized("Pass", ASAN), "clean");
        assert_eq!(
            sanitized("Timeout", ASAN),
            "fail:Timeout",
            "a timeout is never excused"
        );
        assert_eq!(sanitized("UnknownFailure", ""), "fail:UnknownFailure");
        // A kind outside the allow-list is recorded, not excused.
        let other = ASAN.replace("stack-buffer-overflow", "alloc-dealloc-mismatch");
        assert_eq!(
            sanitized("UnknownFailure", &other),
            "sanitizer:alloc-dealloc-mismatch"
        );
        // Forgery-shaped reports: a SUMMARY alone, a kind mismatch, a bad pid.
        assert_eq!(
            sanitized(
                "UnknownFailure",
                "SUMMARY: AddressSanitizer: stack-buffer-overflow x\n"
            ),
            "fail:UnknownFailure"
        );
        let mismatch = ASAN.replace(
            "SUMMARY: AddressSanitizer: stack",
            "SUMMARY: AddressSanitizer: heap",
        );
        assert_eq!(
            sanitized("UnknownFailure", &mismatch),
            "sanitizer:malformed-report"
        );
        let bad_pid = ASAN.replace("==4242==", "==pid==");
        assert_eq!(sanitized("UnknownFailure", &bad_pid), "fail:UnknownFailure");
        let shouting = ASAN.replace("stack-buffer-overflow", "STACK");
        assert_eq!(
            sanitized("UnknownFailure", &shouting),
            "sanitizer:malformed-report"
        );
        // Infra results pass through unchanged (a PROBLEM upstream).
        assert_eq!(
            parsed("not json", |p| parse_sanitized_report(p, true)),
            "fail:bad-report"
        );
    }

    /// §A.2 / R-A14: a SIGTRAP is a bounds-safety check only in a build that
    /// has bounds-safety; SIGABRT (abort) or an exit status never is.
    #[test]
    fn a_sigtrap_excuses_only_under_bounds_safety() {
        let run = |status: i64, bounds: bool| {
            let entry = serde_json::json!({
                "/x/1.json": {"result": "UnknownFailure", "wait_status": status,
                              "output": {"stdout": "", "stderr": ""}}
            });
            let parse: fn(&Path) -> String = if bounds {
                |p| parse_sanitized_report(p, true)
            } else {
                |p| parse_sanitized_report(p, false)
            };
            parsed(&entry.to_string(), parse)
        };
        assert_eq!(run(5, true), "ub:bounds-safety-trap");
        assert_eq!(
            run(5 | 0x80, true),
            "ub:bounds-safety-trap",
            "core-dump bit"
        );
        assert_eq!(run(5, false), "fail:UnknownFailure");
        assert_eq!(
            run(6, true),
            "fail:UnknownFailure",
            "SIGABRT is not a bounds check"
        );
        assert_eq!(
            run(5 << 8, true),
            "fail:UnknownFailure",
            "exit status 5, not a signal"
        );
    }

    #[test]
    fn reports_parse_as_a_closed_enum() {
        assert_eq!(
            report(r#"{"/x/1.json":{"result":"Pass","output":{}}}"#),
            "pass"
        );
        assert_eq!(report(r#"{"/x/1.json":{"result":"Skip"}}"#), "skip");
        assert_eq!(
            report(r#"{"/x/1.json":{"result":"VectorComparisonFailed","diff":"d"}}"#),
            "fail:VectorComparisonFailed"
        );
        assert_eq!(
            report(r#"{"/x/1.json":{"result":"Totally Fine"}}"#),
            "fail:bad-report"
        );
        assert_eq!(
            report(r#"{"a":{"result":"Pass"},"b":{"result":"Pass"}}"#),
            "fail:bad-report"
        );
        assert_eq!(report("not json"), "fail:bad-report");
        assert_eq!(
            parse_report(Path::new("/nonexistent/r.json")),
            "fail:no-report"
        );
    }
}
