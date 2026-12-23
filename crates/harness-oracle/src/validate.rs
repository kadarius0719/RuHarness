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

use crate::checked_build;
use crate::confine::{Confinement, DriverRun};
use crate::diff_lines;
use crate::exec::{RunFailure, RunOutput, Runner};
use crate::left::{self, Left};
use crate::own_headers::{InACopy, OwnHeader};
use crate::repeat;
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::sanitizers_rust::End;
use crate::scrub::Scrubber;
use crate::{shape, Base, CcInvocation, FileArgs};
use harness_core::config::TargetContext;
use harness_core::did_not_end::DidNotEnd;
use harness_core::driver::{
    draw_order, evaluate_mutation, uncaught_functions, unread_code, unread_header, DrawnOn,
    DriverValidation, DriverValidationInputs, HeaderLeftOut, MutantOutcome, MutationStats,
    DRAW_BUDGET_FACTOR, DRIVER_STRICT_FLAGS as STRICT_FLAGS, FUNCTION_DRAW_BUDGET,
    MAX_DRIVER_OUTPUT,
};
use harness_core::error::Error;
use harness_core::grants::DriverGrant;
use harness_core::hash;
use harness_core::ledger::Ledger;
use harness_core::ruled_out::{self, Standing};
use harness_core::timings::{RunTimes, Stopwatch};
use harness_core::verdict::{
    Check, ANOTHER_RUN_LEFT_OTHERWISE, ANOTHER_RUN_PRINTS_OTHERWISE, O0_PRINTS_OTHERWISE,
};
use harness_core::Unit;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Tools driver validation runs by name.
const VALIDATE_TOOLS: [&str; 2] = ["cc", "nm"];

/// `-c` and [`STRICT_FLAGS`]: how the driver's object is compiled (the
/// driver's own translation unit only: the unit's C is compiled as in
/// `verify`).
fn strict_cflags() -> Vec<String> {
    std::iter::once("-c")
        .chain(STRICT_FLAGS)
        .map(str::to_string)
        .collect()
}

/// Determinism runs.
const DETERMINISM_RUNS: usize = 3;

/// Wall-clock limit for one mutant's run.
const MUTANT_TIMEOUT: Duration = Duration::from_secs(10);
/// Slowest allowed run of the original driver: a third of [`MUTANT_TIMEOUT`]
/// (the number the test program's contract states too).
const MAX_DRIVER_RUN: Duration = Duration::from_secs(harness_core::driver::MAX_DRIVER_RUN_SECS);

/// Sets, for one run, how many trial changes are built and run at a time
/// (`RUHARNESS_TRIAL_JOBS=<n>`; 1 runs them one after another, as they
/// always ran). A value that is not a whole number of at least 1 is
/// ignored.
const TRIAL_JOBS_VAR: &str = "RUHARNESS_TRIAL_JOBS";

/// How many trial changes run at a time, of `count`: `set` (the value of
/// [`TRIAL_JOBS_VAR`]) when it reads as a whole number of at least 1, else
/// half of `cores` (at least 1; the default of `harness bench`'s jobs);
/// never more than `count`, never fewer than 1.
fn trial_jobs(count: usize, set: Option<&str>, cores: Option<usize>) -> usize {
    set.and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n >= 1)
        .unwrap_or_else(|| cores.map_or(1, |n| n / 2))
        .min(count)
        .max(1)
}

/// A test's own settings for the trial changes ([`with_trial_seam`]).
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialSeam {
    /// How many at a time (still never more than there are).
    pub jobs: usize,
    /// The time limit of a run among others (with more than one at a time).
    pub limit_in_pool: Duration,
    /// The time limit of a run alone (one at a time, or a time-out's
    /// second run).
    pub limit_alone: Duration,
}

thread_local! {
    static TRIAL_SEAM: std::cell::Cell<Option<TrialSeam>> = const { std::cell::Cell::new(None) };
}

/// Run `f` with `seam` as the trial changes' settings of every validation
/// on this thread, in place of [`TRIAL_JOBS_VAR`], the cores and
/// [`MUTANT_TIMEOUT`] — for tests. A test seam.
#[doc(hidden)]
pub fn with_trial_seam<R>(seam: TrialSeam, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<TrialSeam>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TRIAL_SEAM.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(TRIAL_SEAM.with(|s| s.replace(Some(seam))));
    f()
}

/// Validate `driver` (a path inside the target root — the promoted
/// `units/<id>/driver.c` or an attempt's `candidate/driver.c`) against the
/// ORIGINAL C of `unit`. Checks, in order, stopping at the first failure:
/// `driver-build`, `driver-shape`, `symbols-called`, `determinism`,
/// `opt-levels`, `sanitizers`, `mutation`.
///
/// A driver that does not compile, misbehaves, or is too weak yields a
/// NON-green record (evidence for a repair turn); `Err` is reserved for
/// harness failures — a hostile config, missing facts, a tool that cannot
/// run, mutation sites none of whose sampled mutants compile, or a C file
/// the place-finder could not read ([`unread_code`]).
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
    let (validation, pinned, _) = run(target, unit, driver, false, &scrubber, &mut watch)
        .map_err(|e| scrubber.scrub_error(e))?;
    Ok((validation, watch.finish(), pinned))
}

