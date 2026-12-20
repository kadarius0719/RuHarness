//! `harness run`: the whole plan from one command, on `harness demo`'s
//! small four-piece program (`mix`, `fold` which calls it, `twist`, and
//! `main`; `src/demo_program.rs`), through the `external` hand-off: the
//! test writes each answer the demo has beside its request, as a person or
//! a script would; no model is called.
//!
//! What it shows: the order (the piece holding `main` last), each `run:`
//! line, the exit status; a run that waits for an answer stops and the same
//! command goes on after it; `--list` runs nothing; a piece the judge says
//! no to is not moved while the next one still moves, and `main` is then
//! left for later; three pieces in a row not moved stop the run; and the
//! reasons a run gives for the pieces it leaves out.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

#[path = "../src/demo_program.rs"]
#[allow(dead_code)]
mod demo_program;

use common::TempDir;
use std::path::Path;
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn harness_in(dir: &Path, args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// `harness run` in `root`, answered by `external` as `fixture-model`.
fn run(root: &Path, extra: &[&str]) -> Run {
    let mut args = vec!["run", "--provider", "external", "--model", "fixture-model"];
    args.extend_from_slice(extra);
    harness_in(root, &args)
}

/// The four-piece program at `root`, adopted, scanned and planned.
fn lay_out(root: &Path) {
    for (rel, text) in demo_program::FILES {
        common::write(&root.join(rel), text);
    }
    let scan = harness_in(root, &["--adopt", "scan", "--target", "."]);
    assert_eq!(scan.code, 0, "{}{}", scan.stdout, scan.stderr);
    let plan = harness_in(root, &["plan", "--target", "."]);
    assert_eq!(plan.code, 0, "{}{}", plan.stdout, plan.stderr);
    assert!(
        plan.stdout
            .contains("plan: execution order: u-mix -> u-fold -> u-twist -> u-main"),
        "{}",
        plan.stdout
    );
}

/// How the test answers each piece's Rust.
#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Right,
    /// `mix` translated wrongly, every time.
    WrongMix,
    /// Every piece but `main` answered "cannot translate it".
    Blocked,
    /// `mix`'s test program answered "no test program can check it".
    NoTestProgram,
}

/// The keys of the requests in `dir` with no response yet.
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

fn respond(dir: &Path, key: &str, text: &str) {
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    common::write(&dir.join(format!("{key}.response.json")), &body.to_string());
}

/// Answer every request waiting in `root`; how many.
fn answer_all(root: &Path, how: Answer) -> usize {
    let units = root.join("migration/units");
    let mut n = 0;
    for unit in demo_program::PIECES {
        let dir = units.join(unit).join("driver-traces");
        for key in unanswered(&dir) {
            if how == Answer::NoTestProgram && unit == "u-mix" {
                respond(&dir, &key, "<blocked>its output is the clock's</blocked>\n");
            } else {
                let driver = demo_program::driver(unit).expect("a test program for the piece");
                respond(&dir, &key, &demo_program::driver_reply(driver));
            }
            n += 1;
        }
        let dir = units.join(unit).join("traces");
        for key in unanswered(&dir) {
            let text = if how == Answer::Blocked && unit != "u-main" {
                "<blocked>it reads the clock, which a test cannot pin</blocked>\n".to_string()
            } else {
                let wrong = how == Answer::WrongMix && unit == demo_program::WRONG_FIRST;
                demo_program::rust_reply(demo_program::rust(unit, wrong).expect("its Rust"))
            };
            respond(&dir, &key, &text);
            n += 1;
        }
    }
    n
}

/// Whether `r` stopped to wait for an answer.
fn waits(r: &Run) -> bool {
    r.code == 1 && r.stdout.contains(": waits for an answer — ")
}

/// Run, answer and run again until the run ends without waiting; every
/// run's result, the last one last.
fn drive(root: &Path, how: Answer) -> Vec<Run> {
    let mut runs = Vec::new();
    for _ in 0..30 {
        let r = run(root, &[]);
        let again = waits(&r);
        runs.push(r);
        if !again {
            return runs;
        }
        assert!(
            answer_all(root, how) > 0,
            "a run waited, but nothing to answer"
        );
    }
    panic!("the run never ended");
}

