//! `harness build --to <folder>` through the binary. On a temp copy of the
//! vendored zopfli target (one accepted piece): both programs and the
//! piece's library are written, run to the same output, a second run
//! replaces only what the first wrote, the folder rules refuse in plain
//! words, the `--json` event, and a project with no piece in Rust yet. On
//! the oracle's two-piece fixture with every piece and the program's start
//! in Rust: the cargo-built program, the libraries in the order to link
//! them, and a C program of the person's linked against them.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::{two, TempDir};
use harness_core::ledger::Ledger;
use harness_core::traits::OracleStrategy;
use harness_core::TargetContext;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh copy of zopfli in `tmp`; adopted as made here unless
/// `copied` (then the first command's `--adopt` adopts it, as a person
/// adopts a copy, and its verdict is "made elsewhere").
fn zopfli(tmp: &TempDir, copied: bool) -> PathBuf {
    let root = tmp.path().join("zopfli");
    common::copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &root,
    );
    if !copied {
        harness_core::adopt::testing::adopt(&root);
    }
    root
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

/// Run `program` with `args`: its exit code and stdout.
fn run(program: &Path, args: &[&str]) -> (i32, Vec<u8>) {
    let out = Command::new(program)
        .args(args)
        .output()
        .expect("run the program");
    (out.status.code().unwrap_or(-1), out.stdout)
}

