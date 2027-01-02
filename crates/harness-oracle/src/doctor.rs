//! `harness doctor`'s probes: whether this computer has what a migration
//! needs, found the way a real run finds it.
//!
//! Every compiler, cargo and `nm` probe goes through the harness's own
//! [`Runner`] (its fixed environment, the pinned Rust toolchain, the tool
//! sandbox profile when this computer has one, the runner's time limit), and
//! every program it builds runs as a built program runs (the run sandbox
//! profile, only `PATH` and `TMPDIR`), so a green check-up means a real run
//! finds the same tools. What it compiles is a few lines the harness writes
//! here, never a project's or a model's, in a fresh folder of its own
//! ([`Scratch`]) removed at the end, on every way out.
//!
//! The folder lies in the system's temporary folder, as the features map's
//! does, not under the harness's work folder: every sandbox profile denies
//! writes under the work folder ([`sandbox`]'s `harness_dirs_tail`), so a
//! sandboxed compile could not write there. The tools still start in the
//! work folder, as every tool run does.
//!
//! The result is plain data ([`Finding`]); the words and the exit code are
//! the command line's.

use crate::exec::{self, ChildEnd, Runner};
use crate::held::Fence;
use crate::sandbox::{self, HostDirs, ProfileSpec, RunSpec};
use harness_core::error::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// One thing the check-up looks at, in the order it is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorCheck {
    /// `cc --version` runs.
    CCompiler,
    /// A small C program builds with the judge's memory-check flags and
    /// runs clean.
    MemoryChecks,
    /// `cargo --version` and `rustc --version` under the pinned toolchain.
    Rust,
    /// A small Rust static library, built as the judge builds a piece,
    /// linked into a small C program that calls it, run.
    Together,
    /// `nm`, which the judge reads symbols with.
    Nm,
    /// The safety box (`sandbox-exec`).
    SafetyBox,
    /// The chat's program, `claude`.
    Chat,
    /// `harness-tui` and `harness-mcp`.
    Companions,
}

impl DoctorCheck {
    /// Every check, in the order it is said.
    pub const ALL: [DoctorCheck; 8] = [
        DoctorCheck::CCompiler,
        DoctorCheck::MemoryChecks,
        DoctorCheck::Rust,
        DoctorCheck::Together,
        DoctorCheck::Nm,
        DoctorCheck::SafetyBox,
        DoctorCheck::Chat,
        DoctorCheck::Companions,
    ];

    /// Its name in the events stream.
    pub fn name(self) -> &'static str {
        match self {
            DoctorCheck::CCompiler => "c-compiler",
            DoctorCheck::MemoryChecks => "memory-checks",
            DoctorCheck::Rust => "rust",
            DoctorCheck::Together => "c-and-rust",
            DoctorCheck::Nm => "nm",
            DoctorCheck::SafetyBox => "safety-box",
            DoctorCheck::Chat => "chat",
            DoctorCheck::Companions => "cockpit",
        }
    }

    /// Whether a migration cannot run without it (the first five).
    pub fn required(self) -> bool {
        matches!(
            self,
            DoctorCheck::CCompiler
                | DoctorCheck::MemoryChecks
                | DoctorCheck::Rust
                | DoctorCheck::Together
                | DoctorCheck::Nm
        )
    }
}

/// Which step of a probe a failure happened at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Asking the program its version (`<program> --version`).
    Version(String),
    /// Compiling the small C program.
    Build,
    /// Building the small Rust library as the judge builds a piece.
    RustBuild,
    /// Linking the C program with the Rust library.
    Link,
    /// Running the built program.
    Run,
    /// The program ran, but printed something else than `expected`.
    Output {
        /// What it should have printed (one line, no newline).
        expected: String,
    },
}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// It works; what it said (a version line, raw; may be empty).
    Works(String),
    /// The program is not on the `PATH` a run gets.
    NotFound(String),
    /// It ran and failed at `step`; `printed` is what it printed (raw,
    /// bounded by the runner, not yet made safe to show).
    Failed {
        /// Where it failed.
        step: Step,
        /// What it printed.
        printed: String,
    },
    /// The small program was not run, or its run came to nothing that says
    /// anything of this computer's tools: the harness could not do its own
    /// part. Why, and what to do about it, in the harness's words (raw, whole).
    NoRun(String),
    /// It did not end within the runner's time limit at `step`.
    TimedOut {
        /// Where.
        step: Step,
        /// The limit, in seconds.
        secs: u64,
    },
    /// The Rust toolchain the harness pins its builds to is not installed
    /// (its name).
    NoToolchain(String),
    /// Not run: it needs these earlier checks, which did not pass.
    NotChecked(Vec<DoctorCheck>),
    /// The safety box: on (`true`) or not available.
    SafetyBox(bool),
    /// `harness-tui` and `harness-mcp`, in that order.
    Companions(Vec<Companion>),
}

