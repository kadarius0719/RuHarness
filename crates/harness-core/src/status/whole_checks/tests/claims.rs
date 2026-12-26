//! Every word a line says is true, and nothing it has to say is left out.
//!
//! A line on own tests speaks of one result. [`OWN_CLAIMS`] holds every phrase
//! such a line may hold, each with what has to be so for it; a word no claim
//! knows fails. [`hold_own`] then asks that the line is full: the day, the
//! pieces, what is different now, a finding as one, the command. The grid is
//! every case one result can be: how it ended, what became of the pieces in
//! Rust, of the suite's text, where it was made, whether the file holds a
//! suite, with and without `--tool`. The numbers and the names in it are
//! examples: none, one, two and seven pieces' C.
//!
//! [`REAL_CLAIMS`] and [`hold_real`] do the same for real inputs, over what a
//! check can come to, with examples of the counts and of the forms.

use super::*;
use crate::features::Sample;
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

/// Everything that is different now, each with its number.
fn different(since: &Since, text: SuiteText, files: usize) -> Vec<String> {
    let s = |n: usize| if n == 1 { "" } else { "s" };
    let Since {
        changed,
        came,
        left,
        only_order,
    } = *since;
    let is = if files == 1 { "is" } else { "are" };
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
        (
            files > 0,
            format!(
                "{files} file{} put beside the inputs changed or {is} gone",
                s(files)
            ),
        ),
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
    claim("since then only the plan's order changed", |s, _, _| {
        here(s) && is_finding(s) && s.since == ORDER && s.text != SuiteText::Changed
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
    // Of a last result whose outcome is not said: the program with the Rust
    // was reached.
    claim("without the Rust of", |s, said, w| {
        here(s) && (of_the_rust(s) || ready(s)) && names_c(s, said, w)
    }),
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
            SuiteText::Gone => !is_finding(s),
            SuiteText::Changed | SuiteText::NotKnown => false,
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
    known.extend([changed, came, left, c.len().saturating_sub(6)].map(|n| n.to_string()));
    hold_claims(OWN_CLAIMS, s, said, &known)?;

    if s.text == SuiteText::Gone && !said.starts_with("gone from suites.toml; ") {
        return Err("that the suite is gone does not come first".into());
    }
    if !here(s) {
        return has(said, "its result ");
    }
    hold_day_and_changes(said, &s.report.ran_at, &different(&s.since, s.text, 0))?;
    if !c.is_empty() && (of_the_rust(s) || ready(s)) {
        has(said, &named(&c))?;
    }
    if is_finding(s) {
        has(said, "not pass with the Rust")?;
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

const EVERY_OUTCOME: [Outcome; 9] = [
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
                    for c in C {
                        // Days that differ, so that one said for all fails.
                        let day = 10 + all.len() % 19;
                        all.push(with(suite("cli", outcome), |s| {
                            (s.since, s.text, s.made) = (since, text, made);
                            s.report.ran_at = format!("2026-12-{day}T23:30:00Z");
                            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
                            if outcome == Outcome::NothingInRust {
                                s.report.accepted.remove(0);
                            }
                        }));
                    }
                }
            }
        }
    }
    all
}

/// Gives `f` the line on every case of one result, with and without `--tool`,
/// and the command that is to stand at its end.
fn each_suite_line(f: &mut dyn FnMut(&str, &SuiteToday, Option<&str>)) {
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
                f(&lines[before], &s, command.as_deref());
            }
        }
    }
}

#[test]
fn every_line_on_a_suite_is_true_and_full() {
    let mut held = 0;
    each_suite_line(&mut |line, s, command| {
        if let Err(why) = hold_own(line, s, command) {
            panic!("{line}\n{why}\n{s:#?}");
        }
        held += 1;
    });
    // Nine ways to end, nine of the pieces, three places, four of the C; of
    // the text four, one of them twice; two tools.
    assert_eq!(held, 9 * 9 * 3 * 4 * 5 * 2);
}

// ---- Many real inputs --------------------------------------------------------

/// Made here, and nothing it was made of is another now.
fn current(r: &ReportToday) -> bool {
    r.made == Made::Here && r.since == SAME && r.other_files == 0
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
    compared(r) && number(said, words) == Some(r.report.counts.runs as usize)
}

fn files_of(r: &ReportToday, said: &str, words: &str) -> bool {
    compared(r) && number(said, words) == Some(r.report.counts.inputs_run)
}

