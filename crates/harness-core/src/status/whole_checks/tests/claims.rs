//! Every word a line says is true of every result it speaks of, in every
//! room: a shorter form may say less, never more and never other. Each line
//! the code could print, over the whole grid of what a report and a project
//! can be, is held against the claims below, each with what has to be so for
//! it to be said. The page has the same in words (docs/SCHEMAS.md "What the
//! status says of the two checks of the whole program").

use super::*;

/// How many lines the two grids held when this was written.
const OWN_LINES: usize = 474_498;
const REAL_LINES: usize = 75_904;

/// Words a line may say of `T`, and when: `holds` is given what they are said
/// of, all that is said there, and the words.
struct Claim<T: ?Sized> {
    words: &'static str,
    holds: fn(&T, &str, &str) -> bool,
}

const fn claim<T: ?Sized>(words: &'static str, holds: fn(&T, &str, &str) -> bool) -> Claim<T> {
    Claim { words, holds }
}

/// Holds `said` against `claims`, in their order (one that holds another's
/// words stands before it), and gives back the words no claim is known for.
fn unclaimed<T: ?Sized>(claims: &[Claim<T>], of: &T, said: &str) -> Result<Vec<String>, String> {
    let mut left = said.to_string();
    for c in claims {
        while left.contains(c.words) {
            if !(c.holds)(of, said, c.words) {
                return Err(format!("\"{}\" does not hold", c.words));
            }
            left = left.replacen(c.words, " | ", 1);
        }
    }
    let words = left.split(|c: char| !(c.is_alphanumeric() || "-…".contains(c)));
    let words = words.filter(|w| w.contains(char::is_alphabetic));
    Ok(words.map(str::to_string).collect())
}

/// Every day of the grid as `D`.
fn days_as_d(line: &str) -> String {
    line.replace("2026-12-20 to 2026-12-26", "D")
        .replace("2026-12-20", "D")
        .replace("2026-12-26", "D")
}

/// The number right before `words`.
fn number(said: &str, words: &str) -> Option<usize> {
    let before = said.split_once(words)?.0;
    let last = before.split_whitespace().last()?;
    last.replace(',', "").parse().ok()
}

// ---- The project's own tests -------------------------------------------------

type Suites = [SuiteToday];

fn each(of: &Suites, is: impl Fn(&SuiteToday) -> bool) -> bool {
    !of.is_empty() && of.iter().all(is)
}

/// The pieces whose C was in the program, as a line names them.
fn c_of(s: &SuiteToday) -> Option<String> {
    let c: Vec<&Piece> = (s.report.accepted.iter())
        .filter(|p| p.in_use == "c")
        .collect();
    match c.as_slice() {
        [] => None,
        [one] => Some(one.unit.clone()),
        several => Some(format!("{} pieces", several.len())),
    }
}

/// Made here, the Rust and the suite the same now.
fn as_it_was(s: &SuiteToday) -> bool {
    s.made == Made::Here && s.since == SAME && s.text == SuiteText::Same
}

/// Made here, and did not pass with the Rust.
fn finding(s: &SuiteToday) -> bool {
    s.made == Made::Here && s.report.outcome == Outcome::RustDoesNotPass
}

fn no_word_of_rust(s: &SuiteToday) -> bool {
    !matches!(s.report.outcome, Outcome::Passes | Outcome::RustDoesNotPass)
}

fn ended(of: &Suites, outcome: Outcome) -> bool {
    each(of, |s| as_it_was(s) && s.report.outcome == outcome)
}

/// N pieces came into Rust, or left it, or their Rust changed: that number
/// for each, and nothing else became of the pieces that is not said too.
fn pieces_became(of: &Suites, said: &str, words: &str) -> bool {
    let n = number(said, words);
    let told = |n: usize, words: &str| n == 0 || said.contains(words);
    each(of, |s| {
        let since = &s.since;
        let this = match words.split_once(' ').expect("two words").1 {
            "came into Rust" => since.came,
            "left Rust" => since.left,
            "changed" => since.changed,
            other => panic!("{other}"),
        };
        Some(this) == n
            && this > 0
            && told(since.changed, "changed")
            && told(since.came, "came into Rust")
            && told(since.left, "left Rust")
    })
}