/// One of the two other programs of RuHarness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Companion {
    /// `harness-tui` or `harness-mcp`.
    pub program: &'static str,
    /// What was found.
    pub state: CompanionState,
}

/// How one of the other programs stands against this `harness`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompanionState {
    /// Neither next to this `harness` nor on `PATH`.
    NotFound,
    /// Found, and not older than this `harness` (and, for `harness-mcp`,
    /// saying the same version).
    Same,
    /// Found, but its file is older than this `harness`'s: built before it.
    BuiltBefore,
    /// Found, but it says another version (what it said).
    OtherVersion(String),
}

/// One check's finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The check.
    pub check: DoctorCheck,
    /// What it found.
    pub found: Found,
}

/// What the check-up is told about the `harness` running it.
#[derive(Debug, Clone, Copy)]
pub struct DoctorOptions<'a> {
    /// This `harness`'s own file (the other programs are looked for next
    /// to it first), when known.
    pub exe: Option<&'a Path>,
    /// This `harness`'s version (`harness-mcp --version` should say it).
    pub version: &'a str,
}

/// A finished check-up.
#[derive(Debug, Clone)]
pub struct CheckUp {
    /// One finding per check, in [`DoctorCheck::ALL`]'s order.
    pub findings: Vec<Finding>,
    /// The folder it worked in, removed by now.
    pub scratch: PathBuf,
}

/// How long an outside program (`claude`, `harness-mcp`) may take to say
/// its version: the cockpit's own wait for `claude --version` and then some.
const OUTSIDE_WAIT: Duration = Duration::from_secs(10);

/// The tools the probes run, as every judge run's allowlist names them.
const DOCTOR_TOOLS: [&str; 4] = ["cc", "cargo", "rustc", "nm"];

/// The small C program the memory checks are tried on: it allocates,
/// copies, measures and frees, all within bounds.
const MEMCHECK_C: &str = "#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(void) {
    char *p = malloc(16);
    if (!p) return 1;
    strcpy(p, \"memory checks\");
    printf(\"%s %d\\n\", p, (int)strlen(p) * 2);
    free(p);
    return 0;
}
";

/// What [`MEMCHECK_C`] prints.
const MEMCHECK_OUT: &str = "memory checks 26";

/// The small Rust library: one C-callable function.
const TOGETHER_RS: &str = "#[no_mangle]
pub extern \"C\" fn ruharness_doctor_add(a: i32, b: i32) -> i32 {
    a + b
}
";

/// Its manifest, shaped as a piece's: a static library, its own workspace,
/// `panic = \"abort\"` in release.
const TOGETHER_TOML: &str = "[package]
name = \"ruharness_doctor\"
version = \"0.1.0\"
edition = \"2021\"

