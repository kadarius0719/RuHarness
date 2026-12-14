//! `harness export` through the binary, on a temp copy of the vendored
//! zopfli target, whose pieces are mostly still C: the refusal is one
//! plain sentence on stderr with exit 1, in `--json` an `error` event, and
//! nothing is written. The export itself is tested on the oracle's
//! two-piece fixture (crates/harness-oracle/tests/export.rs).

use std::path::{Path, PathBuf};
use std::process::Command;

fn copy_dir(src: &Path, dst: &Path) {
    harness_core::adopt::testing::adoption_file();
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
    if dst.join("migration").is_dir() {
        harness_core::adopt::testing::adopt(dst);
    }
}

/// A fresh copy of zopfli and a folder beside it for the export.
fn zopfli(tag: &str) -> (PathBuf, PathBuf) {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("export-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("zopfli");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &root,
    );
    (root, base.join("out"))
}

/// Run the harness: exit code, stdout, stderr.
fn harness(args: &[&str]) -> (i32, String, String) {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .output()
        .expect("run harness");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_program_not_yet_in_rust_is_refused_in_one_sentence_and_nothing_is_written() {
    let (root, out) = zopfli("refused");
    let (root_s, out_s) = (root.to_str().unwrap(), out.to_str().unwrap());
    let (code, stdout, stderr) = harness(&[
        "export",
        "--target",
        root_s,
        "--to",
        out_s,
        "--name",
        "zopfli",
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    let line = stderr.lines().last().unwrap_or("");
    assert!(line.starts_with("error: export: "), "{stderr}");
    assert!(!out.exists());
    assert!(!root
        .join("migration/build")
        .join(harness_oracle::EXPORT_BUILD_DIR)
        .exists());

    // In events: the same words in an `error` event, and the result.
    let (code, stdout, _) = harness(&[
        "--json",
        "export",
        "--target",
        root_s,
        "--to",
        out_s,
        "--name",
        "zopfli",
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 1);
    let words = line.trim_start_matches("error: ");
    assert!(
        stdout
            .lines()
            .any(|l| l.contains("\"k\":\"error\"") && l.contains(&words[..40])),
        "{stdout}"
    );
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}
