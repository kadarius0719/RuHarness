//! The files too large for one question, cut into parts that are the same
//! program ([`harness_core::cut`]): made, checked, and written down.
//!
//! The cutter works on the text alone (`harness_scan::cut_file`); nothing it
//! says is taken on its word. A cut is taken only when, in the sandbox and
//! with the file's own arguments, at the judge's optimisation level and with
//! the optimiser off:
//!
//! 1. every part compiles, with no warning the file does not give;
//! 2. the parts together give other files the names the file gave them, and
//!    the private names the cutter says it had to share, each once and none
//!    of them known to another file of the program;
//! 3. no private variable the program can change is in more parts than the
//!    file had of it (read without the optimiser, which gives them names of
//!    its own): two copies would be two variables;
//! 4. the whole program, all in C, built with the parts in the file's place,
//!    does what the original does on the tool's scenarios and on the input
//!    files the real-inputs check runs it on. No further run is started
//!    after [`SCENARIO_RUNS_SECS`] of the first or [`INPUT_RUNS_SECS`] of
//!    the second; one already started goes on to its own time limit. At
//!    least one run must have ended well (exit status 0): a program that only
//!    ever complains of its input shows nothing of the code that was cut.
//!
//! A cut stays as it is once someone worked on a part. Before that it is
//! made again when the file, a header or an argument changed.
//!
//! A check that fails is kept on record and not tried again until something
//! changes. A check that could not be made (a time-out, a fault of the
//! computer's, a program with nothing to run it on) says nothing of the cut:
//! the file stays as it was, the plan says why, and the next plan tries
//! again.

use crate::confine::{Confinement, Given, ScenarioEnd, ScenarioRun};
use crate::exec::{ChildEnd, Runner};
use crate::features::{c_side_problem, place, scenario_check};
use crate::file_names::FileNames;
use crate::inputs_check::{can_run, ended_as, fresh_dir_for, run_until, Outcome, Runs};
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::{objsyms, path_str, Base, CcInvocation, FileArgs, InputsProgress};
use harness_core::config::TargetContext;
use harness_core::cut::{self, Checked, CutFile, CutPart, Cuts, MadeFrom, Refused, Work as Worked};
use harness_core::error::Error;
use harness_core::facts::Facts;
use harness_core::features::FeatureSnapshot;
use harness_core::inputs_check::{self as ic, thousands};
use harness_core::ledger::Ledger;
use harness_core::plan::{Plan, UnitStatus};
use harness_core::sources::Resolver;
use harness_scan::cut_file::{self, Decided};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The folder of the checks under `<ledger>/build/`.
const CUT_BUILD_DIR: &str = ".cut";
/// For how long scenarios are run for one cut: past it no further one is
/// started, and the record says how many were not run.
pub const SCENARIO_RUNS_SECS: u64 = 120;
/// For how long the program is run on input files for one cut: past it no
/// further run is started, and the record says how many files were left.
pub const INPUT_RUNS_SECS: u64 = 120;
/// How many input files are run in every way before the next ones: when the
/// time is up, whole files were run and not whole ways.
const INPUTS_AT_ONCE: usize = 8;

/// What a plan is told of the cuts.
#[derive(Debug, Default)]
pub struct CutsKept {
    /// A cut was made, made again or let go: the target's files are not what
    /// they were, and are to be scanned again.
    pub changed: bool,
    /// One line per cut that was made, made again or let go.
    pub changes: Vec<String>,
    /// One line per file that is too large and stays one piece, and per cut
    /// that is out of date and stays: why.
    pub notes: Vec<String>,
}

/// Bring the cuts of `ctx` up to date: every listed C file above
/// `[plan] cut_files_above_bytes` that nobody worked on is cut, every cut
/// nobody worked on is made again when what it was made from changed.
///
/// `facts` are the target's when they are up to date; without them no file
/// is cut for the first time. `again` names a cut file to make again whatever
/// was done on its parts: the way out when a file changed under work already
/// done, and the person's word for it.
///
/// `progress` gets a line per step.
pub fn keep_cuts(
    ctx: &TargetContext,
    facts: Option<&Facts>,
    plan: Option<&Plan>,
    again: Option<&str>,
    progress: &mut dyn InputsProgress,
) -> Result<CutsKept, Error> {
    let above = ctx
        .config
        .cut_files_above_bytes()
        .map_err(Error::Invariant)?;
    let part_bytes = ctx.config.cut_part_bytes().map_err(Error::Invariant)?;
    let whole = cut::uncut(ctx);
    let mut out = CutsKept::default();
    let Some(resolver) = Resolver::of(&whole)? else {
        if again.is_some() {
            return Err(Error::Invariant(FOLDER_TARGET.to_string()));
        }
        if let Some(facts) = facts {
            out.notes = folder_notes(ctx, facts, plan, above);
        }
        return Ok(out);
    };
    let files: Vec<String> = whole
        .config
        .target
        .files()
        .unwrap_or_default()
        .iter()
        .filter(|f| f.path.ends_with(".c"))
        .map(|f| f.path.clone())
        .collect();
    let mut cuts = cut::read(&ctx.ledger)?;
    if let Some(again) = again {
        if !files.iter().any(|f| f == again) {
            return Err(Error::Invariant(format!(
                "{} is not one of the C files harness.toml lists",
                harness_core::text::safe_line(again)
            )));
        }
    }
    let mut work = Work {
        ctx,
        whole: &whole,
        resolver: &resolver,
        bench: None,
        progress,
    };
    let ledger = Ledger::of(ctx);
    for file in &files {
        let again = again == Some(file.as_str());
        let shown = harness_core::text::safe_line(file);
        // Pieces someone worked on that say they are parts of this file,
        // which the record does not know: it was lost. Their work hangs on
        // the same parts being made again, whatever the settings say now.
        let lost_work: Vec<_> = plan
            .map(|plan| cut::parts_without_a_record(&ledger, plan, &cuts, file))
            .unwrap_or_default();
        let lost_words = |why: &str| {
            let ids: Vec<&str> = lost_work.iter().map(|u| u.id.as_str()).collect();
            Error::Invariant(format!(
                "the record of how {shown} was cut into parts is gone ({}/{}), work on its parts \
                 exists ({}), and the same parts were not made again: {why}. Nothing was planned. \
                 Put that folder back as it was; or, to give those parts up, delete their line \
                 `cut_from = \"{shown}\"` in {}: the next plan then sets them aside, and what \
                 was done on them stays on disk",
                cut::cut_dir(&ctx.ledger).display(),
                cut::RECORD_FILE,
                harness_core::text::safe_line(&ids.join(", ")),
                ledger.plan_path().display(),
            ))
        };
        let now = match settled(cut::made_from(&whole, &resolver, file))? {
            Ok(now) => now,
            Err(stop) => {
                // Said only of a file a cut is or would be made of.
                let bytes = size_of(&ctx.root, file);
                if !lost_work.is_empty() {
                    return Err(lost_words(stop.why()));
                }
                if cuts.files.iter().any(|c| c.file == *file) {
                    out.notes.push(format!(
                        "whether the parts of {shown} are still the same program {}",
                        work.words(file, &stop)
                    ));
                } else if above != 0 && bytes > above {
                    out.notes
                        .push(stays(file, bytes, above, &work.words(file, &stop)));
                }
                continue;
            }
        };
        if let Some(at) = cuts.files.iter().position(|c| c.file == *file) {
            let old = cuts.files[at].clone();
            let turn = Turn {
                changed: now != old.made_from,
                damaged: !cut::intact(resolver.root(), &old),
                newer_rules: old.rules != cut::RULES,
                worked: match plan {
                    Some(plan) => cut::pieces(plan, &old)
                        .iter()
                        .any(|u| cut::worked_on(&ledger, u)),
                    // The pieces' folders are all that is left to ask.
                    None => cut::work_without_a_plan(&ledger),
                },
                again,
            };
            if !turn.due() {
                continue;
            }
            // The sizes of today are for a cut that is made anew; parts that
            // are only to be written again keep theirs.
            let size = if again || (!turn.worked && (turn.changed || turn.newer_rules)) {
                part_bytes
            } else {
                old.part_bytes
            };
            work.remake(&mut cuts, at, &old, now, size, &turn, &mut out)?;
            continue;
        }
        if again {
            // A file the harness refused to cut is tried again.
            cuts.refused.retain(|r| r.file != *file);
        }
        let Some(facts) = facts else { continue };
        let bytes = size_of(&ctx.root, file);
        if lost_work.is_empty() && (above == 0 || bytes <= above) {
            if again {
                out.notes.push(not_too_large(file, bytes, above));
            }
            continue;
        }
        if let Some(why) = stays_whole(ctx, facts, plan, file) {
            if !lost_work.is_empty() {
                return Err(lost_words(
                    why.as_deref().unwrap_or("the file is in Rust as one piece"),
                ));
            }
            let why = why.or_else(|| again.then(|| "its piece is in Rust already".to_string()));
            out.notes
                .extend(why.map(|why| stays(file, bytes, above, &why)));
            continue;
        }
        if let Some(refused) = cuts.refused.iter().find(|r| {
            r.file == *file
                && r.made_from == now
                && r.part_bytes == part_bytes
                && r.rules == cut::RULES
        }) {
            if !lost_work.is_empty() {
                return Err(lost_words(&refused.why));
            }
            let stop = Stop::Refused(refused.why.clone());
            out.notes
                .push(stays(file, bytes, above, &work.words(file, &stop)));
            continue;
        }
        cuts.refused.retain(|r| r.file != *file);
        let made = match work.make(&cuts, file, bytes, now.clone(), part_bytes)? {
            Ok(mut made) => work.check(&mut made)?.map(|()| made),
            Err(stop) => Err(stop),
        };
        match made {
            Ok(mut made) => {
                let same = lost_work.iter().all(|u| {
                    u.files
                        .iter()
                        .all(|f| made.cut.parts.iter().any(|p| p.path == *f))
                });
                if !same {
                    return Err(lost_words(&format!(
                        "it is now cut into {} parts",
                        made.cut.parts.len()
                    )));
                }
                if let Some((piece, digest)) =
                    plan.and_then(|plan| cut::whole_piece(&whole, facts, plan, file))
                {
                    made.cut.piece = piece;
                    made.cut.whole = digest;
                }
                work.write(&made, None)?;
                out.notes.extend(short_name_note(ctx, &made.cut));
                out.changes
                    .push(taken_line(&made.cut, above, !lost_work.is_empty()));
                out.changed = true;
                cuts.files.push(made.cut);
            }
            Err(stop) => {
                if !lost_work.is_empty() {
                    return Err(lost_words(stop.why()));
                }
                out.notes
                    .push(stays(file, bytes, above, &work.words(file, &stop)));
                if let Stop::Refused(why) = stop {
                    cuts.refused.push(Refused {
                        file: file.clone(),
                        made_from: now,
                        part_bytes,
                        rules: cut::RULES,
                        why,
                    });
                    work.folder("")?;
                }
            }
        }
        if out.changed || !cuts.refused.is_empty() {
            cut::write(&ctx.ledger, &cuts)?;
        }
    }
    Ok(out)
}

