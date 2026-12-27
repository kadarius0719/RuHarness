//! The lines of `harness state status` on the checks of the whole program:
//! one on many real inputs ([`crate::inputs_check`]) and one for each suite of
//! the project's own tests ([`crate::own_tests`]). Each is made from the
//! check's own report and what is on disk today. A result that is still of
//! what it was made of, and a finding whatever became since, is said in full,
//! as those hold it and no more: what was found, its day, how many of the
//! plan's pieces were in Rust in that program and which accepted ones were
//! not, and what the tool can see to be different now. An old result that is
//! no finding says its day and what is different. No word is chosen by the
//! room there is (docs/SCHEMAS.md "What the status says of the two checks of
//! the whole program"). Each is worked out in parts ([`Said`]), of which the
//! exported README ([`crate::reach`], [`crate::export`]) is made too: it says of
//! a check what the status says.

use crate::adopt::Made;
use crate::build_to::Pieces;
use crate::deps::Lookup;
use crate::inputs_check::{self as ic, FilesSince, Piece, Since};
use crate::ledger::Ledger;
use crate::own_tests::{self as ot, Outcome, SuiteText, SuiteToday};
use crate::runtime_view::command_line;
use crate::text::safe_line;
use crate::TargetContext;

/// Longest name shown, in characters: a report may be somebody else's.
const NAME_CHARS: usize = 32;
/// Most pieces named in one list; how many more there are is said.
const MAX_NAMED: usize = 6;

const INPUTS: &str = "inputs check";
const OWN: &str = "own-tests run";
const CAME: &str = "came with this project";
const NOT_KNOWN: &str = "not known to have been made on this computer";
/// Before the pieces whose Rust may not have been in the program.
const PERHAPS: &str = "perhaps without the Rust of ";
/// Said of a report on real inputs that is there and says nothing.
pub(crate) const UNREADABLE: &str = "its record could not be read";

/// Where `made` says a report, or a result, was made, after its name.
pub(crate) fn from_where(made: Made) -> String {
    match made {
        Made::Here => "was made on this computer".into(),
        Made::CameWith => CAME.into(),
        Made::NotKnown => format!("is {NOT_KNOWN}"),
    }
}

/// What a check of the whole program is worth today, in one word: what the
/// exported README's tick goes by, and, of the project's own tests, its count of
/// what the checks found. Of the check on real inputs that count reads the
/// report's own ([`crate::reach::differences`]): a program that did not link is a
/// [`Worth::Finding`], and is not counted there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Worth {
    /// Made on this computer, with the pieces' Rust and the suite's text, or the
    /// files beside the inputs, as they are now; it compared or ran something and
    /// found nothing; and its record does not say, nor leave open, that an
    /// accepted piece's C was in the program.
    Clean,
    /// Made on this computer, and it found something: `older` when something the
    /// status can see is different now.
    Finding {
        /// Something it was made of is different now.
        older: bool,
    },
    /// Not known to have been made here, or known not to: nothing it found is
    /// told.
    Elsewhere,
    /// Any other: no result, one that says nothing of the Rust, one of other
    /// Rust than today's.
    Other,
}

/// What is said of one check of the whole program, in its parts: the status's
/// line and the exported README's words are both made of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// The suite, its name as it is shown; `None` for the check on real inputs
    /// and for what is said of the whole report of own tests.
    pub suite: Option<String>,
    /// What is said, but for `program` and `without`.
    pub what: String,
    /// Of a check on real inputs that is of what is there now, the program that
    /// was compared: its day and how much of it was Rust. It is said after
    /// `what`, then `without`, and that the pieces' Rust is the same since.
    pub program: Option<String>,
    /// Where `program` stands: ", without the Rust of …" or ", perhaps without
    /// the Rust of …", the accepted pieces whose C was, or may have been, in that
    /// program; empty when there is none.
    pub without: String,
    /// What the status's line ends with: the command that helps, or the report's
    /// path.
    pub after: Option<String>,
    /// What it is worth.
    pub worth: Worth,
}