/// "6 pieces changed, came or left": the sum, and only what happened.
fn pieces_became_in_short(of: &Suites, said: &str, words: &str) -> bool {
    let n = number(said, words);
    each(of, |s| {
        let Since {
            changed,
            came,
            left,
            ..
        } = s.since;
        Some(changed + came + left) == n
            && (changed > 0) == words.contains("changed")
            && (came > 0) == words.contains("came")
            && (left > 0) == words.contains("left")
    })
}

/// What a line on own tests says of one group of results, and when it may.
const OWN_CLAIMS: &[Claim<Suites>] = &[
    // The Rust it did not pass with. With nothing after it that limits it, no
    // piece's C was in the program; "older", "of a day": Rust that ran is
    // another now.
    claim("with the Rust of D", |of, _, _| {
        each(of, |s| {
            finding(s) && c_of(s).is_none() && s.since.changed > 0
        })
    }),
    claim("with older Rust", |of, _, _| {
        each(of, |s| {
            finding(s) && c_of(s).is_none() && s.since.changed > 0
        })
    }),
    claim("with some of the Rust of D", |of, _, _| {
        each(of, |s| {
            finding(s) && c_of(s).is_some() && s.since.changed > 0
        })
    }),
    claim("with the Rust, as written D", |of, _, _| {
        each(of, |s| {
            finding(s) && c_of(s).is_none() && s.since == SAME && s.text == SuiteText::Changed
        })
    }),
    claim("with the Rust, without that of", |of, said, _| {
        each(of, |s| {
            let without = c_of(s).map(|c| format!("without that of {c}"));
            finding(s) && without.is_some_and(|w| said.contains(&w))
        })
    }),
    claim("with all or some of the Rust", |of, _, _| {
        each(of, finding)
            && of.iter().any(|s| c_of(s).is_some())
            && of.iter().any(|s| c_of(s).is_none())
    }),
    claim("with some of the Rust", |of, _, _| {
        each(of, |s| finding(s) && c_of(s).is_some())
    }),
    claim("with the Rust", |of, _, _| {
        each(of, |s| finding(s) && c_of(s).is_none() && s.since == SAME)
    }),
    // What became of the pieces since.
    claim("pieces changed, came or left", pieces_became_in_short),
    claim("pieces changed or came", pieces_became_in_short),
    claim("pieces changed or left", pieces_became_in_short),
    claim("pieces came or left", pieces_became_in_short),
    claim("piece came into Rust", pieces_became),
    claim("pieces came into Rust", pieces_became),
    claim("piece left Rust", pieces_became),
    claim("pieces left Rust", pieces_became),
    claim("piece changed", pieces_became),
    claim("pieces changed", pieces_became),
    claim("the Rust changed", |of, _, _| {
        each(of, |s| s.made == Made::Here && s.since.changed > 0)
    }),
    claim("the plan's order changed", |of, _, _| {
        each(of, |s| s.made == Made::Here && s.since.only_order)
    }),
    claim("the last change", |of, _, _| {
        each(of, |s| s.made == Made::Here && s.since != SAME)
    }),
    // The suite in the person's file.
    claim("gone from suites.toml", |of, _, _| {
        each(of, |s| s.made == Made::Here && s.text == SuiteText::Gone)
    }),
    claim("changed in suites.toml since", |of, _, _| {
        each(of, |s| s.made == Made::Here && s.text == SuiteText::Changed)
    }),
    claim("suites.toml cannot be read", |of, _, _| {
        each(of, |s| s.text == SuiteText::NotKnown)
    }),
    claim("cannot be held to it", |of, _, _| {
        each(of, |s| s.text == SuiteText::NotKnown)
    }),
    claim("no result yet", |of, _, _| of.is_empty()),
    // Where it was made.
    claim("came with this project", |of, _, _| {
        each(of, |s| s.made == Made::CameWith)
    }),
    claim(
        "not known to have been made on this computer",
        |of, _, _| each(of, |s| s.made == Made::NotKnown),
    ),
    claim("it is not known where", |of, _, _| {
        each(of, |s| s.made == Made::NotKnown)
    }),
    // What the last run found.
    claim("when last run", |of, _, _| {
        each(of, |s| finding(s) && !as_it_was(s))
    }),
    claim("did not pass", |of, _, _| {
        each(of, |s| finding(s) && !as_it_was(s))
    }),
    claim("does not pass with the C", |of, _, _| {
        ended(of, Outcome::CDoesNotPass)
    }),
    claim("does not pass", |of, _, _| {
        ended(of, Outcome::RustDoesNotPass)
    }),
    claim("do not pass", |of, _, _| {
        ended(of, Outcome::RustDoesNotPass)
    }),
    claim("passes with the stand-in", |of, _, _| {
        ended(of, Outcome::StandInPasses)
    }),
    claim("passes with a program that only fails", |of, _, _| {
        ended(of, Outcome::StandInPasses)
    }),
    claim("had not ended with the stand-in", |of, _, _| {
        ended(of, Outcome::StandInOutOfTime)
    }),
    claim(
        "had not ended with a program that only fails",
        |of, _, _| ended(of, Outcome::StandInOutOfTime),
    ),
    claim("could not be prepared", |of, _, _| {
        ended(of, Outcome::NotPrepared)
    }),
    claim("ran out of time with the C", |of, _, _| {
        ended(of, Outcome::OutOfTime)
    }),
    claim("could not be started", |of, _, _| {
        ended(of, Outcome::NotStarted)
    }),
    claim("ran with no piece's Rust in the program", |of, _, _| {
        ended(of, Outcome::NothingInRust)
    }),
    claim("ready, with no piece in Rust yet", |of, _, _| {
        ended(of, Outcome::NothingInRust) && each(of, |s| s.report.accepted.is_empty())
    }),
    claim("says nothing of the Rust", |of, _, _| {
        each(of, |s| as_it_was(s) && no_word_of_rust(s))
    }),
    claim("say nothing of the Rust", |of, _, _| {
        each(of, |s| as_it_was(s) && no_word_of_rust(s))
    }),
    claim("nothing is said of the Rust", |of, _, _| {
        each(of, |s| as_it_was(s) && no_word_of_rust(s))
    }),
    claim("without the Rust of", |of, said, _| {
        each(of, |s| {
            c_of(s).is_some_and(|c| said.contains(&format!("without the Rust of {c}")))
        })
    }),
    claim("without some of the Rust", |of, _, _| {
        each(of, |s| c_of(s).is_some())
    }),
    claim("passes", passes),
    claim("pass", passes),
    // How many it speaks of.
    claim("a result", |of, _, _| of.len() == 1),
    claim("results", |of, said, words| {
        number(said, words) == Some(of.len())
    }),
    claim("others", |of, said, words| {
        number(said, words) == Some(of.len())
    }),
    claim("other", |of, said, words| {
        number(said, words) == Some(of.len())
    }),
    claim("more", |of, said, words| {
        let named = 1 + said
            .split(" and ")
            .next()
            .unwrap_or("")
            .matches(", ")
            .count();
        number(said, words).map(|n| n + named) == Some(of.len())
    }),
    claim("suites", |of, said, words| {
        // "2 suites", and "2 of 3 suites": of those in the file.
        let n = match said.split_once(" of ") {
            Some((n, of)) if of.contains(" suites pass") => n.parse().ok(),
            _ => number(said, words),
        };
        // Of those with no result there is none to count here.
        of.is_empty() || n == Some(of.len())
    }),
];

