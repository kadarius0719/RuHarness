//! A test program proven before 2026-12-19 (24 planted bugs drawn whatever
//! was thrown out, none planted in `#if` code) stays good: its record is
//! never out of date for that. Measuring it again is the user's to ask,
//! piece by piece: `harness gen-driver <unit> --measure-again`. On a temp
//! copy of the vendored `compress_bc5_lib` case (whose `u-lib` has a
//! generated, validated test program, recorded the old way):
//!
//! - `harness state status` says nothing of its test program, before and
//!   after;
//! - a test program that no longer passes today's check keeps its earlier
//!   record, byte for byte, and the way to a stronger one is said;
//! - one that passes is recorded anew, measured today's way, and how it did
//!   against the planted bugs is said;
//! - a piece with no recorded test program of the harness's is refused,
//!   with the way out.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use harness_core::driver::DriverValidation;
use std::path::Path;
use std::process::Command;

const CASE: &str = "../../targets/tractor/cases/Hidden-Tests/B01_organic/compress_bc5_lib";

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "build" || name_str == "target" || name_str == ".lock" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn harness(args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// A temp copy of the case, adopted.
fn case(tag: &str) -> common::Scratch {
    harness_core::adopt::testing::adoption_file();
    let t = std::env::temp_dir().join(format!("harness-measure-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join(CASE), &t);
    harness_core::adopt::testing::adopt(&t);
    common::Scratch::new(t)
}

fn status_line(t: &Path) -> String {
    let r = harness(&["state", "status", "--target", t.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    r.stdout
        .lines()
        .find(|l| l.starts_with("status: u-lib "))
        .unwrap_or_else(|| panic!("no u-lib line: {}", r.stdout))
        .to_string()
}

fn measure_again(t: &Path) -> Run {
    harness(&[
        "gen-driver",
        "u-lib",
        "--target",
        t.to_str().unwrap(),
        "--measure-again",
    ])
}

#[test]
fn a_test_program_measured_the_old_way_stays_good_until_measured_again() {
    let t = case("old");
    let record_path = t.join("migration/units/u-lib/driver-validation.json");
    let driver_path = t.join("migration/units/u-lib/driver.c");
    let old_bytes = std::fs::read(&record_path).unwrap();
    let old = DriverValidation::load(&record_path).unwrap();
    assert!(old.measured_the_old_way());
    let before = status_line(&t);
    assert!(!before.contains("test-program="), "{before}");

    // Today's check refuses a test program that no longer builds: the
    // earlier record is kept, byte for byte, and still counts.
    let driver = std::fs::read_to_string(&driver_path).unwrap();
    std::fs::write(&driver_path, "int main(void) { return nothing; }\n").unwrap();
    let r = measure_again(&t);
    assert_eq!(r.code, 10, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("gen-driver: the test program did not pass: driver-build"),
        "{}",
        r.stdout
    );
    let target = t.to_str().unwrap();
    assert!(
        r.stdout.contains(&format!(
            "gen-driver: its earlier record is kept and still counts; `harness gen-driver u-lib \
             --promote --target {target} --provider <name> --model <model>` asks for a stronger \
             test program"
        )),
        "{}",
        r.stdout
    );
    assert_eq!(std::fs::read(&record_path).unwrap(), old_bytes);

    // The test program as it was: measured today's way, and recorded.
    std::fs::write(&driver_path, &driver).unwrap();
    let r = measure_again(&t);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("gen-driver: measured u-lib's test program again and recorded "),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("gen-driver: planted bugs: caught "),
        "{}",
        r.stdout
    );
    let new = DriverValidation::load(&record_path).unwrap();
    assert!(!new.measured_the_old_way(), "{:?}", new.inputs.toolchain);
    assert_eq!(new.inputs.driver, old.inputs.driver);
    assert_eq!(status_line(&t), before);
    // No model was asked: the traces are the ones the case came with.
    assert_eq!(
        traces(&t),
        ["6a0e1ba6.request.json", "6a0e1ba6.response.json"]
    );
}

/// The file names in the piece's test-program traces, sorted.
fn traces(t: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(t.join("migration/units/u-lib/driver-traces"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_piece_without_a_recorded_test_program_is_refused_with_the_way_out() {
    let t = case("none");
    std::fs::remove_file(t.join("migration/units/u-lib/driver-validation.json")).unwrap();
    let r = measure_again(&t);
    assert_ne!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let target = t.to_str().unwrap();
    assert!(
        r.stderr.contains(&format!(
            "`u-lib` has no test program the harness wrote and recorded, so there is nothing to \
             measure again; `harness gen-driver u-lib --target {target} --provider <name> \
             --model <model>` asks for one"
        )),
        "{}",
        r.stderr
    );
}
