//! How far the checks of a finished program reach, in plain words: the
//! section "How far the checks reach" of the README that `harness export`
//! writes ([`crate::export::readme_text`]), and the one line the command
//! ends with.
//!
//! The rule of every sentence here: a number says what it counts; a record
//! that is missing is said to be missing, never passed over; and nothing is
//! said that a record does not hold. Where two records disagree, the smaller
//! claim is made. Pure words: harness-oracle reads the records and fills
//! [`Reach`].

use crate::adopt::Made;
use crate::attempts::Asked;
use crate::beside::{self, Beside};
use crate::features::{typed, Sample, Scenario, Stdout, INPUT_ARG};
use crate::inputs_check::{
    self as ic, files_words, not_run_words, skipped_words, thousands, ways_run, Counts, Report,
    Shape,
};
use crate::own_tests::{self as ot, SuitesFile};
use crate::perf::results::{FailedRun, Row};
use crate::rust_varied::Weight;
use crate::status::{self, Said, Worth};
use crate::verdict::CutOff;
use crate::watched::Of;
use std::collections::{BTreeMap, BTreeSet};

/// What stands for each input in a form of the command.
const FILE: &str = "FILE";

/// How far the checks reach, from the tool's records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// The whole-program check's own arguments, put before a sample's name.
    pub flags: Vec<String>,
    /// The scenarios.
    pub scenarios: Scenarios,
    /// The check on many real inputs.
    pub real_inputs: RealInputs,
    /// The project's own tests.
    pub own_tests: OwnTests,
    /// The program's start: how it was checked.
    pub start: Start,
    /// How much of the C the scenarios ran.
    pub functions: Functions,
    /// What the watched runs on real inputs ran of it.
    pub watched: Watched,
    /// The command that watches them.
    pub watch_command: String,
    /// Each piece but the start, by its folder, and how strong its test
    /// program was found to be.
    pub test_programs: Vec<(String, Strength)>,
    /// The uses of `unsafe` in the Rust written out.
    pub unsafe_uses: UnsafeUses,
    /// The speed measured of the program and of its pieces.
    pub speed: Speed,
    /// What checks saw the Rust in use do otherwise from run to run.
    pub varied: Varied,
    /// Every crate, by its folder, the start's too, and who wrote its Rust.
    pub writers: Vec<(String, Writer)>,
    /// The folders of the pieces that were allowed to read the environment.
    pub reads_environment: Vec<String>,
}

/// The person's scenarios, as the last check of the program's start left
/// them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scenarios {
    /// Those whose result was compared with the C's, and was the same.
    pub compared: Vec<Scenario>,
    /// Those described and not compared, each with why.
    pub not_compared: Vec<(Scenario, String)>,
    /// The file that describes them could not be read, and why: how many it
    /// holds is not known.
    pub unreadable: Option<String>,
}

/// The check on many real inputs, as `harness state status` tells of it
/// ([`status::real_inputs_said`]): what is said here of a report is its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RealInputs {
    /// There is no report.
    NotRun,
    /// There is one, and this file of the project's, which holds it, cannot
    /// be read.
    Unreadable(String),
    /// It came with the project, or is not known to have been made on this
    /// computer: nothing it holds is told, or counted.
    Elsewhere(Made, Said),
    /// It was made here, and the pieces in Rust, their Rust, their order, or a
    /// file that stood beside its inputs, is another since.
    OutOfDate(Box<OldReport>),
    /// It was made here, of the program as it stands.
    Current(Box<Report>, Said),
}

impl RealInputs {
    /// Of what the report is worth today. `start` is the plan's piece holding
    /// the program's start, `ledger_rel` the ledger from the project's folder.
    pub fn of(today: ic::Today, start: Option<&str>, ledger_rel: &str) -> RealInputs {
        // No command stands in the README, so none is of a tool.
        let Some(said) = status::real_inputs_said(&today, start, ledger_rel, None) else {
            return RealInputs::NotRun;
        };
        let read = match today {
            ic::Today::None => return RealInputs::NotRun,
            ic::Today::Unreadable => {
                return RealInputs::Unreadable(said.after.unwrap_or_default());
            }
            ic::Today::Read(read) => read,
        };
        match (read.made, status::real_inputs_changed(&read)) {
            (made @ (Made::CameWith | Made::NotKnown), _) => RealInputs::Elsewhere(made, said),
            (Made::Here, None) => RealInputs::Current(Box::new(read.report), said),
            (Made::Here, Some(changed)) => RealInputs::OutOfDate(Box::new(OldReport {
                said,
                changed,
                counts: read.report.counts,
            })),
        }
    }

    /// Whether a report is there of which nothing is counted, and in whose runs
    /// the program may have run: one from elsewhere, whatever it holds, and an
    /// older one that counted runs.
    fn may_have_run(&self) -> bool {
        match self {
            RealInputs::Elsewhere(..) => true,
            RealInputs::OutOfDate(old) => old.counts.runs > 0,
            RealInputs::NotRun | RealInputs::Unreadable(_) | RealInputs::Current(..) => false,
        }
    }
}

/// A report on many real inputs that is older than something it was made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldReport {
    /// What is said of it: what is different now, and a finding, but no other
    /// outcome.
    pub said: Said,
    /// What is different now, for after "since then".
    pub changed: String,
    /// What it counted.
    pub counts: Counts,
}

/// The project's own tests, as `harness state status` tells of them
/// ([`status::own_tests_said`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnTests {
    /// There is no report; the person's file of suites as it is.
    NoReport(SuitesFile),
    /// There is one.
    Report {
        /// What is said of each suite, or of the report.
        said: Vec<Said>,
        /// It holds a suite's result, whatever that came to and wherever it was
        /// made: the program may have run then.
        ran: bool,
    },
}

impl OwnTests {
    /// Of what the report is worth today, and of the file of suites.
    pub fn of(today: &ot::Today, file: SuitesFile, ledger_rel: &str) -> OwnTests {
        match today {
            ot::Today::None => OwnTests::NoReport(file),
            _ => OwnTests::Report {
                said: status::own_tests_said(today, ledger_rel, None),
                ran: matches!(today, ot::Today::Read(read) if !read.suites.is_empty()),
            },
        }
    }

    /// Whether the program may have run in one of them, as far as a record tells.
    fn may_have_run(&self) -> bool {
        matches!(self, OwnTests::Report { ran: true, .. })
    }
}

/// How the program's start was checked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// It has a test program of its own.
    pub test_program: bool,
    /// What its last check says of the real inputs it ran the whole program
    /// on, when it did.
    pub real_inputs: Option<String>,
    /// The forms of the command that check ran on them: those that today's
    /// scenarios give, when it was made under them. `None` when it was not, or
    /// today's cannot be read: which forms it ran is then not known.
    pub forms: Option<Vec<Shape>>,
}

/// How much of the C the scenarios ran, from the map of the features.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Functions {
    /// Why it is not recorded, for after a colon.
    NotRecorded(String),
    /// A map that is of the program and the scenarios as they are.
    Recorded {
        /// The program's functions that a scenario ran.
        ran: usize,
        /// Those that could be watched, the ones that ran among them.
        watched: usize,
        /// Those that could not.
        unwatched: usize,
        /// How many scenarios have no whole record of what they ran: `ran`
        /// may then be too low, and which pieces none of them ran is not
        /// known.
        incomplete: usize,
        /// The folders of the pieces whose every function was watched and
        /// none was run; empty while `incomplete` is not 0.
        never_run: Vec<String>,
        /// Those of which no function was seen to run and some could not be
        /// watched; empty while `incomplete` is not 0.
        not_known: Vec<String>,
        /// Those with no function in their own files that the tool could watch
        /// (tables of data): in none of the lists above. Empty while
        /// `incomplete` is not 0.
        no_function: Vec<String>,
    },
}

/// Which of the C's functions run on real inputs, from the record of the
/// watched runs ([`crate::watched`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Watched {
    /// There is no record.
    #[default]
    NotRecorded,
    /// There is one, and this file of the project's, which holds it, cannot
    /// be read.
    Unreadable(String),
    /// What it was made from changed since, or the report of the runs it was
    /// chosen from is not the one the README tells of.
    Older(Box<OldWatched>),
    /// Nothing could be watched.
    CouldNot(Box<NothingWatched>),
    /// It is of the C, the forms of the command and the files as they are, and
    /// of the very runs that [`RealInputs::Current`] tells of.
    Current(Box<WatchedRuns>),
}

/// A try to watch runs that came to nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NothingWatched {
    /// Its date.
    pub when: String,
    /// Why.
    pub why: String,
    /// What changed since, for after "since then"; empty when nothing did.
    pub changed: String,
}

/// What a record of watched runs held that no longer holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldWatched {
    /// Its date.
    pub when: String,
    /// Why it no longer holds.
    pub why: NoLonger,
    /// The runs it counted.
    pub watched: u64,
    /// The functions they ran.
    pub functions: usize,
}

/// Why a record of watched runs no longer holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoLonger {
    /// What changed since it was made, for after "since then".
    Changed(String),
    /// [`RealInputs::NotRun`]: there is no report of the runs beside it.
    NoReport,
    /// [`RealInputs::OutOfDate`], and what is different since that report.
    ReportOlder(String),
    /// [`RealInputs::Elsewhere`].
    ReportElsewhere(Made),
    /// [`RealInputs::Unreadable`].
    ReportUnreadable,
    /// The report is of another run of the check, or that one ran nothing.
    AnotherRun,
}

impl NoLonger {
    /// In words; what changed is told as such by `changed`.
    fn words(&self, changed: impl Fn(&str) -> String) -> String {
        match self {
            NoLonger::Changed(what) => changed(what),
            NoLonger::NoReport => "no report of the check on many real inputs is here".into(),
            NoLonger::ReportOlder(changed) => {
                format!("since the report of the check on many real inputs {changed}")
            }
            NoLonger::ReportElsewhere(made) => format!(
                "the report of the check on many real inputs {}",
                status::from_where(*made)
            ),
            NoLonger::ReportUnreadable => {
                "the report of the check on many real inputs could not be read".into()
            }
            NoLonger::AnotherRun => {
                "the report here of the check on many real inputs is of another run of it, and no \
                 record of watched runs of that one is here"
                    .into()
            }
        }
    }
}

/// What a record of watched runs holds, of the program as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchedRuns {
    /// The date of the check's report.
    pub when: String,
    /// The runs and the files of the check they were chosen from.
    pub of: Of,
    /// The files of the runs that were chosen to be watched: those of
    /// `watched` and of `not_counted` together.
    pub files: u64,
    /// The runs that count as watched.
    pub watched: u64,
    /// The others that were chosen, by why what they ran is not counted.
    pub not_counted: Vec<(String, u64)>,
    /// The program's functions that a watched run ran.
    pub ran: usize,
    /// Those that could be watched, the ones that ran among them.
    pub could_be_watched: usize,
    /// Those that could not be watched, and were not seen to run.
    pub unwatched: usize,
    /// Functions the record names that are not the program's.
    pub unknown: usize,
    /// What the features map says beside it; `None` when it tells nothing of
    /// the program as it is.
    pub beside: Option<BesideScenarios>,
    /// The pieces of which no scenario was seen to run a function, and a
    /// watched run was. This list and the next two are empty while the map
    /// lacks a scenario, and are held to the watched runs alone when it tells
    /// nothing: then this one is empty.
    pub reached: Vec<String>,
    /// Those of which neither ran one, and every one was watched.
    pub not_reached: Vec<String>,
    /// Those of which neither was seen to, and some could not be watched.
    pub not_known: Vec<String>,
}

/// The functions of watched runs beside those of the scenarios.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BesideScenarios {
    /// How many of the watched runs' functions the map could watch and no
    /// scenario ran; `None` when not every scenario's are recorded.
    pub by_none: Option<usize>,
    /// How many of them the map could not watch: whether a scenario runs one
    /// is not known.
    pub not_known: usize,
    /// How many were seen to run by either.
    pub either: usize,
}

/// How strong a piece's test program was found to be: mistakes were planted
/// in the piece's C, and those it noticed were counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Strength {
    /// The measure.
    Measured(Caught),
    /// There was no place in its C to plant one.
    NothingToPlant,
    /// A person wrote the test program, and it was never measured.
    ByHand,
    /// There is no measure of it, or none that counts today.
    NotKnown,
}

/// The mistakes planted in one piece's C.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Caught {
    /// Caught by the test program.
    pub caught: u32,
    /// Those that counted: they compiled, changed the program, and no person
    /// ruled them out.
    pub counted: u32,
    /// Every one that was tried.
    pub tried: u32,
    /// The places in the C where one could be planted.
    pub places: u32,
    /// Missed, and ruled out by a person: not among the counted.
    pub ruled_out: u32,
    /// Of 1,000 counted ones, how many had to be caught.
    pub permille: u32,
    /// Tried beside them in single functions, after the rest: in none of the
    /// counts above.
    pub extra: u32,
    /// The headers with code of the piece's own in which none could be
    /// planted: nothing above is of their code.
    pub headers_left_out: u32,
}

/// Files of one kind, and the uses of `unsafe` in them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Uses {
    /// How many files.
    pub files: usize,
    /// How many uses of the word in their code
    /// ([`crate::worth_knowing::unsafe_uses`]).
    pub uses: usize,
}

/// The uses of `unsafe` in the Rust written out, by the kind of file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnsafeUses {
    /// `logic.rs`: what a piece does.
    pub logic: Uses,
    /// `ffi.rs`: what joins a piece to the others.
    pub joins: Uses,
    /// The files the tool writes itself.
    pub tool: Uses,
    /// Any other.
    pub other: Uses,
}

impl UnsafeUses {
    /// Count the Rust file `name` (from its crate's `src/`), holding `text`.
    pub fn add(&mut self, name: &str, text: &str) {
        // The tool's own `lib.rs` only names the modules: one with a function
        // in it is somebody else's.
        let names_modules_only = || {
            !crate::worth_knowing::code_only(text)
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == "fn")
        };
        let of = match name {
            "logic.rs" => &mut self.logic,
            "ffi.rs" => &mut self.joins,
            "lib.rs" if names_modules_only() => &mut self.tool,
            _ if crate::worth_knowing::written_by_the_harness(name) => &mut self.tool,
            _ => &mut self.other,
        };
        of.files += 1;
        of.uses += crate::worth_knowing::unsafe_uses(text);
    }
}

/// The speed measured of the program and of its pieces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Speed {
    /// There is no record, or its files hold no row.
    NotMeasured,
    /// What the record holds.
    Recorded(Box<Measures>),
}

/// The record of the speed, every row of every file of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Measures {
    /// The rows of the program as it stood, one a workload.
    pub rows: Vec<Measure>,
    /// How many workloads have a row of the C alone, and none of the program.
    pub c_alone: usize,
    /// The file of the project's that holds both, when it is there and cannot
    /// be used: not read, not parsed, or of another shape.
    pub unusable: Option<String>,
    /// The rows of single pieces, each with the piece's folder: that piece in
    /// Rust and the rest of the program in C. Never among the program's.
    pub pieces: Vec<(String, Measure)>,
    /// The pieces' files that are there and cannot be used.
    pub pieces_unusable: Vec<String>,
    /// The file that lists the workloads, when it is there and cannot be gone
    /// by, and what could not be done with it: "read" or "used".
    pub workloads_file: Option<(String, &'static str)>,
    /// The command that shows the figures.
    pub command: String,
}

/// One row: what measuring the program beside the C on one workload came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measure {
    /// The workload's id.
    pub workload: String,
    /// What it came to.
    pub came: Came,
    /// Why it is not of the program (or the piece) as it stands; `None` when
    /// it is.
    pub not_counted: Option<NotCounted>,
    /// The row keeps an earlier finding that the program behaved differently
    /// from the C, which no later measure cleared
    /// ([`Row::found_before`]).
    pub found_before: bool,
    /// Why a later try, kept beside the row, came to no measure
    /// ([`Row::last_try`]).
    pub later_try: Option<String>,
}

impl Measure {
    /// What `row`, of the program or of a piece, holds.
    pub fn of(row: &Row, not_counted: Option<NotCounted>) -> Measure {
        Measure {
            workload: row.workload.clone(),
            came: Came::of(&row.outcome, row.failed_run.as_ref()),
            not_counted,
            found_before: row.found_before.is_some(),
            later_try: (row.last_try.as_ref()).map(|t| match Came::of(&t.outcome, None) {
                Came::NoFigure(_, why) | Came::Different(why) => why,
                // The replace rule keeps no such try beside a row.
                Came::Figure => "the record does not tell why".to_string(),
            }),
        }
    }

    /// A difference from the C stands in the row, found then or earlier.
    fn differs(&self) -> bool {
        self.found_before || matches!(self.came, Came::Different(_))
    }
}

/// What a row came to, in the order the README tells it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Came {
    /// A figure.
    Figure,
    /// The program did not do as the C did: in words, for after a comma.
    Different(String),
    /// No figure, and why; the number is the kind's place in the telling.
    NoFigure(u8, String),
}

/// What the program did when a measure found that it prints, or ends,
/// otherwise than the C.
const BEHAVED_DIFFERENTLY: &str = "the program behaved differently from the C";

impl Came {
    /// What a row of `outcome`, whose `failed` run ended otherwise, came to:
    /// no more than the two hold. The program ending otherwise than the C is a
    /// difference, as it is for the check on real inputs.
    fn of(outcome: &str, failed: Option<&FailedRun>) -> Came {
        let none = |place, why: &str| Came::NoFigure(place, why.to_string());
        match outcome {
            "measured" => Came::Figure,
            "behaves-differently" => Came::Different(BEHAVED_DIFFERENTLY.to_string()),
            o if o.starts_with("run-failed: ") && o != "run-failed: unmeasurable" => match failed {
                Some(run) if run.side == "c" => Came::NoFigure(
                    0,
                    format!(
                        "a timed run of the C did not end as its first runs did ({})",
                        ended(&run.end)
                    ),
                ),
                // Its first run had ended as the C's had, else it would be
                // told as behaving differently.
                Some(run) => Came::Different(format!(
                    "a timed run of the program did not end as its first run did, which had ended \
                     as the C's had ({})",
                    ended(&run.end)
                )),
                // The C had ended both its runs by then.
                None if o == "run-failed: timeout" => {
                    Came::Different("the program ran out of time where the C did not".to_string())
                }
                None => none(0, "a run failed, and the record does not tell whose"),
            },
            "could-not-start" => none(0, "the program could not be started"),
            "stopped-by-sigkill" => {
                none(1, "a run was ended by a kill signal the tool did not send")
            }
            "too-short" => none(2, "the runs were too short to time"),
            "run-failed: unmeasurable" => none(3, "the tool could not measure a run"),
            "input-unusable" => none(3, "the input could not be used"),
            "does-not-link" => none(3, "the program did not link"),
            "crate-does-not-build" => none(3, "a piece did not build"),
            "mixed-panic" => none(
                3,
                "the pieces do not go together in one program (they handle a panic in two ways)",
            ),
            "not-verified" | "replaces-mismatch" => none(3, "a piece could not be measured"),
            other => Came::NoFigure(4, format!("the record says only `{other}`")),
        }
    }
}

/// How a run ended, as the record writes it.
fn ended(end: &str) -> &str {
    match end {
        "timeout" => "it ran out of time",
        end => end,
    }
}

/// Why a measure of the speed does not count for the program as it stands.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotCounted {
    /// So many pieces beside the start were left out, and the C was measured
    /// in their place.
    AsC(usize),
    /// It is older than what stands today: what changed since.
    Older(Vec<String>),
    /// It could not be worked out whether it still holds.
    NotKnown,
}

/// What checks saw the Rust in use do otherwise from run to run
/// ([`crate::rust_varied`]), under whatever it was judged with then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Varied {
    /// Each finding, with the folder of the crate it is of.
    pub seen: Vec<(String, Seen)>,
    /// The files of the project's that hold such findings and cannot be read.
    pub unreadable: Vec<String>,
}

/// One such finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// The day.
    pub on: String,
    /// What the check said.
    pub said: String,
    /// Whether it counts against the Rust, and why not.
    pub weight: Weight,
}

/// Who wrote a crate's Rust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Writer {
    /// The model the accepted answer was recorded under.
    Model {
        /// Its name.
        name: String,
        /// How it was asked.
        asked: Asked,
    },
    /// A person wrote or changed it.
    ByHand,
    /// No record of an accepted answer is of this Rust.
    NotRecorded,
}

/// `text` in a code span, a backtick in it as it was typed: the span is then
/// fenced by more of them than stand together in the text. No control
/// character in it.
fn code(text: &str) -> String {
    let text = crate::text::safe_line(text);
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    // Markdown takes one space off each end of a span that has one at both.
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{text}{pad}{fence}")
}

/// `n` and its noun: "1 run", "5,784 runs".
fn count(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

/// Folders as a sentence lists them, in code spans.
fn folders<'a>(names: impl IntoIterator<Item = &'a String>) -> String {
    let names: Vec<String> = names.into_iter().map(|n| code(n)).collect();
    names.join(", ")
}

/// What the typed line of a run does not hold, said beside it in brackets:
/// that its output goes to a file, and the files that must stand in the folder
/// it is typed in.
fn aside(stdout: Stdout, files: &[Beside]) -> String {
    let to = match stdout {
        Stdout::File => "output to a file".to_string(),
        Stdout::Pipe => String::new(),
    };
    beside::aside([to, beside::words(files, code)])
}

/// A scenario's line.
fn scenario_line(name: &str, s: &Scenario) -> String {
    format!("{}{}", code(&s.command(name)), aside(s.stdout, &s.files))
}

/// A form of the command, [`FILE`] where the input's name goes.
fn form_line(name: &str, shape: &Shape) -> String {
    let args = shape.args.iter().map(|a| match a.as_str() {
        INPUT_ARG => FILE.to_string(),
        _ => a.clone(),
    });
    let command = typed(name, &shape.env, args);
    let run = match shape.stdin {
        Some(stdin) => stdin.command(&command, FILE),
        None => command,
    };
    format!("{}{}", code(&run), aside(shape.stdout(), &shape.files))
}

/// The forms of the command that the check on many real inputs ran, when the
/// README counts its runs; not those it lists and could not run.
fn forms(real: &RealInputs) -> Vec<&Shape> {
    match real {
        RealInputs::Current(r, _) if r.mixed_link.is_none() && r.counts.runs > 0 => ways_run(r),
        _ => Vec::new(),
    }
}

/// The section, from its heading to the blank line after it. `name` is the
/// program's.
pub fn section(name: &str, reach: &Reach) -> String {
    let mut text = String::from(
        "## How far the checks reach\n\n\
         All of this is counted from the tool's own records, as they were when this file was \
         written.\n\n",
    );
    for paragraph in [
        whole_program(name, reach),
        real_inputs(name, &reach.real_inputs),
        own_tests(&reach.own_tests),
        functions(reach),
        start(&reach.start),
        test_programs(&reach.test_programs),
        unsafe_rust(&reach.unsafe_uses),
        speed(&reach.speed),
        varied(&reach.varied),
        writers(&reach.writers),
        environment(reach),
    ]
    .into_iter()
    .flatten()
    {
        text.push_str(&paragraph);
        text.push_str("\n\n");
    }
    text
}

/// The runs of the whole program, one line each.
fn whole_program(name: &str, reach: &Reach) -> Option<String> {
    let samples: Vec<String> = Sample::ALL
        .iter()
        .map(|s| {
            let args = reach.flags.iter().cloned();
            let args = args.chain(std::iter::once(s.file_name().to_string()));
            format!(
                "- {}, {}\n",
                code(&typed(name, std::iter::empty(), args)),
                s.words()
            )
        })
        .collect();
    let samples = samples.concat();
    let scenarios = &reach.scenarios;
    let mut text = String::from("**The runs of the whole program.** ");
    let unreadable = scenarios.unreadable.as_ref().map(|why| {
        format!(
            "The file that describes the scenarios could not be read ({}), so none is counted. ",
            crate::text::safe_line(why)
        )
    });
    if scenarios.compared.is_empty() {
        text.push_str(&unreadable.unwrap_or_else(|| {
            if scenarios.not_compared.is_empty() {
                "No scenario is described for this program. ".to_string()
            } else {
                "No scenario could be compared. ".to_string()
            }
        }));
        // Files were run too: then the samples are not all there was.
        let ran_files = matches!(&reach.real_inputs, RealInputs::Current(r, _) if r.counts.runs > 0)
            || reach.start.real_inputs.is_some();
        text.push_str(&format!(
            "As far as the records here tell{}, only the judge's three samples were run{}, by the \
             C program and by this one, with the same result:\n\n{samples}\n",
            if ran_files {
                ", and beside the runs on real inputs told of below"
            } else {
                ""
            },
            may_have_run_too(reach)
        ));
    } else {
        text.push_str(&format!(
            "{} and the judge's three samples were run by the C program and by this one, with \
             the same result:\n\n{samples}",
            count(scenarios.compared.len() as u64, "scenario", "scenarios")
        ));
        for s in &scenarios.compared {
            text.push_str(&format!("- {}\n", scenario_line(name, s)));
        }
        text.push('\n');
    }
    let forms = forms(&reach.real_inputs);
    if !scenarios.not_compared.is_empty() {
        text.push_str("Described, and not compared with the C:\n\n");
        for (s, why) in &scenarios.not_compared {
            let its_way = Shape::of(s);
            let its_form = |f: &Shape| f.same_way(&its_way) && f.counts.is_none_or(|c| c.runs > 0);
            let at_the_start = || start_forms(&reach.start).iter().any(its_form);
            text.push_str(&format!(
                "- {}: {}{}\n",
                scenario_line(name, s),
                crate::text::safe_line(why),
                if forms.iter().any(|f| its_form(f)) {
                    "; this form of the command was run on real inputs, told of below"
                } else if at_the_start() {
                    "; this form of the command was run on real inputs when the program's start \
                     was last checked"
                } else {
                    ""
                }
            ));
        }
        text.push('\n');
    }
    text.push_str(match forms.is_empty() {
        true => {
            "A way of calling the program that is not listed here was not compared in any run \
               counted here"
        }
        false => {
            "A way of calling the program that is neither listed here nor among the forms below \
              was not compared in any run counted here"
        }
    });
    if reach.start.real_inputs.is_some() && reach.start.forms.is_none() {
        text.push_str(
            ". The last check of the program's start may have run others: it tells how many ways \
             it ran, and not which",
        );
    }
    text.push('.');
    Some(text)
}

