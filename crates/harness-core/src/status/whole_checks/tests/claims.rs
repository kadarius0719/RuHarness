//! Every word a line says is true, and nothing it has to say is left out.
//!
//! A line on own tests speaks of one result. [`OWN_CLAIMS`] holds every phrase
//! such a line may hold, each with what has to be so for it, its tense too; a
//! word no claim knows fails. [`hold_own`] then asks that the line is full: the
//! day, how many pieces were in Rust, the accepted ones whose C was used, what
//! is different now, what it came to where that is told, the command.
//! [`REAL_CLAIMS`] and [`hold_real`] do the same for real inputs.
//!
//! The rows of the exported README's table are made of the same parts
//! ([`Said`]). [`own_tick`] and [`real_tick`] say when one may have a tick; over
//! the same grids [`hold_row`] asks that it has one exactly then, and that the
//! row says what the line says, without the command: on real inputs that are of
//! what is there now, without the day, the count of the pieces in Rust and that
//! it is the same since; the pieces whose C was in the program stay.
//!
//! The grids hold every way one result can end, every way the pieces in Rust
//! and the suite's text can have become others, every place it can be from,
//! with and without a suite in the file, a count of the pieces and `--tool`.
//! The files beside the inputs are held in seven mixtures, not in every one;
//! the numbers, the names and the forms of the command are examples. A
//! `ran_at` that is no time is in no grid: a test by hand holds it
//! (`what_is_no_time_has_no_day`).

use super::*;
use crate::export::{own_tests_rows, real_inputs_row};
use crate::features::Sample;
use crate::reach::{OwnTests, RealInputs};
use std::path::Path;

/// Words a line may say of `T`, and when: `holds` is given the result, all
/// that is said of it, and the words.
struct Claim<T> {
    words: &'static str,
    holds: fn(&T, &str, &str) -> bool,
}

const fn claim<T>(words: &'static str, holds: fn(&T, &str, &str) -> bool) -> Claim<T> {
    Claim { words, holds }
}

/// Holds `said` against `claims`, in their order (one that holds another's
/// words stands before it). A word or a number that is in none of them, nor
/// `known`, is an error.
fn hold_claims<T>(claims: &[Claim<T>], of: &T, said: &str, known: &[String]) -> Result<(), String> {
    let mut left = said.to_string();
    for c in claims {
        while left.contains(c.words) {
            if !(c.holds)(of, said, c.words) {
                return Err(format!("\"{}\" does not hold", c.words));
            }
            left = left.replacen(c.words, " | ", 1);
        }
    }
    let part = |c: char| !(c.is_alphanumeric() || "-…,".contains(c));
    let words = left.split(part).map(|w| w.trim_matches(','));
    let plain = ["", "a", "and", "in", "is", "more", "of", "UTC"];
    match (words.into_iter()).find(|w| !plain.contains(w) && !known.iter().any(|k| k == w)) {
        Some(word) => Err(format!("no claim is known for \"{word}\"")),
        None => Ok(()),
    }
}

/// The number right before `words`.
fn number(said: &str, words: &str) -> Option<usize> {
    let before = said.split_once(words)?.0;
    let last = before.split_whitespace().last()?;
    let last = last.trim_start_matches('(');
    last.replace(',', "").parse().ok()
}

/// Holds a row of the README's table on `check` to `cell`, and its tick to
/// `tick`.
fn hold_row(row: &str, check: &str, cell: &str, tick: bool) -> Result<(), String> {
    let mark = if tick { "✓" } else { " " };
    match row == format!("| {mark} | {check} | {cell} |\n") {
        true => Ok(()),
        false => Err(format!("the row is {row}")),
    }
}

/// The line without its beginning and the command, if one is to stand there.
fn body<'a>(line: &'a str, start: &str, command: Option<&str>) -> &'a str {
    let said = line.strip_prefix(start).expect("its beginning");
    let end = command.map_or_else(String::new, |command| format!(": {command}"));
    said.strip_suffix(&end).expect("its command")
}

fn has(said: &str, words: &str) -> Result<(), String> {
    match said.contains(words) {
        true => Ok(()),
        false => Err(format!("\"{words}\" is left out")),
    }
}

/// The names of the pieces whose C was in the program.
fn marked(pieces: &[Piece]) -> Vec<&str> {
    let c = pieces.iter().filter(|p| p.in_use == "c");
    c.map(|p| p.unit.as_str()).collect()
}

/// How they are named: all of them, or six and how many more.
fn named(c: &[&str]) -> String {
    match c {
        [] => panic!("no piece"),
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c, d, e, f, more @ ..] if !more.is_empty() => {
            format!("{a}, {b}, {c}, {d}, {e}, {f} and {} more", more.len())
        }
        several => panic!("{several:?}: not in the grid"),
    }
}

/// "1 of 10 pieces in Rust; 2 more stayed C", counted here from the record.
fn in_rust(pieces: &[Piece], of: usize, stay_c: usize) -> String {
    let n = pieces.iter().filter(|p| p.in_use == "rust").count();
    let s = if of == 1 { "" } else { "s" };
    let more = match stay_c {
        0 => String::new(),
        n => format!("; {n} more stayed C"),
    };
    format!("{n} of {of} piece{s} in Rust{more}")
}

/// Everything that is different now, each with its number.
fn different(since: &Since, text: SuiteText, files: FilesSince) -> Vec<String> {
    let s = |n: usize| if n == 1 { "" } else { "s" };
    let Since {
        changed,
        came,
        left,
        only_order,
    } = *since;
    let FilesSince {
        changed: other,
        gone,
        unusable,
        usable,
    } = files;
    let beside = |n: usize, became: &str| {
        let words = format!("{n} file{} to stand beside the inputs {became}", s(n));
        (n > 0, words)
    };
    [
        (
            changed > 0,
            format!("the Rust of {changed} piece{} changed", s(changed)),
        ),
        (came > 0, format!("{came} piece{} came into Rust", s(came))),
        (left > 0, format!("{left} piece{} left Rust", s(left))),
        (only_order, "the plan's order changed".to_string()),
        (
            text == SuiteText::Changed,
            "the suite changed in suites.toml".to_string(),
        ),
        beside(other, "changed"),
        beside(gone, "went missing"),
        beside(unusable, "became unusable"),
        beside(usable, "became usable"),
    ]
    .into_iter()
    .filter_map(|(so, words)| so.then_some(words))
    .collect()
}

/// The day of the result, once and exactly, and what is different now.
fn hold_day_and_changes(said: &str, at: &str, different: &[String]) -> Result<(), String> {
    let day = format!("{} UTC", &at[..10]);
    has(said, &day)?;
    if said.matches(" UTC").count() != 1 || said.matches("2026-").count() != 1 {
        return Err("more than one day".into());
    }
    different.iter().try_for_each(|words| has(said, words))
}

/// What the README's count of findings goes by: a finding made here, and whether
/// something is different since.
fn hold_worth(
    worth: Worth,
    tick: bool,
    finding: bool,
    older: bool,
    here: bool,
) -> Result<(), String> {
    let is = match (here, finding) {
        (false, _) => Worth::Elsewhere,
        (true, true) => Worth::Finding { older },
        (true, false) if tick => Worth::Clean,
        (true, false) => Worth::Other,
    };
    match worth == is {
        true => Ok(()),
        false => Err(format!("it is worth {worth:?}, and not {is:?}")),
    }
}

// ---- The project's own tests -------------------------------------------------

fn here(s: &SuiteToday) -> bool {
    s.made == Made::Here
}

fn differs(s: &SuiteToday) -> bool {
    s.since != SAME || s.text == SuiteText::Changed
}

fn is_finding(s: &SuiteToday) -> bool {
    s.report.outcome == Outcome::RustDoesNotPass
}

