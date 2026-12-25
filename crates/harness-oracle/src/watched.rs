//! Which of the C's functions run on real inputs ([`harness_core::watched`]):
//! after `harness inputs check` has compared the two programs and written
//! its report, [`watch`] builds the copy of the C that the features map
//! builds and makes some of the same runs on it. The comparison is over by
//! then: nothing here changes it, and what cannot be done is written in the
//! record instead.

use crate::confine::{Collected, Confinement, Given, Left, NotesFile, ScenarioEnd};
use crate::exec::Runner;
use crate::featuremap::{copy_that_notes, decode_notes, Copied, MapProgress};
use crate::features::place;
use crate::inputs_check::{InputsProgress, RanOn, INPUTS_CHECK_BUILD_DIR};
use crate::scrub::Scrubber;
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::features::{self, FeatureSnapshot, ScenarioRecord};
use harness_core::inputs_check::{self as ic, FoundInput, Report, Shape, Skip};
use harness_core::ledger::Ledger;
use harness_core::watched::{self, MadeFrom, NotCounted, Of, Record};
use harness_core::Facts;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The watching's build folder under the ledger's `build/`: a dotted name,
/// so no unit id can be it, and not the features map's own.
pub const WATCHED_BUILD_DIR: &str = ".inputs-watched";

/// How often progress is said while the runs go.
const PROGRESS_EVERY: Duration = Duration::from_secs(10);

/// Why nothing was watched where the files are no longer those the comparison
/// ran on.
const FILES_CHANGED: &str =
    "the files the program runs on changed while the check ran: run it again";

/// The digest of the first `at_most` inputs as they are now. Reads them.
fn files_now(target: &TargetContext, ledger: &Ledger, at_most: usize) -> String {
    watched::files_digest(&ic::gather(&target.root, &ledger.dir(), at_most).inputs)
}

/// What a record of `target` would be made from today: `forms` of the
/// command on the first `at_most` inputs. Reads those files.
pub(crate) fn made_from(
    target: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    forms: &[Shape],
    at_most: usize,
) -> Result<MadeFrom, Error> {
    Ok(MadeFrom {
        facts: features::facts_digest(facts)?,
        program: features::program_digest_now(target, facts),
        name: features::program_name(&target.config),
        platform: features::platform(),
        probe: features::MAP_PROBE.to_string(),
        forms: watched::plain_forms(forms),
        at_most,
        files: files_now(target, ledger, at_most),
    })
}

/// Watch which of the C's functions the runs of `report`, the comparison just
/// made of `target`, run: its forms of the command on the first of its files, at most
/// [`MAX_REAL_INPUTS`] (the choice the check of the program's start makes),
/// the judge's samples among them. `None` when the comparison ran nothing:
/// there is nothing of it to watch. Whatever cannot be done is in the record.
/// An error is an interrupt, or that what the record would be held to could
/// not be worked out: there is no record then.
pub fn watch(
    target: &TargetContext,
    report: &Report,
    ran_on: &RanOn,
    progress: &mut dyn InputsProgress,
) -> Result<Option<Record>, Error> {
    if report.counts.runs == 0 {
        return Ok(None);
    }
    let scrubber = Scrubber::from_env(&target.root);
    let (files, at_most) = (ran_on.inputs.len(), ran_on.at_most);
    let ledger = Ledger::of(target);
    let of = Of {
        ran_at: report.ran_at.clone(),
        runs: report.counts.runs,
        files: report.counts.inputs_run as u64,
    };
    // Without the scan there is nothing to name a function by; of the files
    // it is known all the same which the comparison ran on.
    let facts = match crate::load_facts(target) {
        Ok(facts) => facts,
        Err(e) => {
            let from = MadeFrom {
                facts: String::new(),
                program: features::STALE_PROGRAM.to_string(),
                name: features::program_name(&target.config),
                platform: features::platform(),
                probe: features::MAP_PROBE.to_string(),
                forms: watched::plain_forms(&report.shapes),
                at_most,
                files: ran_on.digest.clone(),
            };
            let why = scrubber.apply(&e.to_string());
            return Ok(Some(Record::new(from, of, files as u64).could_not(&why)));
        }
    };
    // What it is made from, before anything is built: a C file changed
    // meanwhile makes the record old, never current for what it did not run.
    let from = made_from(target, &ledger, &facts, &report.shapes, at_most)?;
    let stale = from.program == features::STALE_PROGRAM;
    let same_files = from.files == ran_on.digest;
    let record = Record::new(from, of, files as u64);
    if stale {
        return Ok(Some(record.could_not(
            "the program's C changed since the scan (a file added, changed or gone): scan the \
             project first",
        )));
    }
    if !same_files {
        return Ok(Some(record.could_not(FILES_CHANGED)));
    }
    let made = runs(
        target,
        &ledger,
        &facts,
        (report, ran_on),
        record.clone(),
        progress,
    );
    match made {
        Ok(mut record) => {
            // Nor did one change under these runs.
            let files = files_now(target, &ledger, at_most);
            if files != ran_on.digest {
                record.made_from.files = files;
                record = record.could_not(FILES_CHANGED);
            }
            Ok(Some(record))
        }
        Err(Error::Interrupted) => Err(Error::Interrupted),
        // The words of the copy's making are the features map's.
        Err(e) => {
            let why = scrubber.apply(&e.to_string());
            Ok(Some(
                record.could_not(&why.replace("the features map", "the tool")),
            ))
        }
    }
}