/// " (… may have run the program too)", of what is told of below and counted in
/// no run; nothing where no record of such is here.
fn may_have_run_too(reach: &Reach) -> String {
    let speed = matches!(&reach.speed, Speed::Recorded(record) if !record.rows.is_empty());
    let others: Vec<&str> = [
        (
            reach.real_inputs.may_have_run(),
            "the check on many real inputs",
        ),
        (speed, "the speed measure"),
        (reach.own_tests.may_have_run(), "the project's own tests"),
    ]
    .into_iter()
    .filter_map(|(may, name)| may.then_some(name))
    .collect();
    let which = match others[..] {
        [] => return String::new(),
        ["the speed measure"] => "the speed measure told of below".to_string(),
        [one] => format!("{one}, told of below,"),
        [a, b] => format!("{a} and {b}, both told of below,"),
        _ => {
            let (last, first) = others.split_last().expect("three");
            format!("{} and {last}, all told of below,", first.join(", "))
        }
    };
    format!(" ({which} may have run the program too)")
}

/// Said once where the status's words name a project or a computer: whoever reads
/// them here may have neither.
const WHICH: &str =
    "\"This project\" is the folder that holds the C, and \"this computer\" the one \
                     this file was written on.";

/// The check on many real inputs.
fn real_inputs(name: &str, real: &RealInputs) -> Option<String> {
    const TITLE: &str = "**The real inputs.**";
    const CHECK: &str = "The check of the whole program on many real inputs";
    let (report, said) = match real {
        RealInputs::NotRun => {
            return Some(format!(
                "{TITLE} No report of the check of the whole program on many real inputs is here."
            ))
        }
        RealInputs::Unreadable(file) => {
            return Some(format!(
                "{TITLE} There is a record of the check of the whole program on many real inputs, \
                 and it could not be read ({}). Nothing of it is counted here.",
                code(file)
            ))
        }
        RealInputs::Elsewhere(_, said) => {
            return Some(format!(
                "{TITLE} {CHECK}: {}. Nothing of it is counted here. {WHICH}",
                said.words()
            ))
        }
        RealInputs::OutOfDate(old) => {
            return Some(format!(
                "{TITLE} {CHECK}: {}. That result does not count for the program as it stands.",
                old.said.words()
            ))
        }
        RealInputs::Current(report, said) => (report, said),
    };
    // The day, how much of that program was Rust, and whose Rust was not in it.
    let program =
        (said.program.as_ref()).map_or_else(String::new, |p| format!(" {p}{}", said.without));
    if report.mixed_link.is_some() {
        return Some(format!(
            "{TITLE} The program did not link when it was to be checked on many real \
             inputs{program}, so nothing was run. The pieces' Rust is the same since."
        ));
    }
    let nothing = ic::nothing_compared(report);
    if report.counts.runs == 0 {
        return Some(format!("{TITLE} {CHECK}: {}.", said.words()));
    }
    let c = &report.counts;
    let forms = count(report.shapes.len() as u64, "form", "forms");
    let mut text = format!(
        "{TITLE} {}: {}, in {forms} of the command{}.",
        count(c.runs, "run", "runs"),
        files_words(c),
        not_run_words(report),
    );
    if c.different > 0 {
        text.push_str(&format!(
            " In {} the two programs gave different results.",
            count(c.different, "run", "runs")
        ));
    }
    if c.skipped_total() > 0 {
        text.push_str(&format!(" {}.", skipped_words(c)));
    }
    text.push_str(&match c.identical_both_error {
        _ if nothing.is_some() => " No run could be compared.".to_string(),
        0 => " None ended with the same error on both sides.".to_string(),
        n => format!(
            " {} ended with the same error on both sides (an exit code other than 0): such a \
             run compares an error message, not the program's work.",
            count(n, "run", "runs")
        ),
    });
    for (n, why) in [
        (c.inputs_left_out, "by the check's limit on files"),
        (c.inputs_too_large, "as too large"),
    ] {
        if n > 0 {
            text.push_str(&format!(
                " {}{} left out {why}.",
                if c.inputs_count_stopped {
                    "At least "
                } else {
                    ""
                },
                count(n as u64, "file was", "files were")
            ));
        }
    }
    if report.shapes_left_out > 0 {
        text.push_str(&format!(
            " {} left out by its limit on forms.",
            count(
                report.shapes_left_out as u64,
                "form of the command was",
                "forms of the command were"
            )
        ));
    }
    // What makes the report current is the Rust, and the files its runs put
    // beside the inputs, had it any.
    let same = match report.shapes.iter().all(|s| s.files.is_empty()) {
        true => "The pieces' Rust is",
        false => "The pieces' Rust and the files put beside the inputs are",
    };
    text.push_str(&format!(
        " {same} the same as when this check ran{program}; the C or the scenarios may have changed \
         since."
    ));
    match by_form(name, report) {
        Some(table) => text.push_str(&format!("\n\n{table}")),
        None => {
            text.push_str(if report.shapes.iter().any(|s| s.counts.is_none()) {
                " What the runs of each form came to is not recorded: an older version of the \
                 tool made the check."
            } else {
                " What the runs of each form came to is not said here: the record's counts of \
                 them do not add up to these."
            });
            text.push_str(&format!(" The forms (`{FILE}` is each file in turn):\n"));
            for shape in &report.shapes {
                let run = match shape.was_run() {
                    true => "",
                    false => ": not run, a file to stand beside the input could not be used",
                };
                text.push_str(&format!("\n- {}{run}", form_line(name, shape)));
            }
        }
    }
    Some(text)
}

/// The project's own tests, when there is a report of them or a file that names
/// them: which suites, by name and never by their commands' text.
fn own_tests(own: &OwnTests) -> Option<String> {
    const TITLE: &str = "**The project's own tests.**";
    let file = code(ot::SUITES_FILE);
    let said = match own {
        OwnTests::NoReport(SuitesFile::Missing) => return None,
        OwnTests::NoReport(there) => {
            return Some(format!(
                "{TITLE} No report of them is here. {}.",
                match there {
                    SuitesFile::Names(names) if !names.is_empty() => {
                        let names: Vec<String> = names.iter().map(|n| code(n)).collect();
                        format!(
                            "The project's {file} names {}: {}",
                            count(names.len() as u64, "suite", "suites"),
                            names.join(", ")
                        )
                    }
                    SuitesFile::Names(_) => format!("The project's {file} names no suite"),
                    _ => format!("The project's {}", status::suites_unreadable()),
                }
            ));
        }
        OwnTests::Report { said, .. } => said,
    };
    if said.iter().all(|s| s.suite.is_none()) {
        let words: Vec<String> = said.iter().map(Said::words).collect();
        return Some(format!(
            "{TITLE} What the tool's record says of them: {}.",
            words.join("; ")
        ));
    }
    let mut text = format!(
        "{TITLE} A suite is a command that the project's {file} gives, or gave, as tests of its \
         own. What the tool's record says of each:\n"
    );
    for s in said {
        let suite = (s.suite.as_ref()).map_or_else(String::new, |n| format!("{}: ", code(n)));
        text.push_str(&format!("\n- {suite}{}", s.words()));
    }
    text.push_str(
        "\n\nA suite passes when, in one call, its command ended with 0 with the C program, ended by \
         itself and not with 0 with a program that only fails, and ended with 0 with the program as \
         it stood then. That is all a pass means: the tool does not read what the tests print and \
         counts no tests, and it runs only the commands in that file. The file was made for the \
         tool and need not name every test the project has. A suite that does not pass with the \
         Rust had passed with the C in the same call; a test that does not end the same way every \
         time can bring that about too."
    );
    if said.iter().any(|s| s.worth == Worth::Elsewhere) {
        text.push_str(&format!(" {WHICH}"));
    }
    Some(text)
}

/// The table of the forms, when the report counts each of them and their
/// counts add up to the whole check's.
fn by_form(name: &str, report: &Report) -> Option<String> {
    let counts: Vec<_> = report
        .shapes
        .iter()
        .map(|s| s.counts)
        .collect::<Option<_>>()?;
    let sum = |of: fn(&crate::inputs_check::WayCounts) -> u64| counts.iter().map(of).sum::<u64>();
    let c = &report.counts;
    let adds_up = sum(|w| w.runs) == c.runs
        && sum(|w| w.identical) == c.identical
        && sum(|w| w.identical_both_error) == c.identical_both_error
        && sum(|w| w.different) == c.different;
    if !adds_up || counts.is_empty() {
        return None;
    }
    let mut text = format!(
        "| Form (`{FILE}` is each file in turn) | Runs | Same result | Of those, the same error \
         |\n|---|---|---|---|"
    );
    for (shape, w) in report.shapes.iter().zip(&counts) {
        text.push_str(&format!(
            "\n| {} | {} | {} | {} |",
            // A bar would end the table's cell.
            form_line(name, shape).replace('|', "\\|"),
            match shape.was_run() {
                true => thousands(w.runs),
                false => format!("not run ({} skipped)", thousands(w.runs)),
            },
            thousands(w.identical),
            thousands(w.identical_both_error)
        ));
    }
    Some(text)
}

/// The watched runs, when there is any whose functions are counted.
fn counted(watched: &Watched) -> Option<&WatchedRuns> {
    match watched {
        Watched::Current(runs) if runs.watched > 0 => Some(runs),
        _ => None,
    }
}

/// No scenario is described: then none runs anything.
fn no_scenario(scenarios: &Scenarios) -> bool {
    scenarios.compared.is_empty()
        && scenarios.not_compared.is_empty()
        && scenarios.unreadable.is_none()
}

/// How much of the C the scenarios ran, and the watched runs on real inputs.
fn functions(reach: &Reach) -> Option<String> {
    const TITLE: &str = "**How much of the C the scenarios run.**";
    let runs = counted(&reach.watched);
    let mut text = match &reach.functions {
        Functions::NotRecorded(why) => {
            format!("{TITLE} Not recorded: {}.", crate::text::safe_line(why))
        }
        Functions::Recorded {
            ran,
            watched,
            unwatched,
            incomplete,
            never_run,
            not_known,
            no_function,
        } => {
            let mut text = format!(
                "{TITLE} Together they ran {} of the {} in the program's C that the tool could \
                 watch. Functions that this build leaves out may be among them: the record does \
                 not tell.",
                thousands(*ran as u64),
                count(*watched as u64, "function", "functions"),
            );
            if *unwatched > 0 {
                text.push_str(&format!(
                    " {} could not be watched, so whether a scenario runs {} is not known.",
                    thousands(*unwatched as u64),
                    if *unwatched == 1 { "it" } else { "them" }
                ));
            }
            // Every piece but the start has a line there.
            let with_functions = reach.test_programs.len() > no_function.len();
            if *incomplete > 0 {
                text.push_str(&format!(
                    " Of {} what ran is not recorded whole, so the first number may be too low, \
                     and which pieces no scenario runs is not recorded.",
                    count(*incomplete as u64, "scenario", "scenarios")
                ));
            } else if never_run.is_empty() && not_known.is_empty() && with_functions {
                text.push_str(
                    " Every piece that has functions in its own files had at least one of them \
                     run.",
                );
            }
            text
        }
    };
    text.push_str(&format!("\n\n{}", watched(reach)));
    if let Functions::Recorded {
        never_run,
        not_known,
        no_function,
        ..
    } = &reach.functions
    {
        if runs.is_none() {
            text.push_str(&not_by_scenarios(reach, never_run, not_known));
        }
        if let Some(runs) = runs {
            text.push_str(&by_neither(reach, runs));
        }
        if !no_function.is_empty() {
            text.push_str(&format!(
                "\n\n{} own files that the tool could watch: {}.",
                count(
                    no_function.len() as u64,
                    "piece has no function in its",
                    "pieces have no function in their"
                ),
                folders(no_function)
            ));
        }
    } else if let Some(runs) = runs {
        text.push_str(&by_watched_alone(reach, runs));
    }
    Some(text)
}

/// "only its own test program checked it", of `n` pieces.
fn only_test_programs(n: usize) -> &'static str {
    match n {
        1 => "As far as the records tell, only its own test program checked it",
        _ => "As far as the records tell, only their own test programs checked them",
    }
}

/// The pieces that no scenario runs, where no watched run tells more.
fn not_by_scenarios(reach: &Reach, never_run: &[String], not_known: &[String]) -> String {
    let mut text = String::new();
    // The map holds what the scenarios ran, and no other run. An older report
    // compared a piece's Rust too, where only another's changed since; one from
    // elsewhere may have.
    let files_ran = matches!(&reach.real_inputs, RealInputs::Current(r, _) if r.counts.runs > 0)
        || reach.real_inputs.may_have_run()
        || reach.start.real_inputs.is_some();
    let also = format!(
        " (whether one of the judge's three samples{}{}{} reaches one is not {})",
        if files_ran {
            " or a run on a real input"
        } else {
            ""
        },
        if speed_on_record(&reach.speed) {
            " or any run of the speed measure"
        } else {
            ""
        },
        if reach.own_tests.may_have_run() {
            " or a run of the project's own tests"
        } else {
            ""
        },
        match reach.watched {
            Watched::Older(_) | Watched::Unreadable(_) => "known",
            _ => "recorded",
        }
    );
    if !never_run.is_empty() {
        text.push_str(&format!(
            "\n\n{} own files that any scenario runs. {}{also}: {}.",
            count(
                never_run.len() as u64,
                "piece has no function in its",
                "pieces have no function in their"
            ),
            only_test_programs(never_run.len()),
            folders(never_run)
        ));
    }
    if !not_known.is_empty() {
        text.push_str(&format!(
            "\n\nNo scenario was seen to run a function in the own files of {}, {}, so a \
             scenario may have run it: {}.",
            pieces(not_known),
            one_not_watched(not_known),
            folders(not_known)
        ));
    }
    text
}

/// A row of a speed measure is on record, the program's or a piece's: it may
/// have run the program, whatever it came to and however old it is.
fn speed_on_record(speed: &Speed) -> bool {
    match speed {
        Speed::Recorded(record) => !(record.rows.is_empty() && record.pieces.is_empty()),
        Speed::NotMeasured => false,
    }
}

/// The runs of which what they ran is in no count: for after what is said of
/// pieces that none of the watched runs reached.
fn other_runs(reach: &Reach, runs: &WatchedRuns) -> String {
    let mut others: Vec<String> = Vec::new();
    match runs.of.runs.saturating_sub(runs.watched) {
        0 => {}
        n => others.push(format!(
            "{} counted by that check",
            count(n, "other run", "other runs")
        )),
    }
    if reach.start.real_inputs.is_some() {
        others.push("the runs on real inputs in the last check of the program's start".into());
    }
    if speed_on_record(&reach.speed) {
        others.push("any run of the speed measure".into());
    }
    if reach.own_tests.may_have_run() {
        others.push("any run of the project's own tests".into());
    }
    let mut others = others.iter();
    let Some(first) = others.next() else {
        return String::new();
    };
    let more: String = others.map(|o| format!(", nor what {o} ran")).collect();
    format!(" (what {first} ran is not known{more})")
}

/// "1 piece".
fn pieces(names: &[String]) -> String {
    count(names.len() as u64, "piece", "pieces")
}

/// "None of the 40 watched runs was seen to run a function in the own files
/// of", for before "1 piece"; with `or_scenario` that no scenario was either.
fn none_was_seen(runs: &WatchedRuns, or_scenario: bool) -> String {
    let n = thousands(runs.watched);
    let none = match (or_scenario, runs.watched) {
        (true, 1) => "Neither a scenario nor the one watched run was".to_string(),
        (true, _) => format!("No scenario and none of the {n} watched runs was"),
        (false, 1) => "The one watched run was not".to_string(),
        (false, _) => format!("None of the {n} watched runs was"),
    };
    format!("{none} seen to run a function in the own files of")
}

/// "and at least one function there could not be watched", of the pieces
/// `names`.
fn one_not_watched(names: &[String]) -> String {
    format!(
        "and {}at least one function there could not be watched",
        match names.len() {
            1 => "",
            _ => "for each of them ",
        }
    )
}

/// Said of the pieces of which none was seen to run a function and some could
/// not be watched.
fn may_have_run(runs: &WatchedRuns, or_scenario: bool) -> String {
    format!(
        "\n\n{} {}, {}, so {} may have run it: {}.",
        none_was_seen(runs, or_scenario),
        pieces(&runs.not_known),
        one_not_watched(&runs.not_known),
        match (or_scenario, runs.watched) {
            (false, 1) => "that run",
            _ => "one of these",
        },
        folders(&runs.not_known)
    )
}

/// The pieces that no scenario runs, by whether a watched run does.
fn by_neither(reach: &Reach, runs: &WatchedRuns) -> String {
    let mut text = String::new();
    if !runs.reached.is_empty() {
        text.push_str(&format!(
            "\n\nNo scenario was seen to run a function in the own files of {}, and {}{} did: {}.",
            pieces(&runs.reached),
            match runs.reached.len() {
                1 => "",
                _ => "for each of them ",
            },
            match runs.watched {
                1 => "the one watched run".to_string(),
                n => format!("at least one of the {} watched runs", thousands(n)),
            },
            folders(&runs.reached)
        ));
    }
    if !runs.not_reached.is_empty() {
        text.push_str(&format!(
            "\n\n{} {}: {}. {}{}.",
            none_was_seen(runs, true),
            pieces(&runs.not_reached),
            folders(&runs.not_reached),
            only_test_programs(runs.not_reached.len()),
            other_runs(reach, runs)
        ));
    }
    if !runs.not_known.is_empty() {
        text.push_str(&may_have_run(runs, true));
    }
    text
}

/// The pieces that no watched run reaches, where the features map tells
/// nothing.
fn by_watched_alone(reach: &Reach, runs: &WatchedRuns) -> String {
    let mut text = String::new();
    if !runs.not_reached.is_empty() {
        text.push_str(&format!(
            "\n\n{} {}: {}. {}{}.",
            none_was_seen(runs, false),
            pieces(&runs.not_reached),
            folders(&runs.not_reached),
            if no_scenario(&reach.scenarios) {
                only_test_programs(runs.not_reached.len())
            } else {
                "Whether a scenario runs one is not recorded"
            },
            other_runs(reach, runs)
        ));
    }
    if !runs.not_known.is_empty() {
        text.push_str(&may_have_run(runs, false));
    }
    text
}

/// The runs chosen to be watched that do not count, each reason with its
/// count.
fn not_counted_words(runs: &WatchedRuns) -> String {
    let reasons: Vec<String> = (runs.not_counted.iter())
        .map(|(why, n)| format!("{} because {why}", thousands(*n)))
        .collect();
    reasons.join("; ")
}

/// How many of the `ran` functions no scenario ran, for right after their
/// number; nothing where that is not recorded.
fn by_no_scenario(ran: usize, beside: &BesideScenarios) -> String {
    if let (Some(none), more @ 1..) = (beside.by_none, beside.not_known) {
        let (none, of) = match none {
            0 => (String::new(), "of these"),
            n => (
                format!(", {} of which no scenario ran", thousands(n as u64)),
                "more",
            ),
        };
        return format!(
            "{none} (of {} {of} it is not known whether a scenario runs {}: the features map \
             could not watch {})",
            thousands(more as u64),
            if more == 1 { "it" } else { "them" },
            if more == 1 { "it" } else { "them" },
        );
    }
    match (ran, beside.by_none) {
        (0, _) | (_, None) => String::new(),
        (1, Some(0)) => ", which a scenario ran too".to_string(),
        (_, Some(0)) => ", each of which a scenario ran too".to_string(),
        (1, Some(_)) => ", which no scenario ran".to_string(),
        (_, Some(n)) => format!(", {} of which no scenario ran", thousands(n as u64)),
    }
}

/// What the runs on real inputs ran of the C: the record of the watched ones.
fn watched(reach: &Reach) -> String {
    let again = format!("{}, in the project's folder,", code(&reach.watch_command));
    let runs = match &reach.watched {
        Watched::NotRecorded => {
            return format!(
                "Which of the C's functions run on real inputs is not recorded: {again} records it."
            )
        }
        Watched::Unreadable(file) => {
            return format!(
                "There is a record of which of the C's functions ran on real inputs, and it could \
                 not be read ({}). Nothing of it is counted here; {again} makes it again.",
                code(file)
            )
        }
        Watched::Older(old) => {
            return format!(
                "Runs on real inputs were watched on {} UTC, to see which of the C's \
                 functions they run, and {}: that record no longer holds, and nothing \
                 of it is counted here. It held {}; {again} makes it again.",
                crate::text::safe_line(&old.when),
                (old.why).words(|changed| format!("since then {changed}")),
                match old.watched {
                    0 => "no run that counts as watched".to_string(),
                    n => format!(
                        "{} seen to run {}",
                        count(n, "watched run, which was", "watched runs, which were"),
                        count(old.functions as u64, "function", "functions"),
                    ),
                },
            )
        }
        Watched::CouldNot(no) => {
            let mut text = format!(
                "Which of the C's functions run on real inputs is not recorded: when {} tried to \
                 watch such runs, on {} UTC, it could not: {}.",
                code(&reach.watch_command),
                crate::text::safe_line(&no.when),
                crate::text::safe_line(&no.why).trim_end_matches('.')
            );
            if !no.changed.is_empty() {
                text.push_str(&format!(" Since then {}.", no.changed));
            }
            return text;
        }
        Watched::Current(runs) => runs,
    };
    let check = format!(
        // Counted, not made: a form whose file is missing has its runs in the
        // number too, all of them skipped.
        "that {} counted on {} UTC",
        code(&reach.watch_command),
        crate::text::safe_line(&runs.when)
    );
    let not: u64 = runs.not_counted.iter().map(|(_, n)| n).sum();
    let chosen = runs.watched + not;
    if runs.watched == 0 {
        return format!(
            "Which of the C's functions run on real inputs is not known: of the {} {check}, {} \
             chosen to be watched, and none counts ({}).",
            count(runs.of.runs, "run", "runs"),
            count(chosen, "was", "were"),
            not_counted_words(runs)
        );
    }
    let samples = Sample::ALL.len() as u64;
    let files = format!(
        "{} of its {}{}",
        thousands(runs.files),
        count(runs.of.files, "file", "files"),
        match runs.files {
            n if n > samples => ", the judge's three samples among them",
            n if n == samples => ", which are the judge's three samples",
            _ => ", all of them the judge's own samples",
        }
    );
    let mut text = format!(
        "Runs on real inputs were watched too, on a copy of the C that notes each function that \
         runs. Of the {} {check}, {} chosen for it, on {files}.",
        count(runs.of.runs, "run", "runs"),
        count(chosen, "was", "were"),
    );
    let they = if not == 0 {
        match chosen {
            1 => "It was".to_string(),
            _ => "They were".to_string(),
        }
    } else {
        text.push_str(&format!(
            " {} as watched, and {} not ({}).",
            count(runs.watched, "of them counts", "of them count"),
            count(not, "does", "do"),
            not_counted_words(runs)
        ));
        match runs.watched {
            1 => "The one that counts was".to_string(),
            n => format!("The {} that count were", thousands(n)),
        }
    };
    match &runs.beside {
        // The map gives no total then: this record's own lists do.
        None => {
            let of = thousands(runs.could_be_watched as u64);
            text.push_str(&format!(
                " {they} seen to run {} of the {} in the program's C that the tool could watch \
                 (functions that this build leaves out may be among the {of}: the record does not \
                 tell).",
                thousands(runs.ran as u64),
                count(runs.could_be_watched as u64, "function", "functions")
            ));
            if !no_scenario(&reach.scenarios) {
                text.push_str(" Which of these functions a scenario runs too is not recorded.");
            }
            if runs.unwatched > 0 {
                text.push_str(&format!(
                    " {} could not be watched.",
                    count(runs.unwatched as u64, "function", "functions")
                ));
            }
        }
        Some(beside) => {
            text.push_str(&format!(
                " {they} seen to run {}{}. The scenarios and these runs together were seen to \
                 run {}.",
                count(runs.ran as u64, "function", "functions"),
                by_no_scenario(runs.ran, beside),
                count(beside.either as u64, "function", "functions")
            ));
        }
    }
    if runs.unknown > 0 {
        text.push_str(&format!(
            " The record names {} that the program's C does not have, not counted here.",
            count(runs.unknown as u64, "function", "functions")
        ));
    }
    // Both paragraphs are always there, whatever they hold.
    text.push_str(
        " Watching tells what the C runs, and compares nothing: what was compared on real inputs \
         is told under \"The real inputs\" above and under \"The program's start\" below.",
    );
    text
}

