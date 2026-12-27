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
    lay_out_as(
        root,
        "plan: execution order: u-mix -> u-fold -> u-twist -> u-main",
    );
}

/// [`lay_out`] over what `root` holds already, the plan saying `order`.
fn lay_out_as(root: &Path, order: &str) {
    for (rel, text) in demo_program::FILES {
        common::write(&root.join(rel), text);
    }
    scan_and_plan_first(root, order);
}

/// The first scan and plan of `root`, the plan saying `order`.
fn scan_and_plan_first(root: &Path, order: &str) {
    let scan = harness_in(root, &["--adopt", "scan", "--target", "."]);
    assert_eq!(scan.code, 0, "{}{}", scan.stdout, scan.stderr);
    let plan = harness_in(root, &["plan", "--target", "."]);
    assert_eq!(plan.code, 0, "{}{}", plan.stdout, plan.stderr);
    assert!(plan.stdout.contains(order), "{}", plan.stdout);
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
            "run: the check on many real inputs agrees — next, write the program: `harness export --to <folder>`",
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
    let out = TempDir::new("run-export");
    a_check_that_speaks_against_it_holds_the_write_back(again, out.path());
    // With a folder, the same command goes on: the check agrees already,
    // and the program is written there.
    let folder = out.path().join("demo-rs");
    let written = run(again, &["--to", folder.to_str().unwrap(), "--name", "demo"]);
    assert_eq!(written.code, 0, "{}{}", written.stdout, written.stderr);
    assert_eq!(
        run_lines(&written.stdout),
        [
            "run: every piece is in Rust and accepted — nothing to move",
            "run: every piece is in Rust, and the check on many real inputs agrees already",
            "run: the check on many real inputs agrees — now the program is written",
        ]
    );
    assert!(
        written.stdout.contains("export: wrote "),
        "{}",
        written.stdout
    );
    assert!(folder.join(".ruharness-export").is_file());

    // The newest check of a piece ended with no verdict: a run writes no
    // program then, and says that `export` does and what it says of it.
    let ledger = harness_core::ledger::Ledger::new(root);
    let switches = harness_core::memory_checker::Switches::default();
    harness_core::not_judged::Recheck::keep(&ledger, "u-mix", &switches, &[], "seen").unwrap();
    let kept = run(root, &[]);
    assert_eq!(kept.code, 0, "{}{}", kept.stdout, kept.stderr);
    let lines = run_lines(&kept.stdout);
    assert_eq!(lines[0], "run: nothing to move now");
    assert_eq!(
        lines.last().unwrap(),
        "run: every piece is in Rust, but a run writes no program while the newest check of one \
         ended with no verdict; `harness export --to <folder>` writes it all the same, and says that of u-mix \
         on the screen and in its README"
    );
    // With the folder and the name that were typed.
    let named = run(root, &["--to", "out of/it", "--name", "mine"]);
    assert!(
        named
            .stdout
            .contains("`harness export --to 'out of/it' --name mine` writes it all the same"),
        "{}",
        named.stdout
    );
    let verdict = harness_core::Verdict::load(&ledger.verdict_latest_path("u-mix")).unwrap();
    harness_core::not_judged::store_verdict(&ledger, "u-mix", &verdict).unwrap();

    a_finished_program_says_which_pieces_still_ask_for_something(root);
}