fn forms_of(r: &ReportToday, said: &str, words: &str) -> bool {
    compared(r) && number(said, words) == Some(r.report.shapes.len())
}

/// All of them, now or then.
fn all_agree(r: &ReportToday, _: &str, words: &str) -> bool {
    let c = &r.report.counts;
    let when = match words.ends_with("agreed") {
        true => outdated(r),
        false => current(r),
    };
    when && compared(r) && c.identical == c.runs
}

fn some_agree(r: &ReportToday, said: &str, words: &str) -> bool {
    let c = &r.report.counts;
    let when = match words.ends_with("agreed") {
        true => outdated(r),
        false => current(r),
    };
    when && compared(r) && number(said, words) == Some(c.identical as usize)
}

/// How many forms every input gave one output in; none when a run differed.
fn one_output(r: &ReportToday) -> usize {
    let one = r
        .report
        .shapes
        .iter()
        .filter(|s| s.one_result == Some(true));
    match compared(r) && r.report.counts.different == 0 {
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

/// The pieces whose C was in a program that linked. An older report that lists
/// the piece with the program's start does not tell whether it was.
fn real_names_c(r: &ReportToday, said: &str, words: &str) -> bool {
    let c = marked(&r.report.pieces);
    let doubt = r.report.pieces.iter().any(|p| p.unit == "u-main");
    r.made == Made::Here
        && linked(r)
        && !c.is_empty()
        && doubt == words.starts_with("perhaps")
        && doubt == said.contains("perhaps")
        && said.contains(&format!("{words} {}", named(&c)))
}

fn other_files(r: &ReportToday, said: &str, words: &str) -> bool {
    outdated(r) && r.other_files > 0 && number(said, words) == Some(r.other_files)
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
    claim("since then only the plan's order changed", |r, _, _| {
        outdated(r) && r.since == ORDER && r.other_files == 0
    }),
    claim("since then", |r, _, _| outdated(r)),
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
    claim("file put beside the inputs changed or is gone", other_files),
    claim(
        "files put beside the inputs changed or are gone",
        other_files,
    ),
    // What the runs came to.
    claim("the program did not link", |r, _, _| {
        r.made == Made::Here && !linked(r)
    }),
    claim("no run was made", |r, _, _| {
        r.made == Made::Here && linked(r) && r.report.counts.runs == 0
    }),
    claim("no run could be compared", |r, _, _| {
        r.made == Made::Here && linked(r) && r.report.counts.runs > 0 && !compared(r)
    }),
    claim("run differed", differ),
    claim("runs differed", differ),
    claim("run differs", differ),
    claim("runs differs", differ),
    claim("runs differ", differ),
    claim("all agreed", all_agree),
    claim("it agreed", all_agree),
    claim("all agree", all_agree),
    claim("it agrees", all_agree),
    claim("agreed", some_agree),
    claim("agree", some_agree),
    claim("could not be compared", |r, said, w| {
        let n = r.report.counts.skipped_total();
        compared(r) && n > 0 && number(said, w) == Some(n as usize)
    }),
    // Of how many files, in how many forms.
    claim("one of the judge's own samples", |r, _, _| {
        compared(r) && r.report.counts.inputs_run == 1
    }),
    claim("all of them the judge's own samples", |r, _, _| {
        compared(r) && (2..=Sample::ALL.len()).contains(&r.report.counts.inputs_run)
    }),
    claim("of them the judge's own samples", |r, said, w| {
        let samples = Sample::ALL.len();
        r.report.counts.inputs_run > samples && number(said, w) == Some(samples)
    }),
    claim("of them not run", |r, said, w| {
        let not = r.report.shapes.iter().filter(|s| !s.was_run()).count();
        not > 0 && number(said, w) == Some(not)
    }),
    // One output for every input.
    claim(
        "in each way it was run, every input gave the same output",
        |r, _, _| in_all_forms(r) && r.report.shapes.len() > 1,
    ),
    claim(
        "run with -c, every input gave the same output",
        |r, _, _| in_some_forms(r),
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
    // Up to date, the command would tell nothing.
    let said = match current(r) {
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
        r.other_files as u64,
        c.len().saturating_sub(6) as u64,
    ];
    known.extend(numbers.map(thousands));
    hold_claims(REAL_CLAIMS, r, said, &known)?;

    if r.made != Made::Here {
        return Ok(());
    }
    let different = different(&r.since, SuiteText::Same, r.other_files);
    hold_day_and_changes(said, &r.report.ran_at, &different)?;
    if different.is_empty() {
        has(said, "; the pieces' Rust is the same since")?;
    }
    if !linked(r) {
        return has(said, "the program did not link");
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
    // One run shows no more than one behaviour, and says so itself.
    if one_output(r) > 0 && (counts.runs > 1) {
        has(said, "every input gave the same output")?;
    }
    Ok(())
}

/// What a check can come to: how many runs differ, and how many could not be
/// compared, of `runs`; and a program that did not link.
fn every_count() -> Vec<ReportToday> {
    let mut all = Vec::new();
    for runs in [0, 1, 2, 4, 5_784, 130_000] {
        for (different, skipped) in [
            (0, 0),
            (1, 0),
            (runs, 0),
            (0, 1),
            (1, 1),
            (0, runs),
            (runs / 2, runs / 4),
        ] {
            if different + skipped > runs {
                continue;
            }
            all.push(with_report(inputs(runs), |r| {
                r.counts.different = different;
                r.counts.identical = runs - different - skipped;
                if skipped > 0 {
                    r.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), skipped)]);
                }
            }));
        }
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

/// Gives `f` the line on every case of a report, with and without `--tool`.
fn each_real_line(f: &mut dyn FnMut(&str, &ReportToday, Option<&str>)) {
    let mut say = |r: &ReportToday| {
        for tool in TOOLS {
            let today = Today::Read(Box::new(r.clone()));
            let line = real_inputs_line(&today, Some("u-main"), REL, tool).expect("a line");
            f(&line, r, tool);
        }
    };
    for (i, report) in every_count().into_iter().enumerate() {
        for forms in FORMS {
            for c in C {
                for start in [false, true] {
                    let read = with_report(report.clone(), |r| {
                        r.ran_at = format!("2026-12-{}T23:30:00Z", 10 + i % 19);
                        r.shapes = (forms.iter())
                            .map(|one| Shape {
                                one_result: *one,
                                ..r.shapes[0].clone()
                            })
                            .collect();
                        r.pieces.extend(c.iter().map(|u| piece(u, "c")));
                        if start {
                            r.pieces.push(piece("u-main", "rust"));
                        }
                    });
                    for since in EVERY_SINCE {
                        for other_files in [0, 1, 2] {
                            say(&aged(read.clone(), since, other_files));
                        }
                    }
                    for made in [Made::CameWith, Made::NotKnown] {
                        let mut other = read.clone();
                        other.made = made;
                        say(&other);
                    }
                }
            }
        }
    }
}

#[test]
fn every_line_on_real_inputs_is_true_and_full() {
    let mut held = 0;
    each_real_line(&mut |line, r, tool| {
        if let Err(why) = hold_real(line, r, tool) {
            panic!("{line}\n{why}\n{r:#?}");
        }
        held += 1;
    });
    assert_eq!(held, every_count().len() * 4 * 4 * 2 * (9 * 3 + 2) * 2);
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
    each_suite_line(&mut |line, s, _| printed(line, &s.report.ran_at));
    each_real_line(&mut |line, r, _| printed(line, &r.report.ran_at));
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
    // Of a finding, with a piece that came into Rust since.
    let came = finding(changed(0, 1, 0), &[]);
    let good = "did not pass with the Rust (2026-12-20 UTC); since then 1 piece came into Rust";
    assert_eq!(own(&came, good), Ok(()));
    for (bad, why) in [
        // The day left out, another day, a day that is nobody's.
        (
            "did not pass with the Rust; since then 1 piece came into Rust",
            "\"2026-12-20 UTC\" is left out",
        ),
        (
            "did not pass with the Rust (2026-12-21 UTC); since then 1 piece came into Rust",
            "no claim is known for \"2026-12-21\"",
        ),
        (
            "did not pass with the Rust (2026-12-20); since then 1 piece came into Rust",
            "\"2026-12-20 UTC\" is left out",
        ),
        // What is different now: left out, another number, another thing.
        (
            "did not pass with the Rust (2026-12-20 UTC)",
            "\"1 piece came into Rust\" is left out",
        ),
        (
            "did not pass with the Rust (2026-12-20 UTC); since then 2 pieces came into Rust",
            "\"pieces came into Rust\" does not hold",
        ),
        (
            "did not pass with older Rust (2026-12-20 UTC); since then 1 piece came into Rust",
            "no claim is known for \"did\"",
        ),
        (
            "did not pass with the Rust (2026-12-20 UTC); since then the Rust of 1 piece changed",
            "\"piece changed\" does not hold",
        ),
        (
            "did not pass with the Rust (2026-12-20 UTC); the pieces' Rust is the same since",
            "\"the pieces' Rust is the same since\" does not hold",
        ),
        // A finding as none, or as one of today.
        (
            "its last result (2026-12-20 UTC) is from before 1 piece came into Rust",
            "\"from before\" does not hold",
        ),
        (
            "does not pass with the Rust (2026-12-20 UTC); since then 1 piece came into Rust",
            "\"does not pass with the Rust\" does not hold",
        ),
    ] {
        assert_eq!(own(&came, bad), Err(why.to_string()), "{bad}");
    }
    // The pieces: none named, not all of them, and more than there are.
    let c = finding(changed(1, 0, 0), &["u-b", "u-c"]);
    let since = "(2026-12-20 UTC); since then the Rust of 1 piece changed";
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
    // Gone is said first; the command only where it helps, and always there.
    let gone = with(came.clone(), |s| s.text = SuiteText::Gone);
    let is = |said: &str, command| hold_own(&format!("own tests: cli: {said}"), &gone, command);
    let good = "did not pass with the Rust (2026-12-20 UTC); since then 1 piece came into Rust";
    assert_eq!(is(&format!("gone from suites.toml; {good}"), None), Ok(()));
    assert!(is(good, None).is_err());
    assert!(is(&format!("{good}; gone from suites.toml"), None).is_err());
    assert!(is(&format!("gone from suites.toml; {good}"), Some(run)).is_err());
    assert!(is(&format!("gone from suites.toml; {good}: {run}"), None).is_err());

    // Real inputs: up to date, out of date, and a program that did not link.
    let all = "4 files, 3 of them the judge's own samples, in 1 form";
    let day = "(2026-12-20 UTC)";
    let some = with_report(inputs(4), |r| {
        (r.counts.different, r.counts.identical) = (3, 1);
    });
    let old = aged(some.clone(), changed(2, 0, 0), 0);
    let real = |r: &ReportToday, said: &str| {
        let command = if current(r) {
            ""
        } else {
            ": harness inputs check"
        };
        hold_real(&format!("real inputs: {said}{command}"), r, None)
    };
    let since = "since then the Rust of 2 pieces changed";
    let good = format!("3 of 4 runs differed ({all}) {day}; {since}");
    assert_eq!(real(&old, &good), Ok(()));
    for (bad, why) in [
        // The third review's line: no day, nothing of what is different.
        (
            "3 of 4 runs differed when last run".to_string(),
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
            format!("3 of 5 runs differed ({all}) {day}; {since}"),
            "\"runs differed\" does not hold",
        ),
        (
            format!("3 of 4 runs differ ({all}) {day}; {since}"),
            "\"runs differ\" does not hold",
        ),
        (
            format!("4 runs: {all}, all agreed {day}; {since}"),
            "\"all agreed\" does not hold",
        ),
        (
            format!("no run could be compared {day}; {since}"),
            "\"no run could be compared\" does not hold",
        ),
        (
            format!("3 of 4 runs differed ({all}) {day}; since then only the plan's order changed"),
            "\"since then only the plan's order changed\" does not hold",
        ),
    ] {
        assert_eq!(real(&old, &bad), Err(why.to_string()), "{bad}");
    }
    let c = |r: &mut Report| r.pieces.push(piece("u-b", "c"));
    let not_linked = with_report(inputs(4), |r| {
        r.mixed_link = Some("ld: no".into());
        r.counts = Counts::default();
        c(r);
    });
    let same = "the pieces' Rust is the same since";
    let good = format!("the program did not link {day}; {same}");
    assert_eq!(real(&not_linked, &good), Ok(()));
    let bad = format!("the program did not link {day}, without the Rust of u-b; {same}");
    let why = "\"without the Rust of\" does not hold".to_string();
    assert_eq!(real(&not_linked, &bad), Err(why));
    let without = with_report(some, c);
    let good = format!("3 of 4 runs differ ({all}) {day}, without the Rust of u-b; {same}");
    assert_eq!(real(&without, &good), Ok(()));
    let bad = format!("3 of 4 runs differ ({all}) {day}; {same}");
    assert_eq!(real(&without, &bad), Err("\"u-b\" is left out".to_string()));
}
