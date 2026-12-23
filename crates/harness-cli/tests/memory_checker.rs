//! C that does something else when it is built with the memory checker, from
//! the plan to accepted Rust (the zstd run of 2026-12-21: its C adds spare
//! bytes around its working memory there, and three Rust answers were paid
//! for that no judge could accept). Two small pieces: `u-area` works out how
//! many bytes a work area needs, spare bytes and all, and `u-store` fills
//! one it asks that size for.
//!
//! - `harness plan` says where the C names the checker, and the switch it
//!   seems to offer;
//! - a test program that prints such a size is refused, both lines shown,
//!   and its repair question says what to leave out; with the switch set it
//!   is accepted as it is;
//! - a Rust judged beside another piece's Rust, whose plain size the checked
//!   C cannot live with, is not judged, and nobody is asked; with the switch
//!   set, the same answer is judged again and accepted;
//! - what an earlier harness left (a test program never held to this, a turn
//!   counted as failed, a repair of the Rust asked for) is recognised;
//! - changing the setting puts results out of date by name, and `harness
//!   verify --behind` takes them. `full_file_paths`, a setting of the same
//!   kind, does the same;
//! - a test program whose output holds the project's folder is refused.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::TempDir;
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

/// [`harness`] with the target and who answers after `command`.
fn ask(root: &Path, command: &[&str]) -> Run {
    let mut args = command.to_vec();
    args.extend(["--target=.", "--provider=external", "--model=fixture-model"]);
    harness(root, &args)
}

#[track_caller]
fn has(said: &str, words: &[&str]) {
    for w in words {
        assert!(said.contains(w), "no {w:?} in:\n{said}");
    }
}

/// The last lines hold every other build to not being given the switch: a
/// build without the checker that is does not compile.
const PAD_H: &str = "#ifndef PAD_H\n#define PAD_H\n\
#if defined(__has_feature)\n#  if __has_feature(address_sanitizer)\n\
#    define PAD_CHECKED 1\n#  endif\n#endif\n\
#if defined(PAD_CHECKED) && !defined(WORK_NO_SPARE_BYTES)\n#  define PAD 64\n#else\n\
#  define PAD 0\n#endif\n\
#if defined(WORK_NO_SPARE_BYTES) && !defined(PAD_CHECKED)\n\
#  error \"a build without the memory checker was given its switch\"\n#endif\n#endif\n";

const AREA_C: &str = "#include \"pad.h\"\n#include \"work.h\"\n\
int area_need(int n) {\n  int need = n * 8;\n  if (n > 5) need += n - 5;\n\
  if (n < 0) need = 1;\n  return need + 2 * PAD;\n}\n";

const STORE_C: &str = "#include <stdlib.h>\n#include <string.h>\n#include \"pad.h\"\n\
#include \"work.h\"\nint store_sum(int n) {\n  int size = area_need(n);\n  int sum = 0;\n\
  unsigned char* area = malloc((size_t)size);\n  if (!area) return -1;\n\
  memset(area, 1, PAD);\n\
  for (int i = 0; i < n * 8; i++) area[PAD + i] = (unsigned char)(i * 3 + n);\n\
  memset(area + PAD + n * 8, 1, PAD);\n\
  for (int i = 0; i < n * 8; i++) sum += area[PAD + i];\n\
  free(area);\n  return sum;\n}\n";

const AREA_PRINTS_THE_SIZE: &str = "#include <stdio.h>\n#include \"work.h\"\nint main(void) {\n\
  printf(\"sizes\\n\");\n\
  for (int i = -3; i < 12; i++) printf(\"need %d = %d\\n\", i, area_need(i));\n\
  return 0;\n}\n";

const STORE_DRIVER: &str = "#include <stdio.h>\n#include \"work.h\"\nint main(void) {\n\
  for (int i = 1; i < 14; i++) printf(\"sum %d = %d\\n\", i, store_sum(i));\n  return 0;\n}\n";

const AREA_LOGIC: &str = "/// The bytes an area for `n` needs.\n\
pub fn need(n: i32) -> i32 {\n    if n < 0 {\n        1\n    } else if n > 5 {\n        \
n * 8 + n - 5\n    } else {\n        n * 8\n    }\n}\n";
const AREA_FFI: &str = "use crate::logic;\n\n\
#[no_mangle]\npub extern \"C\" fn area_need(n: i32) -> i32 {\n    logic::need(n)\n}\n";

const STORE_LOGIC: &str = "/// The sum of what an area for `n` is filled with.\n\
pub fn sum(n: i32) -> i32 {\n    (0..n * 8).map(|i| (i * 3 + n) & 0xff).sum()\n}\n";
const STORE_FFI: &str = "use crate::logic;\n\n\
#[no_mangle]\npub extern \"C\" fn store_sum(n: i32) -> i32 {\n    logic::sum(n)\n}\n";

const SETTING: &str = "memory_checker_defines = [\"WORK_NO_SPARE_BYTES\"]\n";

/// The project, scanned and planned.
fn project(tag: &str) -> (TempDir, String) {
    project_with(tag, &[])
}