/// A run of the finished program `root` writes no program, whether or not a
/// folder is given or an earlier export is on record, while the check on many
/// real inputs compared nothing or the project's own tests have a finding on
/// record; `harness export` writes it. At the end the report on real inputs is as it
/// was. Three files are left in the project's record that were not there: the
/// export's, an own-tests report that passes, and a file of suites that names none.
///
/// Both records are written here, not made by a check: this program's runs all
/// end, so none is skipped, and a program whose every run is skipped costs ten
/// seconds a run, while its first piece could not be judged in the first place.
fn a_check_that_speaks_against_it_holds_the_write_back(root: &Path, out: &Path) {
    let inputs = root.join("migration/inputs-check.json");
    let agreed = std::fs::read_to_string(&inputs).unwrap();
    let mut nothing: serde_json::Value = serde_json::from_str(&agreed).unwrap();
    let runs = nothing["counts"]["runs"].as_u64().unwrap();
    assert!(runs > 0, "{agreed}");
    nothing["counts"]["identical"] = 0.into();
    nothing["counts"]["identical_both_error"] = 0.into();
    nothing["counts"]["skipped"] = serde_json::json!({"c-timed-out": runs});
    let nothing = nothing.to_string();
    let own = |outcome: &str| {
        let report = serde_json::json!({
            "schema": "ruharness-own-tests", "schema_version": 1, "tool": null,
            "suites": [{
                "suite": {"name": "cli", "first": [], "run": "sh t.sh {program}",
                          "program": null, "env": {}, "minutes": 30},
                "ran_at": harness_core::ledger::now_utc(), "outcome": outcome,
                "program": "demo", "pieces": 4,
                "accepted": serde_json::from_str::<serde_json::Value>(&agreed).unwrap()["pieces"],
                "runs": []
            }]
        });
        common::write(
            &root.join("migration/own-tests/report.json"),
            &report.to_string(),
        );
    };

    // The last two lines, after the one that the check is passed over: the same
    // each time, with a folder and without. `bare`: the command that writes the
    // program where this run was given none.
    let given = out.join("held");
    let held = |bare: &str, already: &str, why: &str, ways: &str| {
        let folder = given.to_str().unwrap();
        let typed = format!("harness export --to {folder} --name demo");
        for (extra, export) in [
            (&[][..], bare),
            (&["--to", folder, "--name", "demo"][..], typed.as_str()),
        ] {
            let r = run(root, extra);
            assert_eq!(r.code, 10, "{}{}", r.stdout, r.stderr);
            assert_eq!(
                run_lines(&r.stdout),
                [
                    "run: every piece is in Rust and accepted — nothing to move".to_string(),
                    format!(
                        "run: every piece is in Rust, and the check on many real inputs {already}"
                    ),
                    format!("run: {why}"),
                    format!(
                        "run: {ways}`{export}` writes it all the same when its own check on the \
                         judge's three samples agrees"
                    ),
                ]
            );
            assert!(!r.stdout.contains("export: "), "{}", r.stdout);
            assert!(!given.exists());
        }
    };
    let made = "was made already: no run could be compared";
    let inputs_way = "`harness inputs check` says why and tries again; ";
    let found = "1 suite of the project's own tests passed with the C and did not pass with the \
                 Rust";
    let every_state = |bare: &str| {
        let held = |already: &str, why: &str, ways: &str| held(bare, already, why, ways);
        std::fs::write(&inputs, &nothing).unwrap();
        own("passes");
        held(
            made,
            "on many real inputs, no run could be compared; a run writes no program while that is \
             so",
            inputs_way,
        );
        // With no suite left to run, the command that runs them is not named.
        own("rust-does-not-pass");
        let both = format!(
            "on many real inputs, no run could be compared; {found}; a run writes no program \
             while that is so"
        );
        held(made, &both, inputs_way);
        let suites = root.join("migration/own-tests/suites.toml");
        common::write(
            &suites,
            "schema_version = 1\n\n[[suite]]\nname = \"cli\"\nrun = \"sh t.sh {program}\"\n",
        );
        let ways =
            format!("{inputs_way}`harness own-tests run` runs the project's own tests again; ");
        held(made, &both, &ways);
        std::fs::write(&inputs, &agreed).unwrap();
        let why = format!(
            "the check on many real inputs agrees; {found}; a run writes no program while such a \
             result is on record"
        );
        let agrees = "agrees already";
        held(agrees, &why, "`harness own-tests run` runs them again; ");
        common::write(&suites, "schema_version = 1\n");
        held(agrees, &why, "");
    };
    every_state("harness export --to <folder>");

    // The person's own way writes it, and says what the tests found.
    let by_hand = out.join("by-hand");
    let r = harness_in(
        root,
        &[
            "export",
            "--to",
            by_hand.to_str().unwrap(),
            "--name",
            "demo",
        ],
    );
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains(found), "{}", r.stdout);
    let record = root.join("migration/export.json");
    let written = std::fs::read(&record).unwrap();
    // With that export on record a run writes none again.
    every_state("harness export");
    assert_eq!(std::fs::read(&record).unwrap(), written);

    // The tests pass again: nothing speaks against the write.
    own("passes");
}

