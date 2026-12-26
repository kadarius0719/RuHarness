//! Every line, each state once, the expected texts written by hand.

mod claims;

use super::*;
use crate::inputs_check::{Counts, Report, ReportToday, Shape, Today};
use crate::own_tests::{Suite, SuiteReport};
use std::path::PathBuf;

const REL: &str = "migration";
const SAME: Since = Since {
    changed: 0,
    came: 0,
    left: 0,
    only_order: false,
};

fn changed(changed: usize, came: usize, left: usize) -> Since {
    Since {
        changed,
        came,
        left,
        only_order: false,
    }
}

fn piece(unit: &str, in_use: &str) -> Piece {
    Piece {
        unit: unit.into(),
        rust: "blake3:00".into(),
        in_use: in_use.into(),
    }
}

/// A suite's result, made here on 2026-12-20, of Rust that is still the same.
fn suite(name: &str, outcome: Outcome) -> SuiteToday {
    SuiteToday {
        report: SuiteReport {
            suite: Suite {
                name: name.into(),
                first: Vec::new(),
                run: "sh t.sh {program}".into(),
                program: None,
                env: BTreeMap::new(),
                minutes: 30,
            },
            ran_at: "2026-12-20T23:30:00Z".into(),
            outcome,
            program: "p".into(),
            pieces: 2,
            stay_c: 0,
            accepted: vec![piece("u-a", "rust")],
            runs: Vec::new(),
        },
        made: Made::Here,
        since: SAME,
        text: SuiteText::Same,
    }
}

fn with(mut s: SuiteToday, change: impl FnOnce(&mut SuiteToday)) -> SuiteToday {
    change(&mut s);
    s
}

fn own_of(suites: Vec<SuiteToday>, no_result: &[&str], in_file: Option<usize>) -> String {
    let today = ot::Today::Read(ot::ReportToday {
        suites,
        no_result: no_result.iter().map(|s| s.to_string()).collect(),
        in_file,
    });
    let line = own_tests_line(&today, REL, None).expect("a line");
    let columns = format!("status: {line}").chars().count();
    assert!(columns <= 100, "{columns}: {line}");
    line
}

/// The line on these suites, every one of them in the file.
fn own(suites: Vec<SuiteToday>) -> String {
    let n = suites.len();
    own_of(suites, &[], Some(n))
}

#[test]
fn own_tests_that_pass_are_said_with_what_was_compared() {
    use Outcome::Passes;
    assert_eq!(own_tests_line(&ot::Today::None, REL, None), None);
    assert_eq!(
        own(vec![suite("cli", Passes)]),
        "own tests: cli passes (2026-12-20 UTC); the pieces' Rust is the same since"
    );
    let later = with(suite("unit", Passes), |s| {
        s.report.ran_at = "2026-12-26T00:10:00Z".into();
    });
    assert_eq!(
        own(vec![suite("cli", Passes), later]),
        "own tests: 2 of 2 suites pass (2026-12-20 to 2026-12-26); the pieces' Rust is the \
         same since"
    );
    // A pass is never said of Rust that was not in the program.
    let without = |c: &[&str]| {
        with(suite("cli", Passes), |s| {
            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
        })
    };
    assert_eq!(
        own(vec![without(&["u-b"])]),
        "own tests: cli passes without the Rust of u-b (2026-12-20); the Rust is the same since"
    );
    assert_eq!(
        own(vec![without(&["u-b", "u-c"]), suite("unit", Passes)]),
        "own tests: cli passes without the Rust of 2 pieces (2026-12-20 UTC); 1 other passes"
    );
    let long = "n".repeat(32);
    let long = with(without(&[&long]), |s| s.report.suite.name = long.clone());
    assert_eq!(
        own(vec![long]),
        "own tests: nnnnnnnnnnnn… passes without some of the Rust (2026-12-20)"
    );
}

#[test]
fn a_finding_leads_the_line_by_its_name() {
    use Outcome::{Passes, RustDoesNotPass};
    let finding = |name: &str| suite(name, RustDoesNotPass);
    assert_eq!(
        own(vec![finding("cli")]),
        "own tests: cli does not pass with the Rust (2026-12-20); the pieces' Rust is the same since"
    );
    assert_eq!(
        own(vec![suite("unit", Passes), finding("cli")]),
        "own tests: cli does not pass with the Rust (2026-12-20 UTC); 1 other passes"
    );
    assert_eq!(
        own(vec![finding("cli"), finding("unit"), finding("long")]),
        "own tests: cli and 2 more do not pass with the Rust (2026-12-20); the Rust is the same \
         since"
    );
    assert_eq!(
        own(vec![with(finding("cli"), |s| {
            s.report.accepted.push(piece("u-b", "c"));
        })]),
        "own tests: cli does not pass with the Rust, without that of u-b (2026-12-20 UTC)"
    );
    // With other Rust, and with other lines of the suite, it is an old one.
    assert_eq!(
        own(vec![with(finding("cli"), |s| s.since = changed(2, 0, 0))]),
        "own tests: cli did not pass with the Rust of 2026-12-20 UTC: harness own-tests run"
    );
    assert_eq!(
        own(vec![with(finding("cli"), |s| s.text = SuiteText::Changed)]),
        "own tests: cli did not pass with the Rust, as written 2026-12-20 UTC: harness own-tests run"
    );
}

const ORDER: Since = Since {
    only_order: true,
    ..SAME
};

