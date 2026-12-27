//! Every line, each state once, the expected texts written by hand.

mod claims;

use super::*;
use crate::inputs_check::thousands;
use crate::inputs_check::{Counts, Report, ReportToday, Shape, State, Today};
use crate::own_tests::{Suite, SuiteReport};
use std::collections::BTreeMap;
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

const ORDER: Since = Since {
    only_order: true,
    ..SAME
};

/// The lines on these suites, of a file that holds those `in_file`.
fn own_of(suites: Vec<SuiteToday>, in_file: Option<&[&str]>, tool: Option<&str>) -> Vec<String> {
    let in_file = in_file.map(|names| names.iter().map(|n| n.to_string()).collect());
    own_tests_lines(
        &ot::Today::Read(ot::ReportToday { suites, in_file }),
        REL,
        tool,
    )
}

/// The one line on this suite, which is all the file holds.
fn own(s: SuiteToday) -> String {
    let name = s.report.suite.name.clone();
    let mut lines = own_of(vec![s], Some(&[&name]), None);
    assert_eq!(lines.len(), 1, "{lines:?}");
    lines.remove(0)
}

#[test]
fn own_tests_that_pass_are_said_with_what_was_compared() {
    use Outcome::Passes;
    assert_eq!(
        own_tests_lines(&ot::Today::None, REL, None),
        Vec::<String>::new()
    );
    assert_eq!(
        own(suite("cli", Passes)),
        "own tests: cli: passes (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since"
    );
    // A pass is never said of Rust that was not in the program.
    let without = |c: &[&str]| {
        with(suite("cli", Passes), |s| {
            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
        })
    };
    assert_eq!(
        own(without(&["u-b"])),
        "own tests: cli: passes without the Rust of u-b (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is \
         the same since"
    );
    let six = ["u-b", "u-c", "u-d", "u-e", "u-f", "u-g"];
    assert_eq!(
        own(without(&six)),
        "own tests: cli: passes without the Rust of u-b, u-c, u-d, u-e, u-f and u-g (2026-12-20 \
         UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since"
    );
    let eight = [&six[..], &["u-h", "u-i"]].concat();
    assert_eq!(
        own(without(&eight)),
        "own tests: cli: passes without the Rust of u-b, u-c, u-d, u-e, u-f, u-g and 2 more \
         (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since"
    );
}

/// Each suite has its line, in the order of the file, then each result of one
/// the file no longer has: whatever stands beside it, none is left out.
#[test]
fn each_suite_has_a_line_of_its_own() {
    use Outcome::*;
    let file = ["unit", "New", "cli", "slow", "env"];
    let suites = || {
        vec![
            suite("old-one", RustDoesNotPass),
            suite("cli", RustDoesNotPass),
            with(suite("slow", Passes), |s| s.since = changed(9, 0, 0)),
            with(suite("ENV", Passes), |s| s.made = Made::CameWith),
            suite("older", Passes),
            suite("unit", Passes),
        ]
    };
    let gone = |mut suites: Vec<SuiteToday>| {
        for s in &mut suites {
            if s.report.suite.name.starts_with("old") {
                s.text = SuiteText::Gone;
            }
        }
        suites
    };
    let lines = |tool: &str| {
        [
            "own tests: unit: passes (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since".into(),
            format!("own tests: New: no result yet: harness own-tests run --suite New{tool}"),
            "own tests: cli: does not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is \
             the same since"
                .into(),
            format!(
                "own tests: slow: its last result (2026-12-20 UTC) is from before the Rust of 9 \
                 pieces changed: harness own-tests run --suite slow{tool}"
            ),
            // As the file has the name: that is what the command finds.
            format!(
                "own tests: env: its result came with this project: harness own-tests run \
                 --suite env{tool}"
            ),
            format!(
                "own tests: old-one: gone from suites.toml; did not pass with the Rust \
                 (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since: harness own-tests run{tool}"
            ),
            format!(
                "own tests: older: gone from suites.toml; its last result is of 2026-12-20 UTC: \
                 harness own-tests run{tool}"
            ),
        ]
    };
    assert_eq!(own_of(gone(suites()), Some(&file), None), lines(""));
    assert_eq!(
        own_of(gone(suites()), Some(&file), Some("t-src-main")),
        lines(" --tool t-src-main")
    );
    // A name that no file could hold, of somebody else's report.
    let long = with(suite(&"n".repeat(40), Passes), |s| s.text = SuiteText::Gone);
    assert_eq!(
        own_of(vec![long], Some(&[]), None),
        [format!(
            "own tests: {}…: gone from suites.toml; its last result is of 2026-12-20 UTC",
            "n".repeat(32)
        )]
    );
}

