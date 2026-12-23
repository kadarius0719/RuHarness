//! A piece the person allowed to handle signals (2026-12-21), judged end to
//! end through the public API: a small C unit that removes its unfinished
//! output file when it is interrupted, as zstd's `fileio.c` does. Its calls of
//! `signal` and `raise` reach the harness's stand-in in the test program's
//! builds, for the C and the Rust alike, so what each sets, clears and raises
//! is compared, and so is what a handler does when the test program calls it.
//!
//! - The faithful Rust is green, the memory checker's run too, although this
//!   C sets one handler fewer when it is built with that checker.
//! - One whose handler forgets the file, one whose handler ends the program
//!   with another status, one that never sets the handler and one that never
//!   clears it are caught.
//! - Without the person's yes the Rust is refused before it is run; with it,
//!   nothing beyond `signal` and `raise` is let through.
//! - A test program that never looks at what the unit did with signals is
//!   refused, in words that say what to write.
//! - No signal is ever sent: not one of these runs ends by one.

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_oracle::{validate_driver, CAbiDifferential};
use std::path::Path;

const UNIT_C: &str = r#"#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include "unit.h"

#if defined(__has_feature)
#  if __has_feature(address_sanitizer)
#    define CHECKED 1
#  endif
#elif defined(__SANITIZE_ADDRESS__)
#  define CHECKED 1
#endif

static const char* unfinished = NULL;

static void on_interrupt(int sig) {
  signal(sig, SIG_IGN);
  if (unfinished) remove(unfinished);
  fprintf(stderr, "\n");
  exit(2);
}

static void on_end(int sig) {
  fprintf(stderr, "ending on %d\n", sig);
  signal(sig, SIG_DFL);
  raise(sig);
}

void unit_start(void) {
#ifdef CHECKED
  (void)on_end;
#else
  signal(SIGTERM, on_end);
#endif
}