/// The `run:` lines of `stdout`, with each duration written `…`.
fn run_lines(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter(|l| l.starts_with("run:"))
        .map(|l| {
            let mut l = l.to_string();
            if let Some(at) = l.find("done in ") {
                let from = at + "done in ".len();
                let to = from + l[from..].find(':').unwrap();
                l.replace_range(from..to, "…");
            }
            if l.ends_with(" s)") {
                let from = l.rfind(" (").unwrap() + 2;
                l.replace_range(from..l.len() - 1, "…");
            }
            l
        })
        .collect()
}

/// Copy the requests and answers recorded in `from` into `to`, an
/// identical project: its run asks the same questions, answered already.
fn copy_answers(from: &Path, to: &Path) {
    for unit in demo_program::PIECES {
        for dir in ["traces", "driver-traces"] {
            let src = from.join("migration/units").join(unit).join(dir);
            let Ok(entries) = std::fs::read_dir(&src) else {
                continue;
            };
            let dst = to.join("migration/units").join(unit).join(dir);
            std::fs::create_dir_all(&dst).unwrap();
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().ends_with(".json") {
                    std::fs::copy(e.path(), dst.join(e.file_name())).unwrap();
                }
            }
        }
    }
}

/// A run stops at each question and the same command goes on once it is
/// answered, to the end; an identical project with every answer already
/// written then moves all four pieces in one run, `main` last.
#[test]
fn a_run_waits_for_each_answer_goes_on_and_moves_every_piece() {
    let first = TempDir::new("run-waits");
    let root = first.path();
    lay_out(root);

    // --list: what it would do, nothing run.
    let list = run(root, &["--list"]);
    assert_eq!(list.code, 0, "{}{}", list.stdout, list.stderr);
    assert_eq!(
        run_lines(&list.stdout),
        [
            "run: would move 4 pieces, one after another, with external, model fixture-model:",
            "run:   1. u-mix — its test program, then its Rust",
            "run:   2. u-fold — its test program, then its Rust",
            "run:   3. u-twist — its test program, then its Rust",
            "run:   4. u-main — its Rust, judged as the whole program",
            "run: nothing was run (--list)",
        ]
    );
    assert!(
        !root.join("migration/units/u-mix/driver-traces").exists(),
        "--list asked something"
    );

    // The first run stops at the first question, with the step's own
    // lines and the command to run again.
    let runs = drive(root, Answer::Right);
    let stop = &runs[0];
    assert!(waits(stop), "{}{}", stop.stdout, stop.stderr);
    assert!(
        stop.stderr.contains("gen-driver: external provider mode"),
        "{}",
        stop.stderr
    );
    assert_eq!(
        run_lines(&stop.stdout),
        [
            "run: 4 pieces to move, one after another, with external, model fixture-model",
            "run: Ctrl-C stops it; run the same command again to go on from there",
            "run: piece 1 of 4, u-mix: its test program",
            "run: piece 1 of 4, u-mix: waits for an answer — write it as the lines above say, \
             then run the same command again: harness run --provider external --model \
             fixture-model",
        ]
    );
    assert!(
        stop.stderr.contains("awaiting response: "),
        "{}",
        stop.stderr
    );
    // Each later run goes on from where the last one stopped: the piece
    // that waited is the first it takes.
    let second = &runs[1];
    assert!(
        second
            .stdout
            .contains("run: piece 1 of 4, u-mix: its test program"),
        "{}",
        second.stdout
    );
    let last = runs.last().unwrap();
    assert_eq!(last.code, 0, "{}{}", last.stdout, last.stderr);
    assert!(
        last.stdout
            .contains("run: piece 1 of 1, u-main: in Rust and accepted ("),
        "{}",
        last.stdout
    );

    // Every answer already written: one run, every piece, in order.
    let second = TempDir::new("run-whole");
    let again = second.path();
    lay_out(again);
    copy_answers(root, again);
    let whole = run(again, &[]);
    assert_eq!(whole.code, 0, "{}{}", whole.stdout, whole.stderr);
    assert_eq!(
        run_lines(&whole.stdout),
        [
            "run: 4 pieces to move, one after another, with external, model fixture-model",
            "run: Ctrl-C stops it; run the same command again to go on from there",
            "run: piece 1 of 4, u-mix: its test program",
            "run: piece 1 of 4, u-mix: its Rust",
            "run: piece 1 of 4, u-mix: in Rust and accepted (…)",
            "run: piece 2 of 4, u-fold: its test program",
            "run: piece 2 of 4, u-fold: its Rust",
            "run: piece 2 of 4, u-fold: in Rust and accepted (…)",
            "run: piece 3 of 4, u-twist: its test program",
            "run: piece 3 of 4, u-twist: its Rust",
            "run: piece 3 of 4, u-twist: in Rust and accepted (…)",
            "run: piece 4 of 4, u-main: its Rust",
            "run: piece 4 of 4, u-main: in Rust and accepted (…)",
            "run: done in …: 4 pieces moved",
            "run: every piece is in Rust — now the check on many real inputs",
            "run: every check agrees — next, write the program: `harness export --to <folder>`",
        ]
    );
    assert!(
        whole
            .stdout
            .contains("inputs check: wrote migration/inputs-check.json"),
        "{}",
        whole.stdout
    );
    // Nothing left to move: --list says so.
    let after = run(again, &["--list"]);
    assert_eq!(
        run_lines(&after.stdout),
        [
            "run: nothing to move now",
            "run: every piece is in Rust and accepted",
            "run: nothing was run (--list)",
        ]
    );
    // With a folder, the same command goes on: the check agrees already,
    // and the program is written there.
    let out = TempDir::new("run-export");
    let folder = out.path().join("demo-rs");
    let written = run(again, &["--to", folder.to_str().unwrap(), "--name", "demo"]);
    assert_eq!(written.code, 0, "{}{}", written.stdout, written.stderr);
    assert_eq!(
        run_lines(&written.stdout),
        [
            "run: every piece is in Rust and accepted — nothing to move",
            "run: every piece is in Rust, and the check on many real inputs agrees already",
            "run: every check agrees — now the program is written",
        ]
    );
    assert!(
        written.stdout.contains("export: wrote "),
        "{}",
        written.stdout
    );
    assert!(folder.join(".ruharness-export").is_file());
}

