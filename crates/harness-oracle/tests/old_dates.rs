//! The judge never trusts cargo's timestamps (2026-12-13): a source file
//! whose bytes changed but whose modification time is older than the last
//! build (put back with `cp -p`, `rsync -a`, a restore from a backup) is
//! still built from its new bytes, so the verdict judges the bytes it
//! records — for a piece's crate and for the program crate alike.

mod common;

use common::{two, write, TempDir};
use harness_core::traits::OracleStrategy;
use harness_core::Verdict;
use harness_oracle::{CAbiDifferential, ProgramDifferential};
use std::path::Path;
use std::time::{Duration, SystemTime};

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The callee's Rust off by one: it builds, and its outputs differ.
const CALLEE_RS_WRONG: &str = "#[no_mangle]\n\
pub extern \"C\" fn callee_mix(a: i32) -> i32 {\n\
    (a as u32).wrapping_mul(31).wrapping_add(8) as i32\n}\n";

/// Write `text` to `path` and set its modification time an hour back: a
/// file put back from a backup with its old date, older than any build.
fn put_back_with_an_old_date(path: &Path, text: &str) {
    write(path, text);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open");
    file.set_modified(SystemTime::now() - Duration::from_secs(3600))
        .expect("set the old date");
}

fn verify_callee(root: &Path, target: &harness_core::TargetContext) -> Verdict {
    CAbiDifferential
        .verify(target, &two::unit(root, "u-callee"))
        .expect("oracle runs")
}

#[test]
fn a_changed_file_with_an_old_date_is_judged_by_its_new_bytes() {
    let tmp = TempDir::new("old-date-red");
    let root = tmp.path();
    let target = two::lay_out(root);
    let crate_dir = two::write_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    let green = verify_callee(root, &target);
    assert!(green.green, "{}", describe(&green));

    put_back_with_an_old_date(&crate_dir.join("src/lib.rs"), CALLEE_RS_WRONG);
    let red = verify_callee(root, &target);
    assert!(
        !red.green,
        "the old build was judged, not the new bytes:\n{}",
        describe(&red)
    );
    let failed = red.checks.iter().find(|c| !c.passed).expect("a red check");
    assert_eq!(failed.name, "differential-driver", "{}", describe(&red));
    assert_ne!(green.inputs.rust_crate, red.inputs.rust_crate);
}

#[test]
fn right_bytes_with_an_old_date_over_a_wrong_build_are_judged_green() {
    let tmp = TempDir::new("old-date-green");
    let root = tmp.path();
    let target = two::lay_out(root);
    let crate_dir = two::write_crate(root, "u-callee", "callee_rs", CALLEE_RS_WRONG);
    let red = verify_callee(root, &target);
    assert!(!red.green, "{}", describe(&red));

    put_back_with_an_old_date(&crate_dir.join("src/lib.rs"), two::CALLEE_RS);
    let green = verify_callee(root, &target);
    assert!(
        green.green,
        "the old wrong build was judged, not the restored bytes:\n{}",
        describe(&green)
    );
}

/// Two scenarios, as the program's own tests use.
const FEATURES: &str = "schema_version = 1\n\n\
[[feature]]\nid = \"count\"\nname = \"Count a file\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\n\
input = \"sample:text\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"no-file\"\nargs = [\"-c\"]\n";

#[test]
fn the_program_crate_is_judged_by_its_pieces_and_its_own_new_bytes() {
    let tmp = TempDir::new("old-date-program");
    let root = tmp.path();
    let target = two::lay_out(root);
    let callee = two::write_piece_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(root, "u-caller", "caller_rs", two::CALLER_RS);
    two::set_plan_with_main(root, "verified", "verified", "pending");
    write(&root.join("migration/features/features.toml"), FEATURES);
    let main_dir = two::place_main(root, &two::main_ffi_rs());
    let verify = || {
        ProgramDifferential
            .verify(&target, &two::unit(root, "u-main"))
            .expect("the program's judge runs")
    };
    let first = verify();
    assert!(first.green, "{}", describe(&first));
    // The program crate's target folder holds one stamp entry per crate
    // built into it: the program crate and each piece.
    let stamp: serde_json::Value = serde_json::from_slice(
        &std::fs::read(main_dir.join("target/.ruharness-built")).expect("the stamp"),
    )
    .expect("json");
    assert_eq!(stamp["schema_version"], 1);
    let mut names: Vec<&String> = stamp["crates"]
        .as_object()
        .expect("crates")
        .keys()
        .collect();
    names.sort();
    assert_eq!(names, ["callee_rs", "caller_rs", "u_main_rs"]);
    assert!(stamp["crates"]["callee_rs"]["digest"]
        .as_str()
        .is_some_and(|d| d.starts_with("blake3:")));

    // A piece built into the program crate's target folder, changed with an
    // old date.
    put_back_with_an_old_date(&callee.join("src/lib.rs"), CALLEE_RS_WRONG);
    let piece_changed = verify();
    assert!(
        !piece_changed.green,
        "the old build of the piece was judged:\n{}",
        describe(&piece_changed)
    );

    // Put right again (old date too: the stamp, not the date, decides).
    put_back_with_an_old_date(&callee.join("src/lib.rs"), two::CALLEE_RS);
    let again = verify();
    assert!(again.green, "{}", describe(&again));

    // The program crate's own logic.rs, changed with an old date.
    let logic = two::MAIN_LOGIC_RS.replace("bytes.len() as i32", "bytes.len() as i32 + 1");
    put_back_with_an_old_date(&main_dir.join("src/logic.rs"), &logic);
    let logic_changed = verify();
    assert!(
        !logic_changed.green,
        "the old build of the program crate was judged:\n{}",
        describe(&logic_changed)
    );
}