impl Said {
    fn new(what: String, after: Option<String>, worth: Worth) -> Said {
        Said {
            suite: None,
            what,
            program: None,
            without: String::new(),
            after,
            worth,
        }
    }

    /// All that is said, without the suite, the command and the path.
    pub fn words(&self) -> String {
        match &self.program {
            Some(program) => {
                format!("{} {program}{}{}", self.what, self.without, since_then(&[]))
            }
            None => self.what.clone(),
        }
    }

    /// The status's line, `of` being the check.
    fn line(&self, of: &str) -> String {
        let suite = (self.suite.as_ref()).map_or_else(String::new, |name| format!("{name}: "));
        let after = (self.after.as_ref()).map_or_else(String::new, |after| format!(": {after}"));
        format!("{of}: {suite}{}{after}", self.words())
    }
}

/// The lines on both checks, each only when its report is there. `lookup` is
/// the reading of the pieces the caller made: a crate it hashed already is not
/// hashed again, and nothing is hashed when neither report is there.
pub fn whole_check_lines(ctx: &TargetContext, lookup: &Lookup<'_>) -> Vec<String> {
    let ledger = Ledger::of(ctx);
    let there = |path| std::fs::symlink_metadata(path).is_ok();
    if !there(ic::report_path(&ledger)) && !there(ot::report_path(&ledger)) {
        return Vec::new();
    }
    let now = ic::pieces_now_in(ctx, lookup);
    let start = (lookup.plan().units.iter()).find(|u| crate::program::is_program_unit(u));
    let (rel, tool) = (ctx.ledger_rel(), ctx.tool.as_deref());
    let real = real_inputs_line(&ic::today(ctx, &now), start.map(|u| &*u.id), &rel, tool);
    let own = own_tests_lines(&ot::today(ctx, &now), &rel, tool);
    real.into_iter().chain(own).collect()
}

/// The line on the check on many real inputs ([`real_inputs_said`]); `None`
/// without a report.
pub fn real_inputs_line(
    today: &ic::Today,
    start: Option<&str>,
    ledger_rel: &str,
    tool: Option<&str>,
) -> Option<String> {
    let said = real_inputs_said(today, start, ledger_rel, tool)?;
    Some(said.line("real inputs"))
}

/// What is said of the check on many real inputs; `None` without a report:
/// `<result> (<day> UTC[; <pieces>]); <since>`, or, of an old one that is no
/// finding, `its last result (<day> UTC) is from before <what is different>`.
/// `start` is the plan's piece holding the program's start, `ledger_rel` the
/// ledger from the project's folder, `tool` the mapped tool open.
pub fn real_inputs_said(
    today: &ic::Today,
    start: Option<&str>,
    ledger_rel: &str,
    tool: Option<&str>,
) -> Option<Said> {
    let again = Some(command_line(INPUTS, tool));
    let read = match today {
        ic::Today::None => return None,
        ic::Today::Unreadable => {
            let path = format!("{ledger_rel}/{}", ic::REPORT_FILE);
            return Some(Said::new(UNREADABLE.into(), Some(path), Worth::Other));
        }
        ic::Today::Read(read) => read,
    };
    let elsewhere = |from| {
        Some(Said::new(
            format!("a report {from}"),
            again.clone(),
            Worth::Elsewhere,
        ))
    };
    match read.made {
        Made::CameWith => return elsewhere(CAME),
        Made::NotKnown => return elsewhere(NOT_KNOWN),
        Made::Here => {}
    }
    let report = &read.report;
    let changed = changes(&read.since, SuiteText::Same, read.files);
    let day = day(&report.ran_at);
    let finding = report.mixed_link.is_some() || report.counts.different > 0;
    if !changed.is_empty() && !finding {
        return Some(Said::new(from_before(&day, &changed), again, Worth::Other));
    }
    let nothing = ic::nothing_compared(report);
    let result = match nothing {
        Some(words) => words.to_string(),
        None => crate::export::real_inputs_result(report, changed.is_empty()),
    };
    let what = safe_line(&result);
    let (program, without) = of_program(report, start, &day);
    if !changed.is_empty() {
        let what = format!("{what} {program}{without}{}", since_then(&changed));
        return Some(Said::new(what, again, Worth::Finding { older: true }));
    }
    let worth = match nothing {
        _ if finding => Worth::Finding { older: false },
        Some(_) => Worth::Other,
        // Its C was in that program, or the record leaves that open.
        None if !without.is_empty() => Worth::Other,
        None => Worth::Clean,
    };
    Some(Said {
        program: Some(program),
        without,
        // Nothing new to be told by it while all is the same.
        ..Said::new(what, again.filter(|_| nothing.is_some()), worth)
    })
}

