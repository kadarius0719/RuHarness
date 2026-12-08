//! C-vs-C self-validation of a differential driver (docs/M4-DESIGN.md §5.3,
//! §5.4, R1, R5): before any Rust exists, a generated driver is held to the
//! ORIGINAL C only — it must build cleanly, have the driver shape, call
//! every unit symbol, be deterministic and UB-free, and kill enough mutants
//! of the unit to be worth trusting as the oracle's test.
//!
//! Everything runs through the same machinery as `verify`: allowlisted
//! tools under the tool sandbox profile, every built binary confined
//! (module `confine`), every check detail scrubbed. Artifacts live in
//! `migration/build/<unit>/dv/` (recreated on each call); a mutant's source
//! is written to `dv/mut-<index>/<basename>`, a directory that can never
//! collide with the driver or a unit file.

use crate::confine::{Confinement, DriverRun};
use crate::exec::{RunFailure, RunOutput, Runner};
use crate::left::{self, Left};
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::scrub::Scrubber;
use crate::{shape, Base, CcInvocation, FileArgs};
use harness_core::config::TargetContext;
use harness_core::driver::{
    evaluate_mutation, sample_mutants, DriverValidation, DriverValidationInputs, MutantOutcome,
    MutationStats,
};
use harness_core::error::Error;
use harness_core::hash;
use harness_core::verdict::Check;
use harness_core::Unit;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tools driver validation runs by name.
const VALIDATE_TOOLS: [&str; 2] = ["cc", "nm"];

/// The strict warning set of the `driver-build` check (driver translation
/// unit only: the unit's own C is compiled as in `verify`).
const STRICT_FLAGS: [&str; 7] = [
    "-Wall",
    "-Werror=implicit-function-declaration",
    "-Werror=int-conversion",
    "-Werror=incompatible-pointer-types",
    "-Werror=format",
    "-Werror=return-type",
    "-Werror=uninitialized",
];

/// Determinism runs.
const DETERMINISM_RUNS: usize = 3;

/// Largest acceptable driver output.
const MAX_DRIVER_OUTPUT: usize = 256 * 1024;

/// Wall-clock limit for one mutant's run.
const MUTANT_TIMEOUT: Duration = Duration::from_secs(10);
/// Slowest allowed run of the original driver: a third of [`MUTANT_TIMEOUT`].
const MAX_DRIVER_RUN: Duration = Duration::from_secs(3);

/// Validate `driver` (a path inside the target root — the promoted
/// `units/<id>/driver.c` or an attempt's `candidate/driver.c`) against the
/// ORIGINAL C of `unit`. Checks, in order, stopping at the first failure:
/// `driver-build`, `driver-shape`, `symbols-called`, `determinism`,
/// `opt-levels`, `sanitizers`, `mutation`.
///
/// A driver that does not compile, misbehaves, or is too weak yields a
/// NON-green record (evidence for a repair turn); `Err` is reserved for
/// harness failures — a hostile config, missing facts, a tool that cannot
/// run, or mutation sites none of whose sampled mutants compile.
pub fn validate_driver(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
) -> Result<DriverValidation, Error> {
    let scrubber = Scrubber::from_env(&target.root);
    run(target, unit, driver, &scrubber).map_err(|e| scrubber.scrub_error(e))
}