/// [`project`] with the files `more` beside the others.
fn project_with(tag: &str, more: &[(&str, &str)]) -> (TempDir, String) {
    let tmp = TempDir::new(tag);
    let root = tmp.path();
    for (rel, text) in more {
        common::write(&root.join(rel), text);
    }
    for (rel, text) in [
        (
            "harness.toml",
            "schema_version = 1\n\n[target]\nname = \"work\"\nsource_dir = \"src\"\n\n\
             [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
        ),
        ("src/pad.h", PAD_H),
        (
            "src/work.h",
            "int area_need(int n);\nint store_sum(int n);\n",
        ),
        ("src/area.c", AREA_C),
        ("src/store.c", STORE_C),
        (
            "src/main.c",
            "#include <stdio.h>\n#include \"work.h\"\n\
             int main(void) { printf(\"%d\\n\", store_sum(3)); return 0; }\n",
        ),
    ] {
        common::write(&root.join(rel), text);
    }
    let r = harness(root, &["--adopt", "scan", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = harness(root, &["plan", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    (tmp, r.said)
}

fn set(root: &Path, line: &str) {
    let path = root.join("harness.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let text: String = text
        .lines()
        .filter(|l| !l.starts_with("memory_checker_defines") && !l.starts_with("full_file_paths"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&path, text + line).unwrap();
}

/// The unanswered questions in `dir`.
fn unanswered(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".request.json"))
        .filter(|p| !Path::new(&p.to_string_lossy().replace(".request.", ".response.")).exists())
        .collect()
}

/// The one unanswered question in `dir`.
#[track_caller]
fn question(dir: &Path) -> (PathBuf, serde_json::Value) {
    let mut waiting = unanswered(dir);
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    let path = waiting.remove(0);
    let json = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    (path, json)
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

fn unit_dir(root: &Path, unit: &str) -> PathBuf {
    root.join("migration/units").join(unit)
}

/// Ask for `unit`'s test program and answer it; the answer's run.
fn give_test_program(root: &Path, unit: &str, driver: &str) -> Run {
    let r = ask(root, &["gen-driver", unit]);
    has(&r.said, &["awaiting response"]);
    let (asked, _) = question(&unit_dir(root, unit).join("driver-traces"));
    answer(&asked, &[("driver.c", "c", driver)]);
    ask(root, &["gen-driver", unit])
}

/// Ask for `unit`'s Rust and answer it; the answer's run.
fn give_rust(root: &Path, unit: &str, logic: &str, ffi: &str) -> Run {
    let r = ask(root, &["migrate", unit, "--promote"]);
    has(&r.said, &["awaiting response"]);
    let (asked, _) = question(&unit_dir(root, unit).join("traces"));
    answer(
        &asked,
        &[("src/logic.rs", "rust", logic), ("src/ffi.rs", "rust", ffi)],
    );
    ask(root, &["migrate", unit, "--promote"])
}

fn edit_json(path: &Path, change: impl Fn(&mut serde_json::Value)) {
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    change(&mut json);
    std::fs::write(path, serde_json::to_string_pretty(&json).unwrap() + "\n").unwrap();
}

/// Take what the record of a test program says of the memory checker away:
/// as an earlier harness left it.
fn never_compared(root: &Path, unit: &str) {
    for name in ["driver-validation.json", "driver-measure.json"] {
        let path = unit_dir(root, unit).join(name);
        if path.exists() {
            edit_json(&path, |v| {
                let kept: Vec<serde_json::Value> = v["inputs"]["toolchain"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|t| !t.as_str().unwrap().starts_with("memory checker: "))
                    .cloned()
                    .collect();
                v["inputs"]["toolchain"] = kept.into();
            });
        }
    }
}

const PLAIN_AND_CHECKED: [&str; 3] = [
    "built with the memory checker, the C does not do what it does without it: stdout at line 2",
    "plain: \"need -3 = 1\"",
    "with the memory checker: \"need -3 = 129\"",
];

#[test]
fn the_plan_says_where_the_c_names_the_checker_and_which_switch_it_offers() {
    let (tmp, said) = project("cli-checker-plan");
    let root = tmp.path();
    has(
        &said,
        &[
            "plan: this C names the memory checker the judge builds it with, itself or through a \
             name of its own for it, so it may do \
             something else in that build",
            "src/pad.h (lines 4, 8 and 13)",
            "the C there that seems to do more than ask is read by 2 pieces: u-area and u-store",
            "it seems to offer a switch against that: WORK_NO_SPARE_BYTES, in `#if \
             defined(PAD_CHECKED) && !defined(WORK_NO_SPARE_BYTES)` (src/pad.h line 8)",
            "add this line under [oracle] in harness.toml: memory_checker_defines = \
             [\"WORK_NO_SPARE_BYTES\"]",
            "what that may cost: the checker may no longer see what the C marks for it itself, so \
             a fault there may go unseen. The harness never sets it: it is yours to decide",
        ],
    );
    assert_eq!(
        said.matches("names the memory checker").count(),
        1,
        "{said}"
    );

    set(root, SETTING);
    let r = harness(root, &["plan", "--target", "."]);
    has(&r.said, &["WORK_NO_SPARE_BYTES", "memory_checker_defines"]);
    assert!(!r.said.contains("seems to offer"), "{}", r.said);

    // Nothing but a name, or a name with a whole number, gets through.
    for bad in ["-fno-sanitize=all", "A B", "malloc=mine", "=1", "1A"] {
        set(root, &format!("memory_checker_defines = [{bad:?}]\n"));
        let r = harness(root, &["plan", "--target", "."]);
        assert_ne!(r.code, 0, "{bad}: {}", r.said);
        has(
            &r.said,
            &["memory_checker_defines holds `", "no compiler option"],
        );
    }
    set(root, "memory_checker_defines = [\"NDEBUG\"]\n");
    let r = harness(root, &["plan", "--target", "."]);
    assert_ne!(r.code, 0, "{}", r.said);
    has(
        &r.said,
        &["turns the C's own assertions off", "leave it out"],
    );
    // A name the project's C defines itself is taken, and said.
    set(root, "memory_checker_defines = [\"PAD=8\"]\n");
    let r = harness(root, &["plan", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(
        &r.said,
        &[
            "plan: PAD, given to the builds with the memory checker, is a name the project's C \
           defines itself (src/pad.h line 9)",
        ],
    );
}

#[test]
fn a_test_program_that_prints_what_the_checked_build_changes_is_refused() {
    let (tmp, _) = project("cli-checker-driver");
    let root = tmp.path();
    let traces = unit_dir(root, "u-area").join("driver-traces");
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    has(&r.said, &["awaiting response"]);
    // The question it is asked with first says the rule; the repair says
    // what differed and what to leave out.
    let (repair, asked) = question(&traces);
    let system = asked["system"].as_str().unwrap();
    has(
        system,
        &["It must run clean there, and print the same as in the plain build"],
    );
    let user = asked["user"].as_str().unwrap();
    has(user, &PLAIN_AND_CHECKED);
    has(
        user,
        &[
            "Do not print what such a build changes: the sizes of contexts and of working memory",
            "leave no field unset that the C reads",
        ],
    );

    // The switch set, the first answer passes as it is, with no model: the
    // question for its repair is still there, and nobody answered it.
    set(root, SETTING);
    let r = ask(root, &["gen-driver", "u-area"]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert_eq!(unanswered(&traces), [repair]);
    assert_eq!(
        std::fs::read_to_string(unit_dir(root, "u-area").join("driver.c")).unwrap(),
        AREA_PRINTS_THE_SIZE
    );
    // Without it again, the same record says that it no longer counts.
    set(root, "");
    let r = ask(root, &["migrate", "u-area"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(&r.said, &["harness gen-driver u-area --measure-again"]);
}

/// A test program a person wrote is no try of the harness's: the commands
/// that measure or write one say so, and none names another that refuses.
#[test]
fn a_test_program_written_by_hand_is_the_persons_to_edit() {
    let (tmp, _) = project("cli-checker-by-hand");
    let root = tmp.path();
    common::write(
        &unit_dir(root, "u-area").join("driver.c"),
        AREA_PRINTS_THE_SIZE,
    );
    let r = harness(
        root,
        &["gen-driver", "u-area", "--measure-again", "--target=."],
    );
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "test program was written by hand (migration/units/u-area/driver.c)",
            "edit it there, and `harness migrate u-area",
        ],
    );
    assert!(!r.said.contains("gen-driver u-area"), "{}", r.said);
}

#[test]
fn a_kept_test_program_is_held_to_it_again_and_its_repair_is_told() {
    let (tmp, _) = project("cli-checker-measure");
    let root = tmp.path();
    set(root, SETTING);
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    assert_eq!(r.code, 0, "{}", r.said);
    // As an earlier harness left it, without the setting.
    set(root, "");
    never_compared(root, "u-area");
    let r = ask(root, &["migrate", "u-area"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "what it prints was never held to what it prints with the memory checker on",
            "harness gen-driver u-area --measure-again",
        ],
    );

    let again = ["gen-driver", "u-area", "--measure-again", "--target=."];
    let r = harness(root, &again);
    assert_eq!(r.code, 10, "{}", r.said);
    has(&r.said, &PLAIN_AND_CHECKED);
    has(
        &r.said,
        &[
            "so no Rust can be judged by it, and its earlier record no longer counts",
            "it seems to offer a switch against that: have memory_checker_defines = \
             [\"WORK_NO_SPARE_BYTES\"]",
        ],
    );
    let r = ask(root, &["migrate", "u-area"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(&r.said, &["mend the test program first"]);
    has(&r.said, &PLAIN_AND_CHECKED);
    assert!(!unit_dir(root, "u-area").join("traces").exists());
    // A run asks no model for another while a switch is there to decide
    // about: it says so, and which.
    let status = ["state", "status", "--target", "."];
    let list = ["run", "--list", "--target", "."];
    for said in [harness(root, &status).said, harness(root, &list).said] {
        has(
            &said,
            &[
                "it prints something else with the memory checker on; the C it reads seems to \
                 offer a switch against that: have memory_checker_defines = \
                 [\"WORK_NO_SPARE_BYTES\"] under [oracle] in harness.toml",
                "after which it is measured again first, with no model; or `harness gen-driver \
                 u-area --promote` asks for a repair of it",
            ],
        );
    }

    // Its repair is asked for by itself, told what differed.
    let r = ask(root, &["gen-driver", "u-area", "--promote"]);
    has(
        &r.said,
        &[
            "it prints something else with the memory checker on, so a repair is asked for",
            "awaiting response",
        ],
    );
    let (repair, asked) = question(&unit_dir(root, "u-area").join("driver-traces"));
    has(
        asked["user"].as_str().unwrap(),
        &[
            "[GUIDANCE]",
            "plain: \"need -3 = 1\" with the memory checker: \"need -3 = 129\"",
            "whether such a size was enough",
        ],
    );
    let r = ask(root, &["gen-driver", "u-area", "--promote"]);
    has(&r.said, &["going on with d-", "awaiting response"]);
    assert_eq!(
        question(&unit_dir(root, "u-area").join("driver-traces")).0,
        repair
    );

    // Or the switch: every output says to measure it again, and the same
    // test program counts, with no model.
    set(root, SETTING);
    let why = "it printed something else with the memory checker on, and memory_checker_defines \
               was changed since";
    for said in [
        harness(root, &status).said,
        ask(root, &["migrate", "u-area"]).said,
    ] {
        let way = "; measure it again: `harness gen-driver u-area --measure-again`";
        has(&said, &[&format!("{why}{way}")]);
    }
    // A run makes that measure itself, leaves the question for a repair where
    // it is, and goes on to the Rust.
    let measured = format!(
        "u-area — its test program measured again, with no model (its check is out of date: \
         {why}), then its Rust"
    );
    has(&harness(root, &list).said, &[&measured]);
    let r = ask(root, &["run"]);
    has(
        &r.said,
        &[
            "u-area: its test program is measured again; no model is asked",
            "gen-driver: measured u-area's test program again",
            "u-area: its Rust",
            "u-area/traces/",
        ],
    );
    assert_eq!(
        question(&unit_dir(root, "u-area").join("driver-traces")).0,
        repair
    );
}

/// The kept answer of `unit`'s one try as an earlier harness left it: a failed
/// turn, and a repair of the Rust that waits for an answer, whose file is
/// given back. The note that it is kept stays.
fn as_an_earlier_harness_left_it(root: &Path, unit: &str) -> PathBuf {
    let dir = unit_dir(root, unit);
    let traces = dir.join("traces");
    let a_try = std::fs::read_dir(dir.join("attempts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .next()
        .unwrap();
    let asked = std::fs::read_dir(&traces)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".request.json"))
        .unwrap();
    let key = asked.file_name().unwrap().to_string_lossy()[..8].to_string();
    let response = std::fs::read(traces.join(format!("{key}.response.json"))).unwrap();
    let response: serde_json::Value = serde_json::from_slice(&response).unwrap();
    let text = response["text"].as_str().unwrap();
    edit_json(&a_try.join("attempt.json"), |a| {
        a["turns"] = serde_json::json!([{
            "kind": "translate",
            "request_key": key,
            "response_hash": harness_core::hash::bytes_hash(text.as_bytes()),
            "input_tokens": 0,
            "output_tokens": 0,
            "result": "oracle",
        }]);
    });
    let red = harness_core::Verdict::new(
        unit,
        harness_core::verdict::VerdictInputs::default(),
        vec![harness_core::verdict::Check {
            name: "sanitizers".into(),
            passed: false,
            detail: "sanitizer reported errors:\nERROR: AddressSanitizer: heap-buffer-overflow"
                .into(),
        }],
    );
    red.store(&a_try.join("attempt-verdict.json")).unwrap();
    let wrong = traces.join("deadbeef.request.json");
    std::fs::write(&wrong, std::fs::read(&asked).unwrap()).unwrap();
    wrong
}

#[test]
fn a_rust_beside_c_that_differs_when_checked_is_kept_and_judged_once_it_can_be() {
    let (tmp, _) = project("cli-checker-judge");
    let root = tmp.path();
    set(root, SETTING);
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = give_rust(root, "u-area", AREA_LOGIC, AREA_FFI);
    assert_eq!(r.code, 0, "{}", r.said);

    // The setting changed: out of date by name, and `verify --behind` takes
    // it. Without the switch the C prints otherwise when checked, and no
    // memory module means no checked run of the Rust: green as before.
    set(root, "");
    let status = |unit: &str| {
        let said = harness(root, &["state", "status", "--target", "."]).said;
        let line = (said.lines()).find(|l| l.starts_with(&format!("status: {unit} ")));
        (line.unwrap_or_default().to_string(), said)
    };
    let (line, said) = status("u-area");
    has(&line, &["out of date: ", "(memory_checker_defines)"]);
    has(&said, &["harness verify u-area", "no model is asked"]);
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(&r.said, &["u-area"]);
    let (line, _) = status("u-area");
    assert!(!line.contains("out of date"), "{line}");
    // Measured again, its test program is refused; the piece stays in Rust.
    let r = harness(
        root,
        &["gen-driver", "u-area", "--measure-again", "--target=."],
    );
    assert_eq!(r.code, 10, "{}", r.said);
    has(&r.said, &["u-area is in Rust, and stays so"]);

    // `u-store`: its own test program says nothing of the size, and passes.
    let r = give_test_program(root, "u-store", STORE_DRIVER);
    assert_eq!(r.code, 0, "{}", r.said);
    // Its Rust is right, but beside u-area's Rust the checked C of u-store
    // writes past the plain size.
    let r = give_rust(root, "u-store", STORE_LOGIC, STORE_FFI);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "u-store's Rust was not judged, and nothing is said against it",
            "heap-buffer-overflow",
            "The only one linked as Rust is u-area.",
            "Two things can be behind it. The C names the checker (src/store.c (lines",
            "or u-area's Rust does something wrong with memory",
            "`harness verify u-area` checks it by itself",
            "harness migrate u-area --from ",
            "have memory_checker_defines = [\"WORK_NO_SPARE_BYTES\"]",
            "This Rust is kept as it was answered",
        ],
    );
    let unit = unit_dir(root, "u-store");
    let traces = unit.join("traces");
    assert_eq!(unanswered(&traces), Vec::<PathBuf>::new());
    assert!(!unit.join("oracle-latest.json").exists());
    let tries: Vec<PathBuf> = std::fs::read_dir(unit.join("attempts"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(tries.len(), 1, "{tries:?}");
    let record = tries[0].join("attempt.json");
    let turns = || {
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
        json["turns"].as_array().unwrap().len()
    };
    assert_eq!(turns(), 0, "the answer is no failed turn");
    assert!(!r.said.contains("no model can"), "{}", r.said);

    let wrong = as_an_earlier_harness_left_it(root, "u-store");
    let r = ask(root, &["migrate", "u-store", "--promote"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "waits for a repair of the Rust that should not have been asked for",
            "withdrawn/deadbeef.request.json",
            "nothing is said against it",
        ],
    );
    assert!(!wrong.exists() && tries[0].join("withdrawn/deadbeef.request.json").exists());
    let kept = std::fs::read_to_string(tries[0].join("not-judged.json")).unwrap();
    has(
        &kept,
        &["\"request\": \"deadbeef\"", "\"result\": \"oracle\""],
    );
    assert_eq!(turns(), 0);
    assert_eq!(unanswered(&traces), Vec::<PathBuf>::new());

    // The switch set: both test programs are measured again (no model), and
    // the same answer is judged, and accepted.
    set(root, SETTING);
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = harness(
        root,
        &["gen-driver", "u-store", "--measure-again", "--target=."],
    );
    assert_eq!(r.code, 0, "{}", r.said);
    let r = ask(root, &["migrate", "u-store", "--promote"]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(&r.said, &["promoted and verified"]);
    assert_eq!(unanswered(&traces), Vec::<PathBuf>::new());
    // The program itself, built with both pieces' Rust and with the setting
    // in place: given the switch, its C would not compile ([`PAD_H`]).
    set(
        root,
        &format!("{SETTING}\n[oracle.whole_program]\nargs = [\"-c\"]\n"),
    );
    let outside = TempDir::new("cli-checker-built");
    let to = outside.path().join("built");
    let r = harness(
        root,
        &["build", "--target", ".", "--to", to.to_str().unwrap()],
    );
    assert_eq!(r.code, 0, "{}", r.said);
    // Judged: what was said while it could not be is put away.
    assert!(!tries[0].join("not-judged.json").exists());
    assert!(tries[0].join("withdrawn/not-judged.json").exists());
}

/// Rust in use whose re-check ends with no verdict: that is no pass and no
/// failure. It is stored, every command says it and what to do, `verify
/// --behind` goes on with the other pieces and ends with 1, and the next
/// verdict on the piece ends it.
#[test]
fn a_recheck_that_ends_with_no_verdict_is_said_everywhere_until_there_is_one() {
    let tail_c = "#include \"tail.h\"\nint tail_twice(int n) { return n * 2; }\n";
    let (tmp, _) = project_with(
        "cli-checker-recheck",
        &[
            ("src/tail.c", tail_c),
            ("src/tail.h", "int tail_twice(int n);\n"),
        ],
    );
    let root = tmp.path();
    set(root, SETTING);
    let config = root.join("harness.toml");
    let with_the_switch = std::fs::read_to_string(&config).unwrap();
    let tail_driver = "#include <stdio.h>\n#include \"tail.h\"\nint main(void) {\n  \
                       for (int i = -9; i < 9; i++) printf(\"%d\\n\", tail_twice(i));\n  \
                       return 0;\n}\n";
    let tail_logic = "/// Twice `n`.\npub fn twice(n: i32) -> i32 {\n    n * 2\n}\n";
    let tail_ffi = "use crate::logic;\n\n#[no_mangle]\npub extern \"C\" fn tail_twice(n: i32) -> \
                    i32 {\n    logic::twice(n)\n}\n";
    for (unit, driver, logic, ffi) in [
        ("u-area", AREA_PRINTS_THE_SIZE, AREA_LOGIC, AREA_FFI),
        ("u-store", STORE_DRIVER, STORE_LOGIC, STORE_FFI),
        ("u-tail", tail_driver, tail_logic, tail_ffi),
    ] {
        let r = give_test_program(root, unit, driver);
        assert_eq!(r.code, 0, "{unit}: {}", r.said);
        let r = give_rust(root, unit, logic, ffi);
        assert_eq!(r.code, 0, "{unit}: {}", r.said);
    }
    let whole = "\n[oracle.whole_program]\nargs = [\"-c\"]\n";
    let line_of = |unit: &str| {
        let said = harness(root, &["state", "status", "--target", "."]).said;
        let line = said
            .lines()
            .find(|l| l.starts_with(&format!("status: {unit} ")));
        line.unwrap_or_default().to_string()
    };
    let note = unit_dir(root, "u-store").join("oracle-not-judged.json");
    let verdict = || std::fs::read(unit_dir(root, "u-store").join("oracle-latest.json")).unwrap();
    let before = verdict();

    // Without the switch u-store's own C writes past the size u-area's Rust
    // says: nobody can say anything of u-store's Rust.
    set(root, whole);
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "u-store's Rust was not judged, and nothing is said against it",
            "u-store's Rust stays in use, and its last verdict stays on record",
            "(3 of 3)",
            "u-tail GREEN",
            "verify: 2 pieces re-checked on the program as it stands — all green",
            "verify: 1 piece could not be judged, and does not count as checked:",
            "verify:   u-store — look at the Rust of that piece first (`harness verify u-area",
        ],
    );
    let stored = std::fs::read_to_string(&note).unwrap();
    has(
        &stored,
        &["\"pieces\": [", "\"u-area\"", "Two things can be behind it"],
    );
    assert_eq!(verdict(), before, "its last verdict stands");
    let line = line_of("u-store");
    has(
        &line,
        &[
            "[verified; not judged since]",
            "its newest check ended with no verdict on it",
            "the Rust of u-area has a part in that",
            "`harness verify u-store",
        ],
    );
    assert!(line_of("u-tail").contains("green (fresh)"));

    // Every other command that shows the piece.
    let r = harness(root, &["run", "--list", "--target", "."]);
    has(
        &r.said,
        &[
            "run: left out: u-store — needs attention first: ",
            "ended with no verdict",
        ],
    );
    let outside = TempDir::new("cli-checker-recheck-built");
    let to = outside.path().join("built");
    let r = harness(
        root,
        &["build", "--target", ".", "--to", to.to_str().unwrap()],
    );
    assert_eq!(r.code, 0, "{}", r.said);
    has(
        &r.said,
        &["build: u-store: its newest check ended with no verdict"],
    );

    // Tried again it is said again, and is no verdict either.
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &["(1 of 1)", "its newest check ended with no verdict on it"],
    );
    assert!(!r.said.contains("u-tail"), "{}", r.said);

    // Judged again once it can be: current, and what was kept is put away.
    std::fs::write(&config, with_the_switch).unwrap();
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    assert!(!note.exists());
    assert!(unit_dir(root, "u-store")
        .join("withdrawn/oracle-not-judged.json")
        .exists());
    let line = line_of("u-store");
    has(&line, &["[verified]", "green (fresh)"]);
}

/// Three pieces, u-one, u-two and u-three ([`answered`]).
fn three_answered(tag: &str, c: &str, more: &str, setting: &str) -> TempDir {
    answered(tag, &["one", "two", "three"], c, more, setting)
}

/// Pieces u-<name>, whose C is `c` with a name of its own (`store_sum` in it
/// reads `<name>_sum`), each with its test program in place and an answer for
/// its Rust on file; u-area is in Rust. The harness.toml gets the lines
/// `more`, and `setting` while the test programs are made.
fn answered(tag: &str, names: &[&str], c: &str, more: &str, setting: &str) -> TempDir {
    let mut files: Vec<(String, String)> = Vec::new();
    for name in names {
        files.push((
            format!("src/{name}.c"),
            format!(
                "#include \"sums.h\"\n{}",
                c.replace("store_sum", &format!("{name}_sum"))
            ),
        ));
    }
    files.push((
        "src/sums.h".into(),
        (names.iter())
            .map(|name| format!("int {name}_sum(int n);\n"))
            .collect(),
    ));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let (tmp, _) = project_with(tag, &files);
    let root = tmp.path();
    set(root, more);
    set(root, SETTING);
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = give_rust(root, "u-area", AREA_LOGIC, AREA_FFI);
    assert_eq!(r.code, 0, "{}", r.said);
    set(root, setting);
    // Each piece's test program, and its answer on file.
    for name in names {
        let unit = format!("u-{name}");
        let call = format!("{name}_sum");
        let driver = STORE_DRIVER
            .replace("work.h", "sums.h")
            .replace("store_sum", &call);
        let r = give_test_program(root, &unit, &driver);
        assert_eq!(r.code, 0, "{}", r.said);
        let r = ask(root, &["migrate", &unit, "--promote"]);
        has(&r.said, &["awaiting response"]);
        let (asked, _) = question(&unit_dir(root, &unit).join("traces"));
        let ffi = STORE_FFI.replace("store_sum", &call);
        answer(
            &asked,
            &[
                ("src/logic.rs", "rust", STORE_LOGIC),
                ("src/ffi.rs", "rust", &ffi),
            ],
        );
    }
    tmp
}

/// Three answers in a row the judge can say nothing of: `run` says what
/// they are, and blames no set-up. Once the switch is set, the same command
/// measures each test program again and judges each answer, and asks no model.
#[test]
fn three_pieces_not_judged_in_a_row_are_no_fault_of_the_set_up() {
    let tmp = three_answered("cli-checker-three", STORE_C, "", "");
    let root = tmp.path();
    // u-store comes in between with no test program: set it aside.
    set_aside(root, "u-store");
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "run: stopped after the Rust of 3 pieces in a row could not be judged",
            "the set-up is not the cause, and this is no verdict on that Rust",
            "the Rust of u-area has a part in that",
            "Their answers are kept: once what the lines above say is done",
            "judges those answers, which asks a model only if the judge says no",
        ],
    );
    assert!(!r.said.contains("doctor"), "{}", r.said);
    // What is kept is said, with the command that judges it.
    let r = ask(root, &["run", "--list"]);
    has(
        &r.said,
        &[
            "its answer is kept, not judged yet: judged first, which asks a model only if the \
             judge says no to it)",
        ],
    );
    let r = harness(root, &["state", "status", "--target", "."]);
    has(
        &r.said,
        &[
            " is kept, not judged yet: `harness migrate u-one",
            "--provider external --model fixture-model` judges it",
        ],
    );

    // The switch they name is set, and nothing else is typed.
    set(root, SETTING);
    let r = ask(root, &["run", "--list"]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(
        &r.said,
        &[
            "run: would move 3 pieces",
            "its test program measured again, with no model (its check is out of date: ",
            ", then its Rust (its answer is kept, not judged yet: judged then, which asks a \
             model only if the judge says no to it)",
        ],
    );
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 0, "{}", r.said);
    for name in ["one", "two", "three"] {
        has(
            &r.said,
            &[
                &format!("u-{name}: its test program is measured again; no model is asked"),
                &format!("gen-driver: measured u-{name}'s test program again"),
                &format!("u-{name}: in Rust and accepted"),
            ],
        );
        let traces = unit_dir(root, &format!("u-{name}")).join("traces");
        assert_eq!(requests(&traces), 1, "one question ever");
        assert_eq!(
            requests(&unit_dir(root, &format!("u-{name}")).join("driver-traces")),
            1
        );
    }
    assert!(!r.said.contains("awaiting response"), "{}", r.said);
    has(&r.said, &[": 3 pieces moved"]);
}

/// Three pieces in a row whose wrong question for a repair, of an earlier
/// harness, is taken back: their answers were there before, so the run bought
/// nothing and goes past them.
#[test]
fn answers_kept_again_after_a_wrong_question_stop_no_run() {
    let tmp = three_answered("cli-checker-taken-back", STORE_C, "", "");
    let root = tmp.path();
    set_aside(root, "u-store");
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(&r.said, &["run: stopped after the Rust of 3 pieces in a"]);
    let units = ["u-one", "u-two", "u-three"];
    for unit in units {
        let wrong = as_an_earlier_harness_left_it(root, unit);
        // It kept no answer.
        let attempts = unit_dir(root, unit).join("attempts");
        let a_try = std::fs::read_dir(attempts).unwrap().next().unwrap();
        std::fs::remove_file(a_try.unwrap().path().join("not-judged.json")).unwrap();
        assert!(wrong.exists());
    }
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 10, "{}", r.said);
    for unit in units {
        has(&r.said, &[&format!("{unit}: not moved — its Rust could")]);
    }
    let taken = r.said.matches("The question is taken back").count();
    assert_eq!(taken, 3, "{}", r.said);
    assert!(!r.said.contains("run: stopped"), "{}", r.said);
}

/// The C of [`answered`]'s pieces, which waits for ever while the file
/// `busy-<name>_sum` is in the folder of `turns`. Asked as it runs, so the
/// question for the Rust stays what it was.
fn c_that_waits_when_told(turns: &common::Turns) -> String {
    let wait = format!(
        "if (access(\"{}/busy-store_sum\", F_OK) == 0) for (;;) sleep(1);\n  \
         int size = area_need(n);",
        turns.dir().display()
    );
    format!(
        "#include <unistd.h>\n{}",
        STORE_C.replace("int size = area_need(n);", &wait)
    )
}

/// Three pieces that can never be judged (another piece's Rust may hang under
/// them) stop the run that got their answers, which names the way round, and
/// no run after that: it goes past them to the piece that comes later.
#[test]
fn pieces_that_cannot_be_judged_keep_no_later_run_from_the_others() {
    let turns = common::Turns::new("cli-checker-later");
    let c = c_that_waits_when_told(&turns);
    let names = ["one", "two", "three", "zero"];
    let more = "timeout_secs = 20\n";
    let tmp = answered("cli-checker-later", &names, &c, more, SETTING);
    let root = tmp.path();
    set_aside(root, "u-store");
    for name in ["one", "two", "three"] {
        std::fs::write(turns.dir().join(format!("busy-{name}_sum")), "").unwrap();
    }
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "run: stopped after the Rust of 3 pieces in a row could not be judged",
            "It goes on to the later pieces then even if these cannot be judged yet; to take the \
             next one now: `harness migrate u-zero",
        ],
    );
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 10, "{}", r.said);
    has(
        &r.said,
        &[
            "u-zero: in Rust and accepted",
            ": 1 of 4 pieces moved; not moved: u-one, u-three and u-two",
        ],
    );
    assert!(!r.said.contains("run: stopped"), "{}", r.said);
}

/// One piece whose C does not end between two whose test programs the memory
/// checker stops: the run names each with its own reason.
#[test]
fn three_pieces_not_judged_for_two_reasons_are_told_apart() {
    let turns = common::Turns::new("cli-checker-mixed");
    let c = c_that_waits_when_told(&turns);
    let tmp = three_answered("cli-checker-mixed", &c, "timeout_secs = 20\n", "");
    let root = tmp.path();
    set_aside(root, "u-store");
    std::fs::write(turns.dir().join("busy-three_sum"), "").unwrap();
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 1, "{}", r.said);
    let last = r.said.lines().last().unwrap();
    has(
        last,
        &[
            "the test programs of u-one and u-two already do something else with the memory checker",
            "while the Rust of u-three was judged, so this machine is too busy",
            "once the machine has little else to do, or that time is longer, and once what the \
             lines above say is done",
        ],
    );
    assert!(!last.contains("the set-up is not the cause"), "{last}");
}

/// On a machine that ends no run of the C in time, a run stops after three
/// pieces whose Rust could not be judged, and names the machine and the time
/// limit: with a connected model each further one would be paid for in vain.
#[test]
fn three_pieces_whose_c_does_not_end_stop_the_run_and_name_the_machine() {
    let (tmp, slow) = answered_slowly("cli-checker-slow", &["one", "two", "three"]);
    let root = tmp.path();
    slow.busy();
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "run: stopped after the Rust of 3 pieces in a row could not be judged",
            "with the C itself did not end in time or could not be started while the Rust of \
             u-one, u-three and u-two was judged, so this machine is too busy",
            "`timeout_secs` under `[oracle]` in harness.toml",
            "the Rust of u-area was linked here: if it passes, that Rust is the suspect",
        ],
    );
    let last = r.said.lines().last().unwrap();
    assert!(!last.contains("memory checker"), "{last}");

    // The machine has time again: the same answers are judged.
    slow.calm();
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(&r.said, &[": 3 pieces moved"]);
    assert!(!r.said.contains("awaiting response"), "{}", r.said);
}

