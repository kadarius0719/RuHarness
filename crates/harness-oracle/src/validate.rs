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
use harness_core::grants::DriverGrant;
use harness_core::hash;
use harness_core::timings::{RunTimes, Stopwatch};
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

/// `-c` and [`STRICT_FLAGS`]: how the driver's object is compiled.
fn strict_cflags() -> Vec<String> {
    std::iter::once("-c")
        .chain(STRICT_FLAGS)
        .map(str::to_string)
        .collect()
}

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
    validate_driver_timed(target, unit, driver).map(|(v, _)| v)
}

/// [`validate_driver`], and beside its record where the run's time went:
/// each check by wall clock, with its stretches. The times are never part
/// of the record, which is stored and compared.
pub fn validate_driver_timed(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
) -> Result<(DriverValidation, RunTimes), Error> {
    validate_driver_pinned(target, unit, driver).map(|(v, times, _)| (v, times))
}

/// What a GREEN validation saw beside its record, and never stored: the
/// digest of the test program's object as the first check compiled it, and
/// what its -O2 program printed and left on the run every later check
/// compared against. [`check_in_place_timed`] holds a copy of the same file
/// in another folder to it.
#[derive(Debug, Clone)]
pub struct Pinned {
    /// Digest of `driver.o` (the strict compile of the first check).
    driver_object: String,
    /// The pinned run of the -O2 program.
    run: DriverRun,
}

/// [`validate_driver_timed`], and, when the record is green, what it
/// pinned ([`Pinned`]); `None` for every other record.
pub fn validate_driver_pinned(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
) -> Result<(DriverValidation, RunTimes, Option<Pinned>), Error> {
    let scrubber = Scrubber::from_env(&target.root);
    let mut watch = Stopwatch::start();
    let (validation, pinned) =
        run(target, unit, driver, &scrubber, &mut watch).map_err(|e| scrubber.scrub_error(e))?;
    Ok((validation, watch.finish(), pinned))
}

/// What [`check_in_place_timed`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InPlace {
    /// The same file, the same inputs, the same first three checks, the
    /// same output and the same object as the green validation it was held
    /// to: that validation's record holds where the file now lives.
    Same,
    /// Something differs: only a full validation can say.
    Differs(Difference),
}

/// What differed, in the order [`check_in_place_timed`] looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difference {
    /// The earlier record is not a green record of this unit.
    NotGreen,
    /// The file's bytes are not the ones the earlier validation checked.
    File,
    /// Another input: the unit's C, the C of the pieces it calls, the
    /// compiler, the sandbox, the flags, the grants, or the policy.
    Inputs,
    /// A file an `#include "…"` of the test program names lies beside it
    /// where it now lives: the compiler looks there first, so every build
    /// of it there (the -O0 and sanitizer builds too, which compile its
    /// source again with other flags) may read other text than beside the
    /// candidate.
    Beside,
    /// The build, the shape or the symbols check said something else.
    Checks,
    /// The program printed or left something else, or its run failed.
    Output,
    /// The test program's object is not byte for byte the one checked.
    Object,
}

/// Hold the test program at `driver` (just copied there from the candidate
/// `earlier` judged) to `earlier`, a GREEN validation made in this same run,
/// and `pinned`, what that validation saw: compute every input as
/// [`validate_driver`] records it, run its first three checks
/// (`driver-build`, `driver-shape`, `symbols-called`) exactly as it does,
/// run the -O2 program once, and compare. [`InPlace::Same`] only when the
/// inputs and the policy equal `earlier`'s, no name a quoted `#include` of
/// the test program spells (in any `#if` branch) exists beside it where it
/// now lives (file, folder or link), the three checks equal
/// `earlier`'s first three, the run printed and left exactly the pinned run,
/// and the object is byte for byte the one `earlier` linked into every
/// later build. Then the trial changes, the -O0 build, the sanitizer build
/// and the repeated runs would be held to the same object and the same
/// pinned output, and `earlier` is the record. Builds in
/// `migration/build/<unit>/dv/`, as a validation does. `Err` as
/// [`validate_driver`]'s.
pub fn check_in_place_timed(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
    earlier: &DriverValidation,
    pinned: &Pinned,
) -> Result<(InPlace, RunTimes), Error> {
    let scrubber = Scrubber::from_env(&target.root);
    let mut watch = Stopwatch::start();
    let found = in_place(target, unit, driver, earlier, pinned, &scrubber, &mut watch)
        .map_err(|e| scrubber.scrub_error(e))?;
    Ok((found, watch.finish()))
}

/// The check's name in the times of [`check_in_place_timed`] for its run.
const ONE_RUN: &str = "one run";