#[test]
fn a_finding_is_said_in_full() {
    let finding = || suite("cli", Outcome::RustDoesNotPass);
    assert_eq!(
        own(finding()),
        "own tests: cli: does not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the \
         same since"
    );
    // With other Rust, and with other lines of the suite, it is an old one.
    assert_eq!(
        own(with(finding(), |s| s.since = changed(3, 1, 2))),
        "own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); since then the Rust of 3 \
         pieces changed, 1 piece came into Rust and 2 pieces left Rust: harness own-tests run \
         --suite cli"
    );
    assert_eq!(
        own(with(finding(), |s| s.text = SuiteText::Changed)),
        "own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); since then the suite \
         changed in suites.toml: harness own-tests run --suite cli"
    );
}

/// No more than the plan's order: the Rust is the same, and is not called
/// another; nor is it said that nothing else changed, which nobody looked at.
#[test]
fn an_old_finding_says_what_changed_and_no_more() {
    let old = |text| {
        own(with(suite("cli", Outcome::RustDoesNotPass), |s| {
            (s.since, s.text) = (ORDER, text);
        }))
    };
    assert_eq!(
        old(SuiteText::Same),
        "own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); since then the plan's \
         order changed: harness own-tests run --suite cli"
    );
    assert_eq!(
        old(SuiteText::Changed),
        "own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); since then the plan's order \
         changed and the suite changed in suites.toml: harness own-tests run --suite cli"
    );
}

/// The Rust it failed with is all still there when a piece only came into
/// Rust since, or only left it: nothing calls it older, or changed.
#[test]
fn rust_that_only_came_or_left_makes_none_older() {
    use Outcome::{Passes, RustDoesNotPass};
    for (since, words) in [
        (changed(0, 1, 0), "1 piece came into Rust"),
        (changed(0, 0, 2), "2 pieces left Rust"),
    ] {
        let old = |outcome| with(suite("cli", outcome), |s| s.since = since);
        assert_eq!(
            own(old(RustDoesNotPass)),
            format!(
                "own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); since then {words}: \
                 harness own-tests run --suite cli"
            )
        );
        assert_eq!(
            own(old(Passes)),
            format!(
                "own tests: cli: its last result (2026-12-20 UTC) is from before {words}: harness \
                 own-tests run --suite cli"
            )
        );
        let gone = |outcome| {
            let gone = with(old(outcome), |s| s.text = SuiteText::Gone);
            own_of(vec![gone], Some(&[]), None)
        };
        assert_eq!(
            gone(RustDoesNotPass),
            [format!(
                "own tests: cli: gone from suites.toml; did not pass with the Rust (2026-12-20 \
                 UTC; 1 of 2 pieces in Rust); since then {words}"
            )]
        );
        assert_eq!(
            gone(Passes),
            [format!(
                "own tests: cli: gone from suites.toml; its last result (2026-12-20 UTC) is from \
                 before {words}"
            )]
        );
    }
}

/// A finding made with a piece's C in the program is none of all the Rust.
#[test]
fn a_finding_says_when_a_piece_was_c() {
    let of = |since| {
        with(suite("cli", Outcome::RustDoesNotPass), |s| {
            s.report
                .accepted
                .extend([piece("u-b", "c"), piece("u-c", "c")]);
            s.since = since;
        })
    };
    assert_eq!(
        own(of(SAME)),
        "own tests: cli: does not pass with the Rust, without that of u-b and u-c (2026-12-20 \
         UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since"
    );
    assert_eq!(
        own(of(changed(1, 0, 0))),
        "own tests: cli: did not pass with the Rust, without that of u-b and u-c (2026-12-20 \
         UTC; 1 of 2 pieces in Rust); since then the Rust of 1 piece changed: harness own-tests run --suite cli"
    );
}