/// What each says of itself beside a suite that passes, too, where there is
/// less room.
#[test]
fn an_old_finding_says_what_changed_and_no_more() {
    use Outcome::{Passes, RustDoesNotPass};
    let old = |name: &str, since: Since, text: SuiteText| {
        with(suite(name, RustDoesNotPass), |s| {
            s.since = since;
            s.text = text;
        })
    };
    let pass = || suite("unit", Passes);
    let same = SuiteText::Same;
    // The Rust.
    assert_eq!(
        own(vec![old("cli", changed(2, 0, 0), same), pass()]),
        "own tests: cli did not pass with the Rust of 2026-12-20; 1 not shown: harness own-tests \
         run"
    );
    assert_eq!(
        own(vec![old("bigger", changed(2, 0, 0), same), pass()]),
        "own tests: bigger did not pass with older Rust; 1 not shown: harness own-tests run"
    );
    // No more than the plan's order: the Rust is no older.
    for text in [same, SuiteText::Changed] {
        assert_eq!(
            own(vec![old("cli", ORDER, text)]),
            "own tests: cli did not pass before the plan's order changed: harness own-tests run"
        );
        assert_eq!(
            own(vec![old("cli", ORDER, text), pass()]),
            "own tests: cli did not pass when last run (2026-12-20); 1 not shown: harness \
             own-tests run"
        );
    }
    // The suite's own lines.
    assert_eq!(
        own(vec![old("bigger", SAME, SuiteText::Changed), pass()]),
        "own tests: bigger did not pass when last run; 1 not shown: harness own-tests run"
    );
    // One cause for one, another for the other: what holds for both.
    for (one, other) in [
        ((SAME, SuiteText::Changed), (changed(1, 0, 0), same)),
        ((ORDER, same), (changed(1, 0, 0), same)),
        ((ORDER, same), (SAME, SuiteText::Changed)),
    ] {
        assert_eq!(
            own(vec![old("cli", one.0, one.1), old("env", other.0, other.1)]),
            "own tests: cli and env did not pass when last run (2026-12-20 UTC): harness \
             own-tests run"
        );
    }
}

/// The Rust it failed with is all still there when a piece only came into
/// Rust since, or only left it: nothing calls it older, or changed.
#[test]
fn rust_that_only_came_or_left_makes_none_older() {
    use Outcome::{Passes, RustDoesNotPass};
    let of = |name: &str, outcome, since, text| {
        with(suite(name, outcome), |s| {
            s.since = since;
            s.text = text;
        })
    };
    let run = ": harness own-tests run";
    for (since, words, day) in [
        (changed(0, 1, 0), "before 1 piece came into Rust", ""),
        (
            changed(0, 0, 2),
            "before 2 pieces left Rust",
            " (2026-12-20),",
        ),
    ] {
        let old = |name| of(name, RustDoesNotPass, since, SuiteText::Same);
        assert_eq!(
            own(vec![old("the-old-one")]),
            format!("own tests: the-old-one did not pass {words}{run}")
        );
        assert_eq!(
            own(vec![old("the-old-one"), suite("unit", Passes)]),
            format!("own tests: the-old-one did not pass when last run; 1 not shown{run}")
        );
        let gone = |outcome| vec![of("cli", outcome, since, SuiteText::Gone)];
        assert_eq!(
            own_of(gone(RustDoesNotPass), &[], Some(1)),
            format!("own tests: cli, gone from suites.toml, did not pass (2026-12-20){run}")
        );
        assert_eq!(
            own_of(gone(RustDoesNotPass), &[], Some(0)),
            format!("own tests: cli, gone from suites.toml, did not pass{day} {words}")
        );
        // An old pass, alone, and beside one that stands.
        let pass = |name| of(name, Passes, since, SuiteText::Same);
        assert_eq!(
            own(vec![pass("cli")]),
            format!("own tests: run 2026-12-20 UTC, {words}{run}")
        );
        assert_eq!(
            own(vec![pass("cli"), suite("unit", Passes)]),
            format!("own tests: cli ran 2026-12-20, before the last change; 1 other passes{run}")
        );
    }
    assert_eq!(
        own(vec![of(
            "cli",
            RustDoesNotPass,
            changed(0, 0, 1),
            SuiteText::Same
        )]),
        format!("own tests: cli did not pass (2026-12-20), before 1 piece left Rust{run}")
    );
    // Different things became of two: neither is said of both.
    assert_eq!(
        own(vec![
            of("cli", Passes, changed(1, 0, 0), SuiteText::Same),
            of("env", Passes, changed(0, 1, 0), SuiteText::Same),
        ]),
        format!("own tests: run 2026-12-20 UTC, before the last change{run}")
    );
}

/// A finding made with a piece's C in the program is none of all the Rust.
#[test]
fn a_finding_says_when_a_piece_was_c() {
    use Outcome::RustDoesNotPass;
    let of = |name: &str, c: &[&str], since, text| {
        with(suite(name, RustDoesNotPass), |s| {
            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
            s.since = since;
            s.text = text;
        })
    };
    let run = ": harness own-tests run";
    let same = SuiteText::Same;
    // As it stands: one with all the Rust beside one without a piece's, then
    // two without another piece's each.
    assert_eq!(
        own(vec![
            of("cli", &["u-b"], SAME, same),
            of("env", &[], SAME, same)
        ]),
        "own tests: cli and env do not pass with all or some of the Rust (2026-12-20 UTC)"
    );
    assert_eq!(
        own(vec![
            of("cli", &["u-b"], SAME, same),
            of("env", &["u-c"], SAME, same)
        ]),
        "own tests: cli and env do not pass with some of the Rust (2026-12-20 UTC)"
    );
    // An old one, and one whose suite was written otherwise or is gone.
    let c = &["u-b"];
    assert_eq!(
        own(vec![of("cli", c, changed(1, 0, 0), same)]),
        format!("own tests: cli did not pass with some of the Rust of 2026-12-20 UTC{run}")
    );
    assert_eq!(
        own(vec![of("cli", c, SAME, SuiteText::Changed)]),
        format!("own tests: cli did not pass with some of the Rust (2026-12-20 UTC){run}")
    );
    let gone = |since| of("cli", c, since, SuiteText::Gone);
    assert_eq!(
        own_of(vec![gone(SAME)], &[], Some(0)),
        "own tests: cli, gone from suites.toml, did not pass with some of the Rust (2026-12-20 UTC)"
    );
    assert_eq!(
        own_of(vec![gone(changed(1, 0, 0))], &[], Some(0)),
        "own tests: cli, gone from suites.toml, did not pass with some of the Rust of 2026-12-20 UTC"
    );
    assert_eq!(
        own_of(vec![gone(SAME)], &[], Some(1)),
        format!("own tests: cli, gone from suites.toml, did not pass (2026-12-20){run}")
    );
}