fn in_place(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
    earlier: &DriverValidation,
    pinned: &Pinned,
    scrubber: &Scrubber,
    watch: &mut Stopwatch,
) -> Result<InPlace, Error> {
    watch.check(crate::SET_UP);
    if !earlier.green || earlier.unit != unit.id {
        return Ok(InPlace::Differs(Difference::NotGreen));
    }
    let policy = target.config.driver_policy().map_err(Error::InvalidPlan)?;
    let setup = Setup::new(target, unit, driver)?;
    if setup.inputs.driver != earlier.inputs.driver {
        return Ok(InPlace::Differs(Difference::File));
    }
    if setup.inputs != earlier.inputs || policy != earlier.policy {
        return Ok(InPlace::Differs(Difference::Inputs));
    }
    if names_beside(&setup.driver)? {
        return Ok(InPlace::Differs(Difference::Beside));
    }
    let ctx = setup.ctx(target, unit);
    let mut checks = Vec::new();
    let built = ctx.first_checks(&mut checks, watch)?;
    for check in &mut checks {
        scrubber.scrub_check(check);
    }
    let Some(built) = built.filter(|_| earlier.checks.get(..checks.len()) == Some(&checks[..]))
    else {
        return Ok(InPlace::Differs(Difference::Checks));
    };
    watch.check(ONE_RUN);
    match ctx.confined.run_driver(&built.o2)? {
        Ok(run) if run.out == pinned.run.out && run.left.same_but_time(&pinned.run.left) => {}
        _ => return Ok(InPlace::Differs(Difference::Output)),
    }
    if hash::file_hash(&built.obj)? != pinned.driver_object {
        return Ok(InPlace::Differs(Difference::Object));
    }
    Ok(InPlace::Same)
}

/// Whether a name some quoted `#include` of the test program at `driver`
/// spells (as spelled, `sub/x.h` too; read from every `#if` branch by the
/// one include reader `harness scan` uses,
/// [`harness_core::sources::include_names`]) exists relative to its
/// folder: a file, a folder or a link, followed or not.
fn names_beside(driver: &Path) -> Result<bool, Error> {
    let source = std::fs::read(driver).map_err(|e| Error::io(driver, e))?;
    let folder = driver
        .parent()
        .ok_or_else(|| Error::Invariant(format!("{} has no folder", driver.display())))?;
    Ok(harness_core::sources::include_names(&source)
        .iter()
        .filter(|(_, quoted)| *quoted)
        .any(|(name, _)| std::fs::symlink_metadata(folder.join(name)).is_ok()))
}

fn run(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
    scrubber: &Scrubber,
    watch: &mut Stopwatch,
) -> Result<(DriverValidation, Option<Pinned>), Error> {
    watch.check(crate::SET_UP);
    let policy = target.config.driver_policy().map_err(Error::InvalidPlan)?;
    let setup = Setup::new(target, unit, driver)?;
    let ctx = setup.ctx(target, unit);
    let (mut checks, mutation, pinned) = ctx.checks(&policy, watch)?;
    for check in &mut checks {
        scrubber.scrub_check(check);
    }
    let validation = DriverValidation::new(
        unit.id.clone(),
        setup.inputs.clone(),
        policy,
        checks,
        mutation,
    );
    let pinned = pinned.filter(|_| validation.green);
    Ok((validation, pinned))
}

/// Everything a validation of `driver` is built from, and what its record
/// says it was bound to ([`DriverValidationInputs`]).
struct Setup {
    prep: Prep,
    /// The driver, canonical and inside the root.
    driver: PathBuf,
    inputs: DriverValidationInputs,
    /// The C files of the pieces the unit calls or needs (canonical).
    dep_c: Vec<PathBuf>,
    dep_needed: bool,
    driver_args: FileArgs,
    grant: DriverGrant,
}

impl Setup {
    /// Empty `migration/build/<unit>/dv/` and compute the inputs.
    fn new(target: &TargetContext, unit: &Unit, driver: &Path) -> Result<Setup, Error> {
        let prep = Prep::new(target, unit, "dv", Some(driver))?;
        let Some(driver) = prep.driver.clone() else {
            return Err(Error::Invariant(
                "internal: a driver validation without its driver".to_string(),
            ));
        };
        let unit_source =
            hash::file_set_hash_on_disk(&prep.root, &prep.facts.include_closure(&unit.files))?;
        let driver_digest = hash::file_hash(&driver)?;
        let cc_version = crate::tool_first_line(&prep.runner, &["cc", "--version"])?;
        // The pieces the unit calls, as their ORIGINAL C (validation holds
        // the driver to the C program; docs/BEYOND-LEAVES-DESIGN.md §2):
        // linked into every build, never mutated.
        let (dep_inputs, dep_needed) =
            original_c_deps(target, &prep.root, &prep.facts, unit, &prep.runner)?;
        let dep_c = crate::deps::link_paths(&dep_inputs);
        // A unit whose C opens files: its test program may make, read and
        // remove files in its run's own folder, and what a run leaves there
        // is compared — recorded as such. A unit handed a stream without
        // that grant: its test program makes the unit's streams in memory —
        // recorded too, after the observable entry. Every other unit's
        // record is unchanged.
        let grant = harness_core::grants::driver_grant(&prep.facts, unit);
        let mut toolchain = vec![
            cc_version,
            format!("sandbox: {}", sandbox::sandbox_mode()),
            crate::CFLAGS_TOOLCHAIN_ENTRY.to_string(),
            if grant == DriverGrant::Files {
                crate::OBSERVABLE_FILES_TOOLCHAIN_ENTRY
            } else {
                crate::OBSERVABLE_TOOLCHAIN_ENTRY
            }
            .to_string(),
        ];
        if grant == DriverGrant::Streams {
            toolchain.push(harness_core::driver::STREAMS_IN_MEMORY_TOOLCHAIN_ENTRY.to_string());
        }
        let inputs = DriverValidationInputs {
            unit_source,
            driver: driver_digest,
            toolchain,
            dependencies: crate::deps::records(&dep_inputs),
        };
        let driver_args = prep.base.unit_args(target, &prep.facts, unit)?;
        Ok(Setup {
            prep,
            driver,
            inputs,
            dep_c,
            dep_needed,
            driver_args,
            grant,
        })
    }