/// Of the Rust: with it the program was run, and passed or did not.
fn of_the_rust(s: &SuiteToday) -> bool {
    is_finding(s) || s.report.outcome == Outcome::Passes
}

/// It ended so, and that is so now: nothing it was made of is different.
fn now(s: &SuiteToday, outcome: Outcome) -> bool {
    here(s) && s.report.outcome == outcome && s.since == SAME && s.text == SuiteText::Same
}

/// It ended so, and that is no more than what was: a finding is said of
/// whatever became since, any other outcome only of Rust that is the same.
fn then(s: &SuiteToday, outcome: Outcome) -> bool {
    here(s)
        && s.report.outcome == outcome
        && !now(s, outcome)
        && (is_finding(s) || (s.since == SAME && s.text == SuiteText::NotKnown))
}

fn either(s: &SuiteToday, outcome: Outcome) -> bool {
    now(s, outcome) || then(s, outcome)
}

fn all_rust(s: &SuiteToday) -> bool {
    marked(&s.report.accepted).is_empty()
}

/// A tick is for a suite that passed, in a result made here, of the pieces' Rust
/// and the suite as they are, with every accepted piece's Rust in the program.
fn own_tick(s: &SuiteToday) -> bool {
    now(s, Outcome::Passes) && all_rust(s)
}

/// The line tells how it ended, of the Rust.
fn told_of_the_rust(s: &SuiteToday) -> bool {
    of_the_rust(s) && (now(s, s.report.outcome) || then(s, s.report.outcome))
}

fn own_in_rust(s: &SuiteToday) -> String {
    in_rust(&s.report.accepted, s.report.pieces, s.report.stay_c)
}

fn own_counts(s: &SuiteToday, said: &str, words: &str) -> bool {
    told_of_the_rust(s) && own_in_rust(s).contains(words) && said.contains(&own_in_rust(s))
}

/// These words, and after them exactly the pieces whose C it was.
fn names_c(s: &SuiteToday, said: &str, words: &str) -> bool {
    let c = marked(&s.report.accepted);
    !c.is_empty() && said.contains(&format!("{words} {}", named(&c)))
}

/// Every phrase of a line on one suite's result, and when it may be said.
const OWN_CLAIMS: &[Claim<SuiteToday>] = &[
    // Where the result and its suite stand.
    claim("gone from suites.toml", |s, _, _| s.text == SuiteText::Gone),
    claim("its result came with this project", |s, _, _| {
        s.made == Made::CameWith
    }),
    claim(
        "its result is not known to have been made on this computer",
        |s, _, _| s.made == Made::NotKnown,
    ),
    // What is different now.
    claim("the pieces' Rust is the same since", |s, _, _| {
        here(s) && of_the_rust(s) && s.since == SAME
    }),
    claim("since then", |s, _, _| {
        here(s) && is_finding(s) && differs(s)
    }),
    claim("from before", |s, _, _| {
        here(s) && !is_finding(s) && differs(s)
    }),
    claim("the plan's order changed", |s, _, _| s.since == ORDER),
    claim("the suite changed in suites.toml", |s, _, _| {
        s.text == SuiteText::Changed
    }),
    claim("piece came into Rust", |s, said, w| {
        s.since.came == 1 && number(said, w) == Some(1)
    }),
    claim("pieces came into Rust", |s, said, w| {
        s.since.came > 1 && number(said, w) == Some(s.since.came)
    }),
    claim("piece left Rust", |s, said, w| {
        s.since.left == 1 && number(said, w) == Some(1)
    }),
    claim("pieces left Rust", |s, said, w| {
        s.since.left > 1 && number(said, w) == Some(s.since.left)
    }),
    claim("piece changed", |s, said, w| {
        s.since.changed == 1 && number(said, w) == Some(1)
    }),
    claim("pieces changed", |s, said, w| {
        s.since.changed > 1 && number(said, w) == Some(s.since.changed)
    }),
    // A result whose outcome is not said.
    claim("its last result", |s, _, _| {
        here(s) && !is_finding(s) && (differs(s) || s.text == SuiteText::Gone)
    }),
    // The outcomes, as they are and as they were.
    claim(
        "does not pass with the Rust, without that of",
        |s, said, w| now(s, Outcome::RustDoesNotPass) && names_c(s, said, w),
    ),
    claim(
        "did not pass with the Rust, without that of",
        |s, said, w| then(s, Outcome::RustDoesNotPass) && names_c(s, said, w),
    ),
    claim("does not pass with the Rust", |s, _, _| {
        now(s, Outcome::RustDoesNotPass) && all_rust(s)
    }),
    claim("did not pass with the Rust", |s, _, _| {
        then(s, Outcome::RustDoesNotPass) && all_rust(s)
    }),
    claim("does not pass with the C", |s, _, _| {
        now(s, Outcome::CDoesNotPass)
    }),
    claim("did not pass with the C", |s, _, _| {
        then(s, Outcome::CDoesNotPass)
    }),
    claim("passes with a program that only fails", |s, _, _| {
        now(s, Outcome::StandInPasses)
    }),
    claim("passed with a program that only fails", |s, _, _| {
        then(s, Outcome::StandInPasses)
    }),
    claim(
        "had not ended with a program that only fails when its time was up",
        |s, _, _| either(s, Outcome::StandInOutOfTime),
    ),
    claim(
        "had not ended with the C when its time was up",
        |s, _, _| either(s, Outcome::OutOfTime),
    ),
    claim("could not be prepared", |s, _, _| {
        either(s, Outcome::NotPrepared)
    }),
    claim("could not be started", |s, _, _| {
        either(s, Outcome::NotStarted)
    }),
    claim("so nothing is said of the Rust", |s, _, _| {
        here(s) && !of_the_rust(s) && s.report.outcome != Outcome::NothingInRust
    }),
    claim("is ready, with no piece in Rust yet", |s, _, _| {
        now(s, Outcome::NothingInRust) && s.report.accepted.is_empty()
    }),
    claim("was ready, with no piece in Rust", |s, _, _| {
        then(s, Outcome::NothingInRust) && s.report.accepted.is_empty()
    }),
    claim("is ready, and the Rust of", |s, said, _| {
        now(s, Outcome::NothingInRust) && names_c(s, said, "the Rust of")
    }),
    claim("was ready, and the Rust of", |s, said, _| {
        then(s, Outcome::NothingInRust) && names_c(s, said, "the Rust of")
    }),
    claim("was not in the program", |s, _, _| {
        either(s, Outcome::NothingInRust) && !all_rust(s)
    }),
    claim("so nothing is said of it", |s, _, _| {
        either(s, Outcome::NothingInRust) && !all_rust(s)
    }),
    claim("passes without the Rust of", |s, said, _| {
        now(s, Outcome::Passes) && names_c(s, said, "the Rust of")
    }),
    claim("passed without the Rust of", |s, said, _| {
        then(s, Outcome::Passes) && names_c(s, said, "the Rust of")
    }),
    claim("passes", |s, _, _| now(s, Outcome::Passes) && all_rust(s)),
    claim("passed", |s, _, _| then(s, Outcome::Passes) && all_rust(s)),
    // How much of the program was Rust.
    claim("piece in Rust", own_counts),
    claim("pieces in Rust", own_counts),
    claim("more stayed C", own_counts),
    claim("the Rust of", |_, said, _| said.contains(" changed")),
];

fn ready(s: &SuiteToday) -> bool {
    s.report.outcome == Outcome::NothingInRust
}