/// That a suite is gone from the file is said of its result in every room,
/// and first.
#[test]
fn a_suite_gone_from_the_file_is_said_so_first() {
    use Outcome::{Passes, RustDoesNotPass};
    let gone = |outcome, since| {
        with(suite("cli", outcome), |s| {
            s.text = SuiteText::Gone;
            s.since = since;
        })
    };
    let finding = |since| gone(RustDoesNotPass, since);
    let run = ": harness own-tests run";
    // With suites in the file, running them takes it out of the report.
    for (since, words) in [
        (SAME, "did not pass (2026-12-20)"),
        (changed(3, 0, 0), "did not pass with older Rust"),
        (ORDER, "did not pass (2026-12-20)"),
    ] {
        let today = ot::Today::Read(ot::ReportToday {
            suites: vec![finding(since)],
            no_result: Vec::new(),
            in_file: Some(1),
        });
        assert_eq!(
            own_tests_line(&today, REL, None).unwrap(),
            format!("own tests: cli, gone from suites.toml, {words}{run}")
        );
        assert_eq!(
            own_of(vec![finding(since)], &["unit"], Some(1)),
            format!("own tests: cli, gone from suites.toml, did not pass; 1 not shown{run}")
        );
        assert_eq!(
            own_of(vec![finding(since), suite("unit", Passes)], &[], Some(1)),
            format!("own tests: cli, gone from suites.toml, did not pass; 1 not shown{run}")
        );
    }
    // With none, the command would run nothing: it is not given.
    for (since, words) in [
        (SAME, "did not pass with the Rust (2026-12-20 UTC)"),
        (
            changed(3, 0, 0),
            "did not pass with the Rust of 2026-12-20 UTC",
        ),
        (ORDER, "did not pass before the plan's order changed"),
    ] {
        assert_eq!(
            own_of(vec![finding(since)], &[], Some(0)),
            format!("own tests: cli, gone from suites.toml, {words}")
        );
    }
    // Any other result of one asks for nothing.
    for (since, words) in [
        (SAME, "last run 2026-12-20 UTC"),
        (
            changed(3, 0, 0),
            "last run 2026-12-20, before the Rust changed",
        ),
        (ORDER, "last run 2026-12-20, before the last change"),
    ] {
        assert_eq!(
            own_of(vec![gone(Passes, since)], &[], Some(1)),
            format!("own tests: cli is gone from suites.toml ({words})")
        );
    }
}

#[test]
fn a_result_of_other_rust_is_old_and_no_pass() {
    use Outcome::Passes;
    let old = |since: Since| own(vec![with(suite("cli", Passes), |s| s.since = since)]);
    assert_eq!(
        old(changed(3, 0, 0)),
        "own tests: run 2026-12-20 UTC, before the Rust of 3 pieces changed: harness own-tests run"
    );
    assert_eq!(
        old(changed(0, 1, 0)),
        "own tests: run 2026-12-20 UTC, before 1 piece came into Rust: harness own-tests run"
    );
    assert_eq!(
        old(changed(0, 0, 2)),
        "own tests: run 2026-12-20 UTC, before 2 pieces left Rust: harness own-tests run"
    );
    assert_eq!(
        old(changed(3, 1, 2)),
        "own tests: run 2026-12-20, before 6 pieces changed, came or left: harness own-tests run"
    );
    assert_eq!(
        before(&[changed(3, 1, 2)])[0],
        "before the Rust of 3 pieces changed, 1 piece came into Rust and 2 pieces left Rust"
    );
    assert_eq!(
        old(Since {
            only_order: true,
            ..SAME
        }),
        "own tests: run 2026-12-20 UTC, before the plan's order changed: harness own-tests run"
    );
    // Beside one that still stands, which alone is counted among the passes.
    assert_eq!(
        own(vec![
            suite("unit", Passes),
            with(suite("cli", Passes), |s| s.since = changed(1, 0, 0)),
        ]),
        "own tests: cli ran 2026-12-20, before the Rust changed; 1 not shown: harness own-tests run"
    );
}

#[test]
fn the_file_of_suites_is_held_to_what_ran() {
    use Outcome::Passes;
    let cli = |text| with(suite("cli", Passes), |s| s.text = text);
    assert_eq!(
        own(vec![cli(SuiteText::Changed)]),
        "own tests: cli changed in suites.toml since it ran (2026-12-20 UTC): harness own-tests run"
    );
    assert_eq!(
        own_of(vec![cli(SuiteText::Gone)], &[], Some(0)),
        "own tests: cli is gone from suites.toml (last run 2026-12-20 UTC)"
    );
    assert_eq!(
        own_of(vec![suite("cli", Passes)], &["unit"], Some(2)),
        "own tests: unit has no result yet; 1 other passes (2026-12-20 UTC): harness own-tests run"
    );
    assert_eq!(
        own_of(Vec::new(), &["cli"], Some(1)),
        "own tests: cli has no result yet: harness own-tests run"
    );
    assert_eq!(
        own_of(Vec::new(), &["unit", "cli"], Some(2)),
        "own tests: 2 suites have no result yet: harness own-tests run"
    );
    assert_eq!(
        own_of(Vec::new(), &[], Some(0)),
        "own tests: the report holds no result"
    );
    assert_eq!(
        own_of(vec![cli(SuiteText::NotKnown)], &[], None),
        "own tests: suites.toml cannot be read: harness own-tests run"
    );
    // Whether the suite still says what failed is not known.
    let finding = with(suite("cli", Outcome::RustDoesNotPass), |s| {
        s.text = SuiteText::NotKnown;
    });
    assert_eq!(
        own_of(vec![finding], &[], None),
        "own tests: cli did not pass when last run (2026-12-20 UTC): harness own-tests run"
    );
}