fn run(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
    scrubber: &Scrubber,
) -> Result<DriverValidation, Error> {
    let policy = target.config.driver_policy().map_err(Error::InvalidPlan)?;
    let base = Base::new(target, unit, &VALIDATE_TOOLS)?;
    let root = base.root.clone();
    let driver_raw = if driver.is_absolute() {
        driver.to_path_buf()
    } else {
        root.join(driver)
    };
    let driver = crate::inside(&unit.id, "driver", &driver_raw, &root)?;
    let mut unit_c: Vec<(String, PathBuf)> = Vec::new();
    for rel in unit.files.iter().filter(|f| f.ends_with(".c")) {
        unit_c.push((
            rel.clone(),
            crate::inside(&unit.id, "unit file", &root.join(rel), &root)?,
        ));
    }
    if unit_c.is_empty() {
        return Err(Error::InvalidPlan(format!(
            "unit `{}` has no .c file to validate a driver against",
            unit.id
        )));
    }
    let facts = crate::load_facts(target)?;
    let unit_source = hash::file_set_hash_on_disk(&root, &facts.include_closure(&unit.files))?;
    let driver_digest = hash::file_hash(&driver)?;

    // A fresh artifact dir per validation (stale mutants must never count).
    let (_, build) = base.build_dirs(&unit.id)?;
    let dv_raw = build.join("dv");
    if dv_raw.exists() {
        let canon = crate::inside(&unit.id, "validation dir", &dv_raw, &build)?;
        std::fs::remove_dir_all(&canon).map_err(|e| Error::io(&canon, e))?;
    }
    std::fs::create_dir_all(&dv_raw).map_err(|e| Error::io(&dv_raw, e))?;
    let dv = crate::inside(&unit.id, "validation dir", &dv_raw, &build)?;

    let host = match sandbox::sandbox_mode() {
        "sandbox-exec" => Some(HostDirs::from_env()?),
        _ => None,
    };
    let tool_profile = match &host {
        Some(host) => Some(sandbox::render_profile(&ProfileSpec {
            host,
            target_root: &root,
            toolchain: true,
            write_dirs: std::slice::from_ref(&dv),
            write_files: &[],
        })?),
        None => None,
    };
    let runner = Runner::new(&root, base.allowlist.clone(), base.timeout, tool_profile)?;
    let cc_version = crate::tool_first_line(&runner, &["cc", "--version"])?;
    // The pieces the unit calls, as their ORIGINAL C (validation holds the
    // driver to the C program; docs/BEYOND-LEAVES-DESIGN.md §2): linked into
    // every build, never mutated.
    let dep_plan = crate::deps::plan(
        target,
        &root,
        &facts,
        unit,
        harness_core::deps::Stand::OriginalC,
    )?;
    let dep_inputs = crate::deps::inputs(target, &runner, &dep_plan)?;
    let dep_c = crate::deps::link_paths(&dep_inputs);
    // A unit whose C opens files: its test program may make, read and
    // remove files in its run's own folder, and what a run leaves there is
    // compared — recorded as such. Every other unit's record is unchanged.
    let file_grant = harness_core::grants::file_grant(&facts, unit);
    let inputs = DriverValidationInputs {
        unit_source,
        driver: driver_digest,
        toolchain: vec![
            cc_version,
            format!("sandbox: {}", sandbox::sandbox_mode()),
            crate::CFLAGS_TOOLCHAIN_ENTRY.to_string(),
            if file_grant {
                crate::OBSERVABLE_FILES_TOOLCHAIN_ENTRY
            } else {
                crate::OBSERVABLE_TOOLCHAIN_ENTRY
            }
            .to_string(),
        ],
        dependencies: crate::deps::records(&dep_inputs),
    };
    let driver_args = base.unit_args(target, &facts, unit)?;
    let ctx = Ctx {
        target,
        unit,
        base: &base,
        driver_args: &driver_args,
        driver: &driver,
        unit_c: &unit_c,
        dep_c: &dep_c,
        dv: &dv,
        runner: &runner,
        confined: Confinement {
            runner: &runner,
            host: host.as_ref(),
            target_root: &root,
        },
        facts: &facts,
        file_grant,
    };
    let (mut checks, mutation) = ctx.checks(&policy)?;
    for check in &mut checks {
        scrubber.scrub_check(check);
    }
    Ok(DriverValidation::new(
        unit.id.clone(),
        inputs,
        policy,
        checks,
        mutation,
    ))
}