/// Why a cut that exists is looked at again, and what stands against it.
struct Turn {
    /// The file, a header it reads or its arguments are not what the parts
    /// were made from.
    changed: bool,
    /// A part is missing or is not as the harness wrote it.
    damaged: bool,
    /// The harness's own rules for cutting are newer than the cut.
    newer_rules: bool,
    /// Someone worked on a part, or that cannot be told.
    worked: bool,
    /// The person asked for it (`--cut-again`).
    again: bool,
}

impl Turn {
    /// Whether anything is to be done. Newer rules are no reason to touch
    /// parts someone worked on: they passed the checks of their time.
    fn due(&self) -> bool {
        self.changed || self.damaged || self.again || (self.newer_rules && !self.worked)
    }

    /// What happened, in words that follow the file's name.
    fn words(&self) -> &'static str {
        if self.changed {
            "changed"
        } else if self.damaged {
            "has a part that is missing or was changed"
        } else if self.newer_rules {
            "was cut by the rules of an earlier harness"
        } else {
            "was to be cut again"
        }
    }
}

/// A step of a check that hit a fault of the computer's or of the harness's
/// own: the cut could not be checked, which never stops the plan. Only a
/// person who stops the harness does.
fn settled<T>(done: Result<T, Error>) -> Result<Result<T, Stop>, Error> {
    match done {
        Ok(done) => Ok(Ok(done)),
        Err(Error::Interrupted) => Err(Error::Interrupted),
        Err(e) => Ok(Err(Stop::NotNow(e.to_string()))),
    }
}

/// What `--cut-again` is told for a target that lists no files.
const FOLDER_TARGET: &str = "this target is a folder of C, and only a program listed file by file \
                             (`harness project map`) has its large files cut";

/// The size of the file `rel` in bytes; 0 when it cannot be read.
fn size_of(root: &Path, rel: &str) -> u64 {
    std::fs::metadata(root.join(rel)).map_or(0, |m| m.len())
}

/// A folder target's too large files, a line each.
fn folder_notes(
    ctx: &TargetContext,
    facts: &Facts,
    plan: Option<&Plan>,
    above: u64,
) -> Vec<String> {
    if above == 0 {
        return Vec::new();
    }
    facts
        .files
        .iter()
        .filter(|f| f.path.ends_with(".c"))
        .filter_map(|f| {
            let bytes = size_of(&ctx.root, &f.path);
            let worked = stays_whole(ctx, facts, plan, &f.path).is_some();
            (bytes > above && !worked).then(|| stays(&f.path, bytes, above, FOLDER_TARGET))
        })
        .collect()
}

/// Why `file` is never cut, before anything is tried: `Some(None)` when it
/// is not worth a line (its piece is in Rust).
fn stays_whole(
    ctx: &TargetContext,
    facts: &Facts,
    plan: Option<&Plan>,
    file: &str,
) -> Option<Option<String>> {
    let unit = plan.and_then(|p| p.units.iter().find(|u| u.files.iter().any(|f| f == file)));
    if let Some(unit) = unit {
        if matches!(unit.status, UnitStatus::Verified | UnitStatus::Merged) {
            return Some(None);
        }
    }
    let main = facts
        .symbols
        .iter()
        .any(|s| s.file == file && s.name == "main" && s.is_function());
    if main || unit.is_some_and(|u| u.holds_main()) {
        return Some(Some("it holds the program's start".to_string()));
    }
    let ledger = Ledger::of(ctx);
    if plan.is_none() && cut::work_without_a_plan(&ledger) {
        return Some(Some(format!(
            "there was no plan, and {}/units holds work, so it cannot be told whether someone \
             worked on it as one piece; the plan written now can tell the next one",
            ledger.dir().display()
        )));
    }
    let unit = unit?;
    let id = harness_core::text::safe_line(&unit.id);
    let why = match cut::work_on(&ledger, unit) {
        Worked::None => return None,
        Worked::Done => format!("{id} was already worked on as one piece"),
        Worked::SetAside => format!(
            "{id} is set aside in the plan (`blocked`); make it `pending` in plan.toml to have \
             its file cut"
        ),
        Worked::Unreadable => format!(
            "a record of the work on {id} cannot be read, so it counts as worked on as one piece"
        ),
    };
    Some(Some(why))
}

/// What `--cut-again` is told of a file that is not too large.
fn not_too_large(file: &str, bytes: u64, above: u64) -> String {
    let shown = harness_core::text::safe_line(file);
    if above == 0 {
        return format!(
            "{shown} is not cut: `[plan] cut_files_above_bytes = 0` in harness.toml means that no \
             file is; write a size there"
        );
    }
    format!(
        "{shown} is not cut: it is {} bytes, and only a file above {} is; `[plan] \
         cut_files_above_bytes` in harness.toml sets that size",
        thousands(bytes),
        thousands(above)
    )
}

/// The line of a file that is too large and stays one piece.
fn stays(file: &str, bytes: u64, above: u64, why: &str) -> String {
    format!(
        "{} is {} bytes, above the {} at which a file is cut, and stays one piece: {why}",
        harness_core::text::safe_line(file),
        thousands(bytes),
        thousands(above)
    )
}

/// What is said of a file that was cut while the project asks for full paths
/// and that uses `__FILE__`, itself or in a header of the project it reads.
fn short_name_note(ctx: &TargetContext, cut: &CutFile) -> Option<String> {
    let names_itself = |file: &String| {
        std::fs::read(ctx.root.join(file))
            .is_ok_and(|text| harness_core::sources::by_macro(&text).names_a_file)
    };
    let on = harness_core::file_names::full_paths(&ctx.config).unwrap_or(false);
    let mut files = std::iter::once(&cut.file).chain(cut.made_from.headers.keys());
    (on && files.any(names_itself)).then(|| {
        format!(
            "{} uses __FILE__, and its parts name it by its path from the project's folder, also \
             with {} on. C that needs the full path is not to be cut, and this cut \
             stays: no command takes it back. `[plan] cut_files_above_bytes` in {}, set above {}, \
             keeps a file of this size whole only when it is not cut yet",
            harness_core::text::safe_line(&cut.file),
            harness_core::file_names::SETTING,
            harness_core::memory_checker::config_rel(ctx),
            thousands(cut.bytes)
        )
    })
}