/// On a machine too busy for the Rust of three pieces in a row, one run of
/// each is cut off where the C ended: a run stops there too, since every
/// further answer would be paid for and judged no better, and names the
/// machine, never the memory checker. Judged again, the answers it had count
/// for nothing.
#[test]
fn three_pieces_whose_rust_does_not_end_stop_the_run_and_name_the_machine() {
    let names = ["one", "two", "three"];
    let turns = names.map(|name| common::Turns::new(&format!("cli-checker-rust-{name}")));
    // The C opens a file, so that its Rust may.
    let c = format!(
        "#include <stdio.h>\n{}",
        STORE_C.replace(
            "  int sum = 0;\n",
            "  int sum = 0;\n  FILE* f = fopen(\"/nonexistent/f\", \"r\");\n  if (f) fclose(f);\n"
        )
    );
    let tmp = three_answered("cli-checker-rust-slow", &c, "timeout_secs = 20\n", SETTING);
    let root = tmp.path();
    set_aside(root, "u-store");
    for (name, turns) in names.iter().zip(&turns) {
        // In the place of the answer on file.
        let traces = unit_dir(root, &format!("u-{name}")).join("traces");
        let asked = std::fs::read_dir(traces)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.to_string_lossy().ends_with(".request.json"))
            .unwrap();
        let logic = STORE_LOGIC.replace(
            "pub fn sum(n: i32) -> i32 {\n",
            &format!(
                "pub fn sum(n: i32) -> i32 {{\n    \
                 static ONCE: std::sync::Once = std::sync::Once::new();\n    \
                 ONCE.call_once(|| {{\n        \
                 if let Ok(mut f) = std::fs::File::open({:?}) {{\n            \
                 let mut got = [0u8; 1];\n            \
                 let _ = std::io::Read::read(&mut f, &mut got);\n            \
                 while got != *b\"x\" {{\n                std::hint::spin_loop();\n            \
                 }}\n        }}\n    }});\n",
                turns.dir().join("turns").display().to_string()
            ),
        );
        assert_ne!(logic, STORE_LOGIC);
        let ffi = STORE_FFI.replace("store_sum", &format!("{name}_sum"));
        answer(
            &asked,
            &[
                ("src/logic.rs", "rust", &logic),
                ("src/ffi.rs", "rust", &ffi),
            ],
        );
        turns.say(&format!("n{}", "x".repeat(400)));
    }
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "run: stopped after the Rust of 3 pieces in a row could not be judged",
            "runs with the Rust of u-one, u-three and u-two did not end in time or could not be \
             started, for the first time, where the C ended, so this machine is too busy",
        ],
    );
    let last = r.said.lines().last().unwrap();
    for not in ["memory checker", "the C itself", "not the cause"] {
        assert!(!last.contains(not), "{not}: {last}");
    }
    assert!(!r.said.contains("doctor"), "{}", r.said);

    // The machine has time again: the same answers are judged.
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(&r.said, &[": 3 pieces moved"]);
    assert!(!r.said.contains("awaiting response"), "{}", r.said);
}