#[test]
fn a_suite_that_says_nothing_of_the_rust_is_no_pass() {
    use Outcome::*;
    for (outcome, words) in [
        (CDoesNotPass, "does not pass with the C (2026-12-20)"),
        (StandInPasses, "passes with the stand-in (2026-12-20)"),
        (
            StandInOutOfTime,
            "had not ended with the stand-in (2026-12-20)",
        ),
        (NotPrepared, "could not be prepared (2026-12-20)"),
        (OutOfTime, "ran out of time with the C (2026-12-20)"),
        (NotStarted, "could not be started (2026-12-20)"),
        (
            NothingInRust,
            "ran with no piece's Rust in the program (2026-12-20)",
        ),
    ] {
        assert_eq!(
            own(vec![suite("cli", outcome)]),
            format!("own tests: cli {words}: harness own-tests run")
        );
    }
    assert_eq!(
        own(vec![suite("cli", CDoesNotPass), suite("unit", OutOfTime)]),
        "own tests: 2 suites say nothing of the Rust (2026-12-20 UTC): harness own-tests run"
    );
    assert_eq!(
        own(vec![with(suite("cli", NothingInRust), |s| s
            .report
            .accepted
            .clear())]),
        "own tests: cli is ready, with no piece in Rust yet (2026-12-20 UTC)"
    );
}

#[test]
fn a_result_made_elsewhere_is_no_result_of_this_computers() {
    use Outcome::{Passes, RustDoesNotPass};
    let made = |made, outcome| with(suite("cli", outcome), |s| s.made = made);
    assert_eq!(
        own(vec![made(Made::CameWith, RustDoesNotPass)]),
        "own tests: a result came with this project: harness own-tests run"
    );
    assert_eq!(
        own(vec![
            made(Made::CameWith, Passes),
            made(Made::CameWith, Passes)
        ]),
        "own tests: 2 results came with this project: harness own-tests run"
    );
    assert_eq!(
        own(vec![made(Made::NotKnown, Passes)]),
        "own tests: a result is not known to have been made on this computer: harness own-tests run"
    );
    // With no suite in the file the command runs nothing, and drops nothing.
    assert_eq!(
        own_of(vec![made(Made::CameWith, Passes)], &[], Some(0)),
        "own tests: a result came with this project"
    );
    // The words and the command are never cut, whatever the tool is called.
    let today = ot::Today::Read(ot::ReportToday {
        suites: vec![made(Made::NotKnown, Passes)],
        no_result: Vec::new(),
        in_file: Some(1),
    });
    let long = "t-src-a-tool-with-a-long-name";
    assert_eq!(
        own_tests_line(&today, "migration/tools/t", Some(long)).unwrap(),
        format!(
            "own tests: a result is not known to have been made on this computer: harness \
             own-tests run --tool {long}"
        )
    );
    assert_eq!(
        own_tests_line(&today, "migration/tools/t-src-main", Some("t-src-main")).unwrap(),
        "own tests: it is not known where a result was made: harness own-tests run --tool t-src-main"
    );
}

#[test]
fn a_report_that_cannot_be_read_is_said_so() {
    assert_eq!(
        own_tests_line(&ot::Today::Unreadable, REL, None).unwrap(),
        "own tests: the report cannot be read: migration/own-tests/report.json"
    );
    assert_eq!(
        own_tests_line(&ot::Today::Newer, REL, None).unwrap(),
        "own tests: the report is of a newer version than this harness reads: \
         migration/own-tests/report.json"
    );
    assert_eq!(
        real_inputs_line(&Today::Unreadable, None, REL, None).unwrap(),
        "real inputs: its record could not be read: migration/inputs-check.json"
    );
    assert_eq!(real_inputs_line(&Today::None, None, REL, None), None);
}

/// Whatever a full file's results are and however long its names, a line is
/// at most 100 columns and leads with the finding.
#[test]
fn eight_suites_with_long_names_stay_in_one_line() {
    use Outcome::*;
    let name = |i: usize| format!("{i}{}", "n".repeat(31));
    let mut suites = vec![
        suite(&name(0), Passes),
        suite(&name(1), RustDoesNotPass),
        with(suite(&name(2), RustDoesNotPass), |s| {
            s.since = changed(1, 1, 1)
        }),
        with(suite(&name(3), Passes), |s| s.since = changed(9, 0, 0)),
        suite(&name(4), CDoesNotPass),
        with(suite(&name(5), Passes), |s| s.text = SuiteText::Changed),
        with(suite(&name(6), Passes), |s| s.text = SuiteText::Gone),
    ];
    let line = own_of(suites.clone(), &[&name(7)], Some(7));
    assert_eq!(
        line,
        "own tests: 1nnnnnnnnnnn… does not pass with the Rust (2026-12-20); 7 not shown"
    );
    // Whichever comes first.
    while !suites.is_empty() {
        suites.remove(usize::from(suites.len() > 1));
        own_of(suites.clone(), &[&name(7)], Some(7));
    }
}