    fn ctx<'a>(&'a self, target: &'a TargetContext, unit: &'a Unit) -> Ctx<'a> {
        let prep = &self.prep;
        Ctx {
            target,
            unit,
            base: &prep.base,
            driver_args: &self.driver_args,
            driver: &self.driver,
            unit_c: &prep.unit_c,
            dep_c: &self.dep_c,
            dep_needed: self.dep_needed,
            dv: &prep.dir,
            runner: &prep.runner,
            confined: Confinement {
                runner: &prep.runner,
                host: prep.host.as_ref(),
                target_root: &prep.root,
            },
            facts: &prep.facts,
            grant: self.grant,
        }
    }
}

/// What every build of a unit's test program starts from: the oracle's
/// base, the unit's C files, the facts, a fresh artifact folder under the
/// unit's build folder, and a runner whose tool sandbox may write only
/// there.
struct Prep {
    base: Base,
    /// Canonical target root.
    root: PathBuf,
    /// `(repo-relative, canonical)` of the unit's `.c` files (never empty).
    unit_c: Vec<(String, PathBuf)>,
    facts: harness_core::Facts,
    /// The fresh artifact folder, canonical.
    dir: PathBuf,
    host: Option<HostDirs>,
    runner: Runner,
    /// The driver, canonical and inside the root, when one was given.
    driver: Option<PathBuf>,
}

impl Prep {
    /// Resolve and check everything, then empty
    /// `migration/build/<unit>/<dir_name>/` (stale artifacts must never
    /// count).
    fn new(
        target: &TargetContext,
        unit: &Unit,
        dir_name: &str,
        driver: Option<&Path>,
    ) -> Result<Prep, Error> {
        let base = Base::new(target, unit, &VALIDATE_TOOLS)?;
        let root = base.root.clone();
        let driver = match driver {
            Some(driver) => {
                let raw = if driver.is_absolute() {
                    driver.to_path_buf()
                } else {
                    root.join(driver)
                };
                Some(crate::inside(&unit.id, "driver", &raw, &root)?)
            }
            None => None,
        };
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

        let (_, build) = base.build_dirs(&unit.id)?;
        let raw = build.join(dir_name);
        if raw.exists() {
            let canon = crate::inside(&unit.id, "validation dir", &raw, &build)?;
            std::fs::remove_dir_all(&canon).map_err(|e| Error::io(&canon, e))?;
        }
        std::fs::create_dir_all(&raw).map_err(|e| Error::io(&raw, e))?;
        let dir = crate::inside(&unit.id, "validation dir", &raw, &build)?;

        let host = match sandbox::sandbox_mode() {
            "sandbox-exec" => Some(HostDirs::from_env()?),
            _ => None,
        };
        let tool_profile = match &host {
            Some(host) => Some(sandbox::render_profile(&ProfileSpec {
                host,
                target_root: &root,
                toolchain: true,
                write_dirs: std::slice::from_ref(&dir),
                write_files: &[],
            })?),
            None => None,
        };
        let runner = Runner::new(&root, base.allowlist.clone(), base.timeout, tool_profile)?;
        Ok(Prep {
            base,
            root,
            unit_c,
            facts,
            dir,
            host,
            runner,
            driver,
        })
    }
}

/// The pieces `unit` calls or needs, transitively, each as its ORIGINAL C
/// (no cargo runs), and whether one of them is linked only because the
/// unit needs a symbol it defines.
fn original_c_deps(
    target: &TargetContext,
    root: &Path,
    facts: &harness_core::Facts,
    unit: &Unit,
    runner: &Runner,
) -> Result<(Vec<crate::deps::Input>, bool), Error> {
    let plan = crate::deps::plan(
        target,
        root,
        facts,
        unit,
        harness_core::deps::Stand::OriginalC,
    )?;
    // Whether some piece is linked only because the unit needs a symbol
    // it defines: the checks' words then say "calls or needs".
    let needed = plan.has_needed_only();
    Ok((crate::deps::inputs(target, runner, &plan)?, needed))
}

/// The test program [`test_link`] links: it calls nothing, so only what the
/// piece's own C and the C of the pieces it calls need is asked of the link.
const EMPTY_TEST_PROGRAM: &str = "int main(void) { return 0; }\n";