/// The command that helps with this result, if one does: it tells something
/// new, or takes the result out of the report.
fn command_for(
    s: &SuiteToday,
    name: &str,
    in_file: Option<&[String]>,
    tool: Option<&str>,
) -> Option<String> {
    let tool = tool.map_or_else(String::new, |t| format!(" --tool {t}"));
    // The file cannot be read: a line of its own says so. It holds no suite:
    // the command runs none.
    let holds_one = in_file.is_some_and(|names| !names.is_empty());
    let nothing_new = here(s)
        && match s.text {
            SuiteText::Gone | SuiteText::Changed | SuiteText::NotKnown => false,
            SuiteText::Same => {
                let no_rust = ready(s) && s.report.accepted.is_empty();
                s.since == SAME && (of_the_rust(s) || no_rust)
            }
        };
    let one = match s.text {
        SuiteText::Gone => String::new(),
        _ => format!(" --suite {name}"),
    };
    (holds_one && !nothing_new).then(|| format!("harness own-tests run{one}{tool}"))
}

/// What a line that tells this outcome says of it, now or then.
fn outcome_words(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Passes => "pass",
        Outcome::RustDoesNotPass => "not pass with the Rust",
        Outcome::NothingInRust => " ready, ",
        Outcome::CDoesNotPass => "not pass with the C",
        Outcome::StandInPasses => " with a program that only fails",
        Outcome::StandInOutOfTime => {
            "had not ended with a program that only fails when its time was up"
        }
        Outcome::NotPrepared => "could not be prepared",
        Outcome::OutOfTime => "had not ended with the C when its time was up",
        Outcome::NotStarted => "could not be started",
    }
}

/// Holds the line on `s` against the claims, and to say all there is.
fn hold_own(line: &str, s: &SuiteToday, command: Option<&str>) -> Result<(), String> {
    let start = format!("own tests: {}: ", s.report.suite.name);
    let said = line.strip_prefix(&start).ok_or("of which suite?")?;
    let said = match command {
        Some(command) => (said.strip_suffix(&format!(": {command}"))).ok_or("no command")?,
        None if said.contains("harness") => return Err("a command that tells nothing".into()),
        None => said,
    };
    let c = marked(&s.report.accepted);
    let Since {
        changed,
        came,
        left,
        ..
    } = s.since;
    let mut known: Vec<String> = c.iter().map(|c| c.to_string()).collect();
    known.push(s.report.ran_at[..10].to_string());
    let in_rust = s.report.accepted.len() - c.len();
    let (of, stay_c) = (s.report.pieces, s.report.stay_c);
    let numbers = [
        changed,
        came,
        left,
        c.len().saturating_sub(6),
        in_rust,
        of,
        stay_c,
    ];
    known.extend(numbers.map(|n| n.to_string()));
    hold_claims(OWN_CLAIMS, s, said, &known)?;

    if s.text == SuiteText::Gone && !said.starts_with("gone from suites.toml; ") {
        return Err("that the suite is gone does not come first".into());
    }
    if !here(s) {
        return has(said, "its result ");
    }
    hold_day_and_changes(said, &s.report.ran_at, &different(&s.since, s.text, FILES))?;
    if told_of_the_rust(s) {
        has(said, &format!(" UTC; {})", own_in_rust(s)))?;
    }
    let told = now(s, s.report.outcome) || then(s, s.report.outcome);
    if !c.is_empty() && told && (of_the_rust(s) || ready(s)) {
        has(said, &named(&c))?;
    }
    if is_finding(s) {
        has(said, "not pass with the Rust")?;
    }
    if told {
        has(said, outcome_words(s.report.outcome))?;
    }
    // Where the outcome is said of the Rust, and nothing is different.
    let told = is_finding(s) || matches!(s.text, SuiteText::Same | SuiteText::NotKnown);
    if of_the_rust(s) && told && !differs(s) {
        has(said, "; the pieces' Rust is the same since")?;
    }
    Ok(())
}

/// Every way the pieces in Rust can be others: the Rust of some changed, some
/// came, some left, each with and without each other; or none of these, and
/// the plan's order another or not.
const EVERY_SINCE: [Since; 9] = [
    SAME,
    ORDER,
    Since { changed: 2, ..SAME },
    Since { came: 1, ..SAME },
    Since { left: 2, ..SAME },
    Since {
        came: 1,
        left: 2,
        ..SAME
    },
    Since {
        changed: 1,
        came: 2,
        ..SAME
    },
    Since {
        changed: 1,
        left: 1,
        ..SAME
    },
    Since {
        changed: 3,
        came: 1,
        left: 2,
        only_order: false,
    },
];

pub(super) const EVERY_OUTCOME: [Outcome; 9] = [
    Outcome::Passes,
    Outcome::RustDoesNotPass,
    Outcome::NothingInRust,
    Outcome::CDoesNotPass,
    Outcome::StandInPasses,
    Outcome::StandInOutOfTime,
    Outcome::NotPrepared,
    Outcome::OutOfTime,
    Outcome::NotStarted,
];

const C: [&[&str]; 4] = [
    &[],
    &["u-b"],
    &["u-b", "u-c"],
    &["u-b", "u-c", "u-d", "u-e", "u-f", "u-g", "u-h"],
];

const TOOLS: [Option<&str>; 2] = [None, Some("t-src-main")];

/// How many pieces the plan had beside those accepted, and how many more of the
/// program stayed C.
const PLANS: [(usize, usize); 4] = [(0, 0), (0, 1), (8, 0), (9, 2)];

/// Every case of one result.
fn every_result() -> Vec<SuiteToday> {
    let mut all = Vec::new();
    for outcome in EVERY_OUTCOME {
        for since in EVERY_SINCE {
            for text in [
                SuiteText::Same,
                SuiteText::Changed,
                SuiteText::Gone,
                SuiteText::NotKnown,
            ] {
                for made in [Made::Here, Made::CameWith, Made::NotKnown] {
                    for (c, (more, stay_c)) in C.iter().flat_map(|c| PLANS.map(|p| (c, p))) {
                        // Days that differ, so that one said for all fails.
                        let day = 10 + all.len() % 19;
                        all.push(with(suite("cli", outcome), |s| {
                            (s.since, s.text, s.made) = (since, text, made);
                            s.report.ran_at = format!("2026-12-{day}T23:30:00Z");
                            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
                            if outcome == Outcome::NothingInRust {
                                s.report.accepted.remove(0);
                            }
                            s.report.pieces = s.report.accepted.len() + more;
                            s.report.stay_c = stay_c;
                        }));
                    }
                }
            }
        }
    }
    all
}

/// What is done with each line: the line, what it is on, the command that is to
/// stand at its end or `--tool`, and what the README is made of.
type Each<'a, T, R> = &'a mut dyn FnMut(&str, &T, Option<&str>, &R);

/// Gives `f` the line on every case of one result, with and without `--tool`,
/// the command that is to stand at its end, and the parts it is made of.
fn each_suite_line(f: Each<'_, SuiteToday, Said>) {
    for s in every_result() {
        let files: &[Option<&[&str]>] = match s.text {
            SuiteText::NotKnown => &[None],
            SuiteText::Gone => &[Some(&[]), Some(&["unit"])],
            _ => &[Some(&["cli"])],
        };
        for file in files {
            let in_file: Option<Vec<String>> =
                file.map(|names| names.iter().map(|n| n.to_string()).collect());
            for tool in TOOLS {
                let command = command_for(&s, "cli", in_file.as_deref(), tool);
                let read = ot::Today::Read(ot::ReportToday {
                    suites: vec![s.clone()],
                    in_file: in_file.clone(),
                });
                let lines = own_tests_lines(&read, REL, tool);
                // What stands before it: the file, or the suite it holds.
                let before = usize::from(*file != Some(&[]) && *file != Some(&["cli"]));
                assert_eq!(lines.len(), before + 1, "{lines:?}");
                let said = own_tests_said(&read, REL, tool);
                assert_eq!(said.len(), lines.len(), "{lines:?}");
                f(&lines[before], &s, command.as_deref(), &said[before]);
            }
        }
    }
}