/// `text` as it stands within a line.
fn first_letter_small(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_ascii_lowercase());
    first.into_iter().chain(chars).collect()
}

/// How many names [`watched_lines`] gives.
const NAMES_ON_A_LINE: usize = 5;

/// The screen's line where nothing could be watched, and `why`.
pub fn could_not_be_watched(why: &str) -> String {
    format!(
        "which of the C's functions these runs run could not be watched: {}",
        crate::text::safe_line(why)
    )
}

/// What the check on real inputs says on the screen of the runs it watched:
/// the README's numbers, for the pieces in Rust so far.
pub fn watched_lines(functions: &Functions, watched: &Watched) -> Vec<String> {
    let runs = match watched {
        Watched::Current(runs) => runs,
        Watched::CouldNot(no) => return vec![could_not_be_watched(&no.why)],
        Watched::Unreadable(file) => {
            return vec![format!(
                "the record of which of the C's functions these runs run could not be read ({file})"
            )]
        }
        Watched::Older(old) => {
            return vec![format!(
                "the record of which of the C's functions these runs run no longer holds: {}",
                old.why.words(str::to_string)
            )]
        }
        Watched::NotRecorded => return Vec::new(),
    };
    let not: u64 = runs.not_counted.iter().map(|(_, n)| n).sum();
    if runs.watched == 0 {
        return vec![format!(
            "of the {}, {} chosen to be watched, and none counts ({})",
            count(runs.of.runs, "run", "runs"),
            count(not, "was", "were"),
            not_counted_words(runs)
        )];
    }
    let not_counted = match not {
        0 => String::new(),
        n => format!(
            "; {} not count as watched ({})",
            count(n, "more was chosen and does", "more were chosen and do"),
            not_counted_words(runs)
        ),
    };
    let mut first = format!(
        "watched {} of the {}: {} seen to run {} of the C",
        thousands(runs.watched),
        count(runs.of.runs, "run", "runs"),
        if runs.watched == 1 {
            "it was"
        } else {
            "they were"
        },
        count(runs.ran as u64, "function", "functions")
    );
    first.push_str(&match (&runs.beside, functions) {
        (Some(beside), _) => format!(
            "{}; the scenarios and these runs together were seen to run {}",
            by_no_scenario(runs.ran, beside),
            count(beside.either as u64, "function", "functions")
        ),
        (None, Functions::NotRecorded(why)) => format!(
            " (what the scenarios run is not recorded: {})",
            crate::text::safe_line(why)
        ),
        (None, _) => String::new(),
    });
    first.push_str(&not_counted);
    let mut lines = vec![first];
    if !runs.not_reached.is_empty() {
        let names = &runs.not_reached;
        let mut shown: Vec<String> = (names.iter())
            .take(NAMES_ON_A_LINE)
            .map(|n| crate::text::safe_line(n))
            .collect();
        if let Some(more) = names.len().checked_sub(NAMES_ON_A_LINE).filter(|n| *n > 0) {
            shown.push(format!("and {} more", thousands(more as u64)));
        }
        let none = none_was_seen(runs, runs.beside.is_some());
        lines.push(format!(
            "{} {} in Rust: {}",
            first_letter_small(&none),
            pieces(names),
            shown.join(", ")
        ));
    }
    lines
}

/// The forms known to have been run on real inputs when the program's start
/// was last checked.
fn start_forms(start: &Start) -> &[Shape] {
    match (&start.real_inputs, &start.forms) {
        (Some(_), Some(forms)) => forms,
        _ => &[],
    }
}

/// The program's start.
fn start(start: &Start) -> Option<String> {
    let mut text = String::from("**The program's start.** ");
    text.push_str(if start.test_program {
        "It has a test program of its own, as the other pieces have, beside the runs above."
    } else {
        "It has no test program of its own: only runs of the whole program checked it."
    });
    if let Some(said) = &start.real_inputs {
        text.push_str(&format!(
            " When it was last checked, the whole program was run on real inputs too, the \
             judge's three samples among them: {}.",
            crate::text::safe_line(&not_every_one(said)).trim_end_matches('.')
        ));
    }
    Some(text)
}

/// A stored summary line as the README repeats it. An earlier version of the
/// tool wrote "agree on every one" also when runs were skipped, as the bracket
/// after it says; the stored line stays as it is.
fn not_every_one(said: &str) -> String {
    const EVERY: &str = "agree on every one (";
    match said.split_once(EVERY) {
        Some((before, bracket))
            if (bracket.split(')').next()).is_some_and(|b| b.contains("skipped")) =>
        {
            format!("{before}agree on every one that could be compared ({bracket}")
        }
        _ => said.to_string(),
    }
}

/// The rule by which a test program was taken, of the measures `all`.
fn rule(all: &[(&String, &Caught)]) -> String {
    let few = crate::driver::RATIO_RULE_MIN_COMPILED;
    let per_100 = |permille: u32| {
        if permille.is_multiple_of(10) {
            format!("{} of 100", permille / 10)
        } else {
            format!("{permille} of 1,000")
        }
    };
    let low = all.iter().map(|(_, c)| c.permille).min().unwrap_or(0);
    let high = all.iter().map(|(_, c)| c.permille).max().unwrap_or(0);
    let asked = if low == high {
        per_100(low)
    } else {
        format!(
            "{} (the share asked changed between pieces; the highest was {})",
            per_100(low),
            per_100(high)
        )
    };
    format!(
        "A test program was taken when it caught at least {asked} of the mistakes that counted, \
         or all but one where fewer than {few} counted, and at least one in each function that \
         other files call and in which two or more counted."
    )
}

/// The strength of the pieces' test programs.
fn test_programs(all: &[(String, Strength)]) -> Option<String> {
    let mut text = String::from(
        "**The pieces' test programs.** To see whether a test program notices a mistake, the \
         tool plants mistakes in the piece's C and counts those it catches.",
    );
    let measured: Vec<(&String, &Caught)> = all
        .iter()
        .filter_map(|(folder, s)| match s {
            Strength::Measured(c) => Some((folder, c)),
            _ => None,
        })
        .collect();
    if measured.is_empty() {
        text.push_str(" No record of that counts for any piece of this program.");
    } else {
        let sum = |of: fn(&Caught) -> u32| -> u64 {
            measured.iter().map(|(_, c)| u64::from(of(c))).sum::<u64>()
        };
        text.push_str(&format!(
            " {} Over the {} measured, {} of the {} mistakes that counted were caught ({} were \
             tried, of {} in the C where one could be planted).",
            rule(&measured),
            count(measured.len() as u64, "piece", "pieces"),
            thousands(sum(|c| c.caught)),
            thousands(sum(|c| c.counted)),
            thousands(sum(|c| c.tried)),
            count(sum(|c| c.places), "place", "places"),
        ));
        match sum(|c| c.ruled_out) {
            0 => {}
            1 => text.push_str(
                " 1 more was missed and does not count: a person ruled that no test can see it.",
            ),
            n => text.push_str(&format!(
                " {} more were missed and do not count: a person ruled that no test can see them.",
                thousands(n)
            )),
        }
        let mut apart: Vec<String> = Vec::new();
        if sum(|c| c.extra) > 0 {
            apart.push(format!(
                "{} made after the rest, in single functions",
                count(sum(|c| c.extra), "more try", "more tries")
            ));
        }
        if sum(|c| c.headers_left_out) > 0 {
            apart.push(format!(
                "the code in {}, where the tool could plant no mistake",
                count(sum(|c| c.headers_left_out), "header", "headers")
            ));
        }
        if !apart.is_empty() {
            text.push_str(&format!(" Not in these numbers: {}.", apart.join("; ")));
        }
        // The smallest share caught first; the sort keeps the plan's order.
        let mut weakest: Vec<&(&String, &Caught)> = measured
            .iter()
            .filter(|(_, c)| c.caught < c.counted)
            .collect();
        weakest.sort_by(|(_, a), (_, b)| {
            let share = |x: &Caught, y: &Caught| u64::from(x.caught) * u64::from(y.counted);
            share(a, b).cmp(&share(b, a))
        });
        let weakest: Vec<String> = weakest
            .iter()
            .take(3)
            .map(|(folder, c)| format!("{} ({} of {})", code(folder), c.caught, c.counted))
            .collect();
        text.push_str(&match weakest.as_slice() {
            [] => " No test program missed one that counted.".to_string(),
            [one] => format!(" Only one missed any: {one}."),
            many => format!(" The weakest: {}.", many.join(", ")),
        });
    }
    let of = |wanted: Strength| -> Vec<&String> {
        all.iter()
            .filter(|(_, s)| *s == wanted)
            .map(|(folder, _)| folder)
            .collect()
    };
    for (names, said) in [
        (
            of(Strength::NotKnown),
            "No measure that counts today, so how strong the test program is is not known",
        ),
        (
            of(Strength::ByHand),
            "Written by a person and never measured",
        ),
        (
            of(Strength::NothingToPlant),
            "No place in the C to plant a mistake",
        ),
    ] {
        if !names.is_empty() {
            text.push_str(&format!(" {said}: {}.", folders(names)));
        }
    }
    Some(text)
}

/// The uses of `unsafe`.
fn unsafe_rust(u: &UnsafeUses) -> Option<String> {
    let mut text = String::from(
        "**`unsafe` Rust.** How often the word stands in the code of this folder, comments and \
         texts not counted:\n",
    );
    let files = |n: usize| count(n as u64, "file", "files");
    let mut line = |what: String, said: String| text.push_str(&format!("\n- {what}: {said}"));
    if u.logic.files > 0 {
        line(
            format!("what the pieces do (`logic.rs`, {})", files(u.logic.files)),
            match u.logic.uses {
                0 => "none; the tool takes no answer that has it there".to_string(),
                n => thousands(n as u64),
            },
        );
    }
    if u.joins.files > 0 {
        line(
            format!(
                "what joins a piece to the others (`ffi.rs`, {})",
                files(u.joins.files)
            ),
            thousands(u.joins.uses as u64),
        );
    }
    if u.tool.files > 0 {
        line(
            format!("what the tool writes itself ({})", files(u.tool.files)),
            thousands(u.tool.uses as u64),
        );
    }
    if u.other.files > 0 {
        line(
            format!("other Rust files ({})", files(u.other.files)),
            thousands(u.other.uses as u64),
        );
    }
    Some(text)
}

/// What a row is of: `what` ("the program as it stands") or not.
fn of_today(not: &Option<NotCounted>, what: &str) -> String {
    match not {
        None => format!("this is {what}"),
        Some(NotCounted::AsC(n)) => format!(
            "{} measured as C, the program's start not counted",
            count(*n as u64, "piece was", "pieces were")
        ),
        Some(NotCounted::Older(changed)) => format!(
            "this is older than what stands today: {}",
            crate::text::safe_line(&changed.join(", "))
        ),
        Some(NotCounted::NotKnown) => {
            format!(
                "whether this is {} could not be worked out",
                what.split(',').next().unwrap_or(what)
            )
        }
    }
}

/// The rows of one kind together, in the order the README tells them.
fn by_kind<'a, T>(
    rows: &'a [T],
    measure: impl Fn(&'a T) -> &'a Measure,
) -> BTreeMap<(&'a Came, &'a Option<NotCounted>), Vec<&'a T>> {
    let mut kinds: BTreeMap<_, Vec<&T>> = BTreeMap::new();
    for row in rows {
        let m = measure(row);
        kinds
            .entry((&m.came, &m.not_counted))
            .or_default()
            .push(row);
    }
    kinds
}

/// The later tries kept beside `rows`, by why they came to no measure: "on 1
/// workload, the program did not link", counted as `on` says.
fn later_tries<'a>(
    rows: impl Iterator<Item = &'a Measure>,
    on: impl Fn(usize) -> String,
) -> Option<String> {
    let mut why: BTreeMap<&String, usize> = BTreeMap::new();
    for row in rows {
        if let Some(words) = &row.later_try {
            *why.entry(words).or_default() += 1;
        }
    }
    let said: Vec<String> = (why.into_iter())
        .map(|(why, n)| format!("{}, {}", on(n), crate::text::safe_line(why)))
        .collect();
    (!said.is_empty()).then(|| said.join("; "))
}

/// Said of a file of the record that cannot be used.
fn not_usable(files: &[String]) -> String {
    format!(
        "There is a record of it, and what it says is not known: {} could not be used.",
        folders(files)
    )
}

/// The speed: every row of every file of the record is in one of the numbers
/// said, the program's here and the pieces' in a paragraph of their own.
fn speed(speed: &Speed) -> Option<String> {
    let record = match speed {
        Speed::NotMeasured => return Some("**Speed.** Not measured.".to_string()),
        Speed::Recorded(record) => record,
    };
    let of_pieces = !(record.pieces.is_empty() && record.pieces_unusable.is_empty());
    let on = |n: usize| format!("on {}", count(n as u64, "workload", "workloads"));
    let named = |rows: &[&Measure]| {
        let names: Vec<String> = rows.iter().map(|r| code(&r.workload)).collect();
        format!("{} ({})", on(rows.len()), names.join(", "))
    };
    let mut kinds = by_kind(&record.rows, |row| row);
    let mut said: Vec<String> = Vec::new();
    let counted = kinds.remove(&(&Came::Figure, &None)).map_or(0, |r| r.len());
    let shown = format!("{}, in the project's folder,", code(&record.command));
    if let Some(file) = &record.unusable {
        said.push(not_usable(std::slice::from_ref(file)));
    } else if record.rows.is_empty() {
        let mut words = "The program as it stands was not measured beside the C".to_string();
        if record.c_alone > 0 {
            words.push_str(&format!(
                ": {}, the record holds a row of the C alone",
                on(record.c_alone)
            ));
        }
        said.push(format!("{words}."));
    }
    if counted > 0 {
        said.push(format!(
            "Measured beside the C {}, every piece in Rust and the program's start still in C. \
             {shown} gives the figures.",
            on(counted)
        ));
    }
    let (mut figures, mut different, mut none) = (Vec::new(), Vec::new(), Vec::new());
    for ((came, not), rows) in &kinds {
        let of = of_today(not, "the program as it stands, its start still in C");
        let n = on(rows.len());
        match came {
            Came::Figure => figures.push(match not {
                Some(NotCounted::Older(changed)) => format!(
                    "{n}, it is older than what stands today ({})",
                    crate::text::safe_line(&changed.join(", "))
                ),
                Some(NotCounted::NotKnown) => {
                    format!("{n}, whether it still holds could not be worked out")
                }
                _ => format!("{n}, {of}"),
            }),
            Came::Different(how) => different.push(format!(
                "{}, {} ({of})",
                named(rows),
                crate::text::safe_line(how)
            )),
            Came::NoFigure(_, why) => {
                none.push(format!("{n}, {} ({of})", crate::text::safe_line(why)))
            }
        }
    }
    if !figures.is_empty() {
        said.push(format!(
            "{}, and the measure does not count for the program as it stands: {}.",
            if counted > 0 {
                "It was measured on others too"
            } else {
                "It was measured beside the C"
            },
            figures.join("; ")
        ));
    }
    if !different.is_empty() {
        said.push(format!(
            "The speed measure, in runs of its own, found a difference: {}.",
            different.join("; ")
        ));
    }
    if !none.is_empty() {
        said.push(format!(
            "The speed measure came to no figure: {}.",
            none.join("; ")
        ));
    }
    let before: Vec<&Measure> = record.rows.iter().filter(|r| r.found_before).collect();
    if !before.is_empty() {
        said.push(format!(
            "An earlier speed measure found, {}, that {BEHAVED_DIFFERENTLY}. {NOT_CLEARED}",
            named(&before)
        ));
    }
    if let Some(tries) = later_tries(record.rows.iter(), on) {
        said.push(format!(
            "Of the workloads above, a later try came to no measure: {tries}."
        ));
    }
    if !record.rows.is_empty() && record.c_alone > 0 {
        said.push(format!(
            "{}, the record holds a row of the C alone and none of the program as it stands.",
            on(record.c_alone).replacen("on ", "On ", 1)
        ));
    }
    if !record.rows.is_empty() {
        said.extend(workloads_file(record));
    }
    // The pieces' own paragraph names the command for theirs.
    if counted == 0 && !(record.rows.is_empty() && record.c_alone == 0) {
        said.push(format!("{shown} shows the record."));
    }
    let mut text = format!("**Speed.** {}", said.join(" "));
    if of_pieces {
        text.push_str(" The next paragraph is on the speed of single pieces.\n\n");
        text.push_str(&speed_of_pieces(record));
    }
    Some(text)
}

/// Said of an earlier difference that the record keeps beside a row.
const NOT_CLEARED: &str = "The record keeps that as not cleared by a later one, and does not tell \
                           which Rust it was.";

/// Said when the file that lists the workloads cannot be gone by.
fn workloads_file(record: &Measures) -> Option<String> {
    (record.workloads_file.as_ref()).map(|(file, what)| {
        format!(
            "The file that lists the workloads, {}, could not be {what}.",
            code(file)
        )
    })
}

/// The speed of single pieces: a list of which each row of the pieces' files
/// is in one line, and then what is kept beside a row.
fn speed_of_pieces(record: &Measures) -> String {
    let mut text = String::from("**The speed of single pieces.** ");
    let rows = &record.pieces;
    let on = |row: &(String, Measure)| {
        format!("{} on the workload {}", code(&row.0), code(&row.1.workload))
    };
    let named = |rows: &[&(String, Measure)]| {
        let named: Vec<String> = rows.iter().map(|row| on(row)).collect();
        named.join(", ")
    };
    let mut after: Vec<String> = Vec::new();
    if rows.is_empty() {
        after.push(not_usable(&record.pieces_unusable));
    } else {
        text.push_str(&format!(
            "One piece was in Rust each time, and the rest of the program in C: that is not the \
             program as it stands. The record holds {}of one piece on one workload:\n\n",
            match rows.len() as u64 {
                1 => "1 such measure, ".to_string(),
                n => format!("{} such measures, each ", thousands(n)),
            }
        ));
        for ((came, not), rows) in by_kind(rows, |row| &row.1) {
            let n = thousands(rows.len() as u64);
            let of = of_today(not, "the piece as it stands");
            let pieces: BTreeSet<&String> = rows.iter().map(|(piece, _)| piece).collect();
            let pieces = count(pieces.len() as u64, "piece", "pieces");
            text.push_str(&match came {
                Came::Figure => format!("- {n}, of {pieces}, came to a figure ({of})\n"),
                Came::Different(how) => format!(
                    "- {n} found a difference ({}): {} ({of})\n",
                    named(&rows),
                    crate::text::safe_line(how)
                ),
                Came::NoFigure(_, why) => format!(
                    "- {n}, of {pieces}, came to no figure: {} ({of})\n",
                    crate::text::safe_line(why)
                ),
            });
        }
        text.push('\n');
        if !record.pieces_unusable.is_empty() {
            after.push(format!(
                "There is more of the record, and what it says is not known: {} could not be used.",
                folders(&record.pieces_unusable)
            ));
        }
    }
    let before: Vec<&(String, Measure)> = rows.iter().filter(|r| r.1.found_before).collect();
    if !before.is_empty() {
        after.push(format!(
            "An earlier speed measure found, with {}, that {BEHAVED_DIFFERENTLY}. {NOT_CLEARED}",
            named(&before)
        ));
    }
    let tries = later_tries(rows.iter().map(|r| &r.1), |n| {
        format!("for {}", thousands(n as u64))
    });
    if let Some(tries) = tries {
        after.push(format!(
            "Of the measures above, a later try came to no measure: {tries}."
        ));
    }
    if record.rows.is_empty() {
        after.extend(workloads_file(record));
    }
    if !rows.is_empty() {
        after.push(format!(
            "{}, in the project's folder, shows them.",
            code(&record.command)
        ));
    }
    text.push_str(&after.join(" "));
    text
}

/// What was seen of the Rust in use to change from run to run, when anything
/// was.
fn varied(varied: &Varied) -> Option<String> {
    if varied.seen.is_empty() && varied.unreadable.is_empty() {
        return None;
    }
    let mut text = String::from("**Results that changed from run to run.**");
    if !varied.seen.is_empty() {
        text.push_str(
            " This Rust passed the check that counts for it today. Another check of the same Rust, with the C, the \
             test program, the compilers and the other pieces of that day, saw this:\n",
        );
        for (piece, seen) in &varied.seen {
            text.push_str(&format!(
                "\n- {}, on {} UTC: {}{}",
                code(piece),
                crate::text::safe_line(&seen.on),
                code(&seen.said),
                match seen.weight {
                    Weight::Counts => String::new(),
                    Weight::CutOffOnce => {
                        " (seen once, and a busy computer does that too: it says nothing certain)"
                            .to_string()
                    }
                    Weight::CutOffWithLessTime {
                        how: Some(CutOff::ByTheClock),
                        then,
                        today,
                    } => format!(
                        " (only cut off, under a shorter limit than today's: a run was given \
                         {then} s then, and is given {today} s today; it says nothing certain)"
                    ),
                    Weight::CutOffWithLessTime { how, then, today } => format!(
                        " ({}, which a busy computer does too; a run was given {then} s then, and \
                         is given {today} s today, and with more time the tool does not count it)",
                        match how {
                            Some(CutOff::NotStarted) => "a run could not be started",
                            _ => "a run could not be brought to its end",
                        }
                    ),
                }
            ));
        }
        if !varied.unreadable.is_empty() {
            text.push_str("\n\n");
        }
    } else {
        text.push(' ');
    }
    if !varied.unreadable.is_empty() {
        text.push_str(&format!(
            "{} an earlier check may have seen is not known: {} could not be read.",
            if varied.seen.is_empty() {
                "What"
            } else {
                "What else"
            },
            folders(&varied.unreadable)
        ));
    }
    Some(text)
}

/// A difference from the C that stands in a record the tool keeps, whatever
/// Rust it was found in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The check on many real inputs, of the Rust as it stands or of an earlier
    /// one: in how many of its runs the results were different.
    RealInputs {
        /// The runs whose results were different.
        different: u64,
    },
    /// The project's own tests: how many suites passed with the C and not with
    /// the Rust.
    OwnTests {
        /// The suites.
        suites: usize,
        /// Those of them of which something the tool can see is different now.
        older: usize,
    },
    /// The speed measure: on how many workloads.
    Speed {
        /// The workloads, of the program and of single pieces, each once.
        workloads: usize,
        /// Only measures of single pieces hold it.
        only_pieces: bool,
        /// Only earlier measures found it: it is kept beside later rows.
        only_earlier: bool,
    },
    /// Checks that saw the Rust in use do otherwise on some of its runs: of
    /// how many pieces.
    Varied {
        /// The pieces, the program's start among them.
        pieces: usize,
    },
}

/// Every difference from the C on record. The one place that decides it: the
/// README's last word and the line `harness export` ends with both read this
/// and nothing else.
pub fn differences(reach: &Reach) -> Vec<Found> {
    let mut found = Vec::new();
    let real = match &reach.real_inputs {
        RealInputs::Current(report, _) => Some(&report.counts),
        RealInputs::OutOfDate(old) => Some(&old.counts),
        RealInputs::NotRun | RealInputs::Unreadable(_) | RealInputs::Elsewhere(..) => None,
    };
    if let Some(counts) = real.filter(|counts| counts.different > 0) {
        found.push(Found::RealInputs {
            different: counts.different,
        });
    }
    found.extend(own_tests_differ(&reach.own_tests));
    if let Speed::Recorded(record) = &reach.speed {
        let rows = || {
            let pieces = record.pieces.iter().map(|(_, row)| (row, true));
            (record.rows.iter().map(|row| (row, false)))
                .chain(pieces)
                .filter(|(row, _)| row.differs())
        };
        let workloads: BTreeSet<&String> = rows().map(|(row, _)| &row.workload).collect();
        if !workloads.is_empty() {
            found.push(Found::Speed {
                workloads: workloads.len(),
                only_pieces: rows().all(|(_, piece)| piece),
                only_earlier: rows().all(|(row, _)| !matches!(row.came, Came::Different(_))),
            });
        }
    }
    let varied = reach
        .varied
        .seen
        .iter()
        .filter(|(_, s)| s.weight == Weight::Counts);
    let pieces: BTreeSet<&String> = varied.map(|(piece, _)| piece).collect();
    if !pieces.is_empty() {
        found.push(Found::Varied {
            pieces: pieces.len(),
        });
    }
    found
}