/// Everything the checks share.
struct Ctx<'a> {
    target: &'a TargetContext,
    unit: &'a Unit,
    base: &'a Base,
    /// The driver's arguments ([`Base::unit_args`]).
    driver_args: &'a FileArgs,
    driver: &'a Path,
    /// `(repo-relative, canonical)` of the unit's `.c` files.
    unit_c: &'a [(String, PathBuf)],
    /// The C files of the pieces the unit calls (canonical): linked into
    /// every build, never mutated.
    dep_c: &'a [PathBuf],
    /// Canonical artifact dir `migration/build/<unit>/dv`.
    dv: &'a Path,
    runner: &'a Runner,
    confined: Confinement<'a>,
    facts: &'a harness_core::Facts,
    /// The unit has the file grant ([`harness_core::grants::file_grant`]).
    file_grant: bool,
}

fn pass(name: &str, detail: String) -> Check {
    Check {
        name: name.into(),
        passed: true,
        detail,
    }
}

fn fail(name: &str, detail: String) -> Check {
    Check {
        name: name.into(),
        passed: false,
        detail,
    }
}

impl Ctx<'_> {
    /// The unit's C files, then the C of the pieces it calls.
    fn unit_paths(&self) -> Vec<PathBuf> {
        self.unit_c
            .iter()
            .map(|(_, p)| p.clone())
            .chain(self.dep_c.iter().cloned())
            .collect()
    }

    /// Compile the driver alone with its arguments; a compiler failure is
    /// `Ok(Err)`.
    fn cc_driver(
        &self,
        out: &Path,
        cflags: &[String],
        quiet: bool,
    ) -> Result<Result<(), String>, Error> {
        crate::cc_outcome(
            self.runner,
            &CcInvocation {
                args: self.driver_args,
                cflags,
                quiet,
                out,
                inputs: &[self.driver.to_path_buf()],
                libs: &[],
            },
        )
    }

    /// Build a program from `inputs` (the driver or its object, the unit's
    /// C): each `.c` compiled with its own arguments, then one link; a
    /// failure is `Ok(Err)`.
    fn build(
        &self,
        out: &Path,
        inputs: &[PathBuf],
        cflags: &[String],
    ) -> Result<Result<(), String>, Error> {
        let compile = crate::perf::build::Compile {
            runner: self.runner,
            cflags,
            strict: false,
        };
        crate::build_driver(
            &compile,
            self.base,
            self.driver,
            self.driver_args,
            out,
            inputs,
        )
    }

    /// Run the checks in order, stopping at the first failure.
    fn checks(
        &self,
        policy: &harness_core::config::DriverPolicy,
    ) -> Result<(Vec<Check>, Option<MutationStats>), Error> {
        let mut checks: Vec<Check> = Vec::new();
        macro_rules! gate {
            ($check:expr) => {{
                let check: Check = $check;
                let ok = check.passed;
                checks.push(check);
                if !ok {
                    return Ok((checks, None));
                }
            }};
        }

        // 1. driver-build: the driver alone under the strict warning set,
        // then linked with the unit's C at -O2.
        let obj = self.dv.join("driver.o");
        let strict: Vec<String> = std::iter::once("-c")
            .chain(STRICT_FLAGS)
            .map(str::to_string)
            .collect();
        let driver_in = [self.driver.to_path_buf()];
        let o2 = self.dv.join("drv_o2");
        let mut o2_inputs = vec![obj.clone()];
        o2_inputs.extend(self.unit_paths());
        gate!(match self.cc_driver(&obj, &strict, false)? {
            Err(stderr) => fail(
                "driver-build",
                format!("the driver does not compile: {stderr}")
            ),
            Ok(()) => match self.build(&o2, &o2_inputs, &[])? {
                Err(stderr) => fail(
                    "driver-build",
                    format!("the driver does not link against the unit: {stderr}"),
                ),
                Ok(()) => pass(
                    "driver-build",
                    format!(
                        "compiles with -Wall {}; links against {} unit file(s){}",
                        STRICT_FLAGS[1..].join(" "),
                        self.unit_c.len(),
                        if self.dep_c.is_empty() {
                            String::new()
                        } else {
                            format!(" and {} C file(s) of the pieces it calls", self.dep_c.len())
                        }
                    ),
                ),
            },
        });

        // 2. driver-shape (R1), on the object just built.
        let syms = shape::object_symbols(&obj)?;
        let source = std::fs::read(self.driver).map_err(|e| Error::io(self.driver, e))?;
        let lint = harness_scan::lint_driver(
            &source,
            &crate::driver_lint_names(self.unit),
            &crate::unit_header_names(self.target, self.facts, self.unit),
        );
        // The object names the unit's functions as the link does: under
        // the built names when the build renames them.
        let link_symbols = self.unit.link_symbols();
        // The test program may use the unit's exported variables too.
        gate!(shape::shape_check(
            shape::object_violations(&syms, &self.unit.link_exports(), self.file_grant),
            lint
        ));

        // 3. symbols-called: the object references every unit symbol.
        let missing: Vec<&str> = link_symbols
            .iter()
            .filter(|s| !syms.undefined.contains(*s))
            .map(String::as_str)
            .collect();
        gate!(if missing.is_empty() {
            pass(
                "symbols-called",
                format!("calls all {} unit symbol(s)", self.unit.symbols.len()),
            )
        } else {
            fail(
                "symbols-called",
                format!("the driver never calls: {}", missing.join(", ")),
            )
        });

        // 4. determinism: three separate runs, each in its own empty
        // folder, identical in what they print and what they leave, bounded.
        let mut outputs: Vec<RunOutput> = Vec::new();
        let mut lefts: Vec<Left> = Vec::new();
        let mut run_failed: Option<Check> = None;
        let mut slowest = Duration::ZERO;
        for i in 0..DETERMINISM_RUNS {
            let started = std::time::Instant::now();
            match self.confined.run_driver(&o2)? {
                Ok(run) => {
                    // The first run of a just-linked binary can carry the
                    // system's first-exec check (seconds on macOS): the
                    // bound is the driver's own, so the later runs time it.
                    if i > 0 {
                        slowest = slowest.max(started.elapsed());
                    }
                    outputs.push(run.out);
                    lefts.push(run.left);
                }
                Err(e) => {
                    run_failed = Some(fail("determinism", format!("run {} failed: {e}", i + 1)));
                    break;
                }
            }
        }
        if let Some(check) = run_failed {
            gate!(check);
        }
        // A mutant timeout counts as a KILL only because the original driver
        // finishes far inside the mutant limit; a slow driver would make
        // every mutant "killed" by the clock (M4 correctness review: a weak
        // driver with a 14 s busy loop went 7/22 -> 22/22). The bound is far
        // from real drivers (all 91 TRACTOR drivers run in < 0.4 s).
        if slowest > MAX_DRIVER_RUN {
            gate!(fail(
                "determinism",
                // No measured time in the text: evidence must be deterministic.
                format!(
                    "a run of the driver took longer than the {}s limit (one third of the {}s \
                     mutant timeout, so that a mutant timeout is evidence of changed behavior); \
                     do less work per run",
                    MAX_DRIVER_RUN.as_secs(),
                    MUTANT_TIMEOUT.as_secs()
                )
            ));
        }
        let pinned = DriverRun {
            out: outputs.first().cloned().unwrap_or_default(),
            left: lefts.first().cloned().unwrap_or(Left::Entries(Vec::new())),
        };
        gate!(match determinism_check(&outputs) {
            check if check.passed => left_determinism(&lefts).unwrap_or(check),
            check => check,
        });

        // 5. opt-levels: -O0 must print exactly what -O2 printed (both
        // streams), and leave the same files, times aside.
        let o0 = self.dv.join("drv_o0");
        let mut o0_inputs = driver_in.to_vec();
        o0_inputs.extend(self.unit_paths());
        gate!(match self.build(&o0, &o0_inputs, &["-O0".to_string()])? {
            Err(stderr) => fail("opt-levels", format!("the -O0 build failed: {stderr}")),
            Ok(()) => match self.confined.run_driver(&o0)? {
                Err(e) => fail("opt-levels", format!("the -O0 build's run failed: {e}")),
                Ok(run) if run.out == pinned.out && !run.left.same_but_time(&pinned.left) => fail(
                    "opt-levels",
                    format!(
                        "the -O0 build left other files than -O2: {} — undefined or unspecified \
                         behavior?",
                        left::two_run_differences(&pinned.left, &run.left).join("; ")
                    ),
                ),
                Ok(DriverRun { out, .. }) if out == pinned.out => pass(
                    "opt-levels",
                    format!("-O0 output identical to -O2 ({} bytes)", out.stdout.len()),
                ),
                Ok(DriverRun { out, .. }) => {
                    let (stream, a, b) = differing_stream(&out, &pinned.out);
                    fail(
                        "opt-levels",
                        format!(
                            "the -O0 build prints something else than -O2{stream} (lens {} vs \
                                 {}, first diff at byte {}) — undefined or unspecified behavior?",
                            a.len(),
                            b.len(),
                            first_diff(a, b)
                        ),
                    )
                }
            },
        });

        // 6. sanitizers: the same flags as verify's.
        let san = self.dv.join("drv_san");
        let san_flags: Vec<String> = crate::SANITIZER_FLAGS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        gate!(match self.build(&san, &o0_inputs, &san_flags)? {
            Err(stderr) => fail("sanitizers", format!("sanitizer build failed: {stderr}")),
            Ok(()) => crate::sanitizer_check(self.confined.run_driver(&san)?.map(|run| run.out)),
        });

        // 7. mutation adequacy.
        let (stats, check) = self.mutation(&obj, &pinned, policy)?;
        checks.push(check);
        Ok((checks, Some(stats)))
    }

    /// Sample, build and run the unit's mutants against the driver object,
    /// then apply the gate.
    fn mutation(
        &self,
        driver_obj: &Path,
        pinned: &DriverRun,
        policy: &harness_core::config::DriverPolicy,
    ) -> Result<(MutationStats, Check), Error> {
        let mut all = Vec::new();
        for (rel, path) in self.unit_c {
            let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
            all.extend(harness_scan::mutants(rel, &bytes)?);
        }
        let sites = u32::try_from(all.len()).unwrap_or(u32::MAX);
        let max = usize::try_from(policy.max_mutants).unwrap_or(usize::MAX);
        let sampled = sample_mutants(&all, &self.unit.symbols, max);

        let mutant_runner = Runner {
            timeout: MUTANT_TIMEOUT,
            ..self.runner.clone()
        };
        let confined = Confinement {
            runner: &mutant_runner,
            ..self.confined
        };
        // Trivial Compiler Equivalence: every original unit file compiled
        // once to an object with exactly the flags a mutant gets; a mutant
        // whose object is byte-identical is provably equivalent (identical
        // object code => identical linked program) and is never counted.
        let mut originals: Vec<Original> = Vec::new();
        for (rel, path) in self.unit_c {
            let dir = self.dv.join(format!("orig-{}", originals.len()));
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
            let obj = self.compile_object(path, &dir)?.ok_or_else(|| {
                Error::Invariant(format!(
                    "mutation: the ORIGINAL {rel} does not compile to an object on its own"
                ))
            })?;
            originals.push(Original {
                rel: rel.clone(),
                bytes: std::fs::read(&obj).map_err(|e| Error::io(&obj, e))?,
                object: obj,
            });
        }
        // The pieces the unit calls: compiled once, linked into every
        // mutant's program, never mutated.
        let mut dep_objects: Vec<PathBuf> = Vec::new();
        for (i, path) in self.dep_c.iter().enumerate() {
            let dir = self.dv.join(format!("dep-{i}"));
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
            dep_objects.push(self.compile_object(path, &dir)?.ok_or_else(|| {
                Error::Invariant(format!(
                    "mutation: {} (a piece the unit calls) does not compile to an object on \
                     its own",
                    path.display()
                ))
            })?);
        }
        let mut results = Vec::with_capacity(sampled.len());
        for (index, mutant) in sampled.into_iter().enumerate() {
            let outcome = self.run_mutant(
                index,
                &mutant,
                driver_obj,
                pinned,
                &confined,
                &originals,
                &dep_objects,
            )?;
            results.push((mutant, outcome));
        }
        evaluate_mutation(sites, &results, &self.unit.symbols, policy)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_mutant(
        &self,
        index: usize,
        mutant: &harness_core::driver::Mutant,
        driver_obj: &Path,
        pinned: &DriverRun,
        confined: &Confinement<'_>,
        originals: &[Original],
        dep_objects: &[PathBuf],
    ) -> Result<MutantOutcome, Error> {
        let (_, original) = self
            .unit_c
            .iter()
            .find(|(rel, _)| *rel == mutant.file)
            .ok_or_else(|| Error::Invariant(format!("mutant of unknown file {}", mutant.file)))?;
        let bytes = std::fs::read(original).map_err(|e| Error::io(original, e))?;
        let mutated = mutant.apply(&bytes).ok_or_else(|| {
            Error::Invariant(format!(
                "mutant span {}..{} does not fit {}",
                mutant.start, mutant.end, mutant.file
            ))
        })?;
        let dir = self.dv.join(format!("mut-{index}"));
        std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        let name = original
            .file_name()
            .ok_or_else(|| Error::Invariant(format!("{} has no file name", mutant.file)))?;
        let mutated_path = dir.join(name);
        std::fs::write(&mutated_path, &mutated).map_err(|e| Error::io(&mutated_path, e))?;

        // The mutated copy's own quoted includes must still find the
        // original's neighbours: its original directory is searched first.
        let includes = self.mutant_includes(original)?;
        let Some(mutant_obj) = self.compile_object_with(&mutated_path, &dir, &includes)? else {
            return Ok(MutantOutcome::NotCompiled);
        };
        let obj_bytes = std::fs::read(&mutant_obj).map_err(|e| Error::io(&mutant_obj, e))?;
        if originals
            .iter()
            .any(|o| o.rel == mutant.file && o.bytes == obj_bytes)
        {
            return Ok(MutantOutcome::Equivalent);
        }
        // One link: the driver's object, the mutant's, and the other unit
        // files' objects, each compiled once with its own arguments.
        let mut inputs = vec![driver_obj.to_path_buf(), mutant_obj];
        inputs.extend(
            originals
                .iter()
                .filter(|o| o.rel != mutant.file)
                .map(|o| o.object.clone()),
        );
        inputs.extend(dep_objects.iter().cloned());
        let bin = dir.join("bin");
        let link_args = self.base.link_file_args();
        let built = crate::cc_outcome(
            self.runner,
            &CcInvocation {
                args: &link_args,
                cflags: &[],
                quiet: true,
                out: &bin,
                inputs: &inputs,
                libs: &[],
            },
        )?;
        if built.is_err() {
            return Ok(MutantOutcome::NotCompiled);
        }
        // It survives only by printing what the original printed AND
        // leaving the same files, times aside.
        Ok(match confined.run_driver(&bin)? {
            Ok(run) if run.out == pinned.out && run.left.same_but_time(&pinned.left) => {
                MutantOutcome::Survived
            }
            Ok(_) | Err(RunFailure::Failed(_)) | Err(RunFailure::TimedOut { .. }) => {
                MutantOutcome::Killed
            }
        })
    }
}