/// That a suite is gone from the file is said of its result first. Running
/// every suite takes it out of the report, whatever it came to; with none in
/// the file the command would run nothing, and is not given.
#[test]
fn a_suite_gone_from_the_file_is_said_so_first() {
    let finding = |since| {
        with(suite("cli", Outcome::RustDoesNotPass), |s| {
            (s.since, s.text) = (since, SuiteText::Gone);
        })
    };
    let run = "harness own-tests run";
    for (since, words) in [
        (SAME, "the pieces' Rust is the same since"),
        (changed(3, 0, 0), "since then the Rust of 3 pieces changed"),
        (ORDER, "since then the plan's order changed"),
    ] {
        let line = format!(
            "own tests: cli: gone from suites.toml; did not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); \
             {words}"
        );
        assert_eq!(
            own_of(vec![finding(since)], Some(&["unit"]), None),
            [
                format!("own tests: unit: no result yet: {run} --suite unit"),
                format!("{line}: {run}")
            ]
        );
        assert_eq!(own_of(vec![finding(since)], Some(&[]), None), [line]);
    }
    let old = "its last result (2026-12-20 UTC) is from before 2 pieces came into Rust";
    for outcome in claims::EVERY_OUTCOME {
        if outcome == Outcome::RustDoesNotPass {
            continue;
        }
        for (since, words) in [
            (SAME, "its last result is of 2026-12-20 UTC"),
            (changed(0, 2, 0), old),
        ] {
            let gone = with(suite("cli", outcome), |s| {
                (s.since, s.text) = (since, SuiteText::Gone);
            });
            let line = format!("own tests: cli: gone from suites.toml; {words}");
            assert_eq!(
                own_of(vec![gone.clone()], Some(&["unit"]), None)[1],
                format!("{line}: {run}")
            );
            assert_eq!(own_of(vec![gone], Some(&[]), None), [line]);
        }
    }
    let came = with(finding(SAME), |s| s.made = Made::CameWith);
    assert_eq!(
        own_of(vec![came], Some(&[]), None),
        ["own tests: cli: gone from suites.toml; its result came with this project"]
    );
}

#[test]
fn a_result_of_other_rust_is_old_and_no_pass() {
    let old = |since: Since, c: &[&str]| {
        own(with(suite("cli", Outcome::Passes), |s| {
            s.since = since;
            s.report.accepted.extend(c.iter().map(|u| piece(u, "c")));
        }))
    };
    assert_eq!(
        old(changed(3, 0, 0), &[]),
        "own tests: cli: its last result (2026-12-20 UTC) is from before the Rust of 3 pieces \
         changed: harness own-tests run --suite cli"
    );
    assert_eq!(
        old(changed(3, 1, 2), &["u-b"]),
        "own tests: cli: its last result (2026-12-20 UTC) is from before the Rust of 3 pieces \
         changed, 1 piece came into Rust and 2 pieces left Rust: harness own-tests run --suite cli"
    );
    assert_eq!(
        old(ORDER, &[]),
        "own tests: cli: its last result (2026-12-20 UTC) is from before the plan's order \
         changed: harness own-tests run --suite cli"
    );
}

#[test]
fn the_file_of_suites_is_held_to_what_ran() {
    use Outcome::{CDoesNotPass, Passes, RustDoesNotPass};
    assert_eq!(
        own(with(suite("cli", Passes), |s| s.text = SuiteText::Changed)),
        "own tests: cli: its last result (2026-12-20 UTC) is from before the suite changed in \
         suites.toml: harness own-tests run --suite cli"
    );
    assert_eq!(
        own_of(Vec::new(), Some(&["cli"]), None),
        ["own tests: cli: no result yet: harness own-tests run --suite cli"]
    );
    assert_eq!(
        own_of(Vec::new(), Some(&[]), None),
        ["own tests: the report holds no result"]
    );
    // Whether the suites still say what ran is not known: what was, was.
    let not_known =
        |name: &str, outcome| with(suite(name, outcome), |s| s.text = SuiteText::NotKnown);
    let older = with(not_known("slow", Passes), |s| s.since = changed(1, 0, 0));
    assert_eq!(
        own_of(
            vec![
                not_known("cli", RustDoesNotPass),
                not_known("unit", Passes),
                not_known("env", CDoesNotPass),
                older
            ],
            None,
            Some("t-src-main")
        ),
        [
            "own tests: suites.toml cannot be read: harness own-tests run --tool t-src-main",
            "own tests: cli: did not pass with the Rust (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the \
             same since",
            "own tests: unit: passed (2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since",
            "own tests: env: did not pass with the C (2026-12-20 UTC), so nothing is said of the \
             Rust",
            "own tests: slow: its last result (2026-12-20 UTC) is from before the Rust of 1 piece \
             changed",
        ]
    );
}