/// A piece in Rust that is behind is said in one line by a run that has
/// other pieces to move: at its start (so `--list` says it) and where it
/// stops, for whatever reason. With none behind, the run prints what it
/// always did.
#[test]
fn a_run_with_pieces_to_move_says_how_many_in_rust_are_behind() {
    let tmp = TempDir::new("run-behind");
    let root = tmp.path();
    lay_out(root);
    // u-mix moves; the run stops at u-fold's first question.
    let mut stopped = run(root, &[]);
    while waits(&stopped) && !root.join("migration/units/u-fold/driver-traces").exists() {
        assert!(answer_all(root, Answer::Right) > 0);
        stopped = run(root, &[]);
    }
    assert!(waits(&stopped), "{}{}", stopped.stdout, stopped.stderr);
    let list = |root: &Path| {
        let r = run(root, &["--list"]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        r.stdout
    };
    let clean = (list(root), run(root, &[]).stdout);
    assert_eq!(
        run_lines(&clean.0),
        [
            "run: would move 3 pieces, one after another, with external, model fixture-model:",
            "run:   1. u-fold — its test program, then its Rust (a try waits for its answer)",
            "run:   2. u-twist — its test program, then its Rust",
            "run:   3. u-main — its Rust, judged as the whole program",
            "run: nothing was run (--list)",
        ]
    );
    let waiting = "run: piece 1 of 3, u-fold: waits for an answer — write it as the lines above \
                   say, then run the same command again: harness run --provider external --model \
                   fixture-model";
    assert_eq!(
        run_lines(&clean.1),
        [
            "run: 3 pieces to move, one after another, with external, model fixture-model",
            "run: Ctrl-C stops it; run the same command again to go on from there",
            "run: piece 1 of 3, u-fold: its test program",
            waiting,
        ]
    );

    // u-mix's test program is replaced: its Rust was never checked with it.
    let driver = root.join("migration/units/u-mix/driver.c");
    let text = std::fs::read_to_string(&driver).unwrap();
    common::write(
        &driver,
        &text.replacen("int main(", "/* new */ int main(", 1),
    );
    let r = harness_in(root, &["gen-driver", "u-mix", "--measure-again"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let line = "run: 1 piece in Rust is not yet checked on the program as it stands: `harness \
                verify --behind` checks it, and asks no model";
    // The same output with the line where it belongs, and nothing else.
    let with_line = |clean: &str, before: &[&str]| -> String {
        (clean.lines())
            .map(|l| match before.iter().any(|b| l.starts_with(b)) {
                true => format!("{line}\n{l}\n"),
                false => format!("{l}\n"),
            })
            .collect()
    };
    assert_eq!(list(root), with_line(&clean.0, &["run: nothing was run"]));
    assert_eq!(
        run(root, &[]).stdout,
        with_line(&clean.1, &["run: piece 1 of 3, u-fold: its test"]) + line + "\n"
    );

    // A run that ends with pieces not moved says it too, once more.
    assert!(answer_all(root, Answer::Blocked) > 0);
    let runs = drive(root, Answer::Blocked);
    let last = runs.last().unwrap();
    assert_eq!(last.code, 10, "{}{}", last.stdout, last.stderr);
    let lines = run_lines(&last.stdout);
    let at: Vec<usize> = (lines.iter().enumerate())
        .filter(|(_, l)| *l == line)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(at.len(), 2, "{lines:?}");
    let done = (lines.iter()).position(|l| l.starts_with("run: done in"));
    assert!(at[0] < done.unwrap() && at[1] > done.unwrap(), "{lines:?}");

    // The one command does it, and the line is gone.
    let r = harness_in(root, &["verify", "--behind"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("verify: u-mix (1 of 1)"), "{}", r.stdout);
    assert!(!list(root).contains("not yet checked"));
}

/// The status line of `unit` in `root`.
fn status_line(root: &Path, unit: &str) -> String {
    let r = harness_in(root, &["state", "status"]);
    (r.stdout.lines())
        .find(|l| l.starts_with(&format!("status: {unit} [")))
        .unwrap_or_else(|| panic!("{}{}", r.stdout, r.stderr))
        .to_string()
}

/// The lines of `stdout` that start with `verify:`, those of the check
/// itself and of its time left out.
fn verify_lines(stdout: &str) -> Vec<&str> {
    let kept = |l: &&str| {
        l.starts_with("verify: ")
            && ![
                "verify: check ",
                "verify: took ",
                "verify: [",
                "verify: wrote ",
            ]
            .iter()
            .any(|p| l.starts_with(p))
    };
    stdout.lines().filter(kept).collect()
}

/// `root` is all in Rust and accepted; then what a check rests on changes,
/// piece by piece: no command calls the program done, each says which piece
/// asks for what, in the words of `state status`, with the way out.
fn a_finished_program_says_which_pieces_still_ask_for_something(root: &Path) {
    let edit = |rel: &str, from: &str, to: &str| {
        let path = root.join(rel);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{rel}: {from}\n{text}");
        std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
    };
    let ok = |args: &[&str]| {
        let r = harness_in(root, args);
        assert_eq!(r.code, 0, "{args:?}\n{}{}", r.stdout, r.stderr);
        r.stdout
    };
    // A re-check that leaves something to do never ends as a clean one.
    let left = |args: &[&str]| {
        let r = harness_in(root, args);
        assert_eq!(r.code, 1, "{args:?}\n{}{}", r.stdout, r.stderr);
        r.stdout
    };

    // Its test program replaced by one that passes: its Rust was never
    // checked with it.
    edit(
        "migration/units/u-mix/driver.c",
        "int main(",
        "/* new */ int main(",
    );
    ok(&["gen-driver", "u-mix", "--measure-again"]);
    let waits = "run: 1 piece in Rust is not yet checked on the program as it stands: `harness \
                 verify --behind` checks it, and asks no model";
    let why = "run:   u-mix — its test program was replaced since it was last checked";
    let list = run(root, &["--list"]);
    assert_eq!(list.code, 0, "{}{}", list.stdout, list.stderr);
    assert_eq!(
        run_lines(&list.stdout),
        [
            "run: nothing to move now",
            waits,
            why,
            "run: nothing was run (--list)"
        ]
    );
    let all = run(root, &[]);
    assert_eq!(all.code, 0, "{}{}", all.stdout, all.stderr);
    let lines = run_lines(&all.stdout);
    assert_eq!(
        lines[..3],
        ["run: every piece is in Rust — nothing to move", waits, why]
    );
    assert_eq!(
        lines.last().unwrap(),
        "run: re-check first, then the program can be written: `harness verify --behind`, then \
         this command again"
    );
    assert!(!all.stdout.contains("accepted"), "{}", all.stdout);

    // Its C and its Rust read the program's environment, and nobody allowed
    // that: a re-check would pass it over, so it is not counted for one, and
    // its own command is named.
    let facts = root.join("migration/facts.jsonl");
    let lib = std::fs::read_dir(root.join("migration/units/u-mix"))
        .unwrap()
        .map(|e| e.unwrap().path().join("src/lib.rs"))
        .find(|p| p.is_file())
        .expect("its Rust");
    let was = [&facts, &lib].map(|p| std::fs::read_to_string(p).unwrap());
    let mut read = harness_core::Facts::load(&facts).unwrap();
    let mix = read.symbols.iter().find(|s| s.name == "mix").unwrap();
    read.refs.push(harness_core::facts::RefRecord {
        from: "mix".into(),
        file: mix.file.clone(),
        to: "getenv".into(),
        refkind: "call".into(),
        resolved: false,
    });
    read.store(&facts).unwrap();
    std::fs::write(
        &lib,
        format!(
            "{}\nextern \"C\" {{\n    #[allow(dead_code)]\n    fn getenv(name: *const \
             core::ffi::c_char) -> *mut core::ffi::c_char;\n}}\n",
            was[1]
        ),
    )
    .unwrap();
    for args in [&["--list"][..], &[]] {
        let said = run(root, args);
        assert_eq!(said.code, 0, "{}{}", said.stdout, said.stderr);
        assert!(
            said.stdout.contains(
                "run: 1 piece in Rust cannot be checked again yet:\nrun:   u-mix was not checked, \
                 and its Rust stays in use: its Rust reads the program's environment"
            ) && said.stdout.contains("`harness allow u-mix environment`")
                // The two that are checked with that Rust are, and it is not
                // counted with them.
                && said.stdout.contains("run: 2 pieces in Rust are not yet checked")
                && !said.stdout.contains("run:   u-mix — "),
            "{args:?}: {}",
            said.stdout
        );
    }
    std::fs::write(&facts, &was[0]).unwrap();
    std::fs::write(&lib, &was[1]).unwrap();

    // The C of another changed and was planned again: its re-check says
    // that its test program's own check waits, and with which command.
    edit("src/twist.c", "\n", "\n/* changed */\n");
    ok(&["scan"]);
    ok(&["plan"]);
    let needs = "its test program is out of date: it was checked on other C than the piece has \
                 now; measure it again: `harness gen-driver u-twist --measure-again`";
    let built = TempDir::new("run-build");
    let to = built.path().join("both");
    let said = ok(&["build", "--to", to.to_str().unwrap()]);
    assert!(
        said.contains(&format!("build: u-twist: {needs}\n")),
        "{said}"
    );
    let out = left(&["verify", "--behind"]);
    let lines = verify_lines(&out);
    assert!(
        lines.contains(&"verify: taken because its C changed since it was last checked"),
        "{lines:#?}"
    );
    assert!(
        lines.contains(&format!("verify: u-twist still needs this: {needs}").as_str()),
        "{lines:#?}"
    );
    // Asked again, it does not say that there is nothing to do.
    let out = left(&["verify", "--behind"]);
    assert_eq!(
        verify_lines(&out),
        [
            "verify: no piece in Rust is waiting for a re-check alone",
            "verify: 1 piece in Rust needs something else first:",
            &format!("verify:   u-twist — {needs}"),
        ]
    );
    let line = status_line(root, "u-twist");
    assert!(
        line.contains(
            "test-program=out-of-date(it was checked on other C than the piece has now; "
        ),
        "{line}"
    );
    // Nothing is behind now, so the program can be written: that check is
    // said, and noted for whoever reads the folder.
    let to = built.path().join("handed-over");
    let said = ok(&["export", "--name", "demo", "--to", to.to_str().unwrap()]);
    assert!(
        said.contains(&format!("export: u-twist: {needs}\n")),
        "{said}"
    );
    let readme = std::fs::read_to_string(to.join("README.md")).unwrap();
    assert!(
        readme.contains(
            "/`\n  - How well its test program catches mistakes is not known today: it was \
             checked on other C than the piece has now.\n"
        ),
        "{readme}"
    );
    ok(&["gen-driver", "u-twist", "--measure-again"]);
    assert_eq!(
        verify_lines(&ok(&["verify", "--behind"])),
        ["verify: every piece in Rust is checked on the program as it stands — nothing to do"]
    );

    // A header of its own got no planted bug: its check counts, and what it
    // says nothing of is said, once, by whoever calls the program done.
    let record = root.join("migration/units/u-twist/driver-validation.json");
    let stood = std::fs::read(&record).unwrap();
    let mut v = harness_core::driver::DriverValidation::load(&record).unwrap();
    v.mutation.as_mut().unwrap().headers_left_out = vec![harness_core::driver::HeaderLeftOut {
        file: "src/big.h".into(),
        why: "the harness could not read it".into(),
    }];
    v.store(&record).unwrap();
    let why = "no bug was planted in its code in src/big.h (the harness could not read it), so \
               nothing is known of how well that code is tested";
    let words = format!("{why}; `harness gen-driver u-twist --measure-again` tries again");
    let both = built.path().join("both-again");
    let handed = built.path().join("handed-over-again");
    for (args, said) in [
        (vec!["run", "--list"], format!("run: u-twist: {words}\n")),
        (
            vec!["build", "--to", both.to_str().unwrap()],
            format!("build: u-twist: {words}\n"),
        ),
        (
            vec!["export", "--name", "demo", "--to", handed.to_str().unwrap()],
            format!("export: u-twist: {words}\n"),
        ),
    ] {
        let out = ok(&args);
        assert!(out.contains(&said), "{out}");
        assert_eq!(out.matches("no bug was planted").count(), 1, "{out}");
    }
    let readme = std::fs::read_to_string(handed.join("README.md")).unwrap();
    assert!(
        readme.contains(&format!(
            "/`\n  - How well its test program catches mistakes is known only in part: {why}.\n"
        )),
        "{readme}"
    );
    let line = status_line(root, "u-twist");
    assert!(
        line.contains(&format!("test-program=measured-in-part({words})")),
        "{line}"
    );
    std::fs::write(&record, stood).unwrap();

    // Its Rust edited, or its test program gone: for a person to put right,
    // said the same everywhere.
    let rust = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{rust}// edited\n")).unwrap();
    let edited = "the plan calls it verified, but its Rust is not the Rust that was checked; put \
                  that Rust back (git), or `harness verify u-mix` checks this one";
    let gone = "the plan calls it verified, but its test program is no longer there; put its \
                driver.c back (git), or `harness gen-driver u-fold` asks for a new one";
    let driver = root.join("migration/units/u-fold/driver.c");
    let was = std::fs::read(&driver).unwrap();
    std::fs::rename(&driver, driver.with_extension("away")).unwrap();
    // `main` is checked with that Rust, so it is taken first; the two are
    // said after it too.
    let first = left(&["verify", "--behind"]);
    assert!(
        verify_lines(&first).ends_with(&[
            "verify: 1 piece re-checked on the program as it stands — green",
            "verify: 2 pieces in Rust need something else first:",
            &format!("verify:   u-mix — {edited}"),
            &format!("verify:   u-fold — {gone}"),
        ]),
        "{first}"
    );
    assert_eq!(
        verify_lines(&left(&["verify", "--behind"])),
        [
            "verify: no piece in Rust is waiting for a re-check alone",
            "verify: 2 pieces in Rust need something else first:",
            &format!("verify:   u-mix — {edited}"),
            &format!("verify:   u-fold — {gone}"),
        ]
    );
    let list = run(root, &["--list"]).stdout;
    for (unit, words) in [("u-mix", edited), ("u-fold", gone)] {
        assert!(status_line(root, unit).ends_with(words), "{unit}");
        assert!(
            list.contains(&format!(
                "run: left out: {unit} — needs attention first: {words}\n"
            )),
            "{list}"
        );
    }
    std::fs::write(&driver, was).unwrap();
}

/// A piece asked for its test program that has none yet is never told to
/// put one back: what became of the tries, and the command that goes on.
#[test]
fn a_piece_whose_test_program_was_never_accepted_is_told_to_make_one() {
    let dir = TempDir::new("run-never");
    let root = dir.path();
    lay_out(root);
    assert!(waits(&run(root, &[])));
    let migrate = || {
        let r = harness_in(
            root,
            &["migrate", "u-mix", "--provider=external", "--model=m"],
        );
        assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
        r.stderr
    };
    let said = migrate();
    assert!(
        said.contains(
            "piece `u-mix` has no test program yet (one was asked for and waits for its answer), \
             so nothing can check its Rust; make one first: `harness gen-driver u-mix --provider \
             <name> --model <model>`"
        ) && !said.contains("no longer there"),
        "{said}"
    );
    // The try ended, and was not accepted.
    let tries = root.join("migration/units/u-mix/driver-attempts");
    let record = std::fs::read_dir(&tries)
        .unwrap()
        .map(|e| e.unwrap().path().join("attempt.json"))
        .find(|p| p.is_file())
        .expect("a try");
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, text.replace("\"in-progress\"", "\"red\"")).unwrap();
    let said = migrate();
    assert!(
        said.contains("(none of the tries at one was accepted)") && said.contains(" --retry`"),
        "{said}"
    );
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

/// A unit whose file left the project after it was planned (zstd's
/// `u-parent-race`, a test's C file) is named with that and holds nothing
/// back: the piece holding `main` still moves in the same run, which ends as
/// one that moved every piece. A piece set aside whose C is the program's
/// holds `main` back beside it.
#[test]
fn a_unit_whose_file_left_the_project_does_not_hold_main_back() {
    const GONE: &str =
        "its file is no longer among the program's files, so it is no piece of the program";
    let dir = TempDir::new("run-left-the-project");
    let root = dir.path();
    let extra = root.join("src/parent_race.c");
    // It needs a yes, too, which would count for nothing once it has left.
    const RACE: &str = "#include <stdlib.h>\n\
         int parent_race(int x) { return getenv(\"RACE\") ? x : x + 1; }\n";
    common::write(&extra, RACE);
    lay_out_as(
        root,
        "plan: execution order: u-mix -> u-fold -> u-parent_race -> u-twist -> u-main",
    );
    let allow = |args: &[&str]| harness_in(root, &[&["allow", "--target", "."], args].concat());
    assert!(allow(&[])
        .stdout
        .contains("allow: u-parent_race: its C reads the program's"));
    std::fs::remove_file(&extra).unwrap();
    let scan_and_plan = || {
        let scan = harness_in(root, &["scan", "--target", "."]);
        assert_eq!(scan.code, 0, "{}{}", scan.stdout, scan.stderr);
        let plan = harness_in(root, &["plan", "--target", "."]);
        assert_eq!(plan.code, 0, "{}{}", plan.stdout, plan.stderr);
        plan.stdout
    };
    let planned = scan_and_plan();
    assert!(
        planned.contains(&format!(
            "unit u-parent_race: set aside (blocked): {GONE}; to have it back, put its C back, \
             then run `harness scan` and `harness plan`"
        )),
        "{planned}"
    );
    // No line asks for its yes any more.
    let asked = allow(&[]).stdout;
    assert_eq!(asked, "allow: no piece needs a permission from you\n");
    assert!(!planned.contains("harness allow"), "{planned}");
    let plan_path = root.join("migration/plan.toml");
    let plan = std::fs::read_to_string(&plan_path).unwrap();
    assert!(
        plan.contains("status = \"blocked\" # planner: files no longer present in facts"),
        "{plan}"
    );
    let named = format!("run: left out: u-parent_race — set aside: {GONE}");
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
            &named,
            "run: nothing was run (--list)",
        ]
    );
    let status = |root: &Path| {
        let r = harness_in(root, &["state", "status", "--target", "."]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        r.stdout
    };
    let said = status(root);
    assert!(
        said.contains(&format!("status: u-parent_race [blocked] {GONE} plan=")),
        "{said}"
    );
    assert!(
        said.contains(
            "\nstatus:   to have it back, put its C back, then run `harness scan` and \
             `harness plan`\n"
        ),
        "{said}"
    );
    assert!(
        said.contains(
            "status: the program as it stands: 0 of 4 pieces in Rust (u-main holds main)"
        ),
        "{said}"
    );
    // Asked for by its name, it is refused with why and the way to have it
    // back, and no question is written.
    let asks = ["--provider", "external", "--model", "fixture-model"];
    for (cmd, extra) in [
        ("verify", &asks[..0]),
        ("gen-driver", &asks),
        ("gen-driver", &["--measure-again"]),
        ("migrate", &asks),
        ("promote", &["0123456789abcdef"]),
        ("override", &["src"]),
        ("allow", &["environment", "--yes"]),
    ] {
        let named = [&[cmd, "u-parent_race"][..], extra, &["--target", "."]].concat();
        let r = harness_in(root, &named);
        assert_eq!(r.code, 1, "{cmd}: {}{}", r.stdout, r.stderr);
        assert!(
            r.stderr.contains(&format!(
                "u-parent_race is set aside: {GONE}, and there is nothing to do for it; to have \
                 it back, put its C back, then run `harness scan` and `harness plan`"
            )),
            "{cmd}: {}",
            r.stderr
        );
    }
    assert!(!root.join("migration/units/u-parent_race").exists());
    // `main`'s own refusal names the pieces that are still C, not that one.
    let alone = harness_in(
        root,
        &[
            "migrate",
            "u-main",
            "--target",
            ".",
            "--provider",
            "external",
        ],
    );
    assert_eq!(alone.code, 1, "{}{}", alone.stdout, alone.stderr);
    assert!(
        alone
            .stderr
            .contains("u-main moves last: these pieces are still C: u-mix, u-fold, u-twist\n"),
        "{}",
        alone.stderr
    );

    // u-twist set aside by the person, its C the program's: `main` waits for
    // it, and for it alone.
    let at = plan.find("id = \"u-twist\"").unwrap();
    let (before, after) = plan.split_at(at);
    let aside = after.replacen("status = \"pending\"", "status = \"blocked\"", 1);
    common::write(&plan_path, &format!("{before}{aside}"));
    let list = run(root, &["--list"]);
    assert_eq!(
        run_lines(&list.stdout)[3..],
        [
            "run: left out: u-twist — set aside: the plan marks it blocked",
            "run: left out: u-main — it holds the program's start and moves last, but u-twist \
             is still C",
            &named,
            "run: nothing was run (--list)",
        ]
    );
    common::write(&plan_path, &plan);

    // Run to the end: `main` moves too, and the program is all in Rust.
    let runs = drive(root, Answer::Right);
    let last = runs.last().unwrap();
    assert_eq!(last.code, 0, "{}{}", last.stdout, last.stderr);
    let lines = run_lines(&last.stdout);
    for line in [
        "run: piece 1 of 1, u-main: in Rust and accepted (…)",
        "run: every piece is in Rust — now the check on many real inputs",
        "run: the check on many real inputs agrees — next, write the program: `harness export --to <folder>`",
    ] {
        assert!(lines.iter().any(|l| l == line), "{line}\n{}", last.stdout);
    }
    let said = status(root);
    assert!(
        said.contains(
            "status: the program as it stands: 4 of 4 pieces in Rust, its crate in \
             migration/units/u-main/u_main_rs — it builds with cargo alone"
        ),
        "{said}"
    );
    // And it is written out.
    let out = TempDir::new("run-left-the-project-out");
    let folder = out.path().join("demo-rs");
    let written = run(root, &["--to", folder.to_str().unwrap(), "--name", "demo"]);
    assert_eq!(written.code, 0, "{}{}", written.stdout, written.stderr);
    assert!(folder.join("Cargo.toml").is_file());

    // Its file put back and not scanned yet: the facts still say it is no
    // piece, so nothing finishes the program on them.
    common::write(&extra, RACE);
    let to = out.path().join("again");
    let to = to.to_str().unwrap();
    let refused = |named: &[&str]| {
        let r = harness_in(root, &[named, &["--target", "."]].concat());
        assert_eq!(r.code, 1, "{named:?}: {}{}", r.stdout, r.stderr);
        assert!(
            r.stderr.contains(
                "1 file has changed since the scan (edited, added or removed); run `harness \
                 scan`, then `harness plan`, first"
            ),
            "{named:?}: {}",
            r.stderr
        );
    };
    refused(&["export", "--to", to]);
    refused(&["verify", "u-main"]);
    refused(&["promote", "u-main", "0123456789abcdef"]);
    refused(&["override", "u-main", "src"]);
    refused(&["inputs", "check"]);
    refused(&["build", "--to", to]);
    assert!(!Path::new(to).exists());
    // Another piece's check does not read the whole program.
    let other = harness_in(root, &["verify", "u-fold", "--target", "."]);
    assert_eq!(other.code, 0, "{}{}", other.stdout, other.stderr);
    let done = std::fs::read_to_string(&plan_path).unwrap();
    // The green try of a unit whose C another piece holds now: accepting it
    // would make it a piece again, twice in the program.
    let at = done.find("id = \"u-twist\"").unwrap();
    let aside = done[at..].replacen("status = \"verified\"", "status = \"blocked\"", 1);
    let held = format!(
        "{}{aside}\n[[unit]]\nid = \"u-other\"\nstatus = \"pending\"\n\
         files = [\"src/twist.c\"]\n",
        &done[..at]
    );
    common::write(&plan_path, &held);
    let tries = std::fs::read_dir(root.join("migration/units/u-twist/attempts")).unwrap();
    let green = (tries.map(|t| t.unwrap().file_name().into_string().unwrap()))
        .find(|id| !harness_core::attempts::is_driver_attempt(id))
        .expect("its accepted try");
    let old = harness_in(
        root,
        &["promote", "u-twist", &green, "--replace", "--target", "."],
    );
    assert_eq!(old.code, 1, "{}{}", old.stdout, old.stderr);
    assert!(
        old.stderr.contains(
            "u-twist is set aside: its C now belongs to another piece: u-other, so it is no \
             piece of the program"
        ),
        "{}",
        old.stderr
    );
    assert_eq!(std::fs::read_to_string(&plan_path).unwrap(), held);
    // The last piece itself, before it is in Rust.
    let at = done.find("id = \"u-main\"").unwrap();
    let main = done[at..].replacen("status = \"verified\"", "status = \"pending\"", 1);
    common::write(&plan_path, &format!("{}{main}", &done[..at]));
    refused(&[&["migrate", "u-main"][..], &asks].concat());
    // Scanned and planned, its unit is a piece again and holds main back.
    let planned = scan_and_plan();
    assert!(planned.contains("u-parent_race"), "{planned}");
    let last = harness_in(
        root,
        &[&["migrate", "u-main", "--target", "."][..], &asks].concat(),
    );
    assert!(
        last.stderr
            .contains("u-main moves last: this piece is still C: u-parent_race"),
        "{}",
        last.stderr
    );
}

/// The demo's program as a list written by hand of `files` of its `src`.
fn list_files(root: &Path, files: &[&str]) {
    let toml = demo_program::FILES[0].1;
    let listed: Vec<String> = (files.iter())
        .map(|f| format!("  {{ path = \"src/{f}\" }},\n"))
        .collect();
    let list = format!(
        "files = [\n{}]\nconfiguration = {{ name = \"plain\", from = \"stated\", flags = [] }}\n",
        listed.concat()
    );
    let text = toml
        .replace("schema_version = 1", "schema_version = 2")
        .replace("source_dir = \"src\"\n", &list);
    assert!(text.contains(&list), "{text}");
    common::write(&root.join("harness.toml"), &text);
}

/// The program is finished on the plan of today, and on no older one: with a
/// new C file scanned and never planned, the last piece was judged and the
/// program written, and nothing said that the file was not in it; with a file
/// swapped for another in a list written by hand, `export` asked for a check
/// of the old one that cannot be made (2026-12-23). What makes no piece, and
/// what a person set aside, is no difference.
#[test]
fn a_program_is_finished_only_on_the_plan_of_today() {
    let dir = TempDir::new("run-plan-of-today");
    let root = dir.path();
    for (rel, text) in demo_program::FILES {
        common::write(&root.join(rel), text);
    }
    let own = ["mix.c", "fold.c", "twist.c", "main.c"];
    let with = |also: &[&str]| list_files(root, &[&own[..], also].concat());
    common::write(
        &root.join("src/race.c"),
        "int race(int x) { return x + 1; }\n",
    );
    with(&["race.c"]);
    scan_and_plan_first(root, "u-race");
    let ok = |args: &[&str]| {
        let r = harness_in(root, &[args, &["--target", "."]].concat());
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r.stdout
    };
    // As zstd's `u-parent-race`: on disk still, and left out of the list.
    with(&[]);
    ok(&["scan"]);
    let plan_path = root.join("migration/plan.toml");
    let behind = |r: &Run| r.stderr.contains("plan.toml is stale: ");
    let list = run(root, &["--list"]);
    assert_eq!(list.code, 1, "{}{}", list.stdout, list.stderr);
    assert!(
        list.stderr.contains(
            "plan.toml is stale: src/race.c is no longer among the program's files, and u-race \
             still counts; run `harness plan` first"
        ),
        "{}",
        list.stderr
    );
    ok(&["plan"]);
    let runs = drive(root, Answer::Right);
    let last = runs.last().unwrap();
    assert_eq!(last.code, 0, "{}{}", last.stdout, last.stderr);
    let out = TempDir::new("run-plan-of-today-out");
    let to = out.path().join("demo-rs");
    let export = ["export", "--name", "demo", "--to", to.to_str().unwrap()];
    ok(&export);

    // A file that makes no piece: variables and private functions alone.
    common::write(
        &root.join("src/table.c"),
        "static int once(void) { return 1; }\nint table[2] = { sizeof(once()), 2 };\n",
    );
    with(&["table.c"]);
    ok(&["scan"]);
    ok(&export);
    let readme = std::fs::read_to_string(to.join("README.md")).unwrap();
    assert!(
        readme.contains(
            "1 C file has no piece here, because it defines no function that other files can call: \
             `src/table.c`. Its C was checked only through the pieces that use it."
        ) && !readme.contains("race.c"),
        "{readme}"
    );

    let both_ways = out.path().join("both");
    let finishing: [&[&str]; 8] = [
        &export[..],
        &["verify", "u-main"][..],
        &["promote", "u-main", "0123456789abcdef"][..],
        &["override", "u-main", "src"][..],
        &["inputs", "check"][..],
        &["build", "--to", both_ways.to_str().unwrap()][..],
        &["run", "--provider", "external", "--model", "fixture-model"][..],
        &["run", "--list"][..],
    ];
    let refused = |args: &[&str], why: &str| {
        let r = harness_in(root, &[args, &["--target", "."]].concat());
        assert_eq!(r.code, 1, "{args:?}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(why), "{args:?}: {}", r.stderr);
    };
    let both = "since the scan (edited, added or removed); run `harness scan`, then `harness \
                plan`, first";

    // A new file, scanned and never planned.
    common::write(
        &root.join("src/new.c"),
        "int brand_new(int x) { return x * 3; }\n",
    );
    with(&["new.c"]);
    for args in finishing {
        refused(args, both);
    }
    ok(&["scan"]);
    let new = "plan.toml is stale: src/new.c is in the program and no piece holds it; run \
               `harness plan` first";
    for args in finishing {
        refused(args, new);
    }
    // Any other piece is checked as before: nothing is planned for it.
    ok(&["verify", "u-fold"]);

    // The swap: `turn.c` has what `twist.c` had, which stays on disk.
    let twist = std::fs::read_to_string(root.join("src/twist.c")).unwrap();
    common::write(&root.join("src/turn.c"), &twist);
    list_files(root, &["mix.c", "fold.c", "turn.c", "main.c"]);
    refused(&export, both);
    ok(&["scan"]);
    refused(
        &export,
        "plan.toml is stale: src/turn.c is in the program and no piece holds it (and 1 more); run \
         `harness plan` first",
    );
    let planned = ok(&["plan"]);
    assert!(
        planned.contains("unit u-turn: added (pending)")
            && planned.contains("unit u-twist: set aside (blocked)"),
        "{planned}"
    );
    refused(
        &export,
        "u-main moves last: this piece is still C: u-turn; the program can",
    );

    // A person's own `blocked` is no older plan: it holds the start back.
    let text = std::fs::read_to_string(&plan_path).unwrap();
    let at = text.find("id = \"u-turn\"").unwrap();
    let aside = text[at..].replacen("status = \"pending\"", "status = \"blocked\"", 1);
    common::write(&plan_path, &format!("{}{aside}", &text[..at]));
    let r = run(root, &["--list"]);
    assert!(r.code == 0 && !behind(&r), "{}{}", r.stdout, r.stderr);
    refused(&export, "still C: u-turn");
}

/// A file that stays in the program with no function other files can call:
/// `plan` makes no piece of it and no piece holds it, so its unit is set
/// aside and holds the last piece back. Why, and what a person can do, is
/// said wherever the unit is named.
#[test]
fn a_file_with_no_function_left_says_why_it_holds_main_back() {
    const WHY: &str = "src/leftover.c stays in the program, but no function other files can call \
                       is left in it, so no piece can be made of it";
    const WAY: &str = "u-main, which moves last, waits until this is settled: move what the \
                       program still needs of it into a C file that has a piece, take it out of \
                       the program, and run `harness scan` and `harness plan`; or give it a \
                       function other files call, and do the same";
    let dir = TempDir::new("run-no-function-left");
    let root = dir.path();
    let file = root.join("src/leftover.c");
    common::write(&file, "int leftover(int x) { return x + 1; }\n");
    lay_out_as(
        root,
        "plan: execution order: u-leftover -> u-mix -> u-fold -> u-twist -> u-main",
    );
    common::write(&file, "static int leftover(int x) { return x + 1; }\n");
    let mut planned = String::new();
    for cmd in ["scan", "plan"] {
        let r = harness_in(root, &[cmd, "--target", "."]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        planned = r.stdout;
    }
    assert!(
        planned.contains(&format!(
            "unit u-leftover: set aside (blocked): {WHY}; {WAY}"
        )),
        "{planned}"
    );
    let r = harness_in(root, &["state", "status", "--target", "."]);
    assert!(
        r.stdout
            .contains(&format!("status: u-leftover [blocked] {WHY}"))
            && r.stdout.contains(&format!("\nstatus:   {WAY}\n")),
        "{}",
        r.stdout
    );
    let list = run(root, &["--list"]);
    let named = format!("run: left out: u-leftover — set aside: {WHY}; {WAY}");
    assert!(run_lines(&list.stdout).contains(&named), "{}", list.stdout);
    // The last piece's own refusal, and the export's, say it too.
    let plan_path = root.join("migration/plan.toml");
    let asks = ["--provider", "external", "--model", "fixture-model"];
    let migrate = [&["migrate", "u-main", "--target", "."][..], &asks].concat();
    let r = harness_in(root, &migrate);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains("still C: ") && r.stderr.contains(&format!(". u-leftover: {WHY}; {WAY}")),
        "{}",
        r.stderr
    );
    let plan = std::fs::read_to_string(&plan_path).unwrap();
    let at = plan.find("id = \"u-main\"").unwrap();
    let main = plan[at..].replacen("status = \"pending\"", "status = \"verified\"", 1);
    let kind = "[unit.oracle]\nkind = \"program-differential\"\nrust_crate = \"u_main_rs\"\n\
                replaces = [\"src/main.c\"]\n";
    common::write(&plan_path, &format!("{}{main}{kind}", &plan[..at]));
    // So does its check: the whole program's judge.
    let r = harness_in(root, &["verify", "u-main", "--target", "."]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(". u-leftover: {WHY}; {WAY}")),
        "{}",
        r.stderr
    );
    let to = root.join("target-rs");
    let args = ["export", "--to", to.to_str().unwrap(), "--target", "."];
    let r = harness_in(root, &args);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(". u-leftover: {WHY}; {WAY}")),
        "{}",
        r.stderr
    );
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
