//! The lines of `harness state status` on the checks of the whole program:
//! one on many real inputs ([`crate::inputs_check`]) and one for each suite of
//! the project's own tests ([`crate::own_tests`]). Each is made from the
//! check's own report and what is on disk today. It says in full what those
//! hold, and no more: what was found, its day, which pieces' C was in the
//! program, and everything that is different now. No word is chosen by the
//! room there is (docs/SCHEMAS.md "What the status says of the two checks of
//! the whole program").

use crate::adopt::Made;
use crate::deps::Lookup;
use crate::inputs_check::{self as ic, Piece, Since};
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

/// The line on the check on many real inputs; `None` without a report:
/// `<result> (<day> UTC)[, <pieces>]; <since>[: <command>]`. `start` is the
/// plan's piece holding the program's start, `ledger_rel` the ledger from the
/// project's folder, `tool` the mapped tool open.
pub fn real_inputs_line(
    today: &ic::Today,
    start: Option<&str>,
    ledger_rel: &str,
    tool: Option<&str>,
) -> Option<String> {
    let again = command_line(INPUTS, tool);
    let said = match today {
        ic::Today::None => return None,
        ic::Today::Unreadable => {
            let path = format!("{ledger_rel}/{}", ic::REPORT_FILE);
            format!("its record could not be read: {path}")
        }
        ic::Today::Read(read) => match read.made {
            Made::CameWith => format!("a report {CAME}: {again}"),
            Made::NotKnown => format!("a report {NOT_KNOWN}: {again}"),
            Made::Here => {
                let report = &read.report;
                let changed = changes(&read.since, SuiteText::Same, read.other_files);
                let now = changed.is_empty();
                let result = match ic::nothing_compared(report) {
                    Some(words) => words.to_string(),
                    None => crate::export::real_inputs_result(report, now),
                };
                let again = if now {
                    String::new()
                } else {
                    format!(": {again}")
                };
                format!(
                    "{} ({}){}{}{again}",
                    safe_line(&result),
                    day(&report.ran_at),
                    without(report, start),
                    since_then(&changed)
                )
            }
        },
    };
    Some(format!("real inputs: {said}"))
}

/// ", without the Rust of …": the pieces whose C was in the program that was
/// compared. Nothing for one that did not link: there the C marked beside a
/// piece may be what its Rust not building came to.
fn without(report: &ic::Report, start: Option<&str>) -> String {
    if report.mixed_link.is_some() {
        return String::new();
    }
    // The program cargo built, in an older report: what stands there of a
    // piece does not tell whether its Rust was in it ([`Piece::in_use`]).
    let doubt = report.pieces.iter().any(|p| start == Some(&p.unit));
    match in_c(&report.pieces) {
        None => String::new(),
        Some(pieces) if doubt => format!(", perhaps without the Rust of {pieces}"),
        Some(pieces) => format!(", without the Rust of {pieces}"),
    }
}

/// The lines on the project's own tests, none without a report: one for each
/// suite of the person's file, in its order, then one for each result of a
/// suite the file no longer has. `ledger_rel` and `tool` as for
/// [`real_inputs_line`].
pub fn own_tests_lines(today: &ot::Today, ledger_rel: &str, tool: Option<&str>) -> Vec<String> {
    let path = || format!("{ledger_rel}/{}/{}", ot::DIR, ot::REPORT_FILE);
    let said = match today {
        ot::Today::None => Vec::new(),
        ot::Today::Unreadable => vec![format!("the report cannot be read: {}", path())],
        ot::Today::Newer => vec![format!(
            "the report is of a newer version than this harness reads: {}",
            path()
        )],
        ot::Today::Read(read) => suites_said(read, tool),
    };
    said.iter().map(|s| format!("own tests: {s}")).collect()
}

fn suites_said(read: &ot::ReportToday, tool: Option<&str>) -> Vec<String> {
    let every = command_line(OWN, tool);
    let mut said = Vec::new();
    match &read.in_file {
        // The command says where the file is wrong, and runs no suite.
        None => {
            said.push(format!("{} cannot be read: {every}", ot::SUITES_FILE));
            for s in &read.suites {
                said.push(suite_said(s, &s.report.suite.name, None));
            }
        }
        Some(names) => {
            for name in names {
                let one = command_line(&format!("{OWN} --suite {name}"), tool);
                let is = |s: &&SuiteToday| s.report.suite.name.eq_ignore_ascii_case(name);
                match read.suites.iter().find(is) {
                    Some(s) => said.push(suite_said(s, name, Some(&one))),
                    None => said.push(format!("{}: no result yet: {one}", shown(name))),
                }
            }
            // A run of every suite takes these out; with none in the file
            // there is no such run.
            let every = (!names.is_empty()).then_some(&*every);
            for s in read.suites.iter().filter(|s| s.text == SuiteText::Gone) {
                said.push(suite_said(s, &s.report.suite.name, every));
            }
        }
    }
    if read.suites.is_empty() && said.is_empty() {
        said.push("the report holds no result".into());
    }
    said
}