/// No line on own tests is wider, whatever stands in the report: each result
/// alone, several alike, and any two beside each other. (The one of a newer
/// version, and a long command or path, are apart:
/// [`these_lines_are_longer_and_no_others`].)
#[test]
fn a_line_on_own_tests_is_at_most_100_columns() {
    use Outcome::*;
    let long = "n".repeat(32);
    let every = [SAME, changed(9, 0, 0), changed(9, 9, 9), ORDER];
    let texts = [
        SuiteText::Same,
        SuiteText::Changed,
        SuiteText::Gone,
        SuiteText::NotKnown,
    ];
    let mut kinds = Vec::new();
    for outcome in [
        Passes,
        RustDoesNotPass,
        NothingInRust,
        CDoesNotPass,
        StandInPasses,
        StandInOutOfTime,
        NotPrepared,
        OutOfTime,
        NotStarted,
    ] {
        for since in every {
            for text in texts {
                for made in [Made::Here, Made::CameWith, Made::NotKnown] {
                    for without in 0..3 {
                        kinds.push(with(suite(&long, outcome), |s| {
                            s.since = since;
                            s.text = text;
                            s.made = made;
                            s.report.accepted.extend(vec![piece(&long, "c"); without]);
                        }));
                    }
                }
            }
        }
    }
    let file_of = |suites: &[SuiteToday]| match suites[0].text {
        SuiteText::NotKnown => None,
        _ => Some(8),
    };
    // `own_of` asserts the width.
    for kind in &kinds {
        let later = with(kind.clone(), |s| {
            s.report.ran_at = "2026-12-26T00:10:00Z".into();
        });
        let mut several = vec![kind.clone(); 6];
        several.push(later);
        for suites in [vec![kind.clone()], several] {
            for no_result in [&[][..], &[long.as_str()][..]] {
                own_of(suites.clone(), no_result, file_of(&suites));
            }
        }
    }
    let some: Vec<_> = kinds
        .iter()
        .filter(|k| {
            matches!(
                k.report.outcome,
                Passes | RustDoesNotPass | StandInOutOfTime
            )
        })
        .filter(|k| k.made == Made::Here && k.report.accepted.len() < 3)
        .collect();
    for a in &some {
        for b in &some {
            let suites = vec![(*a).clone(), (*b).clone()];
            let file = file_of(&suites).and(file_of(&suites[1..]));
            own_of(suites, &[], file);
        }
    }
}

/// The lines that say more than 100 columns hold, each by what it says: any
/// other that grows past them fails here.
#[test]
fn these_lines_are_longer_and_no_others() {
    let columns = |line: String| format!("status: {line}").chars().count();
    let newer = own_tests_line(&ot::Today::Newer, REL, None).unwrap();
    assert!(columns(newer) > 100);

    let long = "n".repeat(32);
    type Count<'a> = (&'a str, &'a dyn Fn(&mut Report));
    let counts: [Count; 9] = [
        ("all agree", &|_| {}),
        ("all agree, one output", &|r| {
            r.shapes[0].one_result = Some(true)
        }),
        ("all agree, one output in one form", &|r| {
            r.shapes.push(r.shapes[0].clone());
            r.shapes[0].one_result = Some(true);
        }),
        ("some not compared", &|r| {
            r.counts.identical = r.counts.runs - 84;
            r.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), 84)]);
        }),
        ("some not compared, one output in one form", &|r| {
            r.shapes.push(r.shapes[0].clone());
            r.shapes[0].one_result = Some(true);
            r.counts.identical = r.counts.runs - 84;
            r.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), 84)]);
        }),
        ("none compared", &|r| {
            r.counts.identical = 0;
            r.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), r.counts.runs)]);
        }),
        ("some differ", &|r| r.counts.different = r.counts.runs),
        ("some differ, some not compared", &|r| {
            r.counts.different = r.counts.runs - 84;
            r.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), 84)]);
        }),
        ("not linked", &|r| r.mixed_link = Some("ld: no".into())),
    ];
    // The pieces whose C was in the program.
    let without: [(&str, &[&str]); 4] = [
        ("", &[]),
        ("one piece", &["u-b"]),
        ("two pieces", &["u-b", "u-c"]),
        ("a long name", &[&long]),
    ];
    let mut longer = Vec::new();
    for (said, count) in counts {
        for (pieces, c) in without {
            // With the program's start listed, the line says "perhaps"; and
            // 130,000 is more runs than there can be ([`ic::MAX_INPUTS`],
            // [`ic::MAX_SHAPES`]).
            for (start, runs) in [(false, 5_784), (true, 5_784), (false, 130_000)] {
                let mut read = inputs(runs);
                count(&mut read.report);
                read.report.pieces.extend(c.iter().map(|u| piece(u, "c")));
                if start {
                    read.report.pieces.push(piece("u-main", "rust"));
                }
                // Out of date, none is.
                for (state, since) in OUT_OF_DATE {
                    let mut old = read.clone();
                    (old.state, old.since) = (state, since);
                    let line = real_inputs_line(&Today::Read(Box::new(old)), None, REL, None);
                    let line = line.unwrap();
                    assert!(columns(line.clone()) <= 100, "{line}");
                }
                let today = Today::Read(Box::new(read));
                let line = real_inputs_line(&today, Some("u-main"), REL, None).unwrap();
                if columns(line) > 100 && !longer.contains(&(said, pieces)) {
                    longer.push((said, pieces));
                }
            }
        }
    }
    assert_eq!(
        longer,
        [
            ("all agree", "a long name"),
            ("all agree, one output", "one piece"),
            ("all agree, one output", "two pieces"),
            ("all agree, one output", "a long name"),
            ("all agree, one output in one form", ""),
            ("all agree, one output in one form", "one piece"),
            ("all agree, one output in one form", "two pieces"),
            ("all agree, one output in one form", "a long name"),
            ("some not compared", "one piece"),
            ("some not compared", "two pieces"),
            ("some not compared", "a long name"),
            ("some not compared, one output in one form", ""),
            ("some not compared, one output in one form", "one piece"),
            ("some not compared, one output in one form", "two pieces"),
            ("some not compared, one output in one form", "a long name"),
            ("none compared", "a long name"),
            ("some differ", "a long name"),
            ("some differ, some not compared", "a long name"),
            ("not linked", "a long name"),
        ]
    );
}

