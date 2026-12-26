//! `harness inputs check` on a temp copy of the vendored zopfli target
//! (`[oracle.whole_program] args = ["-c"]`, one accepted piece): every run
//! identical, the report on disk and fresh, the `--json` events, and the
//! two refusals. The hidden `--max-inputs` keeps it small.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::process::Command;

fn copy_dir(src: &Path, dst: &Path) {
    // Every child inherits the test process's own adoption file, never the
    // person's (docs/PROJECT-MAP-DESIGN.md §3.7).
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
        .expect("run harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn zopfli(tag: &str) -> common::Scratch {
    let dst = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("inputs-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dst);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &dst,
    );
    common::Scratch::new(dst)
}

#[test]
fn every_run_is_identical_and_the_report_is_written() {
    let root = zopfli("green");
    let target = root.to_str().unwrap();
    let run = harness(&["inputs", "check", "--target", target, "--max-inputs", "4"]);
    assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
    // The features' ways with an input, the whole-program one first, each
    // argument list once: -c, --zlib -c, --deflate -c, -v -c, --i1 -c.
    let lines: Vec<&str> = run.stdout.lines().collect();
    // The comparison's line, then which of the C's functions its runs were
    // seen to run.
    let at = |words: &str| lines.iter().position(|l| l.contains(words)).expect(words);
    let watched = lines[lines.len() - 1];
    assert_eq!(
        lines[at("inputs check: 20 runs (4 inputs")],
        // One of zopfli's 11 pieces is in Rust: the program as it stands
        // is compared (2026-12-19).
        "inputs check: 20 runs (4 inputs, 5 ways): the program as it stands (1 of 11 pieces in \
         Rust) and the all-C program agree on every one",
        "{}",
        run.stdout
    );
    assert!(
        watched.starts_with("inputs check: watched 20 of the 20 runs: they were seen to run ")
            && watched.contains(" functions of the C, "),
        "{watched}"
    );
    assert!(
        run.stdout.contains("inputs check: 20 of 20 runs"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("they were left out"),
        "the project holds more than one file: {}",
        run.stdout
    );
    // Its report was on disk, and what it came to on the screen, before
    // anything was watched: whatever ends the watching hides none of it.
    let came_to = at("agree on every one");
    assert!(at("wrote migration/inputs-check.json") < came_to);
    assert!(came_to < at("copying source_dir"));
    let ctx = harness_core::TargetContext::load(&root).expect("loads");
    let ledger = harness_core::ledger::Ledger::of(&ctx);
    let report = harness_core::inputs_check::load(&ledger).expect("the report is on disk");
    assert_eq!(report.counts.identical, 20);
    assert_eq!(
        report.differences.len() + report.counts.different as usize,
        0
    );
    assert_eq!(report.pieces.len(), 1);
    assert_eq!(report.pieces[0].unit, "u001-katajainen");
    assert_eq!(
        harness_core::inputs_check::state(
            &root,
            Some(&report),
            &harness_core::features::accepted_rust(&ctx)
        ),
        harness_core::inputs_check::State::Fresh
    );
    let harness_core::watched::Loaded::Record(record) = harness_core::watched::load(&ledger) else {
        panic!("the record is on disk")
    };
    assert_eq!((record.watched, record.of.runs, record.files), (20, 20, 4));
    // No piece changed status, no verdict was written.
    let plan = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    let committed = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli/migration/plan.toml"),
    )
    .unwrap();
    assert_eq!(plan, committed);

    // The status says what it found; of a copy of the project, no more than
    // that a report came along, until the check is made there.
    let line_of = |root: &Path| {
        let run = harness(&["state", "status", "--target", root.to_str().unwrap()]);
        assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
        let line = run.stdout.lines().find(|l| l.contains(" real inputs: "));
        line.expect("a line on real inputs").to_string()
    };
    let agree = |runs: &str, root: &Path| {
        let ctx = harness_core::TargetContext::load(root).expect("loads");
        let ledger = harness_core::ledger::Ledger::of(&ctx);
        let report = harness_core::inputs_check::load(&ledger).expect("the report is on disk");
        format!(
            "status: real inputs: {runs}, in 5 forms, all agree ({} UTC; 1 of 11 pieces in Rust); the \
             pieces' Rust is the same since",
            &report.ran_at[..10]
        )
    };
    assert_eq!(
        line_of(&root),
        agree("20 runs: 4 files, 3 of them the judge's own samples", &root)
    );
    let copy = common::Scratch::new(root.with_extension("copy"));
    // The one that does not adopt what it copies.
    common::copy_dir(&root, &copy);
    harness_core::adopt::adopt(&copy).expect("adopted");
    assert_eq!(
        line_of(&copy),
        format!(
            "status: real inputs: a report came with this project: harness inputs check \
             --target {}",
            copy.display()
        )
    );
    let target = copy.to_str().unwrap();

    // The events: progress, then the counts, then the result.
    let run = harness(&[
        "--json",
        "inputs",
        "check",
        "--target",
        target,
        "--max-inputs",
        "3",
    ]);
    assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
    let events: Vec<serde_json::Value> = run
        .stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("one JSON object a line"))
        .collect();
    let kinds: Vec<&str> = events.iter().filter_map(|e| e["k"].as_str()).collect();
    assert!(kinds.contains(&"inputs-progress"), "{kinds:?}");
    let check = events
        .iter()
        .find(|e| e["k"] == "inputs-check")
        .expect("the counts");
    assert_eq!(check["runs"], 15);
    assert_eq!(check["identical"], 15);
    assert_eq!(check["different"], 0);
    assert_eq!(check["path"], "migration/inputs-check.json");
    assert_eq!(kinds.last(), Some(&"result"));
    assert_eq!(
        line_of(&copy),
        agree(
            "15 runs: 3 files, all of them the judge's own samples",
            &copy
        )
    );
}