#[test]
fn a_suite_that_says_nothing_of_the_rust_is_no_pass() {
    use Outcome::*;
    for (outcome, words) in [
        (CDoesNotPass, "does not pass with the C"),
        (StandInPasses, "passes with a program that only fails"),
        (
            StandInOutOfTime,
            "had not ended with a program that only fails when its time was up",
        ),
        (NotPrepared, "could not be prepared"),
        (OutOfTime, "had not ended with the C when its time was up"),
        (NotStarted, "could not be started"),
    ] {
        assert_eq!(
            own(suite("cli", outcome)),
            format!(
                "own tests: cli: {words} (2026-12-20 UTC), so nothing is said of the Rust: \
                 harness own-tests run --suite cli"
            )
        );
    }
    let nothing = |c: &[&str]| {
        own(with(suite("cli", NothingInRust), |s| {
            s.report.accepted = c.iter().map(|u| piece(u, "c")).collect();
        }))
    };
    assert_eq!(
        nothing(&[]),
        "own tests: cli: is ready, with no piece in Rust yet (2026-12-20 UTC)"
    );
    assert_eq!(
        nothing(&["u-b"]),
        "own tests: cli: is ready, and the Rust of u-b was not in the program (2026-12-20 UTC), \
         so nothing is said of it: harness own-tests run --suite cli"
    );
}

#[test]
fn a_result_made_elsewhere_is_no_result_of_this_computers() {
    use Outcome::{Passes, RustDoesNotPass};
    let made = |made, outcome| with(suite("cli", outcome), |s| s.made = made);
    for outcome in [Passes, RustDoesNotPass] {
        assert_eq!(
            own(made(Made::CameWith, outcome)),
            "own tests: cli: its result came with this project: harness own-tests run --suite cli"
        );
    }
    assert_eq!(
        own_of(
            vec![made(Made::NotKnown, Passes)],
            Some(&["cli"]),
            Some("t-src-main")
        ),
        [
            "own tests: cli: its result is not known to have been made on this computer: harness \
             own-tests run --suite cli --tool t-src-main"
        ]
    );
}

#[test]
fn a_report_that_cannot_be_read_is_said_so() {
    assert_eq!(
        own_tests_lines(&ot::Today::Unreadable, REL, None),
        ["own tests: the report cannot be read: migration/own-tests/report.json"]
    );
    assert_eq!(
        own_tests_lines(&ot::Today::Newer, REL, None),
        [
            "own tests: the report is of a newer version than this harness reads: \
          migration/own-tests/report.json"
        ]
    );
    assert_eq!(
        real_inputs_line(&Today::Unreadable, None, REL, None).unwrap(),
        "real inputs: its record could not be read: migration/inputs-check.json"
    );
    assert_eq!(real_inputs_line(&Today::None, None, REL, None), None);
}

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
        files: FilesSince::default(),
        made: Made::Here,
    }
}

const FILES: FilesSince = FilesSince {
    changed: 0,
    gone: 0,
    unusable: 0,
    usable: 0,
};

/// The same report, `since` later, the files beside the inputs being `files`.
fn aged(mut r: ReportToday, since: Since, files: FilesSince) -> ReportToday {
    r.state = match (since == SAME, files == FILES) {
        (true, true) => State::Fresh,
        (true, false) => State::OtherFiles,
        (false, _) => State::OutOfDate,
    };
    (r.since, r.files) = (since, files);
    r
}

fn real_of(mut r: ReportToday, tool: Option<&str>, change: impl FnOnce(&mut Report)) -> String {
    change(&mut r.report);
    real_inputs_line(&Today::Read(Box::new(r)), Some("u-main"), REL, tool).unwrap()
}

fn real(r: ReportToday, change: impl FnOnce(&mut Report)) -> String {
    real_of(r, None, change)
}

fn skip(r: &mut Report, n: u64) {
    r.counts.skipped = BTreeMap::from([("c-timed-out".to_string(), n)]);
    r.counts.identical -= n;
}

fn differ(r: &mut Report, n: u64) {
    r.counts.different = n;
    r.counts.identical -= n;
}

#[test]
fn real_inputs_are_said_in_the_readmes_words() {
    let of = "5,784 files, 3 of them the judge's own samples, in 1 form";
    let day = "(2026-12-20 UTC; 1 of 2 pieces in Rust); the pieces' Rust is the same since";
    assert_eq!(
        real(inputs(5_784), |_| {}),
        format!("real inputs: 5,784 runs: {of}, all agree {day}")
    );
    assert_eq!(
        real(inputs(1), |_| {}),
        format!("real inputs: 1 run: 1 file, one of the judge's own samples, in 1 form, it agrees {day}")
    );
    assert_eq!(
        real(inputs(5_784), |r| skip(r, 84)),
        format!("real inputs: 5,784 runs: {of}, 5,700 agree, 84 could not be compared {day}")
    );
    assert_eq!(
        real(inputs(5_784), |r| r.shapes[0].one_result = Some(true)),
        format!(
            "real inputs: 5,784 runs: {of}, all agree; every input gave the same output: this \
             program does not seem to read its input, so these runs show one behaviour, not 5,784 \
             {day}"
        )
    );
    assert_eq!(
        real(inputs(5_784), |r| {
            r.shapes.push(r.shapes[0].clone());
            r.shapes.iter_mut().for_each(|s| s.one_result = Some(true));
        }),
        "real inputs: 5,784 runs: 5,784 files, 3 of them the judge's own samples, in 2 forms, all \
         agree; in each way it was run, every input gave the same output: this program does not \
         seem to read its input, so these runs show 2 behaviours, not 5,784 (2026-12-20 UTC; 1 of 2 pieces in Rust); the \
         pieces' Rust is the same since"
    );
    assert_eq!(
        real(inputs(5_784), |r| {
            differ(r, 3);
            skip(r, 84);
        }),
        format!("real inputs: 3 of 5,784 runs differ ({of}), 84 could not be compared {day}")
    );
    assert_eq!(
        real(inputs(4), |r| skip(r, 4)),
        format!("real inputs: no run could be compared {day}: harness inputs check")
    );
    assert_eq!(
        real(inputs(0), |_| {}),
        format!("real inputs: no run was made {day}: harness inputs check")
    );
}