/// Each way a report on real inputs can be out of date.
const OUT_OF_DATE: [(State, Since); 5] = [
    (
        State::OutOfDate,
        Since {
            changed: 3,
            came: 1,
            left: 0,
            only_order: false,
        },
    ),
    (State::OutOfDate, Since { came: 1, ..SAME }),
    (State::OutOfDate, Since { left: 2, ..SAME }),
    (State::OutOfDate, ORDER),
    (State::OtherFiles, SAME),
];

fn inputs(runs: u64) -> ReportToday {
    let shape = Shape {
        args: vec!["-c".into(), "{input}".into()],
        ..crate::inputs_check::shapes(&["-c".into()], &[]).0.remove(0)
    };
    ReportToday {
        report: Report {
            schema: crate::inputs_check::SCHEMA_NAME.into(),
            schema_version: 1,
            ran_at: "2026-12-20T23:30:00Z".into(),
            programs: crate::inputs_check::Programs {
                c: "c".into(),
                mixed: Some("m".into()),
            },
            pieces: vec![piece("u-a", "rust")],
            mixed_link: None,
            run_timeout_secs: 10,
            shapes: vec![shape],
            shapes_left_out: 0,
            counts: Counts {
                inputs_run: runs as usize,
                runs,
                identical: runs,
                ..Counts::default()
            },
            differences: Vec::new(),
            named: None,
            no_library: Vec::new(),
            plan_pieces: Some(2),
            stay_c: 0,
        },
        state: State::Fresh,
        since: SAME,
        made: Made::Here,
    }
}

fn real(mut r: ReportToday, change: impl FnOnce(&mut ReportToday)) -> String {
    change(&mut r);
    let line = real_inputs_line(&Today::Read(Box::new(r)), Some("u-main"), REL, None).unwrap();
    let columns = format!("status: {line}").chars().count();
    assert!(columns <= 100, "{columns}: {line}");
    line
}

#[test]
fn real_inputs_are_said_in_the_readmes_words_where_they_fit() {
    assert_eq!(
        real(inputs(5_784), |_| {}),
        "real inputs: 5,784 runs, all agree (2026-12-20 UTC); the pieces' Rust is the same since"
    );
    let two = |r: &mut ReportToday| r.report.counts.inputs_run = 2;
    assert_eq!(
        real(inputs(2), two),
        "real inputs: 2 runs, all agree (2026-12-20 UTC); the pieces' Rust is the same since"
    );
    assert_eq!(
        real(inputs(1), |_| {}),
        "real inputs: 1 run, it agrees (2026-12-20 UTC); the pieces' Rust is the same since"
    );
    assert_eq!(
        real(inputs(5_784), |r| {
            r.report.counts.identical = 5_700;
            r.report.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), 84)]);
        }),
        "real inputs: 5,784 runs, 5,700 agree, 84 could not be compared (2026-12-20 UTC)"
    );
    assert_eq!(
        real(inputs(5_784), |r| r.report.shapes[0].one_result =
            Some(true)),
        "real inputs: 5,784 runs, all agree, and every input gave the same output (2026-12-20 UTC)"
    );
    assert_eq!(
        real(inputs(5_784), |r| r.report.counts.different = 3),
        "real inputs: 3 of 5,784 runs differ (2026-12-20 UTC); the pieces' Rust is the same since"
    );
    // How many could not be compared, but never for the finding or the day.
    let differ = |r: &mut ReportToday| {
        r.report.counts.different = 3;
        r.report.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), 84)]);
    };
    assert_eq!(
        real(inputs(5_784), differ),
        "real inputs: 3 of 5,784 runs differ, 84 could not be compared (2026-12-20 UTC)"
    );
    assert_eq!(
        real(inputs(5_784), |r| {
            differ(r);
            r.report.pieces.push(piece("u-b", "c"));
        }),
        "real inputs: 3 of 5,784 runs differ (2026-12-20 UTC), without the Rust of u-b"
    );
    assert_eq!(
        real(inputs(4), |r| {
            r.report.counts.identical = 0;
            r.report.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), 4)]);
        }),
        "real inputs: no run could be compared (2026-12-20 UTC); the pieces' Rust is the same since"
    );
    assert_eq!(
        real(inputs(4), |r| r.report.mixed_link = Some("ld: no".into())),
        "real inputs: the program did not link (2026-12-20 UTC); the pieces' Rust is the same since"
    );
    assert_eq!(
        real(inputs(0), |_| {}),
        "real inputs: no run was made (2026-12-20 UTC); the pieces' Rust is the same since"
    );
}

/// A piece whose C was in the program is named; in an older report of the
/// program cargo built, the record leaves open whether it was.
#[test]
fn real_inputs_are_not_said_of_rust_that_was_not_in_the_program() {
    let c = |r: &mut ReportToday| r.report.pieces.push(piece("u-b", "c"));
    assert_eq!(
        real(inputs(5_784), c),
        "real inputs: 5,784 runs, all agree (2026-12-20 UTC), without the Rust of u-b"
    );
    assert_eq!(
        real(inputs(5_784), |r| {
            c(r);
            r.report.pieces.push(piece("u-main", "rust"));
        }),
        "real inputs: 5,784 runs, all agree (2026-12-20 UTC), perhaps without the Rust of u-b"
    );
}