/// [`validate_driver_timed`] of the test program in use, measured again. Of
/// a piece no bug can be planted in, a new test program is refused before a
/// model is asked; this one is there and was accepted, so its other checks
/// are made and the record says that its strength could not be measured, and
/// why ([`harness_core::driver::not_measurable`]). Whether that may be kept
/// is the caller's to ask ([`harness_core::test_program::may_be_settled`]).
///
/// With it come the runs that did not end in time, when nothing else was
/// wrong with the check that did not pass: whether that is a result yet is
/// the caller's to say too ([`harness_core::did_not_end`]).
pub fn measure_again(
    target: &TargetContext,
    unit: &Unit,
    driver: &Path,
) -> Result<(DriverValidation, RunTimes, Option<DidNotEnd>), Error> {
    let scrubber = Scrubber::from_env(&target.root);
    let mut watch = Stopwatch::start();
    let (validation, _, not_ended) = run(target, unit, driver, true, &scrubber, &mut watch)
        .map_err(|e| scrubber.scrub_error(e))?;
    Ok((validation, watch.finish(), not_ended))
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
/// run the -O2 program once (its many runs were made a moment before, of the
/// same object), and compare. [`InPlace::Same`] only when the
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
    in_use: bool,
    scrubber: &Scrubber,
    watch: &mut Stopwatch,
) -> Result<(DriverValidation, Option<Pinned>, Option<DidNotEnd>), Error> {
    watch.check(crate::SET_UP);
    let policy = target.config.driver_policy().map_err(Error::InvalidPlan)?;
    let setup = Setup::new(target, unit, driver)?;
    let mut ctx = setup.ctx(target, unit);
    ctx.in_use = in_use;
    let Checked {
        mut checks,
        mutation,
        pinned,
        not_ended,
    } = ctx.checks(&policy, watch)?;
    let not_ended = not_ended.or_else(|| ctx.compiler_timed_out(&checks));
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
    Ok((validation, pinned, not_ended))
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
    /// The planted bugs the person ruled out on today's C.
    rulings: Standing,
    /// Its test program may run threads ([`harness_core::threads`]).
    threaded: bool,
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
        // How its planted bugs are measured (drawn on, `#if` code
        // included): what tells a record made before 2026-12-19, which
        // stays good, from one made after.
        let mut toolchain = vec![
            cc_version,
            format!("sandbox: {}", sandbox::sandbox_mode()),
            crate::CFLAGS_TOOLCHAIN_ENTRY.to_string(),
            harness_core::driver::PLANTED_IN_IF_CODE_TOOLCHAIN_ENTRY.to_string(),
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
        if prep.base.signals {
            toolchain.push(harness_core::driver::SIGNALS_TOOLCHAIN_ENTRY.to_string());
        }
        // Where its test program may run threads, every run an answer is
        // taken from is repeated (`crate::repeat`), and the record says so.
        let threaded = harness_core::threads::may_start(
            &prep.facts,
            harness_core::deps::plan_for(&Ledger::of(target), unit)?.as_ref(),
            unit,
        );
        if threaded {
            toolchain.push(harness_core::threads::RUNS_TOOLCHAIN_ENTRY.to_string());
        }
        // What it prints with the memory checker on is held to what it
        // prints without, and what those builds are given.
        toolchain.push(prep.base.checker.compared_entry());
        let inputs = DriverValidationInputs {
            unit_source,
            driver: driver_digest,
            toolchain,
            dependencies: crate::deps::records(&dep_inputs),
        };
        let driver_args = prep.base.unit_args(target, &prep.facts, unit)?;
        // Read here, before anything is built: a decision that cannot be
        // read is an error, never a decision left out.
        let rulings = ruled_out::standing(
            &ruled_out::load(&Ledger::of(target), &unit.id)?,
            &inputs.unit_source,
        );
        Ok(Setup {
            prep,
            driver,
            inputs,
            dep_c,
            dep_needed,
            driver_args,
            grant,
            rulings,
            threaded,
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
            rulings: &self.rulings,
            threaded: self.threaded,
            in_use: false,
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
        let mut base = Base::new(target, unit, &VALIDATE_TOOLS)?;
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
        base.signals = crate::signals::stood_for(&facts, unit);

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
pub(crate) fn original_c_deps(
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

/// The folder [`directive_pass`] is given, under `migration/build/<unit>/`
/// (the pass writes nothing there: its output is read from the compiler).
const DIRECTIVE_PASS_DIR: &str = "as-built";

/// The compiler's directive pass over each of `unit`'s C files: `cc -E
/// -fdirectives-only -C` with the flags and folders the file is compiled
/// with, run in the sandbox like every other compile. Each output is the
/// file as the build reads it — every header it includes, directives
/// resolved, macros not expanded, comments kept, with line markers naming
/// the files — which a request too large to read uses to show its headers
/// as this build compiles them (`harness_llm::slim`). `Ok(None)` when the
/// compiler refuses it (an older compiler, a file that does not compile).
pub fn directive_pass(target: &TargetContext, unit: &Unit) -> Result<Option<Vec<Vec<u8>>>, Error> {
    let prep = Prep::new(target, unit, DIRECTIVE_PASS_DIR, None)?;
    let mut outputs = Vec::with_capacity(prep.unit_c.len());
    for (_, c) in &prep.unit_c {
        match directive_pass_of(&prep.base, &prep.runner, &prep.dir, c)? {
            Some(stdout) => outputs.push(stdout),
            None => return Ok(None),
        }
    }
    Ok(Some(outputs))
}

/// [`directive_pass`] of one C file `c` (canonical), `dir` a folder of the
/// build's own: `None` when the compiler refuses it.
pub(crate) fn directive_pass_of(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    c: &Path,
) -> Result<Option<Vec<u8>>, Error> {
    preprocessed(base, runner, dir, c, &["-E", "-fdirectives-only", "-C"])
}

/// What the preprocessor prints of the C file `c` (canonical), run with
/// `flags` and the file's own arguments, `dir` a folder of the build's own;
/// `None` when it refuses the file.
pub(crate) fn preprocessed(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    c: &Path,
    flags: &[&str],
) -> Result<Option<Vec<u8>>, Error> {
    let cflags: Vec<String> = flags.iter().map(|s| (*s).to_string()).collect();
    let args = base.file_args(c)?;
    let asked = base.to_ask(c, dir)?;
    let inputs = [asked.clone()];
    let argv = crate::cc_argv(&CcInvocation {
        args: &args,
        cflags: &cflags,
        quiet: true,
        out: Path::new("-"),
        inputs: &inputs,
        libs: &[],
    })?;
    match runner.tool_outcome(&argv)? {
        Ok(printed) => base.read_back(printed, &asked, c).map(Some),
        Err(_) => Ok(None),
    }
}

/// The lines of `file` (as the compiler was handed it) that this build
/// compiles, read from its directive pass `output`
/// ([`directive_pass_of`]): after a line marker `# <n> "<file>"` the next
/// line printed is line n of that file; a line of a branch the build drops
/// is printed empty, or jumped over by the next marker. `None` when no
/// line of `file` was read (a marker spelled otherwise, an empty file):
/// then nothing is known and nothing is put last.
pub(crate) fn compiled_lines(
    output: &[u8],
    file: &Path,
) -> Option<std::collections::BTreeSet<u32>> {
    let want = file.to_str()?;
    let text = String::from_utf8_lossy(output);
    let mut at: Option<u32> = None;
    let mut lines = std::collections::BTreeSet::new();
    for line in text.lines() {
        if let Some((n, name)) = line_marker(line) {
            at = (name == want).then_some(n);
            continue;
        }
        if let Some(n) = at.as_mut() {
            if !line.trim().is_empty() {
                lines.insert(*n);
            }
            *n = n.saturating_add(1);
        }
    }
    (!lines.is_empty()).then_some(lines)
}

/// The lines this build compiles ([`compiled_lines`]) of each of a unit's C
/// files `(repo-relative, canonical)`; a file nothing is known of is left
/// out.
fn kept_lines(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    unit_c: &[(String, PathBuf)],
) -> Result<KeptLines, Error> {
    let mut kept = KeptLines::new();
    for (rel, path) in unit_c {
        if let Some(lines) =
            directive_pass_of(base, runner, dir, path)?.and_then(|out| compiled_lines(&out, path))
        {
            kept.insert(rel.clone(), lines);
        }
    }
    Ok(kept)
}

/// What [`kept_lines`] gives, by repo-relative path.
type KeptLines = std::collections::BTreeMap<String, std::collections::BTreeSet<u32>>;

/// The first of `unit_c` (`(repo-relative, bytes)`) that `sites`, the places
/// found in all of them, show the place-finder could not read
/// ([`unread_code`]): the words that say so. Lines this build leaves out
/// (`kept`) never count against it, nor do those a part repeats from another
/// (`own`); in a file nothing is known of, all do.
fn unread_file(
    unit_c: &[(String, Vec<u8>)],
    sites: &[harness_core::driver::Mutant],
    kept: &KeptLines,
    own: &Own,
) -> Option<String> {
    unit_c.iter().find_map(|(rel, bytes)| {
        let places = sites
            .iter()
            .filter(|m| m.file == *rel)
            .map(|m| m.line)
            .collect();
        let its_own = own.lines(rel, bytes);
        let compiled = |line: u32| {
            kept.get(rel).is_none_or(|k| k.contains(&line))
                && its_own.as_ref().is_none_or(|o| o.contains(&line))
        };
        unread_code(rel, bytes, &places, compiled)
    })
}

/// The byte ranges of each of a unit's C files that are its own, for those
/// that are a part of a larger file ([`harness_core::cut`]), by
/// project-relative path. The rest of a part is repeated from other parts:
/// a bug planted there would be measured once for every part that holds it,
/// and in the copy of a function whose test is another part's.
#[derive(Default)]
struct Own(std::collections::BTreeMap<String, crate::ListedPart>);

impl Own {
    fn of(base: &Base, unit_c: &[(String, PathBuf)]) -> Own {
        Own(unit_c
            .iter()
            .filter_map(|(rel, path)| Some((rel.clone(), base.part(path)?.clone())))
            .collect())
    }

    /// Whether `site` may be planted.
    fn holds(&self, site: &harness_core::driver::Mutant) -> bool {
        let Some(ranges) = self.0.get(&site.file).map(|p| &p.own) else {
            return true;
        };
        let after = ranges.partition_point(|r| r[0] <= site.start);
        after > 0 && site.end <= ranges[after - 1][1]
    }

    /// The places of `all` that may be planted, each named after its
    /// function as the plan knows it: a private name that was taken has
    /// another one in the build than in the part's text.
    fn of_the_unit(
        &self,
        mut all: Vec<harness_core::driver::Mutant>,
    ) -> Vec<harness_core::driver::Mutant> {
        all.retain(|site| self.holds(site));
        for site in &mut all {
            let part = self.0.get(&site.file);
            if let Some(built) = part.and_then(|p| p.renamed.get(&site.function)) {
                site.function = built.clone();
            }
        }
        all
    }

    /// The 1-based lines of the file `rel` (its text `bytes`) that are its
    /// own; `None` for a file that is all its own.
    fn lines(&self, rel: &str, bytes: &[u8]) -> Option<std::collections::BTreeSet<u32>> {
        let ranges = &self.0.get(rel)?.own;
        let mut lines = std::collections::BTreeSet::new();
        let mut at = 0usize;
        for (n, line) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
            let end = at + line.len();
            if ranges.iter().any(|r| r[0] < end && at < r[1]) {
                lines.insert(u32::try_from(n + 1).unwrap_or(u32::MAX));
            }
            at = end;
        }
        Some(lines)
    }
}

/// A line marker of the compiler's output, `# <n> "<file>" [flags]` (or
/// `#line <n> "<file>"`): its line number and file.
fn line_marker(line: &str) -> Option<(u32, &str)> {
    let rest = line
        .strip_prefix("# ")
        .or_else(|| line.strip_prefix("#line "))?;
    let (n, rest) = rest.split_once(' ')?;
    let n: u32 = n.parse().ok()?;
    let name = rest.strip_prefix('"')?;
    Some((n, &name[..name.find('"')?]))
}

/// `all` in the order planted bugs are drawn ([`draw_order`], at most
/// `limit`): first those on lines this build compiles, then those on lines
/// it drops (`dropped(file, line)`), which can only compile to the
/// original's code — drawn only when the first run out before enough
/// count. The compare still judges every one.
fn compiled_first(
    all: &[harness_core::driver::Mutant],
    symbols: &[String],
    max: usize,
    limit: usize,
    dropped: impl Fn(&str, u32) -> bool,
) -> Vec<harness_core::driver::Mutant> {
    let (last, first): (Vec<_>, Vec<_>) =
        all.iter().cloned().partition(|m| dropped(&m.file, m.line));
    let mut order = draw_order(&first, symbols, max, limit);
    let rest = limit.saturating_sub(order.len());
    order.extend(draw_order(&last, symbols, max, rest));
    order
}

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
    /// It links, but the harness cannot read one of its C files well enough
    /// to plant bugs in it ([`unread_code`]'s words): the measure every
    /// test program must pass would stop with an error, whatever is written.
    CannotBeMeasured(String),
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
            TestLink::CannotBeMeasured(words) => {
                format!("`{unit_id}` cannot be tested yet: {words}")
            }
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
///
/// What links is then read as the planted-bug check will read it: C that
/// check cannot read is [`TestLink::CannotBeMeasured`], so that no model is
/// paid for an answer the harness could not judge.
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
        Ok(()) => can_be_measured(target, &prep, unit),
        Err(words) => Ok(read_link_failure(&words)),
    }
}

/// Whether the planted-bug check will be able to measure the unit, asked
/// exactly as that check asks it ([`places_for_bugs`]).
fn can_be_measured(target: &TargetContext, prep: &Prep, unit: &Unit) -> Result<TestLink, Error> {
    let places = places_for_bugs(
        target,
        &prep.base,
        &prep.runner,
        &prep.facts,
        unit,
        &prep.unit_c,
        &prep.dir,
    )?;
    Ok(match places {
        Ok(_) => TestLink::Links,
        Err(words) => TestLink::CannotBeMeasured(words),
    })
}

/// Where bugs can be planted in a unit, read and tried before the first one.
struct Places {
    /// Every place ([`mutation_sites`]).
    all: Vec<harness_core::driver::Mutant>,
    /// The lines this build compiles ([`kept_lines`]).
    kept: KeptLines,
    /// The headers of the unit's own, each tried in a copy, and those left
    /// out.
    headers: crate::own_headers::Tried,
}

/// Where bugs can be planted in `unit`, whose `.c` files are `unit_c`: they
/// and the headers that are its own, each of those tried in a copy under
/// `dir`. `Err` words when it cannot be measured at all: C the place-finder
/// could not read, or code that is all in headers no copy could be made of.
/// Asked before a model is paid for a test program, and again by the check
/// itself: one function, so that the two never differ.
fn places_for_bugs(
    target: &TargetContext,
    base: &Base,
    runner: &Runner,
    facts: &harness_core::Facts,
    unit: &Unit,
    unit_c: &[(String, PathBuf)],
    dir: &Path,
) -> Result<Result<Places, String>, Error> {
    let mut c = Vec::with_capacity(unit_c.len());
    for (rel, path) in unit_c {
        let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        c.push((rel.clone(), bytes));
    }
    // The files the unit's requests show (its include closure, as
    // `unit_source` reads them): the tables the harness carries are
    // judged over exactly these, as the request judges them.
    let mut shown = Vec::new();
    let closure = facts.include_closure(&unit.files);
    for rel in harness_core::cut::without_originals(target, closure) {
        let bytes = harness_core::ledger::read_regular(
            &base.root.join(&rel),
            harness_core::sources::MAX_SOURCE_BYTES,
        )?;
        shown.push((rel, bytes));
    }
    // The code of the piece's own that a header holds counts as its C
    // files' does; one with no place in it needs no copy, and one the
    // place-finder cannot read is left out, as one no copy can be made of.
    let own = crate::own_headers::own_headers(target, base, runner, dir, facts, unit, unit_c)?;
    let mut to_try = Vec::new();
    let mut unread = Vec::new();
    for header in own {
        let sites = mutation_sites(&[], std::slice::from_ref(&header), &shown)?;
        let places = sites.iter().map(|m| m.line).collect();
        let why = unread_header(&header.bytes, &places, |l| header.lines.contains(&l));
        if let Some(why) = why {
            let file = header.rel;
            unread.push(HeaderLeftOut { file, why });
        } else if !sites.is_empty() {
            to_try.push(header);
        }
    }
    let mut headers = crate::own_headers::try_copies(base, runner, dir, to_try, unit_c)?;
    headers.left_out.extend(unread);
    headers.left_out.sort_by(|a, b| a.file.cmp(&b.file));
    let read: Vec<OwnHeader> = headers.ready.iter().map(|h| h.header.clone()).collect();
    // A part's bugs are its own code's: what it repeats from another part is
    // measured where it is that part's.
    let its_own = Own::of(base, unit_c);
    let all = its_own.of_the_unit(mutation_sites(&c, &read, &shown)?);
    // Bugs are planted in `#if` code too: the compiler's directive pass
    // says which lines this build drops.
    let mut kept = kept_lines(base, runner, dir, unit_c)?;
    // A C file the place-finder could not read is the harness's fault: never
    // a pass, nor a failed check a model would be asked to mend.
    if let Some(words) = unread_file(&c, &all, &kept, &its_own) {
        return Ok(Err(words));
    }
    if all.is_empty() && !headers.left_out.is_empty() {
        return Ok(Err(harness_core::driver::nothing_can_be_measured(
            &headers.left_out,
        )));
    }
    // Of a header, only the lines of the unit's own functions.
    kept.extend(read.into_iter().map(|h| (h.rel, h.lines)));
    Ok(Ok(Places { all, kept, headers }))
}

/// The mutation sites of `header`: those in the unit's own functions.
fn header_sites(header: &OwnHeader) -> Result<Vec<harness_core::driver::Mutant>, Error> {
    let mut sites = harness_scan::mutants(&header.rel, &header.bytes)?;
    sites.retain(|m| header.lines.contains(&m.line));
    Ok(sites)
}

/// Every mutation site of the unit's `.c` files (`(repo-relative, bytes)`)
/// and of its own functions in `headers`, less those inside a constant table the harness carries out of the files
/// its requests show (`shown`, the include closure;
/// [`harness_scan::carried_tables`]). Such a table is copied into the
/// Rust by the harness, value for value, and its values are never shown to
/// the test program's model: a planted bug in it tests for a miscopy that
/// can no longer happen. A unit without such a table gets exactly the
/// sites it always got.
fn mutation_sites(
    unit_c: &[(String, Vec<u8>)],
    headers: &[OwnHeader],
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
    for header in headers {
        all.extend(header_sites(header)?);
    }
    Ok(harness_scan::tables::outside_tables(all, &tables))
}

/// The checks run in order, the mutation statistics when that check ran,
/// and what a run that reached the end pinned.
struct Checked {
    checks: Vec<Check>,
    mutation: Option<MutationStats>,
    pinned: Option<Pinned>,
    /// The runs that did not end in time, when nothing else was wrong with
    /// the check that did not pass.
    not_ended: Option<DidNotEnd>,
}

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
    /// The planted bugs the person ruled out on today's C, by key: one the
    /// test program misses is not counted.
    rulings: &'a Standing,
    /// Its test program may run threads: every run an answer is taken from
    /// is repeated.
    threaded: bool,
    /// It is in use already ([`measure_again`]).
    in_use: bool,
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

    /// The last of `checks` failed because the compiler was stopped at the
    /// time limit: a busy machine does that too.
    fn compiler_timed_out(&self, checks: &[Check]) -> Option<DidNotEnd> {
        let last = checks.last().filter(|c| !c.passed)?;
        (last.detail)
            .ends_with(&self.runner.tool_timed_out("cc"))
            .then(|| DidNotEnd {
                check: last.name.clone(),
                of: 1,
                not_ended: 1,
                secs: self.runner.timeout.as_secs(),
                not_started: 0,
                compiler: true,
            })
    }

    /// Run the checks in order, stopping at the first failure; what the
    /// run pinned when it reached the end.
    fn checks(
        &self,
        policy: &harness_core::config::DriverPolicy,
        watch: &mut Stopwatch,
    ) -> Result<Checked, Error> {
        let mut checks: Vec<Check> = Vec::new();
        let mut not_ended: Option<DidNotEnd> = None;
        macro_rules! stop {
            () => {
                return Ok(Checked {
                    checks,
                    mutation: None,
                    pinned: None,
                    not_ended,
                })
            };
        }
        let Some(Built { obj, o2 }) = self.first_checks(&mut checks, watch)? else {
            stop!();
        };
        macro_rules! gate {
            ($check:expr) => {{
                let check: Check = $check;
                let ok = check.passed;
                checks.push(check);
                if !ok {
                    stop!();
                }
            }};
        }
        let driver_in = [self.driver.to_path_buf()];

        // 4. determinism: three separate runs, each in its own empty
        // folder, identical in what they print and what they leave, bounded.
        let repeats = repeat::Repeats::new(self.threaded);
        let mut outputs: Vec<RunOutput> = Vec::new();
        let mut lefts: Vec<Left> = Vec::new();
        // The runs as they ended: where threads run, one that ends badly
        // now and then is a result that varies.
        let mut ended: Vec<repeat::Run> = Vec::new();
        let mut run_failed: Option<Check> = None;
        let mut slowest = Duration::ZERO;
        let mut slow = 0;
        watch.check("determinism");
        for i in 0..DETERMINISM_RUNS {
            let started = std::time::Instant::now();
            let run = self.confined.run_driver(&o2)?;
            ended.push(run.clone());
            match run {
                Ok(run) => {
                    // The first run of a just-linked binary can carry the
                    // system's first-exec check (seconds on macOS): the
                    // bound is the driver's own, so the later runs time it.
                    if i > 0 {
                        let took = started.elapsed();
                        slowest = slowest.max(took);
                        slow += usize::from(took > MAX_DRIVER_RUN);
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
            not_ended = repeat::did_not_end("determinism", &ended);
            gate!(match repeat::test_varies(&ended, false) {
                Some(words) if self.threaded => fail("determinism", words),
                // It had printed another line before it was stopped.
                Some(words) if repeat::last_printed_otherwise(&ended) => fail("determinism", words),
                // What the runs before it gave says more than a time-out.
                _ if ended.last().is_some_and(|r| repeat::c_cut_off(r).is_some()) =>
                    two_that_differ(&outputs, &lefts).unwrap_or(check),
                _ => check,
            });
        }
        // A mutant timeout counts as a KILL only because the original driver
        // finishes far inside the mutant limit; a slow driver would make
        // every mutant "killed" by the clock (M4 correctness review: a weak
        // driver with a 14 s busy loop went 7/22 -> 22/22). The bound is far
        // from real drivers (all 91 TRACTOR drivers run in < 0.4 s).
        if slowest > MAX_DRIVER_RUN {
            not_ended = repeat::took_too_long("determinism", &ended, slow, MAX_DRIVER_RUN);
            if not_ended.is_none() {
                // Two that ended gave different things: said as that.
                if let Some(words) = repeat::test_varies(&ended, false).filter(|_| self.threaded) {
                    gate!(fail("determinism", words));
                }
                if let Some(differs) = two_that_differ(&outputs, &lefts) {
                    gate!(differs);
                }
            }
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
        if self.threaded {
            // Three runs say little of what timing decides: many more, a
            // few at once, held to one another.
            watch.part("run it again and again");
            let last = ended.pop().unwrap_or_else(|| Ok(pinned.clone()));
            ended.extend(repeats.more(last, 1, &|| self.confined.run_driver(&o2))?);
            if let Some(words) = repeat::test_varies(&ended, false) {
                not_ended = repeat::did_not_end("determinism", &ended);
                gate!(fail("determinism", words));
            }
        }
        gate!(match determinism_check(&outputs) {
            check if check.passed => match left_determinism(&lefts) {
                Some(check) => check,
                None if self.threaded => pass(
                    "determinism",
                    format!(
                        "{} runs, {} bytes, byte-identical",
                        ended.len(),
                        pinned.out.stdout.len()
                    ),
                ),
                None => check,
            },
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
                let mut runs = repeats.runs(1, &|| self.confined.run_driver(&o0))?;
                let of = runs.len();
                // One that ended and gave something else says so for certain,
                // whatever became of the others.
                let stopped = repeat::did_not_end("opt-levels", &runs);
                let as_pinned = Ok(pinned.clone());
                let o0_and_o2 = diff_lines::Sides {
                    a: "the -O2 build",
                    b: "the -O0 build",
                };
                let printed = |r: &repeat::Run| repeat::printed_otherwise(&as_pinned, r, o0_and_o2);
                let otherwise = (runs.iter())
                    .position(|r| match r {
                        Ok(r) => r.out != pinned.out || !r.left.same_but_time(&pinned.left),
                        Err(_) => printed(r).is_some(),
                    })
                    .filter(|_| stopped.is_some());
                not_ended = stopped.filter(|_| otherwise.is_none());
                let varies = repeat::test_varies(&runs, false).filter(|_| otherwise.is_none());
                let shown = runs.swap_remove(otherwise.unwrap_or(0));
                let differs = printed(&shown).filter(|_| otherwise.is_some());
                match shown {
                    _ if varies.is_some() => fail("opt-levels", varies.unwrap_or_default()),
                    Err(e) if differs.is_some() => fail(
                        "opt-levels",
                        format!(
                            "the -O0 build was stopped, and what it had printed differs from \
                             -O2, {}; {e}",
                            differs.unwrap_or_default()
                        ),
                    ),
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
                        format!(
                            "-O0 output identical to -O2 ({} bytes){}",
                            out.stdout.len(),
                            repeat::passed_tail(of)
                        ),
                    ),
                    Ok(DriverRun { out, .. }) => {
                        let (stream, a, b) = differing_stream(&out, &pinned.out);
                        fail(
                            "opt-levels",
                            format!(
                                "{O0_PRINTS_OTHERWISE}{stream} (lens {} vs {}, first diff at byte \
                                 {}) {} — undefined or unspecified behavior?",
                                a.len(),
                                b.len(),
                                first_diff(a, b),
                                diff_lines::words(a, b, O0_AND_O2)
                            ),
                        )
                    }
                }
            }
        });

        // 6. sanitizers: the same flags as verify's.
        let san = self.dv.join("drv_san");
        let san_flags = self.base.sanitizer_flags();
        watch.check("sanitizers");
        watch.part("build");
        gate!(match self.build(&san, &o0_inputs, &san_flags)? {
            Err(stderr) => fail("sanitizers", format!("sanitizer build failed: {stderr}")),
            Ok(()) => {
                watch.part("run");
                let (check, run, stopped) =
                    crate::sanitizer_check(self.runner, &self.confined, &san, &repeats)?;
                // And the same as without the checker: what the judge's
                // checked builds run must be the program itself.
                watch.part("compare with the run without the checker");
                let plain = End::Clean(pinned.out.clone());
                let builds = checked_build::Builds {
                    confined: &self.confined,
                    plain: &o2,
                    checked: &san,
                    signals: self.base.signals,
                };
                let held = |check: Check, run: &repeat::Run| {
                    checked_build::held_to_plain(check, run, &plain, &builds)
                };
                // One that ended and gave something else says so for certain,
                // whatever became of the others.
                let ended = stopped.as_ref().and_then(|s| s.ended.as_ref());
                let sure = match ended {
                    Some(one) => {
                        Some(held(pass("sanitizers", String::new()), one)?).filter(|c| !c.passed)
                    }
                    None => None,
                };
                match sure {
                    Some(differs) => differs,
                    None => {
                        not_ended = stopped.map(|s| s.seen);
                        held(check, &run)?
                    }
                }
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
        Ok(Checked {
            checks,
            mutation: Some(stats),
            pinned: Some(pinned),
            not_ended: None,
        })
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
        let lint = crate::driver_includes(self.target, self.facts, self.unit)
            .lint(&source, &crate::driver_lint_names(self.unit));
        // The object names the unit's functions as the link does: under
        // the built names when the build renames them.
        let link_symbols = self.unit.link_symbols();
        // The test program may use the unit's exported variables too.
        let links = crate::signals::driver_links(self.facts, self.unit);
        let mut violations = shape::object_violations(&syms, &links, self.grant);
        violations.extend(crate::signals::never_read(&syms, self.facts, self.unit));
        gate!(shape::shape_check(violations, lint));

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
        // A piece that cannot be measured is the harness's fault: an error,
        // as when no planted bug compiles, and never a pass. Of a test
        // program already in use it is recorded, once ([`measure_again`]).
        let places = places_for_bugs(
            self.target,
            self.base,
            self.runner,
            self.facts,
            self.unit,
            self.unit_c,
            self.dv,
        )?;
        let Places { all, kept, headers } = match places {
            Ok(places) => places,
            Err(words) if self.in_use => {
                return Ok(harness_core::driver::not_measurable(&words));
            }
            Err(words) => return Err(Error::Invariant(words)),
        };
        let sites = u32::try_from(all.len()).unwrap_or(u32::MAX);
        let max = usize::try_from(policy.max_mutants).unwrap_or(usize::MAX);
        // The order they are drawn in: the first `max` are the sample there
        // always was; more are drawn while too few change the compiled code.
        // The lines this build drops come last (they can only compile to the
        // original's code).
        let order = compiled_first(
            &all,
            &self.unit.symbols,
            max,
            max.saturating_mul(DRAW_BUDGET_FACTOR),
            |file, line| kept.get(file).is_some_and(|l| !l.contains(&line)),
        );
        let at_once = order.len().min(max);

        let seam = TRIAL_SEAM.with(std::cell::Cell::get);
        let jobs = match seam {
            Some(seam) => seam.jobs.min(at_once).max(1),
            None => trial_jobs(
                at_once,
                std::env::var(TRIAL_JOBS_VAR).ok().as_deref(),
                std::thread::available_parallelism()
                    .ok()
                    .map(std::num::NonZeroUsize::get),
            ),
        };
        let (limit_in_pool, limit_alone) = seam.map_or((MUTANT_TIMEOUT, MUTANT_TIMEOUT), |s| {
            (s.limit_in_pool, s.limit_alone)
        });
        // A run among others has the pool's limit; one at a time, every run
        // is alone.
        let pool_runner = Runner {
            timeout: if jobs > 1 { limit_in_pool } else { limit_alone },
            ..self.runner.clone()
        };
        let confined = Confinement {
            runner: &pool_runner,
            ..self.confined
        };
        let alone_runner = Runner {
            timeout: limit_alone,
            ..self.runner.clone()
        };
        let confined_alone = Confinement {
            runner: &alone_runner,
            ..self.confined
        };
        // Trivial Compiler Equivalence: every original unit file compiled
        // once to an object with exactly the flags a mutant gets; a mutant
        // whose object is byte-identical is provably equivalent (identical
        // object code => identical linked program) and is never counted.
        // The pieces the unit calls or needs: compiled once, linked into
        // every mutant's program, never mutated. Both lists' compiles run
        // a few at a time ([`crate::pool::build_workers`]), each with its
        // own arguments; a failure is the first in this order.
        // A unit file is compiled with its own folder named in place of
        // itself in `__FILE__` (`-fmacro-prefix-map=<dir>=<dir>`, which
        // changes nothing), only to learn whether this compiler takes the
        // flag a mutant's copy needs ([`Original::maps_file`]).
        let units = self.unit_c.len();
        let objects = crate::pool::in_order(
            units + self.dep_c.len(),
            crate::pool::build_workers(),
            &|i| {
                let (dir, path, why) = match self.unit_c.get(i) {
                    Some((rel, path)) => (
                        self.dv.join(format!("orig-{i}")),
                        path,
                        format!(
                            "mutation: the ORIGINAL {rel} does not compile to an object on its own"
                        ),
                    ),
                    None => {
                        let path = &self.dep_c[i - units];
                        (
                            self.dv.join(format!("dep-{}", i - units)),
                            path,
                            format!(
                                "mutation: {} (a piece the unit calls or needs) does not compile \
                                 to an object on its own",
                                path.display()
                            ),
                        )
                    }
                };
                std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
                if i < units {
                    if let Some(own) = path.parent().and_then(|p| file_map_flag(p, p)) {
                        let includes = self.mutant_includes(path)?;
                        if let Some(obj) =
                            self.compile_object_with(path, &dir, &includes, &[own])?
                        {
                            return Ok(Ok((obj, true)));
                        }
                    }
                }
                Ok(self
                    .compile_object(path, &dir)?
                    .map(|o| (o, false))
                    .ok_or(why))
            },
        )?
        .map_err(Error::Invariant)?;
        let mut originals: Vec<Original> = Vec::new();
        for ((rel, path), (obj, maps_file)) in self.unit_c.iter().zip(&objects) {
            originals.push(Original {
                rel: rel.clone(),
                path: path.clone(),
                bytes: std::fs::read(obj).map_err(|e| Error::io(obj, e))?,
                object: obj.clone(),
                maps_file: *maps_file,
                headers: Vec::new(),
            });
        }
        for own in headers.ready {
            originals[own.header.of].headers.push(own);
        }
        let mut dep_objects: Vec<PathBuf> =
            objects[units..].iter().map(|(o, _)| o.clone()).collect();
        // The test program's stdout goes line by line in every build of it
        // ([`crate::stdout_by_line`]): compiled once as the driver's object
        // is, linked into every mutant's program.
        let by_line_dir = self.dv.join("by-line");
        std::fs::create_dir_all(&by_line_dir).map_err(|e| Error::io(&by_line_dir, e))?;
        let by_line_c = crate::stdout_by_line::write_into(&by_line_dir, self.base.signals)?;
        let by_line_obj = by_line_dir.join("ruharness_stdout_by_line.o");
        self.cc_as_driver(&by_line_c, &by_line_obj, &strict_cflags(), true)?
            .map_err(|words| {
                Error::Invariant(format!(
                    "mutation: the harness's own stdout file does not compile: {words}"
                ))
            })?;
        dep_objects.push(by_line_obj);
        // What every run shares: each in its own run folder; what they
        // share is read only.
        let trials = Trials {
            jobs,
            confined: &confined,
            confined_alone: &confined_alone,
            driver_obj,
            pinned,
            originals: &originals,
            dep_objects: &dep_objects,
        };
        // The trial changes are built, `jobs` at a time, each in its own
        // `dv/mut-N/`, in the draw's order, until `max` of them changed the
        // compiled code (or the draw runs out). A round asks for as many as
        // are still missing, never fewer than `jobs`; whatever a round
        // built past the one that made `max` is left out, so what is tried
        // is the same whatever `jobs` is. One stretch of the step: the
        // workers' own times overlap, so they are never added up into parts.
        // Then those that changed the compiled code are linked with the
        // test program and run. Only a run says that a bug the person ruled
        // out was missed, and such a one does not count: the draw then goes
        // on in the same order for as many more, and so on.
        let mut outcomes: Vec<MutantOutcome> = Vec::new();
        let mut counted = 0usize;
        loop {
            let start = outcomes.len();
            watch.part(&format!("build the trial changes, {jobs} at a time"));
            let mut built: Vec<Build> = Vec::new();
            'draw: while counted < max && start + built.len() < order.len() {
                let first = start + built.len();
                let round = (max - counted).max(jobs).min(order.len() - first);
                let got = pool(round, jobs, &|i| {
                    self.build_mutant(first + i, &order[first + i], &originals)
                })?;
                for b in got {
                    let counts = matches!(b, Build::Object(_));
                    built.push(b);
                    if counts {
                        counted += 1;
                        if counted == max {
                            break 'draw;
                        }
                    }
                }
            }
            watch.part(&format!("run the trial changes, {jobs} at a time"));
            let ran = self.run_built(&order[start..], start, built, &trials, &mut |again| {
                if again {
                    watch.part("the time-outs again, alone");
                }
            })?;
            counted -= ran
                .iter()
                .filter(|o| **o == MutantOutcome::RuledOut)
                .count();
            outcomes.extend(ran);
            if counted >= max || outcomes.len() >= order.len() {
                break;
            }
        }
        let results: Vec<_> = order.into_iter().zip(outcomes).collect();

        // A function the main draw left with two or more counted and none
        // caught is drawn on in its own remaining places, in the same fixed
        // order, until one is caught, they run out, or the budget is
        // reached; the counts above stay the main draw's.
        let uncaught = uncaught_functions(&results, &self.unit.symbols);
        let mut drawn_on = Vec::new();
        if !uncaught.is_empty() {
            watch.part(&format!(
                "draw on where no bug was caught, {jobs} at a time"
            ));
        }
        let tried: std::collections::BTreeSet<String> =
            results.iter().map(|(m, _)| m.order_key()).collect();
        // Each function's tries get their own `dv/mut-N/`, after the main
        // draw's, numbered the same whatever `jobs` is.
        let mut next_index = results.len();
        for function in uncaught {
            let mut own: Vec<harness_core::driver::Mutant> = all
                .iter()
                .filter(|m| m.function == function)
                .cloned()
                .collect();
            own.sort_by_key(harness_core::driver::Mutant::order_key);
            own.dedup_by_key(|m| m.order_key());
            let places = u32::try_from(own.len()).unwrap_or(u32::MAX);
            own.retain(|m| !tried.contains(&m.order_key()));
            let order = compiled_first(
                &own,
                std::slice::from_ref(&function),
                max,
                FUNCTION_DRAW_BUDGET,
                |file, line| kept.get(file).is_some_and(|l| !l.contains(&line)),
            );
            let first_index = next_index;
            next_index += order.len();
            let results = self.draw_on(&order, first_index, &trials)?;
            drawn_on.push(DrawnOn {
                function,
                places,
                results,
            });
        }
        let (mut stats, mut check) = evaluate_mutation(
            sites,
            &results,
            &drawn_on,
            &self.unit.symbols,
            policy,
            self.rulings,
        )?;
        harness_core::driver::say_left_out(&mut stats, &mut check, headers.left_out);
        Ok((stats, check))
    }

    /// The outcomes of `built`, the trial changes `order[..built.len()]`
    /// (in `dv/mut-<first_index + i>/`): those that changed the compiled
    /// code linked with the test program and run, `jobs` at a time; a run
    /// among others that ran out of time is run again alone ([`settle`],
    /// `again(true)` said first). One the test program missed and the
    /// person ruled out comes out [`MutantOutcome::RuledOut`].
    fn run_built(
        &self,
        order: &[harness_core::driver::Mutant],
        first_index: usize,
        built: Vec<Build>,
        trials: &Trials<'_>,
        again: &mut dyn FnMut(bool),
    ) -> Result<Vec<MutantOutcome>, Error> {
        let to_run: Vec<(usize, &PathBuf)> = built
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match b {
                Build::Object(obj) => Some((i, obj)),
                Build::Done(_) => None,
            })
            .collect();
        let ran = pool(to_run.len(), trials.jobs, &|k| {
            let (i, obj) = to_run[k];
            self.run_mutant(
                first_index + i,
                &order[i],
                obj,
                trials.driver_obj,
                trials.pinned,
                trials.confined,
                trials.originals,
                trials.dep_objects,
            )
        })?;
        again(trials.jobs > 1 && ran.iter().any(|t| matches!(t, Trial::TimedOut(_))));
        let mut ran = settle(ran, trials.jobs, |bin| {
            let trial = self.judge_mutant(trials.pinned, trials.confined_alone, bin)?;
            Ok(match trial {
                Trial::Done(outcome) => outcome,
                Trial::TimedOut(_) => MutantOutcome::Killed,
            })
        })?
        .into_iter();
        built
            .into_iter()
            .zip(order)
            .map(|(b, mutant)| match b {
                Build::Done(outcome) => Ok(outcome),
                Build::Object(_) => match ran.next() {
                    Some(MutantOutcome::Survived)
                        if self.rulings.contains_key(&mutant.order_key()) =>
                    {
                        Ok(MutantOutcome::RuledOut)
                    }
                    Some(outcome) => Ok(outcome),
                    None => Err(Error::Invariant(
                        "internal: a trial change was never run".to_string(),
                    )),
                },
            })
            .collect()
    }

    /// One function's own draw: `order` (its remaining places, at most
    /// [`FUNCTION_DRAW_BUDGET`]) built, compared and run `jobs` at a time,
    /// in rounds of `jobs`, until one is caught; what a round tried past
    /// that one is left out, so what is tried is the same whatever `jobs`
    /// is. Trial change `i` lives in `dv/mut-<first_index + i>/`.
    fn draw_on(
        &self,
        order: &[harness_core::driver::Mutant],
        first_index: usize,
        trials: &Trials<'_>,
    ) -> Result<Vec<(harness_core::driver::Mutant, MutantOutcome)>, Error> {
        let mut out = Vec::new();
        while out.len() < order.len() {
            let start = out.len();
            let round = &order[start..order.len().min(start + trials.jobs.max(1))];
            let built = pool(round.len(), trials.jobs, &|i| {
                self.build_mutant(first_index + start + i, &round[i], trials.originals)
            })?;
            let outcomes =
                self.run_built(round, first_index + start, built, trials, &mut |_| {})?;
            for (mutant, outcome) in round.iter().zip(outcomes) {
                out.push((mutant.clone(), outcome));
                if outcome == MutantOutcome::Killed {
                    return Ok(out);
                }
            }
        }
        Ok(out)
    }

    /// Build trial change `index` (`mutant`) in `dv/mut-<index>/` and
    /// compare its object with the original's: [`Build::Object`] when it
    /// changed the compiled code.
    fn build_mutant(
        &self,
        index: usize,
        mutant: &harness_core::driver::Mutant,
        originals: &[Original],
    ) -> Result<Build, Error> {
        let original = originals
            .iter()
            .find(|o| o.holds(&mutant.file))
            .ok_or_else(|| Error::Invariant(format!("mutant of unknown file {}", mutant.file)))?;
        let mutated = |bytes: &[u8]| {
            mutant.apply(bytes).ok_or_else(|| {
                Error::Invariant(format!(
                    "mutant span {}..{} does not fit {}",
                    mutant.start, mutant.end, mutant.file
                ))
            })
        };
        let dir = self.dv.join(format!("mut-{index}"));
        std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        if let Some(own) = original
            .headers
            .iter()
            .find(|h| h.header.rel == mutant.file)
        {
            let text = mutated(&own.header.bytes)?;
            return Ok(match own.compile(self.base, self.runner, &dir, &text)? {
                Err(_) => Build::Done(MutantOutcome::NotCompiled),
                Ok((_, object)) if object == own.object => Build::Done(MutantOutcome::Equivalent),
                Ok((path, _)) => Build::Object(path),
            });
        }
        let bytes = std::fs::read(&original.path).map_err(|e| Error::io(&original.path, e))?;
        let mutated = mutated(&bytes)?;
        let name = original
            .path
            .file_name()
            .ok_or_else(|| Error::Invariant(format!("{} has no file name", mutant.file)))?;
        let mutated_path = dir.join(name);
        std::fs::write(&mutated_path, &mutated).map_err(|e| Error::io(&mutated_path, e))?;

        // The mutated copy's own quoted includes must still find the
        // original's neighbours: its original directory is searched first.
        // Its `__FILE__` is the original's: the copy's folder is named as
        // the original's, so a file that prints where an error was raised
        // (zstd's fileio_asyncio.c, `EXM_THROW`) still compiles to the same
        // code when the change makes no difference.
        let includes = self.mutant_includes(&original.path)?;
        let map: Vec<String> = original
            .path
            .parent()
            .filter(|_| original.maps_file)
            .and_then(|own| file_map_flag(&dir, own))
            .into_iter()
            .collect();
        let Some(mutant_obj) = self.compile_object_with(&mutated_path, &dir, &includes, &map)?
        else {
            return Ok(Build::Done(MutantOutcome::NotCompiled));
        };
        let obj_bytes = std::fs::read(&mutant_obj).map_err(|e| Error::io(&mutant_obj, e))?;
        if obj_bytes == original.bytes {
            return Ok(Build::Done(MutantOutcome::Equivalent));
        }
        Ok(Build::Object(mutant_obj))
    }

    /// Link trial change `index` (`mutant`, built to `mutant_obj`) with the
    /// test program's object in `dv/mut-<index>/`, and run it under
    /// `confined`.
    #[allow(clippy::too_many_arguments)]
    fn run_mutant(
        &self,
        index: usize,
        mutant: &harness_core::driver::Mutant,
        mutant_obj: &Path,
        driver_obj: &Path,
        pinned: &DriverRun,
        confined: &Confinement<'_>,
        originals: &[Original],
        dep_objects: &[PathBuf],
    ) -> Result<Trial, Error> {
        let dir = self.dv.join(format!("mut-{index}"));
        // One link: the driver's object, the mutant's, and the other unit
        // files' objects, each compiled once with its own arguments.
        let mut inputs = vec![driver_obj.to_path_buf(), mutant_obj.to_path_buf()];
        inputs.extend(
            originals
                .iter()
                .filter(|o| !o.holds(&mutant.file))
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
            return Ok(Trial::Done(MutantOutcome::NotCompiled));
        }
        self.judge_mutant(pinned, confined, &bin)
    }

    /// Run the trial change's program `bin` and judge it ([`judge_run`]).
    /// Where the test program may run threads, a catch must be a catch on
    /// every run: one that was made only because the output varied (the
    /// planted bug's doing or not, no one run can tell) is made again
    /// [`CATCHES_CONFIRMED`] times, and one run that gives what the
    /// original gives takes it back. The strict reading: it can only
    /// lower what the test program is credited with.
    fn judge_mutant(
        &self,
        pinned: &DriverRun,
        confined: &Confinement<'_>,
        bin: &Path,
    ) -> Result<Trial, Error> {
        let trial = judge_run(confined.run_driver(bin)?, pinned, bin);
        if self.threaded {
            return a_catch_on_every_run(trial, || {
                Ok(judge_run(confined.run_driver(bin)?, pinned, bin))
            });
        }
        Ok(trial)
    }
}

/// How many more times a caught trial change is run where the test program
/// may run threads. The original gave one result on some sixty runs before
/// any bug was planted, so two are enough to take back a chance catch.
const CATCHES_CONFIRMED: usize = 2;

/// `trial`, taken back when it is a catch that `again`, asked
/// [`CATCHES_CONFIRMED`] more times, once gives as no difference at all.
fn a_catch_on_every_run(
    trial: Trial,
    again: impl Fn() -> Result<Trial, Error>,
) -> Result<Trial, Error> {
    if trial == Trial::Done(MutantOutcome::Killed) {
        for _ in 0..CATCHES_CONFIRMED {
            let once_more = again()?;
            if once_more == Trial::Done(MutantOutcome::Survived) {
                return Ok(once_more);
            }
        }
    }
    Ok(trial)
}

/// How one trial change came out among the others.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Trial {
    /// Its outcome, final.
    Done(MutantOutcome),
    /// Its run (the program at this path) ended by the time limit.
    TimedOut(PathBuf),
}

/// What the run of the trial change's program `bin` says: it survives only
/// by printing what the original printed AND leaving the same files, times
/// aside; any other output, a crash or a non-zero exit catches it; a run
/// ended by the time limit is [`Trial::TimedOut`] ([`settle`] decides).
fn judge_run(run: Result<DriverRun, RunFailure>, pinned: &DriverRun, bin: &Path) -> Trial {
    match run {
        Ok(run) if run.out == pinned.out && run.left.same_but_time(&pinned.left) => {
            Trial::Done(MutantOutcome::Survived)
        }
        Err(RunFailure::TimedOut { .. }) => Trial::TimedOut(bin.to_path_buf()),
        Ok(_)
        | Err(RunFailure::NotStarted(_) | RunFailure::Failed(_) | RunFailure::Exited { .. }) => {
            Trial::Done(MutantOutcome::Killed)
        }
    }
}

/// Every one of `count` trial changes, `jobs` at a time: `one(i)` builds
/// or runs trial change `i`; the results in index order, whatever order
/// they finished in. With one at a time they run on this thread in the
/// draw's order, as they always did. As [`crate::inputs_check::run_all`]: the
/// first error stops the workers (each finishes the trial change in its
/// hands) and is returned, an interrupt before any other.
fn pool<T: Send>(
    count: usize,
    jobs: usize,
    one: &(dyn Fn(usize) -> Result<T, Error> + Sync),
) -> Result<Vec<T>, Error> {
    let mut got: Vec<Option<T>> = (0..count).map(|_| None).collect();
    let mut failed: Option<Error> = None;
    crate::pool::run(
        count,
        jobs,
        one,
        &|result| result.is_err(),
        crate::pool::StopAt::Taken,
        |i, result| match result {
            Ok(trial) => got[i] = Some(trial),
            Err(e) => {
                if failed.is_none() || matches!(e, Error::Interrupted) {
                    failed = Some(e);
                }
            }
        },
    );
    if let Some(e) = failed {
        return Err(e);
    }
    got.into_iter()
        .enumerate()
        .map(|(i, trial)| {
            trial.ok_or_else(|| {
                Error::Invariant(format!("internal: trial change {i} has no result"))
            })
        })
        .collect()
}

/// The final outcomes of `trials`, in their order. With more than one at a
/// time, a trial change whose run ended by the time limit is run once more
/// ALONE (`again`, after the pool has finished, one after another) and only
/// that run counts. Why: a time-out counts as a catch only because the
/// original test program finishes far inside the limit (at most a third
/// of it, `MAX_DRIVER_RUN`); among other builds and runs a trial change
/// the test program does NOT catch, running as long as the original, can
/// pass the limit only because the machine is busy, and would count as
/// caught — a false catch that weakens the gate. A trial change caught by
/// another output, a crash or an exit is not run again (a busy machine
/// slows a run, it does not change how it ends). With one at a time every
/// run was alone: a time-out is a catch, and nothing is run again, as
/// before.
fn settle(
    trials: Vec<Trial>,
    jobs: usize,
    mut again: impl FnMut(&Path) -> Result<MutantOutcome, Error>,
) -> Result<Vec<MutantOutcome>, Error> {
    trials
        .into_iter()
        .map(|trial| match trial {
            Trial::Done(outcome) => Ok(outcome),
            Trial::TimedOut(_) if jobs <= 1 => Ok(MutantOutcome::Killed),
            Trial::TimedOut(bin) => again(&bin),
        })
        .collect()
}

/// What [`Ctx::mutant_includes`] gives: `original`'s own arguments, its
/// folder searched first by every quoted include.
pub(crate) fn mutant_args(base: &crate::Base, original: &Path) -> Result<FileArgs, Error> {
    let args = base.file_args(original)?;
    if base.part(original).is_some() {
        // A part's quoted includes search the folder of the file it was cut
        // from already.
        return Ok(args);
    }
    let orig_dir = original
        .parent()
        .ok_or_else(|| Error::Invariant(format!("{} has no parent", original.display())))?
        .to_path_buf();
    Ok(args.with_quote_first(orig_dir))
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
        self.compile_object_with(source, dir, &includes, &[])
    }

    /// `cc -c` of `source` into `<dir>/<stem>.o` with the mutant flags and
    /// `extra`; `None` when it does not compile.
    fn compile_object_with(
        &self,
        source: &Path,
        dir: &Path,
        args: &FileArgs,
        extra: &[String],
    ) -> Result<Option<PathBuf>, Error> {
        Ok(compile_object_in(self.runner, source, dir, args, extra)?.ok())
    }
}

/// `cc -c` of `source` into `<dir>/<stem>.o` with `args` and `extra`; the
/// compiler's words when it does not compile.
pub(crate) fn compile_object_in(
    runner: &Runner,
    source: &Path,
    dir: &Path,
    args: &FileArgs,
    extra: &[String],
) -> Result<Result<PathBuf, String>, Error> {
    let stem = source
        .file_stem()
        .ok_or_else(|| Error::Invariant(format!("{} has no file stem", source.display())))?;
    let mut name = stem.to_os_string();
    name.push(".o");
    let obj = dir.join(name);
    let cflags: Vec<String> = std::iter::once("-c".to_string())
        .chain(extra.iter().cloned())
        .collect();
    let built = crate::cc_outcome(
        runner,
        &CcInvocation {
            args,
            cflags: &cflags,
            quiet: true,
            out: &obj,
            inputs: &[source.to_path_buf()],
            libs: &[],
        },
    )?;
    Ok(built.map(|()| obj))
}

/// An original unit file compiled once with the mutants' flags.
struct Original {
    /// Its repo-relative path.
    rel: String,
    /// Its canonical path.
    path: PathBuf,
    /// Its object's bytes (Trivial Compiler Equivalence).
    bytes: Vec<u8>,
    /// Its object, linked with every mutant of another file.
    object: PathBuf,
    /// Whether the compiler took [`file_map_flag`] on it: a mutant's copy
    /// then gets it too, its `__FILE__` the original's. An older compiler
    /// without the flag compiles every copy as before.
    maps_file: bool,
    /// The headers of the piece's own it compiles, ready to be changed.
    headers: Vec<InACopy>,
}

impl Original {
    /// Whether a bug planted in `file` is in what this file compiles to.
    fn holds(&self, file: &str) -> bool {
        self.rel == file || self.headers.iter().any(|h| h.header.rel == file)
    }
}

/// What every run of a trial change shares: how many at a time, where they
/// run (among others, and alone), and what each is linked with.
struct Trials<'a> {
    /// How many are built and run at a time.
    jobs: usize,
    /// A run among others ([`settle`]).
    confined: &'a Confinement<'a>,
    /// A run alone.
    confined_alone: &'a Confinement<'a>,
    /// The test program's object.
    driver_obj: &'a Path,
    /// What the test program printed and left on the original C.
    pinned: &'a DriverRun,
    /// The unit's files, each compiled once.
    originals: &'a [Original],
    /// The pieces it calls or needs, and the stdout file, compiled once.
    dep_objects: &'a [PathBuf],
}

/// What building one trial change gave.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Build {
    /// Final already: it did not build, or it compiled to the original's
    /// very code (thrown out).
    Done(MutantOutcome),
    /// It changed the compiled code: its object, to link and run.
    Object(PathBuf),
}