/// What the status can see to be different since a report on real inputs, as
/// its line says it; `None` when that is nothing.
pub(crate) fn real_inputs_changed(read: &ic::ReportToday) -> Option<String> {
    let changed = changes(&read.since, SuiteText::Same, read.files);
    (!changed.is_empty()).then(|| list(&changed))
}

/// Whether the report on many real inputs stands for that check when a run of
/// the whole plan comes to it: `harness run`'s one rule, and the cockpit's. It
/// does when it was made on this computer, of the program and the files beside
/// its inputs as they are, holds no difference, and does not leave open that an
/// accepted piece's C was in that program. Whether a run could be compared is
/// not looked at here. Else the check is made; `Err(Some(why))` says why again,
/// of a report that is up to date and holds no difference.
pub fn real_inputs_stand(today: &ic::Today, start: Option<&str>) -> Result<(), Option<String>> {
    let ic::Today::Read(read) = today else {
        return Err(None);
    };
    if read.state != ic::State::Fresh || !read.report.agrees() {
        return Err(None);
    }
    Err(Some(match read.made {
        Made::CameWith => format!("its report {CAME}, so it is made again here"),
        Made::NotKnown => format!("its report is {NOT_KNOWN}, so it is made again"),
        Made::Here => match perhaps_in_c(&read.report, start) {
            None => return Ok(()),
            Some(c) => {
                format!("its report is of a program {PERHAPS}{c}, so it is made again")
            }
        },
    }))
}

/// Why a run of the whole plan does not write the finished program
/// ([`holds_the_write_back`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldBack {
    /// The check on many real inputs compared nothing: its words
    /// ([`crate::inputs_check::nothing_compared`]).
    NothingCompared(&'static str),
    /// The project's own tests found something: its words
    /// ([`crate::reach::own_tests_found`]).
    OwnTests(String),
}

/// What holds the write of the finished program back at the end of a run of the
/// whole plan: the one rule of `harness run`, of the cockpit's run and of its
/// dialog that writes the program by hand, which says it and writes all the
/// same. Nothing does where it is empty.
///
/// `report` is the report on many real inputs, when it is of what is there now
/// and was made on this computer; an older one, one from elsewhere and none at
/// all are the caller's to say. A difference and a program that did not link are
/// not here: each stops a run by itself. Of the project's own tests an older
/// finding counts too, and one from elsewhere does not.
pub fn holds_the_write_back(
    report: Option<&ic::Report>,
    own: &crate::reach::OwnTests,
) -> Vec<HeldBack> {
    let nothing = report.and_then(ic::nothing_compared);
    let found = crate::reach::own_tests_found(own);
    let nothing = nothing.map(HeldBack::NothingCompared);
    nothing
        .into_iter()
        .chain(found.map(HeldBack::OwnTests))
        .collect()
}

/// The accepted pieces a report marks as C where the mark leaves open whether
/// their Rust was in the program: the one cargo built (the piece holding the
/// program's start is among its own), in an older report ([`Piece::in_use`]).
fn perhaps_in_c(report: &ic::Report, start: Option<&str>) -> Option<String> {
    let cargo_built = report.pieces.iter().any(|p| start == Some(&p.unit));
    in_c(&report.pieces).filter(|_| cargo_built)
}

