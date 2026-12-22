//! A piece that handles signals, through the command line: a small program
//! that removes its unfinished output file when a person presses Ctrl-C
//! (what zstd's `fileio.c` does), scanned and planned for real and answered
//! through the `external` hand-off (the test writes the answers; no model is
//! called). Not allowed, it is refused before anything is asked. The card
//! says first what no check sees, then what is compared. Allowed, its test
//! program reads the harness's record of what the piece did with signals and
//! has the handler called; a Rust whose handler forgets the file is sent
//! back, the faithful one is accepted; and every line about the piece still
//! says that no test sends a signal.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::{write, TempDir};
use harness_llm::emission::{render_files, END_SENTINEL};
use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn all(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

/// `harness <args> --target <root>`.
fn harness(root: &Path, args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .args(["--target", root.to_str().unwrap()])
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

const SAVE_H: &str = "int save(const char *path, int n);\n";

const SAVE_C: &str = r#"#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include "save.h"

static const char *unfinished = NULL;

static void on_interrupt(int sig) {
  signal(sig, SIG_IGN);
  if (unfinished) remove(unfinished);
  fprintf(stderr, "\n");
  exit(2);
}

int save(const char *path, int n) {
  int i;
  FILE *f = fopen(path, "wb");
  if (!f) return -1;
  unfinished = path;
  signal(SIGINT, on_interrupt);
  for (i = 0; i < n; i++) fputc('a' + i % 26, f);
  fclose(f);
  signal(SIGINT, SIG_DFL);
  unfinished = NULL;
  return n;
}
"#;

const MAIN_C: &str = "#include \"save.h\"\n\
int main(int argc, char **argv) { return argc > 1 ? save(argv[1], 5) != 5 : 1; }\n";

const DRIVER_C: &str = r#"#include <stdio.h>
#include "save.h"

const char *ruharness_signal_record(void);
int ruharness_signal_arrives(int number);
void ruharness_signal_arrives_when_set(int number);

static void try_save(const char *name, int n) {
  int c, len = 0;
  FILE *f;
  printf("save %d ret=%d\n%s", n, save(name, n), ruharness_signal_record());
  f = fopen(name, "rb");
  if (f == NULL) { printf("no file\n"); return; }
  while ((c = fgetc(f)) != EOF) { len++; putchar(c); }
  printf(" len=%d\n", len);
  fclose(f);
  remove(name);
}

int main(void) {
  try_save("a.txt", 0);
  try_save("a.txt", 1);
  try_save("a.txt", 60);
  try_save("", 3);
  printf("between two calls: %d\n", ruharness_signal_arrives(2));
  ruharness_signal_arrives_when_set(2);
  printf("last ret=%d\n", save("last.txt", 7));
  return 0;
}
"#;

const FFI_RS: &str = r#"use crate::logic;
use std::ffi::{c_char, c_int, CStr};

pub(crate) extern "C" fn on_interrupt(signal: i32) {
    logic::interrupted(signal)
}

#[no_mangle]
pub unsafe extern "C" fn save(path: *const c_char, n: c_int) -> c_int {
    logic::save(CStr::from_ptr(path), n)
}
"#;

const LOGIC_RS: &str = r#"use crate::sys::{self, SignalAction};
use std::ffi::{CStr, OsStr};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Mutex;

static UNFINISHED: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn interrupted(signal: i32) {
    let _ = sys::set_signal(signal, SignalAction::Ignore);
    if let Ok(path) = UNFINISHED.try_lock() {
        if let Some(path) = path.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }
    eprintln!();
    sys::exit_program(2)
}

fn remember(path: Option<PathBuf>) {
    if let Ok(mut unfinished) = UNFINISHED.lock() {
        *unfinished = path;
    }
}

pub fn save(path: &CStr, n: i32) -> i32 {
    let path = PathBuf::from(OsStr::from_bytes(path.to_bytes()));
    let Ok(mut file) = std::fs::File::create(&path) else {
        return -1;
    };
    remember(Some(path));
    let _ = sys::set_signal(2, SignalAction::Call(crate::ffi::on_interrupt));
    let bytes: Vec<u8> = (0..n).map(|i| b'a' + (i % 26) as u8).collect();
    let _ = file.write_all(&bytes);
    drop(file);
    let _ = sys::set_signal(2, SignalAction::Default);
    remember(None);
    n
}
"#;

/// The path without its ending and the user text of the one request in
/// `traces` that has no answer.
fn question(root: &Path, traces: &str) -> (PathBuf, String) {
    let dir = root.join("migration/units/u-save").join(traces);
    let mut open: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let key = name.strip_suffix(".request.json")?;
            let stem = dir.join(key);
            (!dir.join(format!("{key}.response.json")).exists()).then_some(stem)
        })
        .collect();
    assert_eq!(open.len(), 1, "{open:?}");
    let stem = open.remove(0);
    let text = std::fs::read_to_string(stem.with_extension("request.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let user = json["user"].as_str().unwrap().to_string();
    (stem, user)
}

fn answer(stem: &Path, text: &str) {
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    std::fs::write(stem.with_extension("response.json"), body.to_string()).unwrap();
}

fn ask(root: &Path, command: &str) -> Run {
    harness(
        root,
        &[
            command,
            "u-save",
            "--promote",
            "--provider=external",
            "--model=fixture-model",
        ],
    )
}

#[test]
fn a_piece_that_handles_signals_moves_once_the_person_allows_it() {
    let tmp = TempDir::new("cli-allow-signals");
    let root = tmp.path();
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"save\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/save.h"), SAVE_H);
    write(&root.join("src/save.c"), SAVE_C);
    write(&root.join("src/main.c"), MAIN_C);
    harness_core::adopt::testing::adopt(root);
    for step in ["scan", "plan"] {
        let r = harness(root, &[step]);
        assert_eq!(r.code, 0, "{step}: {}", r.all());
        if step == "plan" {
            assert!(
                r.stdout.contains(
                    "plan: u-save: no test ever sends a signal; its C says what happens when a signal arrives, or raises one \
                     (signal): it stays in C until you allow it, with `harness allow u-save \
                     signals"
                ),
                "{}",
                r.stdout
            );
        }
    }

    // Not allowed: neither question is asked.
    for command in ["gen-driver", "migrate"] {
        let r = ask(root, command);
        assert_eq!(r.code, 1, "{}", r.all());
        assert!(
            r.stderr.contains(
                "u-save stays in C until you allow what its C does: no test ever sends a \
                 signal, and it says what happens when a signal arrives, or raises one (signal). \
                 `harness allow u-save signals"
            ),
            "{command}: {}",
            r.stderr
        );
    }
    assert!(!root.join("migration/units/u-save/driver-traces").exists());

    // The card: what no check sees stands before what is compared.
    let r = harness(root, &["allow", "u-save", "signals"]);
    assert_eq!(r.code, 0, "{}", r.all());
    let unseen = r
        .stdout
        .find("What no check sees: a signal that really arrives. The judge never sends one")
        .unwrap_or_else(|| panic!("{}", r.stdout));
    let compared = r
        .stdout
        .find("What is compared: in the piece's test program alone")
        .unwrap_or_else(|| panic!("{}", r.stdout));
    assert!(unseen < compared && r.stdout.contains("nothing is recorded yet"));
    let r = harness(root, &["allow", "u-save", "signals", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(
        r.stdout
            .contains("allow: next: `harness gen-driver u-save --target")
            && r.stdout.contains("` makes its test program"),
        "{}",
        r.stdout
    );

    // Its test program: the stand-in's three functions, and no signal sent.
    let r = ask(root, "gen-driver");
    assert!(r.stderr.contains("awaiting response"), "{}", r.all());
    let (stem, user) = question(root, "driver-traces");
    assert!(user.contains("\n[DRIVER SIGNALS]\n"), "{user}");
    answer(
        &stem,
        &format!("```c driver.c\n{DRIVER_C}```\n{END_SENTINEL}\n"),
    );
    let r = ask(root, "gen-driver");
    assert_eq!(r.code, 0, "{}", r.all());

    // Its Rust: a handler that forgets the file is sent back with that as
    // the evidence, the faithful one accepted.
    let r = ask(root, "migrate");
    assert!(r.stderr.contains("awaiting response"), "{}", r.all());
    let (stem, user) = question(root, "traces");
    assert!(user.contains("pub fn set_signal(signal: i32"), "{user}");
    let forgets = LOGIC_RS.replace(
        "let _ = std::fs::remove_file(path);",
        "let _ = path.exists();",
    );
    assert_ne!(forgets, LOGIC_RS);
    let reply = |logic: &str| format!("{}{END_SENTINEL}\n", render_files(logic, FFI_RS));
    answer(&stem, &reply(&forgets));
    let r = ask(root, "migrate");
    assert_eq!(r.code, 1, "{}", r.all());
    let (stem, user) = question(root, "traces");
    let evidence = &user[user.find("\n[EVIDENCE]\n").expect("evidence")..];
    assert!(evidence.contains("files left differ"), "{evidence}");
    answer(&stem, &reply(LOGIC_RS));
    let r = ask(root, "migrate");
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(r.stdout.contains("-> GREEN"), "{}", r.stdout);
    // Accepted, and in the same breath what no test shows.
    assert!(
        r.stdout
            .contains("No test sends a signal, so what this Rust does when one arrives"),
        "{}",
        r.stdout
    );
    let r = harness(root, &["state", "status"]);
    assert!(
        r.stdout.contains(
            "handles signals (signal), which you allowed: no test sends a signal, so what \
             happens when one arrives in the middle of its work is not compared"
        ),
        "{}",
        r.stdout
    );

    // A record of its test program from before the yes (it says nothing of
    // signals) is out of date: said by `status`, by `allow` and by a check
    // of the accepted Rust, which refuses and changes nothing.
    let record = root.join("migration/units/u-save/driver-validation.json");
    let text = std::fs::read_to_string(&record).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let entries = json["inputs"]["toolchain"].as_array_mut().unwrap();
    let had = entries.len();
    entries.retain(|t| t != harness_core::driver::SIGNALS_TOOLCHAIN_ENTRY);
    assert_eq!(entries.len() + 1, had);
    std::fs::write(&record, json.to_string()).unwrap();
    // Its newest measure is that same check.
    std::fs::write(
        record.with_file_name("driver-measure.json"),
        json.to_string(),
    )
    .unwrap();
    let plan = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    let r = harness(root, &["state", "status"]);
    assert!(
        r.stdout.contains(
            "test-program=out-of-date(made before signals were compared; `harness gen-driver \
             u-save --promote"
        ),
        "{}",
        r.stdout
    );
    // Said once, whoever asks.
    assert_eq!(
        r.stdout
            .matches("made before signals were compared")
            .count(),
        1,
        "{}",
        r.stdout
    );
    // The list of the bugs it missed says why too, and names what helps: a
    // measure more would look at no signal either.
    let r = harness(root, &["gen-driver", "u-save", "--missed"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(
        r.stdout.contains(
            "gen-driver: this measure does not count today: made before signals were compared; \
             `harness gen-driver u-save --promote"
        ) && !r.stdout.contains("--measure-again"),
        "{}",
        r.stdout
    );
    let r = harness(root, &["verify", "u-save"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(
            "u-save was not checked, and its Rust stays in use: its test program was made before \
             you allowed it to handle signals, and looks at none of them. Make it again first: \
             `harness gen-driver u-save --promote"
        ),
        "{}",
        r.stderr
    );
    let after = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
    assert_eq!(after, plan);
    let r = harness(root, &["verify", "--behind"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stdout
            .contains("it to handle signals, and looks at none of them.")
            && !r.stdout.contains("It needs this too"),
        "{}",
        r.stdout
    );
    // Its C and its Rust read a variable too: that yes is named first, and
    // the test program beside it, since the yes alone would not do.
    let facts_path = root.join("migration/facts.jsonl");
    let lib = root.join("migration/units/u-save/u_save_rs/src/ffi.rs");
    let stood = [&facts_path, &lib].map(|p| std::fs::read(p).unwrap());
    let mut facts = harness_core::Facts::load(&facts_path).unwrap();
    facts.refs.push(harness_core::facts::RefRecord {
        from: "save".into(),
        file: "src/save.c".into(),
        to: "getenv".into(),
        refkind: "call".into(),
        resolved: false,
    });
    facts.store(&facts_path).unwrap();
    let rust = std::fs::read_to_string(&lib).unwrap();
    write(
        &lib,
        &format!("{rust}\npub fn set() -> bool {{\n    std::env::var(\"X\").is_ok()\n}}\n"),
    );
    let r = harness(root, &["verify", "--behind"]);
    assert_eq!(r.code, 1, "{}", r.all());
    let said = (r.stdout.lines())
        .find(|l| l.starts_with("verify: passed over: u-save was not checked"))
        .unwrap_or_else(|| panic!("{}", r.all()));
    let (yes, more) = said.split_once(". It needs this too: ").expect(said);
    assert!(yes.contains("`harness allow u-save environment"), "{said}");
    assert!(
        more.contains("its test program is out of date: made before signals were compared"),
        "{said}"
    );
    std::fs::write(&facts_path, &stood[0]).unwrap();
    std::fs::write(&lib, &stood[1]).unwrap();
    let r = harness(root, &["allow", "u-save", "signals", "--take-back"]);
    assert_eq!(r.code, 0, "{}", r.all());
    let r = harness(root, &["state", "status"]);
    assert!(!r.stdout.contains("stays in C until"), "{}", r.stdout);
    let r = harness(root, &["allow", "u-save", "signals", "--yes"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(
        r.stdout.contains(
            "its test program was made before this and looks at none of its signals, so it is \
             out of date. Then `harness verify u-save"
        ),
        "{}",
        r.stdout
    );

    // Its test program written by hand (no record of a check), and never
    // asking for the signals: `verify` says so and changes nothing, since
    // `gen-driver` never replaces such a program. With the call written in,
    // it is checked.
    let unit = root.join("migration/units/u-save");
    std::fs::rename(&record, root.join("kept-record.json")).unwrap();
    let driver = unit.join("driver.c");
    write(
        &driver,
        "#include <stdio.h>\n#include \"save.h\"\n/* no ruharness_signal_record here */\n\
         int main(void) {\n  printf(\"%d\\n\", save(\"a.txt\", 5));\n  return 0;\n}\n",
    );
    let stood = |rel: &str| std::fs::read(root.join("migration").join(rel)).unwrap();
    let before = [stood("plan.toml"), stood("units/u-save/oracle-latest.json")];
    let r = harness(root, &["verify", "u-save"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains(
            "u-save was not checked, and its Rust stays in use: you allowed it to handle \
             signals, and its test program, migration/units/u-save/driver.c, was written by hand \
             and never asks what the piece did with them. No test ever sends a signal; to have \
             compared what can be, have it declare `const char *ruharness_signal_record(void);` \
             and print what that returns after the piece's calls, then run `harness verify u-save"
        ),
        "{}",
        r.stderr
    );
    let after = [stood("plan.toml"), stood("units/u-save/oracle-latest.json")];
    assert!(after == before, "a refused check changed the record");
    let r = harness(root, &["allow", "u-save", "signals", "--take-back"]);
    assert_eq!(r.code, 0, "{}", r.all());
    let r = harness(root, &["allow", "u-save", "signals", "--yes"]);
    assert!(
        r.stdout.contains(
            "allow: next: its test program, migration/units/u-save/driver.c, was written by \
             hand: have it declare `const char *ruharness_signal_record(void);`"
        ),
        "{}",
        r.all()
    );
    write(&driver, DRIVER_C);
    let r = harness(root, &["verify", "u-save"]);
    assert_eq!(r.code, 0, "{}", r.all());
}

/// [`SAVE_C`] with one more handler, which it leaves out when it is built
/// with the memory checker, as zstd's does, and with a block of C's
/// allocator, so that its Rust is run under the checker as well.
fn save_c_that_knows_it_is_checked() -> String {
    let c = SAVE_C
        .replace(
            "int save(const char *path, int n) {\n",
            "#if defined(__has_feature)\n#  if __has_feature(address_sanitizer)\n\
             #    define CHECKED 1\n#  endif\n#endif\n\
             static void on_end(int sig) { (void)sig; exit(3); }\n\
             void start(void) {\n#ifdef CHECKED\n  (void)on_end;\n#else\n  \
             signal(SIGTERM, on_end);\n#endif\n}\n\
             int save(const char *path, int n) {\n  char *block = malloc(16);\n",
        )
        .replace(
            "  unfinished = NULL;\n  return",
            "  unfinished = NULL;\n  free(block);\n  return",
        )
        .replace("if (!f) return -1;", "if (!f) { free(block); return -1; }");
    assert!(c.contains("signal(SIGTERM") && c.matches("free(block)").count() == 2);
    c
}

/// A real fault in the Rust of a piece whose C prints otherwise when it is
/// checked, for its signals alone: the judge asked the C, so the question
/// for a repair is right, and stays through every further `migrate`.
#[test]
fn a_repair_rightly_asked_of_a_signals_piece_is_never_taken_back() {
    let tmp = TempDir::new("cli-signals-repair");
    let root = tmp.path();
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"save\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(
        &root.join("src/save.h"),
        &format!("void start(void);\n{SAVE_H}"),
    );
    write(&root.join("src/save.c"), &save_c_that_knows_it_is_checked());
    write(&root.join("src/main.c"), MAIN_C);
    harness_core::adopt::testing::adopt(root);
    for args in [
        &["scan"][..],
        &["plan"],
        &["allow", "u-save", "signals", "--yes"],
    ] {
        let r = harness(root, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.all());
    }
    ask(root, "gen-driver");
    let (stem, _) = question(root, "driver-traces");
    let driver = DRIVER_C.replace(
        "int main(void) {\n",
        "int main(void) {\n  start();\n  printf(\"start\\n%s\", ruharness_signal_record());\n",
    );
    assert_ne!(driver, DRIVER_C);
    answer(
        &stem,
        &format!("```c driver.c\n{driver}```\n{END_SENTINEL}\n"),
    );
    let r = ask(root, "gen-driver");
    assert_eq!(r.code, 0, "{}", r.all());

    // The handler reads past a block, which only the checker sees.
    let logic = format!(
        "{LOGIC_RS}\npub fn ended() {{\n    sys::exit_program(3)\n}}\n\npub fn start() {{\n    \
         let _ = sys::set_signal(15, SignalAction::Call(crate::ffi::on_end));\n}}\n"
    );
    let ffi = FFI_RS.replace(
        "    logic::interrupted(signal)\n}\n",
        "    let block = Box::new([7u8; 32]);\n    let mut copy = [0u8; 64];\n    \
         let long = core::hint::black_box(40usize);\n    unsafe {\n        \
         core::ptr::copy_nonoverlapping(\n            core::hint::black_box(block.as_ptr()),\n            \
         core::hint::black_box(copy.as_mut_ptr()),\n            long,\n        );\n    }\n    \
         core::hint::black_box(&copy);\n    logic::interrupted(signal)\n}\n\n\
         pub(crate) extern \"C\" fn on_end(_signal: i32) {\n    logic::ended()\n}\n\n\
         #[no_mangle]\npub extern \"C\" fn start() {\n    logic::start()\n}\n",
    );
    assert_ne!(ffi, FFI_RS);
    ask(root, "migrate");
    let (stem, _) = question(root, "traces");
    answer(
        &stem,
        &format!("{}{END_SENTINEL}\n", render_files(&logic, &ffi)),
    );
    let r = ask(root, "migrate");
    assert!(r.stderr.contains("awaiting response"), "{}", r.all());
    let (asked, user) = question(root, "traces");
    for words in [
        "memory was read or written outside its block",
        "the C itself prints differently with the memory checker on",
    ] {
        assert!(user.contains(words), "no {words:?} in:\n{user}");
    }
    for _ in 0..2 {
        let r = ask(root, "migrate");
        assert!(r.stderr.contains("awaiting response"), "{}", r.all());
        assert!(
            !r.all().contains("should not have been asked for"),
            "{}",
            r.all()
        );
        assert_eq!(question(root, "traces").0, asked);
    }
}

/// A piece whose C also starts a program: a yes to signals would not move it,
/// so the reason is said before the card and nothing is recorded.
#[test]
fn a_yes_that_would_not_help_is_not_taken() {
    let tmp = TempDir::new("cli-allow-held");
    let root = tmp.path();
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"save\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/save.h"), SAVE_H);
    let c = SAVE_C.replace("  if (!f) return -1;\n", "  if (!f) return system(path);\n");
    assert_ne!(c, SAVE_C);
    write(&root.join("src/save.c"), &c);
    write(&root.join("src/main.c"), MAIN_C);
    harness_core::adopt::testing::adopt(root);
    for step in ["scan", "plan"] {
        let r = harness(root, &[step]);
        assert_eq!(r.code, 0, "{step}: {}", r.all());
        assert!(!r.stdout.contains("until you allow it"), "{}", r.stdout);
    }
    let plan = std::fs::read(root.join("migration/plan.toml")).unwrap();
    let why = "u-save stays in C for now: its C starts or signals other programs (system)";
    let r = harness(root, &["state", "status"]);
    assert!(
        r.stdout
            .contains(&format!("your yes to that would not move it: {why}")),
        "{}",
        r.stdout
    );
    let r = harness(root, &["allow", "u-save", "signals"]);
    assert_eq!(r.code, 0, "{}", r.all());
    assert!(
        r.stdout
            .starts_with(&format!("allow: a yes would not help here: {why}")),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("--yes"), "{}", r.stdout);
    let r = harness(root, &["allow", "u-save", "signals", "--yes"]);
    assert_eq!(r.code, 1, "{}", r.all());
    assert!(
        r.stderr.contains("nothing was recorded") && r.stderr.contains(why),
        "{}",
        r.stderr
    );
    assert_eq!(
        std::fs::read(root.join("migration/plan.toml")).unwrap(),
        plan
    );
}