/// The line of a cut that was taken.
fn taken_line(cut: &CutFile, above: u64, lost: bool) -> String {
    let why = match lost {
        // Whatever its size, and the limit, are now.
        true => "was cut before, the record of that is gone, and work on its parts exists".into(),
        false => format!(
            "is {} bytes, above the {} at which a file is cut",
            thousands(cut.bytes),
            thousands(above)
        ),
    };
    format!(
        "{} {why}: cut into {} parts. {}. {}",
        harness_core::text::safe_line(&cut.file),
        cut.parts.len(),
        checked_words(&cut.checked),
        shared_words(&cut.checked)
    )
}

/// What a cut's runs showed, and what was not run.
fn checked_words(checked: &Checked) -> String {
    let n = |n: usize| thousands(n as u64);
    let some = |count: u64, one: &str, many: &str| {
        format!(
            "{} {}",
            thousands(count),
            if count == 1 { one } else { many }
        )
    };
    let mut on = Vec::new();
    if checked.scenarios_all > 0 {
        on.push(match (checked.scenarios, checked.scenarios_all) {
            (1, 1) => "its one scenario".to_string(),
            (run, all) if run == all => format!("all {} of its scenarios", thousands(all)),
            (run, all) => format!("{} of its {} scenarios", thousands(run), thousands(all)),
        });
    }
    let files = checked.inputs + checked.inputs_left;
    if files > 0 {
        let of = match checked.inputs_left {
            0 => String::new(),
            _ => format!("{} of ", n(checked.inputs)),
        };
        let ways = match checked.ways_left {
            0 => some(checked.ways as u64, "way", "ways"),
            left => format!("{} of {} ways", n(checked.ways), n(checked.ways + left)),
        };
        on.push(format!(
            "{of}{} in {ways}",
            some(files as u64, "input file", "input files")
        ));
    }
    let mut out = format!(
        "The program built from the parts gave the same result as the original on {} ({})",
        some(checked.runs, "run", "runs"),
        on.join(", and ")
    );
    if checked.both_error > 0 {
        out.push_str(&format!(
            ". On {} of these runs both ended with an error",
            thousands(checked.both_error)
        ));
    }
    let mut left = Vec::new();
    if checked.scenarios_left > 0 {
        left.push(some(checked.scenarios_left, "scenario", "scenarios"));
    }
    if checked.inputs_left > 0 {
        left.push(some(
            checked.inputs_left as u64,
            "input file",
            "input files",
        ));
    }
    if !left.is_empty() {
        out.push_str(&format!(". Not run, for time: {}", left.join(" and ")));
    }
    let mut left = Vec::new();
    if checked.scenarios_unreadable > 0 {
        left.push(some(
            checked.scenarios_unreadable,
            "scenario whose input file cannot be read",
            "scenarios whose input files cannot be read",
        ));
    }
    if checked.scenarios_without_a_file > 0 {
        left.push(some(
            checked.scenarios_without_a_file,
            "scenario with a file beside its input that cannot be read",
            "scenarios with a file beside their input that cannot be read",
        ));
    }
    if checked.inputs_unreadable > 0 {
        left.push(some(
            checked.inputs_unreadable,
            "input file that could not be read",
            "input files that could not be read",
        ));
    }
    if checked.inputs_too_large > 0 {
        left.push(some(
            checked.inputs_too_large as u64,
            "file too large for this check",
            "files too large for this check",
        ));
    }
    if !left.is_empty() {
        out.push_str(&format!(". Not run at all: {}", left.join(", ")));
    }
    if checked.skipped > 0 {
        out.push_str(&format!(
            ". {} could not be compared: the original does not give the same result twice there, \
             crashes, or does not finish",
            some(checked.skipped, "more run", "more runs")
        ));
    }
    out
}

/// What a cut costs.
fn shared_words(checked: &Checked) -> String {
    let functions = match checked.functions_shared {
        0 => "No function that was private to it".to_string(),
        1 => "1 function that was private to it".to_string(),
        n => format!("{} functions that were private to it", thousands(n as u64)),
    };
    let variables = match checked.variables_shared {
        0 => String::new(),
        1 => ", and 1 variable is shared".to_string(),
        n => format!(", and {} variables are shared", thousands(n as u64)),
    };
    format!("{functions} can now be called between the parts{variables}")
}

/// Why a cut is not taken.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    /// The file cannot be cut as it is: kept on record, not tried again
    /// until something it is made from changes.
    Refused(String),
    /// Nothing could be checked now: tried again by the next plan.
    NotNow(String),
}

impl Stop {
    fn why(&self) -> &str {
        match self {
            Stop::Refused(why) | Stop::NotNow(why) => why,
        }
    }
}

/// Why a compiler or a linker made nothing.
enum Fault {
    /// It said so.
    Said(String),
    /// It was stopped at the time limit, or could not end: that says
    /// nothing of what it was given.
    Unfinished(String),
}

impl Fault {
    /// Why a cut is not taken, when the parts are what was built; `what`
    /// goes before the tool's own words.
    fn of_parts(self, what: &str) -> Stop {
        match self {
            Fault::Said(why) => Stop::Refused(format!("{what}: {why}")),
            Fault::Unfinished(why) => Stop::NotNow(why),
        }
    }

    /// The same when the program itself is.
    fn of_the_program(self) -> Stop {
        match self {
            Fault::Said(why) => Stop::NotNow(does_not_build(&why)),
            Fault::Unfinished(why) => Stop::NotNow(why),
        }
    }
}

/// What a test makes of a check, on its thread only.
#[derive(Clone, Copy, Default)]
#[doc(hidden)]
pub struct Spoiled {
    /// Changes the text of a part (its number, from 1) before it is checked:
    /// the cutter's own mistakes are what the checks are for, and it makes
    /// none to order.
    pub part: Option<fn(usize, String) -> String>,
    /// As on a computer without a sandbox.
    pub no_sandbox: bool,
    /// For how many seconds scenarios, and then input files, are run.
    pub seconds: Option<u64>,
}

/// When the runs that begin now are to stop being started.
fn until(seconds: u64) -> Instant {
    let seconds = SPOILED
        .with(std::cell::Cell::get)
        .seconds
        .unwrap_or(seconds);
    Instant::now() + Duration::from_secs(seconds)
}

thread_local! {
    static SPOILED: std::cell::Cell<Spoiled> = const {
        std::cell::Cell::new(Spoiled { part: None, no_sandbox: false, seconds: None })
    };
}

