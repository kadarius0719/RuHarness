//! A piece whose C starts a thread, from its test program to its accepted
//! Rust, when a result is not the same on every run (the zstd run of
//! 2026-12-21: a worker-thread piece accepted on a lucky run, then red about
//! one run in three, with no way on but asking the same question again):
//!
//! - an answer whose Rust varies is not accepted, and its repair question
//!   says on how many runs it differed, the same question however often the
//!   command is run again;
//! - a Rust accepted before the judge ran it more than once is out of date,
//!   by name; checked again it is red, and stays red;
//! - `harness migrate` on it asks for a repair told what varied, by itself,
//!   without `--retry`, and the answer takes its place;
//! - a test program that varies stops both, and `harness gen-driver` asks
//!   for its repair.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::{TempDir, Turns};
use harness_core::driver::DriverValidation;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: i32,
    said: String,
}

fn harness(root: &Path, args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .current_dir(root)
        .args(args)
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        said: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

fn ok(root: &Path, args: &[&str]) -> String {
    let r = harness(root, args);
    assert_eq!(r.code, 0, "{args:?}: {}", r.said);
    r.said
}

/// One worker adds. `work_seen` is what timing decides, stood in for by the
/// clock's microseconds: a test must not itself pass or fail by luck, and
/// twenty runs all agree less than once in a hundred thousand million times.
const WORK_C: &str = "#include <pthread.h>\n#include <time.h>\n#include \"work.h\"\n\
static int given;\nstatic int sum;\n\
static void* run(void* p) {\n  (void)p;\n  sum = given * 3 + 1;\n\
  for (int i = 0; i < 5; i++) sum += (given + i) * (i + 2);\n\
  if (given > 3) sum -= 7;\n  return 0;\n}\n\
int work_sum(int n) {\n  pthread_t worker;\n  given = n;\n\
  if (pthread_create(&worker, 0, run, 0) != 0) return -1;\n\
  pthread_join(worker, 0);\n  return sum;\n}\n\
int work_seen(void) {\n  struct timespec now;\n  clock_gettime(CLOCK_REALTIME, &now);\n\
  return (int)(now.tv_nsec / 1000 % 4);\n}\n";

const STEADY_DRIVER: &str = "#include <stdio.h>\n#include \"work.h\"\nint main(void) {\n\
  for (int i = -4; i < 9; i++) printf(\"sum %d = %d\\n\", i, work_sum(i));\n\
  int seen = work_seen();\n\
  printf(\"seen in range %d\\n\", seen >= 0 && seen < 4);\n  return 0;\n}\n";

const LOGIC: &str = "use std::sync::atomic::{AtomicI32, Ordering};\n\
use std::sync::Arc;\n\n\
/// The sum a worker works out.\n\
pub fn sum(n: i32) -> Option<i32> {\n    \
    let out = Arc::new(AtomicI32::new(0));\n    \
    let theirs = Arc::clone(&out);\n    \
    let worker = std::thread::Builder::new()\n        \
        .stack_size(1 << 18)\n        \
        .spawn(move || theirs.store(work(n), Ordering::SeqCst))\n        \
        .ok()?;\n    \
    worker.join().ok()?;\n    \
    Some(out.load(Ordering::SeqCst))\n}\n\n\
fn work(n: i32) -> i32 {\n    \
    let sum = (0..5).fold(n * 3 + 1, |sum, i| sum + (n + i) * (i + 2));\n    \
    if n > 3 {\n        sum - 7\n    } else {\n        sum\n    }\n}\n\n\
/// A number the clock decides.\n\
pub fn seen() -> i32 {\n    \
    std::time::SystemTime::now()\n        \
        .duration_since(std::time::UNIX_EPOCH)\n        \
        .map_or(0, |d| i32::try_from(d.subsec_micros() % 4).unwrap_or(0))\n}\n";

const FFI: &str = "use crate::logic;\n\n\
#[no_mangle]\npub extern \"C\" fn work_sum(n: i32) -> i32 {\n    logic::sum(n).unwrap_or(-1)\n}\n\n\
#[no_mangle]\npub extern \"C\" fn work_seen() -> i32 {\n    logic::seen()\n}\n";

/// The same Rust, one sum of which the clock decides: on one run in two.
/// Twenty runs then all agree twice in a million times. With one run in four
/// (`seen() == 0`) they all agreed three times in a thousand, and the full
/// checks of 2026-12-22 met it: a varying Rust came out green.
fn varying_logic() -> String {
    let varying = LOGIC.replace(
        "Some(out.load(Ordering::SeqCst))",
        "Some(out.load(Ordering::SeqCst) + i32::from(n == 5 && seen() < 2))",
    );
    assert_ne!(varying, LOGIC);
    varying
}

fn lay_out(root: &Path) {
    for (rel, text) in [
        (
            "harness.toml",
            "schema_version = 1\n\n[target]\nname = \"work\"\nsource_dir = \"src\"\n\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
        ),
        ("src/work.h", "int work_sum(int n);\nint work_seen(void);\n"),
        ("src/work.c", WORK_C),
        (
            "src/main.c",
            "#include <stdio.h>\n#include \"work.h\"\n\
             int main(void) { printf(\"%d %d\\n\", work_sum(2), work_seen() < 4); return 0; }\n",
        ),
    ] {
        common::write(&root.join(rel), text);
    }
}

const ASKED: [&str; 3] = ["--target=.", "--provider=external", "--model=fixture-model"];

fn ask(root: &Path, command: &[&str]) -> Run {
    let mut args = command.to_vec();
    args.extend(ASKED);
    harness(root, &args)
}

/// The one unanswered question in `dir`.
fn question(dir: &Path) -> (PathBuf, String) {
    let mut waiting: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".request.json"))
        .filter(|p| !Path::new(&p.to_string_lossy().replace(".request.", ".response.")).exists())
        .collect();
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    let path = waiting.remove(0);
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    (path, json["user"].as_str().unwrap().to_string())
}

/// Answer `question` with `files` (path, language, text).
fn answer(question: &Path, files: &[(&str, &str, &str)]) {
    let mut text = String::new();
    for (path, lang, body) in files {
        text.push_str(&format!("{path}\n```{lang}\n{body}```\n"));
    }
    text.push_str("RUHARNESS_END_OF_OUTPUT\n");
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    let to = question
        .to_string_lossy()
        .replace(".request.", ".response.");
    std::fs::write(to, serde_json::to_string_pretty(&body).unwrap()).unwrap();
}

fn answer_rust(question: &Path, logic: &str) {
    answer(
        question,
        &[("src/logic.rs", "rust", logic), ("src/ffi.rs", "rust", FFI)],
    );
}

fn edit_json(path: &Path, change: impl Fn(&mut serde_json::Value)) {
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    change(&mut json);
    std::fs::write(path, serde_json::to_string_pretty(&json).unwrap() + "\n").unwrap();
}

/// A project with the test program of `u-work` accepted.
fn with_a_test_program(tag: &str) -> TempDir {
    with_a_test_program_of(tag, WORK_C)
}