/// The difference the project's own tests found, of [`differences`].
fn own_tests_differ(own: &OwnTests) -> Option<Found> {
    let OwnTests::Report { said, .. } = own else {
        return None;
    };
    let of = |which: fn(Worth) -> bool| said.iter().filter(|s| which(s.worth)).count();
    let suites = of(|worth| matches!(worth, Worth::Finding { .. }));
    (suites > 0).then(|| Found::OwnTests {
        suites,
        older: of(|worth| worth == Worth::Finding { older: true }),
    })
}

/// What the line `harness export` ends with ([`one_line`]) says of the project's
/// own tests: what they found; `None` when that is nothing. `harness run` says it
/// too, before the program is written.
pub fn own_tests_found(own: &OwnTests) -> Option<String> {
    on_the_line(&own_tests_differ(own)?)
}

/// The README's last word on [`differences`], when there is one on record. The
/// project's own tests have a sentence of their own: a command that did not end
/// with 0 is no output that was compared.
pub fn found_words(reach: &Reach) -> Option<&'static str> {
    let found = differences(reach);
    let own = |f: &Found| matches!(f, Found::OwnTests { .. });
    match (found.iter().any(|f| !own(f)), found.iter().any(own)) {
        (false, false) => None,
        (true, false) => Some(
            "At least one check found it behaving differently from the C, in the Rust that is here \
             or in an earlier one: that section tells of it.",
        ),
        (false, true) => Some(
            "At least one suite of the project's own tests passed with the C and did not pass with \
             the Rust that is here or an earlier one, which a test that does not end the same way \
             every time can bring about too: that section tells of it.",
        ),
        (true, true) => Some(
            "At least one check found it behaving differently from the C, in the Rust that is here \
             or in an earlier one. And at least one suite of the project's own tests passed with \
             the C and did not pass with the Rust that is here or an earlier one, which a test that \
             does not end the same way every time can bring about too. That section tells of both.",
        ),
    }
}

/// Who wrote the Rust.
fn writers(all: &[(String, Writer)]) -> Option<String> {
    let total = all.len();
    let mut models: Vec<(&str, Asked, usize)> = Vec::new();
    for (_, w) in all {
        if let Writer::Model { name, asked } = w {
            match models.iter_mut().find(|(n, a, _)| n == name && a == asked) {
                Some((_, _, n)) => *n += 1,
                None => models.push((name, *asked, 1)),
            }
        }
    }
    let mut text = format!(
        "**Who wrote the Rust.** As the accepted answers are recorded, of the {} (the program's \
         start is one):\n",
        count(total as u64, "piece", "pieces")
    );
    for (name, asked, n) in &models {
        text.push_str(&format!(
            "\n- {}: {}. {}",
            code(name),
            thousands(*n as u64),
            match asked {
                Asked::Called => "The tool called it.",
                Asked::HandedOver => {
                    "Its answers were handed to the tool as files, so the name is the one given \
                     with them: the tool did not call the model."
                }
                Asked::WrittenBeforehand => {
                    "What it gave was written beforehand for the demonstration: no model was \
                     asked."
                }
                Asked::Replayed => {
                    "An answer kept from an earlier run was used again: how it was first asked is \
                     not recorded."
                }
                Asked::NotRecorded => "How it was asked is not recorded.",
            }
        ));
    }
    let of = |wanted: Writer| -> Vec<&String> {
        all.iter()
            .filter(|(_, w)| *w == wanted)
            .map(|(folder, _)| folder)
            .collect()
    };
    for (names, said) in [
        (of(Writer::ByHand), "written or changed by a person"),
        (of(Writer::NotRecorded), "not recorded"),
    ] {
        if !names.is_empty() {
            text.push_str(&format!(
                "\n- {said}: {} ({})",
                thousands(names.len() as u64),
                folders(names)
            ));
        }
    }
    Some(text)
}

/// The environment, when a piece may read it.
fn environment(reach: &Reach) -> Option<String> {
    if reach.reads_environment.is_empty() {
        return None;
    }
    let scenarios = &reach.scenarios;
    let set: BTreeSet<&String> = (scenarios.compared.iter().map(|s| &s.env))
        .chain(forms(&reach.real_inputs).iter().map(|f| &f.env))
        .chain(start_forms(&reach.start).iter().map(|f| &f.env))
        .flat_map(BTreeMap::keys)
        .collect();
    let only_described = (scenarios.not_compared.iter())
        .flat_map(|(s, _)| s.env.keys())
        .any(|v| !set.contains(v));
    let said = if set.is_empty() {
        "set no variable of the program's own".to_string()
    } else {
        format!("set {} and no other variable of the program's own", {
            let set: Vec<String> = set.into_iter().map(|v| code(v)).collect();
            set.join(", ")
        })
    };
    Some(format!(
        "**The environment.** Allowed to read environment variables: {}. The runs listed here{} \
         {said} (a run is given only `PATH` and `TMPDIR` beside).{}",
        folders(&reach.reads_environment),
        if only_described {
            ", the scenarios that were not compared left aside,"
        } else {
            ""
        },
        if reach.start.real_inputs.is_some() && reach.start.forms.is_none() {
            " That does not cover the runs on real inputs of the last check of the program's \
             start: which variables they set is not known."
        } else {
            ""
        }
    ))
}

/// A difference on record as its own part of [`one_line`]; `None` when the
/// part on the real inputs says it already.
fn on_the_line(found: &Found) -> Option<String> {
    Some(match found {
        Found::RealInputs { .. } => return None,
        Found::OwnTests { suites, older } => format!(
            "{} of the project's own tests passed with the C and did not pass with the Rust{}",
            count(*suites as u64, "suite", "suites"),
            match older {
                0 => String::new(),
                n if n == suites => ", and something is different since".into(),
                n => format!(
                    ", and for {} of them something is different since",
                    thousands(*n as u64)
                ),
            }
        ),
        Found::Speed {
            workloads,
            only_pieces,
            only_earlier,
        } => format!(
            "{} found a difference on {}{}",
            if *only_earlier {
                "an earlier speed measure"
            } else {
                "the speed measure"
            },
            count(*workloads as u64, "workload", "workloads"),
            if *only_pieces {
                ", with a single piece in Rust"
            } else {
                ""
            }
        ),
        Found::Varied { pieces } => format!(
            "another check saw the Rust of {} do otherwise on some of its runs",
            count(*pieces as u64, "piece", "pieces")
        ),
    })
}

/// The three widest facts in one line, and every difference on record
/// ([`differences`]), for the end of `harness export`.
pub fn one_line(reach: &Reach) -> String {
    let found = differences(reach);
    let scenarios = match reach.scenarios.compared.len() as u64 {
        _ if reach.scenarios.unreadable.is_some() => {
            "the judge's 3 samples, and no scenario is counted because the file that describes \
             them could not be read"
                .to_string()
        }
        0 => "the judge's 3 samples and no scenario".to_string(),
        n => format!(
            "the judge's 3 samples and {}",
            count(n, "scenario", "scenarios")
        ),
    };
    // In the words of the status.
    let check = |said: &Said| format!("the check on many real inputs: {}", said.words());
    let real = match &reach.real_inputs {
        RealInputs::NotRun => "no report of a check on many real inputs is here".to_string(),
        RealInputs::Unreadable(_) => {
            "the record of the check on many real inputs could not be read".to_string()
        }
        RealInputs::Elsewhere(_, said) => check(said),
        RealInputs::OutOfDate(old) => check(&old.said),
        RealInputs::Current(r, _) if r.mixed_link.is_some() => {
            "not run on many real inputs: it did not link".to_string()
        }
        RealInputs::Current(r, said) if r.counts.runs == 0 => check(said),
        RealInputs::Current(r, of) => {
            let c = &r.counts;
            let mut said = format!(
                "on real inputs {} ({}, in {} of the command{}), {} ending with the same error on \
                 both sides",
                count(c.runs, "run", "runs"),
                files_words(c),
                count(r.shapes.len() as u64, "form", "forms"),
                not_run_words(r),
                thousands(c.identical_both_error)
            );
            for f in &found {
                if let Found::RealInputs { different } = f {
                    said.push_str(&format!(
                        ", {} with different results",
                        thousands(*different)
                    ));
                }
            }
            if c.skipped_total() > 0 {
                said.push_str(&format!(", {} skipped", thousands(c.skipped_total())));
            }
            if let Some(nothing) = ic::nothing_compared(r) {
                said.push_str(&format!(", so {nothing}"));
            }
            said.push_str(&of.without);
            said
        }
    };
    let mut said = vec![scenarios, real];
    said.extend(found.iter().filter_map(on_the_line));
    format!(
        "how far the checks reach: {}. The README says the rest",
        said.join("; ")
    )
}