/// The judge says no to `mix` (its Rust is wrong every time): it is not
/// moved, `fold` and `twist` still move, `main` is left for later because
/// `mix` is still C, and the run ends with status 10 and what `mix` needs.
/// A run after it leaves `mix` out, with the command to try it again.
#[test]
fn a_piece_the_judge_says_no_to_is_not_moved_and_the_run_goes_on() {
    // First every question asked and answered, run after run…
    let first = TempDir::new("run-no-answers");
    lay_out(first.path());
    // (Its last run moves `twist` alone, `mix` left out from the start: 0.)
    let runs = drive(first.path(), Answer::WrongMix);
    // A run that stops for the question written after the judge said no
    // says so first, with the failed check (2026-12-19).
    let refused: Vec<String> = runs
        .iter()
        .flat_map(|r| run_lines(&r.stdout))
        .filter(|l| l.contains("the judge said no to the last answer"))
        .collect();
    assert!(!refused.is_empty(), "{:#?}", runs.last().map(|r| &r.stdout));
    for line in &refused {
        assert!(
            line.starts_with(
                "run: piece 1 of 4, u-mix: the judge said no to the last answer (check `"
            ) && line.ends_with("); a new question was written"),
            "{line}"
        );
    }
    // …then the same program with every answer written: one run.
    let dir = TempDir::new("run-no");
    let root = dir.path();
    lay_out(root);
    copy_answers(first.path(), root);
    let r = run(root, &[]);
    assert_eq!(r.code, 10, "{}{}", r.stdout, r.stderr);
    assert_eq!(
        run_lines(&r.stdout),
        [
            "run: 4 pieces to move, one after another, with external, model fixture-model",
            "run: Ctrl-C stops it; run the same command again to go on from there",
            "run: piece 1 of 4, u-mix: its test program",
            "run: piece 1 of 4, u-mix: its Rust",
            "run: piece 1 of 4, u-mix: not moved — the judge said no: its Rust does not behave \
             like the C (…)",
            "run: piece 2 of 4, u-fold: its test program",
            "run: piece 2 of 4, u-fold: its Rust",
            "run: piece 2 of 4, u-fold: in Rust and accepted (…)",
            "run: piece 3 of 4, u-twist: its test program",
            "run: piece 3 of 4, u-twist: its Rust",
            "run: piece 3 of 4, u-twist: in Rust and accepted (…)",
            "run: piece 4 of 4, u-main: left for later — it holds the program's start and moves \
             last, but u-mix is still C",
            "run: done in …: 2 of 4 pieces moved; not moved: u-mix",
            "run: u-mix: the judge said no at its last check; to try again: harness migrate \
             u-mix --retry",
        ]
    );

    // Left out now, each with its reason.
    let list = run(root, &["--list"]);
    assert_eq!(list.code, 0, "{}{}", list.stdout, list.stderr);
    assert_eq!(
        run_lines(&list.stdout),
        [
            "run: nothing to move now",
            "run: left out: u-mix — the judge said no at its last check; to try again: harness \
             migrate u-mix --retry",
            "run: left out: u-main — it holds the program's start and moves last, but u-mix \
             is still C",
            "run: nothing was run (--list)",
        ]
    );
}