/// The test program of a kept answer ends with the C of every piece: a second
/// time, it is the Rust linked with it that is named, not the machine. Before
/// that, status says that the measure passed.
#[test]
fn a_kept_answer_whose_test_program_ends_with_the_c_alone_names_the_linked_rust() {
    let (tmp, slow) = answered_slowly("cli-checker-slow-kept", &["one"]);
    let root = tmp.path();
    slow.busy();
    let r = ask(root, &["migrate", "u-one"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(&r.said, &["A busy machine does that too"]);
    // What the cockpit's card and an MCP client are told of it.
    let ledger = harness_core::ledger::Ledger::new(root.to_path_buf());
    let told = || {
        let waiting = harness_core::waiting::waiting_tries(&ledger, "u-one").unwrap();
        waiting[0].not_judged.clone().unwrap()
    };
    let since = "That measure was made since, and it passed.";
    assert!(!told().contains(since), "{}", told());
    slow.measure_one(root);
    has(&told(), &["if it passes, that Rust is the suspect.", since]);
    let r = ask(root, &["migrate", "u-one"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            "ended with the C of every piece when it was measured since",
            "the Rust of u-area, linked here, is the suspect",
            "`harness verify u-area",
        ],
    );
    assert!(!r.said.contains("A busy machine does that"), "{}", r.said);
}

/// The same of a piece in Rust that is checked again.
#[test]
fn a_piece_in_rust_whose_test_program_ends_with_the_c_alone_names_the_linked_rust() {
    let (tmp, slow) = answered_slowly("cli-checker-slow-in-rust", &["one"]);
    let root = tmp.path();
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 0, "{}", r.said);
    slow.busy();
    let verify = || {
        let r = harness(root, &["verify", "u-one", "--target", "."]);
        assert_eq!(r.code, 1, "{}", r.said);
        r.said
    };
    has(&verify(), &["A busy machine does that too"]);
    has(
        &verify(),
        &[
            "for the second time in a row",
            "`harness gen-driver u-one --measure-again",
            "if it passes, the Rust of u-area, linked here, is the suspect",
        ],
    );
    slow.measure_one(root);
    let said = harness(root, &["state", "status", "--target", "."]).said;
    let line = said.lines().find(|l| l.contains("u-one ["));
    has(
        line.unwrap(),
        &[
            "it ended with the C of every piece when it was measured since",
            "the Rust of u-area, linked here, is the suspect",
        ],
    );
}

/// Whether the C of [`answered_slowly`]'s pieces ends: it does not while a
/// file is there.
struct Slow(common::Turns);

impl Slow {
    fn file(&self) -> std::path::PathBuf {
        self.0.dir().join("busy")
    }

    fn busy(&self) {
        std::fs::write(self.file(), "").unwrap();
    }

    fn calm(&self) {
        std::fs::remove_file(self.file()).unwrap();
    }

    /// Measure u-one's test program while the machine has time.
    fn measure_one(&self, root: &Path) {
        self.calm();
        let r = harness(
            root,
            &["gen-driver", "u-one", "--measure-again", "--target", "."],
        );
        assert_eq!(r.code, 0, "{}", r.said);
        self.busy();
    }
}

/// [`answered`] with C that does not end while the machine is busy.
fn answered_slowly(tag: &str, names: &[&str]) -> (TempDir, Slow) {
    let slow = Slow(common::Turns::new(tag));
    // Asked as it runs, so the question for the Rust stays what it was.
    let wait = format!(
        "if (access(\"{}\", F_OK) == 0) for (;;) sleep(1);\n  int size = area_need(n);",
        slow.file().display()
    );
    let c = format!(
        "#include <unistd.h>\n{}",
        STORE_C.replace("int size = area_need(n);", &wait)
    );
    let tmp = answered(tag, names, &c, "timeout_secs = 20\n", SETTING);
    set_aside(tmp.path(), "u-store");
    (tmp, slow)
}

/// An answer is kept for the C it was given: the C changed, nothing of it is
/// said to wait, and it does not hide what the judge said of the next one.
#[test]
fn an_answer_kept_for_c_that_changed_waits_for_nothing() {
    let (tmp, _) = project("cli-checker-older-c");
    let root = tmp.path();
    set(root, SETTING);
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = give_rust(root, "u-area", AREA_LOGIC, AREA_FFI);
    assert_eq!(r.code, 0, "{}", r.said);
    set(root, "");
    let r = give_test_program(root, "u-store", STORE_DRIVER);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = give_rust(root, "u-store", STORE_LOGIC, STORE_FFI);
    assert_eq!(r.code, 1, "{}", r.said);
    let said_of_it = || {
        let status = harness(root, &["state", "status", "--target", "."]).said;
        let list = ask(root, &["run", "--list"]).said;
        let of = |said: &str| {
            (said.lines())
                .filter(|l| l.contains("u-store"))
                .map(|l| format!("{l}\n"))
                .collect::<String>()
        };
        (of(&status), of(&list))
    };
    let (status, list) = said_of_it();
    has(&status, &["is kept, not judged yet"]);
    has(&list, &["its answer is kept, not judged yet"]);

    // Its C changes, and the switch is there from now on.
    set(root, SETTING);
    let config = root.join("harness.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text + "\n[llm.migrate]\nmax_repairs = 0\n").unwrap();
    let c = STORE_C.replace("sum += area[PAD + i];", "sum += 2 * area[PAD + i];");
    assert_ne!(c, STORE_C);
    std::fs::write(root.join("src/store.c"), c).unwrap();
    for command in [&["scan", "--target=."][..], &["plan", "--target=."]] {
        let r = harness(root, command);
        assert_eq!(r.code, 0, "{}", r.said);
    }
    let (status, list) = said_of_it();
    for said in [&status, &list] {
        assert!(!said.contains("kept"), "{said}");
        assert!(!said.contains("waits"), "{said}");
    }
    // The test program was of the other C: measured again first, as the
    // words say, since that asks no model.
    has(
        &list,
        &[
            "u-store — its test program measured again, with no model (its check is out of date: \
             it was checked on other C than the piece has now), then its Rust",
        ],
    );

    // A run measures it, asks for the Rust anew, and the judge says no.
    let r = ask(root, &["run"]);
    has(
        &r.said,
        &[
            "gen-driver: measured u-store's test program again",
            "awaiting response",
        ],
    );
    assert_eq!(
        requests(&unit_dir(root, "u-store").join("driver-traces")),
        1
    );
    let (asked, _) = question(&unit_dir(root, "u-store").join("traces"));
    answer(
        &asked,
        &[
            ("src/logic.rs", "rust", STORE_LOGIC),
            ("src/ffi.rs", "rust", STORE_FFI),
        ],
    );
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 10, "{}", r.said);
    let (status, list) = said_of_it();
    assert!(!status.contains("kept"), "{status}");
    has(
        &list,
        &["run: left out: u-store — the judge said no at its last check"],
    );
}

/// `u-area` in Rust, and `u-store`'s Rust answered beside it and kept: the
/// judge can say nothing of it without the switch, which is not set. `who`
/// goes on the commands that ask for `u-store`'s Rust; what the last said.
fn one_kept_answer(tag: &str, who: &[&str]) -> (TempDir, String) {
    let (tmp, _) = project(tag);
    let root = tmp.path();
    set(root, SETTING);
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = give_rust(root, "u-area", AREA_LOGIC, AREA_FFI);
    assert_eq!(r.code, 0, "{}", r.said);
    set(root, "");
    let r = give_test_program(root, "u-store", STORE_DRIVER);
    assert_eq!(r.code, 0, "{}", r.said);
    let migrate = [&["migrate", "u-store"][..], who].concat();
    let r = ask(root, &migrate);
    has(&r.said, &["awaiting response"]);
    let traces = unit_dir(root, "u-store").join("traces");
    let chat = traces.join("chat");
    let (asked, _) = question(if chat.is_dir() { &chat } else { &traces });
    answer(
        &asked,
        &[
            ("src/logic.rs", "rust", STORE_LOGIC),
            ("src/ffi.rs", "rust", STORE_FFI),
        ],
    );
    let r = ask(root, &migrate);
    assert_eq!(r.code, 1, "{}", r.said);
    has(&r.said, &["This Rust is kept as it was answered"]);
    (tmp, r.said)
}

/// The command `said` names between backticks that starts with `start`, typed
/// as it stands.
#[track_caller]
fn type_it(root: &Path, said: &str, start: &str) -> Run {
    let from = said.find(&format!("`{start}")).unwrap_or_else(|| {
        panic!("no command {start:?} in:\n{said}");
    }) + 1;
    let words = &said[from..from + said[from..].find('`').unwrap()];
    let args: Vec<&str> = words.split(' ').skip(1).collect();
    harness(root, &args)
}

/// An answer the cockpit's chat asked for is no try of a run's: its question
/// would be put again, or paid for again. The run leaves the piece out, names
/// the reason and the command that judges it, and asks nothing; that command
/// judges the answer. The same for one of another model.
#[test]
fn a_run_leaves_a_kept_answer_of_the_chats_to_its_own_command() {
    let (tmp, said) = one_kept_answer("cli-checker-chat", &["--requester=chat"]);
    let root = tmp.path();
    let traces = unit_dir(root, "u-store").join("traces");
    // No run judges it, so none is named.
    assert!(!said.contains("harness run"), "{said}");
    has(&said, &["Once that is done, judge it with "]);

    let command = "`harness migrate u-store --requester=chat --provider external --model \
                   fixture-model` judges it, and asks a model only if the judge says no to it";
    let left = format!(
        "run: left out: u-store — its Rust is kept, not judged yet; a run goes on with its own \
         tries only, and this one was asked for in the cockpit's chat: {command}; or `harness \
         drop-try u-store --attempt="
    );
    let list = ask(root, &["run", "--list"]);
    assert_eq!(list.code, 0, "{}", list.said);
    has(&list.said, &["run: nothing to move now", &left]);
    let r = ask(root, &["run"]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(&r.said, &["run: nothing to move now", &left]);
    let status = harness(root, &["state", "status", "--target", "."]);
    has(&status.said, &[command]);
    // The chat's question is the only one ever put.
    assert_eq!((requests(&traces), requests(&traces.join("chat"))), (0, 1));

    // The switch is set: its test program comes first, and both commands do
    // as the line says.
    set(root, SETTING);
    let r = ask(root, &["run"]);
    has(
        &r.said,
        &[
            "in the cockpit's chat: its test program comes first (`harness gen-driver u-store \
             --measure-again`), then `harness migrate u-store --requester=chat",
        ],
    );
    let measured = type_it(root, &r.said, "harness gen-driver u-store");
    assert_eq!(measured.code, 0, "{}", measured.said);
    let judged = type_it(root, &r.said, "harness migrate u-store");
    assert_eq!(judged.code, 0, "{}", judged.said);
    has(&judged.said, &["promoted and verified"]);
    assert_eq!((requests(&traces), requests(&traces.join("chat"))), (0, 1));
}

/// What is said of a kept answer is true of the run that would go on: not of
/// one that asks another model, nor of a piece whose last check said no. And
/// an answer to C that changed since is not said to be judged again.
#[test]
fn what_a_kept_answer_promises_holds_for_whoever_goes_on() {
    let (tmp, said) = one_kept_answer("cli-checker-promise", &[]);
    let root = tmp.path();
    has(
        &said,
        &[
            "`harness run --target=. --provider=external --model=fixture-model` does the rest",
            "That asks a model only if the judge says no to it.",
        ],
    );
    let r = harness(
        root,
        &[
            "run",
            "--target=.",
            "--provider=external",
            "--model=another",
        ],
    );
    has(
        &r.said,
        &["and this one was asked of fixture-model through external: `harness migrate u-store "],
    );
    let unit = unit_dir(root, "u-store");
    let traces = unit.join("traces");
    assert_eq!(requests(&traces), 1);

    // Its last check said no, of Rust that was taken back since: a run leaves
    // the piece out for that, and is not said to do the rest.
    let red = harness_core::Verdict::new(
        "u-store",
        harness_core::verdict::VerdictInputs::default(),
        vec![harness_core::verdict::Check {
            name: "sanitizers".into(),
            passed: false,
            detail: "sanitizer reported errors:\nERROR: AddressSanitizer: heap-buffer-overflow"
                .into(),
        }],
    );
    red.store(&unit.join("oracle-latest.json")).unwrap();
    let r = ask(root, &["migrate", "u-store"]);
    assert_eq!(r.code, 1, "{}", r.said);
    has(&r.said, &["Once that is done, judge it with "]);
    assert!(!r.said.contains("harness run"), "{}", r.said);
    has(
        &ask(root, &["run", "--list"]).said,
        &["run: left out: u-store — "],
    );
    std::fs::remove_file(unit.join("oracle-latest.json")).unwrap();

    // An earlier harness's question for a repair, taken back: what becomes of
    // the answer is said by whose C it is.
    let (asked, key) = (std::fs::read_dir(&traces).unwrap().flatten())
        .map(|e| e.path())
        .find_map(|p| {
            let name = p.file_name()?.to_str()?.to_string();
            Some((p, name.strip_suffix(".request.json")?.to_string()))
        })
        .unwrap();
    let try_dir = (std::fs::read_dir(unit.join("attempts")).unwrap().flatten())
        .next()
        .unwrap()
        .path();
    for (name, same_c, says) in [
        (
            "deadbeef",
            true,
            "holds is kept: once the piece can be judged, `harness migrate u-store --provider \
             external --model fixture-model` judges it, and asks a model only if",
        ),
        (
            "deadbee5",
            false,
            "holds is not judged again, since the piece's C changed after it was asked for",
        ),
    ] {
        edit_json(&try_dir.join("attempt.json"), |a| {
            if !same_c {
                a["unit_source"] = "blake3:other".into();
            }
            // Which question it waits on is told by what the question lists.
            a["turns"] = serde_json::json!([{
                "kind": "translate", "request_key": key, "response_hash": "blake3:x",
                "input_tokens": 0, "output_tokens": 0, "result": "oracle",
            }]);
        });
        red.store(&try_dir.join("attempt-verdict.json")).unwrap();
        let wrong = traces.join(format!("{name}.request.json"));
        std::fs::write(&wrong, std::fs::read(&asked).unwrap()).unwrap();
        edit_json(&wrong, |q| {
            let user = q["user"].as_str().unwrap().to_string();
            q["user"] = (user + "\n[HISTORY]\n1. translate -> oracle\n\n").into();
        });
        let r = ask(root, &["migrate", "u-store"]);
        has(&r.said, &["The question is taken back", says]);
        assert_eq!(r.said.contains("judges it"), same_c, "{}", r.said);
    }
}

/// The words of every question changed after an answer was kept (a setting
/// that is part of them): the command judges that answer all the same, and so
/// does a run, as both say; no question is put. Where a new answer could not
/// fit any more, that is no reason against the one that is there.
#[test]
fn a_kept_answer_is_judged_after_the_words_of_its_question_changed() {
    for run in [false, true] {
        let (tmp, _) = one_kept_answer(&format!("cli-checker-words-{run}"), &[]);
        let root = tmp.path();
        let traces = unit_dir(root, "u-store").join("traces");
        set(root, SETTING);
        let config = root.join("harness.toml");
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(&config, text + "\n[llm.migrate]\nmax_tokens = 9000\n").unwrap();
        let said = harness(root, &["state", "status", "--target", "."]).said;
        has(
            &said,
            &["judges it, and asks a model only if the judge says no to it\n"],
        );
        let done = if run {
            ask(root, &["run"])
        } else {
            let r = type_it(root, &said, "harness migrate u-store");
            assert_eq!(r.code, 1, "{}", r.said);
            let measured = type_it(root, &r.said, "harness gen-driver u-store");
            assert_eq!(measured.code, 0, "{}", measured.said);
            let r = type_it(root, &said, "harness migrate u-store");
            has(
                &r.said,
                &[" is kept, and is judged now: this asks a model only if the judge says no to it"],
            );
            r
        };
        assert_eq!(done.code, 0, "{}", done.said);
        has(&done.said, &["promoted and verified"]);
        assert_eq!(requests(&traces), 1, "no question was put");
    }
}

/// A later try for the same C ended red: the piece reads so, and nothing says
/// that the older answer is still to be judged. Asked for by its command, it
/// is judged before a model is asked anew, as nobody ever judged it.
#[test]
fn a_piece_whose_later_try_ended_red_does_not_read_as_kept() {
    let (tmp, _) = one_kept_answer("cli-checker-later", &[]);
    let root = tmp.path();
    let traces = unit_dir(root, "u-store").join("traces");
    set(root, SETTING);
    let config = root.join("harness.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text + "\n[llm.migrate]\nmax_repairs = 0\n").unwrap();
    let r = harness(
        root,
        &["gen-driver", "u-store", "--measure-again", "--target=."],
    );
    assert_eq!(r.code, 0, "{}", r.said);
    let other = [
        "migrate",
        "u-store",
        "--target=.",
        "--provider=external",
        "--model=another",
    ];
    has(&harness(root, &other).said, &["awaiting response"]);
    let (asked, _) = question(&traces);
    let wrong = STORE_LOGIC.replace("& 0xff", "& 0x7f");
    assert_ne!(wrong, STORE_LOGIC);
    answer(
        &asked,
        &[
            ("src/logic.rs", "rust", &wrong),
            ("src/ffi.rs", "rust", STORE_FFI),
        ],
    );
    let r = harness(root, &other);
    assert_eq!(r.code, 10, "{}", r.said);
    has(&r.said, &["-> RED"]);

    let status = harness(root, &["state", "status", "--target", "."]).said;
    assert!(!status.contains("is kept"), "{status}");
    has(
        &status,
        &[
            ": its answer was never judged, and a later try has finished since: `harness migrate \
             u-store --provider external --model fixture-model` judges it, and asks a model only \
             if the judge says no to it\n",
        ],
    );
    has(
        &ask(root, &["run", "--list"]).said,
        &["run: left out: u-store — the judge said no at its last check"],
    );
    let r = ask(root, &["run"]);
    assert_eq!(requests(&traces), 2, "a run asks nothing: {}", r.said);
    let r = ask(root, &["migrate", "u-store", "--retry"]);
    assert_eq!(r.code, 0, "{}", r.said);
    has(&r.said, &["is judged now", "promoted and verified"]);
    assert_eq!(requests(&traces), 2, "no question was put");
}

/// The words of a question changed before anybody answered it: the older one
/// stays where it is and nothing waits for it any more. Status and the list
/// say that the newer one took its place, and once the piece is in Rust that
/// it was left unanswered. An answer to it is judged for as long as that
/// helps.
#[test]
fn a_question_nobody_answered_is_said_to_be_replaced_then_left() {
    let (tmp, _) = project("cli-checker-replaced");
    let root = tmp.path();
    set(root, SETTING);
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    assert_eq!(r.code, 0, "{}", r.said);
    has(
        &ask(root, &["migrate", "u-area", "--promote"]).said,
        &["awaiting response"],
    );
    let said = || {
        let status = harness(root, &["state", "status", "--target", "."]).said;
        (status, ask(root, &["run", "--list"]).said)
    };
    let replaced =
        "its question was replaced by a newer one; an answer to it would still be judged";
    let (status, list) = said();
    assert!(!status.contains(replaced) && !list.contains(replaced));
    let traces = unit_dir(root, "u-area").join("traces");
    let (older, _) = question(&traces);
    let text = std::fs::read_to_string(root.join("harness.toml")).unwrap();
    std::fs::write(
        root.join("harness.toml"),
        text + "\n[llm.migrate]\nmax_tokens = 9000\n",
    )
    .unwrap();
    has(
        &ask(root, &["migrate", "u-area", "--promote"]).said,
        &["awaiting response"],
    );
    let (status, list) = said();
    has(
        &status,
        &[replaced, ":external:replaced", ":external:in-progress"],
    );
    has(&list, &[replaced, "(a try waits for its answer)"]);

    let newer = unanswered(&traces);
    let newer = newer.iter().find(|p| **p != older).unwrap();
    answer(
        newer,
        &[
            ("src/logic.rs", "rust", AREA_LOGIC),
            ("src/ffi.rs", "rust", AREA_FFI),
        ],
    );
    let r = ask(root, &["migrate", "u-area", "--promote"]);
    assert_eq!(r.code, 0, "{}", r.said);
    let (status, list) = said();
    has(
        &status,
        &[
            "its question was left unanswered: another try was accepted, and nothing waits for it",
            ":external:left unanswered",
        ],
    );
    assert!(!status.contains(":in-progress"), "{status}");
    assert!(!list.contains("left unanswered"), "{list}");
    assert_eq!(unanswered(&traces), [older], "it stays where it is");
}

/// Every file under `dir` and what it holds.
fn all_files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            out.extend(all_files(&path));
        } else {
            out.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    out
}

/// A project that is copied, restored or checked out again has other times on
/// its files: all the same, or in another order. Nothing that decides reads
/// them: what is said of an answer that is kept, of one a later try took the
/// place of, and what each command does are the same.
#[test]
fn the_times_of_the_files_decide_nothing() {
    let (tmp, _) = one_kept_answer("cli-checker-times", &[]);
    let root = tmp.path();
    let traces = unit_dir(root, "u-store").join("traces");
    let time_of = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap();
    // What is said with the times as they are, all one instant, and
    // reversed; then what `command` says and leaves, each time from the same
    // files.
    let reads_the_same = |command: &[&str], masked: &str| {
        let files = all_files(&root.join("migration"));
        let mut by_time: Vec<&Path> = files.iter().map(|(p, _)| p.as_path()).collect();
        by_time.sort_by_key(|p| time_of(p));
        let last = by_time.len() as u64;
        let mut said = Vec::new();
        for times in ["as they are", "one instant", "reversed"] {
            for (path, bytes) in &files {
                if std::fs::read(path).ok().as_ref() != Some(bytes) {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, bytes).unwrap();
                }
            }
            for extra in all_files(&root.join("migration")) {
                if !files.iter().any(|(p, _)| *p == extra.0) {
                    std::fs::remove_file(extra.0).unwrap();
                }
            }
            for (n, path) in by_time.iter().enumerate() {
                let secs = match times {
                    "as they are" => n as u64,
                    "one instant" => 0,
                    _ => last - n as u64,
                };
                let at =
                    std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + secs);
                let file = std::fs::File::options().append(true).open(path).unwrap();
                file.set_modified(at).unwrap();
            }
            let status = harness(root, &["state", "status", "--target", "."]).said;
            let list = ask(root, &["run", "--list"]).said;
            let r = ask(root, command);
            let does = r.said.contains(masked);
            assert!(does, "{times}: no {masked:?} in:\n{}", r.said);
            said.push((status, list, r.code, requests(&traces)));
        }
        assert_eq!(said[0], said[1], "all one instant");
        assert_eq!(said[0], said[2], "reversed");
        said.remove(0)
    };
    let (status, _, code, _) =
        reads_the_same(&["migrate", "u-store"], "is kept, and is judged now");
    has(&status, &["is kept, not judged yet"]);
    assert_eq!(code, 1);

    // A later try for the same C ends red.
    set(root, SETTING);
    let r = harness(
        root,
        &["gen-driver", "u-store", "--measure-again", "--target=."],
    );
    assert_eq!(r.code, 0, "{}", r.said);
    let text = std::fs::read_to_string(root.join("harness.toml")).unwrap();
    std::fs::write(
        root.join("harness.toml"),
        text + "\n[llm.migrate]\nmax_repairs = 0\n",
    )
    .unwrap();
    let other = [
        "migrate",
        "u-store",
        "--target=.",
        "--provider=external",
        "--model=another",
    ];
    harness(root, &other);
    let (asked, _) = question(&traces);
    let wrong = STORE_LOGIC.replace("& 0xff", "& 0x7f");
    answer(
        &asked,
        &[
            ("src/logic.rs", "rust", &wrong),
            ("src/ffi.rs", "rust", STORE_FFI),
        ],
    );
    assert_eq!(harness(root, &other).code, 10);
    let (status, list, code, asked) =
        reads_the_same(&["migrate", "u-store", "--retry"], "is judged now");
    has(&list, &["u-store — the judge said no at its last check"]);
    assert!(!status.contains("is kept, not judged yet"), "{status}");
    assert_eq!((code, asked), (0, 2));
}

