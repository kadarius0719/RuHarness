//! `harness migrate` and `harness promote` for the piece holding `main`
//! (DECISIONS 2026-12-13): on the oracle's two-piece fixture with `u-main`,
//! both other pieces in Rust, through the `external` hand-off (the answers
//! are written by the test; no model is called). The request is posed with
//! `[PROGRAM]` and no test program; answered, the try is judged as the whole
//! program, green, promoted, and the program line says it builds with cargo
//! alone. A wrong first answer is repaired from its evidence. The
//! refusals come before anything is asked; `drop-try` and the chat's answer
//! flow work for this piece as for any.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::{two, TempDir};
use harness_llm::emission::{render_files, END_SENTINEL};
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// The oracle lines of `u-main` in the fixture's plan.
const MAIN_ORACLE: &str = "\n[unit.oracle]\nkind = \"program-differential\"\n\
rust_crate = \"u_main_rs\"\nreplaces = [\"src/two/main.c\"]\n";

/// The two-piece fixture under `root` with both other pieces accepted at
/// `others` (`verified` or `pending`), `u-main` pending with no
/// `[unit.oracle]` yet, and every unit's `source_hash` today's (the facts
/// recorded with today's file digests), so the harness's staleness rules
/// hold. `whole_program` false takes the whole-program check out.
fn lay_out(root: &Path, others: &str, whole_program: bool) {
    two::lay_out(root);
    two::write_piece_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(root, "u-caller", "caller_rs", two::CALLER_RS);
    let ledger = harness_core::ledger::Ledger::new(root);
    let mut facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
    for f in &mut facts.files {
        f.hash = harness_core::hash::file_hash(&root.join(&f.path)).unwrap();
    }
    facts.store(&ledger.facts_path()).unwrap();
    let source = |file: &str| {
        let closure = facts.include_closure(&[file.to_string()]);
        harness_core::hash::file_set_hash_on_disk(root, &closure).unwrap()
    };
    let plan = two::plan_with_main(others, others, "pending", None)
        .replace(MAIN_ORACLE, "")
        .replace(
            "files = [\"src/two/main.c\"]\n",
            &format!(
                "files = [\"src/two/main.c\"]\nsource_hash = \"{}\"\n",
                source("src/two/main.c")
            ),
        )
        .replace(
            "files = [\"src/two/caller.c\"]\n",
            &format!(
                "files = [\"src/two/caller.c\"]\nsource_hash = \"{}\"\n",
                source("src/two/caller.c")
            ),
        )
        .replace(
            "files = [\"src/two/callee.c\"]\n",
            &format!(
                "files = [\"src/two/callee.c\"]\nsource_hash = \"{}\"\n",
                source("src/two/callee.c")
            ),
        );
    assert!(!plan.contains("program-differential"), "{plan}");
    common::write(&ledger.plan_path(), &plan);
    if !whole_program {
        let toml = root.join("harness.toml");
        let text = std::fs::read_to_string(&toml).unwrap();
        common::write(
            &toml,
            &text.replace("\n[oracle.whole_program]\nargs = [\"-c\"]\n", ""),
        );
    }
}

/// The model's answer: the program's two files.
fn answer_text(ffi_rs: &str) -> String {
    format!(
        "{}{END_SENTINEL}\n",
        render_files(two::MAIN_LOGIC_RS, ffi_rs)
    )
}

/// The keys of the requests in `dir` with no response.
fn unanswered(dir: &Path) -> Vec<String> {
    let mut keys: Vec<String> = std::fs::read_dir(dir)
        .map(|it| {
            it.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let key = name.strip_suffix(".request.json")?.to_string();
                    (!dir.join(format!("{key}.response.json")).exists()).then_some(key)
                })
                .collect()
        })
        .unwrap_or_default();
    keys.sort();
    keys
}

/// File `text` as the answer to the request `key` in `dir`.
fn answer(dir: &Path, key: &str, text: &str) {
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    std::fs::write(
        dir.join(format!("{key}.response.json")),
        serde_json::to_string_pretty(&body).unwrap(),
    )
    .unwrap();
}

/// The request `key` in `dir`: its user text.
fn request_user(dir: &Path, key: &str) -> String {
    let text = std::fs::read_to_string(dir.join(format!("{key}.request.json"))).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["user"].as_str().unwrap().to_string()
}