/// A piece whose C was in the program is named; in an older report of the
/// program cargo built, the record leaves open whether it was, and so how many
/// were in Rust. Of a program
/// that did not link nothing is said of pieces: the one marked as C may be
/// the one whose Rust did not build.
#[test]
fn real_inputs_are_not_said_of_rust_that_was_not_in_the_program() {
    let c = |r: &mut Report| r.pieces.extend([piece("u-b", "c"), piece("u-c", "c")]);
    let start = |r: &mut Report| r.pieces.push(piece("u-main", "rust"));
    let all = "4 runs: 4 files, 3 of them the judge's own samples, in 1 form, all agree";
    assert_eq!(
        real(inputs(4), c),
        format!(
            "real inputs: {all} (2026-12-20 UTC; 1 of 2 pieces in Rust), without the Rust of u-b and u-c; the pieces' \
             Rust is the same since"
        )
    );
    assert_eq!(
        real(inputs(4), |r| {
            c(r);
            start(r);
        }),
        format!(
            "real inputs: {all} (2026-12-20 UTC), perhaps without the Rust of u-b and u-c; the \
             pieces' Rust is the same since"
        )
    );
    for with_start in [false, true] {
        assert_eq!(
            real(inputs(4), |r| {
                r.mixed_link = Some("ld: no".into());
                c(r);
                if with_start {
                    start(r);
                }
            }),
            "real inputs: the program did not link (2026-12-20 UTC); the pieces' Rust is the same \
             since"
        );
    }
}

/// The rule of own tests: an old result that is no finding says no outcome,
/// an old finding is said in full, as it was.
#[test]
fn real_inputs_that_are_out_of_date_or_from_elsewhere() {
    let of = "4 files, 3 of them the judge's own samples, in 1 form";
    let day = "(2026-12-20 UTC; 1 of 2 pieces in Rust)";
    // The same with `--tool`, and whatever the numbers are.
    for (tool, run) in [
        (None, "harness inputs check"),
        (Some("t-src-main"), "harness inputs check --tool t-src-main"),
    ] {
        let old = |since, files, change: &dyn Fn(&mut Report)| {
            real_of(aged(inputs(4), since, files), tool, change)
        };
        for no_finding in [
            &(|_: &mut Report| {}) as &dyn Fn(&mut Report),
            &|r| skip(r, 1),
            &|r| skip(r, 4),
            &|r| r.shapes[0].one_result = Some(true),
            &|r| r.pieces.push(piece("u-b", "c")),
        ] {
            assert_eq!(
                old(changed(3, 0, 0), FILES, no_finding),
                format!(
                    "real inputs: its last result (2026-12-20 UTC) is from before the Rust of 3 \
                     pieces changed: {run}"
                )
            );
        }
        let two = FilesSince {
            changed: 2,
            ..FILES
        };
        assert_eq!(
            old(changed(1, 2, 0), two, &|r| differ(r, 3)),
            format!(
                "real inputs: 3 of 4 runs differed ({of}) {day}; since then the Rust of 1 piece \
                 changed, 2 pieces came into Rust and 2 files to stand beside the inputs \
                 changed: {run}"
            )
        );
        assert_eq!(
            old(ORDER, FILES, &|r| differ(r, 1)),
            format!(
                "real inputs: 1 of 4 runs differed ({of}) {day}; since then the plan's order \
                 changed: {run}"
            )
        );
        assert_eq!(
            old(changed(0, 1, 0), FILES, &|r| r.mixed_link =
                Some("ld: no".into())),
            format!(
                "real inputs: the program did not link (2026-12-20 UTC); since then 1 piece came \
                 into Rust: {run}"
            )
        );
        let from = |made| {
            let mut read = inputs(4);
            read.made = made;
            real_of(read, tool, |_| {})
        };
        assert_eq!(
            from(Made::CameWith),
            format!("real inputs: a report came with this project: {run}")
        );
        assert_eq!(
            from(Made::NotKnown),
            format!("real inputs: a report not known to have been made on this computer: {run}")
        );
    }
}

