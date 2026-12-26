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
//! the whole program").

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
/// `<result> (<day> UTC[; <pieces>]); <since>[: <command>]`, or, of an old one
/// that is no finding, `its last result (<day> UTC) is from before <what is
/// different>: <command>`. `start` is the plan's piece holding the program's
/// start, `ledger_rel` the ledger from the project's folder, `tool` the mapped
/// tool open.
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
                let changed = changes(&read.since, SuiteText::Same, read.files);
                let day = day(&report.ran_at);
                let finding = report.mixed_link.is_some() || report.counts.different > 0;
                if !changed.is_empty() && !finding {
                    format!("{}: {again}", from_before(&day, &changed))
                } else {
                    let nothing = ic::nothing_compared(report);
                    let result = match nothing {
                        Some(words) => words.to_string(),
                        None => crate::export::real_inputs_result(report, changed.is_empty()),
                    };
                    // Nothing new to be told by it while all is the same.
                    let again = match changed.is_empty() && nothing.is_none() {
                        true => String::new(),
                        false => format!(": {again}"),
                    };
                    format!(
                        "{} {}{}{again}",
                        safe_line(&result),
                        of_program(report, start, &day),
                        since_then(&changed)
                    )
                }
            }
        },
    };
    Some(format!("real inputs: {said}"))
}

/// "(<day>; 3 of 10 pieces in Rust), without the Rust of …": the program that
/// was compared. No more than the day for one that did not link: there was no
/// program, and the C marked beside a piece may be what its Rust not building
/// came to.
fn of_program(report: &ic::Report, start: Option<&str>, day: &str) -> String {
    if report.mixed_link.is_some() {
        return format!("({day})");
    }
    // The program cargo built, in an older report: what stands there of a
    // piece does not tell whether its Rust was in it ([`Piece::in_use`]), so
    // neither is it known how many were.
    let doubt = report.pieces.iter().any(|p| start == Some(&p.unit));
    let dated = |pieces| dated(day, pieces);
    match in_c(&report.pieces) {
        None => dated(report.counted()),
        Some(c) if doubt => format!("{}, perhaps without the Rust of {c}", dated(None)),
        Some(c) => format!("{}, without the Rust of {c}", dated(report.counted())),
    }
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
fn suite_said(s: &SuiteToday, name: &str, again: Option<&str>) -> String {
    let ended = s.report.outcome;
    let day = day(&s.report.ran_at);
    let changed = changes(&s.since, s.text, FilesSince::default());
    let same = match says_of_the_rust(ended) {
        true => since_then(&[]),
        false => String::new(),
    };
    let mut asks = true;
    let said = match (s.made, s.text) {
        (Made::CameWith, _) => format!("its result {CAME}"),
        (Made::NotKnown, _) => format!("its result is {NOT_KNOWN}"),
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
    let first = match s.text {
        SuiteText::Gone => format!("gone from {}; ", ot::SUITES_FILE),
        _ => String::new(),
    };
    let again = again.filter(|_| asks);
    let again = again.map_or_else(String::new, |again| format!(": {again}"));
    format!("{}: {first}{said}{again}", shown(name))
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
        said.push(ORDER_CHANGED.into());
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