/// Three pieces in a row whose test program cannot be measured, for a reason
/// that is each piece's own: no fault of the set-up, so the run goes on to
/// the piece after them.
#[test]
fn a_measure_that_cannot_be_made_stops_no_run() {
    let said = three_measured_then_one(
        "no-measure",
        "#if __has_include(\"FLAG\") && !__has_include(\"notes.txt\")\n#error no notes\n#endif\n",
        "",
        "",
    );
    assert!(!said.contains("doctor"), "{said}");
    for (i, name) in ["one", "three", "two"].iter().enumerate() {
        has(
            &said,
            &[&format!(
                "run: piece {} of 4, u-{name}: not moved — `u-{name}` cannot be tested yet: the \
                 strength of its test program could not be measured",
                i + 1
            )],
        );
    }
}

/// The same when their runs do not end in time: a note of each, which stops
/// no run, says nothing against the set-up, and leaves the measure as what
/// comes next.
#[test]
fn a_measure_whose_runs_do_not_end_stops_no_run() {
    let said = three_measured_then_one(
        "not-ended",
        "",
        "#if __has_include(\"FLAG\")\n  for (volatile int on = 1; on;) {}\n#endif\n",
        "timeout_secs = 5\n",
    );
    assert!(!said.contains("doctor"), "{said}");
    for (i, name) in ["one", "three", "two"].iter().enumerate() {
        has(
            &said,
            &[
                &format!(
                    "run: piece {} of 4, u-{name}: not moved — the test program of `u-{name}` could \
                     not be measured: 1 of 1 run did not end within 5 seconds. A busy machine",
                    i + 1
                ),
                &format!("LISTED run:   {}. u-{name} — its test program measured again", i + 1),
            ],
        );
    }
    assert_eq!(
        said.matches("and in its last measure (").count(),
        3,
        "{said}"
    );
}