#[test]
fn every_line_on_a_suite_is_true_and_full() {
    let mut held = 0;
    let mut ticks = 0;
    each_suite_line(&mut |line, s, command, said| {
        let row = own_tests_rows(&OwnTests::Report {
            said: vec![said.clone()],
            ran: true,
        });
        let cell = body(line, "own tests: cli: ", command);
        let check = "The project's own tests, suite `cli`";
        let what = hold_own(line, s, command)
            .and_then(|()| hold_row(&row, check, cell, own_tick(s)))
            .and_then(|()| hold_worth(said.worth, own_tick(s), is_finding(s), differs(s), here(s)));
        if let Err(why) = what {
            panic!("{line}\n{why}\n{s:#?}");
        }
        ticks += usize::from(own_tick(s));
        held += 1;
    });
    // Of all these, a tick for one way to end, one of the pieces, one place, no
    // C, the same text.
    assert_eq!(ticks, 4 * 2);
    // Nine ways to end, nine of the pieces, three places, four of the C, four
    // plans; of the text four, one of them twice; two tools.
    assert_eq!(held, 9 * 9 * 3 * 4 * 4 * 5 * 2);
}

// ---- Many real inputs --------------------------------------------------------

/// Made here, and nothing it was made of is another now.
fn current(r: &ReportToday) -> bool {
    r.made == Made::Here && r.since == SAME && r.files == FILES
}

fn outdated(r: &ReportToday) -> bool {
    r.made == Made::Here && !current(r)
}

fn linked(r: &ReportToday) -> bool {
    r.report.mixed_link.is_none()
}

/// Of runs that were made and compared.
fn compared(r: &ReportToday) -> bool {
    let c = &r.report.counts;
    r.made == Made::Here && linked(r) && c.identical + c.different > 0
}

/// Of what is a finding: it is told whatever became since.
fn finds(r: &ReportToday) -> bool {
    !linked(r) || r.report.counts.different > 0
}

/// The line tells what the check came to: nothing is another now, or it is a
/// finding.
fn told(r: &ReportToday) -> bool {
    r.made == Made::Here && (current(r) || finds(r))
}

/// A tick is for a check made here, of the pieces' Rust and the files beside the
/// inputs as they are, that compared something and found nothing, and whose
/// record marks no accepted piece as C: one that does says that its C was in the
/// program, or leaves it open.
fn real_tick(r: &ReportToday) -> bool {
    current(r) && compared(r) && !finds(r) && marked(&r.report.pieces).is_empty()
}

/// "3 of 5,784 runs differ", and no other numbers.
fn differ(r: &ReportToday, said: &str, words: &str) -> bool {
    let c = &r.report.counts;
    let n = |s: &str| s.replace(',', "").parse::<u64>().ok();
    let these = said.split_once(" of ").and_then(|(differ, of)| {
        let of = of.split_whitespace().next()?;
        Some((n(differ)?, n(of)?))
    });
    let when = match words.ends_with("differed") {
        true => outdated(r),
        false => current(r),
    };
    when && compared(r) && c.different > 0 && these == Some((c.different, c.runs))
}

fn runs_of(r: &ReportToday, said: &str, words: &str) -> bool {
    told(r) && compared(r) && number(said, words) == Some(r.report.counts.runs as usize)
}

fn files_of(r: &ReportToday, said: &str, words: &str) -> bool {
    told(r) && compared(r) && number(said, words) == Some(r.report.counts.inputs_run)
}

fn forms_of(r: &ReportToday, said: &str, words: &str) -> bool {
    told(r) && compared(r) && number(said, words) == Some(r.report.shapes.len())
}

/// All of them, and now: of an older program nobody is told that it agreed.
fn all_agree(r: &ReportToday, _: &str, _: &str) -> bool {
    current(r) && compared(r) && r.report.counts.identical == r.report.counts.runs
}

fn some_agree(r: &ReportToday, said: &str, words: &str) -> bool {
    let agree = r.report.counts.identical as usize;
    current(r) && compared(r) && number(said, words) == Some(agree)
}

/// How many forms every input gives one output in, said in the present; none
/// when a run differed, and none of an older program.
fn one_output(r: &ReportToday) -> usize {
    let one = r
        .report
        .shapes
        .iter()
        .filter(|s| s.one_result == Some(true));
    match current(r) && compared(r) && r.report.counts.different == 0 {
        true => one.count(),
        false => 0,
    }
}

fn in_all_forms(r: &ReportToday) -> bool {
    one_output(r) > 0 && one_output(r) == r.report.shapes.len()
}

fn in_some_forms(r: &ReportToday) -> bool {
    one_output(r) > 0 && one_output(r) < r.report.shapes.len()
}

/// An older report that lists the piece with the program's start does not tell
/// of a piece marked as C whether its Rust was in the program.
fn doubt(r: &ReportToday) -> bool {
    r.report.pieces.iter().any(|p| p.unit == "u-main") && !marked(&r.report.pieces).is_empty()
}

/// The pieces whose C was in a program that linked.
fn real_names_c(r: &ReportToday, said: &str, words: &str) -> bool {
    let c = marked(&r.report.pieces);
    told(r)
        && linked(r)
        && !c.is_empty()
        && doubt(r) == words.starts_with("perhaps")
        && doubt(r) == said.contains("perhaps")
        && said.contains(&format!("{words} {}", named(&c)))
}

/// How much of that program was Rust, where the record tells.
fn real_in_rust(r: &ReportToday) -> Option<String> {
    let of = r.report.plan_pieces?;
    let tells = told(r) && linked(r) && !doubt(r);
    tells.then(|| in_rust(&r.report.pieces, of, r.report.stay_c))
}

fn real_counts(r: &ReportToday, said: &str, words: &str) -> bool {
    real_in_rust(r).is_some_and(|counts| counts.contains(words) && said.contains(&counts))
}

/// So many files, one or more, became what the words say.
fn files_became(r: &ReportToday, said: &str, words: &str) -> bool {
    let n = match words.rsplit(' ').next() {
        Some("changed") => r.files.changed,
        Some("missing") => r.files.gone,
        Some("unusable") => r.files.unusable,
        Some("usable") => r.files.usable,
        _ => return false,
    };
    let one = words.starts_with("file ");
    outdated(r) && n > 0 && one == (n == 1) && number(said, words) == Some(n)
}

