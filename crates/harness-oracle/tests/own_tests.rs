//! A run of a project's own tests that never ends (`harness own-tests run`),
//! with a limit no suite file can ask for; every other case is in
//! harness-cli's `tests/own_tests.rs`.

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
        .run_suite(&suite, Some(Duration::from_secs(2)), &mut |t| {
            told.push(match t {
                OwnTestsTold::Starting(given) => format!("{given:?}"),
                OwnTestsTold::Ended(run) => format!("{:?}", run.ended),
                OwnTestsTold::Note(words) => words,
            })
        })
        .expect("runs");
    assert_eq!(told, ["C", "OutOfTime"], "and no other run");
    assert_eq!(ran.report.outcome, Outcome::OutOfTime);
    assert_eq!(ran.report.runs[0].ended, Ended::OutOfTime);
    let took = ran.report.runs[0].seconds;
    assert!((2.0..60.0).contains(&took), "{took}");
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