/// Said of a pass alone; and unless the line says which Rust was not in the
/// program, all of it was.
fn passes(of: &Suites, said: &str, _: &str) -> bool {
    ended(of, Outcome::Passes) && (said.contains("without") || each(of, |s| c_of(s).is_none()))
}

/// Words that claim nothing of their own beside those above.
const PLAIN: &[&str] = &[
    "a", "and", "are", "before", "been", "cannot", "D", "has", "have", "is", "it", "last", "made",
    "of", "ran", "result", "Rust", "run", "since", "so", "the", "they", "was", "were", "UTC",
];

/// Whether running the tests would tell something of `s`, or take it out of
/// the report. With no suite in the file they do not run.
fn the_command_helps(s: &SuiteToday, in_file: Option<usize>) -> bool {
    let ready = s.report.outcome == Outcome::NothingInRust && s.report.accepted.is_empty();
    let told = s.made == Made::Here
        && match s.text {
            SuiteText::Gone => !finding(s),
            SuiteText::Changed | SuiteText::NotKnown => false,
            SuiteText::Same => s.since == SAME && (!no_word_of_rust(s) || ready),
        };
    in_file != Some(0) && !told
}

/// Holds every line that could be said of `suites` against the claims, and
/// the one that is printed against the width; how many lines there were.
fn hold_own(
    suites: Vec<SuiteToday>,
    no_result: &[&str],
    in_file: Option<usize>,
    tool: bool,
) -> usize {
    let tool = tool.then_some("t-src-main");
    let read = ot::ReportToday {
        suites,
        no_result: no_result.iter().map(|s| s.to_string()).collect(),
        in_file,
    };
    let command = command_line(OWN, tool);
    let lines = own_tests_lines(&read, &command);
    let mut groups: Vec<(Vec<SuiteToday>, usize)> = Vec::new();
    for (w, of) in groups_of(&read) {
        let of: Vec<SuiteToday> = of.into_iter().cloned().collect();
        let n = match w {
            Worth::NoResult => read.no_result.len(),
            _ => of.len(),
        };
        groups.push((of, n));
    }
    for line in &lines {
        if let Err(why) = hold_own_line(line, &command, &read, &groups) {
            panic!("{line}\n{why}\n{groups:#?}");
        }
    }
    let line = own_tests_line(&ot::Today::Read(read), REL, tool).expect("a line");
    assert!(lines.contains(&line), "{line}");
    if tool.is_none() {
        let columns = format!("status: {line}").chars().count();
        assert!(columns <= 100, "{columns}: {line}");
    }
    lines.len()
}