[lib]
crate-type = [\"staticlib\"]
path = \"src/lib.rs\"

[profile.release]
panic = \"abort\"

[workspace]
";

/// The C program that calls the Rust library.
const TOGETHER_C: &str = "#include <stdio.h>
int ruharness_doctor_add(int a, int b);
int main(void) {
    printf(\"2 + 3 = %d\\n\", ruharness_doctor_add(2, 3));
    return 0;
}
";

/// What [`TOGETHER_C`] prints.
const TOGETHER_OUT: &str = "2 + 3 = 5";

/// Look at this computer: every check of [`DoctorCheck::ALL`], each probe
/// under the runner's time limit. Changes nothing on the computer and
/// leaves no file behind. `Err` only when the check-up cannot be set up
/// (no home folder, no temporary folder) or the harness is interrupted.
pub fn check_computer(options: &DoctorOptions<'_>) -> Result<CheckUp, Error> {
    check_with(
        options,
        Duration::from_secs(exec::DEFAULT_TIMEOUT_SECS),
        OUTSIDE_WAIT,
    )
}

/// [`check_computer`] with the time limits given (tests).
pub(crate) fn check_with(
    options: &DoctorOptions<'_>,
    timeout: Duration,
    outside_wait: Duration,
) -> Result<CheckUp, Error> {
    let scratch = Scratch::create()?;
    let dir = scratch.path().to_path_buf();
    let findings = probe_all(options, &dir, timeout, outside_wait)?;
    drop(scratch);
    Ok(CheckUp {
        findings,
        scratch: dir,
    })
}

/// Every probe, in order, working in `dir` (fresh, canonical).
fn probe_all(
    options: &DoctorOptions<'_>,
    dir: &Path,
    timeout: Duration,
    outside_wait: Duration,
) -> Result<Vec<Finding>, Error> {
    // Only the harness's own few lines are built and run here, never a
    // project's or a model's code: that is why the check-up needs no
    // --allow-unsandboxed where this computer has no safety box. Where it
    // has one, the probes run inside it all the same, as a real run would.
    let host = match sandbox::sandbox_mode() {
        "sandbox-exec" => Some(HostDirs::from_env()?),
        _ => None,
    };
    let tmp = make_dir(&dir.join("tmp"))?;
    let profile = match &host {
        Some(host) => Some(sandbox::render_profile(&ProfileSpec {
            host,
            target_root: dir,
            write_dirs: std::slice::from_ref(&dir.to_path_buf()),
            write_files: &[],
        })?),
        None => None,
    };
    let mut runner = Runner::new(
        dir,
        DOCTOR_TOOLS.iter().map(|t| (*t).to_string()).collect(),
        timeout,
        profile.clone(),
    )?;
    // The compiler's own temporary files go in the check-up's folder too.
    runner.tool_tmpdir = Some(tmp);
    let probe = Probe {
        runner: &runner,
        host: host.as_ref(),
        dir,
        profile: profile.as_deref(),
    };

    let cc = probe.version("cc")?;
    let rust = probe.rust()?;
    let cc_ok = matches!(cc, Found::Works(_));
    let rust_ok = matches!(rust, Found::Works(_));

    let mut artifact: Option<PathBuf> = None;
    let memory = if cc_ok {
        probe.memory_checks(&mut artifact)?
    } else {
        Found::NotChecked(vec![DoctorCheck::CCompiler])
    };
    let together = match (cc_ok, rust_ok) {
        (true, true) => probe.together(&mut artifact)?,
        (false, true) => Found::NotChecked(vec![DoctorCheck::CCompiler]),
        (true, false) => Found::NotChecked(vec![DoctorCheck::Rust]),
        (false, false) => Found::NotChecked(vec![DoctorCheck::CCompiler, DoctorCheck::Rust]),
    };
    let nm = probe.nm(artifact.as_deref())?;
    let safety = Found::SafetyBox(host.is_some());
    let chat = chat(dir, outside_wait)?;
    let companions = Found::Companions(companions(options, dir, outside_wait)?);

    Ok(DoctorCheck::ALL
        .iter()
        .zip([cc, memory, rust, together, nm, safety, chat, companions])
        .map(|(check, found)| Finding {
            check: *check,
            found,
        })
        .collect())
}

/// What every probe shares.
struct Probe<'a> {
    /// The harness's runner over the check-up's folder.
    runner: &'a Runner,
    /// The host folders, when this computer has a safety box.
    host: Option<&'a HostDirs>,
    /// The check-up's folder.
    dir: &'a Path,
    /// The tool profile, when this computer has a safety box.
    profile: Option<&'a str>,
}

impl Probe<'_> {
    /// `<program> --version` as a tool run: [`Found::Works`] with its
    /// first non-empty stdout line, or what went wrong.
    fn version(&self, program: &str) -> Result<Found, Error> {
        if program_on_path(program, &self.runner.root).is_none() {
            return Ok(Found::NotFound(program.to_string()));
        }
        let argv = [program.to_string(), "--version".to_string()];
        Ok(
            match self.tool(&argv, Step::Version(program.to_string()))? {
                Ok(stdout) => Found::Works(first_line(&stdout)),
                Err(found) => found,
            },
        )
    }

    /// Rust: cargo, then rustc, both under the pinned toolchain.
    fn rust(&self) -> Result<Found, Error> {
        let cargo = match self.version("cargo")? {
            Found::Works(line) => line,
            other => return Ok(other),
        };
        let rustc = match self.version("rustc")? {
            Found::Works(line) => line,
            other => return Ok(other),
        };
        Ok(Found::Works(format!(
            "{}, {}",
            short_version(&cargo),
            short_version(&rustc)
        )))
    }

    /// The memory checks: [`MEMCHECK_C`] built with the judge's sanitizer
    /// flags and run clean. The built program is kept in `artifact` for
    /// `nm`.
    fn memory_checks(&self, artifact: &mut Option<PathBuf>) -> Result<Found, Error> {
        let src = self.dir.join("memcheck.c");
        write(&src, MEMCHECK_C)?;
        let bin = self.dir.join("memcheck");
        let mut argv = vec!["cc".to_string(), crate::FP_CONTRACT_OFF.to_string()];
        argv.extend(crate::SANITIZER_FLAGS.iter().map(|f| (*f).to_string()));
        argv.extend(["-o".to_string(), crate::path_str(&bin)?.to_string()]);
        argv.push(crate::path_str(&src)?.to_string());
        if let Err(found) = self.tool(&argv, Step::Build)? {
            return Ok(found);
        }
        *artifact = Some(bin.clone());
        self.run(&bin, MEMCHECK_OUT)
    }

    /// C and Rust together: the library built as the judge builds a piece
    /// ([`crate::build_staticlib`]: `cargo build --release --offline`,
    /// never trusting cargo's dates), linked into [`TOGETHER_C`], run.
    fn together(&self, artifact: &mut Option<PathBuf>) -> Result<Found, Error> {
        let crate_dir = self.dir.join("rust");
        write(&crate_dir.join("Cargo.toml"), TOGETHER_TOML)?;
        write(&crate_dir.join("src").join("lib.rs"), TOGETHER_RS)?;
        let target_dir = crate::prepare_target_dir(&crate_dir)?;
        let lib = match crate::build_staticlib(self.runner, self.profile, &crate_dir, &target_dir) {
            Ok(lib) => lib,
            Err(Error::Interrupted) => return Err(Error::Interrupted),
            Err(e) => {
                let text = e.to_string();
                return Ok(match timed_out_secs(&text) {
                    Some(secs) => Found::TimedOut {
                        step: Step::RustBuild,
                        secs,
                    },
                    None => Found::Failed {
                        step: Step::RustBuild,
                        printed: without_command_line(&text),
                    },
                });
            }
        };
        *artifact = Some(lib.clone());
        let src = self.dir.join("together.c");
        write(&src, TOGETHER_C)?;
        let bin = self.dir.join("together");
        let argv = vec![
            "cc".to_string(),
            crate::FP_CONTRACT_OFF.to_string(),
            "-O2".to_string(),
            "-o".to_string(),
            crate::path_str(&bin)?.to_string(),
            crate::path_str(&src)?.to_string(),
            crate::path_str(&lib)?.to_string(),
        ];
        if let Err(found) = self.tool(&argv, Step::Link)? {
            return Ok(found);
        }
        self.run(&bin, TOGETHER_OUT)
    }

    /// `nm` as the judge runs it, on what the check-up built (the Rust
    /// library, else the memory checks' program); with nothing built,
    /// `nm --version`.
    fn nm(&self, artifact: Option<&Path>) -> Result<Found, Error> {
        if program_on_path("nm", &self.runner.root).is_none() {
            return Ok(Found::NotFound("nm".to_string()));
        }
        let argv = match artifact {
            Some(file) => crate::symbols::nm_argv(crate::path_str(file)?),
            None => vec!["nm".to_string(), "--version".to_string()],
        };
        Ok(match self.tool(&argv, Step::Version("nm".to_string()))? {
            Ok(_) => Found::Works(String::new()),
            Err(found) => found,
        })
    }

    /// Run an allowlisted tool: its stdout, or the finding that says what
    /// went wrong at `step`. `Err` only when the harness is interrupted.
    fn tool(&self, argv: &[String], step: Step) -> Result<Result<Vec<u8>, Found>, Error> {
        let out = match self.runner.tool_run(argv) {
            Ok(out) => out,
            Err(Error::Interrupted) => return Err(Error::Interrupted),
            Err(e) => {
                return Ok(Err(Found::Failed {
                    step,
                    printed: e.to_string(),
                }))
            }
        };
        let program = argv.first().map(String::as_str).unwrap_or_default();
        Ok(match out.end {
            ChildEnd::Exited(status) if status.success() => Ok(out.stdout),
            ChildEnd::Exited(_) => match exec::missing_toolchain(&out.stderr) {
                Some(name) if matches!(program, "cargo" | "rustc") => Err(Found::NoToolchain(name)),
                _ => Err(Found::Failed {
                    step,
                    printed: printed(&out.stdout, &out.stderr),
                }),
            },
            ChildEnd::TimedOut => Err(Found::TimedOut {
                step,
                secs: self.runner.timeout.as_secs(),
            }),
            ChildEnd::OutputOverflow => Err(Found::Failed {
                step,
                printed: format!("it printed more than {} bytes", self.runner.max_output),
            }),
        })
    }

    /// Run the built program `bin` as a built program runs (the run
    /// profile, only `PATH` and `TMPDIR`, a fresh folder): it must exit 0
    /// and print exactly `expected` and a newline.
    fn run(&self, bin: &Path, expected: &str) -> Result<Found, Error> {
        let run_dir = make_dir(&self.dir.join(format!(
            "run-{}",
            bin.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        )))?;
        let profile = match self.host {
            Some(host) => Some(sandbox::render_run_profile(&RunSpec {
                host,
                target_root: self.dir,
                bin,
                read_files: &[],
                tmpdir: &run_dir,
            })?),
            None => None,
        };
        let failed = |e: Error| match e {
            Error::Interrupted => Err(Error::Interrupted),
            // The judge would stop here too: that is a finding, and none about
            // the tools.
            e => Ok(Found::NoRun(e.to_string())),
        };
        let fence = match (profile, self.host) {
            (Some(profile), Some(host)) => match Fence::new(profile, host, &run_dir) {
                Ok(fence) => Some(fence),
                Err(e) => return failed(e),
            },
            _ => None,
        };
        let env = [("TMPDIR", run_dir.as_os_str())];
        let bin = crate::path_str(bin)?;
        let ran = self
            .runner
            .test_program(bin, &[], fence.as_ref(), &env, &run_dir);
        let out = match ran {
            Ok(Ok(out)) => out,
            Ok(Err(why)) => {
                return Ok(Found::NoRun(format!(
                    "the small program could not be run: {why}. Run this again; if it says the \
                     same, that is what to put right"
                )))
            }
            Err(e) => return failed(e),
        };
        Ok(match out.end {
            ChildEnd::Exited(status)
                if status.success() && out.stdout == format!("{expected}\n").as_bytes() =>
            {
                Found::Works(String::new())
            }
            ChildEnd::Exited(status) if status.success() => Found::Failed {
                step: Step::Output {
                    expected: expected.to_string(),
                },
                printed: String::from_utf8_lossy(&out.stdout).into_owned(),
            },
            ChildEnd::Exited(status) => Found::Failed {
                step: Step::Run,
                printed: match printed(&out.stdout, &out.stderr) {
                    p if p.trim().is_empty() => format!("it ended with {status}"),
                    p => p,
                },
            },
            ChildEnd::TimedOut => Found::TimedOut {
                step: Step::Run,
                secs: self.runner.timeout.as_secs(),
            },
            ChildEnd::OutputOverflow => Found::Failed {
                step: Step::Run,
                printed: format!("it printed more than {} bytes", self.runner.max_output),
            },
        })
    }
}