/// `harness migrate u-main` through the hand-off, with `extra` flags.
fn migrate(target: &str, extra: &[&str]) -> Run {
    let mut args = vec![
        "migrate",
        "u-main",
        "--target",
        target,
        "--allow-unsandboxed",
        "--provider=external",
        "--model=fixture-model",
    ];
    args.extend_from_slice(extra);
    harness(&args)
}

/// The only attempt of `u-main`.
fn only_attempt(root: &Path) -> serde_json::Value {
    let dir = root.join("migration/units/u-main/attempts");
    let mut ids: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("attempt.json").is_file())
        .collect();
    assert_eq!(ids.len(), 1, "{ids:?}");
    let path = ids.pop().unwrap().join("attempt.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The hand-off end to end: posed with `[PROGRAM]`, migrate writes the
/// judge into the plan, the answer placed, the same command finishes
/// green; `harness promote` accepts it as the whole program; the program
/// line says it builds with cargo alone.
#[test]
fn the_program_start_moves_through_the_handoff_and_is_promoted() {
    let tmp = TempDir::new("cli-main-handoff");
    let root = tmp.path();
    lay_out(root, "verified", true);
    let target = root.to_str().unwrap();
    let traces = root.join("migration/units/u-main/traces");

    let r = migrate(target, &["--no-promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    // The judge was written into the plan, as the piece's own.
    let plan = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    assert!(
        plan.contains(
            "[unit.oracle]\nkind = \"program-differential\"\nrust_crate = \"u_main_rs\"\n\
             replaces = [\"src/two/main.c\"]\n"
        ),
        "{plan}"
    );
    let key = unanswered(&traces).pop().expect("the question");
    let user = request_user(&traces, &key);
    assert!(user.contains("\n[PROGRAM]\n"), "{user}");
    assert!(!user.contains("\n[ORACLE]\n"), "{user}");
    assert!(
        user.contains("use callee_rs as _;\nuse caller_rs as _;\n")
            || user.contains("use caller_rs as _;\nuse callee_rs as _;\n"),
        "{user}"
    );

    answer(&traces, &key, &answer_text(&two::main_ffi_rs()));
    let r = migrate(target, &["--no-promote"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("-> GREEN"), "{}", r.stdout);
    let record = only_attempt(root);
    assert_eq!(record["outcome"], "green");
    assert_eq!(record["driver"], "");
    let id = record["id"].as_str().unwrap().to_string();

    let r = harness(&[
        "promote",
        "u-main",
        &id,
        "--target",
        target,
        "--allow-unsandboxed",
    ]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "promote: u-main attempt {id} promoted and verified — status set to verified"
        )),
        "{}",
        r.stdout
    );
    let crate_dir = root.join("migration/units/u-main/u_main_rs");
    assert!(crate_dir.join("src/main.rs").is_file());
    assert!(crate_dir.join("src/ffi.rs").is_file());
    let record = only_attempt(root);
    assert_eq!(record["promoted"], true);

    let r = harness(&["state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let line = r
        .stdout
        .lines()
        .find(|l| l.contains("the program as it stands"))
        .unwrap_or_else(|| panic!("{}", r.stdout));
    assert!(line.ends_with("it builds with cargo alone"), "{line}");
    assert!(
        r.stdout.contains("status: u-main [verified]"),
        "{}",
        r.stdout
    );

    // A hand edit of the program's start: the crate copied as it is (the
    // harness's Cargo.toml and src/main.rs in it are not used), its
    // logic.rs changed without changing what it does — judged as the
    // program and recorded green.
    let edit = root.join("edit");
    common::copy_dir(&crate_dir, &edit);
    let logic = std::fs::read_to_string(edit.join("src/logic.rs")).unwrap();
    std::fs::write(edit.join("src/logic.rs"), format!("{logic}\n")).unwrap();
    let r = harness(&[
        "override",
        "u-main",
        edit.to_str().unwrap(),
        "--target",
        target,
        "--allow-unsandboxed",
    ]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(
            "override: the harness writes the program's Cargo.toml and src/main.rs itself"
        ),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("-> GREEN"), "{}", r.stdout);
}

/// A wrong first answer is red; the next request is a repair whose
/// evidence is the program's own checks; the repair is green and promoted
/// by `--promote`.
#[test]
fn a_wrong_program_start_is_repaired_from_its_evidence() {
    let tmp = TempDir::new("cli-main-repair");
    let root = tmp.path();
    lay_out(root, "verified", true);
    let target = root.to_str().unwrap();
    let traces = root.join("migration/units/u-main/traces");
    let r = migrate(target, &["--promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let key = unanswered(&traces).pop().expect("the question");
    answer(&traces, &key, &answer_text(&two::main_ffi_rs_wrong()));
    let r = migrate(target, &["--promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    let repair = unanswered(&traces).pop().expect("the repair");
    let user = request_user(&traces, &repair);
    let evidence = &user[user.find("\n[EVIDENCE]\n").expect("evidence")..];
    assert!(
        evidence.contains("check `real-inputs` failed:"),
        "{evidence}"
    );
    assert!(
        evidence.contains("check `whole-program:sample_text.txt` failed:"),
        "{evidence}"
    );
    answer(&traces, &repair, &answer_text(&two::main_ffi_rs()));
    let r = migrate(target, &["--promote"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let record = only_attempt(root);
    assert_eq!(record["outcome"], "green");
    assert_eq!(record["promoted"], true);
    let turns: Vec<&str> = record["turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["result"].as_str().unwrap())
        .collect();
    assert_eq!(turns, ["oracle", "green"]);
}

/// The chat's answer flow: posed with `--requester=chat`, answered with
/// `--answer FILE --answer-key KEY`, the same try finishes green.
#[test]
fn the_chats_answer_flow_works_for_the_program_start() {
    let tmp = TempDir::new("cli-main-answer");
    let root = tmp.path();
    lay_out(root, "verified", true);
    let target = root.to_str().unwrap();
    let chat = root.join("migration/units/u-main/traces/chat");
    let r = migrate(target, &["--no-promote", "--requester=chat"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let key = unanswered(&chat).pop().expect("the question");
    let file = root.join("answer.txt");
    std::fs::write(&file, answer_text(&two::main_ffi_rs())).unwrap();
    let a = format!("--answer={}", file.display());
    let k = format!("--answer-key={key}");
    let r = migrate(target, &["--no-promote", "--requester=chat", &a, &k]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let record = only_attempt(root);
    assert_eq!(record["outcome"], "green");
    assert_eq!(record["requester"], "chat");
}

/// A try of the program's start stopped at a hand-off nobody answers is set
/// aside by `drop-try`, and the piece no longer waits.
#[test]
fn a_waiting_program_start_try_is_set_aside() {
    let tmp = TempDir::new("cli-main-drop");
    let root = tmp.path();
    lay_out(root, "verified", true);
    let target = root.to_str().unwrap();
    let r = migrate(target, &["--no-promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let ledger = harness_core::ledger::Ledger::new(root);
    let waiting = harness_core::waiting::waiting_tries(&ledger, "u-main").unwrap();
    assert_eq!(waiting.len(), 1);
    let id = waiting[0].record.id.clone();
    let r = harness(&["drop-try", "u-main", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "drop-try: u-main — try {id} of its Rust set aside in \
             migration/units/u-main/dropped/{id}"
        )),
        "{}",
        r.stdout
    );
    assert!(harness_core::waiting::waiting_tries(&ledger, "u-main")
        .unwrap()
        .is_empty());
}

/// The refusals, each before anything is asked, in plain words with the
/// way out: the whole-program check off, other pieces still C, and
/// `gen-driver` on the piece holding `main`.
#[test]
fn the_program_starts_refusals_come_before_any_question() {
    let tmp = TempDir::new("cli-main-refusals");
    let root = tmp.path();

    lay_out(root, "verified", false);
    let target = root.to_str().unwrap();
    let r = migrate(target, &[]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "error: u-main cannot move yet: it is judged as the whole program, and the \
             whole-program check is not configured for this target (add \
             [oracle.whole_program] args = [...] to harness.toml)"
        ),
        "{}",
        r.stderr
    );

    lay_out(root, "pending", true);
    let r = migrate(target, &[]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr
            .contains("error: u-main moves last: these pieces are still C: u-callee, u-caller"),
        "{}",
        r.stderr
    );

    lay_out(root, "verified", true);
    let r = harness(&[
        "gen-driver",
        "u-main",
        "--target",
        target,
        "--allow-unsandboxed",
        "--provider=external",
        "--model=fixture-model",
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "error: u-main has no test program: it is judged as the whole program — migrate it"
        ),
        "{}",
        r.stderr
    );
    // Nothing was asked, nothing written into the plan.
    let dir = root.join("migration/units/u-main");
    for sub in ["traces", "driver-traces", "attempts", "driver-attempts"] {
        assert!(!dir.join(sub).exists(), "u-main/{sub}");
    }
    let plan = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    assert!(!plan.contains("program-differential"), "{plan}");
}