#[test]
fn real_inputs_that_are_out_of_date_or_from_elsewhere() {
    let old = |state, since| {
        move |r: &mut ReportToday| {
            r.state = state;
            r.since = since;
        }
    };
    assert_eq!(
        real(inputs(4), old(State::OutOfDate, changed(3, 0, 0))),
        "real inputs: not run since the last change (run 2026-12-20 UTC): harness inputs check"
    );
    assert_eq!(
        real(inputs(4), old(State::OtherFiles, SAME)),
        "real inputs: not run since the last change (run 2026-12-20 UTC): harness inputs check"
    );
    assert_eq!(
        real(inputs(4), |r| {
            old(State::OutOfDate, changed(3, 0, 0))(r);
            r.report.counts.different = 3;
        }),
        "real inputs: 3 of 4 runs differed before the last change (2026-12-20): harness inputs \
         check"
    );
    // Of the plan's order alone, while there is room to say so.
    for (differ, before) in [
        (99, "before the plan's order changed"),
        (123, "before the last change"),
    ] {
        assert_eq!(
            real(inputs(5_784), |r| {
                old(State::OutOfDate, ORDER)(r);
                r.report.counts.different = differ;
            }),
            format!("real inputs: {differ} of 5,784 runs differed {before}: harness inputs check")
        );
    }
    assert_eq!(
        real(inputs(4), |r| r.made = Made::CameWith),
        "real inputs: a report came with this project: harness inputs check"
    );
    assert_eq!(
        real(inputs(4), |r| r.made = Made::NotKnown),
        "real inputs: a report not known to have been made on this computer: harness inputs check"
    );
}

/// A project adopted here, two accepted pieces `u-a` and `u-b` in it, on disk.
struct OnDisk {
    ctx: TargetContext,
}

impl OnDisk {
    fn new(tag: &str) -> OnDisk {
        OnDisk::with_report(tag, None)
    }

    /// One that brought `report` of own tests along.
    fn with_report(tag: &str, report: Option<&str>) -> OnDisk {
        crate::adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-whole-{tag}-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let dir = root.join("migration");
        std::fs::create_dir_all(dir.join("own-tests")).expect("ledger");
        if let Some(report) = report {
            std::fs::write(dir.join("own-tests/report.json"), report).expect("report");
        }
        std::fs::write(dir.join("facts.jsonl"), "").expect("facts");
        let config = "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"";
        let root = root.canonicalize().expect("root");
        crate::adopt::adopt(&root).expect("adopt");
        let project = OnDisk {
            ctx: TargetContext {
                ledger: root.join("migration"),
                root,
                tool: None,
                config: toml::from_str(config).expect("config"),
            },
        };
        project
            .rust("u-a", "1")
            .rust("u-b", "1")
            .plan("u-a", "u-b", "verified");
        project
    }

    fn rust(&self, unit: &str, text: &str) -> &OnDisk {
        let dir = Ledger::of(&self.ctx).unit_dir(unit).join("rs/src");
        std::fs::create_dir_all(&dir).expect("crate");
        std::fs::write(dir.join("lib.rs"), text).expect("lib.rs");
        self
    }

    /// `second` depends on `first`, which puts it after it.
    fn plan(&self, first: &str, second: &str, status: &str) -> &OnDisk {
        let unit = |id: &str, status: &str, on: &str| {
            format!(
                "[[unit]]\nid = \"{id}\"\nstatus = \"{status}\"\nsymbols = []\nfiles = []\n\
                 depends_on = [{on}]\n[unit.oracle]\nkind = \"x\"\nrust_crate = \"rs\"\n\n"
            )
        };
        let text = format!(
            "schema_version = 1\n\n{}{}",
            unit(first, "verified", ""),
            unit(second, status, &format!("\"{first}\""))
        );
        std::fs::write(Ledger::of(&self.ctx).plan_path(), text).expect("plan");
        self
    }

    fn pieces(&self) -> Vec<(String, String)> {
        ic::pieces_now(&self.ctx)
    }

    fn accepted(&self) -> Vec<Piece> {
        let piece = |(unit, rust)| Piece {
            unit,
            rust,
            in_use: "rust".into(),
        };
        self.pieces().into_iter().map(piece).collect()
    }

    fn own(&self) -> PathBuf {
        ot::report_path(&Ledger::of(&self.ctx))
    }

    fn own_file(&self, name: &str) -> PathBuf {
        let dir = self.own().parent().expect("a folder").to_path_buf();
        std::fs::create_dir_all(&dir).expect("folder");
        dir.join(name)
    }

    /// The suites `cli` and `unit` ran now, of the Rust as it is.
    fn ran(&self) -> &OnDisk {
        self.own_file("report.json");
        let mut report = ot::Report::load(&self.own(), None).expect("reads");
        for name in ["cli", "unit"] {
            let mut suite = suite(name, Outcome::Passes).report;
            suite.ran_at = crate::ledger::now_utc();
            suite.accepted = self.accepted();
            report.put(suite);
        }
        std::fs::write(self.own(), report.to_bytes().expect("bytes")).expect("report");
        self
    }

    fn suites(&self, names: &[&str], run: &str) -> &OnDisk {
        let text = names
            .iter()
            .map(|n| format!("[[suite]]\nname = \"{n}\"\nrun = \"{run}\"\n"));
        std::fs::write(self.own_file("suites.toml"), text.collect::<String>()).expect("suites");
        self
    }

    /// Each suite's name, where it was made, what became of the Rust and of
    /// the text.
    fn today(&self) -> Vec<(String, Made, Since, SuiteText)> {
        match ot::today(&self.ctx, &self.pieces()) {
            ot::Today::Read(read) => (read.suites.into_iter())
                .map(|s| (s.report.suite.name, s.made, s.since, s.text))
                .collect(),
            other => panic!("{other:?}"),
        }
    }

    fn lines(&self) -> Vec<String> {
        let plan = crate::Plan::load(&Ledger::of(&self.ctx).plan_path()).expect("plan");
        whole_check_lines(&self.ctx, &Lookup::new(&plan))
    }
}