/// The chat's program: `claude` on `PATH`, found as the cockpit finds it
/// (absolute entries only, an executable file), and `claude --version`.
fn chat(dir: &Path, wait: Duration) -> Result<Found, Error> {
    let Some(claude) = program_on_path("claude", dir) else {
        return Ok(Found::NotFound("claude".to_string()));
    };
    outside_version(&claude, "claude", dir, wait).map(|r| match r {
        Ok(line) => Found::Works(line),
        Err(found) => found,
    })
}

/// `harness-tui` and `harness-mcp`: next to this `harness`, else on
/// `PATH`; each found one is compared with this `harness` by its file's
/// date, and `harness-mcp` also by the version it says. (`harness-tui`
/// has no `--version`.)
fn companions(
    options: &DoctorOptions<'_>,
    dir: &Path,
    wait: Duration,
) -> Result<Vec<Companion>, Error> {
    let exe = options.exe.and_then(|e| e.canonicalize().ok());
    let mut out = Vec::new();
    for program in ["harness-tui", "harness-mcp"] {
        let found = exe
            .as_deref()
            .and_then(Path::parent)
            .map(|d| d.join(program))
            .filter(|p| executable(p))
            .and_then(|p| p.canonicalize().ok())
            .or_else(|| program_on_path(program, dir));
        let state = match found {
            None => CompanionState::NotFound,
            Some(path) if built_before(&path, exe.as_deref()) => CompanionState::BuiltBefore,
            Some(path) if program == "harness-mcp" => {
                let expected = format!("harness-mcp {}", options.version);
                match outside_version(&path, program, dir, wait)? {
                    Ok(line) if line == expected => CompanionState::Same,
                    Ok(line) => CompanionState::OtherVersion(line),
                    Err(_) => CompanionState::OtherVersion(String::new()),
                }
            }
            Some(_) => CompanionState::Same,
        };
        out.push(Companion { program, state });
    }
    Ok(out)
}