int unit_save(const char* path, int n) {
  int i;
  FILE* f = fopen(path, "wb");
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

const DRIVER_C: &str = r#"#include <stdio.h>
#include "unit.h"

const char *ruharness_signal_record(void);
int ruharness_signal_arrives(int number);
void ruharness_signal_arrives_when_set(int number);

static void save(const char *name, int n) {
  int c, len = 0;
  FILE *f;
  printf("save %d ret=%d\n%s", n, unit_save(name, n), ruharness_signal_record());
  f = fopen(name, "rb");
  if (f == NULL) { printf("no file\n"); return; }
  while ((c = fgetc(f)) != EOF) { len++; putchar(c); }
  printf(" len=%d\n", len);
  fclose(f);
  remove(name);
}

int main(void) {
  unit_start();
  printf("start\n%s", ruharness_signal_record());
  save("a.txt", 0);
  save("a.txt", 1);
  save("a.txt", 60);
  save("", 3);
  printf("interrupted between two calls: %d\n", ruharness_signal_arrives(2));
  fprintf(stderr, "end\n");
  printf("asked to end: %d\n", ruharness_signal_arrives(15));
  printf("%s", ruharness_signal_record());
  printf("asked again: %d\n", ruharness_signal_arrives(15));
  fprintf(stderr, "interrupt\n");
  ruharness_signal_arrives_when_set(2);
  printf("last ret=%d\n", unit_save("last.txt", 7));
  printf("not ended\n");
  return 0;
}
"#;

const FFI_RS: &str = r#"use crate::logic;
use std::ffi::{c_char, CStr};

/// What an interrupt does.
pub(crate) extern "C" fn on_interrupt(signal: i32) {
    logic::interrupted(signal)
}

/// What a request to end does.
pub(crate) extern "C" fn on_end(signal: i32) {
    logic::asked_to_end(signal)
}

#[no_mangle]
pub extern "C" fn unit_start() {
    logic::start()
}

#[no_mangle]
pub unsafe extern "C" fn unit_save(path: *const c_char, n: i32) -> i32 {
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

pub fn asked_to_end(signal: i32) {
    eprintln!("ending on {signal}");
    let _ = sys::set_signal(signal, SignalAction::Default);
    sys::raise(signal);
}

pub fn start() {
    let _ = sys::set_signal(15, SignalAction::Call(crate::ffi::on_end));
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

/// A tiny target whose one unit handles signals, allowed or not, with the
/// candidate laid out as migrate writes it (the memory module too, so that
/// the memory checker runs the Rust).
fn signal_target(root: &Path, logic: &str, driver: &str, allowed: bool) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"sig\"\nsource_dir = \"src/sig\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(
        &root.join("src/sig/unit.h"),
        "void unit_start(void);\nint unit_save(const char* path, int n);\n",
    );
    write(&root.join("src/sig/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-sig/driver.c"), driver);
    let crate_dir = root.join("migration/units/u-sig/sig_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("sig_rs"),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(true, true, false),
    );
    write(&crate_dir.join(harness_llm::SYS_PATH), harness_llm::SYS_RS);
    write(&crate_dir.join("src/cmem.rs"), harness_llm::CMEM_RS);
    write(&crate_dir.join("src/logic.rs"), logic);
    write(&crate_dir.join("src/ffi.rs"), FFI_RS);

    let call = |to: &str| RefRecord {
        from: "unit_save".into(),
        file: "src/sig/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
    };
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: path.to_string(),
        hash: String::new(),
        includes: includes.iter().map(|s| (*s).to_string()).collect(),
    };
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            file("src/sig/unit.c", &["src/sig/unit.h"]),
            file("src/sig/unit.h", &[]),
        ],
        refs: [
            "signal", "raise", "fopen", "fputc", "fclose", "fprintf", "exit",
        ]
        .into_iter()
        .map(call)
        .collect(),
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let mut unit: Unit = toml::from_str(
        "id = \"u-sig\"\nstatus = \"pending\"\nfiles = [\"src/sig/unit.c\"]\n\
         symbols = [\"unit_start\", \"unit_save\"]\n[oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-sig/driver.c\"\nrust_crate = \"sig_rs\"\n\
         replaces = [\"src/sig/unit.c\"]\n",
    )
    .expect("unit parses");
    if allowed {
        unit.say_yes(harness_core::allowed::Permission::Signals);
    }
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The verdict on [`UNIT_C`] and `logic`, and the folder it was made in.
fn judge(tag: &str, logic: &str, allowed: bool) -> (TempDir, Verdict) {
    let tmp = TempDir::new(tag);
    let (target, unit) = signal_target(tmp.path(), logic, DRIVER_C, allowed);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    (tmp, verdict)
}

/// The one failed check of a red verdict, by name, and its words.
fn failed(verdict: &Verdict) -> (&str, &str) {
    let mut red = verdict.checks.iter().filter(|c| !c.passed);
    let first = red
        .next()
        .unwrap_or_else(|| panic!("{}", describe(verdict)));
    (&first.name, &first.detail)
}

#[test]
fn a_piece_that_handles_signals_is_compared_on_what_it_does_with_them() {
    let (tmp, verdict) = judge("signal-piece-green", LOGIC_RS, true);
    assert!(verdict.green, "{}", describe(&verdict));
    let out = std::fs::read_to_string(tmp.path().join("migration/build/u-sig/drv_rs.out"))
        .expect("the Rust side's output is kept");
    for line in [
        "start\nsignal 15 handler 1\n",
        "save 1 ret=1\nsignal 2 handler 2\nsignal 2 default\na len=1\n",
        "interrupted between two calls: 0\n",
        "asked to end: 1\nsignal 15 default\nraise 15\nasked again: 0\n",
    ] {
        assert!(out.contains(line), "{line}: {out}");
    }
    assert!(
        out.ends_with("the handler ended the program with exit status 2\n"),
        "{out}"
    );
    let caps = verdict
        .checks
        .iter()
        .find(|c| c.name == "capabilities")
        .expect("listed");
    assert!(caps.detail.contains("signal"), "{}", caps.detail);
    // This C sets one handler less when it is built with the memory checker,
    // as zstd's does: the check passes on the rest and says what it left out.
    let checked = verdict
        .checks
        .iter()
        .find(|c| c.name == "sanitizers-rust")
        .expect("listed");
    assert!(checked.passed);
    assert_eq!(
        checked.detail,
        format!(
            "asan+ubsan clean with the Rust linked; {}",
            harness_core::worth_knowing::NOT_COMPARED_UNDER_THE_CHECKER
        )
    );
    assert!(
        verdict
            .inputs
            .toolchain
            .iter()
            .any(|t| t == harness_core::driver::SIGNALS_TOOLCHAIN_ENTRY),
        "{:?}",
        verdict.inputs.toolchain
    );
}