/// The map's progress lines as the check's, which start small: a line per
/// step, and of the many a step may say, one every [`PROGRESS_EVERY`].
struct Said<'a> {
    /// Where they go.
    to: &'a mut dyn InputsProgress,
    /// The step last said (a line up to its `…`), and when.
    last: (String, Instant),
}

impl MapProgress for Said<'_> {
    fn message(&mut self, text: &str) {
        let step = text.split('…').next().unwrap_or(text);
        if step == self.last.0 && self.last.1.elapsed() < PROGRESS_EVERY {
            return;
        }
        self.last = (step.to_string(), Instant::now());
        let mut chars = text.chars();
        let first = chars.next().map(|c| c.to_ascii_lowercase());
        self.to
            .message(&first.into_iter().chain(chars).collect::<String>());
    }

    fn scenario(&mut self, _: &ScenarioRecord, _: usize, _: usize) {}
}

/// What one run came to.
type Ran = Result<Vec<(String, String)>, NotCounted>;

/// Build the copy and make the runs; `record` with what they came to.
fn runs(
    target: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    (report, ran_on): (&Report, &RanOn),
    mut record: Record,
    progress: &mut dyn InputsProgress,
) -> Result<Record, Error> {
    let mut said = Said {
        to: progress,
        last: (String::new(), Instant::now()),
    };
    let copied = copy_that_notes(target, facts, WATCHED_BUILD_DIR, false, &mut said)?;
    let name = features::program_name(&target.config);
    // The C program the comparison ran, and no other.
    let compared = ledger
        .build_dir()
        .join(INPUTS_CHECK_BUILD_DIR)
        .join("c")
        .join(&name);
    if harness_core::hash::file_hash(&compared)? != report.programs.c {
        return Err(Error::Invariant(
            "the C program that was compared is no longer in its build folder".to_string(),
        ));
    }
    // One name, each in a folder of its own: a program that prints its own
    // path prints the same (the runs are made side by side, so they cannot
    // take turns at one path, as the map's do).
    let (plain, probed) = (
        copied.build.join("c").join(&name),
        copied.build.join("n").join(&name),
    );
    place(&compared, &plain)?;
    place(&copied.probed, &probed)?;
    let inputs = &ran_on.inputs;
    let run_runner = Runner {
        timeout: Duration::from_secs(record.run_timeout_secs),
        ..copied.runner.clone()
    };
    let one = One {
        confined: Confinement {
            runner: &run_runner,
            host: copied.host.as_ref(),
            target_root: &copied.root,
        },
        copied: &copied,
        plain,
        probed,
        forms: &report.shapes,
        inputs,
    };
    let jobs = report.shapes.len() * inputs.len();
    progress.message(&format!(
        "watching which of the C's functions run, in {} of the {} runs…",
        ic::thousands(jobs as u64),
        ic::thousands(report.counts.runs)
    ));
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut not_counted: BTreeMap<String, u64> = BTreeMap::new();
    let mut failed: Option<Error> = None;
    let (mut done, mut said) = (0u64, Instant::now());
    crate::pool::run(
        jobs,
        ic::WORKERS,
        &|i| one.run(i),
        &|ran: &Result<Ran, Error>| ran.is_err(),
        crate::pool::StopAt::Taken,
        |_, ran| {
            done += 1;
            match ran {
                Ok(Ok(functions)) => {
                    record.watched += 1;
                    seen.extend(functions);
                }
                Ok(Err(why)) => *not_counted.entry(why.token().to_string()).or_default() += 1,
                Err(e) if failed.is_none() || matches!(e, Error::Interrupted) => failed = Some(e),
                Err(_) => {}
            }
            if failed.is_none() && said.elapsed() >= PROGRESS_EVERY {
                progress.message(&format!(
                    "watched {} of {} runs",
                    ic::thousands(done),
                    ic::thousands(jobs as u64)
                ));
                said = Instant::now();
            }
        },
    );
    if let Some(e) = failed {
        return Err(e);
    }
    record.not_counted = not_counted;
    record.functions = seen.into_iter().collect();
    record.unwatched = copied.unwatched();
    Ok(record)
}

