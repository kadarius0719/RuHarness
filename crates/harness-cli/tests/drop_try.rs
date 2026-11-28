//! `harness drop-try` (docs/SCHEMAS.md "Tries set aside"; the eighth wall,
//! 2026-11-11): a try stopped at a hand-off nobody answers is set aside —
//! its record and its unanswered request move under `units/<id>/dropped/`,
//! nothing is deleted — and the piece no longer waits. Then what a fresh
//! `migrate` of the same piece does: the same question replays its answered
//! turns for free and is posed again; a changed question is a new try. On a
//! temp copy of the vendored zopfli target, through the `external` hand-off
//! (no model is called).

use std::path::{Path, PathBuf};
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
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn zopfli(tag: &str) -> PathBuf {
    let t = std::env::temp_dir().join(format!("harness-drop-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &t,
    );
    t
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

fn waiting(t: &Path, unit: &str) -> Vec<harness_core::waiting::WaitingTry> {
    harness_core::waiting::waiting_tries(&harness_core::ledger::Ledger::new(t), unit).unwrap()
}

const UNIT: &str = "u001-katajainen";

fn migrate(target: &str, model: &str) -> Run {
    harness(&[
        "migrate",
        UNIT,
        "--target",
        target,
        "--allow-unsandboxed",
        "--provider=external",
        &format!("--model={model}"),
    ])
}

/// A waiting try at the Rust, dropped: the record and the unanswered
/// request are found under the set-aside folder, the piece no longer waits,
/// and a fresh migrate poses the same question again as the same try.
#[test]
fn a_waiting_rust_try_is_set_aside_and_asked_again() {
    let t = zopfli("rust");
    let target = t.to_str().unwrap();
    let unit_dir = t.join("migration/units").join(UNIT);
    let traces = unit_dir.join("traces");
    let r = migrate(target, "drop-model");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    let w = waiting(&t, UNIT);
    assert_eq!(w.len(), 1);
    let id = w[0].record.id.clone();
    let key = unanswered(&traces).pop().expect("the question");
    assert_eq!(w[0].request.as_deref(), Some(key.as_str()));

    let r = harness(&["drop-try", UNIT, "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(
        r.stdout.trim(),
        format!(
            "drop-try: {UNIT} — try {id} of its Rust set aside in \
             migration/units/{UNIT}/dropped/{id} (no turn yet, its unanswered question with it); \
             the piece is no longer waiting"
        )
    );
    let set_aside = unit_dir.join("dropped").join(&id);
    assert!(set_aside.join("attempt.json").is_file());
    assert!(set_aside
        .join("unanswered")
        .join(format!("{key}.request.json"))
        .is_file());
    assert!(!unit_dir.join("attempts").join(&id).exists());
    assert!(unanswered(&traces).is_empty());
    assert!(waiting(&t, UNIT).is_empty());
    // The piece's earlier tries are untouched; status reads the ledger.
    assert!(unit_dir.join("attempts").is_dir());
    let r = harness(&["state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);

    // Nothing waits any more: refused, in one sentence.
    let r = harness(&["drop-try", UNIT, "--target", target]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "drop-try: {UNIT} has no try waiting — nothing to drop"
        )),
        "{}",
        r.stderr
    );
    // An unknown piece: the usual refusal.
    let r = harness(&["drop-try", "u-nope", "--target", target]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("unknown unit `u-nope`"), "{}", r.stderr);

    // A fresh migrate with the same question: the same try, the same
    // question posed again.
    let r = migrate(target, "drop-model");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(unanswered(&traces), vec![key.clone()]);
    let w = waiting(&t, UNIT);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].record.id, id);
    // A second drop of the same try gets its own folder.
    let r = harness(&["drop-try", UNIT, "--target", target, "--attempt", &id]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(unit_dir
        .join("dropped")
        .join(format!("{id}-2"))
        .join("attempt.json")
        .is_file());
    assert!(set_aside.join("attempt.json").is_file());
    let _ = std::fs::remove_dir_all(&t);
}

/// A try dropped after a turn was answered: a fresh migrate of the same
/// question replays the answered turn from the traces (no model call) and
/// poses the same next question; a changed question is a new try.
#[test]
fn a_fresh_migrate_replays_the_answered_turns() {
    let t = zopfli("replay");
    let target = t.to_str().unwrap();
    let unit_dir = t.join("migration/units").join(UNIT);
    let traces = unit_dir.join("traces");
    let r = migrate(target, "drop-model");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let first = unanswered(&traces).pop().expect("the first question");
    // An answer with no code in it: a format turn, and a repair question.
    answer(&traces, &first, "I cannot do this one.");
    let r = migrate(target, "drop-model");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let repair = unanswered(&traces).pop().expect("the repair question");
    assert_ne!(repair, first);
    let w = waiting(&t, UNIT);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].request.as_deref(), Some(repair.as_str()));
    let turns = w[0].record.turns.clone();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].result, "format");

    let r = harness(&["drop-try", UNIT, "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("(1 turn, its unanswered question with it)"),
        "{}",
        r.stdout
    );
    // The answered pair stays: it is the record/replay store.
    assert!(traces.join(format!("{first}.request.json")).is_file());
    assert!(traces.join(format!("{first}.response.json")).is_file());
    assert!(unanswered(&traces).is_empty());

    let r = migrate(target, "drop-model");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let w = waiting(&t, UNIT);
    assert_eq!(w.len(), 1);
    assert_eq!(
        w[0].record.turns, turns,
        "the answered turn, replayed as it was"
    );
    assert_eq!(unanswered(&traces), vec![repair.clone()]);
    assert_eq!(w[0].request.as_deref(), Some(repair.as_str()));

    // A changed question (another model is named in it): a new try with a
    // question of its own.
    let before = w[0].record.id.clone();
    let r = migrate(target, "drop-other-model");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let w = waiting(&t, UNIT);
    assert_eq!(w.len(), 2);
    let other = w.iter().find(|x| x.record.id != before).unwrap();
    let key = other.request.clone().expect("its question");
    assert!(key != first && key != repair);
    let _ = std::fs::remove_dir_all(&t);
}