#[test]
fn a_rust_that_does_something_else_with_signals_is_caught() {
    let removes = "            let _ = std::fs::remove_file(path);\n";
    let sets = "    let _ = sys::set_signal(2, SignalAction::Call(crate::ffi::on_interrupt));\n";
    let clears = "    let _ = sys::set_signal(2, SignalAction::Default);\n";
    for (tag, from, to, says) in [
        (
            "forgets",
            removes,
            "            let _ = path;\n",
            "files left differ",
        ),
        (
            "status",
            "exit_program(2)",
            "exit_program(1)",
            "exit status",
        ),
        ("never-sets", sets, "", "signal 2 "),
        ("never-clears", clears, "", "signal 2 default"),
    ] {
        let logic = LOGIC_RS.replace(from, to);
        assert_ne!(logic, LOGIC_RS);
        let (_tmp, verdict) = judge(&format!("signal-piece-{tag}"), &logic, true);
        assert!(!verdict.green, "{tag}: {}", describe(&verdict));
        let (name, words) = failed(&verdict);
        assert_eq!(name, "differential-driver", "{tag}: {words}");
        assert!(words.contains(says), "{tag}: {words}");
    }
}

/// Whether what the Rust does with signals under the memory checker is a fault
/// of its own is asked once more with nothing heard of signals. When no run of
/// the C ends there, that stays open: it is not judged, and not red.
#[test]
fn a_c_that_does_not_end_when_asked_without_signals_leaves_the_rust_not_judged() {
    let tmp = TempDir::new("signal-piece-quiet");
    signal_target(tmp.path(), LOGIC_RS, DRIVER_C, true);
    let c = UNIT_C.replace(
        "  (void)on_end;\n",
        "  (void)on_end;\n  if (getenv(\"RUHARNESS_SIGNALS\")) for (;;) unfinished = NULL;\n",
    );
    assert_ne!(c, UNIT_C);
    write(&tmp.path().join("src/sig/unit.c"), &c);
    let toml = tmp.path().join("harness.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    write(&toml, &format!("{text}timeout_secs = 20\n"));
    harness_core::adopt::testing::adopt(tmp.path());
    let target = TargetContext::load(tmp.path()).expect("target loads");
    let (_, unit) = {
        let other = TempDir::new("signal-piece-quiet-unit");
        signal_target(other.path(), LOGIC_RS, DRIVER_C, true)
    };
    let judged = CAbiDifferential.verify(&target, &unit);
    let Err(harness_core::Error::NotJudged { words, .. }) = &judged else {
        panic!("a verdict: {}", describe(&judged.expect("oracle runs")));
    };
    assert!(
        harness_core::did_not_end::says_so(words)
            && words.contains("The judge said: sanitizers-rust: C-side run failed: timed out"),
        "{words}"
    );
}

/// The C handles signals differently under the memory checker, so what the
/// Rust does with them is not compared there; a memory fault inside its
/// handler is red all the same, which no plain run shows.
#[test]
fn a_memory_fault_inside_a_handler_is_red_all_the_same() {
    let tmp = TempDir::new("signal-piece-fault");
    let (target, unit) = signal_target(tmp.path(), LOGIC_RS, DRIVER_C, true);
    let ffi = FFI_RS.replace(
        "    logic::interrupted(signal)",
        "    let block = Box::new([7u8; 32]);\n    let mut copy = [0u8; 64];\n    \
         let long = core::hint::black_box(40usize);\n    unsafe {\n        \
         core::ptr::copy_nonoverlapping(\n            \
         core::hint::black_box(block.as_ptr()),\n            \
         core::hint::black_box(copy.as_mut_ptr()),\n            long,\n        );\n    }\n    \
         core::hint::black_box(&copy);\n    logic::interrupted(signal)",
    );
    assert_ne!(ffi, FFI_RS);
    write(
        &tmp.path().join("migration/units/u-sig/sig_rs/src/ffi.rs"),
        &ffi,
    );
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    let (name, words) = failed(&verdict);
    assert_eq!(name, "sanitizers-rust", "{words}");
    assert!(
        words.contains("memory was read or written outside its block"),
        "{words}"
    );
}

#[test]
fn without_the_yes_the_rust_is_refused_and_with_it_only_those_two_names_pass() {
    // The test program of a piece without the yes has no stand-in, so this
    // is asked of the Rust alone: it stops before any of it is linked.
    let (_tmp, verdict) = judge("signal-piece-no", LOGIC_RS, false);
    let (name, words) = failed(&verdict);
    assert_eq!(name, "capabilities", "{words}");
    assert!(
        words.contains(
            "the candidate does what its C does with raise and signal, which needs your yes \
             first: `harness allow u-sig signals`"
        ) && !words.contains("does not use"),
        "{words}"
    );
    // `kill` is another matter, yes or no.
    let tmp = TempDir::new("signal-piece-kill");
    let (target, unit) = signal_target(tmp.path(), LOGIC_RS, DRIVER_C, true);
    let ffi = FFI_RS.replace(
        "    logic::interrupted(signal)",
        "    extern \"C\" {\n        fn kill(pid: i32, signal: i32) -> i32;\n    }\n    \
         if signal == 77 {\n        unsafe { kill(1, 0) };\n    }\n    logic::interrupted(signal)",
    );
    assert_ne!(ffi, FFI_RS);
    write(
        &tmp.path().join("migration/units/u-sig/sig_rs/src/ffi.rs"),
        &ffi,
    );
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    let (name, words) = failed(&verdict);
    assert_eq!(name, "capabilities", "{words}");
    assert!(
        words.contains("kill (process)") && !words.contains("raise (signal)"),
        "{words}"
    );
}

/// The test program is strong enough to be accepted, and one that never asks
/// what the unit did with signals is refused with the way out.
#[test]
fn a_test_program_must_look_at_what_the_unit_did_with_signals() {
    let tmp = TempDir::new("signal-piece-driver");
    let (target, unit) = signal_target(tmp.path(), LOGIC_RS, DRIVER_C, true);
    let path = tmp
        .path()
        .join("migration/units/u-sig/driver-attempts/d-000000000000/candidate/driver.c");
    write(&path, DRIVER_C);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    assert!(v.green, "{:?} {:?}", v.checks, v.mutation);

    let blind = "#include <stdio.h>\n#include \"unit.h\"\nint main(void) {\n  unit_start();\n  \
                 printf(\"%d\\n\", unit_save(\"a.txt\", 5));\n  return 0;\n}\n";
    write(&path, blind);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    let shape = v.checks.last().expect("a check");
    assert_eq!((shape.name.as_str(), shape.passed), ("driver-shape", false));
    assert!(
        shape
            .detail
            .contains("const char *ruharness_signal_record(void);"),
        "{}",
        shape.detail
    );
    // Without the yes the names are nobody's: the piece waits for it.
    let (target, unit) = signal_target(tmp.path(), LOGIC_RS, DRIVER_C, false);
    write(&path, DRIVER_C);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    assert!(!v.green);
    let last = v.checks.last().expect("a check");
    assert!(
        last.detail.contains("ruharness_signal_record"),
        "{}",
        last.detail
    );
}