/// Whether `path`'s file is older than this `harness`'s (`exe`).
fn built_before(path: &Path, exe: Option<&Path>) -> bool {
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    match (modified(path), exe.and_then(modified)) {
        (Some(theirs), Some(ours)) => theirs < ours,
        _ => false,
    }
}

/// `<path> --version` for a program that is not a tool of the judge (the
/// person's own `claude`, RuHarness's own `harness-mcp`): through the
/// runner's spawn (scrubbed environment, its own process group, bounded
/// capture) with the tool environment, outside the safety box — the tool
/// profile hides the home folder, where these programs live — for at most
/// `wait`. Its first non-empty line of either stream, or what went wrong.
fn outside_version(
    path: &Path,
    program: &str,
    dir: &Path,
    wait: Duration,
) -> Result<Result<String, Found>, Error> {
    let step = Step::Version(program.to_string());
    let argv = [crate::path_str(path)?.to_string(), "--version".to_string()];
    let mut cmd = exec::scrubbed_command(&argv, exec::TOOL_ENV, dir)?;
    if let Some(p) = exec::child_path(std::env::var_os("PATH"), dir) {
        cmd.env("PATH", p);
    }
    let out = match exec::run_with_timeout(cmd, program, wait, 64 * 1024, true, exec::Wait::Built) {
        Ok(out) => out,
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Err(e) => {
            return Ok(Err(Found::Failed {
                step,
                printed: e.to_string(),
            }))
        }
    };
    Ok(match out.end {
        ChildEnd::Exited(status) if status.success() => {
            let line = first_line(&out.stdout);
            Ok(if line.is_empty() {
                first_line(&out.stderr)
            } else {
                line
            })
        }
        ChildEnd::Exited(_) | ChildEnd::OutputOverflow => Err(Found::Failed {
            step,
            printed: printed(&out.stdout, &out.stderr),
        }),
        ChildEnd::TimedOut => Err(Found::TimedOut {
            step,
            secs: wait.as_secs(),
        }),
    })
}