/// "(<day>; 3 of 10 pieces in Rust)" and ", without the Rust of …": the program
/// that was compared. No more than the day for one that did not link: there was
/// no program, and the C marked beside a piece may be what its Rust not building
/// came to.
fn of_program(report: &ic::Report, start: Option<&str>, day: &str) -> (String, String) {
    if report.mixed_link.is_some() {
        return (format!("({day})"), String::new());
    }
    let dated = |pieces| dated(day, pieces);
    // What stands there of a piece does not tell whether its Rust was in the
    // program, so neither is it known how many were.
    if let Some(c) = perhaps_in_c(report, start) {
        return (dated(None), format!(", {PERHAPS}{c}"));
    }
    let without = in_c(&report.pieces).map(|c| format!(", without the Rust of {c}"));
    (dated(report.counted()), without.unwrap_or_default())
}

/// "(<day>; 3 of 10 pieces in Rust)", as the check's own words count them.
/// Those that stayed C did so then: whether they do now is not looked at.
fn dated(day: &str, pieces: Option<Pieces>) -> String {
    match pieces {
        Some(pieces) => format!("({day}; {})", pieces.words(["stayed"; 2])),
        None => format!("({day})"),
    }
}

/// An old result that is no finding: it was of other Rust, or of another
/// suite, and its outcome is not said.
fn from_before(day: &str, changed: &[String]) -> String {
    format!("its last result ({day}) is from before {}", list(changed))
}

/// The lines on the project's own tests ([`own_tests_said`]), none without a
/// report.
pub fn own_tests_lines(today: &ot::Today, ledger_rel: &str, tool: Option<&str>) -> Vec<String> {
    let said = own_tests_said(today, ledger_rel, tool);
    said.iter().map(|s| s.line("own tests")).collect()
}

/// What is said of the project's own tests, nothing without a report: of each
/// suite of the person's file, in its order, then of each result of a suite the
/// file no longer has. `ledger_rel` and `tool` as for [`real_inputs_said`].
pub fn own_tests_said(today: &ot::Today, ledger_rel: &str, tool: Option<&str>) -> Vec<Said> {
    let whole = |what: &str| {
        let path = format!("{ledger_rel}/{}/{}", ot::DIR, ot::REPORT_FILE);
        vec![Said::new(what.into(), Some(path), Worth::Other)]
    };
    match today {
        ot::Today::None => Vec::new(),
        ot::Today::Unreadable => whole("the report cannot be read"),
        ot::Today::Newer => whole("the report is of a newer version than this harness reads"),
        ot::Today::Read(read) => suites_said(read, tool),
    }
}

/// Said while the person's file of suites cannot be read.
pub(crate) fn suites_unreadable() -> String {
    format!("{} cannot be read", ot::SUITES_FILE)
}

fn suites_said(read: &ot::ReportToday, tool: Option<&str>) -> Vec<Said> {
    let every = command_line(OWN, tool);
    let mut said = Vec::new();
    match &read.in_file {
        // The command says where the file is wrong, and runs no suite.
        None => {
            said.push(Said::new(suites_unreadable(), Some(every), Worth::Other));
            for s in &read.suites {
                said.push(suite_said(s, &s.report.suite.name, None));
            }
        }
        Some(names) => {
            for name in names {
                let one = command_line(&format!("{OWN} --suite {name}"), tool);
                let is = |s: &&SuiteToday| s.report.suite.name.eq_ignore_ascii_case(name);
                said.push(match read.suites.iter().find(is) {
                    Some(s) => suite_said(s, name, Some(one)),
                    None => Said {
                        suite: Some(shown(name)),
                        ..Said::new("no result yet".into(), Some(one), Worth::Other)
                    },
                });
            }
            // A run of every suite takes these out; with none in the file
            // there is no such run.
            let every = (!names.is_empty()).then_some(every);
            for s in read.suites.iter().filter(|s| s.text == SuiteText::Gone) {
                said.push(suite_said(s, &s.report.suite.name, every.clone()));
            }
        }
    }
    if read.suites.is_empty() && said.is_empty() {
        said.push(Said::new(
            "the report holds no result".into(),
            None,
            Worth::Other,
        ));
    }
    said
}

