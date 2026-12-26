//! A project's own tests, run by the tool (`harness own-tests run`,
//! docs/topics/own-tests.md, docs/SCHEMAS.md "`<ledger>/own-tests/`"). The
//! rule is [`harness_core::own_tests`]'s: the person's command and nothing
//! made up; the program all in C, then a stand-in that only fails, then the
//! program as it stands; each run in a fresh copy of the project, inside the
//! confinement, every process gone at its end; no model is asked, and nothing
//! of the project changes outside the tool's own folder, where the builds write
//! their files (the results and the logs are the command's to write).
//!
//! The two programs are built by [`crate::inputs_check::build_two`], the code
//! `harness build --to` and `harness inputs check` build theirs with. The
//! runs are [`run`]'s, the confinement
//! [`crate::sandbox::render_own_tests_profile`]'s.

pub(crate) mod copy;
mod log;
mod run;
#[cfg(test)]
pub(crate) use run::TESTRUN_C;

pub(crate) use run::{wait_for_live_runs, Live};

use crate::inputs_check::{build_two, InputsProgress, Two, TwoBuilt};
use crate::sandbox::{render_own_tests_profile, sandbox_mode, HostDirs, OwnTestsSpec};
use crate::scrub::Scrubber;
use harness_core::build_to::Pieces;
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::own_tests::{
    self as ot, Ended, Given, RunReport, Suite, SuiteReport, OWN_ENV, PROGRAM, RUNS,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The command's scratch folder under the ledger's `build/`: a dotted name,
/// so no unit id can be it (as `.build-to`).
pub const OWN_TESTS_BUILD_DIR: &str = ".own-tests";

/// The stand-in: under any name and with any arguments it prints nothing and
/// ends with 1. No compiler makes it.
const STAND_IN: &str = "#!/bin/sh\nexit 1\n";

/// The `PATH` of a run: the system's own four folders.
const RUN_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// The folder of a run's scratch that holds the program under test, which
/// the run may read and start, not write.
const PROGRAM_DIR: &str = "program";

/// What [`OwnTests::open`] came to.
pub enum OwnTestsOpened {
    /// Nothing is run; the sentence says why and the way out.
    Refused(String),
    /// Both programs are built.
    Ready(Box<OwnTests>),
}

/// The programs, built, and the helper that makes the runs.
pub struct OwnTests {
    two: Two,
    pieces: Pieces,
    root: PathBuf,
    host: HostDirs,
    helper: run::Helper,
    scrubber: Scrubber,
}

/// What a suite's runs say while they are made.
pub enum OwnTestsTold<'a> {
    /// A run is about to be made.
    Starting(Given),
    /// A run ended.
    Ended(&'a RunReport),
    /// Something of the copy to say once.
    Note(String),
}

/// A suite's runs, made.
#[derive(Debug)]
pub struct OwnTestsRan {
    /// The suite's report.
    pub report: SuiteReport,
    /// Each run's log, in order.
    pub logs: Vec<(Given, Vec<u8>)>,
    /// The last lines of the log that explains the outcome, when one does.
    pub last: Vec<String>,
}

impl OwnTests {
    /// Build both programs of `target`. Refused, with nothing built, where
    /// there is no confinement and for a library.
    pub fn open(
        target: &TargetContext,
        progress: &mut dyn InputsProgress,
    ) -> Result<OwnTestsOpened, Error> {
        let scrubber = Scrubber::from_env(&target.root);
        Self::open_inner(target, progress, &scrubber).map_err(|e| scrubber.scrub_error(e))
    }

    fn open_inner(
        target: &TargetContext,
        progress: &mut dyn InputsProgress,
        scrubber: &Scrubber,
    ) -> Result<OwnTestsOpened, Error> {
        let refused = |words: String| Ok(OwnTestsOpened::Refused(words));
        if sandbox_mode() == "none" {
            return refused(ot::NO_CONFINEMENT.to_string());
        }
        if let Some(words) = ot::library_refusal(target.tool.as_deref()) {
            return refused(words);
        }
        let root = target
            .root
            .canonicalize()
            .map_err(|e| Error::io(&target.root, e))?;
        let host = HostDirs::from_env()?;
        if host.tmpdir.as_deref().is_some_and(|t| t.starts_with(&root)) {
            return refused(
                "your temporary folder (TMPDIR) is inside the project, so a copy of the project \
                 would hold itself: set TMPDIR to a folder outside it"
                    .into(),
            );
        }
        let two = match build_two(target, OWN_TESTS_BUILD_DIR, false, progress)? {
            TwoBuilt::Refused(words) => return refused(words),
            TwoBuilt::Built(two) => *two,
        };
        if let Err(words) = &two.mixed {
            return refused(format!(
                "the program as it stands does not build, so no test was run: {}",
                scrubber.apply(words)
            ));
        }
        let pieces = two.counted(target);
        let helper = run::helper(&host)?;
        Ok(OwnTestsOpened::Ready(Box::new(OwnTests {
            two,
            pieces,
            root,
            host,
            helper,
            scrubber: scrubber.clone(),
        })))
    }

    /// The pieces of the program as it stands, counted as `harness state
    /// status` counts them.
    pub fn pieces(&self) -> Pieces {
        self.pieces
    }

    /// Make the runs of `suite`, one after another, as far as they are worth
    /// making ([`ot::judge`]). `limit` is a test hook: the time one run may
    /// take, in place of the suite's `minutes`.
    pub fn run_suite(
        &self,
        suite: &Suite,
        limit: Option<Duration>,
        told: &mut dyn FnMut(OwnTestsTold<'_>),
    ) -> Result<OwnTestsRan, Error> {
        self.suite_inner(suite, limit, told)
            .map_err(|e| self.scrubber.scrub_error(e))
    }

    fn suite_inner(
        &self,
        suite: &Suite,
        limit: Option<Duration>,
        told: &mut dyn FnMut(OwnTestsTold<'_>),
    ) -> Result<OwnTestsRan, Error> {
        let limit = limit.unwrap_or(Duration::from_secs(u64::from(suite.minutes) * 60));
        let ran_at = harness_core::ledger::now_utc();
        let program = suite.program.clone().unwrap_or(self.two.name.clone());
        // What decides is asked of the program itself, not of the count made
        // for the words ([`OwnTests::pieces`]).
        let any_rust = self.two.pieces.iter().any(|p| p.in_use == "rust");
        // One folder for all three, emptied between them: each run has the
        // same paths as the others, so their logs can be laid side by side.
        let scratch = Scratch::new()?;
        let beside = Beside::new()?;
        let mut runs: Vec<RunReport> = Vec::new();
        let mut logs = Vec::new();
        let mut copied: Option<copy::Copied> = None;
        let outcome = loop {
            let ended: Vec<&Ended> = runs.iter().map(|r| &r.ended).collect();
            if let Some(outcome) = ot::judge(&ended, any_rust) {
                break outcome;
            }
            let given = RUNS[runs.len()];
            told(OwnTestsTold::Starting(given));
            let copy = scratch.lay_out(&self.root)?;
            match &copied {
                None if !copy.skipped.is_empty() => told(OwnTestsTold::Note(format!(
                    "not in the copy, for it is no file, folder or link: {}",
                    harness_core::text::safe_line(&copy.skipped.join(", "))
                ))),
                // Two runs of two projects compare nothing.
                Some(before) if before.digest != copy.digest => {
                    return Err(Error::Invariant(format!(
                        "own-tests: {}: a file of the project changed while the tests ran, so \
                         the runs cannot be compared: run this again while nothing changes it",
                        suite.name
                    )))
                }
                _ => {}
            }
            copied = Some(copy);
            let path = scratch.place(given, &program, &self.two)?;
            let (report, log) = self.one(suite, given, &path, (&scratch.0, &beside.0), limit)?;
            told(OwnTestsTold::Ended(&report));
            runs.push(report);
            logs.push((given, log));
        };
        scratch.remove(told);
        let last = ot::explained_by(outcome, &runs)
            .and_then(|given| logs.iter().find(|(g, _)| *g == given))
            .map(|(_, log)| ot::last_lines(log))
            .unwrap_or_default();
        Ok(OwnTestsRan {
            report: SuiteReport {
                suite: suite.clone(),
                ran_at,
                outcome,
                program,
                pieces: self.pieces.of,
                stay_c: self.pieces.stay_c,
                accepted: self.two.pieces.clone(),
                runs,
            },
            logs,
            last,
        })
    }

    /// One run in the laid-out `scratch`, its program at `path`, the empty
    /// folder `beside` it.
    fn one(
        &self,
        suite: &Suite,
        given: Given,
        path: &str,
        (scratch, beside): (&Path, &Path),
        limit: Duration,
    ) -> Result<(RunReport, Vec<u8>), Error> {
        let profile = render_own_tests_profile(&OwnTestsSpec {
            host: &self.host,
            target_root: &self.root,
            run: scratch,
        })?;
        // Only what is set here reaches the person's lines: `PATH`, a `HOME`
        // and a `TMPDIR` of the run's own, and the word to the sanitizers to
        // start no symbolizer (`atos` asks for control of the program that
        // failed, for which macOS may ask the person's password); then the
        // suite's `env` on top (which may not set the two folders).
        let mut env = BTreeMap::from([("PATH".to_string(), RUN_PATH.to_string())]);
        env.extend(
            crate::sanitizer_words::ENV
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string())),
        );
        env.extend(
            suite
                .env
                .iter()
                .map(|(name, value)| (name.clone(), value.replace(PROGRAM, path))),
        );
        for (name, dir) in OWN_ENV.into_iter().zip(["home", "tmp"]) {
            env.insert(name.to_string(), scratch.join(dir).display().to_string());
        }
        let first: Vec<String> = suite
            .first
            .iter()
            .map(|line| ot::line_with(line, path))
            .collect();
        let ran = run::run(&run::RunSpec {
            helper: &self.helper,
            profile: &profile,
            folder: scratch,
            beside,
            cwd: &scratch.join("project"),
            env: &env,
            first: &first,
            run: &ot::line_with(&suite.run, path),
            limit,
        })?;
        let ended = match ran.end {
            run::End::Command(code) => Ended::Ended { code },
            run::End::Limit => Ended::OutOfTime,
            run::End::FirstLimit { at } => Ended::NotPreparedInTime {
                line: suite.first[at].clone(),
            },
            run::End::First { at, code } => Ended::CouldNotBePrepared {
                line: suite.first[at].clone(),
                code,
            },
            run::End::NotStarted => Ended::CouldNotBeStarted,
        };
        Ok((
            RunReport {
                given,
                ended,
                seconds: (ran.took.as_secs_f64() * 10.0).round() / 10.0,
                log: ot::log_rel(&suite.name, given),
                log_bytes: ran.log.len() as u64,
                log_cut: ran.cut,
            },
            ran.log,
        ))
    }
}

/// The folder a suite's runs are made in, `$TMPDIR/ruharness-own-tests-
/// <random>`: `project` (the copy), `home` and `tmp`, which a run may write,
/// and `program`, which it may not. Removed when dropped, and by
/// [`crate::remove_live_scratch_dirs`] when a signal ends the harness.
struct Scratch(PathBuf);

/// An empty folder in the same place, `$TMPDIR/ruharness-own-tests-beside-
/// <random>`, which no run may read: by it the helper tells a run's processes
/// from those of another sandbox (`testrun.c`). Removed as [`Scratch`] is.
struct Beside(PathBuf);

impl Beside {
    fn new() -> Result<Beside, Error> {
        crate::featuremap::fresh_live_dir("ruharness-own-tests-beside-", "the runs of your tests")
            .map(Beside)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        crate::featuremap::drop_live_dir(&self.0);
    }
}

impl Scratch {
    fn new() -> Result<Scratch, Error> {
        crate::featuremap::fresh_live_dir("ruharness-own-tests-", "the runs of your tests")
            .map(Scratch)
    }

    /// Empty it, and lay out what a run starts from but its program.
    fn lay_out(&self, root: &Path) -> Result<copy::Copied, Error> {
        for dir in ["project", "home", "tmp", PROGRAM_DIR] {
            crate::clear::remove(&self.0.join(dir))?;
        }
        for dir in ["home", "tmp", PROGRAM_DIR] {
            let dir = self.0.join(dir);
            std::fs::create_dir(&dir).map_err(|e| Error::io(&dir, e))?;
        }
        copy::copy_project(root, &self.0.join("project"))
    }

    /// Put the program of `given` in under `name`; its path.
    fn place(&self, given: Given, name: &str, two: &Two) -> Result<String, Error> {
        let path = self.0.join(PROGRAM_DIR).join(name);
        match given {
            Given::C => std::fs::copy(&two.c_bin, &path).map(|_| ()),
            Given::AsItStands => std::fs::copy(&two.m_bin, &path).map(|_| ()),
            Given::StandIn => std::fs::write(&path, STAND_IN),
        }
        .map_err(|e| Error::io(&path, e))?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| Error::io(&path, e))?;
        path.to_str().map(str::to_string).ok_or_else(|| {
            Error::Invariant("your temporary folder's name is not UTF-8: set TMPDIR to one".into())
        })
    }

    /// Remove it now, and say so when it cannot be.
    fn remove(self, told: &mut dyn FnMut(OwnTestsTold<'_>)) {
        if let Err(e) = crate::clear::remove(&self.0) {
            told(OwnTestsTold::Note(format!(
                "the runs' own folder could not be removed ({e}): you can remove it yourself"
            )));
            // Said here: not tried and said a second time.
            crate::featuremap::forget_live_dir(&self.0);
            std::mem::forget(self);
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        crate::featuremap::drop_live_dir(&self.0);
    }
}