/// Every phrase of a line on real inputs, and when it may be said.
const REAL_CLAIMS: &[Claim<ReportToday>] = &[
    claim("a report came with this project", |r, _, _| {
        r.made == Made::CameWith
    }),
    claim(
        "a report not known to have been made on this computer",
        |r, _, _| r.made == Made::NotKnown,
    ),
    // What is different now.
    claim("the pieces' Rust is the same since", |r, _, _| current(r)),
    claim("since then", |r, _, _| outdated(r) && finds(r)),
    claim("its last result", |r, _, _| outdated(r) && !finds(r)),
    claim("from before", |r, _, _| outdated(r) && !finds(r)),
    claim("the plan's order changed", |r, _, _| r.since == ORDER),
    claim("piece came into Rust", |r, said, w| {
        r.since.came == 1 && number(said, w) == Some(1)
    }),
    claim("pieces came into Rust", |r, said, w| {
        r.since.came > 1 && number(said, w) == Some(r.since.came)
    }),
    claim("piece left Rust", |r, said, w| {
        r.since.left == 1 && number(said, w) == Some(1)
    }),
    claim("pieces left Rust", |r, said, w| {
        r.since.left > 1 && number(said, w) == Some(r.since.left)
    }),
    claim("piece changed", |r, said, w| {
        r.since.changed == 1 && number(said, w) == Some(1)
    }),
    claim("pieces changed", |r, said, w| {
        r.since.changed > 1 && number(said, w) == Some(r.since.changed)
    }),
    claim("file to stand beside the inputs changed", files_became),
    claim("files to stand beside the inputs changed", files_became),
    claim("file to stand beside the inputs went missing", files_became),
    claim(
        "files to stand beside the inputs went missing",
        files_became,
    ),
    claim(
        "file to stand beside the inputs became unusable",
        files_became,
    ),
    claim(
        "files to stand beside the inputs became unusable",
        files_became,
    ),
    claim(
        "file to stand beside the inputs became usable",
        files_became,
    ),
    claim(
        "files to stand beside the inputs became usable",
        files_became,
    ),
    // How much of the program was Rust.
    claim("piece in Rust", real_counts),
    claim("pieces in Rust", real_counts),
    claim("more stayed C", real_counts),
    // What the runs came to.
    claim("the program did not link", |r, _, _| {
        r.made == Made::Here && !linked(r)
    }),
    claim("no run was made", |r, _, _| {
        current(r) && linked(r) && r.report.counts.runs == 0
    }),
    claim("no run could be compared", |r, _, _| {
        current(r) && linked(r) && r.report.counts.runs > 0 && !compared(r)
    }),
    claim("run differed", differ),
    claim("runs differed", differ),
    claim("run differs", differ),
    claim("runs differs", differ),
    claim("runs differ", differ),
    claim("all agree", all_agree),
    claim("it agrees", all_agree),
    claim("agree", some_agree),
    claim("could not be compared", |r, said, w| {
        let n = r.report.counts.skipped_total();
        told(r) && compared(r) && n > 0 && number(said, w) == Some(n as usize)
    }),
    // Of how many files, in how many forms.
    claim("one of the judge's own samples", |r, _, _| {
        told(r) && compared(r) && r.report.counts.inputs_run == 1
    }),
    claim("all of them the judge's own samples", |r, _, _| {
        told(r) && compared(r) && (2..=Sample::ALL.len()).contains(&r.report.counts.inputs_run)
    }),
    claim("of them the judge's own samples", |r, said, w| {
        let samples = Sample::ALL.len();
        told(r) && r.report.counts.inputs_run > samples && number(said, w) == Some(samples)
    }),
    claim("of them not run", |r, said, w| {
        let not = r.report.shapes.iter().filter(|s| !s.was_run()).count();
        told(r) && not > 0 && number(said, w) == Some(not)
    }),
    // One output for every input.
    claim(
        "in each way it was run, every input gave the same output",
        |r, _, _| in_all_forms(r) && r.report.shapes.len() > 1,
    ),
    claim(
        "run with -c, every input gave the same output",
        |r, _, _| in_some_forms(r) && one_output(r) == 1,
    ),
    claim(
        "run with -c or with -c, every input gave the same output",
        |r, _, _| in_some_forms(r) && one_output(r) == 2,
    ),
    claim("every input gave the same output", |r, _, _| {
        in_all_forms(r) && r.report.shapes.len() == 1
    }),
    claim(
        "the program does not seem to read its input that way",
        |r, _, _| in_some_forms(r),
    ),
    claim(
        "this program does not seem to read its input, so these runs show",
        |r, _, _| in_all_forms(r),
    ),
    claim("one behaviour, not", |r, said, w| {
        let runs = thousands(r.report.counts.runs);
        one_output(r) == 1 && said.contains(&format!("{w} {runs} ("))
    }),
    claim("behaviours, not", |r, said, w| {
        let runs = thousands(r.report.counts.runs);
        number(said, w) == Some(one_output(r)) && said.contains(&format!("{w} {runs} ("))
    }),
    claim("runs", runs_of),
    claim("run", runs_of),
    claim("files", files_of),
    claim("file", files_of),
    claim("forms", forms_of),
    claim("form", forms_of),
    // The pieces.
    claim("perhaps without the Rust of", real_names_c),
    claim("without the Rust of", real_names_c),
    claim("the Rust of", |_, said, _| said.contains(" changed")),
];

/// Holds the line on `r` against the claims, and to say all there is.
fn hold_real(line: &str, r: &ReportToday, tool: Option<&str>) -> Result<(), String> {
    let said = line.strip_prefix("real inputs: ").ok_or("of what?")?;
    let tool = tool.map_or_else(String::new, |t| format!(" --tool {t}"));
    // While all is as it was the command tells nothing, unless the result says
    // nothing of the Rust.
    let said = match current(r) && (compared(r) || !linked(r)) {
        true if said.contains("harness") => return Err("a command that tells nothing".into()),
        true => said,
        false => {
            let command = format!(": harness inputs check{tool}");
            said.strip_suffix(&command).ok_or("no command")?
        }
    };
    let c = marked(&r.report.pieces);
    let counts = &r.report.counts;
    let mut known: Vec<String> = c.iter().map(|c| c.to_string()).collect();
    known.push(r.report.ran_at[..10].to_string());
    // The numbers the claims hold to their words.
    let numbers = [
        counts.runs,
        counts.different,
        counts.identical,
        counts.skipped_total(),
        counts.inputs_run as u64,
        Sample::ALL.len() as u64,
        r.report.shapes.len() as u64,
        r.report.shapes.iter().filter(|s| !s.was_run()).count() as u64,
        r.since.changed as u64,
        r.since.came as u64,
        r.since.left as u64,
        r.files.changed as u64,
        r.files.gone as u64,
        r.files.unusable as u64,
        r.files.usable as u64,
        (r.report.pieces.len() - c.len()) as u64,
        r.report.plan_pieces.unwrap_or(0) as u64,
        r.report.stay_c as u64,
        c.len().saturating_sub(6) as u64,
    ];
    known.extend(numbers.map(thousands));
    hold_claims(REAL_CLAIMS, r, said, &known)?;

    if r.made != Made::Here {
        return Ok(());
    }
    let different = different(&r.since, SuiteText::Same, r.files);
    hold_day_and_changes(said, &r.report.ran_at, &different)?;
    if !told(r) {
        return has(said, "is from before ");
    }
    match different.is_empty() {
        true => has(said, "; the pieces' Rust is the same since")?,
        false => has(said, "; since then ")?,
    }
    if !linked(r) {
        return has(said, "the program did not link");
    }
    if let Some(counts) = real_in_rust(r) {
        has(said, &format!(" UTC; {counts})"))?;
    }
    if !c.is_empty() {
        has(said, &named(&c))?;
    }
    if !compared(r) {
        return has(said, "no run ");
    }
    let s = if counts.runs == 1 { "" } else { "s" };
    has(said, &format!("{} run{s}", thousands(counts.runs)))?;
    has(said, " file")?;
    has(said, " form")?;
    match counts.different {
        0 => has(said, " agree")?,
        _ => has(said, " differ")?,
    }
    if counts.skipped_total() > 0 {
        has(said, "could not be compared")?;
    }
    if r.report.shapes.iter().any(|s| !s.was_run()) {
        has(said, " of them not run")?;
    }
    // One run shows no more than one behaviour, and says so itself.
    if one_output(r) > 0 && (counts.runs > 1) {
        has(said, "every input gave the same output")?;
    }
    Ok(())
}

/// Holds what the README has of `r` to the line: the row and its tick, and what
/// the section below it counts by.
fn hold_real_row(
    line: &str,
    r: &ReportToday,
    tool: Option<&str>,
    readme: &RealInputs,
) -> Result<(), String> {
    let tool = tool.map_or_else(String::new, |t| format!(" --tool {t}"));
    let command = format!("harness inputs check{tool}");
    let nothing_new = current(r) && (compared(r) || !linked(r));
    let mut cell = body(line, "real inputs: ", (!nothing_new).then_some(&command)).to_string();
    if current(r) {
        // The one bracket with the day in it, and the last words, go.
        let day = format!(" ({} UTC", &r.report.ran_at[..10]);
        let (what, rest) = cell.split_once(&day).ok_or("no day")?;
        let (_, pieces) = rest.split_once(')').ok_or("no end of it")?;
        let pieces = pieces.strip_suffix("; the pieces' Rust is the same since");
        cell = format!("{what}{}", pieces.ok_or("not the same since")?);
        let c = marked(&r.report.pieces);
        if linked(r) && !c.is_empty() {
            has(&cell, &format!("without the Rust of {}", named(&c)))?;
        }
    }
    let check = "The whole program on many real inputs";
    hold_row(&real_inputs_row(readme), check, &cell, real_tick(r))?;
    let worth = match readme {
        RealInputs::Current(report, said) if current(r) && **report == r.report => said.worth,
        RealInputs::OutOfDate(old) if outdated(r) => {
            let different = different(&r.since, SuiteText::Same, r.files);
            different.iter().try_for_each(|d| has(&old.changed, d))?;
            old.said.worth
        }
        RealInputs::Elsewhere(made, said) if *made == r.made => said.worth,
        other => return Err(format!("the README has {other:?}")),
    };
    let here = r.made == Made::Here;
    hold_worth(worth, real_tick(r), finds(r), outdated(r), here)
}