/// What [`Ctx::mutant_includes`] gives: `original`'s own arguments, its
/// folder searched first by every quoted include.
pub(crate) fn mutant_args(base: &crate::Base, original: &Path) -> Result<FileArgs, Error> {
    let orig_dir = original
        .parent()
        .ok_or_else(|| Error::Invariant(format!("{} has no parent", original.display())))?
        .to_path_buf();
    Ok(base.file_args(original)?.with_quote_first(orig_dir))
}

impl Ctx<'_> {
    /// The arguments of a (possibly mutated copy of a) unit file: the
    /// ORIGINAL file's own, its directory searched first by every quoted
    /// include (`-iquote`, before the configuration's folders), as the
    /// compiler searches a file's own folder — so the copy in `dv/mut-N/`
    /// and the original compiled in place read the same headers.
    fn mutant_includes(&self, original: &Path) -> Result<FileArgs, Error> {
        mutant_args(self.base, original)
    }

    /// Compile an original unit file to `<dir>/<stem>.o`.
    fn compile_object(&self, source: &Path, dir: &Path) -> Result<Option<PathBuf>, Error> {
        let includes = self.mutant_includes(source)?;
        self.compile_object_with(source, dir, &includes)
    }

    /// `cc -c` of `source` into `<dir>/<stem>.o` with the mutant flags;
    /// `None` when it does not compile.
    fn compile_object_with(
        &self,
        source: &Path,
        dir: &Path,
        args: &FileArgs,
    ) -> Result<Option<PathBuf>, Error> {
        let stem = source
            .file_stem()
            .ok_or_else(|| Error::Invariant(format!("{} has no file stem", source.display())))?;
        let mut name = stem.to_os_string();
        name.push(".o");
        let obj = dir.join(name);
        let built = crate::cc_outcome(
            self.runner,
            &CcInvocation {
                args,
                cflags: &["-c".to_string()],
                quiet: true,
                out: &obj,
                inputs: &[source.to_path_buf()],
                libs: &[],
            },
        )?;
        Ok(built.is_ok().then_some(obj))
    }
}