/// The same with `c` as the piece's C.
fn with_a_test_program_of(tag: &str, c: &str) -> TempDir {
    let tmp = TempDir::new(tag);
    let root = tmp.path();
    lay_out(root);
    common::write(&root.join("src/work.c"), c);
    ok(root, &["--adopt", "scan", "--target", "."]);
    ok(root, &["plan", "--target", "."]);
    let r = ask(root, &["gen-driver", "u-work"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    let (asked, _) = question(&root.join("migration/units/u-work/driver-traces"));
    answer(&asked, &[("driver.c", "c", STEADY_DRIVER)]);
    let r = ask(root, &["gen-driver", "u-work"]);
    assert_eq!(r.code, 0, "{}", r.said);
    tmp
}

const RUST_VARIES: &str = "the Rust does not give the same result on every run: ";

#[test]
fn a_rust_that_varies_is_never_accepted_and_leads_to_a_repair_told_so() {
    let tmp = with_a_test_program("cli-threads-rust");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let traces = unit.join("traces");
    assert!(ask(root, &["migrate", "u-work"])
        .said
        .contains("awaiting response"));
    let (asked, _) = question(&traces);
    answer_rust(&asked, &varying_logic());

    // The answer varies: not accepted, and the repair question says so.
    let r = ask(root, &["migrate", "u-work"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    let (repair, user) = question(&traces);
    for words in [
        RUST_VARIES,
        " of 20 runs did not match the C, and the other ",
        "which points at timing between threads",
        "look for work that is done, counted, handed over, waited for or given back in another \
         order than the C does it",
    ] {
        assert!(user.contains(words), "no {words:?} in:\n{user}");
    }
    // Run again, the count comes out otherwise; the question is the same.
    let r = ask(root, &["migrate", "u-work"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    assert_eq!(question(&traces).0, repair);

    // The same answer as a harness that ran it once took it on a lucky day:
    // a green try, accepted, its files in place.
    let tries: Vec<PathBuf> = std::fs::read_dir(unit.join("attempts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(tries.len(), 1, "{tries:?}");
    let lucky = &tries[0];
    edit_json(&lucky.join("attempt.json"), |a| {
        a["outcome"] = "green".into();
        a["promoted"] = true.into();
        a["turns"].as_array_mut().unwrap().truncate(1);
        a["turns"][0]["result"] = "green".into();
    });
    std::fs::remove_file(lucky.join("varied.json")).unwrap();
    std::fs::remove_file(&repair).unwrap();
    let plan_path = root.join("migration/plan.toml");
    let plan = harness_core::Plan::load(&plan_path).unwrap();
    let krate = unit.join(
        plan.unit("u-work")
            .unwrap()
            .oracle_param_str("rust_crate")
            .unwrap(),
    );
    let mut files = vec!["Cargo.toml".to_string(), "Cargo.lock".to_string()];
    for entry in std::fs::read_dir(lucky.join("candidate/src")).unwrap() {
        files.push(format!(
            "src/{}",
            entry.unwrap().file_name().to_string_lossy()
        ));
    }
    for file in files {
        let text = std::fs::read_to_string(lucky.join("candidate").join(&file)).unwrap();
        common::write(&krate.join(&file), &text);
    }
    let digest = harness_core::attempts::unit_crate_digest(
        &harness_core::ledger::Ledger::new(root.to_path_buf()),
        plan.unit("u-work").unwrap(),
    )
    .unwrap();
    edit_json(&lucky.join("attempt.json"), |a| {
        a["candidate_digest"] = digest.clone().unwrap().into();
    });
    harness_core::plan::set_status(
        &plan_path,
        "u-work",
        harness_core::plan::UnitStatus::Verified,
    )
    .unwrap();

    // `migrate` re-verifies the try, finds that it varies, and asks for its
    // repair at once: no `--retry`, no word of a record that does not match.
    let r = ask(root, &["migrate", "u-work"]);
    assert!(
        r.said
            .contains("its result is not the same on every run, so a repair is asked for")
            && r.said.contains("awaiting response")
            && !r.said.contains("does not reproduce")
            && !r.said.contains("--retry"),
        "{}",
        r.said
    );
    let (repair, user) = question(&traces);
    for words in ["[GUIDANCE]\n", RUST_VARIES, "seen() < 2"] {
        assert!(user.contains(words), "no {words:?} in:\n{user}");
    }

    // Checked where it lives: red, with the count and what to run next.
    let r = harness(root, &["verify", "u-work", "--target", "."]);
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(
        r.said.contains(RUST_VARIES)
            && r.said.contains("demoted verified -> in-progress")
            && r.said.contains("harness migrate u-work"),
        "{}",
        r.said
    );
    // And the same repair goes on, in the words it was asked in.
    // `--retry`, which `harness run` and the cockpit pass, too.
    for command in [
        &["migrate", "u-work"][..],
        &["migrate", "u-work", "--retry"],
    ] {
        let r = ask(root, command);
        assert!(r.said.contains("going on with a-"), "{}", r.said);
        assert_eq!(question(&traces).0, repair);
    }

    // Answered with a Rust that does not vary: accepted in its place, and
    // the command, run again, stands by it.
    answer_rust(&repair, LOGIC);
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(r.said.contains("promoted and verified"), "{}", r.said);
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(!r.said.contains("awaiting"), "{}", r.said);

    // A check that saw a result vary is not taken back by one that did not.
    let latest = unit.join("oracle-latest.json");
    edit_json(&latest, |v| {
        v["green"] = false.into();
        for c in v["checks"].as_array_mut().unwrap() {
            if c["name"] == "differential-driver" {
                c["passed"] = false.into();
                c["detail"] = format!("{RUST_VARIES}1 of 20 runs did not match the C").into();
            }
        }
    });
    for _ in 0..2 {
        let r = harness(root, &["verify", "u-work", "--target", "."]);
        assert_eq!(r.code, 10, "{}", r.said);
        assert!(
            r.said.contains("One steady check does not take that back")
                && r.said.contains("1 of 20 runs did not match the C"),
            "{}",
            r.said
        );
    }
    let plan = std::fs::read_to_string(&plan_path).unwrap();
    assert!(plan.contains("status = \"in-progress\""), "{plan}");
}

/// A red try whose Rust was seen to vary, its answer handed off: running its
/// command again judges that answer no more, and says so with the way on,
/// `--retry` too.
#[test]
fn a_red_try_seen_to_vary_names_the_way_on() {
    let tmp = with_a_test_program("cli-threads-held");
    let root = tmp.path();
    let traces = root.join("migration/units/u-work/traces");
    let config = root.join("harness.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text + "\n[llm.migrate]\nmax_repairs = 0\n").unwrap();
    ask(root, &["migrate", "u-work"]);
    let (asked, _) = question(&traces);
    answer_rust(&asked, &varying_logic());
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(!r.said.contains("is not judged again"), "{}", r.said);
    for command in [
        &["migrate", "u-work"][..],
        &["migrate", "u-work", "--retry"],
    ] {
        let r = ask(root, command);
        assert_eq!(r.code, 10, "{}", r.said);
        assert!(
            r.said
                .contains("migrate: this reply is not judged again: a check of the same files saw")
                && r.said
                    .contains("Ask for a change with `harness migrate u-work --from=a-")
                && r.said.contains(" --steer=\"what to change\" --provider "),
            "{}",
            r.said
        );
    }
    let entry = std::fs::read_dir(traces.with_file_name("attempts"))
        .unwrap()
        .next();
    let id = entry.unwrap().unwrap().file_name();
    let from = format!("--from={}", id.to_str().unwrap());
    let steer = ["migrate", "u-work", &from, "--steer=what to change"];
    let r = ask(root, &steer);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
}

/// `harness promote` puts a finished try in its place on one more check: what
/// a check of the try saw vary, and what its repair was asked for because of,
/// still counts then.
#[test]
fn a_try_seen_to_vary_is_not_put_in_place_by_its_own_command() {
    let tmp = with_a_test_program("cli-threads-promote");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    ask(root, &["migrate", "u-work"]);
    let (asked, _) = question(&unit.join("traces"));
    answer_rust(&asked, LOGIC);
    let r = ask(root, &["migrate", "u-work", "--no-promote"]);
    assert_eq!(r.code, 0, "{}", r.said);
    let entry = std::fs::read_dir(unit.join("attempts")).unwrap().next();
    let attempt = entry.unwrap().unwrap().path();
    let id = attempt.file_name().unwrap().to_str().unwrap().to_string();
    let record = std::fs::read_to_string(attempt.join("attempt.json")).unwrap();
    let record: serde_json::Value = serde_json::from_str(&record).unwrap();
    let words = format!("{RUST_VARIES}1 of 20 runs did not match the C");

    // As a check of the same files left it, another one of whose checks
    // failed before the one that varied; then as the repair asked for because
    // of one did.
    let varied = attempt.join("varied.json");
    let kept = serde_json::json!({"turns": [{
        "response_hash": record["turns"][0]["response_hash"],
        "class": "oracle",
        "evidence": format!(
            "check `whole-program` failed:\n| timed out after 60s\n\
             check `differential-driver` failed:\n| {words}\n"
        ),
    }]});
    std::fs::write(&varied, kept.to_string()).unwrap();
    let repair = attempt.with_file_name("a-00000000000a");
    let promote = ["promote", "u-work", id.as_str(), "--target", "."];
    for by_a_repair in [false, true] {
        if by_a_repair {
            std::fs::remove_file(&varied).unwrap();
            std::fs::create_dir_all(&repair).unwrap();
            let mut of = record.clone();
            of["id"] = "a-00000000000a".into();
            of["outcome"] = "red".into();
            of["promoted"] = false.into();
            of["seeded_from"] = id.clone().into();
            of["note_by"] = "varies".into();
            of["steer_note"] =
                format!("It varies.\nThe judge said:\ndifferential-driver: {words}\n").into();
            std::fs::write(repair.join("attempt.json"), of.to_string()).unwrap();
        }
        let r = harness(root, &promote);
        assert_ne!(r.code, 0, "{}", r.said);
        assert!(
            r.said.contains("1 of 20 runs did not match the C") && r.said.contains("rolled back"),
            "{}",
            r.said
        );
    }
    // Neither is left, as when that repair is dropped: the piece's own list
    // of what was seen to vary refuses it, and so does a check of it once it
    // is in place.
    std::fs::remove_file(repair.join("attempt.json")).unwrap();
    std::fs::remove_dir(&repair).unwrap();
    let list = unit.join("rust-found-to-vary.jsonl");
    let verdict = harness_core::Verdict::load(&attempt.join("attempt-verdict.json")).unwrap();
    let line = serde_json::json!({
        "files": harness_core::rust_varied::files_digest(LOGIC, FFI),
        "inputs": verdict.inputs.judged_by(),
        "check": "differential-driver",
        "detail": words,
        "on": "2026-12-22",
    });
    std::fs::write(&list, format!("{line}\n")).unwrap();
    let r = harness(root, &promote);
    assert!(
        r.code != 0
            && r.said.contains("1 of 20 runs did not match the C")
            && r.said.contains("rolled back"),
        "{}",
        r.said
    );
    std::fs::remove_file(&list).unwrap();
    let r = harness(root, &promote);
    assert_eq!(r.code, 0, "{}", r.said);
    std::fs::write(&list, format!("{line}\n")).unwrap();
    let r = harness(root, &["verify", "u-work", "--target", "."]);
    assert!(
        r.code == 10 && r.said.contains("One steady check does not take that back"),
        "{}",
        r.said
    );
}

/// A green check made on single runs is out of date by name, and one
/// command makes it again; the piece holding `main` has none to make.
#[test]
fn a_threaded_piece_checked_on_single_runs_is_checked_again_without_a_model() {
    let tmp = with_a_test_program("cli-threads-once");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    ask(root, &["migrate", "u-work"]);
    answer_rust(&question(&unit.join("traces")).0, LOGIC);
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 0, "{}", r.said);
    let status = || ok(root, &["state", "status", "--target", "."]);
    assert!(status().contains("verdict=green (fresh)"), "{}", status());

    edit_json(&unit.join("oracle-latest.json"), |v| {
        let entries = v["inputs"]["toolchain"].as_array_mut().unwrap();
        let before = entries.len();
        entries.retain(|t| !t.as_str().unwrap().starts_with("threads: "));
        assert_eq!(entries.len(), before - 1);
    });
    let said = status();
    assert!(
        said.contains("its test program runs threads and was run only once")
            && said.contains("harness verify u-work"),
        "{said}"
    );
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(status().contains("verdict=green (fresh)"), "{}", status());

    // A new test program accepted for the piece, now in Rust: the command
    // names what comes next, the status line says what happened and the same
    // command, and `verify --behind` takes the piece by itself.
    let stronger = |root| {
        harness(
            root,
            &[
                "gen-driver",
                "u-work",
                "--promote",
                "--target",
                ".",
                "--provider",
                "external",
                "--model",
                "another",
            ],
        )
    };
    let r = stronger(root);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    let longer = STEADY_DRIVER.replace("i < 9", "i < 11");
    answer(
        &question(&unit.join("driver-traces")).0,
        &[("driver.c", "c", &longer)],
    );
    let r = stronger(root);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(
        r.said.contains(
            "gen-driver: u-work is in Rust, and its Rust was checked with the test program this \
             one replaces; next, `harness verify u-work"
        ),
        "{}",
        r.said
    );
    // The same text recorded anew, its record having gone out of date: nothing
    // was replaced, and the Rust was checked with it already.
    let record = unit.join("driver-validation.json");
    let good = std::fs::read(&record).unwrap();
    edit_json(&record, |v| {
        v["inputs"]["unit_source"] = "blake3:other".into()
    });
    let plain = [
        "gen-driver",
        "u-work",
        "--target=.",
        "--provider=external",
        "--model=third",
    ];
    let r = harness(root, &plain);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    answer(
        &question(&unit.join("driver-traces")).0,
        &[("driver.c", "c", &longer)],
    );
    let r = harness(root, &plain);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(
        r.said.contains("gen-driver: promoted ") && !r.said.contains("replaces"),
        "{}",
        r.said
    );
    std::fs::write(&record, good).unwrap();
    let said = status();
    assert!(
        said.contains(
            "verdict=green (out of date: its test program was replaced since it was last \
             checked)  << `harness verify u-work` checks it again"
        ) && !said.contains("CONTRADICTION"),
        "{said}"
    );
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(
        r.said.contains(
            "verify: u-work (1 of 1)\nverify: taken because its test program was replaced since \
             it was last checked\n"
        ),
        "{}",
        r.said
    );
    assert!(status().contains("verdict=green (fresh)"), "{}", status());
}

/// What the commands say of a test program known to vary on the files in
/// place: a new one comes next, and no measure is made of it.
fn known_to_vary(root: &Path) {
    let said = ok(root, &["state", "status", "--target", "."]);
    assert!(
        said.contains("it does not print the same on every run; `harness gen-driver u-work"),
        "{said}"
    );
    let list = ask(root, &["run", "--list"]).said;
    assert!(list.contains("u-work — a new test program"), "{list}");
    let r = harness(
        root,
        &["gen-driver", "u-work", "--measure-again", "--target", "."],
    );
    assert!(
        r.code == 10
            && r.said
                .contains("was found not to print the same on every run")
            && !r.said.contains("checking the driver"),
        "{}",
        r.said
    );
    let r = ask(root, &["migrate", "u-work"]);
    assert!(
        r.code == 1
            && r.said
                .contains("no Rust can be judged by it: mend the test program first"),
        "{}",
        r.said
    );
}

/// The lines of the list of what was found to vary.
fn found(unit: &Path) -> Vec<String> {
    std::fs::read_to_string(unit.join("found-to-vary.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// What varied once varies for good, whatever was measured of other texts in
/// between: an edit that is undone brings back a text both records have
/// forgotten.
#[test]
fn an_edit_that_is_undone_brings_back_what_was_found_to_vary() {
    let tmp = with_a_test_program("cli-threads-undone");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let driver = unit.join("driver.c");
    let varying = STEADY_DRIVER.replace("return 0;", "printf(\"seen %d\\n\", seen);\n  return 0;");
    let measure = || {
        harness(
            root,
            &["gen-driver", "u-work", "--measure-again", "--target", "."],
        )
    };
    assert_eq!(found(&unit), Vec::<String>::new());
    std::fs::write(&driver, &varying).unwrap();
    assert_eq!(measure().code, 10);
    let first = found(&unit);
    assert_eq!(first.len(), 1, "{first:?}");

    // Edited, it still varies; the edit is undone.
    std::fs::write(&driver, varying.replace("i < 9", "i < 10")).unwrap();
    assert_eq!(measure().code, 10);
    std::fs::write(&driver, &varying).unwrap();
    known_to_vary(root);
    let both = found(&unit);
    assert!(both.len() == 2 && both[0] == first[0], "{both:?}");

    // Edited, it passes, and both records say so; the edit is undone.
    std::fs::write(&driver, STEADY_DRIVER).unwrap();
    let r = measure();
    assert_eq!(r.code, 0, "{}", r.said);
    std::fs::write(&driver, &varying).unwrap();
    known_to_vary(root);
    assert_eq!(found(&unit), both);

    // The same of the C: mended and measured, and then as it was.
    std::fs::write(&driver, STEADY_DRIVER).unwrap();
    let c_and_plan = |c: &str| {
        common::write(&root.join("src/work.c"), c);
        ok(root, &["scan", "--target", "."]);
        ok(root, &["plan", "--target", "."]);
    };
    let of_this_text = first[0].replace(
        &harness_core::hash::bytes_hash(varying.as_bytes()),
        &harness_core::hash::bytes_hash(STEADY_DRIVER.as_bytes()),
    );
    std::fs::write(
        unit.join("found-to-vary.jsonl"),
        format!("{}\n{of_this_text}\n", both.join("\n")),
    )
    .unwrap();
    c_and_plan(&WORK_C.replace("given * 3 + 1", "given * 3 + 2"));
    let r = measure();
    assert_eq!(r.code, 0, "{}", r.said);
    c_and_plan(WORK_C);
    known_to_vary(root);

    // `run` asks for a new one by itself, and measures nothing.
    let r = ask(root, &["run"]);
    assert!(
        r.said.contains("awaiting response") && !r.said.contains("measured again"),
        "{}",
        r.said
    );
}

/// A list that cannot be read stops what would go by it, before a model is
/// asked, and every command says how to put it right. A record that cannot
/// be read stops no measure, but what it had found is not lost in silence.
#[test]
fn what_cannot_be_read_of_earlier_findings_is_said() {
    let tmp = with_a_test_program("cli-threads-unreadable");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let list = unit.join("found-to-vary.jsonl");
    std::fs::write(&list, "{\n").unwrap();
    let measure = ["gen-driver", "u-work", "--measure-again", "--target", "."];
    for r in [
        ask(root, &["migrate", "u-work"]),
        ask(root, &["gen-driver", "u-work", "--promote"]),
        harness(root, &measure),
    ] {
        assert!(
            r.code == 1
                && r.said
                    .contains("was once found not to print the same on every run cannot be")
                && r.said.contains("found-to-vary.jsonl")
                && r.said.contains("Put that file back as it was (git)")
                && !r.said.contains("awaiting"),
            "{}",
            r.said
        );
    }
    std::fs::remove_file(&list).unwrap();
    let lost = "what an earlier check had found of u-work's test program could not be read";
    std::fs::remove_file(unit.join("driver-measure.json")).ok();
    let said = ok(root, &measure);
    assert!(!said.contains(lost), "no file has nothing to say: {said}");
    std::fs::write(unit.join("driver-validation.json"), "{\n").unwrap();
    let said = ok(root, &measure);
    assert_eq!(said.matches(lost).count(), 1, "{said}");
    assert!(!ok(root, &measure).contains(lost));
}

/// The same piece without a thread: its test program is run a few times, not
/// many, and its check says what it found in other words.
const PLAIN_C: &str = "#include \"work.h\"\nstatic int last;\n\
int work_sum(int n) {\n  int sum = n * 3 + 1;\n  last = n;\n\
  for (int i = 0; i < 5; i++) sum += (n + i) * (i + 2);\n\
  if (n > 3) sum -= 7;\n  return sum;\n}\n\
int work_seen(void) { return last; }\n";

/// What varies is known of a piece without threads too: a test program that
/// prints an address is on the list, and the edit that brings it back brings
/// that back.
#[test]
fn what_varies_without_a_thread_is_known_for_good_too() {
    let tmp = with_a_test_program_of("cli-no-threads-undone", PLAIN_C);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let driver = unit.join("driver.c");
    let measure = || {
        harness(
            root,
            &["gen-driver", "u-work", "--measure-again", "--target", "."],
        )
    };
    let varying = STEADY_DRIVER.replace(
        "return 0;",
        "printf(\"at %lu\\n\", (unsigned long)&seen);\n  return 0;",
    );
    std::fs::write(&driver, &varying).unwrap();
    let r = measure();
    assert_eq!(r.code, 10, "{}", r.said);
    let list = found(&unit);
    assert!(
        list.len() == 1 && list[0].contains("\"run 2 printed something else than run 1"),
        "{list:?}\n{}",
        r.said
    );
    std::fs::write(&driver, STEADY_DRIVER).unwrap();
    let r = measure();
    assert_eq!(r.code, 0, "{}", r.said);
    std::fs::write(&driver, &varying).unwrap();
    known_to_vary(root);
    assert_eq!(found(&unit), list);
}

/// A text a model hands back is held to the same list, whether it is the one
/// in place or not, and what is found of it is added there.
#[test]
fn a_text_that_varied_once_is_not_taken_from_a_model_either() {
    let tmp = with_a_test_program("cli-threads-handed-back");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let traces = unit.join("driver-traces");
    let varying = STEADY_DRIVER.replace("return 0;", "printf(\"seen %d\\n\", seen);\n  return 0;");
    let again = ["gen-driver", "u-work", "--promote", "--retry"];
    assert!(ask(root, &again).said.contains("awaiting response"));
    answer(&question(&traces).0, &[("driver.c", "c", &varying)]);
    let r = ask(root, &again);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    let list = found(&unit);
    let of = |text: &str| harness_core::hash::bytes_hash(text.as_bytes());
    assert!(
        list.len() == 1 && list[0].contains(&of(&varying)),
        "{list:?}"
    );

    // One that passes today and was found to vary once: by the list alone.
    let lucky = STEADY_DRIVER.replace("i < 9", "i < 12");
    std::fs::write(
        unit.join("found-to-vary.jsonl"),
        format!(
            "{}\n{}\n",
            list[0],
            list[0].replace(&of(&varying), &of(&lucky))
        ),
    )
    .unwrap();
    answer(&question(&traces).0, &[("driver.c", "c", &lucky)]);
    let r = ask(root, &again);
    assert!(
        r.said
            .contains("this is an earlier test program of this piece, word for word")
            && r.said.contains("awaiting response"),
        "{}",
        r.said
    );
    assert_eq!(
        std::fs::read_to_string(unit.join("driver.c")).unwrap(),
        STEADY_DRIVER
    );
    let (_, user) = question(&traces);
    assert!(user.contains("The first difference: at line"), "{user}");
}

/// A project whose runs may take [`TIME_LIMIT`], with a test program that
/// counts, and a file outside it: while that file is there ([`busy`]),
/// `in_sum` runs once at the start of `work_sum`, with `TURN;` for a wait for
/// this run's turn and `THE_PIPE` for the path of the pipe it waits at. No digest knows of the file: it stands in for a busy
/// machine.
fn busy_when_told(tag: &str, in_sum: &str) -> (TempDir, Turns) {
    let tmp = with_a_test_program(tag);
    let root = tmp.path();
    let turns = Turns::new(tag);
    let in_sum = (in_sum.replace("TURN;", &turns.c()))
        .replace("THE_PIPE", turns.dir().join("turns").to_str().unwrap());
    let toml = root.join("harness.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    common::write(&toml, &format!("{text}timeout_secs = {TIME_LIMIT}\n"));
    let c = format!(
        "#if __has_include(\"{0}\")\n#include <fcntl.h>\n#include <stdio.h>\n#include <unistd.h>\n\
         static void busy(void) {{\n  static int once;\n  if (once) return;\n  once = 1;\n  \
         {in_sum}\n}}\n#else\nstatic void busy(void) {{}}\n#endif\n{1}",
        turns.dir().join("busy").display(),
        WORK_C.replace("  pthread_t worker;\n", "  pthread_t worker;\n  busy();\n"),
    );
    common::write(&root.join("src/work.c"), &c);
    ok(root, &["scan", "--target", "."]);
    ok(root, &["plan", "--target", "."]);
    let r = measured_again(root);
    assert_eq!(r.code, 0, "{}", r.said);
    (tmp, turns)
}

/// The time limit of one run in these tests, in seconds: what a run that is
/// to end, or a compiler, has at the most, so a machine slower than that
/// fails the test wrongly. It cannot be without one, since a run that never
/// ends is what the tests are about, and each of those takes it whole.
const TIME_LIMIT: u32 = 20;
const NEVER_ENDS: &str = "for (;;) sleep(1);";

/// C that goes on in as many runs as were told to ([`Turns::say`]), whichever
/// they are, and never in another.
const WAITS_FOR_ITS_TURN: &str = "TURN;";

/// The machine is busy from now on.
fn busy(turns: &Turns) {
    std::fs::write(turns.dir().join("busy"), "").unwrap();
}

/// The machine is no longer busy.
fn calm(turns: &Turns) {
    std::fs::remove_file(turns.dir().join("busy")).unwrap();
}

fn measured_again(root: &Path) -> Run {
    harness(
        root,
        &["gen-driver", "u-work", "--measure-again", "--target", "."],
    )
}

/// What the records of the piece hold: its check, its newest measure, and
/// what was found to vary.
fn records(unit: &Path) -> [Option<Vec<u8>>; 3] {
    [
        "driver-validation.json",
        "driver-measure.json",
        "found-to-vary.jsonl",
    ]
    .map(|name| std::fs::read(unit.join(name)).ok())
}

/// The first measure whose runs do not end: a note, said as one, and every
/// record as it was.
fn first_time_a_note(root: &Path, what: &str) {
    let unit = root.join("migration/units/u-work");
    let before = records(&unit);
    let r = measured_again(root);
    assert_eq!(r.code, 1, "{}", r.said);
    let seen = format!("{what} did not end within {TIME_LIMIT} seconds");
    for words in [
        "the test program of `u-work` could not be measured: ",
        &seen,
        "A busy machine does that too",
        "`harness gen-driver u-work --measure-again` measures it again and asks no model",
        "a second time it counts as a result, unless a run is given longer until then",
    ] {
        assert!(r.said.contains(words), "{words}: {}", r.said);
    }
    assert!(records(&unit) == before, "nothing else is stored");
    assert!(unit.join("driver-not-measured.json").exists());
    let said = ok(root, &["state", "status", "--target", "."]);
    assert!(
        said.contains("test-program=measure-did-not-end(in its last measure (")
            && said.contains("its earlier check still counts; measure it again: `harness"),
        "{said}"
    );
}

/// Runs that do not end say nothing certain of a test program in place, since
/// a busy machine does that too: a note the first time. A measure that passes
/// takes it away.
#[test]
fn runs_that_do_not_end_are_a_note_the_first_time() {
    let (tmp, turns) = busy_when_told("cli-threads-busy", NEVER_ENDS);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    busy(&turns);
    first_time_a_note(root, "1 of 1 run");
    calm(&turns);
    let r = measured_again(root);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(!unit.join("driver-not-measured.json").exists());
    assert!(DriverValidation::load(&unit.join("driver-measure.json"))
        .is_ok_and(|measure| measure.green));
    let said = ok(root, &["state", "status", "--target", "."]);
    assert!(!said.contains("test-program="), "{said}");
}

/// The second time, on the same files, it is the result it is.
#[test]
fn runs_that_never_end_are_a_result_the_second_time() {
    let (tmp, turns) = busy_when_told("cli-threads-never", NEVER_ENDS);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    busy(&turns);
    first_time_a_note(root, "1 of 1 run");
    let [record, ..] = records(&unit);
    let r = measured_again(root);
    calm(&turns);
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(
        r.said.contains("it counts as a result now")
            && r.said
                .contains("the test program did not pass: determinism"),
        "{}",
        r.said
    );
    let measure = DriverValidation::load(&unit.join("driver-measure.json")).unwrap();
    assert!(!measure.green && measure.checks[3].detail.contains("timed out after"));
    // Its runs all ended alike: nothing varied, and its earlier record is
    // what it was, as after any measure that does not pass.
    assert_eq!(records(&unit)[0], record);
    assert_eq!(found(&unit), Vec::<String>::new());
}

/// A compiler that a busy machine does not let end is no fault of the test
/// program either: the same note first, a result the second time.
#[test]
fn a_compiler_that_does_not_end_is_a_note_the_first_time() {
    // It reads the pipe, where nothing is said.
    let (tmp, turns) = busy_when_told("cli-threads-compiler", "\n#include \"THE_PIPE\"\n");
    let root = tmp.path();
    busy(&turns);
    first_time_a_note(root, "the compiler");
    let r = measured_again(root);
    calm(&turns);
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(
        r.said.contains("it counts as a result now")
            && r.said
                .contains("the test program did not pass: driver-build"),
        "{}",
        r.said
    );
}

/// Where threads run, one run that does not end beside others that do reads
/// as a result that varies: that too is a note first, and goes on the list of
/// what was found to vary only the second time.
#[test]
fn one_run_that_does_not_end_varies_only_the_second_time() {
    let (tmp, turns) = busy_when_told("cli-threads-one-run", WAITS_FOR_ITS_TURN);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    busy(&turns);
    turns.say("x");
    first_time_a_note(root, "1 of 2 runs");
    assert_eq!(found(&unit), Vec::<String>::new());
    turns.say("x");
    let r = measured_again(root);
    calm(&turns);
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(
        r.said.contains("it counts as a result now")
            && r.said
                .contains("the test program does not give the same result on every run"),
        "{}",
        r.said
    );
    assert_eq!(found(&unit).len(), 1);
    known_to_vary(root);

    // With more time for a run it holds no longer: the stop said so, and the
    // measure, which asks no model, says what holds now.
    assert!(r.said.contains("raise `timeout_secs`"), "{}", r.said);
    run_limit(root, TIME_LIMIT + 1);
    let r = measured_again(root);
    assert_eq!(r.code, 0, "{}", r.said);
    run_limit(root, TIME_LIMIT);
    let r = measured_again(root);
    assert!(
        r.code == 10 && r.said.contains("was found not to print the same"),
        "{}",
        r.said
    );
}

/// The time limit was raised between two measures whose runs did not end: the
/// second is a first time again, and nothing goes on the list for it.
#[test]
fn a_measure_after_the_limit_was_raised_is_a_first_time_again() {
    let (tmp, turns) = busy_when_told("cli-threads-raised", WAITS_FOR_ITS_TURN);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    busy(&turns);
    turns.say("x");
    first_time_a_note(root, "1 of 2 runs");
    run_limit(root, TIME_LIMIT + 1);
    for (code, listed) in [(1, 0), (10, 1)] {
        turns.say("x");
        let r = measured_again(root);
        assert_eq!(r.code, code, "{}", r.said);
        assert_eq!(found(&unit).len(), listed, "{}", r.said);
    }
    calm(&turns);
}

/// A run that ended and printed something else with the memory checker on, or
/// without optimisation, is a result at once, whatever became of the runs
/// beside it: no busy machine does that.
#[test]
fn a_print_that_differs_is_a_result_at_once_beside_a_run_that_does_not_end() {
    let checked = "\n#if defined(__SANITIZE_ADDRESS__)\n#define HERE 1\n\
         #elif defined(__has_feature)\n#if __has_feature(address_sanitizer)\n#define HERE 1\n\
         #endif\n#endif\n";
    let not_optimised = "\n#ifndef __OPTIMIZE__\n#define HERE 1\n#endif\n";
    let differs = harness_core::verdict::CHECKED_DIFFERS_LEAD_IN;
    for (tag, here, said) in [
        ("cli-threads-differs", checked, differs),
        (
            "cli-threads-differs-o0",
            not_optimised,
            "did not pass: opt-levels",
        ),
    ] {
        let in_sum =
            format!("{here}#ifdef HERE\n  {WAITS_FOR_ITS_TURN}\n  puts(\"other\");\n#endif\n");
        let (tmp, turns) = busy_when_told(tag, &in_sum);
        let root = tmp.path();
        let unit = root.join("migration/units/u-work");
        busy(&turns);
        turns.say("x");
        let r = measured_again(root);
        calm(&turns);
        assert_eq!(r.code, 10, "{}", r.said);
        assert!(
            r.said.contains(said)
                && !r.said.contains("could not be measured")
                && !r.said.contains("the same result on every run"),
            "{}",
            r.said
        );
        assert!(!unit.join("driver-not-measured.json").exists());
    }
}

/// While the Rust is judged, a run of the test program with the C that does
/// not end says nothing against the test program: `migrate` keeps the answer,
/// the same command judges it again, and no repair is asked for.
#[test]
fn a_run_of_the_c_that_does_not_end_leaves_the_answer_to_be_judged_again() {
    let (tmp, turns) = busy_when_told("cli-threads-judged-busy", WAITS_FOR_ITS_TURN);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    busy(&turns);
    turns.say("x");
    let r = rust_given(root);
    assert_eq!(r.code, 1, "{}", r.said);
    for words in [
        "the Rust of `u-work` could not be judged: a run of its test program with the C itself did \
         not end in time or could not be started. A busy machine does that too",
        "The same command judges it again",
        "gen-driver u-work --measure-again",
        "settles whether it is the test program, and asks no model",
        "no model was asked to repair it. `harness run ",
    ] {
        assert!(r.said.contains(words), "{words}: {}", r.said);
    }
    assert!(
        !r.said.contains("must be mended") && !r.said.contains("--promote"),
        "{}",
        r.said
    );
    assert_eq!(found(&unit), Vec::<String>::new());
    turns.say("x");
    let r = ask(root, &["run"]);
    assert!(
        r.said
            .contains("not moved — its Rust could not be judged yet, and is kept"),
        "{}",
        r.said
    );
    // The file stays, since the question says which files the C opens.
    turns.say(&"x".repeat(4000));
    let r = ask(root, &["migrate", "u-work"]);
    calm(&turns);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(!r.said.contains("awaiting response"), "{}", r.said);
}

/// The piece's list holds an accepted Rust and its repair, which was green
/// too: one command goes on from the first to a repair of the second, and
/// asks one question, with `--retry` as without it.
#[test]
fn rust_on_the_list_and_its_repair_are_repaired_with_one_question() {
    for retry in [false, true] {
        let tmp = with_a_test_program(&format!("cli-threads-rust-chain-{retry}"));
        let root = tmp.path();
        let unit = root.join("migration/units/u-work");
        let traces = unit.join("traces");
        let r = rust_given(root);
        assert_eq!(r.code, 0, "{}", r.said);
        let inputs = harness_core::Verdict::load(&unit.join("oracle-latest.json"))
            .unwrap()
            .inputs
            .judged_by();
        let mended = LOGIC.replace("/// The sum", "/// The very sum");
        let list = |texts: &[&str]| {
            let lines: String = (texts.iter())
                .map(|logic| {
                    let line = serde_json::json!({
                        "files": harness_core::rust_varied::files_digest(logic, FFI),
                        "inputs": inputs,
                        "check": "differential-driver",
                        "detail": format!("{RUST_VARIES}1 of 20 runs did not match the C"),
                        "on": "2026-12-22",
                    });
                    format!("{line}\n")
                })
                .collect();
            std::fs::write(unit.join("rust-found-to-vary.jsonl"), lines).unwrap();
        };
        list(&[LOGIC]);
        let r = ask(root, &["migrate", "u-work"]);
        assert!(r.said.contains("awaiting response"), "{}", r.said);
        answer_rust(&question(&traces).0, &mended);
        let r = ask(root, &["migrate", "u-work"]);
        assert_eq!(r.code, 0, "{}", r.said);

        list(&[LOGIC, &mended]);
        let mut command = vec!["migrate", "u-work"];
        command.extend(retry.then_some("--retry"));
        let r = ask(root, &command);
        // `question` finds one, so one was asked.
        let (_, user) = question(&traces);
        assert!(
            r.said.contains("awaiting response")
                && r.said.contains("so a repair is asked for")
                && user.contains("The very sum"),
            "{}\n{user}",
            r.said
        );
    }
}

/// A project whose runs may take [`TIME_LIMIT`] with a question for the Rust of
/// `u-work` out, and a Rust for it that waits for its turn while the machine
/// is [`busy`]: `x` lets it go on, `w` lets it go on and give a wrong sum, and
/// with any other letter it never ends.
fn rust_that_can_be_busy(tag: &str) -> (TempDir, Turns, String) {
    rust_that_can_be_busy_beside(tag, (WORK_C, "  given = n;\n"), LOGIC)
}

/// [`rust_that_can_be_busy`] beside the C `c`, where a file is opened after
/// `opens`, for the Rust `logic`.
fn rust_that_can_be_busy_beside(
    tag: &str,
    (c, opens): (&str, &str),
    logic: &str,
) -> (TempDir, Turns, String) {
    // The C opens a file, so that its Rust may.
    let c = format!(
        "#include <stdio.h>\n{}",
        c.replace(
            opens,
            &format!("{opens}  FILE* f = fopen(\"/nonexistent/f\", \"r\");\n  if (f) fclose(f);\n"),
        )
    );
    assert!(c.contains("fopen"));
    let tmp = with_a_test_program_of(tag, &c);
    run_limit(tmp.path(), TIME_LIMIT);
    let turns = Turns::new(tag);
    // A capability check lets a piece without threads name none.
    let never = if logic.contains("thread") {
        "std::thread::park()"
    } else {
        "std::hint::spin_loop()"
    };
    let waits = format!(
        "pub fn sum(n: i32) -> Option<i32> {{\n    \
         static ONCE: std::sync::Once = std::sync::Once::new();\n    \
         static WRONG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);\n    \
         ONCE.call_once(|| {{\n        \
         if std::fs::File::open({:?}).is_err() {{\n            return;\n        }}\n        \
         if let Ok(mut f) = std::fs::File::open({:?}) {{\n            \
         let mut got = [0u8; 1];\n            \
         let _ = std::io::Read::read(&mut f, &mut got);\n            \
         while got != *b\"x\" && got != *b\"w\" {{\n                \
         {never};\n            }}\n            \
         WRONG.store(got == *b\"w\", std::sync::atomic::Ordering::SeqCst);\n        \
         }}\n    }});\n    \
         if WRONG.load(std::sync::atomic::Ordering::SeqCst) {{\n        \
         return Some(1);\n    }}\n",
        turns.dir().join("busy").display().to_string(),
        turns.dir().join("turns").display().to_string()
    );
    let with_turns = logic.replace("pub fn sum(n: i32) -> Option<i32> {\n", &waits);
    assert_ne!(with_turns, logic);
    let r = ask(tmp.path(), &["migrate", "u-work"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    (tmp, turns, with_turns)
}

/// While the machine is busy, `command` runs: one run of the Rust in it goes
/// on, and no other ends. One that is cut off among others is made again
/// alone, and only that one counts.
fn cut_off_once(turns: &Turns, command: &dyn Fn() -> Run) -> Run {
    busy(turns);
    turns.say("x");
    let r = command();
    calm(turns);
    r
}

/// While the machine is busy, `command` runs: the first runs of the Rust in it
/// do what `first` says, one letter each, and every one after that goes on.
fn told(turns: &Turns, first: &str, command: &dyn Fn() -> Run) -> Run {
    busy(turns);
    turns.say(&format!("{first}{}", "x".repeat(400)));
    let r = command();
    calm(turns);
    turns.take_back();
    r
}

/// Give a run `secs` seconds.
fn run_limit(root: &Path, secs: u32) {
    let toml = root.join("harness.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    let text = text.split("timeout_secs").next().unwrap();
    common::write(&toml, &format!("{text}timeout_secs = {secs}\n"));
}

/// Of each finding in the list of the piece's Rust, whether it was seen twice.
fn marked(root: &Path) -> Vec<bool> {
    let list = root.join("migration/units/u-work/rust-found-to-vary.jsonl");
    (std::fs::read_to_string(list).unwrap_or_default().lines())
        .map(|line| line.contains("\"seen_twice\":true"))
        .collect()
}

/// Accepted Rust one run of which does not end while others match the C: a
/// busy machine does that too. The check is red that time, and says to check
/// again; no repair is asked for, and a pass takes it away. Twice in a row it
/// is what it says, for good, unless a run is given longer.
#[test]
fn accepted_rust_cut_off_once_is_checked_again_before_a_repair() {
    let (tmp, turns, logic) = rust_that_can_be_busy("cli-threads-rust-busy");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    answer_rust(&question(&unit.join("traces")).0, &logic);
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 0, "{}", r.said);

    let verify = || harness(root, &["verify", "u-work", "--target", "."]);
    let asks = "asks for a repair of the Rust, told what varied";
    let cut_off = || {
        let r = cut_off_once(&turns, &verify);
        assert_eq!(r.code, 10, "{}", r.said);
        r.said
    };
    // Twice, with a pass in between: each is a first time.
    for _ in 0..2 {
        let said = cut_off();
        assert!(
            said.contains("candidate run failed: timed out after")
                && said.contains("checks it again, best when the machine has little else to do")
                && !said.contains(asks),
            "{said}"
        );
        assert!(marked(root).is_empty());
        let said = ok(root, &["state", "status", "--target", "."]);
        assert!(
            said.contains("a run with its Rust did not end in time or could not be started")
                && said.contains("`harness verify u-work` checks it again and asks no model"),
            "{said}"
        );
        let r = verify();
        assert!(r.code == 0 && r.said.contains("GREEN"), "{}", r.said);
    }
    cut_off();
    // A run leaves it out, and names what costs nothing.
    let r = ask(root, &["run"]);
    assert!(
        r.said.contains("harness verify u-work")
            && r.said.contains("asks no model")
            && !r.said.contains("--retry"),
        "{}",
        r.said
    );
    // No model is asked for it either, and that check passes too.
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(!r.said.contains("awaiting"), "{}", r.said);

    cut_off();
    let said = cut_off();
    assert!(
        said.contains(asks) && said.contains("twice in a row") && said.contains("`timeout_secs`"),
        "{said}"
    );
    assert_eq!(marked(root), [true]);
    let r = verify();
    assert!(
        r.code == 10 && r.said.contains("or a run is given longer") && r.said.contains(asks),
        "{}",
        r.said
    );
    run_limit(root, TIME_LIMIT + 1);
    let r = verify();
    assert_eq!(r.code, 0, "{}", r.said);
    run_limit(root, TIME_LIMIT);
    assert_eq!(verify().code, 10);
    let r = ask(root, &["migrate", "u-work"]);
    assert!(
        r.said.contains("so a repair is asked for") && r.said.contains("awaiting response"),
        "{}",
        r.said
    );
}

/// A hand edit that was red only for runs that were cut off, twice in a row,
/// is recorded; given again it is refused, until a run is given longer.
#[test]
fn a_hand_edit_only_cut_off_is_judged_again_when_runs_get_longer() {
    let (tmp, turns, logic) = rust_that_can_be_busy("cli-threads-edit-busy");
    let root = tmp.path();
    let edit = root.join("edit");
    common::write(&edit.join("src/logic.rs"), &logic);
    common::write(&edit.join("src/ffi.rs"), FFI);
    let edit = edit.to_str().unwrap();
    let given = || harness(root, &["override", "u-work", edit, "--target", "."]);
    for recorded in [false, true] {
        let r = cut_off_once(&turns, &given);
        assert_ne!(r.code, 0, "{}", r.said);
        assert_eq!(
            r.said.contains("nothing was recorded"),
            !recorded,
            "{}",
            r.said
        );
    }
    let r = given();
    assert!(r.said.contains("nothing to record"), "{}", r.said);
    run_limit(root, TIME_LIMIT + 1);
    let r = given();
    assert!(
        r.code == 0 && r.said.contains("it is judged again") && r.said.contains("GREEN"),
        "{}",
        r.said
    );
    let r = given();
    assert!(
        r.code == 1 && r.said.contains("(green); nothing to record"),
        "{}",
        r.said
    );
}

/// The same of a new answer: `migrate` keeps it and asks nothing, and never
/// says it of the C, which ended. And of a green try that is put in its place: it is
/// rolled back, and the command that tries again asks no model.
#[test]
fn a_new_answer_or_a_try_put_in_place_that_is_cut_off_once_is_tried_again() {
    let (tmp, turns, logic) = rust_that_can_be_busy("cli-threads-new-busy");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    answer_rust(&question(&unit.join("traces")).0, &logic);
    let r = cut_off_once(&turns, &|| ask(root, &["migrate", "u-work"]));
    assert!(
        r.said.contains(
            "the Rust of `u-work` could not be judged yet: a run with this Rust did not end"
        ) && r.said.contains("no repair is asked for")
            && !r.said.contains("with the C itself")
            && !r.said.contains("awaiting"),
        "{}",
        r.said
    );
    let r = harness(root, &["state", "status", "--target", "."]);
    assert!(r.said.contains("is kept, not judged yet"), "{}", r.said);
    let r = ask(root, &["migrate", "u-work", "--no-promote"]);
    assert_eq!(r.code, 0, "{}", r.said);

    let tries = std::fs::read_dir(unit.join("attempts")).unwrap();
    let tries: Vec<String> = tries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let [id] = tries.as_slice() else {
        panic!("one try: {tries:?}")
    };
    let promote = || harness(root, &["promote", "u-work", id, "--target", "."]);
    let r = cut_off_once(&turns, &promote);
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(
        r.said.contains("rolled back")
            && r.said.contains(&format!("harness promote u-work {id}"))
            && r.said.contains("puts it in place and checks it again"),
        "{}",
        r.said
    );
    let r = promote();
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(marked(root).is_empty());
}

/// The first run of the Rust is cut off, and one after it ends with a wrong
/// sum. That one is certain, whichever came first: it is on the list, held for
/// good, and its repair is asked for at once.
#[test]
fn a_wrong_run_after_a_cut_off_one_counts_at_once() {
    let (tmp, turns, logic) = rust_that_can_be_busy("cli-threads-busy-then-wrong");
    let root = tmp.path();
    let traces = root.join("migration/units/u-work/traces");
    answer_rust(&question(&traces).0, &logic);
    let r = told(&turns, "nw", &|| ask(root, &["migrate", "u-work"]));
    assert!(
        r.said.contains("awaiting response") && !r.said.contains("could not be judged"),
        "{}",
        r.said
    );
    let (_, user) = question(&traces);
    assert!(
        user.contains(RUST_VARIES) && user.contains("One run that did not match: outputs differ"),
        "{user}"
    );
    // Certain, so it is not marked as seen twice.
    assert_eq!(marked(root), [false]);
    let notes = root.join("migration/units/u-work/rust-not-ended");
    assert!(!notes.exists(), "no first time is noted");
}

/// The Rust of [`PLAIN_C`].
const PLAIN_LOGIC: &str = "use std::sync::atomic::{AtomicI32, Ordering};\n\
/// The last number given.\nstatic LAST: AtomicI32 = AtomicI32::new(0);\n\
/// The sum for `n`.\npub fn sum(n: i32) -> Option<i32> {\n    \
LAST.store(n, Ordering::Relaxed);\n    \
let sum: i32 = n * 3 + 1 + (0..5).map(|i| (n + i) * (i + 2)).sum::<i32>();\n    \
Some(if n > 3 { sum - 7 } else { sum })\n}\n\
/// The last number given.\npub fn seen() -> i32 {\n    LAST.load(Ordering::Relaxed)\n}\n";

/// A piece that starts no thread: the first run of its Rust is cut off, and
/// the second matches the C. A first time like any other, whichever command
/// sees it: the answer is kept, a check of it in its place is red and names
/// itself, and no repair is asked for.
#[test]
fn without_threads_a_first_run_that_is_cut_off_is_a_first_time_too() {
    let c = (PLAIN_C, "  last = n;\n");
    let (tmp, turns, logic) = rust_that_can_be_busy_beside("cli-no-threads-busy", c, PLAIN_LOGIC);
    let root = tmp.path();
    answer_rust(
        &question(&root.join("migration/units/u-work/traces")).0,
        &logic,
    );
    let r = told(&turns, "n", &|| ask(root, &["migrate", "u-work"]));
    assert!(
        r.code == 1
            && r.said.contains("could not be judged yet")
            && r.said.contains("candidate run failed: timed out after")
            && !r.said.contains("awaiting"),
        "{}",
        r.said
    );
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 0, "{}", r.said);
    let verify = || harness(root, &["verify", "u-work", "--target", "."]);
    let r = told(&turns, "n", &verify);
    assert!(
        r.code == 10
            && r.said.contains("checks it again, best when the machine")
            && !r.said.contains("asks for a repair"),
        "{}",
        r.said
    );
    assert!(marked(root).is_empty());
    let r = verify();
    assert_eq!(r.code, 0, "{}", r.said);
}

/// The C with the memory checker, in `busy_when_told`'s words: goes on in as
/// many runs as were told to, and never in another.
fn waits_when_checked() -> String {
    format!(
        "\n#if defined(__SANITIZE_ADDRESS__)\n#define HERE 1\n#elif defined(__has_feature)\n#if \
         __has_feature(address_sanitizer)\n#define HERE 1\n#endif\n#endif\n#ifdef HERE\n  \
         {WAITS_FOR_ITS_TURN}\n#endif\n"
    )
}

/// A machine busy enough to cut off a run of the C also brings out a race in
/// the Rust. That fault was seen: the check is red, what varied is recorded,
/// a repair is asked for, and a later check that sees none of it takes
/// nothing back. The same for a Rust that is plainly wrong.
#[test]
fn a_fault_of_the_rust_seen_beside_a_cut_off_run_of_the_c_stays_red() {
    let wrong = LOGIC.replace("sum - 7", "sum - 8");
    assert_ne!(wrong, LOGIC);
    for (tag, logic, varies) in [
        ("cli-threads-race-busy", varying_logic(), true),
        ("cli-threads-wrong-busy", wrong, false),
    ] {
        let (tmp, turns) = busy_when_told(tag, &waits_when_checked());
        let root = tmp.path();
        let unit = root.join("migration/units/u-work");
        let traces = unit.join("traces");
        busy(&turns);
        turns.say("x");
        let r = ask(root, &["migrate", "u-work"]);
        assert!(r.said.contains("awaiting response"), "{}", r.said);
        answer_rust(&question(&traces).0, &logic);
        let r = ask(root, &["migrate", "u-work"]);
        assert!(
            r.said.contains("awaiting response") && !r.said.contains("could not be judged"),
            "{}",
            r.said
        );
        let a_try = std::fs::read_dir(unit.join("attempts"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .next()
            .unwrap();
        let kept = std::fs::read(a_try.join("varied.json")).unwrap();
        let kept: serde_json::Value = serde_json::from_slice(&kept).unwrap();
        let that_varied = kept["turns"].as_array().is_some_and(|t| !t.is_empty());
        assert_eq!(that_varied, varies, "{kept}");
        assert!(!a_try.join("not-judged.json").exists());
        let (repair, user) = question(&traces);
        assert_eq!(user.contains(RUST_VARIES), varies, "{user}");
        assert!(!user.contains("timed out"), "it proves nothing: {user}");
        assert_eq!(found(&unit), Vec::<String>::new());
        // Certain, so held against the Rust for good.
        assert_eq!(marked(root), if varies { vec![false] } else { Vec::new() });
        // The machine has time again.
        turns.say(&"x".repeat(4000));
        let r = ask(root, &["migrate", "u-work"]);
        calm(&turns);
        assert!(r.said.contains("awaiting response"), "{}", r.said);
        assert_eq!(question(&traces).0, repair);
    }
}

/// When no run of the C ends, that is no failure of the Rust either: the
/// answer is kept with that reason, no repair is asked for, and a check of
/// Rust in use that ends so leaves its verdict as it is.
#[test]
fn a_c_that_never_ends_says_nothing_of_the_rust() {
    let (tmp, turns) = busy_when_told("cli-threads-c-never", NEVER_ENDS);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    busy(&turns);
    let r = rust_given(root);
    assert_eq!(r.code, 1, "{}", r.said);
    let tries: Vec<PathBuf> = std::fs::read_dir(unit.join("attempts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    let kept = std::fs::read_to_string(tries[0].join("not-judged.json")).unwrap();
    for said in [&r.said, &kept] {
        assert!(
            said.contains("the Rust of `u-work` could not be judged: a run of its test program")
                && said.contains("The judge said: differential-driver: C-side run failed: timed"),
            "{said}"
        );
    }
    let list = ask(root, &["run", "--list"]).said;
    assert!(
        list.contains("its answer is kept, not judged yet"),
        "{list}"
    );
    // The machine has time again: the same answer is judged, and accepted.
    calm(&turns);
    let r = ask(root, &["migrate", "u-work", "--promote"]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(!r.said.contains("awaiting response"), "{}", r.said);
    let verdict = unit.join("oracle-latest.json");
    let before = std::fs::read(&verdict).unwrap();
    busy(&turns);
    let r = harness(root, &["verify", "u-work", "--target", "."]);
    assert_eq!(r.code, 1, "{}", r.said);
    assert!(
        r.said.contains("could not be judged") && r.said.contains("its last verdict stays"),
        "{}",
        r.said
    );
    assert!(std::fs::read(&verdict).unwrap() == before, "it stands");
    let said = ok(root, &["state", "status", "--target", "."]);
    assert!(
        said.contains("[verified; not judged since]")
            && said.contains("a run of its test program with the C itself did not end, which a"),
        "{said}"
    );
    calm(&turns);
    ok(root, &["verify", "u-work", "--target", "."]);
}

/// A piece in Rust checked again while the machine is busy: one run of its C
/// in many is cut off. That says nothing of its Rust, which keeps its verdict
/// and its place, and `verify --behind` goes on. The second time in a row it
/// is the test program that varies, and that is what is said.
#[test]
fn a_verify_with_one_run_of_the_c_cut_off_keeps_the_verdict() {
    let (tmp, turns) = busy_when_told("cli-threads-verify-busy", WAITS_FOR_ITS_TURN);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let r = rust_given(root);
    assert_eq!(r.code, 0, "{}", r.said);
    let verdict = std::fs::read(unit.join("oracle-latest.json")).unwrap();
    let status = || ok(root, &["state", "status", "--target", "."]);
    busy(&turns);
    turns.say("x");
    let r = harness(root, &["verify", "u-work", "--target", "."]);
    assert_eq!(r.code, 1, "{}", r.said);
    assert!(
        r.said
            .contains("could not be judged: a run of its test program with the C itself did not")
            && r.said.contains("its last verdict stays on record")
            && !r.said.contains("demoted"),
        "{}",
        r.said
    );
    assert!(std::fs::read(unit.join("oracle-latest.json")).unwrap() == verdict);
    assert_eq!(found(&unit), Vec::<String>::new());
    let said = status();
    assert!(
        said.contains("[verified; not judged since]")
            && said.contains("which a busy machine does too")
            && said.contains("if it happens again, `harness gen-driver u-work --measure-again"),
        "{said}"
    );
    turns.say("x");
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    calm(&turns);
    assert_eq!(r.code, 1, "{}", r.said);
    for words in [
        "could not be judged: for the second time in a row, a run of its test program with the C",
        "the test program is what must be mended, not the Rust: `harness gen-driver u-work",
        "its last verdict stays on record",
    ] {
        assert!(r.said.contains(words), "{words}: {}", r.said);
    }
    let refused = r.said.lines().find(|l| l.contains("could not be judged: "));
    assert!(!refused.unwrap().contains("busy machine"), "{}", r.said);
    assert!(std::fs::read(unit.join("oracle-latest.json")).unwrap() == verdict);
    assert_eq!(found(&unit).len(), 1);
    let said = status();
    assert!(
        said.contains("[verified; not judged since]") && said.contains("for the second time in a"),
        "{said}"
    );
    // The machine has time again. It passes and is held to the list, with what
    // to do; with more time for a run, what was cut off says nothing.
    let verify = || harness(root, &["verify", "u-work", "--target", "."]);
    let r = verify();
    assert_eq!(r.code, 10, "{}", r.said);
    for words in [
        "stays red until its test program changes, or a run is given longer",
        "verify: next: the test program is what must be mended, not the Rust: ",
        "raise `timeout_secs` under [oracle]",
    ] {
        assert!(r.said.contains(words), "{words}: {}", r.said);
    }
    run_limit(root, TIME_LIMIT + 1);
    let r = verify();
    assert!(r.code == 0 && r.said.contains("GREEN"), "{}", r.said);
    // The line of an earlier harness says no limit: it still holds, and nobody
    // is told that more time ends it.
    let list = unit.join("found-to-vary.jsonl");
    let listed = std::fs::read_to_string(&list).unwrap();
    let without = listed.replace(&format!(",\"limit_secs\":{TIME_LIMIT}"), "");
    assert_ne!(without, listed);
    std::fs::write(&list, without).unwrap();
    let measure = ["gen-driver", "u-work", "--measure-again", "--target", "."];
    for (r, held) in [
        (verify(), "stays red until its test program changes\n"),
        (harness(root, &measure), "so it is not measured again"),
    ] {
        assert_eq!(r.code, 10, "{}", r.said);
        assert!(r.said.contains(held), "{held}: {}", r.said);
        assert!(
            !r.said.contains("given longer") && !r.said.contains("timeout_secs"),
            "{}",
            r.said
        );
    }
}

/// Neither does a run of the C that is cut off count against a try that is
/// accepted by hand, or against a person's own edit: nothing is put in place,
/// the piece stays what it was, and the same command goes on from there.
#[test]
fn promote_and_override_put_nothing_in_place_when_the_c_is_cut_off() {
    let (tmp, turns) = busy_when_told("cli-threads-by-hand", WAITS_FOR_ITS_TURN);
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let by_hand = ["migrate", "u-work", "--no-promote"];
    assert!(ask(root, &by_hand).said.contains("awaiting response"));
    answer_rust(&question(&unit.join("traces")).0, LOGIC);
    let r = ask(root, &by_hand);
    assert_eq!(r.code, 0, "{}", r.said);
    let a_try = std::fs::read_dir(unit.join("attempts"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .next()
        .unwrap();
    // A person's edit of it: the same sums, worked out in another order.
    let edit = root.join("target-of-the-edit/src");
    let logic = LOGIC.replace("(n + i) * (i + 2)", "(i + 2) * (n + i)");
    assert_ne!(logic, LOGIC);
    common::write(&edit.join("logic.rs"), &logic);
    common::write(&edit.join("ffi.rs"), FFI);
    let status = || ok(root, &["state", "status", "--target", "."]);
    let commands = [
        vec!["promote", "u-work", &a_try],
        vec!["override", "u-work", "target-of-the-edit"],
    ];
    for command in &commands {
        let run = || {
            let mut args = command.clone();
            args.extend(["--target", "."]);
            harness(root, &args)
        };
        let before = (
            status(),
            std::fs::read(unit.join("oracle-latest.json")).ok(),
        );
        busy(&turns);
        turns.say("x");
        let r = run();
        calm(&turns);
        assert_eq!(r.code, 1, "{command:?}: {}", r.said);
        assert!(
            r.said.contains(
                "could not be judged: a run of its test program with the C itself did not"
            ) && !r.said.contains("RED"),
            "{command:?}: {}",
            r.said
        );
        let after = (
            status(),
            std::fs::read(unit.join("oracle-latest.json")).ok(),
        );
        assert!(before.1 == after.1, "{command:?}");
        assert_eq!(
            before.0.contains("[verified]"),
            after.0.contains("[verified]"),
            "{command:?}: {}",
            after.0
        );
        assert_eq!(found(&unit), Vec::<String>::new());
        let r = run();
        assert_eq!(r.code, 0, "{command:?}: {}", r.said);
    }
}

/// A text a model hands over that does not end is the model's to mend: a
/// result at once.
#[test]
fn a_new_text_that_does_not_end_is_a_result_at_once() {
    let tmp = with_a_test_program("cli-threads-new-text");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let toml = root.join("harness.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    common::write(&toml, &format!("{text}timeout_secs = {TIME_LIMIT}\n"));
    let traces = unit.join("driver-traces");
    let again = ["gen-driver", "u-work", "--promote", "--retry"];
    assert!(ask(root, &again).said.contains("awaiting response"));
    let endless = STEADY_DRIVER.replace("return 0;", "for (;;) work_sum(1);\n  return 0;");
    let (asked, _) = question(&traces);
    answer(&asked, &[("driver.c", "c", &endless)]);
    let r = ask(root, &again);
    assert!(
        r.said.contains("awaiting response") && !r.said.contains("could not be measured"),
        "{}",
        r.said
    );
    let (next, user) = question(&traces);
    assert!(
        next != asked && user.contains("timed out after"),
        "{next:?}: {user}"
    );
    assert!(!unit.join("driver-not-measured.json").exists());
}

/// A Rust answered for `u-work`: `migrate` asks for it, and what the same
/// command says once it is there.
fn rust_given(root: &Path) -> Run {
    let r = ask(root, &["migrate", "u-work"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    let (asked, _) = question(&root.join("migration/units/u-work/traces"));
    answer_rust(&asked, LOGIC);
    ask(root, &["migrate", "u-work"])
}

/// The list says that `texts` were found to vary on the piece's C.
fn list_as_varying(unit: &Path, texts: &[&str]) {
    let record = DriverValidation::load(&unit.join("driver-validation.json")).unwrap();
    let lines: String = (texts.iter())
        .map(|text| {
            let line = serde_json::json!({
                "unit_source": record.inputs.unit_source,
                "driver": harness_core::hash::bytes_hash(text.as_bytes()),
                "check": "determinism", "on": "2026-12-22",
                "detail": format!(
                    "{}4 of 20 runs differed", harness_core::verdict::TEST_VARIES_LEAD_IN
                ),
            });
            format!("{line}\n")
        })
        .collect();
    std::fs::write(unit.join("found-to-vary.jsonl"), lines).unwrap();
}

/// A model's test program varied, so did its repair, and so does the
/// person's own edit of it, which no try made: the command goes on to a
/// repair of the last one, and does not end with nothing to do.
#[test]
fn a_repair_that_varies_too_is_repaired_in_its_turn() {
    let tmp = with_a_test_program("cli-threads-chain");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let traces = unit.join("driver-traces");
    let ask_again = || ask(root, &["gen-driver", "u-work", "--promote"]);
    let [repair, by_hand] = ["i < 11", "i < 12"].map(|to| STEADY_DRIVER.replace("i < 9", to));
    list_as_varying(&unit, &[STEADY_DRIVER]);
    let measured = || {
        let r = harness(
            root,
            &["gen-driver", "u-work", "--measure-again", "--target", "."],
        );
        assert_eq!(r.code, 10, "{}", r.said);
        r.said
    };
    assert!(
        measured().contains("asks for a repair of it, told what varied"),
        "a try made the text in place"
    );
    assert!(ask_again().said.contains("awaiting response"));
    answer(&question(&traces).0, &[("driver.c", "c", &repair)]);
    let r = ask_again();
    assert_eq!(r.code, 0, "{}", r.said);

    std::fs::write(unit.join("driver.c"), &by_hand).unwrap();
    list_as_varying(&unit, &[STEADY_DRIVER, &repair, &by_hand]);
    // No try made this text: nothing said promises that its fault is told.
    let r = ask(root, &["migrate", "u-work"]);
    for said in [measured(), r.said] {
        assert!(
            said.contains("asks for a new one; no try of the harness made the text in place")
                && !said.contains("told what varied"),
            "{said}"
        );
    }
    let r = ask_again();
    assert!(
        r.said.contains("awaiting response")
            && r.said.matches("so a repair is asked for").count() == 2,
        "{}",
        r.said
    );
    let (_, user) = question(&traces);
    assert!(
        user.contains("4 of 20 runs differed") && user.contains("i < 11"),
        "{user}"
    );
}

/// A test program that varies and passed its own check on a lucky run: the
/// judge finds it out while it judges the Rust. No other piece has a part in
/// it, so it is as good as the test program's own check: it goes on the list,
/// and `gen-driver` asks for the repair, told what varied, instead of saying
/// that there is nothing to do.
#[test]
fn what_the_judge_finds_of_a_test_program_is_mended_first() {
    let tmp = with_a_test_program("cli-threads-judged");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let varying = STEADY_DRIVER.replace("return 0;", "printf(\"seen %d\\n\", seen);\n  return 0;");
    lucky(&unit, &varying);
    assert_eq!(found(&unit), Vec::<String>::new());
    let before = std::fs::read(unit.join("driver-validation.json")).unwrap();
    let r = rust_given(root);
    assert!(
        r.code == 1
            && r.said.contains("so no Rust can be judged by it")
            && r.said.contains("asks for a repair of it, told what varied"),
        "{}",
        r.said
    );
    let list = found(&unit);
    assert!(
        list.len() == 1 && list[0].contains(&harness_core::hash::bytes_hash(varying.as_bytes())),
        "{list:?}"
    );
    assert_eq!(
        std::fs::read(unit.join("driver-validation.json")).unwrap(),
        before
    );
    known_to_vary(root);
    // Written by hand, no try made it: then no repair of it is promised.
    let by_hand = varying.replace("int seen", "int  seen");
    std::fs::write(unit.join("driver.c"), &by_hand).unwrap();
    edit_json(&unit.join("driver-validation.json"), |v| {
        v["inputs"]["driver"] = harness_core::hash::bytes_hash(by_hand.as_bytes()).into();
    });
    let r = ask(root, &["migrate", "u-work"]);
    assert!(
        r.said.contains("so no Rust can be judged by it")
            && r.said
                .contains("asks for a new one; no try of the harness made the text in place")
            && !r.said.contains("asks for a repair of it"),
        "{}",
        r.said
    );
    std::fs::write(unit.join("driver.c"), &varying).unwrap();
    std::fs::write(unit.join("driver-validation.json"), &before).unwrap();
    let r = ask(root, &["gen-driver", "u-work", "--promote"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    let (_, user) = question(&unit.join("driver-traces"));
    assert!(user.contains("The first difference: at line"), "{user}");
}

/// A verdict that passes is held to what was once found of the test program,
/// whatever verdict came in between: `verify` does not say "verified" where
/// `--measure-again` says that no Rust is judged by it.
#[test]
fn a_passing_verdict_is_held_to_what_was_found_of_its_test_program() {
    let tmp = with_a_test_program("cli-threads-held");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let r = rust_given(root);
    assert_eq!(r.code, 0, "{}", r.said);
    let verify = || harness(root, &["verify", "u-work", "--target", "."]);
    let r = verify();
    assert!(r.code == 0 && r.said.contains("GREEN"), "{}", r.said);

    // Found once, and the last verdict says nothing of it.
    list_as_varying(&unit, &[STEADY_DRIVER]);
    let r = verify();
    assert!(
        r.code == 10
            && r.said.contains("stays red until its test program changes")
            && r.said
                .contains("the test program is what must be mended, not the Rust")
            && !r.said.contains("GREEN"),
        "{}",
        r.said
    );
    // Another test program was not found to vary.
    std::fs::write(
        unit.join("driver.c"),
        STEADY_DRIVER.replace("i < 9", "i < 8"),
    )
    .unwrap();
    let r = verify();
    assert!(r.code == 0 && r.said.contains("GREEN"), "{}", r.said);
}

/// What was found to vary was found of the files it was found on. Once a
/// person mended the test program, or the piece's C, every command names the
/// measure, which asks no model, and a pass counts. Of the same files it
/// never does.
#[test]
fn a_test_program_that_varied_is_measured_again_once_something_was_mended() {
    let tmp = with_a_test_program("cli-threads-mended");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let driver = unit.join("driver.c");
    let measure = || {
        harness(
            root,
            &["gen-driver", "u-work", "--measure-again", "--target", "."],
        )
    };
    let status = || ok(root, &["state", "status", "--target", "."]);
    let first = |said: &str| {
        let list = ask(root, &["run", "--list"]).said;
        assert!(list.contains(said), "no {said:?} in:\n{list}");
    };
    let varying = STEADY_DRIVER.replace("return 0;", "printf(\"seen %d\\n\", seen);\n  return 0;");
    std::fs::write(&driver, varying).unwrap();
    assert_eq!(measure().code, 10);
    assert!(
        status().contains("it does not print the same on every run; `harness gen-driver u-work"),
        "{}",
        status()
    );
    first("u-work — a new test program");
    // The three things that count as the same are named.
    let r = measure();
    assert!(
        r.code == 10
            && r.said.contains(
                "the piece's C, the test program's text and the pieces it is linked with are the \
                 same as then"
            ),
        "{}",
        r.said
    );

    // The person takes the line out by hand.
    std::fs::write(&driver, STEADY_DRIVER).unwrap();
    assert!(
        status().contains(
            "it did not print the same on every run, and its check is of another test program \
             than the one in place; measure it again: `harness gen-driver u-work --measure-again"
        ),
        "{}",
        status()
    );
    first("u-work — its test program measured again, with no model");
    let r = measure();
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(!status().contains("test-program="), "{}", status());

    // The same found of this text, and then the C mended.
    let varies = format!("{}x", harness_core::verdict::TEST_VARIES_LEAD_IN);
    for name in ["driver-validation.json", "driver-measure.json"] {
        edit_json(&unit.join(name), |v| {
            v["green"] = false.into();
            v["checks"][0]["passed"] = false.into();
            v["checks"][0]["detail"] = varies.clone().into();
        });
    }
    let known = std::fs::read(unit.join("driver-validation.json")).unwrap();
    assert_eq!(measure().code, 10);
    assert_eq!(
        std::fs::read(unit.join("driver-validation.json")).unwrap(),
        known
    );
    common::write(
        &root.join("src/work.c"),
        &WORK_C.replace("given * 3 + 1", "given * 3 + 2"),
    );
    ok(root, &["scan", "--target", "."]);
    ok(root, &["plan", "--target", "."]);
    first("u-work — its test program measured again, with no model");
    let r = ask(root, &["migrate", "u-work"]);
    assert!(
        r.said
            .contains("it was checked on other C than the piece has now")
            && r.said.contains("--measure-again"),
        "{}",
        r.said
    );
    let r = measure();
    assert_eq!(r.code, 0, "{}", r.said);
    first("u-work — its Rust");
}

/// The one try at the test program, its record and the file in place, as if
/// `text` had passed on a lucky run. That try's folder.
fn lucky(unit: &Path, text: &str) -> PathBuf {
    let tries: Vec<PathBuf> = std::fs::read_dir(unit.join("driver-attempts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    let digest = harness_core::hash::bytes_hash(text.as_bytes());
    for path in [unit.join("driver.c"), tries[0].join("candidate/driver.c")] {
        std::fs::write(path, text).unwrap();
    }
    edit_json(&tries[0].join("attempt.json"), |a| {
        a["candidate_digest"] = digest.clone().into();
    });
    edit_json(&unit.join("driver-validation.json"), |v| {
        v["inputs"]["driver"] = digest.clone().into();
    });
    tries[0].clone()
}

/// A test program that prints what timing decides, accepted before it was
/// run again and again: no Rust is asked for on its word, and `gen-driver`
/// asks for its repair, told what varied.
#[test]
fn a_test_program_that_varies_is_mended_first() {
    let tmp = with_a_test_program("cli-threads-test");
    let root = tmp.path();
    let unit = root.join("migration/units/u-work");
    let varying = STEADY_DRIVER.replace("return 0;", "printf(\"seen %d\\n\", seen);\n  return 0;");
    let lucky = &lucky(&unit, &varying);

    let r = harness(
        root,
        &["gen-driver", "u-work", "--measure-again", "--target", "."],
    );
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(
        r.said.contains(
            "the test program does not give the same result on every run with the C itself: "
        ) && r.said.contains("its earlier record no longer counts"),
        "{}",
        r.said
    );
    let r = ask(root, &["migrate", "u-work"]);
    assert_eq!(r.code, 1, "{}", r.said);
    assert!(
        r.said
            .contains("no Rust can be judged by it: mend the test program first")
            && r.said.contains("harness gen-driver u-work --promote"),
        "{}",
        r.said
    );
    // Known to vary, it does not come to count again by passing once:
    // measured again it is not, for the same files, and why is said.
    let record = unit.join("driver-validation.json");
    let known = std::fs::read(&record).unwrap();
    let r = harness(
        root,
        &["gen-driver", "u-work", "--measure-again", "--target", "."],
    );
    assert_eq!(r.code, 10, "{}", r.said);
    assert!(
        r.said
            .contains("was found not to print the same on every run")
            && r.said
                .contains("A check of them that passes now would prove nothing")
            && r.said.contains("harness gen-driver u-work --promote")
            && !r.said.contains("recorded"),
        "{}",
        r.said
    );
    assert_eq!(std::fs::read(&record).unwrap(), known);

    // From here on the text in place is one that passes, said to vary by its
    // records alone: a lucky day.
    let steady = harness_core::hash::bytes_hash(STEADY_DRIVER.as_bytes());
    for path in [unit.join("driver.c"), lucky.join("candidate/driver.c")] {
        std::fs::write(path, STEADY_DRIVER).unwrap();
    }
    let measure = unit.join("driver-measure.json");
    for path in [&record, &measure] {
        edit_json(path, |v| v["inputs"]["driver"] = steady.clone().into());
    }
    edit_json(&lucky.join("attempt.json"), |a| {
        a["candidate_digest"] = steady.clone().into();
    });
    let traces = unit.join("driver-traces");
    let r = ask(root, &["gen-driver", "u-work", "--promote"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
    let (repair, user) = question(&traces);
    assert!(
        user.contains("Print only what is the same whichever thread runs first")
            && user.contains("The first difference: at line"),
        "{user}"
    );
    // The same text given back is not accepted: the next question says why.
    answer(&repair, &[("driver.c", "c", STEADY_DRIVER)]);
    let r = ask(root, &["gen-driver", "u-work", "--promote"]);
    assert!(
        r.said
            .contains("this is the test program in place, word for word")
            && r.said.contains("awaiting response")
            && !r.said.contains("promoted"),
        "{}",
        r.said
    );
    let told = DriverValidation::load(&record).unwrap();
    assert!(!told.green, "the record that says it varies stands");
    let (repair, user) = question(&traces);
    assert!(user.contains("The first difference: at line"), "{user}");

    let mended = STEADY_DRIVER.replace("i < 9", "i < 11");
    answer(&repair, &[("driver.c", "c", &mended)]);
    let r = ask(root, &["gen-driver", "u-work", "--promote"]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert_eq!(
        std::fs::read_to_string(unit.join("driver.c")).unwrap(),
        mended
    );
    // Mended, the way to its Rust is open again.
    let r = ask(root, &["migrate", "u-work"]);
    assert!(r.said.contains("awaiting response"), "{}", r.said);
}