/// Three pieces in a row the model cannot translate: the run stops after
/// the third, quoting the model, and points at `harness doctor`.
#[test]
fn three_pieces_in_a_row_not_moved_stop_the_run() {
    let dir = TempDir::new("run-three");
    let root = dir.path();
    lay_out(root);
    let runs = drive(root, Answer::Blocked);
    let last = runs.last().unwrap();
    assert_eq!(last.code, 1, "{}{}", last.stdout, last.stderr);
    let lines = run_lines(&last.stdout);
    let said = "not moved — the model answered that it cannot translate it — it said: \
                \u{201c}it reads the clock, which a test cannot pin\u{201d} (…)";
    for (i, unit) in [(1, "u-mix"), (2, "u-fold"), (3, "u-twist")] {
        assert!(
            lines.contains(&format!("run: piece {i} of 4, {unit}: {said}")),
            "{lines:#?}"
        );
    }
    assert_eq!(
        lines.last().unwrap(),
        "run: stopped after 3 pieces in a row were not moved"
    );
    assert!(!last.stdout.contains("u-main: its Rust"), "{}", last.stdout);
    // migrate's own lines (2026-12-19): the model's reason in full, and
    // what to do next.
    for line in [
        "migrate: the model answered that it cannot translate this piece: \u{201c}it reads the \
         clock, which a test cannot pin\u{201d}",
        "migrate: next: write its Rust by hand and record it with `harness override u-mix \
         <folder>`, or ask again: `harness migrate u-mix --retry --provider <name> --model \
         <model>`",
    ] {
        assert!(
            last.stdout.lines().any(|l| l == line),
            "{line}\n{}",
            last.stdout
        );
    }
    assert!(
        last.stderr.contains(
            "when one piece after another is not moved, the setup is the likelier cause: run \
             `harness doctor`"
        ),
        "{}",
        last.stderr
    );
}

/// A piece whose test program the model answered none can write: the
/// test-program step prints the model's reason in full and what to do
/// next (2026-12-19).
#[test]
fn a_test_program_the_model_will_not_write_says_why_and_what_next() {
    let dir = TempDir::new("run-no-test");
    let root = dir.path();
    lay_out(root);
    let runs = drive(root, Answer::NoTestProgram);
    let all: String = runs.iter().map(|r| r.stdout.as_str()).collect();
    for line in [
        "gen-driver: the model answered that no test program can check this piece: \u{201c}its \
         output is the clock's\u{201d}",
        "gen-driver: next: the piece can stay C, which changes nothing else; to ask again: \
         `harness gen-driver u-mix --retry --provider <name> --model <model>`",
    ] {
        assert!(all.lines().any(|l| l == line), "{line}\n{all}");
    }
}