/// An original unit file compiled once with the mutants' flags.
struct Original {
    /// Its repo-relative path.
    rel: String,
    /// Its object's bytes (Trivial Compiler Equivalence).
    bytes: Vec<u8>,
    /// Its object, linked with every mutant of another file.
    object: PathBuf,
}

/// The `determinism` check over the collected runs.
fn determinism_check(outputs: &[RunOutput]) -> Check {
    let Some(pinned) = outputs.first() else {
        return fail("determinism", "no run completed".into());
    };
    if let Some((i, other)) = outputs
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, o)| *o != pinned)
    {
        let (stream, a, b) = differing_stream(other, pinned);
        return fail(
            "determinism",
            format!(
                "run {} printed something else than run 1{stream} (lens {} vs {}, first diff at \
                 byte {}) — the output depends on addresses, uninitialized memory or other run \
                 state",
                i + 1,
                a.len(),
                b.len(),
                first_diff(a, b)
            ),
        );
    }
    // Observations belong on stdout; stderr is compared, never required.
    let first = &pinned.stdout;
    if first.is_empty() {
        return fail("determinism", "the driver printed nothing".into());
    }
    if first.len() > MAX_DRIVER_OUTPUT {
        return fail(
            "determinism",
            format!(
                "the driver printed {} bytes; at most {MAX_DRIVER_OUTPUT} are allowed",
                first.len()
            ),
        );
    }
    pass(
        "determinism",
        format!(
            "{} runs, {} bytes, byte-identical",
            outputs.len(),
            first.len()
        ),
    )
}