/// A watching that comes to nothing (the copy of the C does not build, for an
/// include that leaves the source folder) takes nothing from the comparison:
/// its report is the one the comparison alone gives, and so is the exit code,
/// where the two programs agree and where they do not.
#[test]
fn a_watching_that_fails_changes_neither_the_report_nor_the_exit_code() {
    struct Quiet;
    impl harness_oracle::InputsProgress for Quiet {
        fn message(&mut self, _: &str) {}
        fn runs(&mut self, _: u64, _: u64) {}
    }
    use common::two;
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("inputs-cli-fails-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = common::Scratch::new(root);
    let ctx = two::lay_out(&root);
    two::set_plan(&root, "verified", "pending", "\"u-callee\"");
    common::write(&root.join("src/outside.h"), "#define EXTRA 1\n");
    let c = root.join("src/two/callee.c");
    let text = std::fs::read_to_string(&c).unwrap();
    common::write(&c, &format!("#include \"../outside.h\"\n{text}"));
    two::scanned(&root, &[]);
    let ledger = harness_core::ledger::Ledger::of(&ctx);
    let wrong = two::CALLEE_RS.replace("wrapping_add(7)", "wrapping_add(8)");
    for (rust, code, came_to) in [
        (two::CALLEE_RS, 0, "agree on every one"),
        (wrong.as_str(), 10, "4 of 4 runs differ"),
    ] {
        two::write_crate(&root, "u-callee", "callee_rs", rust);
        let harness_oracle::InputsCheck::Done(mut alone, _) =
            harness_oracle::inputs_check(&ctx, 4, &mut Quiet).unwrap()
        else {
            panic!("it runs")
        };
        let target = root.to_str().unwrap();
        let run = harness(&["inputs", "check", "--target", target, "--max-inputs", "4"]);
        assert_eq!(run.code, code, "{}\n{}", run.stdout, run.stderr);
        let path = harness_core::inputs_check::report_path(&ledger);
        let written = std::fs::read(&path).unwrap();
        // When it ran is all that is not the same.
        let report = harness_core::inputs_check::load(&ledger).unwrap();
        alone.ran_at = report.ran_at;
        assert_eq!(
            String::from_utf8_lossy(&written),
            String::from_utf8_lossy(&alone.to_bytes().unwrap())
        );
        // The comparison's words, and then what became of the watching.
        let summary = run.stdout.find(came_to).expect(came_to);
        let failed = run
            .stdout
            .find("inputs check: which of the C's functions these runs run could not be watched: ")
            .expect("said");
        assert!(summary < run.stdout.find("copying source_dir").expect("said"));
        assert!(summary < failed, "{}", run.stdout);
        // Nor does a record that cannot be written change it.
        let record = harness_core::watched::path(&ledger);
        std::fs::remove_file(&record).unwrap();
        std::fs::create_dir(&record).unwrap();
        common::write(&record.join("in-the-way"), "");
        let run = harness(&["inputs", "check", "--target", target, "--max-inputs", "4"]);
        assert_eq!(run.code, code, "{}\n{}", run.stdout, run.stderr);
        assert!(
            run.stdout.contains(
                "inputs check: which of the C's functions these runs run is not recorded: "
            ),
            "{}",
            run.stdout
        );
        std::fs::remove_dir_all(&record).unwrap();
    }
}

#[test]
fn it_refuses_without_the_whole_program_check_or_a_piece_in_rust() {
    let root = zopfli("refused");
    let target = root.to_str().unwrap();
    let toml = std::fs::read_to_string(root.join("harness.toml")).unwrap();
    let without = toml.replace("[oracle.whole_program]\nargs = [\"-c\"]\n", "");
    assert_ne!(without, toml);
    std::fs::write(root.join("harness.toml"), &without).unwrap();
    let run = harness(&["inputs", "check", "--target", target]);
    assert_eq!(run.code, 1, "{}\n{}", run.stdout, run.stderr);
    assert!(
        run.stderr.contains(
            "inputs check: not run: the whole-program check is not configured for this target \
             (add [oracle.whole_program] args = [...] to harness.toml)"
        ),
        "{}",
        run.stderr
    );
    std::fs::write(root.join("harness.toml"), &toml).unwrap();
    let plan = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    std::fs::write(
        root.join("migration/plan.toml"),
        plan.replacen("status = \"verified\"", "status = \"pending\"", 1),
    )
    .unwrap();
    let run = harness(&["inputs", "check", "--target", target]);
    assert_eq!(run.code, 1, "{}\n{}", run.stdout, run.stderr);
    assert!(
        run.stderr
            .contains("no piece is in Rust yet: the two programs would be the same"),
        "{}",
        run.stderr
    );
    assert!(!root.join("migration/inputs-check.json").exists());
    assert!(!root.join("migration/build/.inputs-check").exists());
}