/// Run `f` with every cut made on this thread `spoiled`. A test seam.
#[doc(hidden)]
pub fn with_spoiled_cuts<R>(spoiled: Spoiled, f: impl FnOnce() -> R) -> R {
    struct Restore(Spoiled);
    impl Drop for Restore {
        fn drop(&mut self) {
            SPOILED.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(SPOILED.with(|s| s.replace(spoiled)));
    f()
}

/// A cut made, and its parts' texts.
struct Made {
    cut: CutFile,
    texts: Vec<Vec<u8>>,
    /// The program built from the parts.
    program: PathBuf,
}

/// What the cuts of one plan share.
struct Work<'a> {
    ctx: &'a TargetContext,
    whole: &'a TargetContext,
    resolver: &'a Resolver,
    /// Built on first use, or why it could not be: not tried twice in a plan.
    bench: Option<Result<Bench, String>>,
    progress: &'a mut dyn InputsProgress,
}

/// The program as the person wrote it, built once for every cut of a plan.
struct Bench {
    base: Base,
    runner: Runner,
    host: Option<HostDirs>,
    build: PathBuf,
    link_args: Vec<String>,
    wp_args: Vec<String>,
    /// The program's name.
    name: String,
    /// Each listed C file, its object and what the object says.
    files: Vec<(String, PathBuf, Held)>,
    /// The program.
    program: PathBuf,
}

/// What an object gives other files and takes from them.
#[derive(Default)]
struct Held {
    functions: BTreeSet<String>,
    variables: BTreeSet<String>,
    needs: BTreeSet<String>,
}

impl Held {
    fn of(object: &Path) -> Result<Held, Error> {
        let bytes = std::fs::read(object).map_err(|e| Error::io(object, e))?;
        let read = objsyms::external(&bytes).map_err(Error::Invariant)?;
        let mut held = Held::default();
        for define in read.defines {
            if define.kind == objsyms::Kind::Function {
                held.functions.insert(define.name);
            } else {
                held.variables.insert(define.name);
            }
        }
        held.variables.extend(read.other);
        held.needs = read.needs.into_iter().map(|n| n.name).collect();
        Ok(held)
    }

    fn defines(&self) -> impl Iterator<Item = &String> {
        self.functions.iter().chain(&self.variables)
    }
}

/// The private variables of an unoptimised object that the program can
/// change, each with how many there are of that name (`count` of two
/// functions are `count` and `count.1`).
fn private_data(object: &Path) -> Result<BTreeMap<String, usize>, Error> {
    let bytes = std::fs::read(object).map_err(|e| Error::io(object, e))?;
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    for symbol in objsyms::defined(&bytes).map_err(Error::Invariant)? {
        // `ltmp0`, `l_…`: the assembler's own.
        let own = symbol.name.starts_with("ltmp") || symbol.name.starts_with("l_");
        if symbol.external || !symbol.changeable || own {
            continue;
        }
        let name = match symbol.name.rsplit_once('.') {
            Some((name, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => name,
            _ => &symbol.name,
        };
        *out.entry(name.to_string()).or_default() += 1;
    }
    Ok(out)
}

impl Work<'_> {
    /// Why `file` is not cut, with what comes next: another try by the next
    /// plan, or one the person asks for.
    fn words(&self, file: &str, stop: &Stop) -> String {
        let plan = cut::command(self.ctx, "plan");
        let file = harness_core::text::safe_line(file);
        match stop {
            Stop::Refused(why) => format!(
                "{why}. It is tried again when the file or a header changes, or when you run \
                 `{plan} --cut-again {file}`"
            ),
            Stop::NotNow(why) => {
                format!("could not be checked now, because {why}. The next `{plan}` tries again")
            }
        }
    }

    /// The cut at `at` of the record, made again for the reasons `turn`
    /// holds. Parts someone worked on keep their texts whatever the file
    /// says, unless the person asked for them to be made again; and even
    /// then only new parts that pass every check take their place.
    #[allow(clippy::too_many_arguments)]
    fn remake(
        &mut self,
        cuts: &mut Cuts,
        at: usize,
        old: &CutFile,
        now: MadeFrom,
        part_bytes: u64,
        turn: &Turn,
        out: &mut CutsKept,
    ) -> Result<(), Error> {
        let file = old.file.as_str();
        let shown = harness_core::text::safe_line(file);
        let bytes = size_of(&self.ctx.root, file);
        let parts = old.parts.len();
        let plan = cut::command(self.ctx, "plan");
        let kept = turn.worked && !turn.again;
        let made = match self.make(cuts, file, bytes, now.clone(), part_bytes)? {
            Ok(mut made) => {
                let same_texts = made.cut.parts.len() == parts
                    && made
                        .cut
                        .parts
                        .iter()
                        .zip(&old.parts)
                        .all(|(a, b)| a.digest == b.digest);
                if same_texts && !turn.changed && (!turn.newer_rules || turn.worked) {
                    // Nothing it was made from changed: at most the parts on
                    // disk were touched, and what was checked still holds.
                    self.write(&made, None)?;
                    out.changes.push(match turn.damaged {
                        true => format!("the {parts} parts of {shown} were written again"),
                        false => format!(
                            "{shown} was cut again, into the same {parts} parts: nothing it is \
                             made from changed"
                        ),
                    });
                    out.changed = true;
                    return Ok(());
                }
                if kept && !same_texts {
                    out.notes.push(match turn.changed {
                        true => {
                            out_of_date(&shown, parts, "something it is made from changed", &plan)
                        }
                        false => format!(
                            "a part of {shown} is missing or was changed, and this harness cuts \
                             the file in other places than the one that wrote it. Work on the \
                             parts exists, so they are not replaced on their own: put the {parts} \
                             parts back as they were (from version control), or run `{plan} \
                             --cut-again {shown}` (the pieces whose C changes are then out of \
                             date)"
                        ),
                    });
                    return Ok(());
                }
                self.check(&mut made)?.map(|()| made)
            }
            Err(stop) => Err(stop),
        };
        let stop = match made {
            Ok(mut made) => {
                // Verdicts made with the file whole stand for this cut only
                // when it is made from the same C.
                if !turn.changed {
                    made.cut.piece = old.piece.clone();
                    made.cut.whole = old.whole.clone();
                }
                self.write(&made, Some(old))?;
                out.notes.extend(short_name_note(self.ctx, &made.cut));
                out.changes.push(format!(
                    "{shown} {} and is cut again, into {} parts. {}. {}",
                    match (turn.changed, turn.newer_rules) {
                        (false, false) if !turn.damaged => "was in other parts",
                        _ => turn.words(),
                    },
                    made.cut.parts.len(),
                    checked_words(&made.cut.checked),
                    shared_words(&made.cut.checked)
                ));
                cuts.files[at] = made.cut;
                out.changed = true;
                return cut::write(&self.ctx.ledger, cuts);
            }
            Err(stop) => stop,
        };
        if turn.worked {
            // The old parts and their pieces stay: what was done on them is
            // worth more than a file that is one piece again.
            let state = match (turn.changed, turn.damaged) {
                (false, false) => "They are still the same program".to_string(),
                (true, _) => format!(
                    "They are out of date, and nothing is built from them: put {shown} back as it \
                     was, or change it so that it can be cut and run `{plan} --cut-again {shown}`"
                ),
                (false, true) => format!(
                    "One of them is missing or was changed, and nothing is built from them until \
                     it is put back (from version control) or `{plan}` can write it again"
                ),
            };
            out.notes.push(format!(
                "{shown} could not be cut again: {}. Work on its {parts} parts exists, so they \
                 stay as they are. {state}",
                stop.why()
            ));
            return Ok(());
        }
        let untouched = !turn.changed && !turn.damaged && !turn.newer_rules;
        match stop {
            Stop::Refused(why) if !untouched => {
                cuts.files.remove(at);
                let stop = Stop::Refused(why.clone());
                out.changes.push(format!(
                    "{shown} {} and is one piece again: {}",
                    turn.words(),
                    self.words(file, &stop)
                ));
                cuts.refused.push(Refused {
                    file: file.to_string(),
                    made_from: now,
                    part_bytes,
                    rules: cut::RULES,
                    why,
                });
                out.changed = true;
                cut::write(&self.ctx.ledger, cuts)
            }
            stop => {
                let state = if turn.changed || turn.damaged {
                    "nothing is built from its parts until then"
                } else {
                    // Newer rules alone put no part out of date.
                    "its parts stay as they are, and still count"
                };
                out.notes.push(format!(
                    "{shown} {} since it was cut into {parts} parts, and a new cut {}; {state}",
                    turn.words(),
                    self.words(file, &stop)
                ));
                Ok(())
            }
        }
    }

    /// The program as it is, built once.
    fn bench(&mut self) -> Result<Result<&Bench, Stop>, Error> {
        if self.bench.is_none() {
            let built = settled(Bench::build(self.whole, self.progress))?;
            self.bench = Some(match built {
                Ok(Ok(bench)) => Ok(bench),
                Ok(Err(stop)) | Err(stop) => Err(stop.why().to_string()),
            });
        }
        match &self.bench {
            Some(Ok(bench)) => Ok(Ok(bench)),
            Some(Err(why)) => Ok(Err(Stop::NotNow(why.clone()))),
            None => Err(Error::Invariant(
                "internal: no program to compare with".into(),
            )),
        }
    }

    /// [`Work::cut`], a fault of its own a reason to try again later.
    fn make(
        &mut self,
        cuts: &Cuts,
        file: &str,
        bytes: u64,
        made_from: MadeFrom,
        part_bytes: u64,
    ) -> Result<Result<Made, Stop>, Error> {
        settled(self.cut(cuts, file, bytes, made_from, part_bytes))
            .map(|done| done.and_then(|done| done))
    }

    /// [`Work::compare`], a fault of its own a reason to try again later.
    fn check(&mut self, made: &mut Made) -> Result<Result<(), Stop>, Error> {
        settled(self.compare(made)).map(|done| done.and_then(|done| done))
    }

    /// Cut `file` and check the parts' objects; the whole program is built
    /// from them and not run.
    fn cut(
        &mut self,
        cuts: &Cuts,
        file: &str,
        bytes: u64,
        made_from: MadeFrom,
        part_bytes: u64,
    ) -> Result<Result<Made, Stop>, Error> {
        let root = self.resolver.root().to_path_buf();
        let ledger_rel = self.ctx.ledger_rel();
        let shown = harness_core::text::safe_line(file);
        self.progress.message(&format!(
            "cutting {shown} ({} bytes) into parts of at most {} bytes of its own functions…",
            thousands(bytes),
            thousands(part_bytes)
        ));
        let bench = match self.bench()? {
            Ok(bench) => bench,
            Err(stop) => return Ok(Err(stop)),
        };
        let path = root.join(file);
        if path.canonicalize().map_err(|e| Error::io(&path, e))? != path {
            return Ok(Err(Stop::Refused("it is reached through a link".into())));
        }
        let Some((_, whole_object, whole)) = bench.files.iter().find(|(f, ..)| f == file) else {
            return Err(Error::Invariant(format!(
                "{shown} is not one of the program's files"
            )));
        };
        let text = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
        let mut headers = Vec::new();
        for rel in made_from.headers.keys() {
            let path = root.join(rel);
            headers.push(std::fs::read(&path).map_err(|e| Error::io(&path, e))?);
        }
        // The names of every other file, and those other cuts made callable.
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (other, _, held) in &bench.files {
            if other != file {
                taken.extend(held.defines().cloned());
                taken.extend(held.needs.iter().cloned());
            }
        }
        for part in cuts
            .files
            .iter()
            .filter(|c| c.file != file)
            .flat_map(|c| &c.parts)
        {
            taken.extend(part.defines.iter().chain(&part.variables).cloned());
        }
        let done = match cut_file::cut(&cut_file::Request {
            file,
            text: &text,
            headers: &headers.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            taken: &taken,
            max_bytes: usize::try_from(part_bytes).unwrap_or(usize::MAX),
        }) {
            Ok(done) => done,
            Err(refusal) => {
                return Ok(Err(Stop::Refused(format!(
                    "it could not be cut: {refusal}"
                ))))
            }
        };
        if done.parts.len() < 2 {
            return Ok(Err(Stop::Refused(
                "it could not be cut: everything in it is in one part".into(),
            )));
        }

        // The parts, each with its line saying what it is.
        let of = done.parts.len();
        let dir = fresh_dir_for(&bench.build, "parts", CUT_BUILD_DIR)?;
        let mut texts = Vec::with_capacity(of);
        let mut sources = Vec::with_capacity(of);
        let mut owns = Vec::with_capacity(of);
        for (i, part) in done.parts.iter().enumerate() {
            let head = format!(
                "/* Part {} of {of} of {}. Made by the harness from that file: do not edit it. */\n",
                i + 1,
                shown.replace("*/", "* /")
            );
            let own: Vec<[usize; 2]> = part
                .own
                .iter()
                .map(|r| [r.start + head.len(), r.end + head.len()])
                .collect();
            let mut text = head.into_bytes();
            text.extend_from_slice(&part.text);
            if let Some(change) = SPOILED.with(std::cell::Cell::get).part {
                text = change(i + 1, String::from_utf8_lossy(&text).into_owned()).into_bytes();
            }
            let written = cut::part_path(file, i + 1);
            let name = written.rsplit('/').next().unwrap_or("part.c");
            let source = dir.join(name);
            crate::write_file(&source, &text)?;
            texts.push(text);
            owns.push(own);
            sources.push(source);
        }

        // 1. Every part compiles, and says nothing the file does not.
        let args = bench.args(&path)?;
        let folder = path.parent().unwrap_or(&root).to_path_buf();
        let part_args = args.with_quote_first(folder);
        let plain_whole = dir.join("whole-plain.o");
        let said = match bench.compile(&path, &args, &["-O2"], &dir.join("whole.o"))? {
            Ok(said) => said,
            Err(fault) => return Ok(Err(fault.of_the_program())),
        };
        let said_plain = match bench.compile(&path, &args, &["-O0"], &plain_whole)? {
            Ok(said) => said,
            Err(fault) => return Ok(Err(fault.of_the_program())),
        };
        let jobs = of * 2;
        let place_of = |job: usize| (job / 2, job % 2 == 1);
        let object = |job: usize| {
            let (i, plain) = place_of(job);
            let end = if plain { "-plain.o" } else { ".o" };
            dir.join(format!("{}{end}", i + 1))
        };
        let compiled = crate::pool::in_order(jobs, crate::pool::build_workers(), &|job| {
            let (i, plain) = place_of(job);
            let level = if plain { "-O0" } else { "-O2" };
            bench
                .compile(&sources[i], &part_args, &[level], &object(job))
                .map(Ok)
        })?;
        for (job, new) in compiled.map_err(Error::Invariant)?.into_iter().enumerate() {
            let (i, plain) = place_of(job);
            let new = match new {
                Ok(new) => new,
                Err(fault) => {
                    let what = format!("part {} does not compile", i + 1);
                    return Ok(Err(fault.of_parts(&what)));
                }
            };
            let known = if plain { &said_plain } else { &said };
            if let Some(new) = new.difference(known).next() {
                return Ok(Err(Stop::Refused(format!(
                    "the compiler warns about part {} and not about the file: {}",
                    i + 1,
                    harness_core::text::safe_line(new)
                ))));
            }
        }

        // 2. The names.
        let renamed: BTreeMap<String, String> = done
            .decisions
            .iter()
            .filter_map(|d| match &d.what {
                Decided::Renamed(to) => Some((d.name.clone(), to.clone())),
                _ => None,
            })
            .collect();
        let said_shared: BTreeSet<&String> = done
            .decisions
            .iter()
            .filter(|d| matches!(d.what, Decided::LostStatic(_) | Decided::Shared(..)))
            .map(|d| renamed.get(&d.name).unwrap_or(&d.name))
            .collect();
        let held: Vec<Held> = (0..of)
            .map(|i| Held::of(&object(i * 2)))
            .collect::<Result<_, _>>()?;
        let was: BTreeSet<&String> = whole.defines().collect();
        let mut seen: BTreeSet<&String> = BTreeSet::new();
        for (i, part) in held.iter().enumerate() {
            for name in part.defines() {
                let why = if !seen.insert(name) {
                    "two parts define it"
                } else if was.contains(name) {
                    continue;
                } else if taken.contains(name) {
                    "another file of the program knows that name"
                } else if !said_shared.contains(name) {
                    "it was private to the file and nothing says why it is not now"
                } else {
                    continue;
                };
                return Ok(Err(Stop::Refused(format!(
                    "part {} would give other files `{}`, and {why}",
                    i + 1,
                    harness_core::text::safe_line(name)
                ))));
            }
            if part.functions.is_empty() {
                return Ok(Err(Stop::Refused(format!(
                    "part {} would have no function another file can call in this build",
                    i + 1
                ))));
            }
        }
        if let Some(gone) = was.iter().find(|n| !seen.contains(**n)) {
            return Ok(Err(Stop::Refused(format!(
                "no part would define `{}`, which other files can call",
                harness_core::text::safe_line(gone)
            ))));
        }
        let shared: BTreeSet<&String> = seen.difference(&was).copied().collect();

        // 3. The private variables that can change.
        let had = private_data(&plain_whole)?;
        let mut have: BTreeMap<String, usize> = BTreeMap::new();
        for i in 0..of {
            for (name, n) in private_data(&object(i * 2 + 1))? {
                *have.entry(name).or_default() += n;
            }
        }
        if let Some((name, _)) = have
            .iter()
            .find(|(name, n)| **n > had.get(*name).copied().unwrap_or(0).max(1))
        {
            return Ok(Err(Stop::Refused(format!(
                "its private variable `{}` would be in more than one part, each with a value of \
                 its own",
                harness_core::text::safe_line(name)
            ))));
        }

        // The whole program with the parts in the file's place.
        let objects: Vec<PathBuf> = bench
            .files
            .iter()
            .flat_map(|(_, o, _)| {
                if o == whole_object {
                    (0..of).map(|i| object(i * 2)).collect()
                } else {
                    vec![o.clone()]
                }
            })
            .collect();
        let program = fresh_dir_for(&bench.build, "m", CUT_BUILD_DIR)?.join(&bench.name);
        if let Err(fault) = bench.link(&objects, &program)? {
            return Ok(Err(fault.of_parts(
                "the program does not link with the parts in its place",
            )));
        }

        let parts = done
            .parts
            .iter()
            .enumerate()
            .map(|(i, part)| CutPart {
                path: format!("{ledger_rel}/{}", cut::part_path(file, i + 1)),
                digest: harness_core::hash::bytes_hash(&texts[i]),
                functions: part.functions.clone(),
                own: owns[i].clone(),
                repeated: part.repeated.clone(),
                shared: held[i]
                    .defines()
                    .filter(|n| shared.contains(n))
                    .cloned()
                    .collect(),
                uses: held[i]
                    .needs
                    .iter()
                    .filter(|n| shared.contains(n))
                    .cloned()
                    .collect(),
                defines: held[i].functions.iter().cloned().collect(),
                variables: held[i].variables.iter().cloned().collect(),
                needs: held[i].needs.iter().cloned().collect(),
            })
            .collect();
        let functions_shared = shared
            .iter()
            .filter(|n| held.iter().any(|h| h.functions.contains(**n)))
            .count();
        Ok(Ok(Made {
            cut: CutFile {
                file: file.to_string(),
                bytes,
                piece: String::new(),
                whole: String::new(),
                rules: cut::RULES,
                part_bytes,
                made_from,
                parts,
                checked: Checked {
                    names_before: was.len(),
                    names_after: seen.len(),
                    functions_shared,
                    variables_shared: shared.len() - functions_shared,
                    renamed: renamed
                        .into_iter()
                        .filter(|(_, to)| shared.contains(to))
                        .collect(),
                    ..Checked::default()
                },
            },
            texts,
            program,
        }))
    }

    /// Run both programs on every scenario of the tool and on the input files
    /// of the real-inputs check, and count.
    fn compare(&mut self, made: &mut Made) -> Result<Result<(), Stop>, Error> {
        let Some(Ok(bench)) = &self.bench else {
            return Err(Error::Invariant(
                "internal: no program to compare with".into(),
            ));
        };
        self.progress
            .message("comparing the program built from the parts with the original…");
        let root = &bench.base.root;
        let confined = Confinement {
            runner: &bench.runner,
            host: bench.host.as_ref(),
            target_root: root,
        };
        let checked = &mut made.cut.checked;
        let snapshot = FeatureSnapshot::load(self.whole);
        let features = match &snapshot {
            FeatureSnapshot::Valid { features, .. } => Some(features),
            FeatureSnapshot::None => None,
            FeatureSnapshot::Invalid(why) => {
                return Ok(Err(Stop::NotNow(format!(
                    "a cut is checked on the program's scenarios, and the features file cannot be \
                     used: {why}. Mend it, or move it away to have the cut checked on the input \
                     files alone"
                ))))
            }
        };
        let digests = [
            harness_core::hash::file_hash(&bench.program)?,
            harness_core::hash::file_hash(&made.program)?,
        ];
        let run_path = bench.build.join("f").join(&bench.name);
        let scenarios = features.map_or(&[][..], |f| f.scenarios.as_slice());
        checked.scenarios_all = scenarios.len() as u64;
        let stop_at = until(SCENARIO_RUNS_SECS);
        for (i, scenario) in scenarios.iter().enumerate() {
            if Instant::now() >= stop_at {
                checked.scenarios_left = (scenarios.len() - i) as u64;
                break;
            }
            let argv = scenario.argv();
            let args: Vec<&str> = argv.iter().map(String::as_str).collect();
            let bytes = match features.map_or(Ok(None), |f| f.for_a_run(scenario)) {
                Ok(bytes) => bytes,
                Err(unusable) => {
                    match unusable.beside {
                        true => checked.scenarios_without_a_file += 1,
                        false => checked.scenarios_unreadable += 1,
                    }
                    continue;
                }
            };
            let given = Given::of(scenario, bytes.as_deref());
            let run = |bin: &Path| {
                place(bin, &run_path)?;
                confined.run_scenario(
                    &run_path,
                    &args,
                    given,
                    None,
                    scenario.stdout,
                    &scenario.variables(),
                )
            };
            let first = run(&bench.program)?;
            if c_side_problem(&first, &first).is_some() {
                checked.skipped += 1;
                continue;
            }
            let parts = run(&made.program)?;
            let second = run(&bench.program)?;
            if c_side_problem(&first, &second).is_some() {
                checked.skipped += 1;
                continue;
            }
            let check = scenario_check(
                scenario,
                &first,
                &second,
                &parts,
                bench.runner.timeout.as_secs(),
            );
            if !check.passed {
                let on = format!("in the scenario {}/{}", scenario.feature, scenario.id);
                return Ok(Err(differs(&on, &parts, &check.detail)));
            }
            checked.scenarios += 1;
            checked.runs += 1;
            checked.both_error += u64::from(!matches!(first.end, ScenarioEnd::Exited(0)));
        }

        // The input files, a few at a time and every way for each.
        let run_runner = Runner {
            timeout: Duration::from_secs(ic::RUN_TIMEOUT_SECS),
            ..bench.runner.clone()
        };
        let confined = Confinement {
            runner: &run_runner,
            ..confined
        };
        let gathered = ic::gather(root, &bench.base.ledger, ic::MAX_INPUTS);
        let (mut shapes, ways_left) = ic::shapes(&bench.wp_args, scenarios);
        // The scenario of such a way is told of above.
        shapes.retain(can_run);
        let stop_at = until(INPUT_RUNS_SECS);
        for inputs in gathered.inputs.chunks(INPUTS_AT_ONCE) {
            if Instant::now() >= stop_at {
                break;
            }
            // How many of the ways each file was run in, and which could not
            // be read.
            let mut run = vec![0; inputs.len()];
            let mut unreadable = vec![false; inputs.len()];
            let runs = Runs {
                confined: &confined,
                c_bin: &bench.program,
                m_bin: &made.program,
                shapes: &shapes,
                inputs,
            };
            let mut different = None;
            run_until(
                &runs,
                shapes.len() * inputs.len(),
                Some(stop_at),
                &mut Quiet,
                |i, outcome| {
                    // Not started: the time was up.
                    let Some(outcome) = outcome else { return };
                    let input = i % inputs.len();
                    run[input] += 1;
                    match outcome {
                        Outcome::Identical { both_error, .. } => {
                            checked.runs += 1;
                            checked.both_error += u64::from(both_error);
                        }
                        Outcome::Skipped(ic::Skip::InputUnreadable) => {
                            unreadable[input] = true;
                        }
                        Outcome::Skipped(_) => checked.skipped += 1,
                        Outcome::Different(d, _) => different = Some(d),
                    }
                },
            )?;
            if let Some(d) = different {
                let on = on_file(&d, shapes.get(d.shape));
                if ended_as(&d, &ScenarioEnd::TimedOut) {
                    return Ok(Err(not_finished(&on)));
                }
                if ended_as(&d, &ScenarioEnd::ExecFailed) {
                    return Ok(Err(not_started(&on)));
                }
                let how = d.parts.first().map_or_else(String::new, |p| {
                    let what = harness_core::text::safe_line(&p.what);
                    match what.as_str() {
                        "end" => format!(
                            ": the original ended with {}, the other with {}",
                            harness_core::text::safe_line(&p.c),
                            harness_core::text::safe_line(&p.rust)
                        ),
                        "files" => ": the files they left differ".to_string(),
                        _ => format!(": {what} differs"),
                    }
                });
                return Ok(Err(Stop::Refused(format!(
                    "the program built from the parts does not do what the original does {on}{how}"
                ))));
            }
            let not_read = unreadable.iter().filter(|u| **u).count();
            checked.inputs_unreadable += not_read as u64;
            checked.inputs += run
                .iter()
                .zip(&unreadable)
                .filter(|(n, unreadable)| **n == shapes.len() && !**unreadable)
                .count();
        }
        let not_read = usize::try_from(checked.inputs_unreadable).unwrap_or(usize::MAX);
        checked.inputs_left = gathered
            .found
            .saturating_sub(checked.inputs)
            .saturating_sub(not_read);
        checked.inputs_too_large = gathered.too_large;
        checked.ways = shapes.len();
        checked.ways_left = ways_left;
        checked.at = harness_core::ledger::now_utc();
        if checked.runs == checked.both_error {
            let why = match checked.runs {
                0 => "there was no run of the original to compare with".to_string(),
                1 => "the one run it was compared on ended with an error".to_string(),
                n => format!(
                    "each of the {} runs it was compared on ended with an error, which shows \
                     nothing of the code that was cut",
                    thousands(n)
                ),
            };
            return Ok(Err(Stop::NotNow(format!(
                "{why}. Put a file the program can read in {}, or add a scenario that ends well to \
                 {}/{}/{}",
                ic::own_folder(root, &bench.base.ledger),
                self.ctx.ledger_rel(),
                harness_core::features::FEATURES_DIR,
                harness_core::features::FEATURES_FILE,
            ))));
        }
        // Without the sandbox a run could have rewritten either program.
        for (path, was) in [&bench.program, &made.program].iter().zip(digests) {
            if harness_core::hash::file_hash(path)? != was {
                return Err(Error::Invariant(crate::C_PROGRAM_CHANGED.to_string()));
            }
        }
        Ok(Ok(()))
    }

    /// Write the parts of `made` in the ledger, in the place of `old`'s.
    fn write(&self, made: &Made, old: Option<&CutFile>) -> Result<(), Error> {
        let root = self.resolver.root();
        self.folder(&made.cut.file)?;
        for (part, text) in made.cut.parts.iter().zip(&made.texts) {
            harness_core::ledger::write_atomic(&root.join(&part.path), text)?;
        }
        // A part the new cut has no place for: the harness's own file, taken
        // away only when it is still what the harness wrote.
        for gone in old.iter().flat_map(|o| &o.parts) {
            let kept = made.cut.parts.iter().any(|p| p.path == gone.path);
            let path = root.join(&gone.path);
            if !kept && harness_core::hash::file_hash(&path).is_ok_and(|now| now == gone.digest) {
                std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
            }
        }
        Ok(())
    }

    /// Make the folder of `file`'s parts, never through a link.
    fn folder(&self, file: &str) -> Result<(), Error> {
        let mut dir = self.ctx.ledger.clone();
        let below = std::iter::once(cut::CUT_DIR).chain(file.split('/').filter(|s| !s.is_empty()));
        for name in below {
            dir.push(name);
            match std::fs::symlink_metadata(&dir) {
                Ok(m) if m.file_type().is_dir() => {}
                Ok(_) => {
                    return Err(Error::Invariant(format!(
                        "{} is not a real directory; refusing to write through it",
                        dir.display()
                    )))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    std::fs::create_dir(&dir).map_err(|e| Error::io(&dir, e))?
                }
                Err(e) => return Err(Error::io(&dir, e)),
            }
        }
        Ok(())
    }
}

/// The runs of one batch are not counted aloud.
struct Quiet;

impl InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}
    fn runs(&mut self, _: u64, _: u64) {}
}