/// The one rule by which a run of the whole plan passes over the check: up to
/// date, made here, no difference, and nothing left open; else the check is
/// made, and why again only of one that is up to date and holds no difference.
#[test]
fn a_report_stands_for_the_check_only_when_it_is_of_what_is_here() {
    let stand = |r: ReportToday, change: &dyn Fn(&mut Report)| {
        let mut r = r;
        change(&mut r.report);
        real_inputs_stand(&Today::Read(Box::new(r)), Some("u-main"))
    };
    let nothing = |_: &mut Report| {};
    let from = |made| {
        let mut r = inputs(4);
        r.made = made;
        r
    };
    let in_c = |r: &mut Report| r.pieces.push(piece("u-b", "c"));
    for change in [
        &nothing as &dyn Fn(&mut Report),
        &|r| skip(r, 4),
        &|r| r.counts = Counts::default(),
        &in_c,
    ] {
        assert_eq!(stand(inputs(4), change), Ok(()));
        assert_eq!(
            stand(from(Made::CameWith), change),
            Err(Some(
                "its report came with this project, so it is made again here".into()
            ))
        );
        assert_eq!(
            stand(from(Made::NotKnown), change),
            Err(Some(
                "its report is not known to have been made on this computer, so it is made again"
                    .into()
            ))
        );
        assert_eq!(
            stand(aged(inputs(4), changed(1, 0, 0), FILES), change),
            Err(None)
        );
    }
    assert_eq!(
        stand(inputs(4), &|r| {
            in_c(r);
            r.pieces.push(piece("u-main", "rust"));
        }),
        Err(Some(
            "its report is of a program perhaps without the Rust of u-b, so it is made again"
                .into()
        ))
    );
    for made in [Made::Here, Made::CameWith, Made::NotKnown] {
        assert_eq!(stand(from(made), &|r| differ(r, 1)), Err(None));
        assert_eq!(
            stand(from(made), &|r| r.mixed_link = Some("ld: no".into())),
            Err(None)
        );
    }
    for none in [Today::None, Today::Unreadable] {
        assert_eq!(real_inputs_stand(&none, None), Err(None));
    }
}