/// What a check can come to: no run, and of one, a few and many none, one,
/// some and all that differ or could not be compared; and a program that did
/// not link.
fn every_count() -> Vec<ReportToday> {
    let mut all = Vec::new();
    for (runs, different, skipped) in [
        (0, 0, 0),
        (1, 0, 0),
        (1, 1, 0),
        (1, 0, 1),
        (2, 0, 0),
        (2, 1, 1),
        (4, 0, 0),
        (4, 1, 0),
        (4, 0, 1),
        (4, 1, 1),
        (4, 4, 0),
        (4, 0, 4),
        (5_784, 0, 0),
        (130_000, 1_300, 84),
    ] {
        all.push(with_report(inputs(runs), |r| {
            r.counts.different = different;
            r.counts.identical = runs - different - skipped;
            if skipped > 0 {
                r.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), skipped)]);
            }
        }));
    }
    all.push(with_report(inputs(4), |r| {
        r.mixed_link = Some("ld: no".into());
        r.counts = Counts::default();
    }));
    all
}

fn with_report(mut read: ReportToday, change: impl FnOnce(&mut Report)) -> ReportToday {
    change(&mut read.report);
    read
}

/// Forms of the command, and whether every input gave one output in each.
const FORMS: [&[Option<bool>]; 4] = [
    &[None],
    &[Some(true)],
    &[Some(true), None],
    &[Some(true), Some(true)],
];

/// The ways of running of each of [`FORMS`], as they are and with every kind of
/// file beside the inputs, held to a folder: what became of each file is what
/// the status works out there. A way whose file could not be used was not run.
fn every_ways() -> Vec<(Vec<Shape>, FilesSince)> {
    use crate::features::Input;
    let root = std::env::temp_dir().join(format!(
        "ruharness-status-whole-ways-{}-{}",
        std::process::id(),
        crate::hash::random_hex(4)
    ));
    std::fs::create_dir(&root).expect("a folder");
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).expect("write");
    for name in ["same", "other-1", "other-2", "gone", "folder"] {
        write(name, "then");
    }
    let held = |name: &&str| {
        let file = crate::beside::Beside::new(Input::File(name.to_string()));
        file.now(&root)
    };
    // The files of a way that was run, of one that was not, and what becomes
    // of them.
    type Files = (&'static [&'static str], &'static [&'static str], FilesSince);
    let kinds: [Files; 7] = [
        (&[], &[], FILES),
        (&["same"], &["never"], FILES),
        (
            &["other-1"],
            &[],
            FilesSince {
                changed: 1,
                ..FILES
            },
        ),
        (&["gone", "same"], &[], FilesSince { gone: 1, ..FILES }),
        (
            &["folder"],
            &[],
            FilesSince {
                unusable: 1,
                ..FILES
            },
        ),
        (&[], &["came-1"], FilesSince { usable: 1, ..FILES }),
        (
            &["other-1", "other-2", "gone", "folder"],
            &["same", "came-1", "came-2"],
            FilesSince {
                changed: 2,
                gone: 1,
                unusable: 1,
                usable: 2,
            },
        ),
    ];
    let form = inputs(1).report.shapes.remove(0);
    let mut all = Vec::new();
    for forms in FORMS {
        for (run, not_run, since) in &kinds {
            let mut ways: Vec<Shape> = (forms.iter())
                .map(|one| Shape {
                    one_result: *one,
                    ..form.clone()
                })
                .collect();
            for files in [run, not_run].into_iter().filter(|f| !f.is_empty()) {
                ways.push(Shape {
                    files: files.iter().map(held).collect(),
                    ..form.clone()
                });
            }
            all.push((ways, *since));
        }
    }
    write("other-1", "now");
    write("other-2", "now");
    for name in ["gone", "folder"] {
        std::fs::remove_file(root.join(name)).expect("remove");
    }
    std::fs::create_dir(root.join("folder")).expect("a folder");
    write("came-1", "now");
    write("came-2", "now");
    for (ways, since) in &all {
        let report = with_report(inputs(1), |r| r.shapes = ways.clone()).report;
        assert_eq!(ic::files_since(&root, &report), *since);
    }
    let _ = std::fs::remove_dir_all(&root);
    all
}

/// Gives `f` the line on every case of a report, with and without `--tool`, and
/// what the README has of the same.
fn each_real_line(f: Each<'_, ReportToday, RealInputs>) {
    let mut say = |r: ReportToday| {
        let today = Today::Read(Box::new(r));
        let Today::Read(r) = &today else {
            unreachable!()
        };
        let readme = RealInputs::of(today.clone(), Some("u-main"), REL);
        for tool in TOOLS {
            let line = real_inputs_line(&today, Some("u-main"), REL, tool).expect("a line");
            f(&line, r, tool, &readme);
        }
    };
    let every_ways = every_ways();
    for (i, report) in every_count().into_iter().enumerate() {
        for (ways, files) in &every_ways {
            for c in C {
                for (start, plan) in [
                    (false, None),
                    (false, Some((8, 0))),
                    (false, Some((0, 1))),
                    (true, None),
                    (true, Some((8, 2))),
                ] {
                    let read = with_report(report.clone(), |r| {
                        r.ran_at = format!("2026-12-{}T23:30:00Z", 10 + i % 19);
                        r.shapes = ways.clone();
                        r.pieces.extend(c.iter().map(|u| piece(u, "c")));
                        if start {
                            r.pieces.push(piece("u-main", "rust"));
                        }
                        r.plan_pieces = plan.map(|(more, _)| r.pieces.len() + more);
                        r.stay_c = plan.map_or(0, |(_, stay_c)| stay_c);
                    });
                    for since in EVERY_SINCE {
                        say(aged(read.clone(), since, *files));
                    }
                    for made in [Made::CameWith, Made::NotKnown] {
                        let mut other = read.clone();
                        other.made = made;
                        say(other);
                    }
                }
            }
        }
    }
}

#[test]
fn every_line_on_real_inputs_is_true_and_full() {
    let mut held = 0;
    let mut ticks = 0;
    each_real_line(&mut |line, r, tool, readme| {
        let what = hold_real(line, r, tool).and_then(|()| hold_real_row(line, r, tool, readme));
        if let Err(why) = what {
            panic!("{line}\n{why}\n{r:#?}");
        }
        ticks += usize::from(real_tick(r));
        held += 1;
    });
    // A tick for five of the ends, two kinds of files, one of the pieces, and no C.
    assert_eq!(ticks, 5 * 4 * 2 * 5 * 2);
    // Fifteen ends, four forms with seven kinds of files, four of the C, five
    // of the plan; nine of the pieces, and two places more; two tools.
    assert_eq!(held, 15 * 4 * 7 * 4 * 5 * (9 + 2) * 2);
}