/// The folder of [`test_link`]'s build, under `migration/build/<unit>/`.
const TEST_LINK_DIR: &str = "test-link";

/// How many missing names a refusal lists before "and N more".
const TEST_LINK_NAMES: usize = 3;

/// How long the quoted linker line of a refusal may be.
const TEST_LINK_LINE_CHARS: usize = 300;

/// Whether a piece links as its test program will be linked
/// ([`test_link`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestLink {
    /// It links: a test program can be asked for.
    Links,
    /// A C file did not compile as the test program's build compiles it:
    /// the compiler's first meaningful line (its first error when it names
    /// one), machine paths scrubbed. No test program could build either.
    DoesNotCompile(String),
    /// The link failed and the linker named what is missing (as the C
    /// spells the names, in first-seen order).
    Missing(Vec<String>),
    /// The link failed and no name could be read: the linker's first
    /// meaningful line, machine paths scrubbed.
    DoesNotLink(String),
}

impl TestLink {
    /// The one plain sentence that refuses to ask for `unit_id`'s test
    /// program, made safe for a terminal; `None` when nothing stands in the
    /// way ([`TestLink::Links`]).
    pub fn refusal(&self, unit_id: &str) -> Option<String> {
        let sentence = match self {
            TestLink::Links => return None,
            TestLink::DoesNotCompile(line) => format!(
                "`{unit_id}` cannot be tested yet: its C does not compile as its test builds it \
                 — {line}"
            ),
            TestLink::Missing(names) => format!(
                "`{unit_id}` cannot be tested yet: its C needs {}, which nothing its test links \
                 defines (its own files and the pieces it calls or needs)",
                name_list(names)
            ),
            TestLink::DoesNotLink(line) => format!(
                "`{unit_id}` cannot be tested yet: its C does not link with the pieces it calls or needs \
                 — {line}"
            ),
        };
        Some(
            sentence
                .chars()
                .map(|c| {
                    if harness_core::text::unsafe_to_show(c) {
                        '?'
                    } else {
                        c
                    }
                })
                .collect(),
        )
    }
}

/// `` `a` ``, `` `a` and `b` ``, `` `a`, `b` and `c` ``; past
/// [`TEST_LINK_NAMES`], `` `a`, `b`, `c` and N more ``.
fn name_list(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    if quoted.len() > TEST_LINK_NAMES {
        return format!(
            "{} and {} more",
            quoted[..TEST_LINK_NAMES].join(", "),
            quoted.len() - TEST_LINK_NAMES
        );
    }
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// What a failed link says, for [`TestLink`]: the missing names when the
/// linker names them, else its first meaningful line (the compiler
/// driver's own `cc failed (…)` line left out), cut to a sane length.
fn read_link_failure(words: &str) -> TestLink {
    let missing = crate::link_failure::read(words);
    if !missing.names.is_empty() {
        return TestLink::Missing(missing.names);
    }
    let line = words
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !crate::link_failure::is_driver_line(l))
        .unwrap_or("the linker said nothing more");
    TestLink::DoesNotLink(bounded(line))
}

/// What a failed compile says, for [`TestLink::DoesNotCompile`]: its first
/// line that names an error (`error:`), else its first meaningful line —
/// the compiler driver's own `cc failed (…)` line left out — cut to a sane
/// length.
fn read_compile_failure(words: &str) -> TestLink {
    let meaningful = || {
        words
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !crate::link_failure::is_driver_line(l))
    };
    let line = meaningful()
        .find(|l| l.contains("error:"))
        .or_else(|| meaningful().next())
        .unwrap_or("the compiler said nothing more");
    TestLink::DoesNotCompile(bounded(line))
}