/// The run that differed, by its file and arguments, and by what of its form
/// `way` they do not hold: that the file was the program's standard input, and
/// the files that stood beside it.
fn on_file(d: &ic::Difference, way: Option<&ic::Shape>) -> String {
    use harness_core::text::safe_line;
    let mut run = vec![safe_line(&d.args.join(" "))];
    if let Some(way) = way {
        run.extend(way.stdin.map(|stdin| stdin.words().to_string()));
        run.push(harness_core::beside::words(&way.files, safe_line));
    }
    run.retain(|part| !part.is_empty());
    format!("on {} ({})", safe_line(&d.input), run.join(", "))
}

/// The program built from the parts did not finish a run the original did:
/// on a busy computer that says nothing.
fn not_finished(on: &str) -> Stop {
    Stop::NotNow(format!(
        "the program built from the parts did not finish in time {on}, where the original did"
    ))
}

/// Nor does one that could not even be started.
fn not_started(on: &str) -> Stop {
    Stop::NotNow(format!(
        "the program built from the parts could not be started {on}"
    ))
}

/// The program built from the parts ended as `parts` where the original
/// ended well, or gave another result (`detail`).
fn differs(on: &str, parts: &ScenarioRun, detail: &str) -> Stop {
    let how = match parts.end {
        ScenarioEnd::TimedOut => return not_finished(on),
        ScenarioEnd::ExecFailed => return not_started(on),
        ScenarioEnd::Signaled(n) => format!("it crashed (signal {n}) and the original did not"),
        ScenarioEnd::Overflow => {
            "it printed more than the harness keeps, and the original did not".to_string()
        }
        // The words are a verdict's, whose second program is the Rust.
        ScenarioEnd::Exited(_) => format!(
            "{} (the original first)",
            detail.replace("candidate run failed: ", "the second ")
        ),
    };
    Stop::Refused(format!(
        "the program built from the parts does not do what the original does {on}: {how}"
    ))
}