/// C the memory checker stops, once the file it names is there.
const OUT_OF_BOUNDS: &str = "#if __has_include(\"FLAG\")\n  int two[2] = {1, 2};\n  \
                             volatile int third = 2;\n  s += two[third] & 0;\n#endif\n";

/// The same when the measure is made and does not pass, as after a change in
/// a header they share: a result, which says nothing against the set-up. What
/// else it could be is said once.
#[test]
fn three_measures_that_do_not_pass_stop_no_run() {
    let said = three_measured_then_one("red-measures", "", OUT_OF_BOUNDS, "");
    let line = "run: the test programs of 3 pieces in a row did not pass when measured again. A \
                change in something they share, such as a header, explains that; if nothing they \
                share was changed, `harness doctor` checks the set-up";
    assert_eq!(said.matches(line).count(), 1, "{said}");
    assert_eq!(said.matches("doctor").count(), 1, "{said}");
    for (i, name) in ["one", "three", "two"].iter().enumerate() {
        has(
            &said,
            &[&format!(
                "run: piece {} of 4, u-{name}: not moved — its test program, measured again, did \
                 not pass the checks against the C",
                i + 1
            )],
        );
    }
}

/// The same line is said once in a run, however many such rows it has: a
/// measure that ended otherwise is between the first three and the next.
#[test]
fn a_second_row_of_measures_that_do_not_pass_says_nothing_more() {
    let no_notes =
        "#if __has_include(\"FLAG\") && !__has_include(\"notes.txt\")\n#error no notes\n#endif\n";
    let said = measured_then_one(
        "red-rows",
        &["a", "b", "c", "d", "e", "f", "g"],
        &|name| match name {
            "d" => [no_notes, ""],
            _ => ["", OUT_OF_BOUNDS],
        },
        "",
    );
    assert_eq!(
        said.matches("not pass the checks against the C").count(),
        6,
        "{said}"
    );
    assert_eq!(
        said.matches("piece 4 of 8, u-d: not moved — `u-d` cannot be tested")
            .count(),
        1
    );
    assert_eq!(said.matches("doctor").count(), 1, "{said}");
}