/// A program's reach for the tests here and the README's.
#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use crate::features::Input;
    use crate::inputs_check::WayCounts;

    /// A scenario of the program.
    pub(crate) fn scenario(id: &str, args: &[&str], sample: Option<Sample>) -> Scenario {
        Scenario {
            feature: "f".into(),
            id: id.into(),
            args: args.iter().map(|a| (*a).to_string()).collect(),
            input: sample.map(Input::Sample),
            files: Vec::new(),
            stdin: None,
            stdout: Stdout::Pipe,
            env: Default::default(),
        }
    }

    /// `LEVEL=9 two --best <16 KiB of random bytes>`, its output to a file.
    pub(crate) fn to_a_file() -> Scenario {
        Scenario {
            stdout: Stdout::File,
            env: [("LEVEL".to_string(), "9".to_string())].into(),
            ..scenario("best", &["--best", INPUT_ARG], Some(Sample::Rand))
        }
    }

    /// 6 files in 2 forms, 4 of the second ending with the same error.
    pub(crate) fn report() -> Report {
        let mut shapes = crate::inputs_check::shapes(&["-c".into()], &[to_a_file()]).0;
        shapes[0].counts = Some(WayCounts {
            runs: 6,
            identical: 6,
            ..WayCounts::default()
        });
        shapes[1].counts = Some(WayCounts {
            runs: 6,
            identical: 6,
            identical_both_error: 4,
            ..WayCounts::default()
        });
        let mut report: Report = serde_json::from_str(
            r#"{"schema": "ruharness-inputs-check", "schema_version": 1,
                "ran_at": "2026-12-12T00:00:00Z",
                "programs": {"c": "blake3:c", "mixed": "blake3:m"},
                "pieces": [
                    {"unit": "u-main", "rust": "blake3:1", "in_use": "rust"},
                    {"unit": "u-caller", "rust": "blake3:2", "in_use": "rust"},
                    {"unit": "u-callee", "rust": "blake3:3", "in_use": "rust"}],
                "plan_pieces": 3, "mixed_link": null, "run_timeout_secs": 10,
                "shapes": [], "shapes_left_out": 0,
                "counts": {"inputs_found": 6, "inputs_run": 6, "inputs_left_out": 0,
                           "inputs_too_large": 0, "inputs_count_stopped": false,
                           "runs": 12, "identical": 12, "identical_both_error": 4,
                           "skipped": {}, "different": 0},
                "differences": [], "named": null}"#,
        )
        .expect("a report");
        report.shapes = shapes;
        report
    }

    /// What `report` is worth, `since` having become of the pieces and `files`
    /// of the files beside its inputs, when it was `made` there.
    pub(crate) fn worth(
        report: Report,
        since: ic::Since,
        files: ic::FilesSince,
        made: Made,
    ) -> RealInputs {
        let today = ic::Today::Read(Box::new(ic::ReportToday {
            report,
            // Not looked at: the two below tell more.
            state: ic::State::Fresh,
            since,
            files,
            made,
        }));
        RealInputs::of(today, Some("u-main"), "migration")
    }

    /// `report`, made here, of the program as it stands.
    pub(crate) fn current(report: Report) -> RealInputs {
        worth(
            report,
            ic::Since::default(),
            ic::FilesSince::default(),
            Made::Here,
        )
    }

    /// What the status says of a suite whose last result came to `outcome`, by
    /// `change`.
    pub(crate) fn suite(
        name: &str,
        outcome: ot::Outcome,
        change: impl FnOnce(&mut ot::SuiteToday),
    ) -> ot::SuiteToday {
        let mut suite = ot::SuiteToday {
            report: ot::SuiteReport {
                suite: ot::Suite {
                    name: name.into(),
                    first: Vec::new(),
                    run: "sh the-command-text.sh {program}".into(),
                    program: None,
                    env: BTreeMap::new(),
                    minutes: 30,
                },
                ran_at: "2026-12-12T00:00:00Z".into(),
                outcome,
                program: "two".into(),
                pieces: 3,
                stay_c: 0,
                accepted: report().pieces,
                runs: Vec::new(),
            },
            made: Made::Here,
            since: ic::Since::default(),
            text: ot::SuiteText::Same,
        };
        change(&mut suite);
        suite
    }

    /// The report of `suites`, the person's file naming those `in_file`.
    pub(crate) fn own(suites: Vec<ot::SuiteToday>, in_file: Option<&[&str]>) -> OwnTests {
        let in_file = in_file.map(|names| names.iter().map(|n| n.to_string()).collect());
        let today = ot::Today::Read(ot::ReportToday { suites, in_file });
        OwnTests::of(&today, SuitesFile::Missing, "migration")
    }

    /// A record of the speed in which the program behaved differently.
    pub(crate) fn differed() -> Speed {
        Speed::Recorded(Box::new(Measures {
            rows: vec![Measure {
                workload: "odd".into(),
                came: Came::Different("the program behaved differently from the C".into()),
                not_counted: None,
                found_before: false,
                later_try: None,
            }],
            command: "harness perf show".into(),
            ..Measures::default()
        }))
    }

    /// The program `two`: its start and two pieces.
    pub(crate) fn reach() -> Reach {
        let model = || Writer::Model {
            name: "claude-opus-5-5".into(),
            asked: Asked::HandedOver,
        };
        Reach {
            flags: vec!["-c".into()],
            scenarios: Scenarios {
                compared: vec![
                    scenario("text", &["-c", INPUT_ARG], Some(Sample::Text)),
                    to_a_file(),
                ],
                ..Scenarios::default()
            },
            real_inputs: current(report()),
            own_tests: OwnTests::NoReport(SuitesFile::Missing),
            start: Start::default(),
            watched: Watched::NotRecorded,
            watch_command: "harness inputs check".into(),
            functions: Functions::Recorded {
                ran: 2,
                watched: 3,
                unwatched: 1,
                incomplete: 0,
                never_run: vec!["pieces/caller_rs".into()],
                not_known: Vec::new(),
                no_function: Vec::new(),
            },
            test_programs: vec![
                (
                    "pieces/caller_rs".into(),
                    Strength::Measured(Caught {
                        caught: 20,
                        counted: 22,
                        tried: 24,
                        places: 1040,
                        ruled_out: 0,
                        permille: 600,
                        ..Caught::default()
                    }),
                ),
                ("pieces/callee_rs".into(), Strength::ByHand),
            ],
            unsafe_uses: UnsafeUses {
                logic: Uses { files: 3, uses: 0 },
                joins: Uses { files: 3, uses: 14 },
                tool: Uses { files: 4, uses: 9 },
                other: Uses::default(),
            },
            speed: Speed::NotMeasured,
            varied: Varied::default(),
            writers: vec![
                ("two".into(), model()),
                ("pieces/caller_rs".into(), model()),
                ("pieces/callee_rs".into(), Writer::ByHand),
            ],
            reads_environment: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{current, own, reach, report, scenario, suite, to_a_file, worth};
    use super::*;
    use crate::features::Stdin;

    /// A record of the speed with one row, of the program.
    fn one_row(came: Came, not_counted: Option<NotCounted>) -> Speed {
        Speed::Recorded(Box::new(Measures {
            rows: vec![Measure {
                workload: "usage".into(),
                came,
                not_counted,
                found_before: false,
                later_try: None,
            }],
            command: "harness perf show".into(),
            ..Measures::default()
        }))
    }

    /// Its one row: nothing was started.
    fn did_not_link() -> Speed {
        one_row(Came::NoFigure(0, "the program did not link".into()), None)
    }

    /// Its one row: only the workload changed since.
    fn older_speed() -> Speed {
        let changed = vec!["the workload changed".to_string()];
        one_row(Came::Figure, Some(NotCounted::Older(changed)))
    }

    /// Its one row is of a single piece.
    fn of_one_piece() -> Speed {
        let Speed::Recorded(mut record) = one_row(Came::Figure, None) else {
            panic!("recorded")
        };
        let row = record.rows.remove(0);
        record.pieces.push(("pieces/caller_rs".into(), row));
        Speed::Recorded(record)
    }

    /// Its file is there and cannot be used.
    fn cannot_be_read() -> Speed {
        Speed::Recorded(Box::new(Measures {
            unusable: Some("migration/perf/program.json".into()),
            command: "harness perf show".into(),
            ..Measures::default()
        }))
    }

    /// Reports of own tests that hold a result.
    fn ran_own_tests() -> [OwnTests; 3] {
        use ot::Outcome::{CDoesNotPass, Passes, RustDoesNotPass};
        let one = |outcome, made| own(vec![suite("cli", outcome, |s| s.made = made)], None);
        [
            one(Passes, Made::Here),
            one(CDoesNotPass, Made::Here),
            one(RustDoesNotPass, Made::CameWith),
        ]
    }

    /// No report, one that cannot be read, and one with no result.
    fn no_own_tests_ran() -> [OwnTests; 4] {
        let of = |today| OwnTests::of(&today, SuitesFile::Missing, "migration");
        [
            of(ot::Today::None),
            of(ot::Today::Unreadable),
            of(ot::Today::Newer),
            own(Vec::new(), Some(&["cli"])),
        ]
    }

    /// The section of `r`, which holds `said`.
    fn says(r: &Reach, said: &str) {
        let text = section("two", r);
        assert!(text.contains(said), "not in it: {said}\n---\n{text}");
    }

    #[test]
    fn a_program_with_no_scenario_says_what_was_run_and_nothing_more() {
        let mut r = reach();
        r.scenarios = Scenarios::default();
        r.real_inputs = RealInputs::NotRun;
        r.functions = Functions::NotRecorded("no scenario is described".into());
        says(
            &r,
            "**The runs of the whole program.** No scenario is described for this program. As far \
             as the records here tell, only the judge's three samples were run, by the C program \
             and by this one, with the same result:\n\n\
             - `two -c sample_text.txt`, about 30 000 bytes of repeated English text\n\
             - `two -c sample_rand.bin`, 16 KiB of pseudo-random bytes\n\
             - `two -c sample_empty`, an empty file\n\n\
             A way of calling the program that is not listed here was not compared in any run \
             counted here.\n\n\
             **The real inputs.** No report of the check of the whole program on many real inputs \
             is here.\n\n\
             **How much of the C the scenarios run.** Not recorded: no scenario is described.\n\n",
        );
        assert_eq!(
            one_line(&r),
            "how far the checks reach: the judge's 3 samples and no scenario; no report of a \
             check on many real inputs is here. The README says the rest"
        );
    }

    #[test]
    fn a_scenario_that_was_not_compared_is_not_counted_as_one_that_was() {
        let mut r = reach();
        let odd = scenario("time", &["--now", "a b's"], None);
        r.scenarios.not_compared = vec![(odd, "the C program gives two results".into())];
        says(&r, "2 scenarios and the judge's three samples were run");
        says(
            &r,
            "Described, and not compared with the C:\n\n\
             - `two --now 'a b'\\''s'`: the C program gives two results\n\n\
             A way of calling",
        );
        r.scenarios.compared.clear();
        says(
            &r,
            "No scenario could be compared. As far as the records here tell, and beside the runs \
             on real inputs told of below, only the judge's three samples were run, by the C \
             program and by this one, with",
        );
        // A row of the speed record, whatever it came to and however old, may
        // be of runs of this program; no row, or none that can be read, tells
        // nothing. One of a single piece is not of the program.
        let only = "only the judge's three samples were run";
        for speed in [did_not_link(), older_speed()] {
            r.speed = speed;
            says(
                &r,
                &format!(
                    "told of below, {only} (the speed measure told of below may have run the \
                     program too), by the C program and by this one, with the same result:"
                ),
            );
        }
        for speed in [Speed::NotMeasured, cannot_be_read(), of_one_piece()] {
            r.speed = speed;
            says(&r, &format!("told of below, {only}, by the C program"));
        }
        // So may a suite of the project's own tests, whatever came of it and
        // wherever that was; one with no result yet has run nothing.
        for own_tests in ran_own_tests() {
            r.own_tests = own_tests;
            r.speed = Speed::NotMeasured;
            says(
                &r,
                &format!(
                    "told of below, {only} (the project's own tests, told of below, may have run \
                     the program too), by the C program and by this one, with the same result:"
                ),
            );
            r.speed = did_not_link();
            says(
                &r,
                &format!(
                    "told of below, {only} (the speed measure and the project's own tests, both \
                     told of below, may have run the program too), by the C program"
                ),
            );
        }
        r.speed = Speed::NotMeasured;
        for own_tests in no_own_tests_ran() {
            r.own_tests = own_tests;
            says(&r, &format!("told of below, {only}, by the C program"));
        }
        // So may the runs of a check on real inputs that is not counted here: one
        // from elsewhere, whatever it held, and an older one that counted runs.
        let elsewhere = |runs, made| {
            let report = of_runs(runs, 0, 0);
            worth(
                report,
                ic::Since::default(),
                ic::FilesSince::default(),
                made,
            )
        };
        for real_inputs in [
            elsewhere(24, Made::CameWith),
            elsewhere(0, Made::NotKnown),
            older(24, 1, 1),
        ] {
            r.real_inputs = real_inputs;
            let [_, own_tests, _] = ran_own_tests();
            for (speed, own_tests, which) in [
                (
                    Speed::NotMeasured,
                    None,
                    "the check on many real inputs, told of below,",
                ),
                (
                    did_not_link(),
                    None,
                    "the check on many real inputs and the speed measure, both told of below,",
                ),
                (
                    Speed::NotMeasured,
                    Some(own_tests.clone()),
                    "the check on many real inputs and the project's own tests, both told of below,",
                ),
                (
                    did_not_link(),
                    Some(own_tests),
                    "the check on many real inputs, the speed measure and the project's own tests, \
                     all told of below,",
                ),
            ] {
                r.speed = speed;
                r.own_tests = own_tests.unwrap_or(OwnTests::NoReport(SuitesFile::Missing));
                says(
                    &r,
                    &format!(
                        "As far as the records here tell, {only} ({which} may have run the program \
                         too), by the C program and by this one, with the same result:"
                    ),
                );
            }
        }
        r.speed = Speed::NotMeasured;
        r.own_tests = OwnTests::NoReport(SuitesFile::Missing);
        for real_inputs in [RealInputs::NotRun, older(0, 0, 0)] {
            r.real_inputs = real_inputs;
            says(
                &r,
                "No scenario could be compared. As far as the records here tell, only the judge's \
                 three samples were run, by",
            );
        }
        r.real_inputs = RealInputs::NotRun;
        r.scenarios = Scenarios {
            unreadable: Some("line 3 is wrong".into()),
            ..Scenarios::default()
        };
        says(
            &r,
            "The file that describes the scenarios could not be read (line 3 is wrong), so none \
             is counted. As far as the records here tell, only the judge's three samples",
        );
    }

    /// A run whose input is its standard input is written as a person types
    /// it, and its form is another than the same arguments' with a file.
    #[test]
    fn an_input_on_standard_input_is_written_as_a_shell_takes_it() {
        let mut r = reach();
        let on = |stdin| Scenario {
            stdin: Some(stdin),
            args: vec!["--best".into()],
            ..to_a_file()
        };
        let (file, pipe) = (on(Stdin::File), on(Stdin::Pipe));
        let mut with_forms = report();
        with_forms.shapes =
            crate::inputs_check::shapes(&["-c".to_string()], &[file.clone(), pipe.clone()]).0;
        r.scenarios.compared = vec![file];
        r.scenarios.not_compared = vec![(pipe, "the C program gives two results".into())];
        r.real_inputs = current(with_forms.clone());
        says(
            &r,
            "- `LEVEL=9 two --best < sample_rand.bin` (output to a file)\n\n\
             Described, and not compared with the C:\n\n\
             - `cat sample_rand.bin | LEVEL=9 two --best` (output to a file): the C program gives \
             two results; this form of the command was run on real inputs, told of below\n",
        );
        says(
            &r,
            "- `two -c FILE`\n\
             - `LEVEL=9 two --best < FILE` (output to a file)\n\
             - `cat FILE | LEVEL=9 two --best` (output to a file)\n",
        );
        // Run as a file alone, the piped one was not run there.
        let mut one = with_forms.clone();
        one.shapes.pop();
        r.real_inputs = current(one);
        says(&r, "the C program gives two results\n\nA way");
        // In the table a bar would end the cell.
        let mut counted = report();
        counted.shapes[1] = Shape {
            counts: counted.shapes[1].counts,
            ..with_forms.shapes[2].clone()
        };
        r.real_inputs = current(counted);
        says(
            &r,
            "\n| `cat FILE \\| LEVEL=9 two --best` (output to a file) | 6 | 6 | 4 |",
        );
    }

    /// The files beside an input stand after the typed line, never in it: it
    /// is typed in a folder that holds them. Two runs that differ only in them
    /// are told apart.
    #[test]
    fn the_files_beside_an_input_are_told_with_the_run() {
        let file = |f: &str| Beside::new(crate::features::Input::from(f.to_string()));
        let with = |files: &[&str]| Scenario {
            files: files.iter().map(|f| file(f)).collect(),
            ..to_a_file()
        };
        let (one, two) = (with(&["d/x.dict"]), with(&["d/x.dict", "sample:text"]));
        let bare = Scenario {
            stdout: Stdout::Pipe,
            ..one.clone()
        };
        let mut r = reach();
        r.scenarios.compared = vec![one.clone(), bare];
        r.scenarios.not_compared = vec![(two, "its file d/x.dict is not here".into())];
        says(
            &r,
            "- `LEVEL=9 two --best sample_rand.bin` (output to a file; with `d/x.dict` in its \
             folder)\n\
             - `LEVEL=9 two --best sample_rand.bin` (with `d/x.dict` in its folder)\n\n\
             Described, and not compared with the C:\n\n\
             - `LEVEL=9 two --best sample_rand.bin` (output to a file; with `d/x.dict` and the \
             sample `sample_text.txt` in its folder): its file d/x.dict is not here\n",
        );
        let mut counted = report();
        let read = Beside::of(one.files[0].file.clone(), &Ok(b"d".to_vec()));
        counted.shapes[1].files = vec![read];
        r.real_inputs = current(counted.clone());
        says(
            &r,
            "\n| `LEVEL=9 two --best FILE` (output to a file; with `d/x.dict` in its folder) | 6 \
             | 6 | 4 |",
        );
        says(
            &r,
            " The pieces' Rust and the files put beside the inputs are the same as when this \
             check ran (2026-12-12 UTC; 3 of 3 pieces in Rust); the C or the scenarios may have \
             changed since.",
        );
        // Such a file is another: the report is no longer of the program, and
        // the Rust did not change. Each is said as it became.
        let one = |changed, gone, unusable, usable| ic::FilesSince {
            changed,
            gone,
            unusable,
            usable,
        };
        for (files, became) in [
            (one(1, 0, 0, 0), "1 file to stand beside the inputs changed"),
            (
                one(0, 2, 0, 0),
                "2 files to stand beside the inputs went missing",
            ),
            (
                one(0, 0, 1, 0),
                "1 file to stand beside the inputs became unusable",
            ),
            (
                one(0, 0, 0, 1),
                "1 file to stand beside the inputs became usable",
            ),
        ] {
            r.real_inputs = worth(counted.clone(), ic::Since::default(), files, Made::Here);
            let last = format!("its last result (2026-12-12 UTC) is from before {became}");
            says(
                &r,
                &format!(
                    "**The real inputs.** The check of the whole program on many real inputs: \
                     {last}. That result does not count for the program as it stands.\n\n"
                ),
            );
            assert!(one_line(&r).ends_with(&format!(
                "; the check on many real inputs: {last}. The README says the rest"
            )));
        }
    }

    /// A form with a file that could not be used is listed, for its skipped
    /// runs, and is nowhere said to have been run.
    #[test]
    fn a_form_whose_file_is_missing_is_not_said_to_have_been_run() {
        use crate::inputs_check::WayCounts;
        let gone = Scenario {
            files: vec![Beside::new(crate::features::Input::File("d/x.dict".into()))],
            ..to_a_file()
        };
        let mut r = reach();
        r.scenarios.compared.pop();
        r.scenarios.not_compared = vec![(gone.clone(), "its file d/x.dict is not here".into())];
        r.reads_environment = vec!["pieces/a".into()];
        let mut real = report();
        real.shapes[1].files = gone.files.clone();
        real.shapes[1].counts = Some(WayCounts {
            runs: 6,
            skipped: 6,
            ..WayCounts::default()
        });
        let c = &mut real.counts;
        (c.identical, c.identical_both_error) = (6, 0);
        c.skipped = [("file-unusable".to_string(), 6)].into();
        r.real_inputs = current(real.clone());
        says(
            &r,
            "(output to a file; with `d/x.dict` in its folder): its file d/x.dict is not here\n\n",
        );
        says(&r, "The runs listed here, the scenarios that were not compared left aside, set no variable");
        says(
            &r,
            "in 2 forms of the command, 1 of them not run. 6 skipped: a file to stand beside the \
             input could not be used.",
        );
        says(
            &r,
            "\n| `LEVEL=9 two --best FILE` (output to a file; with `d/x.dict` in its folder) | not \
             run (6 skipped) | 0 | 0 |",
        );
        assert!(one_line(&r).contains("in 2 forms of the command, 1 of them not run), 0 ending"));
        // Counts that do not add up: the forms are listed without them.
        real.counts.identical = 5;
        r.real_inputs = current(real);
        says(
            &r,
            "`d/x.dict` in its folder): not run, a file to stand beside the input could not be \
             used\n",
        );
    }

    /// The ways the program was called are the scenarios' and the forms run on
    /// real inputs, whatever became of the scenario a form came from.
    #[test]
    fn a_form_run_on_real_inputs_is_a_way_the_program_was_called() {
        // Its own sample gives two results; its form ran on 6 files.
        let mut r = reach();
        let to_a_file = r.scenarios.compared.pop().expect("the second");
        r.scenarios.not_compared = vec![(to_a_file, "the C program gives two results".into())];
        says(
            &r,
            "Described, and not compared with the C:\n\n\
             - `LEVEL=9 two --best sample_rand.bin` (output to a file): the C program gives two \
             results; this form of the command was run on real inputs, told of below\n\n\
             A way of calling the program that is neither listed here nor among the forms below \
             was not compared in any run counted here.\n\n",
        );
        // Another output is another form, and one that takes no file has none.
        r.scenarios.not_compared[0].0.stdout = Stdout::Pipe;
        says(&r, "the C program gives two results\n\nA way");
        // The scenario was taken out since: its form is listed all the same,
        // with a report that counts by form and with an older one.
        r.scenarios.not_compared.clear();
        says(
            &r,
            "\n| `LEVEL=9 two --best FILE` (output to a file) | 6 | 6 | 4 |\n",
        );
        let mut old = report();
        old.shapes[0].counts = None;
        old.shapes[1].counts = None;
        r.real_inputs = current(old);
        says(
            &r,
            "neither listed here nor among the forms below was not compared",
        );
        says(
            &r,
            "an older version of the tool made the check. The forms (`FILE` is each file in \
             turn):\n\n\
             - `two -c FILE`\n\
             - `LEVEL=9 two --best FILE` (output to a file)\n\n",
        );
        // The start's own check may have run ways no record here names.
        r.start = Start {
            real_inputs: Some("7 runs (7 inputs, 1 way): they agree".into()),
            ..Start::default()
        };
        says(
            &r,
            "was not compared in any run counted here. The last check of the program's start may \
             have run others: it tells how many ways it ran, and not which.\n\n",
        );
    }

    /// The Rust of one piece is another.
    const CHANGED: ic::Since = ic::Since {
        changed: 1,
        came: 0,
        left: 0,
        only_order: false,
    };

    /// `report`, made here, of other Rust than today's.
    fn before(report: Report, since: ic::Since) -> RealInputs {
        worth(report, since, ic::FilesSince::default(), Made::Here)
    }

    /// An older report of `runs` runs, of which so many differed and were
    /// skipped.
    fn older(runs: u64, different: u64, skipped: u64) -> RealInputs {
        before(of_runs(runs, different, skipped), CHANGED)
    }

    /// A report of `runs` runs, of which so many differed and were skipped.
    fn of_runs(runs: u64, different: u64, skipped: u64) -> Report {
        let mut report = report();
        let counts = &mut report.counts;
        counts.runs = runs;
        counts.different = different;
        counts.identical = runs - different - skipped;
        counts.identical_both_error = 0;
        if skipped > 0 {
            counts.skipped.insert("c-timed-out".into(), skipped);
        }
        report
    }

    /// The paragraph of `reach` that begins with `title`.
    fn paragraph(reach: &Reach, title: &str) -> String {
        let section = section("two", reach);
        let from = section.find(title).expect("the paragraph");
        let upto = section[from..].find("\n\n**").expect("the next");
        section[from..from + upto].to_string()
    }

    /// An older report says what is different, a finding, and no other outcome:
    /// nobody is told that another program agreed.
    #[test]
    fn a_check_on_real_inputs_that_is_out_of_date_is_said_so_and_not_counted() {
        const PROGRAM: &str = "(2026-12-12 UTC; 3 of 3 pieces in Rust)";
        const FILES: &str = "6 files, 3 of them the judge's own samples, in 2 forms";
        let mut did_not_link = report();
        did_not_link.mixed_link = Some("ld: no".into());
        did_not_link.counts = Counts::default();
        let since = |came, left, only_order| ic::Since {
            changed: 0,
            came,
            left,
            only_order,
        };
        let mut r = reach();
        for (real, said) in [
            (
                older(24, 1, 1),
                format!(
                    "1 of 24 runs differed ({FILES}), 1 could not be compared {PROGRAM}; since \
                     then the Rust of 1 piece changed"
                ),
            ),
            (
                before(did_not_link, CHANGED),
                "the program did not link (2026-12-12 UTC); since then the Rust of 1 piece changed"
                    .into(),
            ),
            (
                older(24, 0, 1),
                "its last result (2026-12-12 UTC) is from before the Rust of 1 piece changed"
                    .into(),
            ),
            (
                older(1, 0, 1),
                "its last result (2026-12-12 UTC) is from before the Rust of 1 piece changed"
                    .into(),
            ),
            (
                before(report(), since(0, 0, true)),
                "its last result (2026-12-12 UTC) is from before the plan's order changed".into(),
            ),
            (
                before(report(), since(2, 0, false)),
                "its last result (2026-12-12 UTC) is from before 2 pieces came into Rust".into(),
            ),
            (
                before(report(), since(0, 1, false)),
                "its last result (2026-12-12 UTC) is from before 1 piece left Rust".into(),
            ),
        ] {
            r.real_inputs = real;
            assert_eq!(
                paragraph(&r, "**The real inputs.**"),
                format!(
                    "**The real inputs.** The check of the whole program on many real inputs: \
                     {said}. That result does not count for the program as it stands."
                )
            );
            assert_eq!(
                one_line(&r),
                format!(
                    "how far the checks reach: the judge's 3 samples and 2 scenarios; the check on \
                     many real inputs: {said}. The README says the rest"
                )
            );
        }
        // One that is there and cannot be read is neither old nor missing.
        r.real_inputs = RealInputs::Unreadable("migration/inputs-check.json".into());
        says(
            &r,
            "**The real inputs.** There is a record of the check of the whole program on many \
             real inputs, and it could not be read (`migration/inputs-check.json`). Nothing of it \
             is counted here.\n\n",
        );
        assert_eq!(
            one_line(&r),
            "how far the checks reach: the judge's 3 samples and 2 scenarios; the record of the \
             check on many real inputs could not be read. The README says the rest"
        );
    }

    /// One made elsewhere: that, and nothing it holds, a finding neither.
    #[test]
    fn a_check_on_real_inputs_made_elsewhere_tells_nothing_it_found() {
        let mut r = reach();
        for (made, said) in [
            (Made::CameWith, "a report came with this project"),
            (
                Made::NotKnown,
                "a report not known to have been made on this computer",
            ),
        ] {
            for report in [report(), of_runs(24, 1, 1)] {
                r.real_inputs = worth(report, CHANGED, ic::FilesSince::default(), made);
                assert_eq!(
                    paragraph(&r, "**The real inputs.**"),
                    format!(
                        "**The real inputs.** The check of the whole program on many real inputs: \
                         {said}. Nothing of it is counted here. \"This project\" is the \
                         folder that holds the C, and \"this computer\" the one this file was \
                         written on."
                    )
                );
                assert_eq!(
                    one_line(&r),
                    format!(
                        "how far the checks reach: the judge's 3 samples and 2 scenarios; the \
                         check on many real inputs: {said}. The README says the rest"
                    )
                );
                assert_eq!(differences(&r), []);
                // Its forms are none that any run counted here was made in, and
                // whether its runs reach a piece is not recorded.
                says(&r, "that is not listed here was not compared in any run");
                says(
                    &r,
                    "samples or a run on a real input reaches one is not recorded",
                );
            }
        }
    }

    /// A report of what is there now that compared nothing, or whose program did
    /// not link, or that has another piece's C in it.
    #[test]
    fn a_check_on_real_inputs_that_compared_nothing_says_so() {
        const PROGRAM: &str = "(2026-12-12 UTC; 3 of 3 pieces in Rust)";
        let mut r = reach();
        r.real_inputs = current(of_runs(0, 0, 0));
        assert_eq!(
            paragraph(&r, "**The real inputs.**"),
            format!(
                "**The real inputs.** The check of the whole program on many real inputs: no run \
                 was made {PROGRAM}; the pieces' Rust is the same since."
            )
        );
        assert!(one_line(&r).contains(&format!(
            "; the check on many real inputs: no run was made {PROGRAM}; the pieces' Rust is the \
             same since. The README"
        )));
        let mut none = of_runs(12, 0, 12);
        for shape in &mut none.shapes {
            shape.counts = Some(ic::WayCounts {
                runs: 6,
                skipped: 6,
                ..Default::default()
            });
        }
        r.real_inputs = current(none);
        says(
            &r,
            &format!(
                "in 2 forms of the command. 12 skipped: the C program did not finish in 10 s. No \
                 run could be compared. The pieces' Rust is the same as when this check ran \
                 {PROGRAM}; the C or the scenarios may have changed since."
            ),
        );
        assert!(one_line(&r).contains(
            " in 2 forms of the command), 0 ending with the same error on both sides, 12 skipped, \
             so no run could be compared. The README"
        ));
        // One run compared is no such check.
        r.real_inputs = current(of_runs(12, 0, 11));
        assert!(one_line(&r).contains(" on both sides, 11 skipped. The README"));
        let mut did_not_link = report();
        did_not_link.mixed_link = Some("ld: no".into());
        r.real_inputs = current(did_not_link);
        assert_eq!(
            paragraph(&r, "**The real inputs.**"),
            "**The real inputs.** The program did not link when it was to be checked on many real \
             inputs (2026-12-12 UTC), so nothing was run. The pieces' Rust is the same since."
        );
        // An older report of the program cargo built: whether that piece's Rust
        // was in it is not known.
        let mut c = report();
        c.pieces[1].in_use = "c".into();
        r.real_inputs = current(c);
        says(
            &r,
            "the same as when this check ran (2026-12-12 UTC), perhaps without the Rust of \
             u-caller; the C or the scenarios may have changed since.",
        );
        assert_eq!(
            one_line(&r),
            "how far the checks reach: the judge's 3 samples and 2 scenarios; on real inputs 12 \
             runs (6 files, 3 of them the judge's own samples, in 2 forms of the command), 4 \
             ending with the same error on both sides, perhaps without the Rust of u-caller. The \
             README says the rest"
        );
    }

    /// What a pass means, as the paragraph says it once.
    const MEANS: &str = "\n\nA suite passes when, in one call, its command ended with 0 with the C \
                         program, ended by itself and not with 0 with a program that only fails, \
                         and ended with 0 with the program as it stood then. That is all a pass \
                         means: the tool does not read what the tests print and counts no tests, \
                         and it runs only the commands in that file. The file was made for the tool \
                         and need not name every test the project has. A suite that does not pass \
                         with the Rust had passed with the C in the same call; a test that does not \
                         end the same way every time can bring that about too.";

    #[test]
    fn the_projects_own_tests_are_told_suite_by_suite() {
        const TITLE: &str = "**The project's own tests.**";
        const EACH: &str = "**The project's own tests.** A suite is a command that the project's \
                            `suites.toml` gives, or gave, as tests of its own. What the tool's \
                            record says of each:\n";
        const WHICH: &str = " \"This project\" is the folder that holds the C, and \"this \
                             computer\" the one this file was written on.";
        use ot::{Outcome, SuiteText, Today};
        let mut r = reach();
        // Neither a report nor a file of suites: no word of it.
        assert!(!section("two", &r).contains(TITLE));
        // A file, and no report: its suites by name.
        let names =
            |names: &[&str]| SuitesFile::Names(names.iter().map(|n| n.to_string()).collect());
        for (file, said) in [
            (
                names(&["play", "cli"]),
                "The project's `suites.toml` names 2 suites: `play`, `cli`.",
            ),
            (names(&[]), "The project's `suites.toml` names no suite."),
            (
                SuitesFile::Unreadable,
                "The project's suites.toml cannot be read.",
            ),
        ] {
            r.own_tests = OwnTests::of(&Today::None, file, "migration");
            assert_eq!(
                paragraph(&r, TITLE),
                format!("{TITLE} No report of them is here. {said}")
            );
        }
        // Of the whole report: no suite, so not what a pass is.
        for (today, said) in [
            (Today::Unreadable, "the report cannot be read"),
            (
                Today::Newer,
                "the report is of a newer version than this harness reads",
            ),
        ] {
            r.own_tests = OwnTests::of(&today, SuitesFile::Missing, "migration");
            assert_eq!(
                paragraph(&r, TITLE),
                format!("{TITLE} What the tool's record says of them: {said}.")
            );
        }
        // Each suite, in the status's words, and once what a pass means.
        let suites = vec![
            suite("play", Outcome::Passes, |_| {}),
            suite("cli", Outcome::RustDoesNotPass, |s| s.since = CHANGED),
        ];
        r.own_tests = own(suites, Some(&["play", "cli", "new"]));
        let program = "(2026-12-12 UTC; 3 of 3 pieces in Rust)";
        assert_eq!(
            paragraph(&r, TITLE),
            format!(
                "{EACH}\n- `play`: passes {program}; the pieces' Rust is the same since\n- `cli`: did \
                 not pass with the Rust {program}; since then the Rust of 1 piece changed\n- `new`: \
                 no result yet{MEANS}"
            )
        );
        // Neither its commands' text nor the harness's own stands there.
        for never in ["the-command-text", "own-tests run"] {
            assert!(!section("two", &r).contains(never));
        }
        // The file cannot be read; and results from elsewhere.
        let suites = vec![
            suite("play", Outcome::Passes, |s| s.text = SuiteText::NotKnown),
            suite("cli", Outcome::RustDoesNotPass, |s| s.made = Made::CameWith),
        ];
        r.own_tests = own(suites, None);
        assert_eq!(
            paragraph(&r, TITLE),
            format!(
                "{EACH}\n- suites.toml cannot be read\n- `play`: passed {program}; the pieces' Rust \
                 is the same since\n- `cli`: its result came with this project{MEANS}{WHICH}"
            )
        );
        assert_eq!(differences(&r), []);
    }

    #[test]
    fn an_older_report_without_the_counts_by_form_gives_the_totals_only() {
        let mut old = report();
        old.shapes[1].counts = None;
        let mut r = reach();
        r.real_inputs = current(old);
        says(
            &r,
            "**The real inputs.** 12 runs: 6 files, 3 of them the judge's own samples, in 2 forms \
             of the command. 4 runs ended with the same error on both sides (an exit code other \
             than 0): such a run compares an error message, not the program's work. The pieces' \
             Rust is the same as when this check ran (2026-12-12 UTC; 3 of 3 pieces in Rust); the \
             C or the scenarios may have changed since. What the runs of each form came to is not \
             recorded: an older version of the tool made the check. The forms (`FILE` is each \
             file in turn):\n\n\
             - `two -c FILE`\n\
             - `LEVEL=9 two --best FILE` (output to a file)\n\n",
        );
        // Counts by form that do not add up to the check's are not believed.
        let mut odd = report();
        odd.counts.identical_both_error = 5;
        r.real_inputs = current(odd);
        says(
            &r,
            "What the runs of each form came to is not said here: the record's counts of them do \
             not add up to these. The forms (`FILE` is each file in turn):\n\n\
             - `two -c FILE`\n",
        );
        assert!(!section("two", &r).contains("| Form"));
    }

    #[test]
    fn runs_that_differ_were_skipped_or_left_out_are_said() {
        let mut odd = report();
        odd.counts.identical = 9;
        odd.counts.identical_both_error = 0;
        odd.counts.different = 1;
        odd.counts.skipped.insert("c-timed-out".into(), 2);
        odd.counts.inputs_left_out = 1200;
        odd.counts.inputs_too_large = 1;
        odd.shapes_left_out = 3;
        let mut r = reach();
        r.real_inputs = current(odd);
        assert_eq!(
            one_line(&r),
            "how far the checks reach: the judge's 3 samples and 2 scenarios; on real inputs 12 \
             runs (6 files, 3 of them the judge's own samples, in 2 forms of the command), 0 \
             ending with the same error on both sides, 1 with different results, 2 skipped. The \
             README says the rest"
        );
        says(
            &r,
            "In 1 run the two programs gave different results. 2 skipped: the C program did not \
             finish in 10 s. None ended with the same error on both sides. 1,200 files were \
             left out by the check's limit on files. 1 file was left out as too large. 3 forms of \
             the command were left out by its limit on forms.",
        );
    }

    #[test]
    fn a_check_of_the_judges_samples_alone_does_not_read_as_one_of_other_files() {
        for (files, said) in [
            (
                3,
                "3 files, all of them the judge's own samples, in 2 forms",
            ),
            (1, "1 file, one of the judge's own samples, in 2 forms"),
            (4, "4 files, 3 of them the judge's own samples, in 2 forms"),
        ] {
            let mut few = report();
            few.counts.inputs_run = files;
            let mut r = reach();
            r.real_inputs = current(few);
            says(&r, said);
        }
    }

    /// A command is shown as it was typed, a backtick in it too.
    #[test]
    fn a_command_with_a_backtick_or_a_bar_is_shown_as_typed() {
        let mut r = reach();
        let mut s = scenario("odd", &["-c", INPUT_ARG], Some(Sample::Text));
        s.env = [("MARK".to_string(), "a`b|c".to_string())].into();
        let mut r_ = report();
        let counts = r_.shapes[0].counts;
        r_.shapes = crate::inputs_check::shapes(&["-c".into()], std::slice::from_ref(&s)).0;
        (r_.shapes[0].counts, r_.shapes[1].counts) = (counts, counts);
        r_.counts.identical_both_error = 0;
        r.real_inputs = current(r_);
        r.scenarios.compared = vec![s];
        says(&r, "\n- ``MARK='a`b|c' two -c sample_text.txt``\n");
        says(&r, "\n| ``MARK='a`b\\|c' two -c FILE`` | 6 | 6 | 0 |\n");
        assert_eq!(code("a``"), "``` a`` ```");
        assert_eq!(code("plain"), "`plain`");
    }

    #[test]
    fn a_map_that_is_missing_or_in_part_says_no_more_than_it_holds() {
        let mut r = reach();
        says(
            &r,
            "1 piece has no function in its own files that any scenario runs. As far as the records \
             tell, only its own test program checked it (whether one of the judge's three samples or a run on a \
             real input reaches one is not recorded): `pieces/caller_rs`.\n\n",
        );
        r.real_inputs = RealInputs::NotRun;
        says(
            &r,
            "checked it (whether one of the judge's three samples reaches one is not recorded): ",
        );
        // An older report compared this piece's Rust too, where another's
        // changed since; a speed measure may have run the program.
        r.real_inputs = older(9, 0, 0);
        for speed in [did_not_link(), older_speed(), of_one_piece()] {
            r.speed = speed;
            says(
                &r,
                "checked it (whether one of the judge's three samples or a run on a real input \
                 or any run of the speed measure reaches one is not recorded): ",
            );
        }
        for speed in [Speed::NotMeasured, cannot_be_read()] {
            r.speed = speed;
            says(
                &r,
                "samples or a run on a real input reaches one is not recorded): ",
            );
        }
        for own_tests in ran_own_tests() {
            r.own_tests = own_tests;
            r.speed = Speed::NotMeasured;
            says(
                &r,
                "samples or a run on a real input or a run of the project's own tests reaches one is \
                 not recorded): ",
            );
            r.speed = did_not_link();
            says(
                &r,
                "or any run of the speed measure or a run of the project's own tests reaches one is",
            );
        }
        r.speed = Speed::NotMeasured;
        for own_tests in no_own_tests_ran() {
            r.own_tests = own_tests;
            says(
                &r,
                "samples or a run on a real input reaches one is not recorded): ",
            );
        }
        r.functions = Functions::NotRecorded("the program's C changed since".into());
        says(
            &r,
            "**How much of the C the scenarios run.** Not recorded: the program's C changed \
             since.\n\n",
        );
        r.functions = Functions::Recorded {
            ran: 2,
            watched: 3,
            unwatched: 0,
            incomplete: 1,
            never_run: Vec::new(),
            not_known: Vec::new(),
            no_function: Vec::new(),
        };
        let text = section("two", &r);
        assert!(!text.contains("As far as the records tell"), "{text}");
        assert!(
            text.contains(
                "Of 1 scenario what ran is not recorded whole, so the first number may be too \
                 low, and which pieces no scenario runs is not recorded.\n\n"
            ),
            "{text}"
        );
        assert!(!text.contains("Every piece had"), "{text}");
        r.functions = Functions::Recorded {
            ran: 2,
            watched: 2,
            unwatched: 4,
            incomplete: 0,
            never_run: Vec::new(),
            not_known: vec!["pieces/caller_rs".into()],
            no_function: Vec::new(),
        };
        says(
            &r,
            "4 could not be watched, so whether a scenario runs them is not known.\n\nWhich of \
             the C's functions run on real inputs is not recorded: `harness inputs check`, in the \
             project's folder, records it.\n\nNo \
             scenario was seen to run a function in the own files of 1 piece, and at least one \
             function there could not be watched, so a scenario may have run it: \
             `pieces/caller_rs`.\n\n",
        );
        let Functions::Recorded { not_known, .. } = &mut r.functions else {
            panic!("recorded")
        };
        not_known.push("pieces/callee_rs".into());
        says(
            &r,
            "No scenario was seen to run a function in the own files of 2 pieces, and for each of \
             them at least one function there could not be watched, so a scenario may have run \
             it: `pieces/caller_rs`, `pieces/callee_rs`.\n\n",
        );
        r.functions = Functions::Recorded {
            ran: 3,
            watched: 3,
            unwatched: 0,
            incomplete: 0,
            never_run: Vec::new(),
            not_known: Vec::new(),
            no_function: Vec::new(),
        };
        says(
            &r,
            " Every piece that has functions in its own files had at least one of them run.\n\n",
        );
        // A piece of tables alone is not among those of which one was run.
        let mut none = |no_function: Vec<String>| {
            r.functions = Functions::Recorded {
                ran: 3,
                watched: 3,
                unwatched: 0,
                incomplete: 0,
                never_run: Vec::new(),
                not_known: Vec::new(),
                no_function,
            };
            section("two", &r)
        };
        let text = none(vec!["pieces/callee_rs".into()]);
        assert!(
            text.contains(
                " Every piece that has functions in its own files had at least one of them run.\n\n\
                 Which of the C's functions run on real inputs is not recorded: `harness inputs \
                 check`, in \
                 the project's folder, records it.\n\n\
                 1 piece has no function in its own files that the tool could watch: `pieces/callee_rs`.\n\n"
            ),
            "{text}"
        );
        let text = none(vec!["pieces/caller_rs".into(), "pieces/callee_rs".into()]);
        assert!(
            text.contains(
                "the record does not tell.\n\n\
                 Which of the C's functions run on real inputs is not recorded: `harness inputs \
                 check`, in \
                 the project's folder, records it.\n\n2 pieces have no function in their own \
                 files that the tool could watch: \
                 `pieces/caller_rs`, `pieces/callee_rs`.\n\n"
            ),
            "{text}"
        );
    }

    /// Watched runs that hold: 40 of 60 runs, on 20 files of 30.
    fn watched_runs() -> WatchedRuns {
        WatchedRuns {
            when: "2026-12-23".into(),
            of: Of {
                ran_at: "2026-12-23T10:00:00Z".into(),
                runs: 60,
                files: 30,
            },
            files: 20,
            watched: 40,
            ran: 3,
            beside: Some(BesideScenarios {
                by_none: Some(1),
                not_known: 0,
                either: 3,
            }),
            ..WatchedRuns::default()
        }
    }

    /// A function that the map could not watch may be one a scenario runs: it
    /// is not among those that no scenario ran.
    #[test]
    fn what_the_map_could_not_watch_is_not_said_to_be_run_by_no_scenario() {
        let said = |ran, by_none, not_known| {
            let beside = BesideScenarios {
                by_none,
                not_known,
                either: 9,
            };
            by_no_scenario(ran, &beside)
        };
        assert_eq!(said(3, Some(1), 0), ", 1 of which no scenario ran");
        assert_eq!(
            said(3, Some(1), 1),
            ", 1 of which no scenario ran (of 1 more it is not known whether a scenario runs it: \
             the features map could not watch it)"
        );
        assert_eq!(
            said(3, Some(0), 2),
            " (of 2 of these it is not known whether a scenario runs them: the features map could \
             not watch them)"
        );
        assert_eq!(said(3, None, 2), "");
    }

    /// The scenarios' part of the paragraph as it stands, then what the
    /// record of the watched runs adds, in each state it can be in.
    fn after_the_scenarios(r: &Reach) -> String {
        let text = section("two", r);
        let from = text.find("**How much of the C the scenarios run.**");
        let text = &text[from.expect("there")..];
        let upto = text.find("**The program's start.**").expect("there");
        text[..upto].trim_end().to_string()
    }

    const SCENARIOS_RAN: &str = "**How much of the C the scenarios run.** Together they ran 2 of \
                                 the 3 functions in the program's C that the tool could watch. \
                                 Functions that this build leaves out may be among them: the \
                                 record does not tell. 1 could not be watched, so whether a \
                                 scenario runs it is not known.\n\n";

    /// How what the watched runs tell ends.
    const COMPARES_NOTHING: &str =
        "Watching tells what the C runs, and compares nothing: what was compared on real inputs \
         is told under \"The real inputs\" above and under \"The program's start\" below.";

    /// A record that holds: which pieces are reached is then told, and the
    /// sentence that it is not recorded is gone. Only a piece that neither a
    /// scenario nor a watched run reaches had nothing but its test program.
    #[test]
    fn the_watched_runs_on_real_inputs_tell_what_reaches_a_piece() {
        let mut r = reach();
        let tells = |r: &Reach, more: &str| {
            assert_eq!(after_the_scenarios(r), format!("{SCENARIOS_RAN}{more}"));
        };
        let numbers = format!(
            "Runs on real inputs were watched too, on a copy of the C that notes each \
                       function that runs. Of the 60 runs that `harness inputs check` counted on \
                       2026-12-23 UTC, 40 were chosen for it, on 20 of its 30 files, the judge's \
                       three samples among them. They were seen to run 3 functions, 1 of which \
                       no scenario ran. The scenarios \
                       and these runs together were seen to run 3 functions. {COMPARES_NOTHING}"
        );
        r.watched = Watched::Current(Box::new(WatchedRuns {
            reached: vec!["pieces/caller_rs".into()],
            ..watched_runs()
        }));
        let reached =
            "\n\nNo scenario was seen to run a function in the own files of 1 piece, and \
                       at least one of the 40 watched runs did: `pieces/caller_rs`.";
        tells(&r, &format!("{numbers}{reached}"));
        // What was compared is told in the two paragraphs it points at.
        let text = section("two", &r);
        let at = |words: &str| text.find(words).expect("there");
        let watched = at("Runs on real inputs were watched too");
        assert!(at("\n\n**The real inputs.** ") < watched);
        assert!(at("\n\n**The program's start.** ") > watched);
        // Reached by nothing: with the number of runs that were watched, and
        // of those that were not.
        let none = |watched: u64, pieces: &[&str]| {
            Watched::Current(Box::new(WatchedRuns {
                watched,
                not_reached: pieces.iter().map(|p| p.to_string()).collect(),
                ..watched_runs()
            }))
        };
        r.watched = none(40, &["pieces/caller_rs"]);
        tells(
            &r,
            &format!(
                "{numbers}\n\nNo scenario and none of the 40 watched runs was seen to run a \
                 function in the own files of 1 piece: `pieces/caller_rs`. As far as the records \
                 tell, only its own test program checked it (what 20 other runs counted by that check ran \
                 is not known)."
            ),
        );
        r.watched = none(60, &["pieces/caller_rs", "pieces/callee_rs"]);
        let text = after_the_scenarios(&r);
        assert!(
            text.ends_with(
                "\n\nNo scenario and none of the 60 watched runs was seen to run a function in \
                 the own files of 2 pieces: `pieces/caller_rs`, `pieces/callee_rs`. As far as the \
                 records tell, only their own test programs checked them."
            ),
            "{text}"
        );
        // One of whose functions some could not be watched.
        r.watched = Watched::Current(Box::new(WatchedRuns {
            not_known: vec!["pieces/caller_rs".into()],
            ..watched_runs()
        }));
        tells(
            &r,
            &format!(
                "{numbers}\n\nNo scenario and none of the 40 watched runs was seen to run a \
                 function in the own files of 1 piece, and at least one function there could not \
                 be watched, so one of these may have run it: `pieces/caller_rs`."
            ),
        );
        // The last check of the program's start ran files too, and what those
        // runs ran is not known either.
        let start = "what the runs on real inputs in the last check of the program's start ran";
        for (watched, other) in [
            (
                40,
                format!("what 20 other runs counted by that check ran is not known, nor {start}"),
            ),
            (60, format!("{start} is not known")),
        ] {
            r.start.real_inputs = Some("20 runs (20 inputs, 1 way): agree".into());
            r.watched = none(watched, &["pieces/caller_rs"]);
            let text = after_the_scenarios(&r);
            assert!(
                text.ends_with(&format!("only its own test program checked it ({other}).")),
                "{text}"
            );
        }
        r.start.real_inputs = None;
        // So may a speed measure have, of the program or of a piece.
        for speed in [did_not_link(), older_speed(), of_one_piece()] {
            r.speed = speed;
            r.watched = none(40, &["pieces/caller_rs"]);
            says(
                &r,
                "checked it (what 20 other runs counted by that check ran is not known, nor what any run \
                 of the speed measure ran).",
            );
            r.watched = none(60, &["pieces/caller_rs"]);
            says(
                &r,
                "checked it (what any run of the speed measure ran is not known).",
            );
        }
        for speed in [Speed::NotMeasured, cannot_be_read()] {
            r.speed = speed;
            says(&r, "only its own test program checked it.\n");
        }
        r.speed = Speed::NotMeasured;
        // And the project's own tests.
        for own_tests in ran_own_tests() {
            r.own_tests = own_tests;
            says(
                &r,
                "checked it (what any run of the project's own tests ran is not known).",
            );
        }
        for own_tests in no_own_tests_ran() {
            r.own_tests = own_tests;
            says(&r, "only its own test program checked it.\n");
        }
        // More than one of each.
        let two = || {
            vec![
                "pieces/caller_rs".to_string(),
                "pieces/callee_rs".to_string(),
            ]
        };
        r.watched = Watched::Current(Box::new(WatchedRuns {
            reached: two(),
            not_known: two(),
            ..watched_runs()
        }));
        tells(
            &r,
            &format!(
                "{numbers}\n\nNo scenario was seen to run a function in the own files of 2 \
                 pieces, and for each of them at least one of the 40 watched runs did: \
                 `pieces/caller_rs`, `pieces/callee_rs`.\n\nNo scenario and none of the 40 \
                 watched runs was seen to run a function in the own files of 2 pieces, and for \
                 each of them at least one function there could not be watched, so one of these \
                 may have run it: `pieces/caller_rs`, `pieces/callee_rs`."
            ),
        );
        // One watched run is "it", and not "at least one".
        r.watched = Watched::Current(Box::new(WatchedRuns {
            watched: 1,
            reached: vec!["pieces/caller_rs".into()],
            not_known: vec!["pieces/callee_rs".into()],
            ..watched_runs()
        }));
        let text = after_the_scenarios(&r);
        assert!(
            text.ends_with(
                "\n\nNo scenario was seen to run a function in the own files of 1 piece, and the \
                 one watched run did: `pieces/caller_rs`.\n\nNeither a scenario nor the one \
                 watched run was seen to run a function in the own files of 1 piece, and at least \
                 one function there could not be watched, so one of these may have run it: \
                 `pieces/callee_rs`."
            ),
            "{text}"
        );
    }

    /// Runs that did not finish, functions the program does not have, the
    /// judge's samples alone, and a map with a scenario missing.
    #[test]
    fn what_the_watched_runs_leave_out_is_said_with_its_number() {
        let mut r = reach();
        r.watched = Watched::Current(Box::new(WatchedRuns {
            files: 3,
            watched: 1,
            of: Of {
                runs: 3,
                files: 3,
                ..Of::default()
            },
            ran: 1,
            unknown: 1,
            beside: Some(BesideScenarios {
                by_none: Some(0),
                not_known: 0,
                either: 2,
            }),
            not_counted: vec![
                ("the C program did not finish in 10 s".into(), 1),
                ("no notes of what ran could be read".into(), 1),
            ],
            not_reached: vec!["pieces/caller_rs".into()],
            ..watched_runs()
        }));
        assert_eq!(
            after_the_scenarios(&r),
            format!(
                "{SCENARIOS_RAN}Runs on real inputs were watched too, on a copy of the C that \
                 notes each function that runs. Of the 3 runs that `harness inputs check` counted \
                 on 2026-12-23 UTC, 3 were chosen for it, on 3 of its 3 files, which are the \
                 judge's three samples. 1 of them counts as watched, and 2 do not (1 because the C \
                 program did not finish in 10 s; 1 because no notes of what ran could be read). \
                 The one \
                 that counts was seen to run 1 function, which a scenario ran too. The scenarios \
                 and these runs together were seen to run 2 functions. The \
                 record names 1 function that the program's C does not have, not counted here. \
                 {COMPARES_NOTHING}\n\n\
                 Neither a scenario nor the one watched run was seen to run a function in the \
                 own files of 1 piece: `pieces/caller_rs`. As far as the records tell, only its \
                 own test program checked it (what 2 other runs counted by that check ran is not known)."
            )
        );
        // None of them finished: nothing is known of what they run.
        r.watched = Watched::Current(Box::new(WatchedRuns {
            watched: 0,
            ran: 0,
            not_counted: vec![("the C program did not finish in 10 s".into(), 40)],
            ..watched_runs()
        }));
        let not_known = "Which of the C's functions run on real inputs is not known: of the 60 \
        runs that `harness inputs check` counted on 2026-12-23 UTC, 40 were chosen to be watched, \
        and none counts (40 because \
                         the C program did not finish in 10 s).\n\n";
        let by_scenarios = "1 piece has no function in its own files that any scenario runs. As \
                            far as the records tell, only its own test program checked it (whether \
                            one of the judge's three samples or a run on a real input reaches one \
                            is not recorded): `pieces/caller_rs`.";
        assert_eq!(
            after_the_scenarios(&r),
            format!("{SCENARIOS_RAN}{not_known}{by_scenarios}")
        );
        // Which pieces no scenario runs is not recorded: none is named.
        r.functions = Functions::Recorded {
            ran: 2,
            watched: 3,
            unwatched: 0,
            incomplete: 1,
            never_run: Vec::new(),
            not_known: Vec::new(),
            no_function: Vec::new(),
        };
        r.watched = Watched::Current(Box::new(WatchedRuns {
            beside: Some(BesideScenarios {
                by_none: None,
                not_known: 0,
                either: 3,
            }),
            ..watched_runs()
        }));
        let text = after_the_scenarios(&r);
        assert!(
            text.ends_with(&format!(
                "which pieces no scenario runs is not recorded.\n\nRuns on real inputs were \
                 watched too, on a copy of the C that notes each function that runs. Of the 60 \
                 runs that `harness inputs check` counted on 2026-12-23 UTC, 40 were chosen for it, \
                 on 20 of its 30 files, the judge's three samples among them. They were seen to \
                 run 3 functions. The scenarios and \
                 these runs together were seen to run 3 functions. {COMPARES_NOTHING}"
            )),
            "{text}"
        );
    }

    /// A form whose file is missing was not run on any input: its runs are
    /// counted by the check, and nothing says that they were made.
    #[test]
    fn runs_a_missing_file_kept_from_being_made_are_not_said_to_be_made() {
        use crate::inputs_check::{Skip, WayCounts};
        let mut real = report();
        let file = crate::features::Input::File("d/x.dict".into());
        real.shapes[1].files = vec![Beside::new(file)];
        real.shapes[1].counts = Some(WayCounts {
            runs: 6,
            skipped: 6,
            ..WayCounts::default()
        });
        (real.counts.identical, real.counts.identical_both_error) = (6, 0);
        let why = Skip::FileUnusable;
        real.counts.skipped = [(why.token().to_string(), 6)].into();
        let mut r = reach();
        r.watched = Watched::Current(Box::new(WatchedRuns {
            of: Of {
                ran_at: real.ran_at.clone(),
                runs: real.counts.runs,
                files: 6,
            },
            files: 6,
            watched: 6,
            not_counted: vec![(why.words().to_string(), 6)],
            not_reached: vec!["pieces/caller_rs".into()],
            ..watched_runs()
        }));
        r.real_inputs = current(real);
        says(
            &r,
            "Of the 12 runs that `harness inputs check` counted on 2026-12-23 UTC, 12 were chosen \
             for it, on 6 of its 6 files, the judge's three samples among them. 6 of them count as \
             watched, and 6 do not (6 because a file to stand beside the input could not be used).",
        );
        says(
            &r,
            "(what 6 other runs counted by that check ran is not known)",
        );
        let text = section("two", &r);
        assert!(
            !text.contains("runs that `harness inputs check` made"),
            "{text}"
        );
        // Nor when none of them counts.
        r.watched = Watched::Current(Box::new(WatchedRuns {
            watched: 0,
            ran: 0,
            not_counted: vec![(why.words().to_string(), 12)],
            ..watched_runs()
        }));
        says(
            &r,
            "is not known: of the 60 runs that `harness inputs check` counted on 2026-12-23 UTC, \
             12 were chosen to be watched, and none counts (12 because a file to stand beside the \
             input could not be used).",
        );
    }

    /// Where the features map tells nothing, the watched runs are told by
    /// themselves, and what a scenario runs stays unknown, unless none is
    /// described.
    #[test]
    fn the_watched_runs_are_told_without_a_map_too() {
        let mut r = reach();
        r.functions = Functions::NotRecorded("no map of it was made".into());
        r.watched = Watched::Current(Box::new(WatchedRuns {
            beside: None,
            could_be_watched: 1563,
            unwatched: 2,
            not_reached: vec!["pieces/caller_rs".into()],
            not_known: vec!["pieces/callee_rs".into()],
            ..watched_runs()
        }));
        let runs = "Runs on real inputs were watched too, on a copy of the C that notes each \
                    function that runs. Of the 60 runs that `harness inputs check` counted on \
                    2026-12-23 UTC, 40 were chosen for it, on 20 of its 30 files, the judge's \
                    three samples among them. They were seen to run 3 of the 1,563 functions \
                    in the program's C that the tool could watch (functions that this build \
                    leaves out may be among the 1,563: the record does not tell).";
        let not_known = "\n\nNone of the 40 watched runs was seen to run a function in the own \
                         files of 1 piece, and at least one function there could not be watched, \
                         so one of these may have run it: `pieces/callee_rs`.";
        assert_eq!(
            after_the_scenarios(&r),
            format!(
                "**How much of the C the scenarios run.** Not recorded: no map of it was \
                 made.\n\n{runs} Which of these functions a scenario runs too is not recorded. 2 \
                 functions could \
                 not be watched. {COMPARES_NOTHING}\n\n\
                 None of the 40 watched runs was seen to run a function in the own files of 1 \
                 piece: `pieces/caller_rs`. Whether a scenario runs one is not recorded (what 20 \
                 other runs counted by that check ran is not known).{not_known}"
            )
        );
        r.start.real_inputs = Some("20 runs (20 inputs, 1 way): agree".into());
        says(
            &r,
            "is not recorded (what 20 other runs counted by that check ran is not known, nor what the \
             runs on \
             real inputs in the last check of the program's start ran).",
        );
        r.start.real_inputs = None;
        r.scenarios = Scenarios::default();
        r.functions = Functions::NotRecorded("no scenario is described".into());
        assert_eq!(
            after_the_scenarios(&r),
            format!(
                "**How much of the C the scenarios run.** Not recorded: no scenario is \
                 described.\n\n{runs} 2 functions could not be watched. {COMPARES_NOTHING}\n\n\
                 None of the 40 watched runs was seen to run a function in the own files of 1 \
                 piece: `pieces/caller_rs`. As far as the records tell, only its own test program \
                 checked it (what 20 other runs counted by that check ran is not known).{not_known}"
            )
        );
    }

    /// No record, one that cannot be read, one that no longer holds and one
    /// of a copy that did not build are four things, and none of them says
    /// that a piece is reached, or that it is not.
    #[test]
    fn a_record_of_watched_runs_that_tells_nothing_says_why() {
        let mut r = reach();
        let pieces = |known: &str| {
            format!(
                "\n\n1 piece has no function in its own files that any scenario runs. As far as \
                 the records tell, only its own test program checked it (whether one of the \
                 judge's three samples or a run on a real input reaches one is not {known}): \
                 `pieces/caller_rs`."
            )
        };
        let could_not = |changed: &str| {
            Watched::CouldNot(Box::new(NothingWatched {
                when: "2026-12-22".into(),
                why: "the scratch copy does not build: no such file.".into(),
                changed: changed.into(),
            }))
        };
        let old = OldWatched {
            when: "2026-12-22".into(),
            why: NoLonger::Changed(
                "the program's C, or how it is built, changed and the files it runs on changed"
                    .into(),
            ),
            watched: 1,
            functions: 12,
        };
        for (watched, said, known) in [
            (
                Watched::NotRecorded,
                "Which of the C's functions run on real inputs is not recorded: `harness inputs \
                 check`, \
                 in the project's folder, records it.",
                "recorded",
            ),
            (
                Watched::Unreadable("migration/features/real-inputs.json".into()),
                "There is a record of which of the C's functions ran on real inputs, and it \
                 could not be read (`migration/features/real-inputs.json`). Nothing of it is \
                 counted here; \
                 `harness inputs check`, in the project's folder, makes it again.",
                "known",
            ),
            (
                Watched::Older(Box::new(old)),
                "Runs on real inputs were watched on 2026-12-22 UTC, to see which of the \
                 C's functions they run, and since then the program's C, or how it is built, \
                 changed and the files it runs on changed: \
                 that record no longer holds, and nothing of it is counted here. It held 1 \
                 watched run, which was seen to run 12 functions; `harness inputs check`, in the \
                 project's folder, \
                 makes it again.",
                "known",
            ),
            (
                could_not(""),
                "Which of the C's functions run on real inputs is not recorded: when `harness \
                 inputs \
                 check` tried to watch such runs, on 2026-12-22 UTC, it could not: the \
                 scratch copy does not build: no such file.",
                "recorded",
            ),
            (
                could_not("the files it runs on changed"),
                "Which of the C's functions run on real inputs is not recorded: when `harness \
                 inputs \
                 check` tried to watch such runs, on 2026-12-22 UTC, it could not: the \
                 scratch copy does not build: no such file. Since then the files it runs on \
                 changed.",
                "recorded",
            ),
        ] {
            r.watched = watched;
            assert_eq!(
                after_the_scenarios(&r),
                format!("{SCENARIOS_RAN}{said}{}", pieces(known))
            );
        }
    }

    /// A record that does not count beside the report on real inputs says so
    /// in that report's own state, one paragraph above it.
    #[test]
    fn a_record_of_watched_runs_agrees_with_the_paragraph_on_the_real_inputs() {
        const REPORT: &str = "the report of the check on many real inputs";
        let mut r = reach();
        for (real, paragraph, why, said) in [
            (
                RealInputs::NotRun,
                "No report of the check of the whole program on many real inputs is here.",
                NoLonger::NoReport,
                "no report of the check on many real inputs is here".to_string(),
            ),
            (
                older(9, 0, 0),
                "The check of the whole program on many real inputs: its last result",
                NoLonger::ReportOlder("the Rust of 1 piece changed".into()),
                format!("since {REPORT} the Rust of 1 piece changed"),
            ),
            (
                worth(report(), CHANGED, ic::FilesSince::default(), Made::CameWith),
                "The check of the whole program on many real inputs: a report came with this \
                 project.",
                NoLonger::ReportElsewhere(Made::CameWith),
                format!("{REPORT} came with this project"),
            ),
            (
                worth(report(), CHANGED, ic::FilesSince::default(), Made::NotKnown),
                "The check of the whole program on many real inputs: a report not known to have \
                 been made on this computer.",
                NoLonger::ReportElsewhere(Made::NotKnown),
                format!("{REPORT} is not known to have been made on this computer"),
            ),
            (
                RealInputs::Unreadable("migration/inputs-check.json".into()),
                "There is a record of the check of the whole program on many real inputs, and it \
                 could not be read",
                NoLonger::ReportUnreadable,
                format!("{REPORT} could not be read"),
            ),
            (
                reach().real_inputs,
                "12 runs: ",
                NoLonger::AnotherRun,
                "the report here of the check on many real inputs is of another run of it, and \
                 no record of watched runs of that one is here"
                    .to_string(),
            ),
        ] {
            r.real_inputs = real;
            let old = Watched::Older(Box::new(OldWatched {
                when: "2026-12-22".into(),
                why,
                watched: 40,
                functions: 3,
            }));
            let on_screen = watched_lines(&r.functions, &old);
            r.watched = old;
            says(&r, &format!("\n\n**The real inputs.** {paragraph}"));
            says(
                &r,
                &format!(
                    "\n\nRuns on real inputs were watched on 2026-12-22 UTC, to see which of \
                     the C's functions they run, and {said}: that record no longer holds, and \
                     nothing of it is counted here. It held 40 watched runs, which were seen to \
                     run 3 functions; `harness inputs check`, in the project's folder, makes it \
                     again."
                ),
            );
            assert_eq!(
                on_screen,
                [format!(
                    "the record of which of the C's functions these runs run no longer holds: \
                     {said}"
                )]
            );
        }
    }

    /// The lines at the end of the check: the README's numbers.
    #[test]
    fn the_screen_says_the_same_of_the_watched_runs() {
        let functions = reach().functions;
        let lines = |functions: &Functions, watched: Watched| watched_lines(functions, &watched);
        let current = |runs: WatchedRuns| Watched::Current(Box::new(runs));
        assert_eq!(
            lines(
                &functions,
                current(WatchedRuns {
                    not_reached: vec!["u-caller".into()],
                    ..watched_runs()
                })
            ),
            [
                "watched 40 of the 60 runs: they were seen to run 3 functions of the C, 1 of \
                 which no scenario ran; the scenarios and these runs together were seen to run 3 \
                 functions",
                "no scenario and none of the 40 watched runs was seen to run a function in the \
                 own files of 1 piece in Rust: u-caller",
            ]
        );
        assert_eq!(
            lines(
                &Functions::NotRecorded("no scenario is described".into()),
                current(WatchedRuns {
                    beside: None,
                    not_counted: vec![("the C program crashed".into(), 1)],
                    not_reached: ["a", "b", "c", "d", "e", "f", "g"]
                        .map(String::from)
                        .to_vec(),
                    ..watched_runs()
                })
            ),
            [
                "watched 40 of the 60 runs: they were seen to run 3 functions of the C (what the \
                 scenarios run is not recorded: no scenario is described); 1 more was chosen and \
                 does not count as watched (1 because the C program crashed)",
                "none of the 40 watched runs was seen to run a function in the own files of 7 \
                 pieces in Rust: a, b, c, d, e, and 2 more",
            ]
        );
        assert_eq!(
            lines(
                &functions,
                Watched::CouldNot(Box::new(NothingWatched {
                    why: "it does not build".into(),
                    ..NothingWatched::default()
                }))
            ),
            ["which of the C's functions these runs run could not be watched: it does not build"]
        );
        assert_eq!(lines(&functions, Watched::NotRecorded), [""; 0]);
        // One run, and none that counts.
        let one = WatchedRuns {
            watched: 1,
            ran: 1,
            beside: Some(BesideScenarios {
                by_none: Some(1),
                not_known: 0,
                either: 3,
            }),
            not_counted: vec![("the C program crashed".into(), 39)],
            ..watched_runs()
        };
        assert_eq!(
            lines(&functions, current(one.clone())),
            ["watched 1 of the 60 runs: it was seen to run 1 function of the C, which no scenario \
              ran; the scenarios and these runs together were seen to run 3 functions; 39 more \
              were chosen \
              and do not count as watched (39 because the C program crashed)"]
        );
        assert_eq!(
            lines(
                &functions,
                current(WatchedRuns {
                    watched: 0,
                    ran: 0,
                    not_reached: vec!["u-caller".into()],
                    ..one
                })
            ),
            [
                "of the 60 runs, 39 were chosen to be watched, and none counts (39 because the C \
                 program \
              crashed)"
            ]
        );
        assert_eq!(
            lines(
                &functions,
                Watched::Unreadable("migration/features/real-inputs.json".into())
            ),
            [
                "the record of which of the C's functions these runs run could not be read \
              (migration/features/real-inputs.json)"
            ]
        );
        assert_eq!(
            lines(
                &functions,
                Watched::Older(Box::new(OldWatched {
                    when: "2026-12-22".into(),
                    why: NoLonger::Changed("the forms of the command changed".into()),
                    watched: 1,
                    functions: 12,
                }))
            ),
            [
                "the record of which of the C's functions these runs run no longer holds: the \
              forms of the command changed"
            ]
        );
    }

    #[test]
    fn the_start_says_how_it_was_checked() {
        let mut r = reach();
        r.start.real_inputs = Some("7 runs (7 inputs, 1 way): they agree".into());
        says(
            &r,
            "**The program's start.** It has no test program of its own: only runs of the whole \
             program checked it. When it was last checked, the whole program was run on real \
             inputs too, the judge's three samples among them: 7 runs (7 inputs, 1 way): they \
             agree.\n\n",
        );
        r.start = Start {
            test_program: true,
            ..Start::default()
        };
        says(
            &r,
            "**The program's start.** It has a test program of its own, as the other pieces \
             have, beside the runs above.\n\n",
        );
    }

    /// A verdict stored by an earlier version of the tool says "every one" of
    /// runs of which some were skipped: the README does not repeat that.
    #[test]
    fn a_stored_line_with_skipped_runs_does_not_say_every_one() {
        let line = |said: &str| {
            let mut r = reach();
            r.start.real_inputs = Some(said.into());
            let text = section("two", &r);
            let from = text.find("three samples among them: ").expect("there") + 26;
            text[from..from + text[from..].find("\n\n").expect("its end")].to_string()
        };
        assert_eq!(
            line(
                "36 runs (9 inputs, 4 ways): the Rust program and the C program agree on every \
                 one (2 ended with an error on both sides; 3 skipped: the C program did not \
                 finish in 10 s)"
            ),
            "36 runs (9 inputs, 4 ways): the Rust program and the C program agree on every one \
             that could be compared (2 ended with an error on both sides; 3 skipped: the C \
             program did not finish in 10 s)."
        );
        // None skipped, and a line of another form: as they are stored.
        for said in [
            "36 runs (9 inputs, 4 ways): the Rust program and the C program agree on every one (2 \
             ended with an error on both sides)",
            "36 runs (9 inputs, 4 ways): the Rust program and the C program agree on every one",
            "36 runs (9 inputs, 4 ways): no run could be compared (36 skipped: the C program did \
             not finish in 10 s)",
        ] {
            assert_eq!(line(said), format!("{said}."));
        }
    }

    /// A measure of `caught` of `counted`.
    fn measured(caught: u32, counted: u32) -> Strength {
        Strength::Measured(Caught {
            caught,
            counted,
            tried: counted + 1,
            places: 100,
            ruled_out: 0,
            permille: 600,
            ..Caught::default()
        })
    }

    #[test]
    fn the_weakest_test_programs_are_named_and_so_are_those_with_no_measure() {
        let mut r = reach();
        r.test_programs = vec![
            ("pieces/a".into(), measured(24, 24)),
            ("pieces/b".into(), measured(18, 24)),
            ("pieces/c".into(), measured(2, 3)),
            ("pieces/d".into(), measured(23, 24)),
            ("pieces/e".into(), measured(15, 24)),
            ("pieces/f".into(), Strength::NotKnown),
            ("pieces/g".into(), Strength::NothingToPlant),
        ];
        says(
            &r,
            "**The pieces' test programs.** To see whether a test program notices a mistake, the \
             tool plants mistakes in the piece's C and counts those it catches. A test program \
             was taken when it caught at least 60 of 100 of the mistakes that counted, or all \
             but one where fewer than 10 counted, and at least one in each function that other \
             files call and in which two or more counted. Over the 5 pieces measured, 82 of the 99 \
             mistakes that counted were caught (104 were tried, of 500 places in the C where \
             one could be planted). The weakest: `pieces/e` (15 of 24), `pieces/c` (2 of 3), \
             `pieces/b` (18 of 24). No measure that counts today, so how strong the test program \
             is is not known: `pieces/f`. No place in the C to plant a mistake: `pieces/g`.\n\n",
        );
        // What was tried beside those numbers, and what they say nothing of.
        let apart = |extra, headers_left_out| {
            let counted = Caught {
                caught: 23,
                counted: 24,
                extra,
                headers_left_out,
                ..Caught::default()
            };
            let mut r = reach();
            r.test_programs = vec![
                ("pieces/a".into(), Strength::Measured(counted)),
                ("pieces/b".into(), Strength::Measured(counted)),
            ];
            section("two", &r)
        };
        for (text, said) in [
            (
                apart(2, 1),
                " Not in these numbers: 4 more tries made after the rest, in single functions; \
                 the code in 2 headers, where the tool could plant no mistake. The weakest: ",
            ),
            (
                apart(0, 1),
                " Not in these numbers: the code in 2 headers, where the tool could plant no \
                 mistake. The weakest: ",
            ),
            (apart(0, 0), "one could be planted). The weakest: "),
        ] {
            assert!(text.contains(said), "not in it: {said}\n---\n{text}");
        }
        // Another share was asked of one piece, and a person ruled some out.
        r.test_programs = vec![
            ("pieces/a".into(), measured(24, 24)),
            (
                "pieces/b".into(),
                Strength::Measured(Caught {
                    caught: 9,
                    counted: 9,
                    tried: 11,
                    places: 12,
                    ruled_out: 2,
                    permille: 755,
                    ..Caught::default()
                }),
            ),
        ];
        says(
            &r,
            "at least 60 of 100 (the share asked changed between pieces; the highest was 755 of \
             1,000) of the mistakes",
        );
        says(
            &r,
            " 2 more were missed and do not count: a person ruled that no test can see them. No \
             test program missed one that counted.\n\n",
        );
        r.test_programs = vec![("pieces/a".into(), Strength::NotKnown)];
        says(
            &r,
            "counts those it catches. No record of that counts for any piece of this program. No \
             measure that counts today",
        );
    }

    #[test]
    fn unsafe_is_counted_as_a_word_of_the_code_by_kind_of_file() {
        let mut u = UnsafeUses::default();
        u.add(
            "logic.rs",
            "// unsafe\npub fn f() -> &'static str { \"unsafe\" }\n",
        );
        u.add(
            "ffi.rs",
            "#![allow(unsafe_code)]\npub unsafe extern \"C\" fn f() { unsafe { g() } }\n",
        );
        u.add("sys.rs", "fn a() { unsafe { b() } } /* unsafe */\n");
        u.add("main.rs", "mod ffi;\n");
        u.add(
            "lib.rs",
            "#![deny(unsafe_code)]\n#[allow(unsafe_code)] mod ffi;\n",
        );
        assert_eq!((u.logic.files, u.logic.uses), (1, 0));
        assert_eq!((u.joins.files, u.joins.uses), (1, 2));
        assert_eq!((u.tool.files, u.tool.uses), (3, 1));
        assert_eq!(u.other, Uses::default());
        // A `lib.rs` with code of its own is not the tool's.
        u.add("lib.rs", "pub fn f() { unsafe { g() } }\n");
        assert_eq!((u.other.files, u.other.uses), (1, 1));
        let mut r = reach();
        r.unsafe_uses = u;
        r.unsafe_uses.logic.uses = 2;
        says(
            &r,
            "comments and texts not counted:\n\n\
             - what the pieces do (`logic.rs`, 1 file): 2\n\
             - what joins a piece to the others (`ffi.rs`, 1 file): 2\n\
             - what the tool writes itself (3 files): 1\n\
             - other Rust files (1 file): 1\n\n",
        );
    }

    /// A row of the record of the speed.
    fn row(workload: &str, came: Came, not_counted: Option<NotCounted>) -> Measure {
        Measure {
            workload: workload.into(),
            came,
            not_counted,
            found_before: false,
            later_try: None,
        }
    }

    /// The program printed something else than the C.
    fn differs() -> Came {
        Came::Different("the program behaved differently from the C".into())
    }

    /// A record of `rows` alone.
    fn recorded(rows: Vec<Measure>) -> Speed {
        Speed::Recorded(Box::new(Measures {
            rows,
            command: "harness perf show".into(),
            ..Measures::default()
        }))
    }

    /// The paragraph on the speed.
    fn speed_says(speed: Speed) -> String {
        let text = section("two", &Reach { speed, ..reach() });
        let text = &text[text.find("**Speed.** ").expect("there")..];
        text[..text.find("\n\n").expect("its end")].to_string()
    }

    #[test]
    fn every_row_of_the_record_of_the_speed_is_told() {
        let older = || {
            Some(NotCounted::Older(vec![
                "the Rust changed".into(),
                "the C changed".into(),
            ]))
        };
        assert_eq!(speed_says(Speed::NotMeasured), "**Speed.** Not measured.");
        assert_eq!(
            speed_says(Speed::Recorded(Box::new(Measures {
                unusable: Some("migration/perf/program.json".into()),
                command: "harness perf show".into(),
                ..Measures::default()
            }))),
            "**Speed.** There is a record of it, and what it says is not known: \
             `migration/perf/program.json` could not be used."
        );
        // All count.
        assert_eq!(
            speed_says(recorded(vec![
                row("a", Came::Figure, None),
                row("b", Came::Figure, None),
            ])),
            "**Speed.** Measured beside the C on 2 workloads, every piece in Rust and the \
             program's start still in C. `harness perf show`, in the project's folder, gives the \
             figures."
        );
        // Some count, some are older.
        assert_eq!(
            speed_says(recorded(vec![
                row("a", Came::Figure, older()),
                row("b", Came::Figure, None),
                row("c", Came::Figure, older()),
            ])),
            "**Speed.** Measured beside the C on 1 workload, every piece in Rust and the \
             program's start still in C. `harness perf show`, in the project's folder, gives the \
             figures. It was measured on others too, and the measure does not count for the \
             program as it stands: on 2 workloads, it is older than what stands today (the Rust \
             changed, the C changed)."
        );
        // None counts, for every reason there is.
        assert_eq!(
            speed_says(recorded(vec![
                row("a", Came::Figure, Some(NotCounted::AsC(1))),
                row("b", Came::Figure, Some(NotCounted::AsC(3))),
                row("c", Came::Figure, Some(NotCounted::AsC(3))),
                row("d", Came::Figure, older()),
                row("e", Came::Figure, Some(NotCounted::NotKnown)),
            ])),
            "**Speed.** It was measured beside the C, and the measure does not count for the \
             program as it stands: on 1 workload, 1 piece was measured as C, the program's start \
             not counted; on 2 workloads, 3 pieces were measured as C, the program's start not \
             counted; on 1 workload, it is older than what stands today (the Rust changed, the C \
             changed); on 1 workload, whether it still holds could not be worked out. `harness \
             perf show`, in the project's folder, shows the record."
        );
        // A difference alone, of each age.
        assert_eq!(
            speed_says(recorded(vec![row("odd", differs(), None)])),
            "**Speed.** The speed measure, in runs of its own, found a difference: on 1 workload \
             (`odd`), the program behaved differently from the C (this is the program as it \
             stands, its start still in C). `harness perf show`, in the project's folder, shows \
             the record."
        );
        let text = speed_says(recorded(vec![
            row("a", differs(), older()),
            row("b", differs(), Some(NotCounted::AsC(1))),
            row("c", differs(), Some(NotCounted::NotKnown)),
        ]));
        for said in [
            "on 1 workload (`a`), the program behaved differently from the C (this is older than \
             what stands today: the Rust changed, the C changed)",
            "on 1 workload (`b`), the program behaved differently from the C (1 piece was measured \
             as C, the program's start not counted)",
            "on 1 workload (`c`), the program behaved differently from the C (whether this is the \
             program as it stands could not be worked out)",
        ] {
            assert!(text.contains(said), "not in it: {said}\n---\n{text}");
        }
        // Two measured, and one that differed.
        assert_eq!(
            speed_says(recorded(vec![
                row("a", Came::Figure, None),
                row("odd", differs(), None),
                row("b", Came::Figure, None),
            ])),
            "**Speed.** Measured beside the C on 2 workloads, every piece in Rust and the \
             program's start still in C. `harness perf show`, in the project's folder, gives the \
             figures. The speed measure, in runs of its own, found a difference: on 1 workload \
             (`odd`), the program behaved differently from the C (this is the program as it \
             stands, its start still in C)."
        );
        // What is kept beside a row, the workloads of the C alone, and a list
        // of workloads that cannot be gone by.
        let mut failed = row(
            "a",
            Came::NoFigure(0, "a run failed".into()),
            Some(NotCounted::NotKnown),
        );
        failed.found_before = true;
        failed.later_try = Some("the program did not link".into());
        let Speed::Recorded(mut record) = recorded(vec![failed]) else {
            panic!("a record")
        };
        record.c_alone = 2;
        record.workloads_file = Some(("migration/perf/workloads.toml".into(), "used"));
        assert_eq!(
            speed_says(Speed::Recorded(record)),
            "**Speed.** The speed measure came to no figure: on 1 workload, a run failed (whether \
             this is the program as it stands could not be worked out). An earlier speed measure \
             found, on 1 workload (`a`), that the program behaved differently from the C. The \
             record keeps that as not cleared by a later one, and does not tell which Rust it was. \
             Of the workloads above, a later try came to no measure: on 1 workload, the program \
             did not link. On 2 workloads, the record holds a row of the C alone and none of the \
             program as it stands. The file that lists the workloads, \
             `migration/perf/workloads.toml`, could not be used. `harness perf show`, in the \
             project's folder, shows the record."
        );
    }

    /// The paragraphs on the speed of `record`, the pieces' too.
    fn both_speeds(record: Measures) -> String {
        let speed = Speed::Recorded(Box::new(Measures {
            command: "harness perf show".into(),
            ..record
        }));
        let text = section("two", &Reach { speed, ..reach() });
        let from = text.find("**Speed.** ").expect("there");
        let to = text.find("\n\n**Who wrote").expect("its end");
        text[from..to].to_string()
    }

    fn of_piece(piece: &str, measure: Measure) -> (String, Measure) {
        (format!("pieces/{piece}"), measure)
    }

    /// What was measured of single pieces is told apart from the program, and
    /// every row of it is in one line.
    #[test]
    fn the_speed_of_single_pieces_is_told_apart_from_the_programs() {
        // One piece alone, and it differed.
        assert_eq!(
            both_speeds(Measures {
                pieces: vec![of_piece("caller_rs", row("odd", differs(), None))],
                ..Measures::default()
            }),
            "**Speed.** The program as it stands was not measured beside the C. The next \
             paragraph is on the speed of single pieces.\n\n\
             **The speed of single pieces.** One piece was in Rust each time, and the rest of the \
             program in C: that is not the program as it stands. The record holds 1 such measure, \
             of one piece on one workload:\n\n\
             - 1 found a difference (`pieces/caller_rs` on the workload `odd`): the program \
             behaved differently from the C (this is the piece as it stands)\n\n\
             `harness perf show`, in the project's folder, shows them."
        );
        // Fewer than two pieces to measure: a row of the C, and the piece's.
        let said = both_speeds(Measures {
            c_alone: 1,
            pieces: vec![of_piece("caller_rs", row("big", Came::Figure, None))],
            ..Measures::default()
        });
        assert_eq!(
            said,
            "**Speed.** The program as it stands was not measured beside the C: on 1 workload, \
             the record holds a row of the C alone. `harness perf show`, in the project's folder, \
             shows the record. The next paragraph is on the speed of single pieces.\n\n\
             **The speed of single pieces.** One piece was in Rust each time, and the rest of the \
             program in C: that is not the program as it stands. The record holds 1 such measure, \
             of one piece on one workload:\n\n\
             - 1, of 1 piece, came to a figure (this is the piece as it stands)\n\n\
             `harness perf show`, in the project's folder, shows them."
        );
        // The program and its pieces, a row of each kind, what is kept beside
        // rows, and a file that cannot be used.
        let mut before = row(
            "small",
            Came::NoFigure(2, "the runs were too short to time".into()),
            Some(NotCounted::Older(vec!["the Rust changed".into()])),
        );
        before.found_before = true;
        before.later_try = Some("a piece did not build".into());
        assert_eq!(
            both_speeds(Measures {
                rows: vec![row("big", Came::Figure, None)],
                pieces: vec![
                    of_piece("caller_rs", row("big", Came::Figure, None)),
                    of_piece("caller_rs", before),
                    of_piece("callee_rs", row("big", Came::Figure, None)),
                    of_piece("callee_rs", row("small", Came::Figure, None)),
                    of_piece(
                        "callee_rs",
                        row("odd", Came::Figure, Some(NotCounted::NotKnown))
                    ),
                ],
                pieces_unusable: vec!["migration/perf/units/u-x.json".into()],
                ..Measures::default()
            }),
            "**Speed.** Measured beside the C on 1 workload, every piece in Rust and the \
             program's start still in C. `harness perf show`, in the project's folder, gives the \
             figures. The next paragraph is on the speed of single pieces.\n\n\
             **The speed of single pieces.** One piece was in Rust each time, and the rest of the \
             program in C: that is not the program as it stands. The record holds 5 such measures, \
             each of one piece on one workload:\n\n\
             - 3, of 2 pieces, came to a figure (this is the piece as it stands)\n\
             - 1, of 1 piece, came to a figure (whether this is the piece as it stands could not \
             be worked out)\n\
             - 1, of 1 piece, came to no figure: the runs were too short to time (this is older \
             than what stands today: the Rust changed)\n\n\
             There is more of the record, and what it says is not known: \
             `migration/perf/units/u-x.json` could not be used. An earlier speed measure found, \
             with `pieces/caller_rs` on the workload `small`, that the program behaved differently \
             from the C. The record keeps that as not cleared by a later one, and does not tell \
             which Rust it was. Of the measures above, a later try came to no measure: for 1, a \
             piece did not build. `harness perf show`, in the project's folder, shows them."
        );
        // Only a file that cannot be used: nothing measured is promised.
        assert_eq!(
            both_speeds(Measures {
                pieces_unusable: vec!["migration/perf/units/u-x.json".into()],
                ..Measures::default()
            }),
            "**Speed.** The program as it stands was not measured beside the C. The next \
             paragraph is on the speed of single pieces.\n\n\
             **The speed of single pieces.** There is a record of it, and what it says is not \
             known: `migration/perf/units/u-x.json` could not be used."
        );
        // The program's own cannot be used, and a piece's can.
        assert!(both_speeds(Measures {
            unusable: Some("migration/perf/program.json".into()),
            pieces: vec![of_piece("caller_rs", row("big", Came::Figure, None))],
            ..Measures::default()
        })
        .starts_with(
            "**Speed.** There is a record of it, and what it says is not known: \
             `migration/perf/program.json` could not be used. The next paragraph is on the speed \
             of single pieces.\n\n**The speed of single pieces.** One piece was in Rust each time"
        ));
    }

    fn seen(said: &str, weight: Weight) -> (String, Seen) {
        (
            "pieces/caller_rs".into(),
            Seen {
                on: "2026-12-20".into(),
                said: said.into(),
                weight,
            },
        )
    }

    /// What a check saw of the very Rust in use to change from run to run is
    /// told, and nothing is said when nothing was seen.
    #[test]
    fn what_changed_from_run_to_run_is_told() {
        let title = "**Results that changed from run to run.**";
        assert!(!section("two", &reach()).contains(title));
        let mut r = reach();
        r.varied.seen = vec![
            seen("2 of 5 runs", Weight::Counts),
            seen("timed out", Weight::CutOffOnce),
        ];
        says(
            &r,
            "\n\n**Results that changed from run to run.** This Rust passed the check that counts \
             for it today. Another check of the same Rust, with the C, the test program, the \
             compilers and the other pieces of that day, saw this:\n\n\
             - `pieces/caller_rs`, on 2026-12-20 UTC: `2 of 5 runs`\n\
             - `pieces/caller_rs`, on 2026-12-20 UTC: `timed out` (seen once, and a busy \
             computer does \
             that too: it says nothing certain)\n\n",
        );
        // Beside a file that cannot be read, what was read is told all the
        // same.
        r.varied.unreadable = vec!["migration/units/u/rust-not-ended/1.json".into()];
        says(
            &r,
            "- `pieces/caller_rs`, on 2026-12-20 UTC: `2 of 5 runs`\n\
             - `pieces/caller_rs`, on 2026-12-20 UTC: `timed out` (seen once, and a busy \
             computer does \
             that too: it says nothing certain)\n\n\
             What else an earlier check may have seen is not known: \
             `migration/units/u/rust-not-ended/1.json` could not be read.\n\n",
        );
        let less_time = |how| Weight::CutOffWithLessTime {
            how,
            then: 5,
            today: 60,
        };
        r.varied.seen = vec![seen("busy", less_time(Some(CutOff::NotStarted)))];
        says(
            &r,
            "- `pieces/caller_rs`, on 2026-12-20 UTC: `busy` (a run could not be started, which a \
             busy computer does too; a run was given 5 s then, and is given 60 s today, and with \
             more time the tool does not count it)\n\n",
        );
        r.varied.seen = vec![seen("timed out", less_time(Some(CutOff::ByTheClock)))];
        says(
            &r,
            "- `pieces/caller_rs`, on 2026-12-20 UTC: `timed out` (only cut off, under a shorter \
             limit \
             than today's: a run was given 5 s then, and is given 60 s today; it says nothing \
             certain)\n\n",
        );
        r.varied.seen.clear();
        r.varied.unreadable = vec!["migration/units/u/rust-found-to-vary.jsonl".into()];
        says(
            &r,
            "**Results that changed from run to run.** What an earlier check may have seen is not \
             known: `migration/units/u/rust-found-to-vary.jsonl` could not be read.\n\n",
        );
    }

    /// The kinds of [`Found`], as the enum above declares them: read from this
    /// file's own text, so a new one cannot be left out of the cases below.
    fn kinds_of_found() -> BTreeSet<&'static str> {
        let (_, body) = include_str!("reach.rs")
            .split_once("\npub enum Found {\n")
            .expect("the enum");
        let (body, _) = body.split_once("\n}\n").expect("its end");
        (body.lines())
            .filter_map(|line| line.strip_prefix("    "))
            .filter(|line| line.starts_with(|c: char| c.is_ascii_uppercase()))
            .filter_map(|line| line.split(|c: char| !c.is_alphanumeric()).next())
            .collect()
    }

    /// The README's last word and the line the export ends with tell of a
    /// difference in exactly the same cases: every record that can hold one,
    /// with one in it and without, and every kind of difference among them.
    #[test]
    fn the_last_word_and_the_line_tell_of_the_same_differences() {
        let program = |rows| recorded(rows);
        let pieces = |rows: Vec<Measure>| {
            Speed::Recorded(Box::new(Measures {
                pieces: rows.into_iter().map(|m| of_piece("caller_rs", m)).collect(),
                ..Measures::default()
            }))
        };
        let before = |workload: &str| Measure {
            found_before: true,
            ..row(workload, Came::Figure, None)
        };
        let old = |workload: &str| {
            let why = NotCounted::Older(vec!["the Rust changed".into()]);
            row(workload, differs(), Some(why))
        };
        let current = |different: u64| {
            let mut report = report();
            report.counts.different = different;
            report.counts.identical -= different;
            current(report)
        };
        use ot::Outcome::{Passes, RustDoesNotPass};
        let suites = |suites: Vec<ot::SuiteToday>| Reach {
            own_tests: own(suites, Some(&["cli", "play"])),
            ..reach()
        };
        let is = |name: &str, since| suite(name, RustDoesNotPass, |s| s.since = since);
        let same = ic::Since::default();
        let real = |real_inputs| Reach {
            real_inputs,
            ..reach()
        };
        let speed = |speed| Reach { speed, ..reach() };
        let varied = |weight| Reach {
            varied: Varied {
                seen: vec![seen("2 of 5 runs", weight)],
                unreadable: vec!["migration/x".into()],
            },
            ..reach()
        };
        let ended = Came::Different("the program ran out of time where the C did not".into());
        let unusable = Speed::Recorded(Box::new(Measures {
            unusable: Some("migration/perf/program.json".into()),
            pieces_unusable: vec!["migration/perf/units/u.json".into()],
            ..Measures::default()
        }));
        let both = Speed::Recorded(Box::new(Measures {
            rows: vec![row("odd", differs(), None)],
            pieces: vec![
                of_piece("caller_rs", row("odd", differs(), None)),
                of_piece("callee_rs", before("big")),
            ],
            ..Measures::default()
        }));
        // What stands on the line of each, and in the README's section.
        let cases: Vec<(Reach, Option<(&str, &str)>)> = vec![
            (reach(), None),
            (real(RealInputs::NotRun), None),
            (real(RealInputs::Unreadable("migration/x".into())), None),
            (real(older(24, 0, 1)), None),
            (speed(unusable), None),
            (speed(program(vec![row("big", Came::Figure, None)])), None),
            (speed(pieces(vec![row("big", Came::Figure, None)])), None),
            (varied(Weight::CutOffOnce), None),
            (suites(vec![suite("cli", Passes, |_| {})]), None),
            (
                suites(vec![suite("cli", RustDoesNotPass, |s| {
                    s.made = Made::CameWith
                })]),
                None,
            ),
            (
                suites(vec![is("cli", same), suite("play", Passes, |_| {})]),
                Some((
                    "; 1 suite of the project's own tests passed with the C and did not pass with \
                     the Rust. The README",
                    "\n- `cli`: does not pass with the Rust (",
                )),
            ),
            (
                suites(vec![is("cli", CHANGED), is("play", CHANGED)]),
                Some((
                    "; 2 suites of the project's own tests passed with the C and did not pass with \
                     the Rust, and something is different since. The README",
                    "\n- `play`: did not pass with the Rust (",
                )),
            ),
            (
                suites(vec![is("cli", CHANGED), is("play", same)]),
                Some((
                    "; 2 suites of the project's own tests passed with the C and did not pass with \
                     the Rust, and for 1 of them something is different since. The README",
                    "\n- `cli`: did not pass with the Rust (",
                )),
            ),
            (
                varied(Weight::CutOffWithLessTime {
                    how: Some(CutOff::ByTheClock),
                    then: 5,
                    today: 60,
                }),
                None,
            ),
            (
                real(current(1)),
                Some((
                    ", 1 with different results. The README",
                    "In 1 run the two programs gave different results",
                )),
            ),
            (
                real(older(24, 1, 1)),
                Some((
                    "; the check on many real inputs: 1 of 24 runs differed (6 files, 3 of them the \
                     judge's own samples, in 2 forms), 1 could not be compared (2026-12-12 UTC; 3 \
                     of 3 pieces in Rust); since then the Rust of 1 piece changed. The README",
                    "on many real inputs: 1 of 24 runs differed (",
                )),
            ),
            (
                speed(program(vec![row("odd", differs(), None)])),
                Some((
                    "; the speed measure found a difference on 1 workload. The README",
                    "found a difference: on 1 workload (`odd`)",
                )),
            ),
            (
                speed(program(vec![old("odd"), row("slow", ended, None)])),
                Some((
                    "; the speed measure found a difference on 2 workloads. The README",
                    "found a difference: on 1 workload (`odd`)",
                )),
            ),
            (
                speed(program(vec![before("odd")])),
                Some((
                    "; an earlier speed measure found a difference on 1 workload. The README",
                    "An earlier speed measure found, on 1 workload (`odd`)",
                )),
            ),
            (
                speed(pieces(vec![row("odd", differs(), None)])),
                Some((
                    "; the speed measure found a difference on 1 workload, with a single piece in \
                     Rust. The README",
                    "- 1 found a difference (`pieces/caller_rs` on the workload `odd`)",
                )),
            ),
            (
                speed(pieces(vec![before("odd")])),
                Some((
                    "; an earlier speed measure found a difference on 1 workload, with a single \
                     piece in Rust. The README",
                    "An earlier speed measure found, with `pieces/caller_rs` on the workload `odd`",
                )),
            ),
            (
                speed(both),
                Some((
                    "; the speed measure found a difference on 2 workloads. The README",
                    "- 1 found a difference (`pieces/caller_rs` on the workload `odd`)",
                )),
            ),
            (
                varied(Weight::Counts),
                Some((
                    "; another check saw the Rust of 1 piece do otherwise on some of its runs. The \
                     README",
                    "- `pieces/caller_rs`, on 2026-12-20 UTC: `2 of 5 runs`\n",
                )),
            ),
        ];
        const OTHER: &str = "At least one check found it behaving differently from the C, in the \
                             Rust that is here or in an earlier one: that section tells of it.";
        const OWN: &str =
            "At least one suite of the project's own tests passed with the C and did \
                           not pass with the Rust that is here or an earlier one, which a test \
                           that does not end the same way every time can bring about too: that \
                           section tells of it.";
        let both = Reach {
            speed: speed(program(vec![row("odd", differs(), None)])).speed,
            ..suites(vec![is("cli", same)])
        };
        assert_eq!(
            found_words(&both),
            Some(
                "At least one check found it behaving differently from the C, in the Rust that is \
                 here or in an earlier one. And at least one suite of the project's own tests \
                 passed with the C and did not pass with the Rust that is here or an earlier one, \
                 which a test that does not end the same way every time can bring about too. That \
                 section tells of both."
            )
        );
        let mut kinds = BTreeSet::new();
        for (reach, told) in cases {
            let line = one_line(&reach);
            let word = found_words(&reach);
            let Some((on_the_line, in_the_section)) = told else {
                assert_eq!(differences(&reach), [], "{line}");
                assert_eq!(word, None, "{line}");
                for words in ["different", "difference", "otherwise", "did not pass"] {
                    assert!(!line.contains(words), "{line}");
                }
                continue;
            };
            let [found] = &differences(&reach)[..] else {
                panic!("not one difference: {line}")
            };
            let kind = format!("{found:?}");
            let name = kind.split(|c: char| !c.is_alphanumeric()).next();
            kinds.extend(name.map(str::to_string));
            // A command that did not end with 0 is no output that was compared.
            let of_own_tests = matches!(found, Found::OwnTests { .. });
            let expected = if of_own_tests { OWN } else { OTHER };
            assert_eq!(word, Some(expected), "{line}");
            assert!(
                line.contains(on_the_line),
                "not in it: {on_the_line}\n{line}"
            );
            says(&reach, in_the_section);
        }
        let declared: BTreeSet<String> =
            (kinds_of_found().into_iter()).map(str::to_string).collect();
        assert_eq!(kinds, declared, "a kind of difference has no case here");
    }

    /// Every outcome a row of the program can have is a figure, a difference
    /// or a reason of its own in words; none is dropped, and none falls to the
    /// words for an outcome nobody thought of.
    #[test]
    fn every_outcome_of_a_measure_has_its_words() {
        use crate::perf::results::{is_c_side, OUTCOMES};
        let of = |outcome: &str, run: Option<(&str, &str)>| {
            let mut row: Row = serde_json::from_str(
                r#"{"workload": "a", "outcome": "measured", "inputs": {"workload": "w",
                    "program": "p", "program_name": "n", "recipe": "r", "launcher": "l",
                    "computer": {"os": "1", "build": "1", "arch": "a", "cpu": "c",
                                 "two_kinds": false, "fast_cores": 1},
                    "compilers": {"cc": "cc"}}}"#,
            )
            .expect("a row");
            row.outcome = outcome.into();
            row.failed_run = run.map(|(side, end)| FailedRun {
                side: side.into(),
                index: 2,
                end: end.into(),
            });
            let measure = Measure::of(&row, None);
            assert_eq!(measure.later_try, None);
            measure.came
        };
        for outcome in OUTCOMES
            .iter()
            .filter(|o| **o != "baseline" && !is_c_side(o))
        {
            match of(outcome, None) {
                Came::Figure => assert_eq!(*outcome, "measured"),
                Came::Different(_) => assert!(
                    ["behaves-differently", "run-failed: timeout"].contains(outcome),
                    "{outcome}"
                ),
                Came::NoFigure(_, why) => {
                    assert!(
                        !why.contains(outcome) && !why.contains("says only"),
                        "{why}"
                    )
                }
            }
        }
        let none = |place, why: &str| Came::NoFigure(place, why.into());
        let other = |how: &str| Came::Different(how.into());
        for (outcome, run, came) in [
            (
                "run-failed: exit",
                Some(("other", "exit 3")),
                other(
                    "a timed run of the program did not end as its first run did, which had ended \
                     as the C's had (exit 3)",
                ),
            ),
            (
                "run-failed: signal",
                Some(("c", "signal 11")),
                none(
                    0,
                    "a timed run of the C did not end as its first runs did (signal 11)",
                ),
            ),
            (
                "run-failed: timeout",
                Some(("other", "timeout")),
                other(
                    "a timed run of the program did not end as its first run did, which had ended \
                     as the C's had (it ran out of time)",
                ),
            ),
            (
                "run-failed: timeout",
                None,
                other("the program ran out of time where the C did not"),
            ),
            (
                "stopped-by-sigkill",
                None,
                none(1, "a run was ended by a kill signal the tool did not send"),
            ),
            (
                "too-short",
                None,
                none(2, "the runs were too short to time"),
            ),
        ] {
            assert_eq!(of(outcome, run), came, "{outcome}");
        }
    }

    #[test]
    fn speed_writers_and_the_environment_are_said_as_recorded() {
        let mut r = reach();
        r.writers[1].1 = Writer::Model {
            name: "another-model".into(),
            asked: Asked::Called,
        };
        r.writers[2].1 = Writer::NotRecorded;
        says(
            &r,
            "of the 3 pieces (the program's start is one):\n\n\
             - `claude-opus-5-5`: 1. Its answers were handed to the tool as files, so the name \
             is the one given with them: the tool did not call the model.\n\
             - `another-model`: 1. The tool called it.\n\
             - not recorded: 1 (`pieces/callee_rs`)\n\n",
        );
        assert!(!section("two", &r).contains("**The environment.**"));
        r.reads_environment = vec!["pieces/caller_rs".into()];
        says(
            &r,
            "**The environment.** Allowed to read environment variables: `pieces/caller_rs`. The \
             runs listed here set `LEVEL` and no other variable of the program's own (a run is \
             given only `PATH` and `TMPDIR` beside).\n\n",
        );
        // The scenario that sets it was taken out since, or its own sample
        // cannot be used: its form ran on real inputs all the same.
        let to_a_file = r.scenarios.compared.pop().expect("the second");
        says(&r, "`LEVEL=9 two --best FILE`");
        says(&r, "The runs listed here set `LEVEL` and no other variable");
        r.real_inputs = RealInputs::NotRun;
        says(
            &r,
            "The runs listed here set no variable of the program's own (a run is given only",
        );
        r.scenarios.not_compared = vec![(to_a_file, "the C program gives two results".into())];
        says(
            &r,
            "The runs listed here, the scenarios that were not compared left aside, set no \
             variable of the program's own (a run",
        );
        // The start's own check ran that form on real inputs, and is known to
        // have.
        r.start.real_inputs = Some("14 runs (7 inputs, 2 ways): they agree".into());
        r.start.forms =
            Some(crate::inputs_check::shapes(&["-c".into()], &[super::fixture::to_a_file()]).0);
        says(
            &r,
            "The runs listed here set `LEVEL` and no other variable of the program's own (a run \
             is given only `PATH` and `TMPDIR` beside).\n\n",
        );
        says(
            &r,
            "(output to a file): the C program gives two results; this form of the command was \
             run on real inputs when the program's start was last checked\n",
        );
        // Which forms it ran is not known: the paragraph does not cover them.
        r.start.forms = None;
        says(
            &r,
            "The runs listed here, the scenarios that were not compared left aside, set no \
             variable of the program's own (a run is given only `PATH` and `TMPDIR` beside). That \
             does not cover the runs on real inputs of the last check of the program's start: \
             which variables they set is not known.\n\n",
        );
        says(&r, "(output to a file): the C program gives two results\n");
    }

    /// The whole section, of a program whose records hold as many of the cases
    /// above as one program's can.
    #[test]
    fn the_whole_section_with_most_of_its_cases() {
        use crate::inputs_check::WayCounts;
        let mut marked = scenario("text", &["-c", INPUT_ARG], Some(Sample::Text));
        marked.env = [("MARK".to_string(), "a`b".to_string())].into();
        let gone = scenario("old", &["--old", INPUT_ARG], Some(Sample::Text));
        let mut real = report();
        let scenarios = [marked.clone(), to_a_file(), gone];
        real.shapes = crate::inputs_check::shapes(&["-c".into()], &scenarios).0;
        for (shape, (identical, identical_both_error, skipped, different)) in real
            .shapes
            .iter_mut()
            .zip([(6, 0, 0, 0), (6, 0, 0, 0), (5, 4, 1, 0), (5, 0, 0, 1)])
        {
            shape.counts = Some(WayCounts {
                runs: 6,
                identical,
                identical_both_error,
                skipped,
                different,
            });
        }
        let c = &mut real.counts;
        (c.runs, c.identical, c.identical_both_error, c.different) = (24, 22, 4, 1);
        c.skipped.insert("c-timed-out".into(), 1);
        let caught = |caught, tried, places, extra, headers_left_out| {
            Strength::Measured(Caught {
                caught,
                counted: 24,
                tried,
                places,
                permille: 600,
                extra,
                headers_left_out,
                ..Caught::default()
            })
        };
        let model = |name: &str, asked| Writer::Model {
            name: name.into(),
            asked,
        };
        let folder = |name: &str| format!("pieces/{name}");
        let r = Reach {
            scenarios: Scenarios {
                compared: vec![marked],
                not_compared: vec![(to_a_file(), "the C program gives two results".into())],
                unreadable: None,
            },
            real_inputs: current(real.clone()),
            start: Start {
                forms: Some(real.shapes),
                real_inputs: Some(
                    "36 runs (9 inputs, 4 ways): the Rust program and the C program agree on \
                     every one that could be compared (3 skipped: the C program did not finish in \
                     10 s)"
                        .into(),
                ),
                ..Start::default()
            },
            watched: Watched::NotRecorded,
            watch_command: "harness inputs check".into(),
            functions: Functions::Recorded {
                ran: 5,
                watched: 7,
                unwatched: 2,
                incomplete: 0,
                never_run: vec![folder("a")],
                not_known: vec![folder("b")],
                no_function: vec![folder("tables")],
            },
            test_programs: vec![
                (folder("a"), caught(18, 26, 100, 3, 1)),
                (folder("b"), caught(24, 24, 50, 0, 0)),
                (folder("c"), Strength::NotKnown),
                (folder("d"), Strength::ByHand),
                (folder("tables"), Strength::NothingToPlant),
            ],
            speed: recorded(vec![
                row("big", Came::Figure, None),
                row("small", Came::Figure, Some(NotCounted::AsC(1))),
                row("odd", differs(), None),
                row(
                    "tiny",
                    Came::NoFigure(2, "the runs were too short to time".into()),
                    None,
                ),
            ]),
            writers: vec![
                ("two".into(), model("model-one", Asked::Called)),
                (folder("a"), model("model-one", Asked::HandedOver)),
                (
                    folder("b"),
                    model("written-beforehand", Asked::WrittenBeforehand),
                ),
                (folder("c"), model("model-two", Asked::Replayed)),
                (folder("d"), Writer::ByHand),
                (folder("tables"), model("model-three", Asked::NotRecorded)),
            ],
            reads_environment: vec![folder("a")],
            ..reach()
        };
        assert_eq!(
            section("two", &r),
            "\
## How far the checks reach

All of this is counted from the tool's own records, as they were when this file was written.

**The runs of the whole program.** 1 scenario and the judge's three samples were run by the C \
program and by this one, with the same result:

- `two -c sample_text.txt`, about 30 000 bytes of repeated English text
- `two -c sample_rand.bin`, 16 KiB of pseudo-random bytes
- `two -c sample_empty`, an empty file
- ``MARK='a`b' two -c sample_text.txt``

Described, and not compared with the C:

- `LEVEL=9 two --best sample_rand.bin` (output to a file): the C program gives two results; this \
form of the command was run on real inputs, told of below

A way of calling the program that is neither listed here nor among the forms below was not \
compared in any run counted here.

**The real inputs.** 24 runs: 6 files, 3 of them the judge's own samples, in 4 forms of the \
command. In 1 run the two programs gave different results. 1 skipped: the C program did not \
finish in 10 s. 4 runs ended with the same error on both sides (an exit code other than 0): such \
a run compares an error message, not the program's work. The pieces' Rust is the same as when \
this check ran (2026-12-12 UTC; 3 of 3 pieces in Rust); the C or the scenarios may have changed since.

| Form (`FILE` is each file in turn) | Runs | Same result | Of those, the same error |
|---|---|---|---|
| `two -c FILE` | 6 | 6 | 0 |
| ``MARK='a`b' two -c FILE`` | 6 | 6 | 0 |
| `LEVEL=9 two --best FILE` (output to a file) | 6 | 5 | 4 |
| `two --old FILE` | 6 | 5 | 0 |

**How much of the C the scenarios run.** Together they ran 5 of the 7 functions in the program's \
C that the tool could watch. Functions that this build leaves out may be among them: the record \
does not tell. 2 could not be watched, so whether a scenario runs them is not known.

Which of the C's functions run on real inputs is not recorded: `harness inputs check`, in the project's folder, \
records it.

1 piece has no function in its own files that any scenario runs. As far as the records tell, only \
its own test program checked it (whether one of the judge's three samples or a run on a real input or any run \
of the speed measure reaches one is not recorded): `pieces/a`.

No scenario was seen to run a function in the own files of 1 piece, and at least one function there could not \
be watched, so a scenario may have run it: `pieces/b`.

1 piece has no function in its own files that the tool could watch: `pieces/tables`.

**The program's start.** It has no test program of its own: only runs of the whole program \
checked it. When it was last checked, the whole program was run on real inputs too, the judge's \
three samples among them: 36 runs (9 inputs, 4 ways): the Rust program and the C program agree on \
every one that could be compared (3 skipped: the C program did not finish in 10 s).

**The pieces' test programs.** To see whether a test program notices a mistake, the tool plants \
mistakes in the piece's C and counts those it catches. A test program was taken when it caught at \
least 60 of 100 of the mistakes that counted, or all but one where fewer than 10 counted, and at \
least one in each function that other files call and in which two or more counted. Over the 2 \
pieces measured, 42 of the 48 mistakes that counted were caught (50 were tried, of 150 places in \
the C where one could be planted). Not in these numbers: 3 more tries made after the rest, in \
single functions; the code in 1 header, where the tool could plant no mistake. Only one missed \
any: `pieces/a` (18 of 24). No measure that counts today, so how strong the test program is is \
not known: `pieces/c`. Written by a person and never measured: `pieces/d`. No place in the C to \
plant a mistake: `pieces/tables`.

**`unsafe` Rust.** How often the word stands in the code of this folder, comments and texts not \
counted:

- what the pieces do (`logic.rs`, 3 files): none; the tool takes no answer that has it there
- what joins a piece to the others (`ffi.rs`, 3 files): 14
- what the tool writes itself (4 files): 9

**Speed.** Measured beside the C on 1 workload, every piece in Rust and the program's start still \
in C. `harness perf show`, in the project's folder, gives the figures. It was measured on others \
too, and the measure does not count for the program as it stands: on 1 workload, 1 piece was \
measured as C, the program's start not counted. The speed measure, in runs of its own, found a \
difference: on 1 workload (`odd`), the program behaved differently from the C (this is the \
program as it stands, its start still in C). The speed measure came to no figure: on 1 workload, \
the runs were too short to time (this is the program as it stands, its start still in C).

**Who wrote the Rust.** As the accepted answers are recorded, of the 6 pieces (the program's \
start is one):

- `model-one`: 1. The tool called it.
- `model-one`: 1. Its answers were handed to the tool as files, so the name is the one given with \
them: the tool did not call the model.
- `written-beforehand`: 1. What it gave was written beforehand for the demonstration: no model \
was asked.
- `model-two`: 1. An answer kept from an earlier run was used again: how it was first asked is \
not recorded.
- `model-three`: 1. How it was asked is not recorded.
- written or changed by a person: 1 (`pieces/d`)

**The environment.** Allowed to read environment variables: `pieces/a`. The runs listed here set \
`LEVEL`, `MARK` and no other variable of the program's own (a run is given only `PATH` and \
`TMPDIR` beside).

"
        );
    }

    #[test]
    fn the_one_line_gives_the_three_widest_facts() {
        assert_eq!(
            one_line(&reach()),
            "how far the checks reach: the judge's 3 samples and 2 scenarios; on real inputs 12 \
             runs (6 files, 3 of them the judge's own samples, in 2 forms of the command), 4 \
             ending with the same error on both sides. The README says the rest"
        );
        let mut r = reach();
        r.scenarios = Scenarios {
            unreadable: Some("line 3 is wrong".into()),
            ..Scenarios::default()
        };
        r.real_inputs = RealInputs::NotRun;
        assert_eq!(
            one_line(&r),
            "how far the checks reach: the judge's 3 samples, and no scenario is counted because \
             the file that describes them could not be read; no report of a check on many real \
             inputs is here. The README says the rest"
        );
    }
}