/// What is said of parts someone worked on whose file changed.
fn out_of_date(shown: &str, parts: usize, why: &str, plan: &str) -> String {
    format!(
        "{shown} is cut into {parts} parts, and they are out of date: {why}. Work on them exists, \
         so they are not replaced on their own: put {shown} back as it was, or run `{plan} \
         --cut-again {shown}` to cut it as it is now (the pieces whose C changes are then out of \
         date)"
    )
}

/// Whether a compiler or a linker that failed was stopped from outside (a
/// signal, no room left), itself or the program it had started, which it
/// then only reports: that is not a word about what it was given.
pub(crate) fn stopped(status: std::process::ExitStatus, said: &str) -> bool {
    // A shell's way of saying that a signal ended its child.
    status.code().is_none_or(|code| code > 128)
        || [
            "failed due to signal",
            "unable to execute command",
            "Killed signal terminated program",
            "terminated with signal",
            "No space left on device",
        ]
        .iter()
        .any(|words| said.contains(words))
}

/// Why nothing can be compared when the original does not build; the way on
/// at the end of `why` ([`FileArgs::way_on`]) after it, on the same line.
fn does_not_build(why: &str) -> String {
    let said = |why: &str| format!("the program does not build as it is ({why})");
    match harness_core::file_names::way_on_in(why) {
        Some(line) => {
            let own = why.trim_end().strip_suffix(line).unwrap_or(why);
            format!("{}. {line}", said(own.trim_end()))
        }
        None => said(why),
    }
}