/// Every line the page quotes is one of these, but for its day.
#[test]
fn the_page_quotes_lines_that_are_printed() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/SCHEMAS.md");
    let page = std::fs::read_to_string(page).expect("the page");
    let title = "\n# What the status says of the two checks of the whole program";
    let (_, section) = page.split_once(title).expect("the section");
    let section = section.split("\n# ").next().expect("its text");
    let mut quoted: Vec<&str> = (section.split('`'))
        .filter(|q| q.starts_with("own tests: ") || q.starts_with("real inputs: "))
        .collect();
    assert!(quoted.len() > 25, "{quoted:#?}");
    let mut printed = |line: &str, at: &str| {
        let line = line.replace(&at[..10], "2026-12-20");
        quoted.retain(|q| *q != line);
    };
    each_suite_line(&mut |line, s, _, _| printed(line, &s.report.ran_at));
    each_real_line(&mut |line, r, _, _| printed(line, &r.report.ran_at));
    // Those of the whole report, or of its suites' file.
    let nothing = |in_file| {
        own_tests_lines(
            &ot::Today::Read(ot::ReportToday {
                suites: Vec::new(),
                in_file,
            }),
            REL,
            None,
        )
    };
    let whole = [
        own_tests_lines(&ot::Today::Unreadable, REL, None),
        own_tests_lines(&ot::Today::Newer, REL, None),
        nothing(None),
        nothing(Some(Vec::new())),
        nothing(Some(vec!["cli".into()])),
        real_inputs_line(&Today::Unreadable, None, REL, None)
            .into_iter()
            .collect(),
    ];
    quoted.retain(|q| !whole.iter().flatten().any(|line| line == q));
    assert_eq!(quoted, Vec::<&str>::new());
}

// ---- The tables refuse what they are there to refuse -------------------------