/// `line` cut to [`TEST_LINK_LINE_CHARS`] chars, `…` marking a cut.
fn bounded(line: &str) -> String {
    match line.char_indices().nth(TEST_LINK_LINE_CHARS) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

/// Link `unit` exactly as its test program will be linked in
/// [`validate_driver`] — its own C files and the ORIGINAL C of every piece
/// it calls, with the same compiler, flags, include folders and sandbox —
/// but with a harness-written test program that does nothing
/// ([`EMPTY_TEST_PROGRAM`]). Run before a model is asked for a test
/// program: a piece whose C needs what nothing in that link defines (a
/// variable another piece defines) can never pass, whatever is written.
///
/// Builds in `migration/build/<unit>/test-link/` (made fresh). A C file
/// that does not compile is [`TestLink::DoesNotCompile`] (no test program
/// could build either); `Err` is kept for harness failures, as
/// [`validate_driver`]'s.
pub fn test_link(target: &TargetContext, unit: &Unit) -> Result<TestLink, Error> {
    let scrubber = Scrubber::from_env(&target.root);
    match link_empty_program(target, unit) {
        Ok(TestLink::DoesNotLink(line)) => Ok(TestLink::DoesNotLink(scrubber.apply(&line))),
        Ok(TestLink::DoesNotCompile(line)) => Ok(TestLink::DoesNotCompile(scrubber.apply(&line))),
        Ok(other) => Ok(other),
        Err(e) => Err(scrubber.scrub_error(e)),
    }
}

fn link_empty_program(target: &TargetContext, unit: &Unit) -> Result<TestLink, Error> {
    let prep = Prep::new(target, unit, TEST_LINK_DIR, None)?;
    let (dep_inputs, _) = original_c_deps(target, &prep.root, &prep.facts, unit, &prep.runner)?;
    let main = prep.dir.join("main.c");
    std::fs::write(&main, EMPTY_TEST_PROGRAM).map_err(|e| Error::io(&main, e))?;
    let main = crate::inside(&unit.id, "test program", &main, &prep.dir)?;
    // Each C file compiled alone with the arguments the test program's
    // build gives it ([`crate::build_driver`]): the program, a
    // harness-written file, with the driver's; every other its own.
    let mut sources = vec![(main, prep.base.unit_args(target, &prep.facts, unit)?)];
    let mut others: Vec<PathBuf> = Vec::new();
    let unit_paths = prep.unit_c.iter().map(|(_, p)| p.clone());
    for input in unit_paths.chain(crate::deps::link_paths(&dep_inputs)) {
        if input.extension().and_then(|e| e.to_str()) == Some("c") {
            let args = prep.base.file_args(&input)?;
            sources.push((input, args));
        } else {
            others.push(input);
        }
    }
    let compile = crate::perf::build::Compile {
        runner: &prep.runner,
        cflags: &[],
        strict: false,
    };
    let obj_dir = crate::perf::build::sub_folder(&prep.dir, "obj")?;
    let objects = match crate::perf::build::compile_objects_with(&compile, &sources, &obj_dir)? {
        Ok(objects) => objects,
        Err(words) => return Ok(read_compile_failure(&words)),
    };
    let mut inputs: Vec<PathBuf> = objects.into_iter().map(|o| o.path).collect();
    inputs.extend(others);
    let out = prep.dir.join("program");
    match crate::perf::build::build_program(&compile, &prep.base, &[], &out, &inputs, &|c| {
        prep.base.file_args(c)
    })? {
        Ok(()) => Ok(TestLink::Links),
        Err(words) => Ok(read_link_failure(&words)),
    }
}

/// Every mutation site of the unit's `.c` files (`(repo-relative, bytes)`),
/// less those inside a constant table the harness carries out of the files
/// its requests show (`shown`, the include closure;
/// [`harness_scan::carried_tables`]). Such a table is copied into the
/// Rust by the harness, value for value, and its values are never shown to
/// the test program's model: a planted bug in it tests for a miscopy that
/// can no longer happen. A unit without such a table gets exactly the
/// sites it always got.
fn mutation_sites(
    unit_c: &[(String, Vec<u8>)],
    shown: &[(String, Vec<u8>)],
) -> Result<Vec<harness_core::driver::Mutant>, Error> {
    let files: Vec<(&str, &[u8])> = shown
        .iter()
        .map(|(rel, bytes)| (rel.as_str(), bytes.as_slice()))
        .collect();
    let tables = harness_scan::carried_tables(&files);
    let mut all = Vec::new();
    for (rel, bytes) in unit_c {
        all.extend(harness_scan::mutants(rel, bytes)?);
    }
    Ok(harness_scan::tables::outside_tables(all, &tables))
}

/// The checks run in order, the mutation statistics when that check ran,
/// and what a run that reached the end pinned.
type Checked = (Vec<Check>, Option<MutationStats>, Option<Pinned>);

/// What the first three checks built: the test program's object (the
/// strict compile) and its -O2 program.
struct Built {
    obj: PathBuf,
    o2: PathBuf,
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
    /// The C files of the pieces the unit calls or needs (canonical):
    /// linked into every build, never mutated.
    dep_c: &'a [PathBuf],
    /// Some of `dep_c` is there because the unit needs a symbol a piece
    /// defines, not because it calls it: the words say "or needs".
    dep_needed: bool,
    /// Canonical artifact dir `migration/build/<unit>/dv`.
    dv: &'a Path,
    runner: &'a Runner,
    confined: Confinement<'a>,
    facts: &'a harness_core::Facts,
    /// What its test program may do beyond the common rules
    /// ([`harness_core::grants::driver_grant`]).
    grant: DriverGrant,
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
    /// The unit's C files, then the C of the pieces it calls or needs.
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
        self.cc_as_driver(self.driver, out, cflags, quiet)
    }

    /// Compile `source` alone as the driver is compiled: its arguments,
    /// `cflags`.
    fn cc_as_driver(
        &self,
        source: &Path,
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
                inputs: &[source.to_path_buf()],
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

    /// Run the checks in order, stopping at the first failure; what the
    /// run pinned when it reached the end.
    fn checks(
        &self,
        policy: &harness_core::config::DriverPolicy,
        watch: &mut Stopwatch,
    ) -> Result<Checked, Error> {
        let mut checks: Vec<Check> = Vec::new();
        let Some(Built { obj, o2 }) = self.first_checks(&mut checks, watch)? else {
            return Ok((checks, None, None));
        };
        macro_rules! gate {
            ($check:expr) => {{
                let check: Check = $check;
                let ok = check.passed;
                checks.push(check);
                if !ok {
                    return Ok((checks, None, None));
                }
            }};
        }
        let driver_in = [self.driver.to_path_buf()];

        // 4. determinism: three separate runs, each in its own empty
        // folder, identical in what they print and what they leave, bounded.
        let mut outputs: Vec<RunOutput> = Vec::new();
        let mut lefts: Vec<Left> = Vec::new();
        let mut run_failed: Option<Check> = None;
        let mut slowest = Duration::ZERO;
        watch.check("determinism");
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
        watch.check("opt-levels");
        watch.part("build");
        gate!(match self.build(&o0, &o0_inputs, &["-O0".to_string()])? {
            Err(stderr) => fail("opt-levels", format!("the -O0 build failed: {stderr}")),
            Ok(()) => {
                watch.part("run");
                match self.confined.run_driver(&o0)? {
                    Err(e) => fail("opt-levels", format!("the -O0 build's run failed: {e}")),
                    Ok(run) if run.out == pinned.out && !run.left.same_but_time(&pinned.left) => {
                        fail(
                            "opt-levels",
                            format!(
                                "the -O0 build left other files than -O2: {} — undefined or \
                                 unspecified behavior?",
                                left::two_run_differences(&pinned.left, &run.left).join("; ")
                            ),
                        )
                    }
                    Ok(DriverRun { out, .. }) if out == pinned.out => pass(
                        "opt-levels",
                        format!("-O0 output identical to -O2 ({} bytes)", out.stdout.len()),
                    ),
                    Ok(DriverRun { out, .. }) => {
                        let (stream, a, b) = differing_stream(&out, &pinned.out);
                        fail(
                            "opt-levels",
                            format!(
                                "the -O0 build prints something else than -O2{stream} (lens {} \
                                 vs {}, first diff at byte {}) — undefined or unspecified \
                                 behavior?",
                                a.len(),
                                b.len(),
                                first_diff(a, b)
                            ),
                        )
                    }
                }
            }
        });

        // 6. sanitizers: the same flags as verify's.
        let san = self.dv.join("drv_san");
        let san_flags: Vec<String> = crate::SANITIZER_FLAGS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        watch.check("sanitizers");
        watch.part("build");
        gate!(match self.build(&san, &o0_inputs, &san_flags)? {
            Err(stderr) => fail("sanitizers", format!("sanitizer build failed: {stderr}")),
            Ok(()) => {
                watch.part("run");
                crate::sanitizer_check(self.confined.run_driver(&san)?.map(|run| run.out))
            }
        });

        // 7. mutation adequacy.
        watch.check("mutation");
        let (stats, check) = self.mutation(&obj, &pinned, policy, watch)?;
        checks.push(check);
        let pinned = Pinned {
            driver_object: hash::file_hash(&obj)?,
            run: pinned,
        };
        Ok((checks, Some(stats), Some(pinned)))
    }

    /// The first three checks — `driver-build`, `driver-shape`,
    /// `symbols-called` — pushed onto `checks`, stopping at the first
    /// failure; the object and the -O2 program when all three passed.
    fn first_checks(
        &self,
        checks: &mut Vec<Check>,
        watch: &mut Stopwatch,
    ) -> Result<Option<Built>, Error> {
        macro_rules! gate {
            ($check:expr) => {{
                let check: Check = $check;
                let ok = check.passed;
                checks.push(check);
                if !ok {
                    return Ok(None);
                }
            }};
        }

        // 1. driver-build: the driver alone under the strict warning set,
        // then linked with the unit's C at -O2.
        let obj = self.dv.join("driver.o");
        let strict = strict_cflags();
        let o2 = self.dv.join("drv_o2");
        let mut o2_inputs = vec![obj.clone()];
        o2_inputs.extend(self.unit_paths());
        watch.check("driver-build");
        watch.part("compile the test program");
        gate!(match self.cc_driver(&obj, &strict, false)? {
            Err(stderr) => fail(
                "driver-build",
                format!("the driver does not compile: {stderr}")
            ),
            Ok(()) => {
                watch.part("build it with the piece's C at -O2");
                match self.build(&o2, &o2_inputs, &[])? {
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
                                format!(
                                    " and {} C file(s) of the pieces it calls{}",
                                    self.dep_c.len(),
                                    if self.dep_needed { " or needs" } else { "" }
                                )
                            }
                        ),
                    ),
                }
            }
        });

        // 2. driver-shape (R1), on the object just built.
        watch.check("driver-shape");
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
            shape::object_violations(&syms, &self.unit.link_exports(), self.grant),
            lint
        ));

        // 3. symbols-called: the object references every unit symbol.
        watch.check("symbols-called");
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
        Ok(Some(Built { obj, o2 }))
    }

    /// Sample, build and run the unit's mutants against the driver object,
    /// then apply the gate.
    fn mutation(
        &self,
        driver_obj: &Path,
        pinned: &DriverRun,
        policy: &harness_core::config::DriverPolicy,
        watch: &mut Stopwatch,
    ) -> Result<(MutationStats, Check), Error> {
        watch.part("compile the original C once");
        let mut unit_c = Vec::with_capacity(self.unit_c.len());
        for (rel, path) in self.unit_c {
            let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
            unit_c.push((rel.clone(), bytes));
        }
        // The files the unit's requests show (its include closure, as
        // `unit_source` reads them): the tables the harness carries are
        // judged over exactly these, as the request judges them.
        let root = self.confined.target_root;
        let mut shown = Vec::new();
        for rel in self.facts.include_closure(&self.unit.files) {
            let path = root.join(&rel);
            let bytes =
                harness_core::ledger::read_regular(&path, harness_core::sources::MAX_SOURCE_BYTES)?;
            shown.push((rel, bytes));
        }
        let all = mutation_sites(&unit_c, &shown)?;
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
        // The pieces the unit calls or needs: compiled once, linked into
        // every mutant's program, never mutated.
        let mut dep_objects: Vec<PathBuf> = Vec::new();
        for (i, path) in self.dep_c.iter().enumerate() {
            let dir = self.dv.join(format!("dep-{i}"));
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
            dep_objects.push(self.compile_object(path, &dir)?.ok_or_else(|| {
                Error::Invariant(format!(
                    "mutation: {} (a piece the unit calls or needs) does not compile to an \
                     object on its own",
                    path.display()
                ))
            })?);
        }
        // The test program's stdout goes line by line in every build of it
        // ([`crate::stdout_by_line`]): compiled once as the driver's object
        // is, linked into every mutant's program.
        let by_line_dir = self.dv.join("by-line");
        std::fs::create_dir_all(&by_line_dir).map_err(|e| Error::io(&by_line_dir, e))?;
        let by_line_c = crate::stdout_by_line::write_into(&by_line_dir)?;
        let by_line_obj = by_line_dir.join("ruharness_stdout_by_line.o");
        self.cc_as_driver(&by_line_c, &by_line_obj, &strict_cflags(), true)?
            .map_err(|words| {
                Error::Invariant(format!(
                    "mutation: the harness's own stdout file does not compile: {words}"
                ))
            })?;
        dep_objects.push(by_line_obj);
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
                watch,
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
        watch: &mut Stopwatch,
    ) -> Result<MutantOutcome, Error> {
        watch.part("build the trial changes");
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
        watch.part("run the trial changes");
        Ok(match confined.run_driver(&bin)? {
            Ok(run) if run.out == pinned.out && run.left.same_but_time(&pinned.left) => {
                MutantOutcome::Survived
            }
            Ok(_)
            | Err(RunFailure::Failed(_))
            | Err(RunFailure::Exited { .. })
            | Err(RunFailure::TimedOut { .. }) => MutantOutcome::Killed,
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

    /// An undefined variable, as each of the three linkers says it.
    const APPLE_DATA: &str = "cc failed (exit status: 1):\n\
Undefined symbols for architecture arm64:\n  \
\"_DEFAULT_MEM_ALLOCATOR\", referenced from:\n      \
_cmark_node_new in 002-node.o\n\
ld: symbol(s) not found for architecture arm64\n\
clang: error: linker command failed with exit code 1 (use -v to see invocation)\n";
    const GNU_DATA: &str = "cc failed (exit status: 1):\n\
/usr/bin/ld: /p/migration/build/u-node/test-link/obj/002-node.o: in function `cmark_node_new':\n\
node.c:(.text+0x11): undefined reference to `DEFAULT_MEM_ALLOCATOR'\n\
collect2: error: ld returned 1 exit status\n";
    const LLD_DATA: &str = "cc failed (exit status: 1):\n\
ld.lld: error: undefined symbol: DEFAULT_MEM_ALLOCATOR\n\
>>> referenced by node.c\n\
>>>               /p/migration/build/u-node/test-link/obj/002-node.o:(cmark_node_new)\n\
clang: error: linker command failed with exit code 1 (use -v to see invocation)\n";

    /// A unit without a carried table gets exactly the mutants it always
    /// got (zopfli's `katajainen.c`, the mutation step's own fixture).
    #[test]
    fn a_unit_without_a_carried_table_keeps_every_mutant() {
        let rel = "src/zopfli/katajainen.c".to_string();
        let bytes = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../targets/zopfli/src/zopfli/katajainen.c"),
        )
        .unwrap();
        let unit_c = vec![(rel.clone(), bytes)];
        let got = mutation_sites(&unit_c, &unit_c).unwrap();
        assert_eq!(got, harness_scan::mutants(&rel, &unit_c[0].1).unwrap());
        assert!(got.len() > 50);
    }

    /// A `.c` holding a 520-value table the harness carries and a little
    /// logic: no site, and so no sampled mutant, lies inside the table; the
    /// logic's sites are all still there.
    #[test]
    fn no_sampled_mutant_lies_inside_a_carried_table() {
        let values: Vec<String> = (0..520).map(|i| (i * 3).to_string()).collect();
        let src = format!(
            "static const int tab[520] = {{ {} }};\n\
             int look(int i) {{ if (i < 0 || i >= 520) return -1; return tab[i] + 1; }}\n",
            values.join(", ")
        );
        let rel = "src/t.c".to_string();
        let unit_c = vec![(rel.clone(), src.clone().into_bytes())];
        let every = harness_scan::mutants(&rel, src.as_bytes()).unwrap();
        let body_end = src.find('}').unwrap();
        assert!(
            every.iter().any(|m| m.end <= body_end),
            "the table has sites"
        );
        let got = mutation_sites(&unit_c, &unit_c).unwrap();
        assert!(got.iter().all(|m| m.start > body_end), "{got:?}");
        let logic: Vec<_> = every.into_iter().filter(|m| m.start > body_end).collect();
        assert_eq!(got, logic);
        let sampled = sample_mutants(&got, &["look".to_string()], 1000);
        assert!(!sampled.is_empty());
        assert!(sampled.iter().all(|m| m.start > body_end));
    }

    #[test]
    fn a_missing_variable_is_named_from_every_linkers_words() {
        for words in [APPLE_DATA, GNU_DATA, LLD_DATA] {
            let link = read_link_failure(words);
            assert_eq!(
                link,
                TestLink::Missing(vec!["DEFAULT_MEM_ALLOCATOR".into()]),
                "{words}"
            );
            assert_eq!(
                link.refusal("u-node").unwrap(),
                "`u-node` cannot be tested yet: its C needs `DEFAULT_MEM_ALLOCATOR`, which \
                 nothing its test links defines (its own files and the pieces it calls or needs)"
            );
        }
    }

    #[test]
    fn several_names_are_listed_up_to_three() {
        let names = |n: usize| -> Vec<String> { (1..=n).map(|i| format!("v{i}")).collect() };
        let words = |n: usize| {
            TestLink::Missing(names(n))
                .refusal("u")
                .unwrap()
                .split_once("needs ")
                .unwrap()
                .1
                .split_once(", which")
                .unwrap()
                .0
                .to_string()
        };
        assert_eq!(words(2), "`v1` and `v2`");
        assert_eq!(words(3), "`v1`, `v2` and `v3`");
        assert_eq!(words(5), "`v1`, `v2`, `v3` and 2 more");
    }

    #[test]
    fn a_link_with_no_name_to_read_quotes_its_first_line_made_safe() {
        let link = read_link_failure(
            "cc failed (exit status: 1):\n\n  ld: library not found for -lno\x1b[31mthere\n\
             clang: error: linker command failed\n",
        );
        assert_eq!(
            link.refusal("u-x").unwrap(),
            "`u-x` cannot be tested yet: its C does not link with the pieces it calls or needs — ld: \
             library not found for -lno?[31mthere"
        );
        let long = read_link_failure(&format!("ld: {}\n", "y".repeat(500)));
        let TestLink::DoesNotLink(line) = &long else {
            panic!("{long:?}");
        };
        assert_eq!(line.chars().count(), TEST_LINK_LINE_CHARS + 1);
        assert!(line.ends_with('…'));
        assert_eq!(TestLink::Links.refusal("u"), None);
    }

    /// C that does not compile as the test builds it is refused too, with
    /// the compiler's first error line (or its first line when it names no
    /// error), bounded and made safe as the linker's is.
    #[test]
    fn c_that_does_not_compile_is_refused_with_its_first_error() {
        let words = "cc failed (exit status: 1):\n\
                     In file included from src/d.c:1:\n\
                     src/d.h:2:1: warning: something minor\n\
                     src/d.c:3:30: error: use of undeclared identifier 'no\x1b[1mpe'\n\
                     src/d.c:4:1: error: a second one\n\
                     2 errors generated.\n";
        let compile = read_compile_failure(words);
        assert_eq!(
            compile,
            TestLink::DoesNotCompile(
                "src/d.c:3:30: error: use of undeclared identifier 'no\x1b[1mpe'".into()
            )
        );
        assert_eq!(
            compile.refusal("u-x").unwrap(),
            "`u-x` cannot be tested yet: its C does not compile as its test builds it — \
             src/d.c:3:30: error: use of undeclared identifier 'no?[1mpe'"
        );
        assert_eq!(
            read_compile_failure("cc failed (exit status: 1):\n\n  cc: fatal thing\n"),
            TestLink::DoesNotCompile("cc: fatal thing".into())
        );
        assert_eq!(
            read_compile_failure("cc failed (exit status: 1):\n"),
            TestLink::DoesNotCompile("the compiler said nothing more".into())
        );
        let long = read_compile_failure(&format!("x.c:1:1: error: {}\n", "y".repeat(500)));
        let TestLink::DoesNotCompile(line) = &long else {
            panic!("{long:?}");
        };
        assert_eq!(line.chars().count(), TEST_LINK_LINE_CHARS + 1);
        assert!(line.ends_with('…'));
    }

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
