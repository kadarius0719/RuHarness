//! A result counts only when it is the same every time it is produced (the
//! zstd run of 2026-12-21, whose worker-thread piece was accepted on a
//! lucky run): a piece whose C starts a thread has each build of its test
//! program run again and again; a test program that prints what timing
//! decides is refused as such, a Rust that matches on some runs only is red
//! with the count, and a piece without threads is judged as it was.
//!
//! What timing decides is stood in for by the clock's microseconds, four
//! values as likely as each other: a test that varied by racing threads
//! would itself pass or fail by luck. Twenty runs all agree less than once
//! in a hundred thousand million times.

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::threads::RUNS_TOOLCHAIN_ENTRY;
use harness_core::traits::OracleStrategy;
use harness_core::verdict::{says_rust_varies, says_test_varies, Check};
use harness_core::{Facts, TargetContext, Unit};
use harness_oracle::{validate_driver, CAbiDifferential};
use std::path::Path;

/// One worker adds; `work_seen` is what timing decides: no caller can rely
/// on it, and a test program must not print it.
const WORK_C: &str = "#include <pthread.h>\n#include <time.h>\n#include \"unit.h\"\n\
static int given;\nstatic int sum;\n\
static void* run(void* p) { (void)p; sum = given * 3 + 1; return 0; }\n\
int work_sum(int n) {\n  pthread_t worker;\n  given = n;\n\
  if (pthread_create(&worker, 0, run, 0) != 0) return -1;\n\
  pthread_join(worker, 0);\n  return sum;\n}\n\
int work_seen(void) {\n  struct timespec now;\n  clock_gettime(CLOCK_REALTIME, &now);\n\
  return (int)(now.tv_nsec / 1000 % 4);\n}\n";
const WORK_H: &str = "int work_sum(int n);\nint work_seen(void);\n";

const STEADY_DRIVER: &str = "#include <stdio.h>\n#include \"unit.h\"\nint main(void) {\n\
  for (int i = -4; i < 9; i++) printf(\"sum %d = %d\\n\", i, work_sum(i));\n\
  int seen = work_seen();\n  printf(\"seen in range %d\\n\", seen >= 0 && seen < 4);\n\
  return 0;\n}\n";

const STEADY_RS: &str = "use std::sync::atomic::{AtomicI32, Ordering};\n\
static SUM: AtomicI32 = AtomicI32::new(0);\n\
#[no_mangle]\npub extern \"C\" fn work_sum(n: i32) -> i32 {\n\
    let worker = std::thread::Builder::new().stack_size(1 << 18)\n\
        .spawn(move || SUM.store(n * 3 + 1, Ordering::SeqCst));\n\
    if worker.map(|w| w.join().is_err()).unwrap_or(true) { return -1; }\n\
    SUM.load(Ordering::SeqCst)\n}\n\
#[no_mangle]\npub extern \"C\" fn work_seen() -> i32 {\n\
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);\n\
    now.map_or(0, |d| (d.subsec_micros() % 4) as i32)\n}\n";

/// The target `u-one`, its C calling `pthread_create` when `threaded` (the
/// facts say it, as a scan would).
fn target(root: &Path, driver: &str, rust: &str, threaded: bool) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"one\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/unit.c"), WORK_C);
    write(&root.join("src/unit.h"), WORK_H);
    write(&root.join("migration/units/u-one/driver.c"), driver);
    let dir = root.join("migration/units/u-one/one_rs");
    write(
        &dir.join("Cargo.toml"),
        "[package]\nname = \"one_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n\
         [profile.release]\npanic = \"abort\"\n",
    );
    write(&dir.join("src/lib.rs"), "pub mod ffi;\npub mod logic;\n");
    write(&dir.join("src/ffi.rs"), "");
    write(&dir.join("src/logic.rs"), rust);
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: path.to_string(),
        hash: String::new(),
        includes: includes.iter().map(|i| (*i).to_string()).collect(),
    };
    let call = |from: &str, to: &str| RefRecord {
        from: from.into(),
        file: "src/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
    };
    Facts {
        frontend: "test-inline".to_string(),
        files: vec![file("src/unit.c", &["src/unit.h"]), file("src/unit.h", &[])],
        refs: [
            ("work_seen", "clock_gettime"),
            ("work_sum", "pthread_create"),
        ]
        .into_iter()
        .take(if threaded { 2 } else { 1 })
        .map(|(from, to)| call(from, to))
        .collect(),
        ..Facts::default()
    }
    .store(&root.join("migration/facts.jsonl"))
    .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-one\"\nstatus = \"pending\"\nfiles = [\"src/unit.c\"]\n\
         symbols = [\"work_sum\", \"work_seen\"]\n\n\
         [oracle]\nkind = \"c-abi-differential\"\ndriver = \"migration/units/u-one/driver.c\"\n\
         rust_crate = \"one_rs\"\nreplaces = [\"src/unit.c\"]\n",
    )
    .expect("unit parses");
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