/// What every run shares.
struct One<'a> {
    /// How the programs run.
    confined: Confinement<'a>,
    /// The copy.
    copied: &'a Copied,
    /// The C program, where it runs.
    plain: PathBuf,
    /// The copy that notes, where it runs.
    probed: PathBuf,
    /// The forms of the command.
    forms: &'a [Shape],
    /// The files.
    inputs: &'a [FoundInput],
}

impl One<'_> {
    /// Run job `i` (form `i / files`, file `i % files`) on the C program and,
    /// when it ended by itself, on the copy: what the copy alone does is not
    /// the C's, and notes of a run that did otherwise say nothing of what the
    /// C runs.
    fn run(&self, i: usize) -> Result<Ran, Error> {
        let form = &self.forms[i / self.inputs.len()];
        let input = &self.inputs[i % self.inputs.len()];
        if !crate::inputs_check::can_run(form) {
            return Ok(Err(NotCounted::Skipped(Skip::FileUnusable)));
        }
        let Ok(bytes) = input.bytes() else {
            return Ok(Err(NotCounted::Skipped(Skip::InputUnreadable)));
        };
        let name = form.run_name(&input.run_name);
        let argv = form.argv(&name);
        let args: Vec<&str> = argv.iter().map(String::as_str).collect();
        let run = |bin: &Path, read: bool| {
            self.confined.run_scenario(
                bin,
                &args,
                Given::in_form(form, &name, &bytes),
                Some(NotesFile {
                    len: self.copied.index.len() as u64 + 1,
                    read,
                }),
                form.stdout(),
                &form.variables(),
            )
        };
        let c = run(&self.plain, false)?;
        if let Some(why) = crate::inputs_check::c_unusable(&c) {
            return Ok(Err(NotCounted::Skipped(why)));
        }
        let noted = run(&self.probed, true)?;
        match noted.end {
            ScenarioEnd::Exited(_) if noted.after == Left::TooMuch => {
                return Ok(Err(NotCounted::CopyOverflow))
            }
            ScenarioEnd::Exited(_) => {}
            ScenarioEnd::Signaled(_) => return Ok(Err(NotCounted::CopyCrashed)),
            ScenarioEnd::TimedOut => return Ok(Err(NotCounted::CopyTimedOut)),
            ScenarioEnd::Overflow => return Ok(Err(NotCounted::CopyOverflow)),
            ScenarioEnd::ExecFailed => return Ok(Err(NotCounted::CopyNotStarted)),
        }
        if !c.same_result(&noted) {
            // The copy's doing only when the C program agrees with itself, as
            // the comparison holds the Rust.
            let again = run(&self.plain, false)?;
            return Ok(Err(match c.same_result(&again) {
                true => NotCounted::CopyDiffers,
                false => NotCounted::Skipped(Skip::CUnstable),
            }));
        }
        Ok(match &noted.collected {
            Some(Collected::Bytes(bytes)) => {
                decode_notes(bytes, &self.copied.index).map_err(|_| NotCounted::NoNotes)
            }
            _ => Err(NotCounted::NoNotes),
        })
    }
}

/// The forms of the command that the comparison would run today: scenarios
/// that cannot be read give it none.
pub(crate) fn forms_now(flags: &[String], snapshot: &FeatureSnapshot) -> Vec<Shape> {
    let scenarios = match snapshot {
        FeatureSnapshot::Invalid(_) | FeatureSnapshot::None => &[],
        FeatureSnapshot::Valid { features, .. } => features.scenarios.as_slice(),
    };
    ic::shapes(flags, scenarios).0
}