#[test]
fn the_claims_refuse_what_is_not_so() {
    let finding = |since, c: &[&str]| {
        with(suite("cli", Outcome::RustDoesNotPass), |s| {
            s.since = since;
            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
        })
    };
    let run = "harness own-tests run --suite cli";
    let own = |s: &SuiteToday, said: &str| {
        hold_own(&format!("own tests: cli: {said}: {run}"), s, Some(run))
    };
    let day = "(2026-12-20 UTC; 1 of 2 pieces in Rust)";
    // Of a finding, with a piece that came into Rust since.
    let came = finding(changed(0, 1, 0), &[]);
    let since = "since then 1 piece came into Rust";
    let good = format!("did not pass with the Rust {day}; {since}");
    assert_eq!(own(&came, &good), Ok(()));
    for (bad, why) in [
        // The day left out, another day, a day that is nobody's.
        (
            format!("did not pass with the Rust; {since}"),
            "\"2026-12-20 UTC\" is left out",
        ),
        (
            good.replace("12-20", "12-21"),
            "no claim is known for \"2026-12-21\"",
        ),
        (good.replace(" UTC", ""), "\"2026-12-20 UTC\" is left out"),
        // How many pieces were in Rust: left out, or others.
        (
            good.replace("; 1 of 2 pieces in Rust", ""),
            "\" UTC; 1 of 2 pieces in Rust)\" is left out",
        ),
        (
            good.replace("1 of 2 pieces", "2 of 2 pieces"),
            "\"pieces in Rust\" does not hold",
        ),
        (
            good.replace("1 of 2", "all 2"),
            "\"pieces in Rust\" does not hold",
        ),
        (
            good.replace("in Rust)", "in Rust; 1 more stayed C)"),
            "\"more stayed C\" does not hold",
        ),
        // What is different now: left out, another number, another thing.
        (
            format!("did not pass with the Rust {day}"),
            "\"1 piece came into Rust\" is left out",
        ),
        (
            good.replace("1 piece came", "2 pieces came"),
            "\"pieces came into Rust\" does not hold",
        ),
        (
            good.replace("the Rust (", "older Rust ("),
            "no claim is known for \"did\"",
        ),
        (
            format!("did not pass with the Rust {day}; since then the Rust of 1 piece changed"),
            "\"piece changed\" does not hold",
        ),
        (
            format!("did not pass with the Rust {day}; the pieces' Rust is the same since"),
            "\"the pieces' Rust is the same since\" does not hold",
        ),
        (
            format!("did not pass with the Rust {day}; since then the plan's order changed"),
            "\"the plan's order changed\" does not hold",
        ),
        // A finding as none, or as one of today.
        (
            "its last result (2026-12-20 UTC) is from before 1 piece came into Rust".into(),
            "\"from before\" does not hold",
        ),
        (
            good.replace("did not", "does not"),
            "\"does not pass with the Rust\" does not hold",
        ),
    ] {
        assert_eq!(own(&came, &bad), Err(why.to_string()), "{bad}");
    }
    // The plan's order is another, and what else is the status cannot see.
    let order = finding(ORDER, &[]);
    let good = format!("did not pass with the Rust {day}; since then the plan's order changed");
    assert_eq!(own(&order, &good), Ok(()));
    let bad = good.replace("since then the", "since then only the");
    let why = "no claim is known for \"only\"".to_string();
    assert_eq!(own(&order, &bad), Err(why));
    // As it was, and no finding: what it came to is not left out.
    let c_fails = suite("cli", Outcome::CDoesNotPass);
    let rest = "(2026-12-20 UTC), so nothing is said of the Rust";
    let good = format!("does not pass with the C {rest}");
    assert_eq!(own(&c_fails, &good), Ok(()));
    let why = "\"not pass with the C\" is left out".to_string();
    assert_eq!(own(&c_fails, rest), Err(why));
    let passes = suite("cli", Outcome::Passes);
    let rest = format!("{day}; the pieces' Rust is the same since");
    let good = format!("own tests: cli: passes {rest}");
    assert_eq!(hold_own(&good, &passes, None), Ok(()));
    let why = "\"pass\" is left out".to_string();
    let bad = format!("own tests: cli: {rest}");
    assert_eq!(hold_own(&bad, &passes, None), Err(why));
    // The pieces: none named, not all of them, and more than there are.
    let c = finding(changed(1, 0, 0), &["u-b", "u-c"]);
    let since = format!("{day}; since then the Rust of 1 piece changed");
    let good = format!("did not pass with the Rust, without that of u-b and u-c {since}");
    assert_eq!(own(&c, &good), Ok(()));
    for bad in ["", ", without that of u-b", ", without that of 2 pieces"] {
        assert!(own(&c, &format!("did not pass with the Rust{bad} {since}")).is_err());
    }
    let seven = finding(changed(1, 0, 0), C[3]);
    let six = "did not pass with the Rust, without that of u-b, u-c, u-d, u-e, u-f, u-g";
    assert_eq!(own(&seven, &format!("{six} and 1 more {since}")), Ok(()));
    assert!(own(&seven, &format!("{six} and 2 more {since}")).is_err());
    assert!(own(&seven, &format!("{six} {since}")).is_err());
    // A result whose command never started did not run, and is none of now.
    let never = with(suite("cli", Outcome::NotStarted), |s| {
        s.since = changed(1, 0, 0);
    });
    let last = "its last result (2026-12-20 UTC) is from before the Rust of 1 piece changed";
    assert_eq!(own(&never, last), Ok(()));
    for (bad, why) in [
        (
            "ran 2026-12-20 UTC, before the Rust of 1 piece changed",
            "no claim is known for \"ran\"",
        ),
        ("passed (2026-12-20 UTC)", "\"passed\" does not hold"),
    ] {
        assert_eq!(own(&never, bad), Err(why.to_string()), "{bad}");
    }
    // Gone is said first, and the command stands there whatever it came to.
    let every = "harness own-tests run";
    for outcome in EVERY_OUTCOME {
        let gone = with(suite("cli", outcome), |s| {
            (s.since, s.text) = (changed(0, 1, 0), SuiteText::Gone);
        });
        let good = match is_finding(&gone) {
            true => format!("did not pass with the Rust {day}; since then 1 piece came into Rust"),
            false => {
                "its last result (2026-12-20 UTC) is from before 1 piece came into Rust".into()
            }
        };
        let names =
            |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
        let command = command_for(&gone, "cli", Some(&names(&["unit"])), None);
        assert_eq!(command.as_deref(), Some(every));
        assert_eq!(command_for(&gone, "cli", Some(&names(&[])), None), None);
        let is = |said: String| {
            hold_own(
                &format!("own tests: cli: {said}"),
                &gone,
                command.as_deref(),
            )
        };
        let first = "gone from suites.toml; ";
        assert_eq!(is(format!("{first}{good}: {every}")), Ok(()));
        assert_eq!(is(format!("{first}{good}")), Err("no command".into()));
        assert!(is(format!("{first}{good}: {run}")).is_err());
        assert!(is(format!("{good}: {every}")).is_err());
        assert!(is(format!("{good}; gone from suites.toml: {every}")).is_err());
    }

    // Real inputs: up to date, out of date, and a program that did not link.
    let all = "4 files, 3 of them the judge's own samples, in 1 form";
    let some = with_report(inputs(4), |r| {
        (r.counts.different, r.counts.identical) = (3, 1);
    });
    let old = aged(some.clone(), changed(2, 0, 0), FILES);
    let real = |r: &ReportToday, said: &str| {
        let command = match current(r) && (compared(r) || !linked(r)) {
            true => "",
            false => ": harness inputs check",
        };
        hold_real(&format!("real inputs: {said}{command}"), r, None)
    };
    let refused = |r: &ReportToday, cases: &[(String, &str)]| {
        for (bad, why) in cases {
            assert_eq!(real(r, bad), Err(why.to_string()), "{bad}");
        }
    };
    let since = "since then the Rust of 2 pieces changed";
    let good = format!("3 of 4 runs differed ({all}) {day}; {since}");
    assert_eq!(real(&old, &good), Ok(()));
    refused(
        &old,
        &[
            // The third review's line: no day, nothing of what is different.
            (
                "3 of 4 runs differed when last run".into(),
                "no claim is known for \"when\"",
            ),
            (
                format!("3 of 4 runs differed ({all}); {since}"),
                "\"2026-12-20 UTC\" is left out",
            ),
            (
                format!("3 of 4 runs differed ({all}) {day}"),
                "\"the Rust of 2 pieces changed\" is left out",
            ),
            (
                good.replace("3 of 4 runs", "3 of 5 runs"),
                "\"runs differed\" does not hold",
            ),
            // How many pieces were in Rust: left out, or another number.
            (
                good.replace("; 1 of 2 pieces in Rust", ""),
                "\" UTC; 1 of 2 pieces in Rust)\" is left out",
            ),
            (
                good.replace("1 of 2 pieces", "2 of 2 pieces"),
                "\"pieces in Rust\" does not hold",
            ),
            // The present, of what was.
            (
                good.replace("differed", "differ"),
                "\"runs differ\" does not hold",
            ),
            (
                good.replace(";", "; every input gave the same output;"),
                "\"every input gave the same output\" does not hold",
            ),
            (
                format!("4 runs: {all}, all agree {day}; {since}"),
                "\"all agree\" does not hold",
            ),
            (
                format!("no run could be compared {day}; {since}"),
                "\"no run could be compared\" does not hold",
            ),
            (
                "its last result (2026-12-20 UTC) is from before the Rust of 2 pieces changed"
                    .into(),
                "\"its last result\" does not hold",
            ),
        ],
    );
    // The plan's order is another, and what else is the status cannot see.
    let order = aged(some.clone(), ORDER, FILES);
    let good = format!("3 of 4 runs differed ({all}) {day}; since then the plan's order changed");
    assert_eq!(real(&order, &good), Ok(()));
    let bad = good.replace("since then the", "since then only the");
    refused(&order, &[(bad, "no claim is known for \"only\"")]);
    // An old result that is no finding: no word of its outcome.
    let agreed = aged(inputs(4), changed(2, 0, 0), FILES);
    let good = "its last result (2026-12-20 UTC) is from before the Rust of 2 pieces changed";
    assert_eq!(real(&agreed, good), Ok(()));
    refused(
        &agreed,
        &[
            (
                format!("4 runs: {all}, all agreed (2026-12-20 UTC); {since}"),
                "\"since then\" does not hold",
            ),
            (
                good.replace("its last result", "all agreed, its last result"),
                "\"all agree\" does not hold",
            ),
            (
                good.replace("UTC)", "UTC; 1 of 2 pieces in Rust)"),
                "\"pieces in Rust\" does not hold",
            ),
        ],
    );
    // Each file as it became: one that came is not gone, nor changed.
    let usable = FilesSince { usable: 1, ..FILES };
    let came = aged(some.clone(), SAME, usable);
    let one = "1 file to stand beside the inputs";
    let good = format!("3 of 4 runs differed ({all}) {day}; since then {one} became usable");
    assert_eq!(real(&came, &good), Ok(()));
    refused(
        &came,
        &[
            (
                good.replace(
                    &format!("{one} became usable"),
                    "1 file put beside the inputs changed or is gone",
                ),
                "no claim is known for \"put\"",
            ),
            (
                good.replace("became usable", "went missing"),
                "\"file to stand beside the inputs went missing\" does not hold",
            ),
            (
                good.replace("became usable", "changed"),
                "\"file to stand beside the inputs changed\" does not hold",
            ),
            (
                good.replace("1 file to", "2 files to"),
                "\"files to stand beside the inputs became usable\" does not hold",
            ),
            (
                format!("3 of 4 runs differed ({all}) {day}; since then the plan's order changed"),
                "\"the plan's order changed\" does not hold",
            ),
        ],
    );
    let c = |r: &mut Report| r.pieces.push(piece("u-b", "c"));
    let not_linked = with_report(inputs(4), |r| {
        r.mixed_link = Some("ld: no".into());
        r.counts = Counts::default();
        c(r);
    });
    let same = "the pieces' Rust is the same since";
    let good = format!("the program did not link (2026-12-20 UTC); {same}");
    assert_eq!(real(&not_linked, &good), Ok(()));
    let bad = format!("the program did not link (2026-12-20 UTC), without the Rust of u-b; {same}");
    let why = "\"without the Rust of\" does not hold".to_string();
    assert_eq!(real(&not_linked, &bad), Err(why));
    let without = with_report(some, c);
    let good = format!("3 of 4 runs differ ({all}) {day}, without the Rust of u-b; {same}");
    assert_eq!(real(&without, &good), Ok(()));
    let bad = format!("3 of 4 runs differ ({all}) {day}; {same}");
    assert_eq!(real(&without, &bad), Err("\"u-b\" is left out".to_string()));
    // Nothing of the Rust: the command is there though all is the same.
    let nothing = format!("real inputs: no run was made {day}; {same}");
    let r = inputs(0);
    assert_eq!(
        hold_real(&format!("{nothing}: harness inputs check"), &r, None),
        Ok(())
    );
    assert_eq!(hold_real(&nothing, &r, None), Err("no command".into()));

    // The rows: a tick where none is due, one left out, and other words.
    let good = "| ✓ | A check | passes |\n";
    assert_eq!(hold_row(good, "A check", "passes", true), Ok(()));
    let without = "|   | A check | passes |\n";
    assert_eq!(hold_row(without, "A check", "passes", false), Ok(()));
    for (row, cell, tick) in [
        (good, "passes", false),
        (without, "passes", true),
        (good, "passes without the Rust of u-b", true),
    ] {
        assert!(hold_row(row, "A check", cell, tick).is_err(), "{row}");
    }
    let old = Worth::Finding { older: true };
    assert_eq!(hold_worth(old, false, true, true, true), Ok(()));
    for worth in [
        Worth::Finding { older: false },
        Worth::Clean,
        Worth::Elsewhere,
        Worth::Other,
    ] {
        assert!(hold_worth(worth, false, true, true, true).is_err());
    }
}