/// What is said of one suite, called `name`, and its last result: this table.
/// `again` is the command that would run it, or take its result out of the
/// report. It stands at the end, unless all is as it was and it would tell
/// nothing new: the outcome says something of the Rust, or no piece is in
/// Rust.
///
/// | The result | What is said |
/// |---|---|
/// | made elsewhere | that, and nothing it found |
/// | as it was: the pieces' Rust and the suite are the same now | the outcome, now |
/// | a finding, and something is different now | the outcome, then; what is different |
/// | any other, and something is different now | no outcome; its day; what is different |
/// | any other of a suite that is gone, nothing else different | no outcome; its day |
/// | the file cannot be read, the pieces' Rust the same now | the outcome, then |
fn suite_said(s: &SuiteToday, name: &str, again: Option<String>) -> Said {
    let ended = s.report.outcome;
    let day = day(&s.report.ran_at);
    let changed = changes(&s.since, s.text, FilesSince::default());
    let same = match says_of_the_rust(ended) {
        true => since_then(&[]),
        false => String::new(),
    };
    let mut asks = true;
    let what = match (s.made, s.text) {
        (Made::CameWith | Made::NotKnown, _) => format!("its result {}", from_where(s.made)),
        (Made::Here, SuiteText::Same) if changed.is_empty() => {
            let ready = ended == Outcome::NothingInRust && s.report.accepted.is_empty();
            asks = !says_of_the_rust(ended) && !ready;
            format!("{}{same}", outcome(s, &day, true))
        }
        (Made::Here, _) if ended == Outcome::RustDoesNotPass => {
            format!("{}{}", outcome(s, &day, false), since_then(&changed))
        }
        (Made::Here, SuiteText::NotKnown) if changed.is_empty() => {
            format!("{}{same}", outcome(s, &day, false))
        }
        (Made::Here, _) if changed.is_empty() => format!("its last result is of {day}"),
        (Made::Here, _) => from_before(&day, &changed),
    };
    let worth = match (s.made, ended) {
        (Made::CameWith | Made::NotKnown, _) => Worth::Elsewhere,
        (Made::Here, Outcome::RustDoesNotPass) => Worth::Finding {
            older: !changed.is_empty(),
        },
        (Made::Here, Outcome::Passes)
            if changed.is_empty()
                && s.text == SuiteText::Same
                && in_c(&s.report.accepted).is_none() =>
        {
            Worth::Clean
        }
        (Made::Here, _) => Worth::Other,
    };
    let first = match s.text {
        SuiteText::Gone => format!("gone from {}; ", ot::SUITES_FILE),
        _ => String::new(),
    };
    Said {
        suite: Some(shown(name)),
        ..Said::new(format!("{first}{what}"), again.filter(|_| asks), worth)
    }
}

/// Whether this outcome says something of the Rust.
fn says_of_the_rust(outcome: Outcome) -> bool {
    matches!(outcome, Outcome::Passes | Outcome::RustDoesNotPass)
}