/// A piece set aside in the plan is left out with its reason, and so is
/// `main` behind it; a held project, a failing provider and a C changed
/// since the scan each stop the run with exit 1 and say why.
#[test]
fn left_out_pieces_are_named_and_a_run_stops_for_what_is_not_the_pieces() {
    let dir = TempDir::new("run-left-out");
    let root = dir.path();
    lay_out(root);
    let plan_path = root.join("migration/plan.toml");
    let plan = std::fs::read_to_string(&plan_path).unwrap();
    // u-twist set aside by the person.
    let at = plan.find("id = \"u-twist\"").unwrap();
    let status = at + plan[at..].find("status = \"pending\"").unwrap();
    let mut blocked = plan.clone();
    blocked.replace_range(
        status..status + "status = \"pending\"".len(),
        "status = \"blocked\"",
    );
    common::write(&plan_path, &blocked);
    let list = run(root, &["--list"]);
    assert_eq!(list.code, 0, "{}{}", list.stdout, list.stderr);
    assert_eq!(
        run_lines(&list.stdout),
        [
            "run: would move 2 pieces, one after another, with external, model fixture-model:",
            "run:   1. u-mix — its test program, then its Rust",
            "run:   2. u-fold — its test program, then its Rust",
            "run: left out: u-twist — set aside: the plan marks it blocked",
            "run: left out: u-main — it holds the program's start and moves last, but u-twist \
             is still C",
            "run: nothing was run (--list)",
        ]
    );

    // Another harness command holds the project: the run stops at its
    // first step, and says to run it again.
    let held = harness_core::ledger::WriterLock::acquire(
        &harness_core::ledger::Ledger::new(root),
        "a test",
    )
    .unwrap();
    let locked = run(root, &[]);
    drop(held);
    assert_eq!(locked.code, 1, "{}{}", locked.stdout, locked.stderr);
    assert_eq!(
        run_lines(&locked.stdout)[2..],
        [
            "run: left out: u-twist — set aside: the plan marks it blocked",
            "run: left out: u-main — it holds the program's start and moves last, but u-twist \
             is still C",
            "run: piece 1 of 2, u-mix: its test program",
            "run: piece 1 of 2, u-mix: stopped: another harness command is working on this \
             project; run this one again when it is done",
        ]
    );

    // The model provider fails (here no server answers at all: a closed
    // port on this computer; nothing leaves it): the run stops, says it is
    // the provider and not the piece, and the provider's own words follow.
    let providers = root.join("providers.toml");
    common::write(
        &providers,
        "[providers.local]\nkind = \"anthropic\"\nbase_url = \"http://127.0.0.1:9\"\n",
    );
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .current_dir(root)
        .args(["run", "--provider", "local", "--model", "m"])
        .env("RUHARNESS_PROVIDERS", &providers)
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .expect("spawn harness");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(out.status.code(), Some(1), "{stdout}{stderr}");
    assert_eq!(
        run_lines(&stdout).last().unwrap(),
        "run: piece 1 of 2, u-mix: stopped: the model provider failed, not the piece (its own \
         words are below); run the same command again once it answers",
        "{stdout}{stderr}"
    );
    assert!(stderr.contains("anthropic api"), "{stderr}");

    // The C changed since the scan: refused before anything runs.
    common::write(
        &root.join("src/mix.c"),
        "#include \"mix.h\"\nint mix(int a) { return a * 33; }\n",
    );
    let stale = run(root, &[]);
    assert_eq!(stale.code, 1, "{}{}", stale.stdout, stale.stderr);
    assert!(run_lines(&stale.stdout).is_empty(), "{}", stale.stdout);
    assert!(stale.stderr.contains("harness scan"), "{}", stale.stderr);
}