/// The `determinism` check's failure over what the runs left in their own
/// folders, when there is one: the first run left more than a look reads,
/// or a later run left other files than run 1 (times aside). `None` when
/// every run left the same files — the check is the streams' then.
fn left_determinism(lefts: &[Left]) -> Option<Check> {
    let first = lefts.first()?;
    if *first == Left::TooMuch {
        return Some(fail("determinism", left::too_much_words()));
    }
    let (i, other) = lefts
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, l)| !l.same_but_time(first))?;
    Some(fail(
        "determinism",
        format!(
            "run {} left other files than run 1: {} — what the test program leaves depends on \
             the time, addresses or other run state",
            i + 1,
            left::two_run_differences(first, other).join("; ")
        ),
    ))
}

/// Which streams two runs differ in, as a label for the detail, and the
/// byte strings its lens/first-diff describe: stdout alone → no label (the
/// wording predating stderr comparison); stderr alone → ` on stderr`; both →
/// ` on stdout and stderr` (numbers for stdout).
fn differing_stream<'a>(a: &'a RunOutput, b: &'a RunOutput) -> (&'static str, &'a [u8], &'a [u8]) {
    match (a.stdout != b.stdout, a.stderr != b.stderr) {
        (true, false) => ("", &a.stdout, &b.stdout),
        (true, true) => (" on stdout and stderr", &a.stdout, &b.stdout),
        _ => (" on stderr", &a.stderr, &b.stderr),
    }
}