fn hold_own_line(
    line: &str,
    command: &str,
    read: &ot::ReportToday,
    groups: &[(Vec<SuiteToday>, usize)],
) -> Result<(), String> {
    let line = days_as_d(line);
    let said = line.strip_prefix("own tests: ").ok_or("of what?")?;
    let (said, asked) = match said.strip_suffix(&format!(": {command}")) {
        Some(said) => (said, true),
        None => (said, false),
    };
    let mut told = 0;
    for part in said.split("; ") {
        if [
            "the pieces' Rust is the same since",
            "the Rust is the same since",
        ]
        .contains(&part)
        {
            // Of all of them, whether or not each is told.
            if !each(&read.suites, |s| s.made == Made::Here && s.since == SAME) {
                return Err("the Rust is not the same since".into());
            }
        } else if let Some(n) = part.strip_suffix(" not shown") {
            let rest: usize = groups[told..].iter().map(|(_, n)| n).sum();
            if n.parse() != Ok(rest) || rest == 0 {
                return Err(format!("{rest} are not shown"));
            }
            told = usize::MAX;
        } else {
            let (of, n) = groups.get(told).ok_or("more is said than there is")?;
            let names: Vec<&str> = of.iter().map(|s| s.report.suite.name.as_str()).collect();
            let known = |w: &String| {
                let cut = w.strip_suffix('…');
                PLAIN.contains(&w.as_str())
                    || ["u-b", "pieces", "unit"].contains(&w.as_str())
                    || names.contains(&w.as_str())
                    || cut.is_some_and(|w| names.iter().any(|n| n.starts_with(w)))
            };
            let left = unclaimed(OWN_CLAIMS, of.as_slice(), part)?;
            if let Some(word) = left.iter().find(|w| !known(w)) {
                return Err(format!("no claim is known for \"{word}\""));
            }
            // Never left out, in any room.
            let here = |s: &SuiteToday| s.made == Made::Here;
            if of.iter().any(|s| here(s) && s.text == SuiteText::Gone)
                && !part.contains("gone from suites.toml")
            {
                return Err("it does not say that the suite is gone".into());
            }
            if of.iter().any(finding) && !part.contains("not pass") {
                return Err("the finding is left out".into());
            }
            if of.is_empty() && number(part, "suites").is_some_and(|m| m != *n) {
                return Err(format!("{n} have no result"));
            }
            told += 1;
        }
    }
    let shown = match told {
        usize::MAX => said.split("; ").count() - 1,
        all if all == groups.len() => all,
        _ => return Err("it does not say how many it leaves out".into()),
    };
    let helps = (groups[..shown].iter())
        .any(|(of, _)| of.is_empty() || of.iter().any(|s| the_command_helps(s, read.in_file)));
    match asked == helps {
        true => Ok(()),
        false => Err(format!("the command helps: {helps}")),
    }
}

