//! `harness run`: the whole plan from one command, on a small four-piece
//! program (`mix`, `fold` which calls it, `twist`, and `main`), through the
//! `external` hand-off: the test writes each answer beside its request, as
//! a person or a script would; no model is called.
//!
//! What it shows: the order (the piece holding `main` last), each `run:`
//! line, the exit status; a run that waits for an answer stops and the same
//! command goes on after it; `--list` runs nothing; a piece the judge says
//! no to is not moved while the next one still moves, and `main` is then
//! left for later; three pieces in a row not moved stop the run; and the
//! reasons a run gives for the pieces it leaves out.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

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

const HARNESS_TOML: &str = "schema_version = 1

[target]
name = \"demo\"
source_dir = \"src/demo\"

[oracle]
allowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]

[oracle.whole_program]
args = [\"-c\"]
";

const MAIN_C: &str = "#include <stdio.h>
#include \"fold.h\"
#include \"twist.h\"
int main(int argc, char** argv) {
  int count = 0, c;
  FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;
  if (!f) return 2;
  while ((c = fgetc(f)) != EOF) count++;
  fclose(f);
  printf(\"%d %d\\n\", fold(count % 50), twist(count));
  return 0;
}
";

const FOLD_C: &str = "#include \"fold.h\"
#include \"mix.h\"
int fold(int n) {
  unsigned s = 0;
  for (int i = 0; i < n; i++) s += (unsigned)mix(i) ^ (unsigned)i;
  return (int)(s % 100000u);
}
";

/// The four-piece program at `root`, adopted, scanned and planned.
fn lay_out(root: &Path) {
    let src = root.join("src/demo");
    common::write(&root.join("harness.toml"), HARNESS_TOML);
    common::write(&src.join("mix.h"), "int mix(int a);\n");
    common::write(
        &src.join("mix.c"),
        "#include \"mix.h\"\nint mix(int a) { return (int)((unsigned)a * 31u + 7u); }\n",
    );
    common::write(&src.join("fold.h"), "int fold(int n);\n");
    common::write(&src.join("fold.c"), FOLD_C);
    common::write(&src.join("twist.h"), "int twist(int a);\n");
    common::write(
        &src.join("twist.c"),
        "#include \"twist.h\"\nint twist(int a) { return a ^ (a >> 3); }\n",
    );
    common::write(&src.join("main.c"), MAIN_C);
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

/// The test program the model writes for `unit`.
fn driver(unit: &str) -> &'static str {
    match unit {
        "u-mix" => {
            "#include <stdio.h>\n#include \"mix.h\"\nint main(void) {\n  for (int a = -300; a \
             <= 300; a++) printf(\"%d %d\\n\", a, mix(a));\n  printf(\"%d\\n\", \
             mix(2147483647));\n  return 0;\n}\n"
        }
        "u-fold" => {
            "#include <stdio.h>\n#include \"fold.h\"\nint main(void) {\n  for (int n = -3; n <= \
             80; n++) printf(\"%d %d\\n\", n, fold(n));\n  return 0;\n}\n"
        }
        "u-twist" => {
            "#include <stdio.h>\n#include \"twist.h\"\nint main(void) {\n  for (int a = -300; a \
             <= 300; a++) printf(\"%d %d\\n\", a, twist(a));\n  printf(\"%d %d\\n\", \
             twist(2147483647), twist(-2147483647 - 1));\n  return 0;\n}\n"
        }
        other => panic!("no test program for {other}"),
    }
}

/// The Rust the model writes for `unit`: its safe part and its C-facing
/// part. `wrong` gives `mix` a different constant.
fn rust(unit: &str, wrong: bool) -> (&'static str, &'static str) {
    match unit {
        "u-mix" if wrong => (
            "pub fn mix(a: i32) -> i32 {\n    (a as u32).wrapping_mul(31).wrapping_add(8) as \
             i32\n}\n",
            "#[no_mangle]\npub extern \"C\" fn mix(a: i32) -> i32 {\n    crate::logic::mix(a)\n}\n",
        ),
        "u-mix" => (
            "pub fn mix(a: i32) -> i32 {\n    (a as u32).wrapping_mul(31).wrapping_add(7) as \
             i32\n}\n",
            "#[no_mangle]\npub extern \"C\" fn mix(a: i32) -> i32 {\n    crate::logic::mix(a)\n}\n",
        ),
        "u-fold" => (
            "pub fn fold(n: i32, mix: impl Fn(i32) -> i32) -> i32 {\n    let mut s: u32 = 0;\n    \
             let mut i = 0;\n    while i < n {\n        s = s.wrapping_add((mix(i) as u32) ^ (i \
             as u32));\n        i += 1;\n    }\n    (s % 100000) as i32\n}\n",
            "extern \"C\" {\n    fn mix(a: i32) -> i32;\n}\n\n#[no_mangle]\npub extern \"C\" fn \
             fold(n: i32) -> i32 {\n    crate::logic::fold(n, |a| unsafe { mix(a) })\n}\n",
        ),
        "u-twist" => (
            "pub fn twist(a: i32) -> i32 {\n    a ^ (a >> 3)\n}\n",
            "#[no_mangle]\npub extern \"C\" fn twist(a: i32) -> i32 {\n    \
             crate::logic::twist(a)\n}\n",
        ),
        "u-main" => (
            "//! The program's safe part.\n/// How many bytes the file at `path` holds; `None` \
             when it cannot be read.\npub fn count_bytes(path: &std::ffi::OsStr) -> Option<i32> \
             {\n    std::fs::read(path).ok().map(|bytes| bytes.len() as i32)\n}\n",
            "use std::ffi::{c_char, c_int, CStr, OsStr};\nuse std::io::Write;\nuse \
             std::os::unix::ffi::OsStrExt;\n\nextern \"C\" {\n    fn fold(n: c_int) -> c_int;\n    \
             fn twist(a: c_int) -> c_int;\n}\n\n/// The program's start, as the C's.\n#[no_mangle]\n\
             pub unsafe extern \"C\" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {\n    \
             if argc <= 2 {\n        return 2;\n    }\n    let path = CStr::from_ptr(*argv.add(2));\n    \
             let Some(count) = crate::logic::count_bytes(OsStr::from_bytes(path.to_bytes())) else \
             {\n        return 2;\n    };\n    let line = format!(\"{} {}\\n\", fold(count % 50), \
             twist(count));\n    let mut out = std::io::stdout().lock();\n    if \
             out.write_all(line.as_bytes()).and_then(|()| out.flush()).is_err() {\n        return \
             1;\n    }\n    0\n}\n",
        ),
        other => panic!("no Rust for {other}"),
    }
}

/// How the test answers each piece's Rust.
#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Right,
    /// `mix` translated wrongly, every time.
    WrongMix,
    /// Every piece but `main` answered "cannot translate it".
    Blocked,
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
    for unit in ["u-mix", "u-fold", "u-twist", "u-main"] {
        let dir = units.join(unit).join("driver-traces");
        for key in unanswered(&dir) {
            let text = format!(
                "driver.c\n```c\n{}```\nRUHARNESS_END_OF_OUTPUT\n",
                driver(unit)
            );
            respond(&dir, &key, &text);
            n += 1;
        }
        let dir = units.join(unit).join("traces");
        for key in unanswered(&dir) {
            let text = if how == Answer::Blocked && unit != "u-main" {
                "<blocked>it reads the clock, which a test cannot pin</blocked>\n".to_string()
            } else {
                let (logic, ffi) = rust(unit, how == Answer::WrongMix);
                format!(
                    "src/logic.rs\n```rust\n{logic}```\nsrc/ffi.rs\n```rust\n{ffi}```\n\
                     RUHARNESS_END_OF_OUTPUT\n"
                )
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
    for unit in ["u-mix", "u-fold", "u-twist", "u-main"] {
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
    drive(first.path(), Answer::WrongMix);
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
    assert!(
        last.stderr.contains(
            "when one piece after another is not moved, the setup is the likelier cause: run \
             `harness doctor`"
        ),
        "{}",
        last.stderr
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
        &root.join("src/demo/mix.c"),
        "#include \"mix.h\"\nint mix(int a) { return a * 33; }\n",
    );
    let stale = run(root, &[]);
    assert_eq!(stale.code, 1, "{}{}", stale.stdout, stale.stderr);
    assert!(run_lines(&stale.stdout).is_empty(), "{}", stale.stdout);
    assert!(stale.stderr.contains("harness scan"), "{}", stale.stderr);
}