/// `-fmacro-prefix-map=<from>=<to>`: `__FILE__` of a file compiled in
/// `from` reads as if it sat in `to`. Without it, a file that names
/// `__FILE__` (an error message, an `assert` of some C libraries) compiled
/// from a copy in `dv/mut-N/` never compiles to the original's very code,
/// and no planted bug in it is ever thrown out as making no difference:
/// zstd's fileio_asyncio.c, the run of 2026-12-19, counted 24 of 24, five
/// of its survivors a cast removed that changes nothing. `None` when a
/// folder holds `=` (the flag could not be read back) or is not UTF-8.
pub(crate) fn file_map_flag(from: &Path, to: &Path) -> Option<String> {
    let (from, to) = (from.to_str()?, to.to_str()?);
    (!from.contains('=') && !to.contains('=')).then(|| format!("-fmacro-prefix-map={from}={to}"))
}

/// The two builds the `opt-levels` check compares.
const O0_AND_O2: diff_lines::Sides<'static> = diff_lines::Sides {
    a: "the -O0 build",
    b: "the -O2 build",
};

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
        let run = format!("run {}", i + 1);
        return fail(
            "determinism",
            format!(
                "{run} {ANOTHER_RUN_PRINTS_OTHERWISE}{stream} (lens {} vs {}, first diff at byte \
                 {}) {} — the output depends on addresses, uninitialized memory or other run state",
                a.len(),
                b.len(),
                first_diff(a, b),
                diff_lines::words(
                    a,
                    b,
                    diff_lines::Sides {
                        a: &run,
                        b: "run 1"
                    }
                )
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
            "run {} {ANOTHER_RUN_LEFT_OTHERWISE}: {} — what the test program leaves depends on \
             the time, addresses or other run state",
            i + 1,
            left::two_run_differences(first, other).join("; ")
        ),
    ))
}