/// `name` on the `PATH` a child gets ([`exec::child_path`] against
/// `root`): absolute entries only, an executable file, canonical.
fn program_on_path(name: &str, root: &Path) -> Option<PathBuf> {
    let path = exec::child_path(std::env::var_os("PATH"), root)?;
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|p| executable(p))
        .and_then(|p| p.canonicalize().ok())
}

/// A regular file someone may execute.
fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// The first non-empty line of `bytes`, trimmed (raw: the words make it
/// safe to show).
fn first_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// `cargo 1.91.0 (ea2d97820 2025-10-10)` → `cargo 1.91.0`.
fn short_version(line: &str) -> String {
    line.split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a failed child printed: its stderr, else its stdout, bounded.
fn printed(stdout: &[u8], stderr: &[u8]) -> String {
    let pick = if String::from_utf8_lossy(stderr).trim().is_empty() {
        stdout
    } else {
        stderr
    };
    exec::stderr_excerpt(pick)
}

/// A tool error's text without its first line when that line is the
/// command line the runner quotes (`` `cargo build …` failed (…):``): the
/// rest is what the tool printed.
fn without_command_line(text: &str) -> String {
    match text.split_once('\n') {
        Some((first, rest)) if first.starts_with('`') => rest.to_string(),
        _ => text.to_string(),
    }
}

/// The seconds of a runner's "timed out after Ns" error, if it is one.
fn timed_out_secs(text: &str) -> Option<u64> {
    let rest = text.split("timed out after ").nth(1)?;
    rest.split('s').next()?.parse().ok()
}

/// Write `text` to `path`, making its folder.
fn write(path: &Path, text: &str) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    std::fs::write(path, text).map_err(|e| Error::io(path, e))
}