/// [`measured_then_one`] of three pieces that are all alike.
fn three_measured_then_one(tag: &str, on_top: &str, inside: &str, set_too: &str) -> String {
    let alike = |_: &str| [on_top, inside];
    measured_then_one(tag, &["one", "three", "two"], &alike, set_too)
}

/// What a run says of the pieces `names`, in a row, whose test programs are
/// measured again, and of one more, `u-z`, it must reach. `headers` says what
/// the header of each has before its function and in it, which is something
/// else once the file it names `FLAG` is there: it is, for the run alone.
/// With it what a run would take after that one, each line after `LISTED`.
/// `set_too`: one more setting.
fn measured_then_one<'t>(
    tag: &str,
    names: &[&str],
    headers: &dyn Fn(&str) -> [&'t str; 2],
    set_too: &str,
) -> String {
    let flag = std::env::temp_dir().join(format!("ruharness-{tag}-{}", std::process::id()));
    let functions = (names.iter().chain(&["z"])).map(|name| format!("int {name}_go(int n);\n"));
    let mut files: Vec<(String, String)> = vec![
        ("src/deep/notes.txt".into(), String::new()),
        ("src/goes.h".into(), functions.collect()),
        (
            "src/z.c".into(),
            "#include \"goes.h\"\nint z_go(int n) { return n > 3 ? n * 2 : n + 1; }\n".into(),
        ),
    ];
    for name in names {
        let [on_top, inside] = headers(name).map(|c| c.replace("FLAG", &flag.to_string_lossy()));
        files.push((
            format!("src/deep/{name}.h"),
            format!(
                "{on_top}static int {name}_in(int n) {{\n  int s = n * 3;\n  if (n > 4) s += 7;\n\
                 {inside}  return s;\n}}\n"
            ),
        ));
        files.push((
            format!("src/{name}.c"),
            format!(
                "#include \"goes.h\"\n#include \"deep/{name}.h\"\n\
                 int {name}_go(int n) {{ return {name}_in(n); }}\n"
            ),
        ));
    }
    let files: Vec<(&str, &str)> = (files.iter())
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let (tmp, _) = project_with(&format!("cli-checker-{tag}"), &files);
    let root = tmp.path();
    set_aside(root, "u-area");
    set_aside(root, "u-store");
    for name in names {
        let driver = STORE_DRIVER
            .replace("work.h", "goes.h")
            .replace("store_sum", &format!("{name}_go"));
        let r = give_test_program(root, &format!("u-{name}"), &driver);
        assert_eq!(r.code, 0, "{}", r.said);
        never_compared(root, &format!("u-{name}"));
    }
    set(root, set_too);
    std::fs::write(&flag, "").unwrap();
    let r = ask(root, &["run"]);
    std::fs::remove_file(&flag).unwrap();
    assert_eq!(r.code, 1, "{}", r.said);
    has(
        &r.said,
        &[
            &format!(
                "run: piece {n} of {n}, u-z: its test program",
                n = names.len() + 1
            ),
            "awaiting response",
        ],
    );
    let listed = ask(root, &["run", "--list"]).said;
    let listed = listed.lines().map(|l| format!("LISTED {l}\n"));
    r.said + &listed.collect::<String>()
}

