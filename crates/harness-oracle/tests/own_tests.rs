//! Runs of a project's own tests that never end (`harness own-tests run`), with
//! a limit no suite file can ask for; every other case is in harness-cli's
//! `tests/own_tests.rs`.

#![cfg(target_os = "macos")]

mod common;

use common::{two, TempDir};
use harness_core::own_tests::{self as ot, Ended, Given, Outcome};
use harness_oracle::{OwnTests, OwnTestsOpened, OwnTestsTold};
use std::time::Duration;

struct Quiet;

impl harness_oracle::InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}
    fn runs(&mut self, _: u64, _: u64) {}
}

/// Whether a process of this id runs.
fn runs(pid: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("kill -0")
        .success()
}

/// Long enough for a shell and a Perl to start on a busy computer.
const LIMIT: Duration = Duration::from_secs(10);

fn in_words(told: OwnTestsTold<'_>) -> String {
    match told {
        OwnTestsTold::Starting(given) => format!("{given:?}"),
        OwnTestsTold::Ended(run) => format!("{:?}", run.ended),
        OwnTestsTold::Note(words) => words,
    }
}

#[test]
fn a_run_that_never_ends_is_stopped_at_its_limit_with_all_it_started() {
    let tmp = TempDir::new("own-tests-limit");
    let root = tmp.path().join("two");
    let target = two::lay_out(&root);
    // Two processes left: one in the run's own group, one that left its
    // group and its session.
    let suite = ot::parse(
        "[[suite]]\nname = \"ends-never\"\nfirst = [\"sleep 600 & echo left $!\"]\n\
         run = \"perl -e 'use POSIX; if (my $p = fork) { print qq(left $p), chr 10; exit } \
         POSIX::setsid(); close STDOUT; exec qw(sleep 600)'; sleep 600; {program}\"\n",
    )
    .expect("reads")
    .remove(0);
    let OwnTestsOpened::Ready(tests) = OwnTests::open(&target, &mut Quiet).expect("opens") else {
        panic!("refused");
    };
    let mut told = Vec::new();
    let ran = tests
        .run_suite(&suite, Some(LIMIT), &mut |t| told.push(in_words(t)))
        .expect("runs");
    assert_eq!(told, ["C", "OutOfTime"], "and no other run");
    assert_eq!(ran.report.outcome, Outcome::OutOfTime);
    assert_eq!(ran.report.runs[0].ended, Ended::OutOfTime);
    let took = ran.report.runs[0].seconds;
    assert!((10.0..90.0).contains(&took), "{took}");
    let (given, log) = &ran.logs[0];
    assert_eq!(*given, Given::C);
    let log = String::from_utf8_lossy(log);
    let left: Vec<&str> = log
        .lines()
        .filter_map(|l| l.strip_prefix("left "))
        .collect();
    assert_eq!(left.len(), 2, "{log}");
    assert_eq!(ran.last.len(), 2);
    for pid in left {
        assert!(!runs(pid), "{pid} still runs");
    }
}

/// A `first` line that waits for the program, and a command that ignores it:
/// with the stand-in the command never runs, so nothing shows that the tests
/// notice the program, and the Rust is not run. A command that is only slow is
/// no better: it had not ended with the stand-in either.
#[test]
fn a_stand_in_run_that_had_not_ended_is_never_a_step_towards_a_pass() {
    let tmp = TempDir::new("own-tests-wait");
    let root = tmp.path().join("two");
    let target = two::lay_out(&root);
    two::write_piece_crate(&root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::set_plan(&root, "verified", "pending", "\"u-callee\"");
    let suites = ot::parse(
        "[[suite]]\nname = \"waits\"\nfirst = [\"printf hello > in.txt\", \
         \"until {program} -c in.txt; do sleep 1; done\"]\nrun = \"echo ran\"\n\
         [[suite]]\nname = \"slow\"\n\
         run = \"printf hello > in.txt; {program} -c in.txt || sleep 600\"\n",
    )
    .expect("reads");
    let OwnTestsOpened::Ready(tests) = OwnTests::open(&target, &mut Quiet).expect("opens") else {
        panic!("refused");
    };
    assert_eq!(tests.pieces().in_rust, 1, "a pass would speak of Rust");
    for (suite, outcome, how) in [
        (
            &suites[0],
            Outcome::NotPrepared,
            "NotPreparedInTime { line: \"until {program} -c in.txt; do sleep 1; done\" }",
        ),
        (&suites[1], Outcome::StandInOutOfTime, "OutOfTime"),
    ] {
        let mut told = Vec::new();
        let ran = tests
            .run_suite(suite, Some(LIMIT), &mut |t| told.push(in_words(t)))
            .expect("runs");
        assert_eq!(told, ["C", "Ended { code: 0 }", "StandIn", how]);
        assert_eq!(ran.report.outcome, outcome);
        let log = String::from_utf8_lossy(&ran.logs[1].1).into_owned();
        assert!(!log.contains("ran"), "{log}");
    }
}