/// Make the folder `path` (its parent exists) and return it.
fn make_dir(path: &Path) -> Result<PathBuf, Error> {
    std::fs::create_dir(path).map_err(|e| Error::io(path, e))?;
    Ok(path.to_path_buf())
}

/// The check-up's own fresh folder under the system's temporary folder
/// (only the person can read it), registered for the signal's cleanup and
/// removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    /// Make a fresh `ruharness-doctor-<pid>-<n>` folder.
    fn create() -> Result<Scratch, Error> {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let base_raw = std::env::temp_dir();
        let base = base_raw
            .canonicalize()
            .map_err(|e| Error::io(&base_raw, e))?;
        crate::featuremap::make_live_dir(|| {
            for _ in 0..1000 {
                let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let dir = base.join(format!("ruharness-doctor-{}-{n}", std::process::id()));
                let made = {
                    let mut builder = std::fs::DirBuilder::new();
                    #[cfg(unix)]
                    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
                    builder.create(&dir)
                };
                match made {
                    Ok(()) => return Ok(dir),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(Error::io(&dir, e)),
                }
            }
            Err(Error::Invariant(format!(
                "could not make a fresh folder for the check-up under {}",
                base.display()
            )))
        })
        .map(Scratch)
    }

    /// The folder.
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        crate::featuremap::drop_live_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This computer has everything (the harness's own tests need it): every
    /// required check is ok, the safety box is said as `sandbox_mode` says,
    /// and the folder it worked in is gone afterwards.
    #[test]
    fn this_computer_has_what_a_migration_needs_and_nothing_is_left() {
        let started = std::time::Instant::now();
        let up = check_computer(&DoctorOptions {
            exe: None,
            version: "0.1.0",
        })
        .expect("the check-up runs");
        let checks: Vec<DoctorCheck> = up.findings.iter().map(|f| f.check).collect();
        assert_eq!(checks, DoctorCheck::ALL);
        for finding in up.findings.iter().filter(|f| f.check.required()) {
            assert!(matches!(finding.found, Found::Works(_)), "{:?}", finding);
        }
        let Found::Works(cc) = &up.findings[0].found else {
            unreachable!()
        };
        assert!(!cc.is_empty());
        let Found::Works(rust) = &up.findings[2].found else {
            unreachable!()
        };
        assert!(
            rust.starts_with("cargo ") && rust.contains(", rustc "),
            "{rust}"
        );
        assert_eq!(
            up.findings[5].found,
            Found::SafetyBox(sandbox::sandbox_mode() == "sandbox-exec")
        );
        assert!(!up.scratch.exists(), "{}", up.scratch.display());
        assert!(!crate::featuremap::is_live_dir(&up.scratch));
        // A few seconds on a warm machine; generous for a loaded one.
        assert!(started.elapsed() < Duration::from_secs(90));
    }

    /// A probe that does not end within the runner's limit is a finding
    /// (MISSING on the screen), never a hang.
    #[test]
    fn a_hung_tool_ends_as_a_finding_within_the_limit() {
        let dir = Scratch::create().expect("folder");
        let runner = Runner::new(
            dir.path(),
            vec!["sleep".into()],
            Duration::from_secs(1),
            None,
        )
        .expect("runner");
        let probe = Probe {
            runner: &runner,
            host: None,
            dir: dir.path(),
            profile: None,
        };
        let started = std::time::Instant::now();
        let found = probe
            .tool(&["sleep".to_string(), "30".to_string()], Step::Build)
            .expect("not interrupted");
        assert_eq!(
            found,
            Err(Found::TimedOut {
                step: Step::Build,
                secs: 1
            })
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// The same for an outside program's `--version`.
    #[test]
    fn a_hung_outside_program_ends_as_a_finding() {
        let dir = Scratch::create().expect("folder");
        let script = dir.path().join("slow");
        write(&script, "#!/bin/sh\nsleep 30\n").expect("script");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
                .expect("mode");
        }
        let started = std::time::Instant::now();
        let found = outside_version(&script, "claude", dir.path(), Duration::from_secs(1))
            .expect("not interrupted");
        assert_eq!(
            found,
            Err(Found::TimedOut {
                step: Step::Version("claude".to_string()),
                secs: 1
            })
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// A small program that the harness could not run says nothing of the
    /// compiler: the finding is the harness's own words, whole, whether the
    /// helper that runs it could not be made ready or it was not started.
    #[test]
    fn a_small_program_that_was_not_run_is_said_so_with_the_cause() {
        let dir = Scratch::create().expect("folder");
        let runner = Runner {
            cwd: dir.path().to_path_buf(),
            work: dir.path().to_path_buf(),
            root: dir.path().to_path_buf(),
            allowlist: Vec::new(),
            timeout: Duration::from_secs(20),
            max_output: 1 << 20,
            tool_profile: None,
            tool_tmpdir: None,
        };
        let found = |host, name: &str| {
            let probe = Probe {
                runner: &runner,
                host,
                dir: dir.path(),
                profile: None,
            };
            let found = probe.run(&dir.path().join(name), "anything");
            match found.expect("a finding") {
                Found::NoRun(why) => why,
                other => panic!("{other:?}"),
            }
        };
        let why = found(None, "not-there");
        assert!(
            why.starts_with("the small program could not be run: spawning `")
                && why.contains("No such file or directory")
                && why.ends_with("Run this again; if it says the same, that is what to put right"),
            "{why}"
        );
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let Some(home) = crate::testutil::TempDir::a_home("doctor-no-run") else {
            return;
        };
        let host = HostDirs::of_a_new_home(home.path());
        let cache = host.perf_cache.parent().expect("the cache folder");
        std::fs::create_dir_all(cache).expect("folder");
        std::fs::set_permissions(cache, std::os::unix::fs::PermissionsExt::from_mode(0o775))
            .expect("mode");
        let why = found(Some(&host), "not-there-either");
        assert!(
            why.starts_with(&format!(
                "no test program was run, for the small helper that runs test programs cannot \
                 be made ready: {} can be written by others than you (its mode is 775), ",
                cache.display()
            )) && why.ends_with(". Put that right, then run this again"),
            "{why}"
        );
    }

    #[test]
    fn version_lines_and_tool_errors_are_read_plainly() {
        assert_eq!(
            short_version("cargo 1.91.0 (ea2d97820 2025-10-10)"),
            "cargo 1.91.0"
        );
        assert_eq!(
            first_line(b"\n  Apple clang 17\nTarget: x\n"),
            "Apple clang 17"
        );
        assert_eq!(
            without_command_line("`cargo build --x` failed (exit status: 101):\nerror: boom"),
            "error: boom"
        );
        assert_eq!(without_command_line("plain words"), "plain words");
        assert_eq!(
            timed_out_secs("`cargo build` timed out after 120s"),
            Some(120)
        );
        assert_eq!(timed_out_secs("error: boom"), None);
        assert_eq!(printed(b"out", b"  \n"), "out");
        assert_eq!(printed(b"out", b"err"), "err");
    }
}