/// The plan sets `unit` aside.
fn set_aside(root: &Path, unit: &str) {
    let plan = root.join("migration/plan.toml");
    let mut text: String = std::fs::read_to_string(&plan).unwrap();
    let at = text.find(&format!("id = \"{unit}\"")).unwrap();
    let status = at + text[at..].find("status = \"pending\"").unwrap();
    text.replace_range(
        status..status + "status = \"pending\"".len(),
        "status = \"blocked\"",
    );
    std::fs::write(&plan, text).unwrap();
}

/// How many questions were ever put in `traces`.
fn requests(traces: &Path) -> usize {
    std::fs::read_dir(traces)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".request.json"))
        .count()
}

/// What `full_file_paths` does to a project that was up to date: the judged
/// piece is behind, by the setting's name, and a re-check with no model takes
/// it up again; the test program of a piece not in Rust is measured again.
/// Set to what it is without it, it changes nothing.
#[test]
fn full_file_paths_puts_checks_out_of_date_and_a_recheck_settles_it() {
    let (tmp, _) = project("cli-full-paths");
    let root = tmp.path();
    set(root, SETTING);
    let r = give_test_program(root, "u-area", AREA_PRINTS_THE_SIZE);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = give_rust(root, "u-area", AREA_LOGIC, AREA_FFI);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = give_test_program(root, "u-store", STORE_DRIVER);
    assert_eq!(r.code, 0, "{}", r.said);
    let status = || harness(root, &["state", "status", "--target", "."]).said;
    let settled = status();
    assert!(!settled.contains("full_file_paths"), "{settled}");
    set(root, &format!("{SETTING}full_file_paths = false\n"));
    assert_eq!(status(), settled);

    set(root, &format!("{SETTING}full_file_paths = true\n"));
    let said = status();
    has(
        &said,
        &[
            "out of date: __FILE__ is given to the C another way than when it was checked \
             (full_file_paths)",
            "status: u-area was checked when __FILE__ was given to the C another way: \
             full_file_paths in harness.toml is on now; run `harness verify u-area` to check it \
             again (no model is asked)",
            "it was checked with __FILE__ given to the C another way than full_file_paths gives \
             it now",
        ],
    );
    // A run takes the test program up by itself.
    has(
        &harness(root, &["run", "--list", "--target", "."]).said,
        &["u-store — its test program measured again, with no model (its check is out of date: "],
    );
    let r = harness(root, &["verify", "--behind", "--target", "."]);
    assert_eq!(r.code, 0, "{}", r.said);
    let r = harness(
        root,
        &["gen-driver", "u-store", "--measure-again", "--target=."],
    );
    assert_eq!(r.code, 0, "{}", r.said);
    let said = status();
    assert!(!said.contains("full_file_paths"), "{said}");

    // Taken away again, it is behind the other way.
    set(root, SETTING);
    has(&status(), &["full_file_paths in harness.toml is off now"]);
    set(root, &format!("{SETTING}full_file_paths = \"yes\"\n"));
    let r = harness(root, &["state", "status", "--target", "."]);
    assert_ne!(r.code, 0, "{}", r.said);
    has(&r.said, &["[oracle] full_file_paths must be true or false"]);
}

const SAY_C: &str = "#include <stdio.h>\n#include \"say.h\"\n\
int say(int v) {\n  if (v > 9) fprintf(stderr, \"%s: %d\\n\", __FILE__, v);\n  return 2 * v;\n}\n";

/// A test program that asks `say` for numbers up to `last`.
fn asks_say(last: u32) -> String {
    format!(
        "#include <stdio.h>\n#include \"say.h\"\nint main(void) {{\n  \
         for (int i = 0; i <= {last}; i++) printf(\"%d\\n\", say(i));\n  return 0;\n}}\n"
    )
}

/// What the refusal of a test program whose output holds the project's folder
/// says, and never the folder itself.
#[track_caller]
fn has_the_folders_words(root: &Path, said: &str) {
    has(
        said,
        &[
            "what the test program prints holds the project's folder on this computer, on stderr \
             at line 1: \"",
            "/src/say.c: 10\"",
            "the same check in another folder or on another computer would not give the same \
             answer",
            "Leave out of the test program what prints it",
            "Where the piece's own C cannot avoid printing it, the piece cannot be tested on that",
        ],
    );
    let here = root.canonicalize().unwrap().join("src/say.c");
    assert!(!said.contains(here.to_str().unwrap()), "{said}");
}

/// The project with the piece `u-say`, whose test program prints `say`'s
/// message: the short name in it, then the setting on.
fn printing_its_name(tag: &str, rust: bool) -> TempDir {
    let more = [("src/say.h", "int say(int v);\n"), ("src/say.c", SAY_C)];
    let (tmp, _) = project_with(tag, &more);
    let root = tmp.path();
    let r = give_test_program(root, "u-say", &asks_say(12));
    assert_eq!(r.code, 0, "{}", r.said);
    if rust {
        let logic = "/// Twice `v`; a large one is told.\npub fn say(v: i32) -> i32 {\n    \
                     if v > 9 {\n        eprintln!(\"src/say.c: {v}\");\n    }\n    2 * v\n}\n";
        let ffi = "use crate::logic;\n\n#[no_mangle]\npub extern \"C\" fn say(v: i32) -> i32 \
                   {\n    logic::say(v)\n}\n";
        let r = give_rust(root, "u-say", logic, ffi);
        assert_eq!(r.code, 0, "{}", r.said);
    }
    set(root, FULL);
    tmp
}

const FULL: &str = "full_file_paths = true\n";
const MEASURE: [&str; 4] = ["gen-driver", "u-say", "--measure-again", "--target=."];

/// An output that holds the project's folder is the same on every run here
/// and nowhere else: the test program is refused, a repair is told why, and
/// an old one is found out when it is measured again.
#[test]
fn a_test_program_that_prints_the_projects_folder_is_refused() {
    let tmp = printing_its_name("cli-folder-printed", false);
    let root = tmp.path();
    let r = harness(root, &MEASURE);
    assert_eq!(r.code, 10, "{}", r.said);
    has_the_folders_words(root, &r.said);
    has(
        &r.said,
        &[
            "its earlier record no longer counts: what it prints holds the project's folder on \
             this computer; `",
            "asks for a new one that does not print the folder",
            "or, if it is __FILE__ that prints it and the C can do without its full path, take \
             full_file_paths out of harness.toml and measure this one again: `harness \
             gen-driver u-say --measure-again",
            "no model is asked. Do that before the next run",
        ],
    );
    assert!(!r.said.contains("stronger"), "{}", r.said);
    // The repair of it is told, and what it takes out passes.
    let traces = unit_dir(root, "u-say").join("driver-traces");
    let mut r = ask(root, &["gen-driver", "u-say"]);
    if unanswered(&traces).is_empty() {
        r = ask(root, &["gen-driver", "u-say", "--promote"]);
    }
    has(&r.said, &["awaiting response"]);
    let (asked, _) = question(&traces);
    answer(&asked, &[("driver.c", "c", &asks_say(11))]);
    let r = ask(root, &["gen-driver", "u-say", "--promote"]);
    has(&r.said, &["awaiting response"]);
    let (asked, json) = question(&traces);
    let user = json["user"].as_str().unwrap();
    has(
        user,
        &[
            "it prints, or makes the C print, the project's folder on this computer",
            "leave that path out and say so in your notes",
        ],
    );
    has_the_folders_words(root, user);
    answer(&asked, &[("driver.c", "c", &asks_say(9))]);
    let r = ask(root, &["gen-driver", "u-say", "--promote"]);
    assert_eq!(r.code, 0, "{}", r.said);
}

/// The setting taken away after such a refusal: the test program in place is
/// measured first, with no model, and counts again.
#[test]
fn a_test_program_refused_for_the_folder_comes_back_without_the_setting() {
    let tmp = printing_its_name("cli-folder-setting-off", false);
    let root = tmp.path();
    let r = harness(root, &MEASURE);
    assert_eq!(r.code, 10, "{}", r.said);
    set(root, "");
    let asked = requests(&unit_dir(root, "u-say").join("driver-traces"));
    has(
        &harness(root, &["run", "--list", "--target", "."]).said,
        &["u-say — its test program measured again, with no model (its check is out of date: "],
    );
    let r = harness(root, &MEASURE);
    assert_eq!(r.code, 0, "{}", r.said);
    let said = harness(root, &["state", "status", "--target", "."]).said;
    assert!(!said.contains("the project's folder"), "{said}");
    let now = requests(&unit_dir(root, "u-say").join("driver-traces"));
    assert_eq!(now, asked);
}

/// A piece in Rust was held to its test program before the setting came: the
/// record of that stays, and is said to count.
#[test]
fn a_piece_in_rust_keeps_its_record_when_the_folder_is_printed() {
    let tmp = printing_its_name("cli-folder-in-rust", true);
    let root = tmp.path();
    let record = unit_dir(root, "u-say").join("driver-validation.json");
    let before = std::fs::read(&record).unwrap();
    let r = harness(root, &MEASURE);
    assert_eq!(r.code, 10, "{}", r.said);
    has_the_folders_words(root, &r.said);
    has(&r.said, &["its earlier record is kept and still counts; `"]);
    has(
        &r.said,
        &["asks for a new one that does not print the folder"],
    );
    assert!(!r.said.contains("before the next run"), "{}", r.said);
    assert_eq!(std::fs::read(&record).unwrap(), before);
}