/// A waiting test-program try is dropped the same way; the emptied
/// `driver-attempts/` folder goes with it, so the piece reads as before.
#[test]
fn a_waiting_test_program_try_is_set_aside() {
    let t = zopfli("driver");
    let target = t.to_str().unwrap();
    let unit_dir = t.join("migration/units/u-hash");
    let r = harness(&[
        "gen-driver",
        "u-hash",
        "--target",
        target,
        "--allow-unsandboxed",
        "--provider=external",
        "--model=drop-model",
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let w = waiting(&t, "u-hash");
    assert_eq!(w.len(), 1);
    assert!(w[0].is_driver());
    let id = w[0].record.id.clone();
    let key = w[0].request.clone().expect("the question");
    let r = harness(&["drop-try", "u-hash", "--target", target, "--attempt", &id]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "drop-try: u-hash — try {id} of its test program set aside in \
             migration/units/u-hash/dropped/{id}"
        )),
        "{}",
        r.stdout
    );
    let set_aside = unit_dir.join("dropped").join(&id);
    assert!(set_aside.join("attempt.json").is_file());
    assert!(set_aside
        .join("unanswered")
        .join(format!("{key}.request.json"))
        .is_file());
    assert!(!unit_dir.join("driver-attempts").exists());
    assert!(unanswered(&unit_dir.join("driver-traces")).is_empty());
    assert!(waiting(&t, "u-hash").is_empty());
    // A try that is not waiting is not dropped.
    let r = harness(&["drop-try", "u-hash", "--target", target, "--attempt", &id]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains(&format!(
            "drop-try: u-hash has no try {id} waiting — nothing to drop"
        )),
        "{}",
        r.stderr
    );
    let _ = std::fs::remove_dir_all(&t);
}