impl Bench {
    /// Every C file of `whole` compiled as the judge compiles it, and the
    /// program linked.
    fn build(
        whole: &TargetContext,
        progress: &mut dyn InputsProgress,
    ) -> Result<Result<Bench, Stop>, Error> {
        if sandbox::sandbox_mode() == "none" || SPOILED.with(std::cell::Cell::get).no_sandbox {
            return Ok(Err(Stop::NotNow(
                "a cut is checked by running the program, and this computer has no sandbox to \
                 run it in"
                    .into(),
            )));
        }
        let Some(wp_args) = crate::whole_program_args(whole)? else {
            return Ok(Err(Stop::NotNow(format!(
                "a cut is checked by running the program, and it is not known how to: {}",
                harness_core::program::whole_program_way_out_in(whole)
            ))));
        };
        let link_args = crate::extra_link_args(whole)?;
        let base = Base::resolve(whole, CUT_BUILD_DIR, &["cc"])?;
        let (_, build) = base.build_dirs(CUT_BUILD_DIR)?;
        let host = match sandbox::sandbox_mode() {
            "sandbox-exec" => Some(HostDirs::from_env()?),
            _ => None,
        };
        let profile = match &host {
            Some(host) => Some(sandbox::render_profile(&ProfileSpec {
                host,
                target_root: &base.root,
                toolchain: true,
                write_dirs: std::slice::from_ref(&build),
                write_files: &[],
            })?),
            None => None,
        };
        let runner = Runner::new(&base.root, base.allowlist.clone(), base.timeout, profile)?;
        base.learn_file_names(&runner)?;
        progress.message("building the C program…");
        let c_files = crate::program_c_files_in(&base, CUT_BUILD_DIR)?;
        if let Some(odd) = crate::irregular_c_file(&c_files) {
            return Ok(Err(Stop::NotNow(does_not_build(&format!(
                "{} is not a regular file",
                odd.strip_prefix(&base.root).unwrap_or(odd).display()
            )))));
        }
        let dir = fresh_dir_for(&build, "c", CUT_BUILD_DIR)?;
        let name = harness_core::features::program_name(&whole.config);
        let mut bench = Bench {
            program: dir.join(&name),
            base,
            runner,
            host,
            build,
            link_args,
            wp_args,
            name,
            files: Vec::new(),
        };
        let object = |i: usize| dir.join(format!("{:03}.o", i + 1));
        let compiled =
            crate::pool::in_order(c_files.len(), crate::pool::build_workers(), &|i| -> Result<
                Result<Held, String>,
                Error,
            > {
                let args = bench.args(&c_files[i])?;
                match bench.compile(&c_files[i], &args, &["-O2"], &object(i))? {
                    Ok(_) => Held::of(&object(i)).map(Ok),
                    // The program not building is tried again by every plan,
                    // whatever the compiler's end.
                    Err(Fault::Said(why)) => Ok(Err(
                        (args.way_on).map_or(why.clone(), |w| format!("{why}\n{w}"))
                    )),
                    Err(Fault::Unfinished(why)) => Ok(Err(why)),
                }
            })?;
        let held = match compiled {
            Ok(held) => held,
            Err(why) => return Ok(Err(Stop::NotNow(does_not_build(&why)))),
        };
        for (i, held) in held.into_iter().enumerate() {
            let rel = c_files[i]
                .strip_prefix(&bench.base.root)
                .unwrap_or(&c_files[i]);
            bench
                .files
                .push((path_str(rel)?.to_string(), object(i), held));
        }
        let objects: Vec<PathBuf> = bench.files.iter().map(|(_, o, _)| o.clone()).collect();
        if let Err(fault) = bench.link(&objects, &bench.program)? {
            return Ok(Err(fault.of_the_program()));
        }
        Ok(Ok(bench))
    }

    /// `file`'s own arguments, `__FILE__` reading as the project names the
    /// file: a part says the original's name that way too, wherever the
    /// project stands. So in every compile here, whatever the project's other
    /// builds do ([`crate::file_names`]), `full_file_paths` among them: a cut
    /// compares a file with its parts, and says nothing of the setting. A
    /// compiler that does not know the flag, or C that includes itself, then
    /// fails to build, which leaves the file whole. With `=` in the project's
    /// path nothing fails: `__FILE__` is then neither the full path nor the
    /// part's name, and only a program that prints it is seen to differ.
    fn args(&self, file: &Path) -> Result<FileArgs, Error> {
        let mut args = self.base.file_args(file)?;
        if args.names.is_empty() {
            args.names = FileNames::FromRoot { may_be_why: false }.flags(&self.base.root)?;
        }
        Ok(args)
    }