/// Every file under `dir`, relative, sorted.
fn listing(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                out.push(
                    path.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn both_programs_and_the_library_are_written_and_a_second_run_replaces_only_them() {
    let tmp = TempDir::new("cli-build");
    let root = zopfli(&tmp, true);
    let out = tmp.path().join("programs");
    let (root_s, out_s) = (root.to_str().unwrap(), out.to_str().unwrap());
    let (code, stdout, stderr) = harness(&["--adopt", "build", "--target", root_s, "--to", out_s]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let c = out.join("c/zopfli");
    let mixed = out.join("as-it-stands/zopfli");
    let lines: Vec<&str> = stdout.lines().collect();
    let at = |prefix: &str| {
        lines
            .iter()
            .position(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no line {prefix:?}:\n{stdout}"))
    };
    assert_eq!(
        lines[at("build: the C program: ")],
        format!("build: the C program: {}", c.display())
    );
    assert_eq!(
        lines[at("build: the program as it stands")],
        format!(
            "build: the program as it stands (1 of 11 pieces in Rust): {}",
            mixed.display()
        )
    );
    let libs = at("build: the Rust pieces as libraries");
    assert_eq!(
        lines[libs],
        format!(
            "build: the Rust pieces as libraries, in the order to link them: {}/ (1 file)",
            out.join("as-it-stands/lib").display()
        )
    );
    assert_eq!(
        lines[libs + 1],
        "     1. libkatajainen_rs.a  (u001-katajainen)"
    );
    // The copy came with its verdict: checked on another computer.
    assert!(
        stdout.contains(
            "build: 1 piece in Rust was last checked on another computer, before you adopted \
             this folder: `harness verify --made-elsewhere"
        ),
        "{stdout}"
    );
    assert_eq!(
        lines.last().copied(),
        Some(
            "build: to see whether your project's own tests pass on the Rust, run them with \
             each of the two programs and compare: what passes with the first should pass \
             with the second, and about as fast"
        )
    );
    assert!(at("build: the C program") < libs && libs < lines.len() - 1);
    assert_eq!(
        listing(&out),
        [
            ".ruharness-build",
            "as-it-stands/lib/libkatajainen_rs.a",
            "as-it-stands/zopfli",
            "c/zopfli"
        ]
    );
    let marker = harness_core::build_to::Marker::parse(
        &std::fs::read(out.join(".ruharness-build")).unwrap(),
    )
    .expect("the marker reads");
    assert_eq!(marker.program, "zopfli");
    assert_eq!(marker.link_order, ["libkatajainen_rs.a"]);

    // The command runs nothing; the test does: both programs give the same
    // output on a sample, as the judge runs it.
    let sample = tmp.path().join("sample.txt");
    std::fs::write(&sample, "the same words, again and again. ".repeat(300)).unwrap();
    let sample_s = sample.to_str().unwrap();
    let c_run = run(&c, &["-c", sample_s]);
    assert_eq!(c_run.0, 0);
    assert!(!c_run.1.is_empty());
    assert_eq!(run(&mixed, &["-c", sample_s]), c_run);

    // A second run replaces what the first wrote, and nothing else.
    std::fs::write(out.join("my-notes.txt"), "mine").unwrap();
    std::fs::write(&c, "stale").unwrap();
    let (code, stdout, stderr) = harness(&["build", "--target", root_s, "--to", out_s]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("build: removed the 3 files of the earlier build first"),
        "{stdout}"
    );
    assert_eq!(
        std::fs::read_to_string(out.join("my-notes.txt")).unwrap(),
        "mine"
    );
    assert_eq!(run(&c, &["-c", sample_s]), c_run);
    assert_eq!(listing(&out).len(), 5);

    // The events: one `build` event with the folder's facts, then the
    // result.
    let (code, stdout, stderr) = harness(&["--json", "build", "--target", root_s, "--to", out_s]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let events: Vec<serde_json::Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("one JSON object a line"))
        .collect();
    let built = events
        .iter()
        .find(|e| e["k"] == "build")
        .expect("the build event");
    assert_eq!(built["name"], "zopfli");
    assert_eq!(built["c"], c.display().to_string());
    assert_eq!(built["as_it_stands"], mixed.display().to_string());
    assert_eq!(built["pieces"], 11);
    assert_eq!(built["in_rust"], serde_json::json!(["u001-katajainen"]));
    assert_eq!(built["start_in_rust"], false);
    assert_eq!(
        built["libraries"],
        serde_json::json!([{"unit": "u001-katajainen", "file": "libkatajainen_rs.a"}])
    );
    assert_eq!(
        built["made_elsewhere"],
        serde_json::json!(["u001-katajainen"])
    );
    assert_eq!(built["behind"], serde_json::json!([]));
    assert_eq!(built["replaced"], 3);
    assert_eq!(events.last().and_then(|e| e["k"].as_str()), Some("result"));
}

#[test]
fn a_folder_that_is_not_the_commands_to_write_is_refused_and_nothing_is_built() {
    let tmp = TempDir::new("cli-build-refused");
    let root = zopfli(&tmp, false);
    let root_s = root.to_str().unwrap();
    let scratch = root
        .join("migration/build")
        .join(harness_oracle::BUILD_TO_BUILD_DIR);

    // A folder of the person's, not empty.
    let theirs = tmp.path().join("theirs");
    std::fs::create_dir_all(&theirs).unwrap();
    std::fs::write(theirs.join("photo.jpg"), "x").unwrap();
    let theirs_s = theirs.to_str().unwrap();
    let (code, stdout, stderr) = harness(&["build", "--target", root_s, "--to", theirs_s]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert_eq!(
        stderr.lines().last().unwrap_or(""),
        format!(
            "error: build: {theirs_s} is not empty and holds no earlier harness build: write \
             them to an empty folder, or to a new one"
        )
    );
    assert_eq!(listing(&theirs), ["photo.jpg"]);

    // Inside migration/ (inside the project at all).
    let inside = root.join("migration/programs");
    let inside_s = inside.to_str().unwrap();
    let (code, stdout, stderr) = harness(&["build", "--target", root_s, "--to", inside_s]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert_eq!(
        stderr.lines().last().unwrap_or(""),
        format!(
            "error: build: {inside_s} is inside the project, where the harness reads every \
             file: write them to a folder outside it"
        )
    );
    assert!(!inside.exists());
    // Both refused before anything was built.
    assert!(!scratch.exists());

    // A file of the person's where the command would write a program.
    let half = tmp.path().join("half");
    std::fs::create_dir_all(half.join("c")).unwrap();
    std::fs::write(half.join("c/zopfli"), "mine").unwrap();
    std::fs::write(
        half.join(".ruharness-build"),
        harness_core::build_to::Marker {
            schema: harness_core::build_to::SCHEMA_NAME.into(),
            schema_version: harness_core::build_to::SCHEMA_VERSION,
            written_at: "2026-12-15T00:00:00Z".into(),
            tool: None,
            program: "zopfli".into(),
            link_order: Vec::new(),
            files: Vec::new(),
        }
        .to_bytes()
        .unwrap(),
    )
    .unwrap();
    let half_s = half.to_str().unwrap();
    let (code, stdout, stderr) = harness(&["build", "--target", root_s, "--to", half_s]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert!(
        stderr.contains(&format!(
            "build: {half_s} holds c/zopfli, which this build would write and the earlier \
             harness build did not: move it away, or write them to another folder"
        )),
        "{stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(half.join("c/zopfli")).unwrap(),
        "mine"
    );
}

#[test]
fn with_no_piece_in_rust_yet_the_two_programs_are_the_same_c() {
    let tmp = TempDir::new("cli-build-no-rust");
    let root = zopfli(&tmp, false);
    let plan = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    std::fs::write(
        root.join("migration/plan.toml"),
        plan.replacen("status = \"verified\"", "status = \"pending\"", 1),
    )
    .unwrap();
    let out = tmp.path().join("programs");
    let (code, stdout, stderr) = harness(&[
        "build",
        "--target",
        root.to_str().unwrap(),
        "--to",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains(&format!(
            "build: the program as it stands (0 of 11 pieces in Rust): {}",
            out.join("as-it-stands/zopfli").display()
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains("build: no piece is in Rust yet: the two programs are the same C"),
        "{stdout}"
    );
    assert!(!stdout.contains("as libraries"), "{stdout}");
    assert!(!stdout.contains("another computer"), "{stdout}");
    assert_eq!(
        listing(&out),
        [".ruharness-build", "as-it-stands/zopfli", "c/zopfli"]
    );
    let sample = root.join("src/zopfli/util.c");
    let sample_s = sample.to_str().unwrap();
    assert_eq!(
        run(&out.join("as-it-stands/zopfli"), &["-c", sample_s]),
        run(&out.join("c/zopfli"), &["-c", sample_s])
    );
}

/// Verify `unit` with `judge` and store its green verdict as `verify` does.
fn verify_and_store(root: &Path, target: &TargetContext, judge: &dyn OracleStrategy, unit: &str) {
    let verdict = judge
        .verify(target, &two::unit(root, unit))
        .expect("the judge runs");
    assert!(verdict.green, "{unit}: {:#?}", verdict.checks);
    verdict
        .store(&Ledger::of(target).verdict_latest_path(unit))
        .expect("stored");
}

#[test]
fn with_every_piece_and_the_start_in_rust_the_libraries_link_a_program_of_the_persons() {
    let tmp = TempDir::new("cli-build-all-rust");
    let root = tmp.path().join("two-project");
    std::fs::create_dir_all(&root).unwrap();
    let target = two::lay_out(&root);
    two::write_piece_crate(&root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(&root, "u-caller", "caller_rs", two::CALLER_RS);
    two::set_plan_with_main(&root, "verified", "verified", "verified");
    two::place_main(&root, &two::main_ffi_rs());
    let facts_path = root.join("migration/facts.jsonl");
    let mut facts = harness_core::Facts::load(&facts_path).expect("facts");
    for file in &mut facts.files {
        file.hash = harness_core::hash::file_hash(&root.join(&file.path)).expect("hashed");
    }
    facts.store(&facts_path).expect("stored");
    verify_and_store(
        &root,
        &target,
        &harness_oracle::CAbiDifferential,
        "u-callee",
    );
    verify_and_store(
        &root,
        &target,
        &harness_oracle::CAbiDifferential,
        "u-caller",
    );
    verify_and_store(
        &root,
        &target,
        &harness_oracle::ProgramDifferential,
        "u-main",
    );

    let out = tmp.path().join("programs");
    let (code, stdout, stderr) = harness(&[
        "build",
        "--target",
        root.to_str().unwrap(),
        "--to",
        out.to_str().unwrap(),
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("build: building the program with cargo (u-main)…"),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "build: the program as it stands (all 3 pieces in Rust): {}",
            out.join("as-it-stands/two").display()
        )),
        "{stdout}"
    );
    // Callers before the pieces they call, as the tool links them.
    let lines: Vec<&str> = stdout.lines().collect();
    let libs = lines
        .iter()
        .position(|l| l.contains("as libraries, in the order to link them"))
        .expect("the libraries line");
    assert!(lines[libs].ends_with("(2 files)"), "{stdout}");
    assert_eq!(lines[libs + 1], "     1. libcaller_rs.a  (u-caller)");
    assert_eq!(lines[libs + 2], "     2. libcallee_rs.a  (u-callee)");
    assert!(!stdout.contains("another computer"), "{stdout}");
    assert!(!stdout.contains("not yet checked"), "{stdout}");

    let sample = root.join("src/two/caller.c");
    let sample_s = sample.to_str().unwrap();
    let c_run = run(&out.join("c/two"), &["-c", sample_s]);
    assert_eq!(c_run.0, 0);
    assert_eq!(run(&out.join("as-it-stands/two"), &["-c", sample_s]), c_run);

    // What a library's owner does with them: their own program (here the
    // project's main.c) linked against the libraries in the printed order,
    // in place of the pieces' C.
    let mine = tmp.path().join("mine");
    let status = Command::new("cc")
        .arg("-o")
        .arg(&mine)
        .arg(root.join("src/two/main.c"))
        .arg(out.join("as-it-stands/lib/libcaller_rs.a"))
        .arg(out.join("as-it-stands/lib/libcallee_rs.a"))
        .status()
        .expect("cc runs");
    assert!(status.success());
    assert_eq!(run(&mine, &["-c", sample_s]), c_run);
}