/// The check of runs that ended when two of them did not give the same: what
/// they printed first, then what they left. `None` when all did.
fn two_that_differ(outputs: &[RunOutput], lefts: &[Left]) -> Option<Check> {
    if outputs.windows(2).any(|two| two[0] != two[1]) {
        return Some(determinism_check(outputs));
    }
    lefts
        .windows(2)
        .any(|two| !two[0].same_but_time(&two[1]))
        .then(|| left_determinism(lefts))
        .flatten()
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

    /// Where threads run, a planted bug counts as caught only when every
    /// run of its program shows a difference: output that varies by itself
    /// catches nothing.
    #[test]
    fn a_catch_that_one_run_does_not_show_is_none() {
        let killed = || Trial::Done(MutantOutcome::Killed);
        let survived = || Trial::Done(MutantOutcome::Survived);
        let runs = std::cell::Cell::new(0);
        let then = |second: Trial, third: Trial| {
            runs.set(0);
            move |n: usize| match n {
                1 => second.clone(),
                _ => third.clone(),
            }
        };
        let judged = |first: Trial, later: &dyn Fn(usize) -> Trial| {
            a_catch_on_every_run(first, || {
                runs.set(runs.get() + 1);
                Ok(later(runs.get()))
            })
            .unwrap()
        };
        assert_eq!(judged(killed(), &then(killed(), killed())), killed());
        assert_eq!(runs.get(), CATCHES_CONFIRMED);
        assert_eq!(judged(killed(), &then(killed(), survived())), survived());
        assert_eq!(judged(killed(), &then(survived(), killed())), survived());
        // A missed one is not run again.
        assert_eq!(judged(survived(), &then(killed(), killed())), survived());
        assert_eq!(runs.get(), 0);
    }

    /// Half the cores by default, at least 1; the variable over it when it
    /// reads as a whole number of at least 1; never more than there are.
    #[test]
    fn how_many_trial_changes_run_at_a_time() {
        assert_eq!(trial_jobs(24, None, Some(10)), 5);
        assert_eq!(trial_jobs(24, None, Some(1)), 1);
        assert_eq!(trial_jobs(24, None, None), 1);
        assert_eq!(trial_jobs(3, None, Some(16)), 3);
        assert_eq!(trial_jobs(1, None, Some(16)), 1);
        assert_eq!(trial_jobs(0, None, Some(16)), 1);
        assert_eq!(trial_jobs(24, Some("1"), Some(16)), 1);
        assert_eq!(trial_jobs(24, Some(" 12 "), Some(2)), 12);
        assert_eq!(trial_jobs(5, Some("12"), Some(2)), 5);
        for unreadable in ["", "0", "-2", "many", "2.5"] {
            assert_eq!(
                trial_jobs(24, Some(unreadable), Some(8)),
                4,
                "{unreadable:?}"
            );
        }
    }

    fn done(o: MutantOutcome) -> Trial {
        Trial::Done(o)
    }

    fn timed_out(i: usize) -> Trial {
        Trial::TimedOut(PathBuf::from(format!("mut-{i}/bin")))
    }

    /// Trial change `i`'s made-up result: every third survives, the others
    /// are caught.
    fn made_up(i: usize) -> Trial {
        done(if i.is_multiple_of(3) {
            MutantOutcome::Survived
        } else {
            MutantOutcome::Killed
        })
    }

    /// More trial changes than workers, fewer, exactly one, none: every
    /// result in index order, each trial change built once; with several
    /// workers, on several threads.
    #[test]
    fn the_pool_gives_every_result_by_its_index() {
        use std::collections::HashSet;
        use std::sync::Mutex;
        for (count, jobs) in [(50, 4), (3, 8), (1, 4), (0, 4), (7, 1)] {
            let seen = Mutex::new(Vec::new());
            let threads = Mutex::new(HashSet::new());
            let got = pool(count, jobs, &|i| {
                // Later ones finish first: the order is the index's.
                std::thread::sleep(Duration::from_millis(((count - i) % 5) as u64));
                seen.lock().unwrap().push(i);
                threads.lock().unwrap().insert(std::thread::current().id());
                Ok(made_up(i))
            })
            .unwrap();
            assert_eq!(got, (0..count).map(made_up).collect::<Vec<_>>());
            let mut seen = seen.into_inner().unwrap();
            seen.sort_unstable();
            assert_eq!(seen, (0..count).collect::<Vec<_>>(), "{count} {jobs}");
            let threads = threads.into_inner().unwrap();
            if count > 1 && jobs > 1 {
                assert!(threads.len() > 1, "{count} {jobs}: one thread did all");
                assert!(threads.len() <= jobs.min(count));
            }
        }
    }

    /// One at a time: on this thread, in sample order, as before; the first
    /// error stops it there.
    #[test]
    fn one_at_a_time_runs_here_in_order() {
        let order = std::sync::Mutex::new(Vec::new());
        let here = std::thread::current().id();
        pool(6, 1, &|i| {
            assert_eq!(std::thread::current().id(), here);
            order.lock().unwrap().push(i);
            Ok(made_up(i))
        })
        .unwrap();
        assert_eq!(order.into_inner().unwrap(), [0, 1, 2, 3, 4, 5]);
        let order = std::sync::Mutex::new(Vec::new());
        let err = pool(6, 1, &|i| {
            order.lock().unwrap().push(i);
            if i == 2 {
                Err(Error::Invariant("cc could not start".into()))
            } else {
                Ok(made_up(i))
            }
        })
        .unwrap_err();
        assert!(matches!(err, Error::Invariant(ref w) if w == "cc could not start"));
        assert_eq!(order.into_inner().unwrap(), [0, 1, 2]);
    }

    /// An error in one worker (a tool that could not run, not a trial
    /// change that does not compile) stops the others and is the result;
    /// an interrupt wins over an error that came first.
    #[test]
    fn an_error_in_one_worker_stops_the_others() {
        let started = AtomicUsize::new(0);
        let err = pool(400, 4, &|i| {
            started.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(2));
            if i == 3 {
                Err(Error::Invariant("cc could not start".into()))
            } else {
                Ok(made_up(i))
            }
        })
        .unwrap_err();
        assert!(matches!(err, Error::Invariant(ref w) if w == "cc could not start"));
        let started = started.load(Ordering::SeqCst);
        assert!(started < 400, "the others went on: {started}");

        // Job 0 fails only once job 1 has begun (however late its thread
        // starts on a busy machine), so job 1 is always handed out.
        let both = std::sync::Barrier::new(2);
        let err = pool::<Trial>(2, 2, &|i| {
            both.wait();
            if i == 0 {
                Err(Error::Invariant("first".into()))
            } else {
                std::thread::sleep(Duration::from_millis(50));
                Err(Error::Interrupted)
            }
        })
        .unwrap_err();
        assert!(matches!(err, Error::Interrupted), "{err:?}");
    }

    /// Among others, a time-out is run again alone and only that run
    /// counts: one that finishes alone, printing what the original printed,
    /// is NOT caught; one that times out again is. Nothing else is run
    /// again. One at a time, a time-out is a catch and nothing is run again.
    #[test]
    fn settle_runs_a_time_out_among_others_again_alone() {
        let trials = || {
            vec![
                done(MutantOutcome::Killed),
                timed_out(1),
                done(MutantOutcome::Survived),
                timed_out(3),
                done(MutantOutcome::NotCompiled),
                done(MutantOutcome::Equivalent),
            ]
        };
        let mut ran = Vec::new();
        let got = settle(trials(), 4, |bin| {
            ran.push(bin.to_path_buf());
            // mut-1 finishes alone as the original did; mut-3 times out
            // again (a catch).
            Ok(if bin == Path::new("mut-1/bin") {
                MutantOutcome::Survived
            } else {
                MutantOutcome::Killed
            })
        })
        .unwrap();
        assert_eq!(
            got,
            [
                MutantOutcome::Killed,
                MutantOutcome::Survived,
                MutantOutcome::Survived,
                MutantOutcome::Killed,
                MutantOutcome::NotCompiled,
                MutantOutcome::Equivalent,
            ]
        );
        assert_eq!(
            ran,
            [PathBuf::from("mut-1/bin"), PathBuf::from("mut-3/bin")],
            "only the time-outs, in index order"
        );
        let got = settle(trials(), 1, |_| panic!("nothing runs again")).unwrap();
        assert_eq!(got[1], MutantOutcome::Killed);
        assert_eq!(got[3], MutantOutcome::Killed);
        let err = settle(trials(), 2, |_| Err(Error::Interrupted)).unwrap_err();
        assert!(matches!(err, Error::Interrupted));
    }

    /// What a run says: the same output and files survive; another output,
    /// a crash or an exit is a catch at once; only a time-out waits.
    #[test]
    fn only_a_time_out_waits_for_a_run_alone() {
        let pinned = DriverRun {
            out: out(b"same\n", b""),
            left: Left::empty(),
        };
        let bin = Path::new("mut-0/bin");
        let ran = |stdout: &[u8]| {
            Ok(DriverRun {
                out: out(stdout, b""),
                left: Left::empty(),
            })
        };
        assert_eq!(
            judge_run(ran(b"same\n"), &pinned, bin),
            done(MutantOutcome::Survived)
        );
        assert_eq!(
            judge_run(ran(b"other\n"), &pinned, bin),
            done(MutantOutcome::Killed)
        );
        assert_eq!(
            judge_run(Err(RunFailure::Failed("overflow".into())), &pinned, bin),
            done(MutantOutcome::Killed)
        );
        assert_eq!(
            judge_run(
                Err(RunFailure::Exited {
                    words: "signal 11".into(),
                    code: None,
                    stdout_len: 0,
                    stderr: Vec::new(),
                }),
                &pinned,
                bin
            ),
            done(MutantOutcome::Killed)
        );
        assert_eq!(
            judge_run(
                Err(RunFailure::TimedOut {
                    secs: 10,
                    stdout_len: 0,
                    ending: String::new(),
                    by_line: true,
                    printed: Vec::new(),
                }),
                &pinned,
                bin
            ),
            Trial::TimedOut(bin.to_path_buf())
        );
    }

    /// The compiler's directive pass, as clang prints it: a branch the
    /// build drops is printed empty (a long one is jumped over by a
    /// marker); a header's lines belong to the header.
    #[test]
    fn the_lines_a_build_compiles_are_read_from_its_directive_pass() {
        let out = "# 1 \"/r/k.c\"\n# 1 \"<built-in>\" 1\n# 1 \"<built-in>\" 3\n\
                   # 1 \"/r/k.c\" 2\n# 1 \"/r/h.h\" 1\nint h(void);\n# 2 \"/r/k.c\" 2\n\
                   #define X 1\n\n\n\n\n\n\nint live(int a) {\n  return a - 1;\n}\n\
                   # 40 \"/r/k.c\"\nint g(int y) {\n  return y * 2;\n}\n";
        let got = compiled_lines(out.as_bytes(), Path::new("/r/k.c")).unwrap();
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            [2, 9, 10, 11, 40, 41, 42]
        );
        assert_eq!(
            compiled_lines(out.as_bytes(), Path::new("/r/other.c")),
            None
        );
        assert_eq!(
            compiled_lines(b"# 1 \"/r/k.c\"\n\n\n", Path::new("/r/k.c")),
            None
        );
        assert_eq!(line_marker("# 12 \"a b.c\" 2"), Some((12, "a b.c")));
        assert_eq!(line_marker("#line 3 \"x.c\""), Some((3, "x.c")));
        assert_eq!(line_marker("# define X 1"), None);
        assert_eq!(line_marker("#define X 1"), None);
    }

    /// Bugs on lines the build drops are drawn last; the rest keep the
    /// draw's own order, so a file without `#if` code draws as before.
    #[test]
    fn bugs_in_a_dropped_branch_are_drawn_last() {
        let m = |line: u32, start: usize| harness_core::driver::Mutant {
            file: "src/a.c".into(),
            start,
            end: start + 1,
            replacement: "-".into(),
            operator: "arith".into(),
            line,
            function: "f".into(),
            was: "+".into(),
        };
        let all: Vec<_> = (0..30)
            .map(|i| m(if i % 3 == 0 { 7 } else { 1 }, i))
            .collect();
        let symbols = ["f".to_string()];
        let order = compiled_first(&all, &symbols, 24, 96, |_, line| line == 7);
        assert_eq!(order.len(), 30);
        assert!(order[..20].iter().all(|m| m.line == 1), "{order:?}");
        assert!(order[20..].iter().all(|m| m.line == 7), "{order:?}");
        // Nothing dropped: the draw as it is.
        assert_eq!(
            compiled_first(&all, &symbols, 24, 96, |_, _| false),
            draw_order(&all, &symbols, 24, 96)
        );
        // The budget holds for both together.
        assert_eq!(
            compiled_first(&all, &symbols, 24, 25, |_, line| line == 7).len(),
            25
        );
    }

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
        let got = mutation_sites(&unit_c, &[], &unit_c).unwrap();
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
        let got = mutation_sites(&unit_c, &[], &unit_c).unwrap();
        assert!(got.iter().all(|m| m.start > body_end), "{got:?}");
        let logic: Vec<_> = every.into_iter().filter(|m| m.start > body_end).collect();
        assert_eq!(got, logic);
        let sampled = harness_core::driver::sample_mutants(&got, &["look".to_string()], 1000);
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
        // The lines themselves are shown, not only where they differ.
        let lines = determinism_check(&outs(&[b"a\nx 1\n", b"a\nx 1\n", b"a\nx 2\n"]));
        assert_eq!(
            lines.detail,
            "run 3 printed something else than run 1 (lens 6 vs 6, first diff at byte 4) at line \
             2, after \"a\": run 3 printed \"x 2\", run 1 \"x 1\" — the output depends on \
             addresses, uninitialized memory or other run state"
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