/// What holds the write of the finished program back: a check that compared
/// nothing, a finding of the project's own tests, or both in that order; and
/// nothing else a record can hold.
#[test]
fn the_write_is_held_back_by_nothing_compared_and_by_a_finding_alone() {
    use crate::reach::OwnTests;
    use HeldBack::{NothingCompared, OwnTests as Found};
    const NONE: [HeldBack; 0] = [];
    let report = |change: &dyn Fn(&mut Report)| {
        let mut r = inputs(4).report;
        change(&mut r);
        r
    };
    let tests = |suites: Vec<SuiteToday>, in_file: Option<&[&str]>| {
        let in_file = in_file.map(|names| names.iter().map(|n| n.to_string()).collect());
        let today = ot::Today::Read(ot::ReportToday { suites, in_file });
        OwnTests::of(&today, ot::SuitesFile::Missing, REL)
    };
    let of = |s: SuiteToday| tests(vec![s], Some(&["cli"]));
    let failed = || suite("cli", Outcome::RustDoesNotPass);
    let clean = || of(suite("cli", Outcome::Passes));
    let agrees = report(&|_| {});
    let none = report(&|r| skip(r, 4));
    let words = "1 suite of the project's own tests passed with the C and did not pass with the \
                 Rust";
    let older = format!("{words}, and something is different since");

    // The real inputs.
    let held = |r: Option<&Report>| holds_the_write_back(r, &clean());
    assert_eq!(
        held(Some(&none)),
        [NothingCompared("no run could be compared")]
    );
    let no_run = report(&|r| r.counts = Counts::default());
    assert_eq!(held(Some(&no_run)), [NothingCompared("no run was made")]);
    for other in [
        agrees.clone(),
        // One run compared is enough.
        report(&|r| skip(r, 3)),
        report(&|r| differ(r, 1)),
        report(&|r| {
            r.counts = Counts::default();
            r.mixed_link = Some("ld: no".into());
        }),
    ] {
        assert_eq!(held(Some(&other)), NONE, "{:?}", other.counts);
    }
    assert_eq!(held(None), NONE);

    // The project's own tests: a finding made here, whatever became since of the
    // Rust, of the suite and of the file.
    let held = |own: OwnTests| holds_the_write_back(Some(&agrees), &own);
    assert_eq!(held(of(failed())), [Found(words.into())]);
    let since = with(failed(), |s| s.since = changed(0, 1, 0));
    assert_eq!(held(of(since)), [Found(older)]);
    let gone = with(failed(), |s| s.text = SuiteText::Gone);
    assert_eq!(held(tests(vec![gone], Some(&[]))), [Found(words.into())]);
    assert_eq!(held(tests(vec![failed()], None)), [Found(words.into())]);
    let two = vec![
        suite("a", Outcome::Passes),
        with(failed(), |s| s.report.suite.name = "b".into()),
    ];
    assert_eq!(held(tests(two, Some(&["a", "b"]))), [Found(words.into())]);
    // What says nothing of the Rust, and what was made elsewhere, is none.
    for outcome in [
        Outcome::Passes,
        Outcome::NothingInRust,
        Outcome::CDoesNotPass,
        Outcome::StandInPasses,
        Outcome::StandInOutOfTime,
        Outcome::NotPrepared,
        Outcome::OutOfTime,
        Outcome::NotStarted,
    ] {
        assert_eq!(held(of(suite("cli", outcome))), NONE, "{outcome:?}");
    }
    for made in [Made::CameWith, Made::NotKnown] {
        assert_eq!(
            held(of(with(failed(), |s| s.made = made))),
            NONE,
            "{made:?}"
        );
    }
    for today in [ot::Today::None, ot::Today::Unreadable, ot::Today::Newer] {
        let own = OwnTests::of(&today, ot::SuitesFile::Missing, REL);
        assert_eq!(held(own), NONE, "{today:?}");
    }

    // Both, the real inputs first.
    assert_eq!(
        holds_the_write_back(Some(&none), &of(failed())),
        [
            NothingCompared("no run could be compared"),
            Found(words.into())
        ]
    );
}

/// Whether there is a suite to run again, from the file as it is on disk.
#[test]
fn a_suite_can_be_run_again_only_where_the_file_names_one() {
    let p = OnDisk::new("again");
    let ledger = Ledger::of(&p.ctx);
    let again = || ot::suites_file(&ledger).names_a_suite();
    assert!(!again(), "no file");
    p.suites(&["cli"], "sh t.sh {program}");
    assert!(again());
    for (text, what) in [("", "no suite in it"), ("[[suite", "cannot be read")] {
        std::fs::write(p.own_file(ot::SUITES_FILE), text).expect("suites");
        assert!(!again(), "{what}");
    }
}

/// How much of the program was Rust, from the record: no accepted piece's C
/// was used, and most of the program was C all the same.
#[test]
fn a_line_says_how_many_pieces_were_in_rust() {
    for (of, stay_c, words) in [
        (10, 0, "1 of 10 pieces in Rust"),
        (1, 0, "1 of 1 piece in Rust"),
        (1, 1, "1 of 1 piece in Rust; 1 more stayed C"),
        (3, 2, "1 of 3 pieces in Rust; 2 more stayed C"),
    ] {
        let of_suite = |outcome, since| {
            own(with(suite("cli", outcome), |s| {
                (s.report.pieces, s.report.stay_c, s.since) = (of, stay_c, since);
            }))
        };
        assert_eq!(
            of_suite(Outcome::Passes, SAME),
            format!(
                "own tests: cli: passes (2026-12-20 UTC; {words}); the pieces' Rust is the same \
                 since"
            )
        );
        assert_eq!(
            of_suite(Outcome::RustDoesNotPass, changed(1, 0, 0)),
            format!(
                "own tests: cli: did not pass with the Rust (2026-12-20 UTC; {words}); since then \
                 the Rust of 1 piece changed: harness own-tests run --suite cli"
            )
        );
        assert_eq!(
            real(inputs(4), |r| (r.plan_pieces, r.stay_c) =
                (Some(of), stay_c)),
            format!(
                "real inputs: 4 runs: 4 files, 3 of them the judge's own samples, in 1 form, all \
                 agree (2026-12-20 UTC; {words}); the pieces' Rust is the same since"
            )
        );
    }
    // An older report does not hold how many the plan had.
    assert_eq!(
        real(inputs(4), |r| r.plan_pieces = None),
        "real inputs: 4 runs: 4 files, 3 of them the judge's own samples, in 1 form, all agree \
         (2026-12-20 UTC); the pieces' Rust is the same since"
    );
}