/// The report on disk held to the project on disk, each state once.
#[test]
fn own_tests_are_held_to_the_project_as_it_is() {
    const RUN: &str = "sh t.sh {program}";
    let p = OnDisk::new("own");
    assert_eq!(ot::today(&p.ctx, &p.pieces()), ot::Today::None);
    p.ran().suites(&["cli", "unit"], RUN);
    let both = |made, since, text| {
        ["cli", "unit"]
            .map(|n| (n.to_string(), made, since, text))
            .to_vec()
    };
    let same = both(Made::Here, SAME, SuiteText::Same);
    assert_eq!(p.today(), same);

    // The Rust: one piece's changed, one taken back, both again as they were.
    p.rust("u-a", "2");
    assert_eq!(
        p.today(),
        both(Made::Here, changed(1, 0, 0), SuiteText::Same)
    );
    p.rust("u-a", "1").plan("u-a", "u-b", "pending");
    assert_eq!(
        p.today(),
        both(Made::Here, changed(0, 0, 1), SuiteText::Same)
    );
    p.ran().plan("u-a", "u-b", "verified");
    assert_eq!(
        p.today(),
        both(Made::Here, changed(0, 1, 0), SuiteText::Same)
    );
    p.ran().plan("u-b", "u-a", "verified");
    let order = Since {
        only_order: true,
        ..SAME
    };
    assert_eq!(p.today(), both(Made::Here, order, SuiteText::Same));
    p.plan("u-a", "u-b", "verified");
    assert_eq!(p.today(), same);

    // The file: rewritten, a suite gone and one new, not to be read, gone.
    p.suites(&["cli", "unit"], "sh other.sh {program}");
    assert_eq!(p.today(), both(Made::Here, SAME, SuiteText::Changed));
    p.suites(&["CLI", "new"], RUN);
    let ot::Today::Read(read) = ot::today(&p.ctx, &p.pieces()) else {
        panic!("not read");
    };
    let texts: Vec<_> = read.suites.iter().map(|s| s.text).collect();
    assert_eq!(texts, [SuiteText::Changed, SuiteText::Gone]);
    assert_eq!(
        (read.no_result, read.in_file),
        (vec!["new".into()], Some(2))
    );
    p.suites(&["cli"], "no program \\q");
    assert_eq!(p.today(), both(Made::Here, SAME, SuiteText::NotKnown));

    // The report: damaged, newer, and as it came with the project.
    let text = std::fs::read_to_string(p.own()).expect("report");
    std::fs::write(p.own(), "{ damaged").expect("write");
    assert_eq!(ot::today(&p.ctx, &p.pieces()), ot::Today::Unreadable);
    let newer = text.replace("\"schema_version\": 1", "\"schema_version\": 99");
    assert_ne!(newer, text);
    std::fs::write(p.own(), newer).expect("write");
    assert_eq!(ot::today(&p.ctx, &p.pieces()), ot::Today::Newer);
    let _ = std::fs::remove_dir_all(&p.ctx.root);
    let p = OnDisk::with_report("own-came", Some(&text));
    p.suites(&["cli", "unit"], RUN);
    assert_eq!(p.today(), both(Made::CameWith, SAME, SuiteText::Same));

    // One run before the adoption, in a file that is not the one that came.
    let mut report = ot::Report::load(&p.own(), None).expect("reads");
    report.suites[0].ran_at = "2020-01-01T00:00:00Z".into();
    std::fs::write(p.own(), report.to_bytes().expect("bytes")).expect("write");
    let made: Vec<Made> = p.today().into_iter().map(|s| s.1).collect();
    assert_eq!(made, [Made::NotKnown, Made::Here]);
    let made = crate::adopt::report_made(&p.ctx.root, &p.own());
    let out = report.take_out_not_made_here(made);
    assert_eq!(report.suites.len(), 1);
    assert_eq!(report.suites[0].suite.name, "unit");
    assert_eq!(
        (out[0].0.suite.name.as_str(), out[0].1),
        ("cli", ot::NotKept::NotKnown)
    );
    assert_eq!(
        ot::not_kept_words(&out[0].0, out[0].1),
        "its earlier result (it passed, 2020-01-01 UTC) is not known to have been made on this \
         computer, so it is not kept"
    );
    assert_eq!(
        ot::not_kept_words(&out[0].0, ot::NotKept::CameWith),
        "its earlier result (it passed, 2020-01-01 UTC) came with this project, so it is not kept"
    );
    let _ = std::fs::remove_dir_all(&p.ctx.root);
}

/// Both lines from what is on disk, the check on real inputs first, and
/// nothing where neither left a report.
#[test]
fn the_lines_come_from_the_reports_on_disk() {
    let p = OnDisk::new("lines");
    assert_eq!(p.lines(), Vec::<String>::new());
    p.ran().suites(&["cli", "unit"], "sh t.sh {program}");
    let mut report = inputs(7).report;
    report.pieces = p.accepted();
    report.ran_at = crate::ledger::now_utc();
    let path = ic::report_path(&Ledger::of(&p.ctx));
    std::fs::write(&path, report.to_bytes().expect("bytes")).expect("report");
    let lines = p.lines();
    let day = &report.ran_at[..10];
    assert_eq!(
        lines,
        [
            format!(
                "real inputs: 7 runs, all agree ({day} UTC); the pieces' Rust is the same since"
            ),
            format!(
                "own tests: 2 of 2 suites pass ({day} UTC); the pieces' Rust is the same since"
            )
        ]
    );
    // What cannot be read is a line, never an error.
    std::fs::write(&path, "[]").expect("write");
    std::fs::write(p.own(), "").expect("write");
    assert_eq!(
        p.lines(),
        [
            "real inputs: its record could not be read: migration/inputs-check.json",
            "own tests: the report cannot be read: migration/own-tests/report.json"
        ]
    );
    let _ = std::fs::remove_dir_all(&p.ctx.root);
}