fn first_diff(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b.iter())
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(stdout: &[u8], stderr: &[u8]) -> RunOutput {
        RunOutput {
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
        }
    }

    fn outs(stdout: &[&[u8]]) -> Vec<RunOutput> {
        stdout.iter().map(|o| out(o, b"")).collect()
    }

    #[test]
    fn determinism_rules() {
        let ok = determinism_check(&outs(&[b"a\n", b"a\n", b"a\n"]));
        assert!(ok.passed, "{}", ok.detail);
        assert_eq!(ok.detail, "3 runs, 2 bytes, byte-identical");
        let differs = determinism_check(&outs(&[b"a1", b"a1", b"a2"]));
        assert!(!differs.passed);
        assert!(differs.detail.contains("run 3"), "{}", differs.detail);
        assert!(
            differs.detail.contains("first diff at byte 1"),
            "{}",
            differs.detail
        );
        assert!(!determinism_check(&outs(&[b"", b"", b""])).passed);
        let big = vec![b'x'; MAX_DRIVER_OUTPUT + 1];
        let too_big = determinism_check(&outs(&[&big, &big, &big]));
        assert!(!too_big.passed);
        assert!(too_big.detail.contains("262144"), "{}", too_big.detail);
    }

    /// stderr is part of what a run printed: a run that differs only there
    /// is not deterministic (M4: the stdout-only compare let a unit that
    /// reports on stderr verify while wrong).
    #[test]
    fn determinism_compares_stderr_too() {
        let differs = determinism_check(&[out(b"a\n", b"e1"), out(b"a\n", b"e2")]);
        assert!(!differs.passed);
        assert!(
            differs
                .detail
                .contains("run 2 printed something else than run 1 on stderr"),
            "{}",
            differs.detail
        );
        assert!(
            differs.detail.contains("first diff at byte 1"),
            "{}",
            differs.detail
        );
        let both = determinism_check(&[out(b"a\n", b"e1"), out(b"b\n", b"e2")]);
        assert!(
            both.detail
                .contains("than run 1 on stdout and stderr (lens 2 vs 2, first diff at byte 0)"),
            "{}",
            both.detail
        );
        // stderr alone is not an observation: stdout must still say something.
        assert!(!determinism_check(&[out(b"", b"e"), out(b"", b"e")]).passed);
        assert!(determinism_check(&[out(b"a", b"e"), out(b"a", b"e")]).passed);
    }

    /// What the runs left: the same files (times aside) pass; another file
    /// on a later run, or too much on the first, fails in plain words.
    #[test]
    fn determinism_compares_what_the_runs_left() {
        let file = |bytes: &[u8], secs: u64| crate::left::Entry {
            path: b"out.bin".to_vec(),
            kind: crate::left::Kind::File,
            mode: 0o644,
            size: bytes.len() as u64,
            content: Some(harness_core::hash::bytes_hash(bytes)),
            target: None,
            mtime: Some(std::time::UNIX_EPOCH + Duration::from_secs(secs)),
        };
        let a = Left::Entries(vec![file(b"abc", 1)]);
        let later = Left::Entries(vec![file(b"abc", 9)]);
        assert!(left_determinism(&[a.clone(), later.clone(), a.clone()]).is_none());
        assert!(left_determinism(&[Left::empty(), Left::empty()]).is_none());
        let other = Left::Entries(vec![file(b"", 1)]);
        let check = left_determinism(&[a.clone(), later, other]).expect("fails");
        assert!(!check.passed);
        assert_eq!(
            check.detail,
            "run 3 left other files than run 1: file 1 of 1 differs: contents (sizes 3 vs 0) — \
             what the test program leaves depends on the time, addresses or other run state"
        );
        let too_much = left_determinism(&[Left::TooMuch, Left::TooMuch]).expect("fails");
        assert_eq!(
            too_much.detail,
            "the test program left more files than the limit of 64, or more than 256 MiB"
        );
    }
}