/// What is said of one suite, called `name`, and its last result: this table.
/// `again` is the command that would run it, or take its result out of the
/// report; it stands at the end where that would tell something or clear the
/// line.
///
/// | The result | What is said |
/// |---|---|
/// | made elsewhere | that, and nothing it found |
/// | as it was: the pieces' Rust and the suite are the same now | the outcome, now |
/// | a finding, and something is different now | the outcome, then; what is different |
/// | any other, and something is different now | no outcome; its day; what is different |
/// | any other of a suite that is gone, nothing else different | no outcome; its day |
/// | the file cannot be read, the pieces' Rust the same now | the outcome, then |
fn suite_said(s: &SuiteToday, name: &str, again: Option<&str>) -> String {
    let gone = s.text == SuiteText::Gone;
    let finding = s.report.outcome == Outcome::RustDoesNotPass;
    let day = day(&s.report.ran_at);
    let changed = changes(&s.since, s.text, 0);
    let same = match says_of_the_rust(s.report.outcome) {
        true => since_then(&[]),
        false => String::new(),
    };
    let (said, asks) = match (s.made, s.text) {
        (Made::CameWith, _) => (format!("its result {CAME}"), true),
        (Made::NotKnown, _) => (format!("its result is {NOT_KNOWN}"), true),
        (Made::Here, SuiteText::Same) if changed.is_empty() => {
            let ready = s.report.outcome == Outcome::NothingInRust && s.report.accepted.is_empty();
            let asks = !says_of_the_rust(s.report.outcome) && !ready;
            (format!("{}{same}", outcome(s, &day, true)), asks)
        }
        (Made::Here, _) if finding => {
            let then = outcome(s, &day, false);
            (format!("{then}{}", since_then(&changed)), true)
        }
        (Made::Here, SuiteText::NotKnown) if changed.is_empty() => {
            (format!("{}{same}", outcome(s, &day, false)), true)
        }
        (Made::Here, _) => {
            let without = match c_in_the_program(s) {
                Some(pieces) => format!(", without the Rust of {pieces}"),
                None => String::new(),
            };
            let last = match (changed.as_slice(), without.as_str()) {
                ([], _) => format!("its last result is of {day}{without}"),
                (_, "") => format!("its last result ({day}) is from before {}", list(&changed)),
                _ => format!(
                    "its last result ({day}){without}, is from before {}",
                    list(&changed)
                ),
            };
            (last, !gone)
        }
    };
    let first = match gone {
        true => format!("gone from {}; ", ot::SUITES_FILE),
        false => String::new(),
    };
    let again = again.filter(|_| asks);
    let again = again.map_or_else(String::new, |again| format!(": {again}"));
    format!("{}: {first}{said}{again}", shown(name))
}

/// Whether this outcome says something of the Rust.
fn says_of_the_rust(outcome: Outcome) -> bool {
    matches!(outcome, Outcome::Passes | Outcome::RustDoesNotPass)
}

/// The pieces whose C was in the program as it stood, for a result that came
/// as far as that program: the others are of the C, or of the stand-in.
fn c_in_the_program(s: &SuiteToday) -> Option<String> {
    let program = says_of_the_rust(s.report.outcome) || s.report.outcome == Outcome::NothingInRust;
    program.then(|| in_c(&s.report.accepted)).flatten()
}

/// What the result came to, with its day: as it is (`now`), or as it was.
fn outcome(s: &SuiteToday, day: &str, now: bool) -> String {
    let is = |now_words: &'static str, then: &'static str| if now { now_words } else { then };
    let (passes, does) = (is("passes", "passed"), is("does", "did"));
    let c = c_in_the_program(s);
    let no_word = |how: String| format!("{how} ({day}), so nothing is said of the Rust");
    match s.report.outcome {
        Outcome::Passes => match c {
            None => format!("{passes} ({day})"),
            Some(pieces) => format!("{passes} without the Rust of {pieces} ({day})"),
        },
        Outcome::RustDoesNotPass => match c {
            None => format!("{does} not pass with the Rust ({day})"),
            Some(pieces) => {
                format!("{does} not pass with the Rust, without that of {pieces} ({day})")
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

/// Everything that is different now, each with its number: what became of the
/// pieces in Rust, of the suite's text, and of the files put beside the inputs
/// (`files` of them are not as they were).
fn changes(since: &Since, text: SuiteText, files: usize) -> Vec<String> {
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
        said.push(ORDER_CHANGED.into());
    }
    if text == SuiteText::Changed {
        said.push(format!("the suite changed in {}", ot::SUITES_FILE));
    }
    match files {
        0 => {}
        1 => said.push("1 file put beside the inputs changed or is gone".into()),
        n => said.push(format!(
            "{n} files put beside the inputs changed or are gone"
        )),
    }
    said
}

const ORDER_CHANGED: &str = "the plan's order changed";

/// What is different since the result, after it.
fn since_then(changed: &[String]) -> String {
    match changed {
        [] => "; the pieces' Rust is the same since".into(),
        [one] if one == ORDER_CHANGED => format!("; since then only {one}"),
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

/// The day of a time, which is UTC's and not always this computer's.
fn day(at: &str) -> String {
    match at.get(..10) {
        Some(day) => format!("{} UTC", safe_line(day)),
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

/// The pieces of `pieces` whose C was in the program, by name, at most
/// [`MAX_NAMED`] and then how many more; `None` without one.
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
