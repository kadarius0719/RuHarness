//! `harness gen-driver` through to promotion, with no model: on a temp copy
//! of the vendored zopfli target, u001's committed test program is taken
//! away and given back as the hand-off's answer.
//!
//! - The test program where it now lives is the one the check just made
//!   judged: one build and one run there, the line says so, and the stored
//!   record is byte for byte the attempt's.
//! - A header of the unit's name planted beside the promoted file makes its
//!   object another one there: the full check runs (today's line), finds
//!   the test program's shape wrong where it lives, and rolls it back.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const UNIT: &str = "u001-katajainen";

/// The line said when the check in place keeps the check just made.
const SAME_IN_PLACE: &str = "gen-driver: checked where it now lives: same file, same inputs, \
                             same output as the check just made";
/// The line said before the full check in place.
const FULL_IN_PLACE: &str = "gen-driver: checking it once more where it now lives …";

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "build" || name_str == "target" || name_str == ".git" {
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
    // Every child inherits the test process's own adoption file, never the
    // person's (docs/PROJECT-MAP-DESIGN.md §3.7).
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

fn gen_driver(target: &str) -> Run {
    harness(&[
        "gen-driver",
        UNIT,
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ])
}

/// The one `*.request.json` in `dir`.
fn request(dir: &Path) -> PathBuf {
    let found: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".request.json"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

/// The answer to `request`: `driver` as the model's reply, in the envelope.
fn answer(request: &Path, driver: &str) {
    let text = format!("driver.c\n```c\n{driver}```\nRUHARNESS_END_OF_OUTPUT\n");
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    let response = request
        .to_string_lossy()
        .replace(".request.json", ".response.json");
    std::fs::write(response, body.to_string()).unwrap();
}

#[test]
fn a_promoted_test_program_is_checked_where_it_lives_once_unless_it_differs_there() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let t = std::env::temp_dir().join(format!("ruharness-gd-in-place-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&t);
    let _ = std::fs::remove_dir_all(&t);
    harness_core::adopt::testing::adoption_file();
    copy_dir(&repo.join("targets/zopfli"), &t);
    harness_core::adopt::testing::adopt(&t);
    let target = t.to_str().unwrap();
    let unit_dir = t.join("migration/units").join(UNIT);
    let dest = unit_dir.join("driver.c");
    let record = unit_dir.join("driver-validation.json");
    let driver = std::fs::read_to_string(&dest).unwrap();
    std::fs::remove_file(&dest).unwrap();

    // The question, then the committed test program as its answer.
    let r = gen_driver(target);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    answer(&request(&unit_dir.join("driver-traces")), &driver);
    let r = gen_driver(target);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let lines: Vec<&str> = r.stdout.lines().collect();
    let same = lines
        .iter()
        .position(|l| *l == SAME_IN_PLACE)
        .unwrap_or_else(|| panic!("{}", r.stdout));
    assert!(lines[same - 1].ends_with("-> GREEN"), "{}", r.stdout);
    // Its own times follow: one build and one run, no trial change.
    assert!(
        lines[same + 1].starts_with("gen-driver: took ")
            && lines[same + 1].contains("one run")
            && !lines[same + 1].contains("mutation"),
        "{}",
        r.stdout
    );
    assert!(
        lines[same + 2].starts_with("gen-driver: promoted migration/units/u001-katajainen/"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains(FULL_IN_PLACE), "{}", r.stdout);
    // Bugs were planted in katajainen.c: how many it caught, in the
    // check's own words.
    assert!(
        !r.stdout.contains("no bug could be planted"),
        "{}",
        r.stdout
    );
    assert!(
        lines[same + 3].starts_with("gen-driver: planted bugs: caught ")
            && lines[same + 3].contains(" places a bug could go, "),
        "{}",
        r.stdout
    );
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), driver);
    // The record stored is the one the attempt stored, byte for byte.
    let attempts: Vec<PathBuf> = std::fs::read_dir(unit_dir.join("driver-attempts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(attempts.len(), 1, "{attempts:?}");
    let stored = std::fs::read(&record).unwrap();
    assert_eq!(
        stored,
        std::fs::read(attempts[0].join("validation.json")).unwrap()
    );
    // It is the newest measure of the test program in place too.
    assert_eq!(
        stored,
        std::fs::read(unit_dir.join("driver-measure.json")).unwrap()
    );
    let v: serde_json::Value = serde_json::from_slice(&stored).unwrap();
    assert_eq!(v["green"], true, "{v}");
    // The times file is the check in place's: no trial change ran there.
    let times =
        std::fs::read_to_string(t.join("migration/build").join(UNIT).join("timings.json")).unwrap();
    let times: serde_json::Value = serde_json::from_str(&times).unwrap();
    let ran: Vec<&str> = times["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(ran.contains(&"one run"), "{ran:?}");
    assert!(!ran.contains(&"mutation"), "{ran:?}");

    // Promoted afresh beside a planted header named as the unit's: the
    // recorded attempt is checked again first (in its own folder, where no
    // such header is), then where it lives its object is another one. The
    // full check runs, finds a global the test program may not define, and
    // rolls the promotion back.
    std::fs::remove_file(&dest).unwrap();
    std::fs::remove_file(&record).unwrap();
    let header = std::fs::read_to_string(t.join("src/zopfli/katajainen.h")).unwrap();
    std::fs::write(
        unit_dir.join("katajainen.h"),
        format!("{header}\nint katajainen_planted = 1;\n"),
    )
    .unwrap();
    let r = gen_driver(target);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stdout.contains(FULL_IN_PLACE), "{}", r.stdout);
    assert!(!r.stdout.contains(SAME_IN_PLACE), "{}", r.stdout);
    assert!(
        r.stderr.contains(
            "promoted driver did not re-validate in place (failed: driver-shape) — rolled back"
        ),
        "{}",
        r.stderr
    );
    assert!(!dest.exists());
    assert!(!record.exists());
}