/// What can have become of the pieces in Rust.
const EVERY_SINCE: [Since; 9] = [
    SAME,
    Since { changed: 2, ..SAME },
    Since { came: 1, ..SAME },
    Since { left: 2, ..SAME },
    Since {
        changed: 0,
        came: 1,
        left: 2,
        only_order: false,
    },
    Since {
        changed: 1,
        came: 2,
        left: 0,
        only_order: false,
    },
    Since {
        changed: 1,
        came: 0,
        left: 1,
        only_order: false,
    },
    Since {
        changed: 3,
        came: 1,
        left: 2,
        only_order: false,
    },
    ORDER,
];

/// One result of each kind there is: how it ended, what became of the Rust
/// and of the suite, where it was made, and which pieces' C it had.
fn kinds(outcomes: &[Outcome], made: &[Made]) -> Vec<SuiteToday> {
    let mut all = Vec::new();
    for outcome in outcomes {
        for since in EVERY_SINCE {
            for text in [
                SuiteText::Same,
                SuiteText::Changed,
                SuiteText::Gone,
                SuiteText::NotKnown,
            ] {
                for made in made {
                    for c in [&[][..], &["u-b"], &["u-b", "u-c"]] {
                        all.push(with(suite("cli", *outcome), |s| {
                            s.since = since;
                            s.text = text;
                            s.made = *made;
                            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
                            if *outcome == Outcome::NothingInRust {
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

/// How many suites the file can hold when `suites` stand so in it.
fn files_of(suites: &[SuiteToday]) -> Vec<Option<usize>> {
    let all = |text| suites.iter().all(|s| s.text == text);
    match (all(SuiteText::NotKnown), all(SuiteText::Gone)) {
        (true, _) => vec![None],
        (_, true) => vec![Some(0), Some(8)],
        _ => vec![Some(8)],
    }
}

#[test]
fn every_line_on_own_tests_says_only_what_is_so_of_all_it_speaks_of() {
    use Outcome::*;
    let mut held = 0;
    let everywhere = [Made::Here, Made::CameWith, Made::NotKnown];
    let every = [
        Passes,
        RustDoesNotPass,
        NothingInRust,
        CDoesNotPass,
        StandInPasses,
        StandInOutOfTime,
        NotPrepared,
        OutOfTime,
        NotStarted,
    ];
    // Each alone, with a long name too, and six alike with one of another day.
    for kind in kinds(&every, &everywhere) {
        let long = with(kind.clone(), |s| s.report.suite.name = "n".repeat(32));
        let mut several = vec![long.clone(); 6];
        several.push(with(long.clone(), |s| {
            s.report.ran_at = "2026-12-26T00:10:00Z".into();
        }));
        for suites in [vec![kind], vec![long], several] {
            for in_file in files_of(&suites) {
                for tool in [false, true] {
                    held += hold_own(suites.clone(), &[], in_file, tool);
                }
                if in_file == Some(8) {
                    held += hold_own(suites.clone(), &["unit"], in_file, false);
                }
            }
        }
    }
    // Any two made here, one of another day than the other.
    let mut two = kinds(&[Passes, RustDoesNotPass, CDoesNotPass], &[Made::Here]);
    two.retain(|s| s.report.accepted.len() < 3);
    for (i, a) in two.iter().enumerate() {
        for b in &two[i..] {
            // The file is read or it is not.
            if (a.text == SuiteText::NotKnown) != (b.text == SuiteText::NotKnown) {
                continue;
            }
            let b = with(b.clone(), |s| {
                s.report.suite.name = "env".into();
                s.report.ran_at = "2026-12-26T00:10:00Z".into();
            });
            let suites = vec![a.clone(), b];
            for in_file in files_of(&suites) {
                held += hold_own(suites.clone(), &[], in_file, false);
            }
        }
    }
    // Two that each lacked another piece's Rust.
    for a in kinds(&[Passes, RustDoesNotPass], &[Made::Here]) {
        let of = |unit: &str| {
            with(a.clone(), |s| {
                s.report.accepted = vec![piece("u-a", "rust"), piece(unit, "c")];
            })
        };
        let suites = vec![of("u-b"), of("u-c")];
        for in_file in files_of(&suites) {
            held += hold_own(suites.clone(), &[], in_file, false);
        }
    }
    // As many as when this was written, or more: none is left out unseen.
    assert!(held >= OWN_LINES, "{held}");
}

// ---- Many real inputs --------------------------------------------------------

/// Made here, and nothing it ran with is another now.
fn current(r: &ReportToday) -> bool {
    r.made == Made::Here && r.state == State::Fresh && r.since == SAME
}

fn outdated(r: &ReportToday) -> bool {
    r.made == Made::Here && r.state != State::Fresh
}

fn linked(r: &ReportToday) -> bool {
    r.report.mixed_link.is_none()
}

/// "3 of 5,784 runs differ", "1 of 5,784 runs differed".
fn differ(r: &ReportToday, said: &str, words: &str) -> bool {
    let c = &r.report.counts;
    let count = |s: &str| s.replace(',', "").parse::<u64>().ok();
    let these = |s: &str| {
        let (n, of) = s.split_once(" of ")?;
        Some((count(n)?, count(of.split_whitespace().next()?)?))
    };
    linked(r) && c.different > 0 && these(said) == Some((c.different, c.runs)) && {
        match words.ends_with("differed") {
            true => outdated(r),
            false => current(r),
        }
    }
}

/// The piece whose C was in the program, or how many.
fn without(r: &ReportToday, said: &str, words: &str) -> bool {
    let c: Vec<&Piece> = (r.report.pieces.iter())
        .filter(|p| p.in_use == "c")
        .collect();
    let of = match c.as_slice() {
        [] => return false,
        [one] => one.unit.clone(),
        several => format!("{} pieces", several.len()),
    };
    // An older report that lists the piece with the program's start does not
    // tell.
    let doubt = linked(r) && r.report.pieces.iter().any(|p| p.unit == "u-main");
    said.contains(&format!("{words} {of}")) && doubt == words.contains("perhaps")
}

fn one_output(r: &ReportToday) -> usize {
    let shapes = r.report.shapes.iter();
    shapes.filter(|s| s.one_result == Some(true)).count()
}

/// What a line on real inputs says of the report, and when it may.
const REAL_CLAIMS: &[Claim<ReportToday>] = &[
    claim("the pieces' Rust is the same since", |r, _, _| current(r)),
    claim("the Rust is the same since", |r, _, _| current(r)),
    claim("the plan's order changed", |r, _, _| {
        outdated(r) && r.state == State::OutOfDate && r.since.only_order
    }),
    claim("the last change", |r, _, _| outdated(r)),
    claim("when last run", |r, _, _| outdated(r)),
    claim("not run since", |r, _, _| outdated(r)),
    claim("no run could be compared", |r, _, _| {
        let c = &r.report.counts;
        current(r) && linked(r) && c.runs > 0 && c.identical + c.different == 0
    }),
    claim("could not be compared", |r, said, words| {
        let n = r.report.counts.skipped_total();
        current(r) && n > 0 && number(said, words) == Some(n as usize)
    }),
    claim("no run was made", |r, _, _| {
        current(r) && linked(r) && r.report.counts.runs == 0
    }),
    claim("the program did not link", |r, _, _| {
        r.made == Made::Here && !linked(r)
    }),
    claim("run differed", differ),
    claim("runs differed", differ),
    claim("run differs", differ),
    claim("runs differs", differ),
    claim("run differ", differ),
    claim("runs differ", differ),
    claim("all agree", all_agree),
    claim("it agrees", all_agree),
    claim("agree", |r, said, words| {
        let c = &r.report.counts;
        current(r) && linked(r) && number(said, words) == Some(c.identical as usize)
    }),
    claim("forms every input gave the same output", |r, said, _| {
        let (n, of) = (one_output(r), r.report.shapes.len());
        current(r) && said.contains(&format!("in {n} of {of} forms")) && n < of
    }),
    claim("every input gave the same output", |r, said, _| {
        // The README's words name the forms it is said of.
        let all = one_output(r) == r.report.shapes.len();
        current(r) && one_output(r) > 0 && (all || said.contains("run with"))
    }),
    claim("perhaps without the Rust of", |r, said, words| {
        current(r) && without(r, said, words)
    }),
    claim("without the Rust of", |r, said, words| {
        current(r) && without(r, said, words)
    }),
    claim("came with this project", |r, _, _| r.made == Made::CameWith),
    claim("not known to have been made on this computer", |r, _, _| {
        r.made == Made::NotKnown
    }),
    claim("it is not known where", |r, _, _| r.made == Made::NotKnown),
];

fn all_agree(r: &ReportToday, _: &str, _: &str) -> bool {
    let c = &r.report.counts;
    current(r) && linked(r) && c.runs > 0 && c.identical == c.runs
}

/// The words of a printed line that claim nothing beside those above.
const REAL_PLAIN: &[&str] = &[
    "a", "and", "before", "D", "in", "made", "of", "pieces", "report", "run", "runs", "the", "u-b",
    "UTC", "was",
];

/// How many lines it held.
fn hold_real(read: &ReportToday, tool: Option<&str>) -> usize {
    let command = command_line(INPUTS, tool);
    let today = Today::Read(Box::new(read.clone()));
    let printed = real_inputs_line(&today, Some("u-main"), REL, tool).expect("a line");
    let lines = real_inputs_lines(read, Some("u-main"), &command);
    assert!(lines.contains(&printed), "{printed}");
    for line in &lines {
        let fail = |why: String| panic!("{line}\n{why}\n{read:#?}");
        let text = days_as_d(line);
        let said = text.strip_prefix("real inputs: ").expect("of what");
        let asked = said.strip_suffix(&format!(": {command}"));
        // Up to date, running it again would tell nothing.
        if asked.is_some() == current(read) {
            fail("the command".into());
        }
        let said = asked.unwrap_or(said);
        match unclaimed(REAL_CLAIMS, read, said) {
            Err(why) => fail(why),
            // The README's longer words are its own; here they are printed
            // where they fit.
            Ok(left) if *line == printed => {
                let long = |w: &str| w.starts_with("nnn");
                if let Some(word) = (left.iter()).find(|w| !REAL_PLAIN.contains(&&***w) && !long(w))
                {
                    fail(format!("no claim is known for \"{word}\""));
                }
            }
            Ok(_) => {}
        }
        // Never left out, in any room.
        let finding = match (linked(read), read.report.counts.different > 0) {
            (false, _) => "did not link",
            (true, true) => "differ",
            (true, false) => "",
        };
        if read.made == Made::Here && !said.contains(finding) {
            fail("the finding is left out".into());
        }
    }
    lines.len()
}

#[test]
fn every_line_on_real_inputs_says_only_what_is_so() {
    let mut held = 0;
    let skip = |n: u64| BTreeMap::from([("c-timed-out".to_string(), n)]);
    // What the runs came to: how many differ, and how many could not be
    // compared, of `runs`.
    let mut reports = Vec::new();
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
            let mut r = inputs(runs);
            r.report.counts.different = different;
            r.report.counts.identical = runs - different - skipped;
            if skipped > 0 {
                r.report.counts.skipped = skip(skipped);
            }
            reports.push(r);
        }
    }
    let not_linked = with_report(inputs(4), |r| {
        r.mixed_link = Some("ld: no".into());
        r.counts = Counts::default();
    });
    reports.push(not_linked);
    // Of one form or two, every input of one of them, or of each, with one
    // output.
    let shapes: [&[Option<bool>]; 4] = [
        &[None],
        &[Some(true)],
        &[Some(true), None],
        &[Some(true), Some(true)],
    ];
    let long = "n".repeat(32);
    let c: [&[&str]; 4] = [&[], &["u-b"], &["u-b", "u-c"], &[&long]];
    for report in &reports {
        for shapes in shapes {
            for c in c {
                for start in [false, true] {
                    let read = with_report(report.clone(), |r| {
                        r.shapes = (shapes.iter())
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
                    for tool in [None, Some("t-src-main")] {
                        held += hold_real(&read, tool);
                        for (state, since) in OUT_OF_DATE {
                            let mut old = read.clone();
                            (old.state, old.since) = (state, since);
                            held += hold_real(&old, tool);
                        }
                        for made in [Made::CameWith, Made::NotKnown] {
                            let mut other = read.clone();
                            other.made = made;
                            held += hold_real(&other, tool);
                        }
                    }
                }
            }
        }
    }
    assert!(held >= REAL_LINES, "{held}");
}

fn with_report(mut read: ReportToday, change: impl FnOnce(&mut Report)) -> ReportToday {
    change(&mut read.report);
    read
}

/// The table itself refuses what it is there to refuse.
#[test]
fn the_claims_refuse_what_is_not_so() {
    let old = |since, c: &[&str]| {
        vec![with(suite("cli", Outcome::RustDoesNotPass), |s| {
            s.since = since;
            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
        })]
    };
    let holds = |of: &[SuiteToday], said: &str| unclaimed(OWN_CLAIMS, of, said).is_ok();
    let came = old(changed(0, 1, 0), &[]);
    assert!(!holds(&came, "cli did not pass with older Rust"));
    assert!(!holds(
        &came,
        "cli did not pass (D), before the Rust changed"
    ));
    assert!(!holds(
        &came,
        "cli did not pass before 2 pieces came into Rust"
    ));
    assert!(holds(
        &came,
        "cli did not pass before 1 piece came into Rust"
    ));
    let c = old(changed(1, 0, 0), &["u-b"]);
    assert!(!holds(&c, "cli did not pass with the Rust of D"));
    assert!(holds(&c, "cli did not pass with some of the Rust of D"));
    assert!(!holds(&c, "cli passes (D)"));
    let mut mixed = old(SAME, &["u-b"]);
    mixed.extend(old(SAME, &[]));
    assert!(!holds(
        &mixed,
        "cli and env do not pass with the Rust, without that of u-b"
    ));
    assert!(holds(
        &mixed,
        "cli and env do not pass with all or some of the Rust"
    ));
    assert_eq!(
        unclaimed(OWN_CLAIMS, mixed.as_slice(), "cli and env look broken"),
        Ok(["cli", "and", "env", "look", "broken"]
            .map(String::from)
            .to_vec())
    );
}
