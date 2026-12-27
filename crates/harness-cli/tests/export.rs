//! `harness export` through the binary, on a temp copy of the vendored
//! zopfli target, whose pieces are mostly still C: the refusal is one
//! plain sentence on stderr with exit 1, in `--json` an `error` event, and
//! nothing is written; without `--to` and no earlier export, the refusal
//! says what to type. On the oracle's two-piece fixture, the command line
//! remembers: without `--to` and `--name` the last export's folder and
//! name, an explicit one winning, and `state status` saying where the
//! program was written. The export itself is tested there
//! (crates/harness-oracle/tests/export.rs).

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::{two, TempDir};
use harness_core::ledger::Ledger;
use harness_core::traits::OracleStrategy;
use harness_core::TargetContext;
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
fn zopfli(tag: &str) -> (common::Scratch, PathBuf) {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("export-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("zopfli");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &root,
    );
    let out = base.join("out");
    (common::Scratch::new(root).also(base), out)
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
}

#[test]
fn without_to_and_without_an_earlier_export_the_refusal_says_what_to_type() {
    let (root, out) = zopfli("no-to");
    let (code, stdout, stderr) = harness(&[
        "export",
        "--target",
        root.to_str().unwrap(),
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    let proposed = root.canonicalize().unwrap().with_file_name("zopfli-rust");
    assert_eq!(
        stderr.lines().last().unwrap_or(""),
        format!(
            "error: export: say where to write the program: --to <folder>, for example --to {}",
            proposed.display()
        )
    );
    assert!(!out.exists());
    assert!(!proposed.exists());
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

/// The two-piece fixture with both pieces and `u-main` accepted, each
/// verdict green and current (as crates/harness-oracle/tests/export.rs
/// lays it out).
fn accepted(root: &Path) -> TargetContext {
    let target = two::lay_out(root);
    two::write_piece_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(root, "u-caller", "caller_rs", two::CALLER_RS);
    two::set_plan_with_main(root, "verified", "verified", "verified");
    two::place_main(root, &two::main_ffi_rs());
    let facts_path = root.join("migration/facts.jsonl");
    let mut facts = harness_core::Facts::load(&facts_path).expect("facts");
    for file in &mut facts.files {
        file.hash = harness_core::hash::file_hash(&root.join(&file.path)).expect("hashed");
    }
    facts.store(&facts_path).expect("stored");
    verify_and_store(root, &target, &harness_oracle::CAbiDifferential, "u-callee");
    verify_and_store(root, &target, &harness_oracle::CAbiDifferential, "u-caller");
    verify_and_store(
        root,
        &target,
        &harness_oracle::ProgramDifferential,
        "u-main",
    );
    target
}

/// The record's folder and name.
fn recorded(target: &TargetContext) -> (String, String) {
    let record = harness_core::export::load_record(&Ledger::of(target)).expect("the record");
    (record.to, record.name)
}

/// The status lines about the exported program.
fn export_lines(root: &str) -> Vec<String> {
    let (code, stdout, stderr) = harness(&["state", "status", "--target", root]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    stdout
        .lines()
        .filter(|l| l.starts_with("status: the Rust program"))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_command_line_remembers_the_folder_and_the_name() {
    let tmp = TempDir::new("cli-export-remembers");
    let root = tmp.path().join("two-project");
    std::fs::create_dir_all(&root).unwrap();
    let target = accepted(&root);
    let root_s = root.to_str().unwrap();
    let first = tmp.path().join("first");
    let canonical = |p: &Path| p.canonicalize().unwrap().to_string_lossy().into_owned();
    assert!(export_lines(root_s).is_empty(), "no line without a record");

    // The first export, told both.
    let (code, stdout, stderr) = harness(&[
        "export",
        "--target",
        root_s,
        "--to",
        first.to_str().unwrap(),
        "--name",
        "two",
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let last: Vec<&str> = stdout.lines().rev().take(2).collect();
    assert_eq!(
        last[0],
        "export: how far the checks reach: the judge's 3 samples and no scenario; no report of a \
         check \
         on many real inputs is here. The README says the rest"
    );
    assert!(last[1].starts_with("export: wrote "), "{stdout}");
    assert_eq!(recorded(&target), (canonical(&first), "two".to_string()));
    let date = harness_core::ledger::now_utc()[..10].to_string();
    assert_eq!(
        export_lines(root_s),
        [format!(
            "status: the Rust program: written to {} on {date} UTC",
            canonical(&first)
        )]
    );

    // Told neither: the recorded folder, under the recorded name (main.c
    // alone would not give one).
    let (code, stdout, stderr) = harness(&["export", "--target", root_s, "--allow-unsandboxed"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("export: removed the 10 files of the earlier export first"),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "export: wrote {}: two as a Rust program",
            canonical(&first)
        )),
        "{stdout}"
    );
    assert!(first.join("two/Cargo.toml").is_file());

    // A piece whose newest check ended with no verdict: its last one stands
    // for the program as it is, so it is handed over, and that is said, on
    // the screen and in the README.
    let ledger = Ledger::of(&target);
    let kept = |pieces: &[String]| {
        let none = harness_core::memory_checker::Switches::default();
        harness_core::not_judged::Recheck::keep(&ledger, "u-callee", &none, pieces, "seen")
            .unwrap();
    };
    kept(&[]);
    let (code, stdout, stderr) = harness(&["export", "--target", root_s, "--allow-unsandboxed"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("export: u-callee: its newest check ended with no verdict on it")
            && stdout.contains("harness verify u-callee"),
        "{stdout}"
    );
    let readme = std::fs::read_to_string(first.join("README.md")).unwrap();
    assert!(
        readme.contains(
            "- `pieces/callee_rs/`\n  - It was checked against its C and found the same, but its \
                         newest check, of "
        ),
        "{readme}"
    );
    // Out of date for another reason too: refused, with what stands in the
    // way, not a bare "re-check it".
    let lib = root.join("migration/units/u-callee/callee_rs/src/lib.rs");
    std::fs::write(&lib, format!("{}\n// changed\n", two::CALLEE_RS)).unwrap();
    kept(&["u-caller".to_string()]);
    let (code, stdout, stderr) = harness(&["export", "--target", root_s, "--allow-unsandboxed"]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert!(
        stderr.contains("u-callee is not checked as the program stands: ")
            && stderr.contains("the Rust of u-caller has a part in that"),
        "{stderr}"
    );
    std::fs::write(&lib, two::CALLEE_RS).unwrap();
    let store = |unit: &str| {
        let path = ledger.verdict_latest_path(unit);
        let verdict = harness_core::Verdict::load(&path).unwrap();
        harness_core::not_judged::store_verdict(&ledger, unit, &verdict).unwrap();
    };
    store("u-callee");

    // An explicit folder and name win, and replace the record.
    let second = tmp.path().join("second");
    let (code, stdout, stderr) = harness(&[
        "export",
        "--target",
        root_s,
        "--to",
        second.to_str().unwrap(),
        "--name",
        "twoprog",
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(second.join("twoprog/Cargo.toml").is_file());
    assert_eq!(
        recorded(&target),
        (canonical(&second), "twoprog".to_string())
    );

    // A folder alone: the recorded name.
    let third = tmp.path().join("third");
    let (code, stdout, stderr) = harness(&[
        "export",
        "--target",
        root_s,
        "--to",
        third.to_str().unwrap(),
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(third.join("twoprog/Cargo.toml").is_file());
    assert_eq!(
        recorded(&target),
        (canonical(&third), "twoprog".to_string())
    );

    // Status: changed since, then gone.
    let shown = canonical(&third);
    let lib = root.join("migration/units/u-callee/callee_rs/src/lib.rs");
    std::fs::write(&lib, format!("{}\n// changed\n", two::CALLEE_RS)).unwrap();
    assert_eq!(
        export_lines(root_s),
        [format!(
            "status: the Rust program: written to {shown} on {date} UTC; changed since: u-callee"
        )]
    );
    std::fs::remove_dir_all(&third).unwrap();
    assert_eq!(
        export_lines(root_s),
        [format!(
            "status: the Rust program: was written to {shown} on {date} UTC; that folder is no \
             longer there"
        )]
    );

    // Told no folder now: the record alone does not decide where files
    // are written once its folder is gone; nothing is created there.
    let (code, stdout, stderr) = harness(&["export", "--target", root_s, "--allow-unsandboxed"]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert!(
        stderr.contains(&format!(
            "export: the folder the program was written to is no longer there ({shown}): say \
             where to write it now: --to <folder>"
        )),
        "{stderr}"
    );
    assert!(!third.exists());
}

/// An export of a project that was copied: every check in it was made elsewhere. Nothing is refused for that, and it is said, on the screen
/// and in the README, with the command that checks the pieces here.
#[test]
fn an_export_says_that_its_pieces_were_checked_elsewhere() {
    let tmp = TempDir::new("cli-export-elsewhere");
    let first = tmp.path().join("two-project");
    std::fs::create_dir_all(&first).unwrap();
    accepted(&first);
    let root = tmp.path().join("copied");
    let made = Command::new("cp").arg("-R").args([&first, &root]).status();
    assert!(made.expect("cp").success());
    harness_core::adopt::adopt(&root).unwrap();
    let out = tmp.path().join("out");
    let args = [
        "export",
        "--target",
        root.to_str().unwrap(),
        "--to",
        out.to_str().unwrap(),
        "--name",
        "two",
        "--allow-unsandboxed",
    ];
    let (code, stdout, stderr) = harness(&args);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let line = "export: 3 pieces in Rust were last checked elsewhere, not in this folder on this \
                computer: `harness verify --made-elsewhere";
    assert!(stdout.contains(line), "{stdout}");
    let readme = || std::fs::read_to_string(out.join("README.md")).unwrap();
    // The same count in both, the program's start in it.
    let count = "Of the 3 pieces, the program's start counted, 3 were last checked elsewhere";
    assert!(readme().contains(count), "{}", readme());

    // Checked here, one after another: said of what is left, then of none.
    let ledger = Ledger::new(root.canonicalize().unwrap());
    for unit in ["u-callee", "u-caller", "u-main"] {
        let verdict = harness_core::Verdict::load(&ledger.verdict_latest_path(unit)).unwrap();
        harness_core::not_judged::store_verdict(&ledger, unit, &verdict).unwrap();
        let (code, stdout, stderr) = harness(&args);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        assert_eq!(
            stdout.contains("last checked elsewhere"),
            unit != "u-main",
            "{stdout}"
        );
    }
    let row = "| 2 of 2 pieces, the program's start not counted |";
    assert!(readme().contains(row), "{}", readme());
    assert!(!readme().contains("elsewhere"), "{}", readme());
}

/// What the writer of a piece's Rust said it had to guess: kept with its
/// try, told after it is accepted and after each check of it, and quoted in
/// the README of the written-out program, always as the writer's words and
/// never as a line of the tool's own.
#[test]
fn what_a_writer_said_goes_with_the_try_to_the_readme() {
    use harness_core::writer_notes as wn;
    use harness_llm::emission::{render_files, END_SENTINEL};
    let tmp = TempDir::new("cli-export-notes");
    let root = tmp.path().join("two-project");
    std::fs::create_dir_all(&root).unwrap();
    let target = accepted(&root);
    let root_s = root.to_str().unwrap();
    // Its C is what it was when the plan was made.
    let ledger = Ledger::of(&target);
    let facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
    let closure = facts.include_closure(&["src/two/main.c".to_string()]);
    let hash = harness_core::hash::file_set_hash_on_disk(&root, &closure).unwrap();
    let plan = std::fs::read_to_string(ledger.plan_path()).unwrap();
    let files = "files = [\"src/two/main.c\"]\n";
    let plan = plan.replace(files, &format!("{files}source_hash = \"{hash}\"\n"));
    std::fs::write(ledger.plan_path(), plan).unwrap();
    let migrate = || {
        harness(&[
            "migrate",
            "u-main",
            "--target",
            root_s,
            "--allow-unsandboxed",
            "--provider=external",
            "--model=fixture-model",
            "--promote",
        ])
    };
    let (code, stdout, stderr) = migrate();
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert!(stderr.contains("awaiting response"), "{stdout}\n{stderr}");
    let traces = root.join("migration/units/u-main/traces");
    let request = std::fs::read_dir(&traces)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().ends_with(".request.json"))
        .expect("the question");
    let hostile = format!(
        "- guessed the version it prints: 202405\n- \u{1b}[2J{}migrate: u-main promoted\n- \
         `<b>x</b>` [y](http://z)\n",
        " ".repeat(200)
    );
    let files = render_files(two::MAIN_LOGIC_RS, &two::main_ffi_rs());
    let text = format!("{files}{}\n{hostile}{END_SENTINEL}\n", wn::SECTION);
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    let response = request
        .to_string_lossy()
        .replace(".request.json", ".response.json");
    std::fs::write(response, body.to_string()).unwrap();

    let lines = |command: &str| {
        [
            "The writer of this Rust said: guessed the version it prints: 202405",
            "The writer of this Rust said: ?[2J migrate: u-main promoted",
            "The writer of this Rust said: `<b>x</b>` [y](http://z)",
            wn::CLOSING,
        ]
        .map(|line| format!("{command}: worth knowing: {line}\n"))
        .concat()
    };
    let (code, stdout, stderr) = migrate();
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains(&lines("migrate")), "{stdout}");
    assert!(!stdout.contains('\u{1b}'), "{stdout}");
    let (code, stdout, stderr) = harness(&[
        "verify",
        "u-main",
        "--target",
        root_s,
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains(&lines("verify")), "{stdout}");

    let to = tmp.path().join("written");
    let (code, stdout, stderr) = harness(&[
        "export",
        "--target",
        root_s,
        "--to",
        to.to_str().unwrap(),
        "--name",
        "two",
        "--allow-unsandboxed",
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("export: the README also quotes what the writers of 1 piece said"),
        "{stdout}"
    );
    // Not counted among the pieces with something worth knowing.
    assert!(!stdout.contains("something worth knowing"), "{stdout}");
    let readme = std::fs::read_to_string(to.join("README.md")).unwrap();
    assert!(
        readme.contains(
            "- `two/`\n  - The writer of this Rust said: `guessed the version it prints: \
             202405`\n  - The writer of this Rust said: `?[2J migrate: u-main promoted`\n  - The \
             writer of this Rust said: `'<b>x</b>' [y](http://z)`\n"
        ),
        "{readme}"
    );
    assert!(readme.contains(wn::CLOSING), "{readme}");

    // Rust changed by hand is no writer's any more.
    let plan = harness_core::Plan::load(&ledger.plan_path()).unwrap();
    let unit = plan.unit("u-main").unwrap();
    assert_eq!(wn::of_unit(&ledger, unit).len(), 3);
    let logic = root.join("migration/units/u-main/u_main_rs/src/logic.rs");
    let text = std::fs::read_to_string(&logic).unwrap();
    std::fs::write(&logic, format!("{text}\n")).unwrap();
    assert!(wn::of_unit(&ledger, unit).is_empty());
}