    /// Compile `source` to `out`: the warnings the compiler gave, each with
    /// the project's folder and the column left out, or its first words when
    /// it refused.
    fn compile(
        &self,
        source: &Path,
        args: &FileArgs,
        flags: &[&str],
        out: &Path,
    ) -> Result<Result<BTreeSet<String>, Fault>, Error> {
        let mut cflags: Vec<String> = flags.iter().map(|f| (*f).to_string()).collect();
        cflags.push("-c".to_string());
        let inputs = [source.to_path_buf()];
        let ran = self.runner.tool_run(&crate::cc_argv(&CcInvocation {
            args,
            cflags: &cflags,
            quiet: false,
            out,
            inputs: &inputs,
            libs: &[],
        })?)?;
        let said = String::from_utf8_lossy(&ran.stderr);
        let root = format!("{}/", path_str(&self.base.root)?);
        let mut lines = said.lines().map(|l| without_column(&l.replace(&root, "")));
        match ran.end {
            ChildEnd::Exited(status) if status.success() => {
                Ok(Ok(lines.filter(|l| l.contains("warning:")).collect()))
            }
            ChildEnd::Exited(status) if stopped(status, &said) => Ok(Err(Fault::Unfinished(
                "the computer stopped the compiler".to_string(),
            ))),
            ChildEnd::Exited(status) => Ok(Err(match lines.find(|l| l.contains("error:")) {
                Some(line) => Fault::Said(line),
                // Killed, or out of room: not a word about the C.
                None => Fault::Unfinished(format!("the compiler ended without a word ({status})")),
            })),
            ChildEnd::TimedOut => Ok(Err(Fault::Unfinished(format!(
                "the compiler did not finish in {} seconds",
                self.runner.timeout.as_secs()
            )))),
            ChildEnd::OutputOverflow => Ok(Err(Fault::Said(
                "the compiler printed more than the harness keeps".to_string(),
            ))),
        }
    }

    /// Link `objects` into `out`; the linker's words when it cannot.
    fn link(&self, objects: &[PathBuf], out: &Path) -> Result<Result<(), Fault>, Error> {
        let args = self.base.link_file_args();
        let ran = self.runner.tool_run(&crate::cc_argv(&CcInvocation {
            args: &args,
            cflags: &[],
            quiet: true,
            out,
            inputs: objects,
            libs: &self.link_args,
        })?)?;
        Ok(match ran.end {
            ChildEnd::Exited(status) if status.success() => Ok(()),
            ChildEnd::Exited(status) => {
                let said = String::from_utf8_lossy(&ran.stderr)
                    .replace(&format!("{}/", self.base.root.display()), "");
                Err(if stopped(status, &said) {
                    Fault::Unfinished("the computer stopped the linker".to_string())
                } else if said.trim().is_empty() {
                    Fault::Unfinished(format!("the linker ended without a word ({status})"))
                } else {
                    Fault::Said(harness_core::features::one_line(&said))
                })
            }
            ChildEnd::TimedOut => Err(Fault::Unfinished(format!(
                "the linker did not finish in {} seconds",
                self.runner.timeout.as_secs()
            ))),
            ChildEnd::OutputOverflow => Err(Fault::Said(
                "the linker printed more than the harness keeps".to_string(),
            )),
        })
    }
}

/// `file:12:5: words` without the 5: a line the harness changed (a `static`
/// gone) has its words further to the left.
fn without_column(line: &str) -> String {
    let mut fields = line.splitn(4, ':');
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some(file), Some(row), Some(column), Some(rest))
            if [row, column]
                .iter()
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) =>
        {
            format!("{file}:{row}:{rest}")
        }
        _ => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_core::beside::Beside;
    use harness_core::features::{Input, Stdin};

    /// What was left out of the check is said beside what was run, each for
    /// its own reason.
    #[test]
    fn the_line_says_what_was_not_run() {
        let mut checked = Checked {
            runs: 3530,
            scenarios: 10,
            scenarios_all: 10,
            inputs: 440,
            ways: 8,
            ..Checked::default()
        };
        assert_eq!(
            checked_words(&checked),
            "The program built from the parts gave the same result as the original on 3,530 runs \
             (all 10 of its scenarios, and 440 input files in 8 ways)"
        );
        checked.scenarios = 7;
        checked.scenarios_left = 1;
        checked.scenarios_unreadable = 1;
        checked.inputs_left = 72;
        checked.inputs_unreadable = 1;
        checked.inputs_too_large = 4;
        checked.ways_left = 2;
        checked.both_error = 1200;
        checked.skipped = 3;
        assert_eq!(
            checked_words(&checked),
            "The program built from the parts gave the same result as the original on 3,530 runs \
             (7 of its 10 scenarios, and 440 of 512 input files in 8 of 10 ways). On 1,200 of \
             these runs both ended with an error. Not run, for time: 1 scenario and 72 input \
             files. Not run at all: 1 scenario whose input file cannot be read, 1 input file \
             that could not be read, 4 files too large for this check. 3 more runs could not be \
             compared: the original does not give the same result twice there, crashes, or does \
             not finish"
        );
    }

    /// A linker or a compiler the system stopped says nothing of the cut,
    /// also when it is the one that started it who reports it.
    #[test]
    fn a_tool_that_was_stopped_is_told_from_one_that_refused() {
        use std::os::unix::process::ExitStatusExt;
        let exited = |code: i32| std::process::ExitStatus::from_raw(code << 8);
        assert!(stopped(std::process::ExitStatus::from_raw(9), ""));
        assert!(stopped(exited(137), ""));
        for said in [
            "clang: error: unable to execute command: Killed: 9\nclang: error: linker command \
             failed due to signal (use -v to see invocation)",
            "collect2: fatal error: ld terminated with signal 9 [Killed]",
            "gcc: fatal error: Killed signal terminated program cc1",
        ] {
            assert!(stopped(exited(1), said), "{said}");
        }
        assert!(!stopped(
            exited(1),
            "Undefined symbols: _nowhere\nclang: error: linker command failed with exit code 1"
        ));
    }

    /// A program that does not end in time says nothing of the cut; one that
    /// crashes does, in words that name no candidate.
    #[test]
    fn a_time_out_is_no_refusal_and_a_crash_is_one() {
        let ended = |end| ScenarioRun {
            end,
            stdout: Vec::new(),
            stderr: Vec::new(),
            collected: None,
            before: crate::left::Left::Entries(Default::default()),
            after: crate::left::Left::Entries(Default::default()),
            beside: Vec::new(),
        };
        let on = "in the scenario a/b";
        let late = differs(on, &ended(ScenarioEnd::TimedOut), "");
        assert!(matches!(&late, Stop::NotNow(why) if why.contains("did not finish in time")));
        assert_eq!(
            differs(on, &ended(ScenarioEnd::Signaled(11)), ""),
            Stop::Refused(
                "the program built from the parts does not do what the original does in the \
                 scenario a/b: it crashed (signal 11) and the original did not"
                    .into()
            )
        );
        let fault = Fault::Unfinished("the compiler did not finish in 5 seconds".into());
        assert!(matches!(fault.of_parts("part 1"), Stop::NotNow(_)));
        let line = harness_core::file_names::way_on("harness.toml");
        assert_eq!(
            does_not_build(&format!("a.c:1: error: no\n{line}")),
            format!("the program does not build as it is (a.c:1: error: no). {line}")
        );
        let fault = Fault::Said("a.c:1: error: no".into());
        assert_eq!(
            fault.of_parts("part 1 does not compile"),
            Stop::Refused("part 1 does not compile: a.c:1: error: no".into())
        );
    }

    /// A run on one of the input files is named by how the file was given.
    #[test]
    fn a_run_that_differs_says_how_its_file_was_given() {
        let mut d = ic::Difference {
            shape: 1,
            args: vec!["-c".into(), "{input}".into()],
            input: "test/a.txt".into(),
            parts: Vec::new(),
        };
        let given = |stdin, files: &[&str]| ic::Shape {
            stdin,
            files: (files.iter())
                .map(|f| Beside::new(Input::File(f.to_string())))
                .collect(),
            ..ic::shapes(&[], &[]).0[0].clone()
        };
        assert_eq!(on_file(&d, None), "on test/a.txt (-c {input})");
        assert_eq!(
            on_file(&d, Some(&given(None, &["test/a.dict"]))),
            "on test/a.txt (-c {input}, with test/a.dict in its folder)"
        );
        d.args.pop();
        assert_eq!(
            on_file(&d, Some(&given(Some(Stdin::Pipe), &[]))),
            "on test/a.txt (-c, standard input from a pipe)"
        );
        d.args.pop();
        assert_eq!(
            on_file(&d, Some(&given(Some(Stdin::File), &[]))),
            "on test/a.txt (standard input from a file)"
        );
        assert_eq!(
            on_file(&d, Some(&given(Some(Stdin::File), &["a.dict", "b.dict"]))),
            "on test/a.txt (standard input from a file, with a.dict and b.dict in its folder)"
        );
    }
}