fn describe(checks: &[Check]) -> String {
    checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

fn check<'c>(checks: &'c [Check], name: &str) -> &'c Check {
    checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no `{name}`: {}", describe(checks)))
}

/// The driver that prints what timing decides.
fn varying_driver() -> String {
    let varying = STEADY_DRIVER.replace("return 0;", "printf(\"seen %d\\n\", seen);\n  return 0;");
    assert_ne!(varying, STEADY_DRIVER);
    varying
}

#[test]
fn a_test_program_that_prints_what_timing_decides_is_refused_as_such() {
    let tmp = TempDir::new("threads-test-varies");
    let (target, unit) = target(tmp.path(), &varying_driver(), STEADY_RS, true);
    let driver = tmp.path().join("migration/units/u-one/driver.c");
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    let said = describe(&v.checks);
    assert!(!v.green, "{said}");
    let refused = check(&v.checks, "determinism");
    assert!(
        !refused.passed && says_test_varies(&refused.detail),
        "{said}"
    );
    assert!(
        refused.detail.contains(" runs")
            && refused.detail.contains("The first difference: at line"),
        "{said}"
    );
    // No bug was planted: output that varies could only pretend to catch.
    assert!(v.mutation.is_none(), "{said}");

    // The same in a verify: the test program is blamed, never the Rust.
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("verify runs");
    let said = describe(&verdict.checks);
    assert!(!verdict.green, "{said}");
    let refused = check(&verdict.checks, "differential-driver");
    assert!(says_test_varies(&refused.detail), "{said}");
    assert!(refused.detail.contains(" of 20 runs "), "{said}");
    assert!(
        verdict
            .what_varies()
            .is_some_and(|c| c.name == refused.name),
        "{said}"
    );
    assert!(!verdict.checks.iter().any(|c| says_rust_varies(&c.detail)));
}

#[test]
fn a_steady_threaded_piece_passes_and_its_records_say_it_was_run_again_and_again() {
    let tmp = TempDir::new("threads-steady");
    let (target, unit) = target(tmp.path(), STEADY_DRIVER, STEADY_RS, true);
    let driver = tmp.path().join("migration/units/u-one/driver.c");
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    let said = describe(&v.checks);
    for name in ["determinism", "opt-levels", "sanitizers"] {
        assert!(check(&v.checks, name).passed, "{said}");
    }
    assert!(
        check(&v.checks, "determinism").detail.contains("22 runs"),
        "{said}"
    );
    let entry = RUNS_TOOLCHAIN_ENTRY.to_string();
    assert!(v.inputs.toolchain.contains(&entry));

    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("verify runs");
    let said = describe(&verdict.checks);
    assert!(verdict.green, "{said}");
    assert!(verdict.inputs.toolchain.contains(&entry));
    assert!(
        check(&verdict.checks, "differential-driver")
            .detail
            .contains("20 runs"),
        "{said}"
    );
}

/// The Rust that matches on some runs only: red, with the count, the C
/// cleared, one difference, and what it points at.
#[test]
fn a_rust_that_matches_on_some_runs_only_is_red_with_the_count() {
    let varying = STEADY_RS.replace(
        "SUM.load(Ordering::SeqCst)\n",
        "SUM.load(Ordering::SeqCst) + i32::from(n == 5 && work_seen() == 0)\n",
    );
    assert_ne!(varying, STEADY_RS);
    let tmp = TempDir::new("threads-rust-varies");
    let (target, unit) = target(tmp.path(), STEADY_DRIVER, &varying, true);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("verify runs");
    let said = describe(&verdict.checks);
    assert!(!verdict.green, "{said}");
    let red = check(&verdict.checks, "differential-driver");
    assert!(!red.passed && says_rust_varies(&red.detail), "{said}");
    for words in [
        " of 20 runs did not match the C, and the other ",
        "the C gave the same result on each of its ",
        "which points at timing between threads",
        "One run that did not match: ",
        "sum 5 = 1",
    ] {
        assert!(red.detail.contains(words), "no {words:?}: {said}");
    }
}

/// A piece without threads: its records hold nothing new, its C runs once
/// in a verify, and its Rust once more than it did, which is enough to say
/// that two runs do not agree when they do not.
#[test]
fn a_piece_without_threads_is_judged_as_before() {
    let tmp = TempDir::new("threads-none");
    let (target, unit) = target(tmp.path(), STEADY_DRIVER, STEADY_RS, false);
    let driver = tmp.path().join("migration/units/u-one/driver.c");
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    let said = describe(&v.checks);
    assert!(check(&v.checks, "determinism").passed, "{said}");
    assert!(
        !said.contains("22 runs") && !said.contains("20 runs"),
        "{said}"
    );
    assert!(!harness_core::threads::repeated(&v.inputs.toolchain));
    // The facts do not say it starts threads, so the Rust's own thread is
    // refused as a capability the C lacks; every run it was given matched.
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("verify runs");
    let said = describe(&verdict.checks);
    assert!(!harness_core::threads::repeated(&verdict.inputs.toolchain));
    assert!(!said.contains("20 runs"), "{said}");
}