/// What the result came to, with its day and, where it came as far as the
/// program with the Rust, that program: as it is (`now`), or as it was.
fn outcome(s: &SuiteToday, day: &str, now: bool) -> String {
    let is = |now_words: &'static str, then: &'static str| if now { now_words } else { then };
    let (passes, does) = (is("passes", "passed"), is("does", "did"));
    let c = in_c(&s.report.accepted);
    let program = dated(day, Some(s.report.counted()));
    let no_word = |how: String| format!("{how} ({day}), so nothing is said of the Rust");
    match s.report.outcome {
        Outcome::Passes => match c {
            None => format!("{passes} {program}"),
            Some(pieces) => format!("{passes} without the Rust of {pieces} {program}"),
        },
        Outcome::RustDoesNotPass => match c {
            None => format!("{does} not pass with the Rust {program}"),
            Some(pieces) => {
                format!("{does} not pass with the Rust, without that of {pieces} {program}")
            }
        },
        Outcome::NothingInRust => match c {
            None => format!(
                "{} ready, with no piece in Rust{} ({day})",
                is("is", "was"),
                is(" yet", "")
            ),
            Some(pieces) => format!(
                "{} ready, and the Rust of {pieces} was not in the program ({day}), so nothing \
                 is said of it",
                is("is", "was")
            ),
        },
        Outcome::CDoesNotPass => no_word(format!("{does} not pass with the C")),
        Outcome::StandInPasses => no_word(format!("{passes} with a program that only fails")),
        Outcome::StandInOutOfTime => {
            no_word("had not ended with a program that only fails when its time was up".into())
        }
        Outcome::NotPrepared => no_word("could not be prepared".into()),
        Outcome::OutOfTime => no_word("had not ended with the C when its time was up".into()),
        Outcome::NotStarted => no_word("could not be started".into()),
    }
}

/// What the tool can see to be different now, each with its number: what became
/// of the pieces in Rust, of the suite's text, and of the files to stand
/// beside the inputs.
fn changes(since: &Since, text: SuiteText, files: FilesSince) -> Vec<String> {
    let pieces = |n: usize| format!("{n} piece{}", if n == 1 { "" } else { "s" });
    let mut said = Vec::new();
    if since.changed > 0 {
        said.push(format!("the Rust of {} changed", pieces(since.changed)));
    }
    if since.came > 0 {
        said.push(format!("{} came into Rust", pieces(since.came)));
    }
    if since.left > 0 {
        said.push(format!("{} left Rust", pieces(since.left)));
    }
    if since.only_order {
        said.push("the plan's order changed".into());
    }
    if text == SuiteText::Changed {
        said.push(format!("the suite changed in {}", ot::SUITES_FILE));
    }
    // A way whose file could not be used was not run: no file stood there.
    for (n, became) in [
        (files.changed, "changed"),
        (files.gone, "went missing"),
        (files.unusable, "became unusable"),
        (files.usable, "became usable"),
    ] {
        if n > 0 {
            let s = if n == 1 { "" } else { "s" };
            said.push(format!("{n} file{s} to stand beside the inputs {became}"));
        }
    }
    said
}

/// What is different since the result, after it.
fn since_then(changed: &[String]) -> String {
    match changed {
        [] => "; the pieces' Rust is the same since".into(),
        several => format!("; since then {}", list(several)),
    }
}

/// "a", "a and b", "a, b and c".
fn list(words: &[String]) -> String {
    match words {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

/// The day of a time, which is UTC's and not always this computer's; "no
/// date" for a text that is no time as the reports write them.
fn day(at: &str) -> String {
    match crate::ledger::utc_secs(at).and_then(|_| at.get(..10)) {
        Some(day) => format!("{day} UTC"),
        None => "no date".into(),
    }
}

/// The first [`NAME_CHARS`] characters of `name`, as a line shows it.
fn shown(name: &str) -> String {
    let mut out: String = safe_line(name).chars().take(NAME_CHARS).collect();
    if name.chars().count() > NAME_CHARS {
        out.push('…');
    }
    out
}

/// The pieces of `pieces`, all accepted in Rust, whose C was in the program:
/// by name, at most [`MAX_NAMED`] and then how many more; `None` without one.
fn in_c(pieces: &[Piece]) -> Option<String> {
    let c = pieces.iter().filter(|p| p.in_use != "rust");
    let mut names: Vec<String> = c.map(|p| shown(&p.unit)).collect();
    if names.len() > MAX_NAMED {
        let more = names.split_off(MAX_NAMED).len();
        names.push(format!("{more} more"));
    }
    (!names.is_empty()).then(|| list(&names))
}

#[cfg(test)]
mod tests;
