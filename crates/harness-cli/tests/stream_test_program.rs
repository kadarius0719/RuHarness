//! A piece handed a stream whose test program was checked before test
//! programs could make streams (2026-12-10): its stored validation lacks the
//! stream entry, so its test program is out of date. On a temp copy of the
//! vendored `read_scalefactors_lib` case (whose `u-lib` has a generated,
//! validated test program) with facts that say `u-lib`'s C calls `fread`:
//!
//! - `harness state status` says its test program is out of date (and says
//!   nothing of the kind before the facts say it reads a stream);
//! - `harness migrate` refuses it: its test program must be made again;
//! - `harness gen-driver` asks the model for a new test program, with the
//!   request's `[DRIVER STREAMS]` section.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CASE: &str = "../../targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib";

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
    let t = std::env::temp_dir().join(format!("harness-stream-tp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join(CASE), &t);
    harness_core::adopt::testing::adopt(&t);
    common::Scratch::new(t)
}

/// The facts now say `u-lib`'s C calls `fread`: it reads a stream it is
/// handed, and has no file grant.
fn reads_a_stream(t: &Path) {
    let facts = t.join("migration/facts.jsonl");
    let mut text = std::fs::read_to_string(&facts).unwrap();
    text.push_str(
        "{\"k\":\"ref\",\"from\":\"read_scalefactors\",\"file\":\"test_case/src/lib.c\",\
         \"to\":\"fread\",\"refkind\":\"call\",\"resolved\":false}\n",
    );
    std::fs::write(&facts, text).unwrap();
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

#[test]
fn a_stream_pieces_test_program_made_before_streams_is_out_of_date_and_asked_for_anew() {
    let t = case("status");
    let target = t.to_str().unwrap();
    // Before: nothing said, migrate's test-program check passes.
    let before = status_line(&t);
    assert!(!before.contains("test-program="), "{before}");

    reads_a_stream(&t);
    // Only the marker was added to the line, with the way out.
    assert_eq!(
        status_line(&t),
        format!(
            "{before} test-program=out-of-date(made before test programs could make streams; \
             `harness gen-driver u-lib --promote --target {target}` asks for a new one)"
        )
    );

    // migrate: its test program must be made again first.
    let r = harness(&[
        "migrate",
        "u-lib",
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr
            .contains("made before test programs could make streams; `harness gen-driver u-lib"),
        "{}",
        r.stderr
    );
    assert!(!t.join("migration/units/u-lib/traces/m").exists());

    // gen-driver: a new question, carrying [DRIVER STREAMS].
    let r = harness(&[
        "gen-driver",
        "u-lib",
        "--target",
        target,
        "--provider=external",
        "--model=m",
        "--promote",
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    let traces = t.join("migration/units/u-lib/driver-traces");
    let requests: Vec<PathBuf> = std::fs::read_dir(&traces)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".request.json"))
        .collect();
    let asked: Vec<String> = requests
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .filter(|text| text.contains("[DRIVER STREAMS]"))
        .collect();
    assert_eq!(asked.len(), 1, "{requests:?}");
    assert!(asked[0].contains("fmemopen"), "{}", asked[0]);
}