/// A day is one of a time as the reports write it, and of nothing else.
#[test]
fn what_is_no_time_has_no_day() {
    for at in ["", "yesterday, or so", "2026-12-20", "2026-13-45T99:00:00Z"] {
        assert_eq!(day(at), "no date", "{at}");
    }
    assert_eq!(day("2026-12-20T23:30:00Z"), "2026-12-20 UTC");
    assert_eq!(
        own(with(suite("cli", Outcome::Passes), |s| {
            (s.report.ran_at, s.since) = ("yesterday, or so".into(), changed(1, 0, 0));
        })),
        "own tests: cli: its last result (no date) is from before the Rust of 1 piece changed: \
         harness own-tests run --suite cli"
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
    assert_eq!(read.in_file, Some(vec!["CLI".into(), "new".into()]));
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

/// The files to stand beside the inputs, each read where it lies: one that was
/// not there when the check ran, so that its way was not run, is said to have
/// come and not to have gone.
#[test]
fn the_files_beside_the_inputs_are_said_as_they_became() {
    let p = OnDisk::new("beside");
    let root = &p.ctx.root;
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).expect("write");
    let beside = |name: &str| {
        let file = crate::features::Input::File(name.into());
        crate::beside::Beside::new(file).now(root)
    };
    let mut report = inputs(8).report;
    (report.counts.runs, report.counts.identical) = (24, 24);
    report.pieces = p.accepted();
    report.ran_at = crate::ledger::now_utc();
    write("a.dict", "one");
    write("b.dict", "one");
    let way = |files: &[&str]| Shape {
        files: files.iter().map(|name| beside(name)).collect(),
        ..report.shapes[0].clone()
    };
    report.shapes = vec![way(&[]), way(&["a.dict", "b.dict"]), way(&["c.dict"])];
    assert!(report.shapes[1].was_run() && !report.shapes[2].was_run());
    skip(&mut report, 8);
    let say = |change: &dyn Fn(&mut Report)| {
        let mut report = report.clone();
        change(&mut report);
        let path = ic::report_path(&Ledger::of(&p.ctx));
        std::fs::write(path, report.to_bytes().expect("bytes")).expect("report");
        let mut lines = p.lines();
        assert_eq!(lines.len(), 1);
        lines.remove(0).replace(&report.ran_at[..10], "2026-12-20")
    };
    let day = "(2026-12-20 UTC; 2 of 2 pieces in Rust)";
    let of = "8 files, 3 of them the judge's own samples, in 3 forms, 1 of them not run";
    assert_eq!(
        say(&|_| {}),
        format!(
            "real inputs: 24 runs: {of}, 16 agree, 8 could not be compared {day}; the pieces' \
             Rust is the same since"
        )
    );
    write("c.dict", "one");
    assert_eq!(
        say(&|_| {}),
        "real inputs: its last result (2026-12-20 UTC) is from before 1 file to stand beside the \
         inputs became usable: harness inputs check"
    );
    assert_eq!(
        say(&|r| r.mixed_link = Some("ld: no".into())),
        "real inputs: the program did not link (2026-12-20 UTC); since then 1 file to stand \
         beside the inputs became usable: harness inputs check"
    );
    write("a.dict", "two");
    std::fs::remove_file(root.join("b.dict")).expect("remove");
    assert_eq!(
        say(&|r| differ(r, 1)),
        format!(
            "real inputs: 1 of 24 runs differed ({of}), 8 could not be compared {day}; since then \
             1 file to stand beside the inputs changed, 1 file to stand beside the inputs went \
             missing and 1 file to stand beside the inputs became usable: harness inputs check"
        )
    );
    // A folder where the file was: it is there, and no run can use it.
    std::fs::create_dir(root.join("b.dict")).expect("a folder");
    write("a.dict", "one");
    assert_eq!(
        say(&|r| {
            r.shapes.pop();
        }),
        "real inputs: its last result (2026-12-20 UTC) is from before 1 file to stand beside the \
         inputs became unusable: harness inputs check"
    );
    let _ = std::fs::remove_dir_all(root);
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
    let day = format!("{} UTC; 2 of 2 pieces in Rust", &report.ran_at[..10]);
    assert_eq!(
        lines,
        [
            format!(
                "real inputs: 7 runs: 7 files, 3 of them the judge's own samples, in 1 form, all \
                 agree ({day}); the pieces' Rust is the same since"
            ),
            format!("own tests: cli: passes ({day}); the pieces' Rust is the same since"),
            format!("own tests: unit: passes ({day}); the pieces' Rust is the same since")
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
