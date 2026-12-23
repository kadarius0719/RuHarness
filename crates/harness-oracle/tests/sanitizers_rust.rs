//! The `sanitizers-rust` check, judged end to end through the public API: a
//! tiny C unit that hands out a `malloc`ed string, gives back a block handed
//! in, and reads one it does not own; Rust candidates that hold a memory
//! module of their own (`src/cmem.rs`, a few lines handing C's `malloc` and
//! `free` to the candidate's code: the check keys on the file being there).
//!
//! - A correct Rust is green, with `sanitizers-rust` listed and passing.
//! - One that gives a block back twice fails it, the plain words first.
//! - One that gives back a block the test program still uses is caught.
//! - A candidate without `src/cmem.rs` has no such line, and every other
//!   check reads as it did.
//! - A size the C prints larger under the memory checker is no fault of the
//!   Rust's: the run is held to the C under the same checker.

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const UNIT_H: &str = "char* unit_dup(const char* s);\n\
void unit_release(char* p);\n\
int unit_peek(const char* p);\n";

const UNIT_C: &str = "#include <stdlib.h>\n#include <string.h>\n#include \"unit.h\"\n\
char* unit_dup(const char* s) {\n\
  size_t n = strlen(s);\n\
  char* p = malloc(n + 1);\n\
  if (!p) return 0;\n\
  memcpy(p, s, n + 1);\n\
  return p;\n\
}\n\
void unit_release(char* p) { free(p); }\n\
int unit_peek(const char* p) { return p[0]; }\n";

/// The test program: a string from the unit released with plain `free()`,
/// a block of its own released by the unit, and a peek at a block it keeps.
const DRIVER_C: &str = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\
#include \"unit.h\"\n\
int main(void) {\n\
  char* a = unit_dup(\"hello\");\n\
  printf(\"%s\\n\", a);\n\
  printf(\"peek %d\\n\", unit_peek(a));\n\
  printf(\"still %s\\n\", a);\n\
  free(a);\n\
  char* b = malloc(8);\n\
  strcpy(b, \"bye\");\n\
  printf(\"%s\\n\", b);\n\
  unit_release(b);\n\
  printf(\"done\\n\");\n\
  return 0;\n\
}\n";

/// The fixture's memory module: C's own allocator, handed to the candidate.
const CMEM_RS: &str = "use std::ffi::c_void;\n\n\
extern \"C\" {\n    \
fn malloc(size: usize) -> *mut c_void;\n    \
fn free(ptr: *mut c_void);\n}\n\n\
pub fn alloc(size: usize) -> *mut u8 {\n    \
unsafe { malloc(size).cast() }\n}\n\n\
/// # Safety\n/// `ptr` came from C's allocator and is not used again.\n\
pub unsafe fn release(ptr: *mut u8) {\n    \
free(ptr.cast())\n}\n";

const LIB_RS_WITH_CMEM: &str = "#![deny(unsafe_code)]\n\
#[forbid(unsafe_code)] mod logic;\n\
#[allow(unsafe_code)] mod ffi;\n\
#[allow(unsafe_code)] mod cmem;\n";

const LOGIC_RS: &str = "pub fn first(byte: u8) -> i32 {\n    i32::from(byte)\n}\n";

/// The correct Rust, through the memory module.
const FFI_RS: &str = "use std::ffi::{c_char, c_int, CStr};\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn unit_dup(s: *const c_char) -> *mut c_char {\n    \
let bytes = CStr::from_ptr(s).to_bytes();\n    \
let p = crate::cmem::alloc(bytes.len() + 1);\n    \
if p.is_null() {\n        return std::ptr::null_mut();\n    }\n    \
std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());\n    \
*p.add(bytes.len()) = 0;\n    \
p.cast()\n}\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn unit_release(p: *mut c_char) {\n    \
crate::cmem::release(p.cast());\n}\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn unit_peek(p: *const c_char) -> c_int {\n    \
crate::logic::first(*p as u8)\n}\n";

/// The correct Rust's release line.
const RELEASE_ONCE: &str = "crate::cmem::release(p.cast());\n";

/// The correct Rust's peek line.
const PEEK: &str = "crate::logic::first(*p as u8)\n";

/// The Rust of a candidate without the module: C's allocator declared in
/// `ffi.rs` itself.
fn ffi_without_cmem() -> String {
    let ffi = FFI_RS
        .replace(
            "crate::cmem::alloc(bytes.len() + 1)",
            "malloc(bytes.len() + 1).cast::<u8>()",
        )
        .replace(RELEASE_ONCE, "free(p.cast());\n");
    format!(
        "extern \"C\" {{\n    fn malloc(size: usize) -> *mut std::ffi::c_void;\n    \
         fn free(ptr: *mut std::ffi::c_void);\n}}\n\n{ffi}"
    )
}

/// A tiny target whose one unit is [`UNIT_C`], its crate holding `lib_rs`,
/// `ffi_rs`, [`LOGIC_RS`] and, when `cmem`, [`CMEM_RS`].
fn memory_target(root: &Path, lib_rs: &str, ffi_rs: &str, cmem: bool) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"mem\"\nsource_dir = \"src/mem\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/mem/unit.h"), UNIT_H);
    write(&root.join("src/mem/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-mem/driver.c"), DRIVER_C);
    let crate_dir = root.join("migration/units/u-mem/mem_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("mem_rs"),
    );
    write(&crate_dir.join("src/lib.rs"), lib_rs);
    write(&crate_dir.join("src/logic.rs"), LOGIC_RS);
    write(&crate_dir.join("src/ffi.rs"), ffi_rs);
    if cmem {
        write(&crate_dir.join("src/cmem.rs"), CMEM_RS);
    }

    let call = |from: &str, to: &str| RefRecord {
        from: from.into(),
        file: "src/mem/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
    };
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            FileRecord {
                path: "src/mem/unit.c".to_string(),
                hash: String::new(),
                includes: vec!["src/mem/unit.h".to_string()],
            },
            FileRecord {
                path: "src/mem/unit.h".to_string(),
                hash: String::new(),
                includes: Vec::new(),
            },
        ],
        refs: vec![
            call("unit_dup", "strlen"),
            call("unit_dup", "malloc"),
            call("unit_dup", "memcpy"),
            call("unit_release", "free"),
        ],
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-mem\"\nstatus = \"pending\"\nfiles = [\"src/mem/unit.c\"]\n\
         symbols = [\"unit_dup\", \"unit_release\", \"unit_peek\"]\n\n[oracle]\n\
         kind = \"c-abi-differential\"\ndriver = \"migration/units/u-mem/driver.c\"\n\
         rust_crate = \"mem_rs\"\nreplaces = [\"src/mem/unit.c\"]\n",
    )
    .expect("unit parses");
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| harness_oracle::check_screen_line(c, None))
        .collect::<Vec<_>>()
        .join("\n")
}

fn check<'v>(verdict: &'v Verdict, name: &str) -> &'v harness_core::verdict::Check {
    verdict
        .checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no {name} check:\n{}", describe(verdict)))
}

fn verify(tag: &str, ffi_rs: &str) -> Verdict {
    verify_with_driver(tag, ffi_rs, DRIVER_C)
}

/// [`verify`] with the test program `driver` in place of [`DRIVER_C`].
fn verify_with_driver(tag: &str, ffi_rs: &str, driver: &str) -> Verdict {
    verify_with_files(tag, ffi_rs, &[("migration/units/u-mem/driver.c", driver)])
}

/// [`verify`] with each `(path, text)` of `files` written over the
/// fixture's, under the target's root.
fn verify_with_files(tag: &str, ffi_rs: &str, files: &[(&str, &str)]) -> Verdict {
    let tmp = TempDir::new(tag);
    let (target, unit) = memory_target(tmp.path(), LIB_RS_WITH_CMEM, ffi_rs, true);
    for (path, text) in files {
        write(&tmp.path().join(path), text);
    }
    let started = std::time::Instant::now();
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    // Shown with --nocapture: the lines `harness verify` prints.
    println!(
        "{tag} ({:.1}s):\n{}",
        started.elapsed().as_secs_f64(),
        describe(&verdict)
    );
    verdict
}

#[test]
fn a_correct_rust_with_the_memory_module_is_green_and_checked_under_the_sanitizers() {
    let verdict = verify("cmem-green", FFI_RS);
    assert!(verdict.green, "{}", describe(&verdict));
    let names: Vec<&str> = verdict.checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "symbol-set",
            "capabilities",
            "driver-shape",
            "differential-driver",
            "whole-program",
            "sanitizers",
            "sanitizers-rust",
        ]
    );
    let line = harness_oracle::check_screen_line(check(&verdict, "sanitizers-rust"), None);
    assert_eq!(
        line,
        "[PASS] sanitizers-rust — asan+ubsan clean with the Rust linked"
    );
}

#[test]
fn a_rust_that_gives_a_block_back_twice_fails_sanitizers_rust() {
    let ffi = FFI_RS.replace(RELEASE_ONCE, &format!("{RELEASE_ONCE}    {RELEASE_ONCE}"));
    assert_ne!(ffi, FFI_RS);
    let verdict = verify("cmem-double-free", &ffi);
    assert!(!verdict.green, "{}", describe(&verdict));
    let san = check(&verdict, "sanitizers-rust");
    assert!(!san.passed, "{}", describe(&verdict));
    assert!(
        san.detail.starts_with(
            "a block was given back twice (ERROR: AddressSanitizer: attempting double-free"
        ),
        "{}",
        san.detail
    );
    // The C side alone stays clean: its own sanitizer run knows nothing of it.
    assert!(
        check(&verdict, "sanitizers").passed,
        "{}",
        describe(&verdict)
    );
    // No machine path reaches the verdict.
    let home = std::env::var("HOME").unwrap_or_default();
    assert!(
        home.is_empty() || !san.detail.contains(&home),
        "{}",
        san.detail
    );
}

#[test]
fn a_rust_that_gives_back_a_block_the_caller_still_uses_is_caught() {
    let ffi = FFI_RS.replace(
        PEEK,
        "let byte = *p as u8;\n    crate::cmem::release(p as *mut u8);\n    \
         crate::logic::first(byte)\n",
    );
    assert_ne!(ffi, FFI_RS);
    let verdict = verify("cmem-still-used", &ffi);
    assert!(!verdict.green, "{}", describe(&verdict));
    let san = check(&verdict, "sanitizers-rust");
    assert!(!san.passed, "{}", describe(&verdict));
    assert!(
        san.detail.starts_with(
            "memory was used after it was given back (ERROR: AddressSanitizer: heap-use-after-free"
        ),
        "{}",
        san.detail
    );
    assert!(
        check(&verdict, "sanitizers").passed,
        "{}",
        describe(&verdict)
    );
}

#[test]
fn a_candidate_without_the_memory_module_has_no_such_check_and_the_same_verdict() {
    let with = verify("cmem-with", FFI_RS);
    let tmp = TempDir::new("cmem-without");
    let lib = LIB_RS_WITH_CMEM.replace("#[allow(unsafe_code)] mod cmem;\n", "");
    let (target, unit) = memory_target(tmp.path(), &lib, &ffi_without_cmem(), false);
    let started = std::time::Instant::now();
    let without = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    println!(
        "cmem-without ({:.1}s):\n{}",
        started.elapsed().as_secs_f64(),
        describe(&without)
    );
    assert!(without.green, "{}", describe(&without));
    assert!(
        without.checks.iter().all(|c| c.name != "sanitizers-rust"),
        "{}",
        describe(&without)
    );
    // Every other check reads exactly as it does with the module.
    let others: Vec<_> = with
        .checks
        .iter()
        .filter(|c| c.name != "sanitizers-rust")
        .cloned()
        .collect();
    assert_eq!(without.checks, others);
}

#[test]
fn a_symlink_named_cmem_does_not_turn_the_check_on() {
    let tmp = TempDir::new("cmem-symlink");
    let lib = LIB_RS_WITH_CMEM.replace("#[allow(unsafe_code)] mod cmem;\n", "");
    let (target, unit) = memory_target(tmp.path(), &lib, &ffi_without_cmem(), false);
    let crate_src = tmp.path().join("migration/units/u-mem/mem_rs/src");
    #[cfg(unix)]
    std::os::unix::fs::symlink(crate_src.join("logic.rs"), crate_src.join("cmem.rs"))
        .expect("symlink made");
    let verdict = CAbiDifferential.verify(&target, &unit);
    // The unit-crate check may refuse the link outright; if it does not, the
    // run has no sanitizers-rust line.
    if let Ok(verdict) = verdict {
        assert!(
            verdict.checks.iter().all(|c| c.name != "sanitizers-rust"),
            "{}",
            describe(&verdict)
        );
    }
}

/// A header that knows when it is built with the memory checker, as zstd's
/// do: a work area grows by guard bytes then.
const PADDED_H: &str = "#if defined(__has_feature)\n\
#  if __has_feature(address_sanitizer)\n\
#    define UNIT_GUARD 64\n\
#  endif\n\
#endif\n\
#ifndef UNIT_GUARD\n\
#  define UNIT_GUARD 0\n\
#endif\n";

/// [`DRIVER_C`] printing the size of a work area the header sets.
fn driver_printing_the_work_area() -> String {
    let driver = DRIVER_C.replace(
        "int main(void) {\n",
        "int main(void) {\n  printf(\"work area %d\\n\", 16 + UNIT_GUARD);\n",
    );
    assert_ne!(driver, DRIVER_C);
    driver
}

#[test]
fn a_size_the_c_grows_under_the_checker_is_not_laid_at_the_rust() {
    // The test program prints a size from the header: 16 plainly, 80 under
    // the memory checker, linked with the C as with the Rust. Held to the
    // C-linked run under the same checker, the correct Rust passes.
    let unit_h = format!("{PADDED_H}{UNIT_H}");
    let driver = driver_printing_the_work_area();
    let verdict = verify_with_files(
        "cmem-padded",
        FFI_RS,
        &[
            ("src/mem/unit.h", &unit_h),
            ("migration/units/u-mem/driver.c", &driver),
        ],
    );
    assert!(verdict.green, "{}", describe(&verdict));
    assert_eq!(
        check(&verdict, "sanitizers-rust").detail,
        "asan+ubsan clean with the Rust linked"
    );
}

/// What the judge says when a failure with the memory checker on is not the
/// judged Rust's.
fn not_judged(tag: &str, ffi_rs: &str, files: &[(&str, &str)]) -> String {
    let tmp = TempDir::new(tag);
    let (target, unit) = memory_target(tmp.path(), LIB_RS_WITH_CMEM, ffi_rs, true);
    for (path, text) in files {
        write(&tmp.path().join(path), text);
    }
    match CAbiDifferential.verify(&target, &unit) {
        Err(harness_core::Error::NotJudged { unit, words, .. }) => {
            assert_eq!(unit, "u-mem");
            words
        }
        Err(e) => panic!("{e}"),
        Ok(verdict) => panic!("judged:\n{}", describe(&verdict)),
    }
}

#[test]
fn a_red_check_says_the_c_prints_differently_under_the_checker() {
    // The same size from the header, and a Rust that gives a block back
    // twice: red for the Rust's fault, the C's own difference said after it.
    let unit_h = format!("{PADDED_H}{UNIT_H}");
    let driver = driver_printing_the_work_area();
    let ffi = FFI_RS.replace(RELEASE_ONCE, &format!("{RELEASE_ONCE}    {RELEASE_ONCE}"));
    let verdict = verify_with_files(
        "cmem-padded-double-free",
        &ffi,
        &[
            ("src/mem/unit.h", &unit_h),
            ("migration/units/u-mem/driver.c", &driver),
        ],
    );
    let san = check(&verdict, "sanitizers-rust");
    assert!(!san.passed, "{}", describe(&verdict));
    assert!(
        san.detail.starts_with("a block was given back twice ("),
        "{}",
        san.detail
    );
    assert!(
        san.detail.ends_with(
            "; the C itself prints differently with the memory checker on (stdout at line 1: \
             the plain run printed \"work area 16\", the checked run \"work area 80\"), so part \
             of this may come from how the C is built, not from the Rust"
        ),
        "{}",
        san.detail
    );
}

#[test]
fn a_difference_the_pieces_own_c_makes_under_the_checker_is_the_test_programs() {
    // The piece's own C adds guard bytes to what it reports when it is
    // checked; the Rust cannot know it is checked, and prints the plain
    // figure both ways.
    let unit_c = UNIT_C
        .replace(
            "#include \"unit.h\"\n",
            &format!(
                "#include \"unit.h\"\n{}",
                PADDED_H.replace("UNIT_GUARD", "OWN_GUARD")
            ),
        )
        .replace("return p[0];", "return p[0] + OWN_GUARD;");
    assert!(unit_c.contains("p[0] + OWN_GUARD"));
    // Written by hand, the test program is the person's to edit: no command
    // of the harness's measures it again, or writes another.
    let words = not_judged("cmem-own-guard", FFI_RS, &[("src/mem/unit.c", &unit_c)]);
    assert!(
        words.starts_with("u-mem's Rust was not judged, and nothing is said against it")
            && words.contains(
                "stdout at line 2, after \"hello\"\nplain: \"peek 104\"\nwith the memory \
                 checker: \"peek 168\""
            )
            && words.contains(
                "the test program is what must change. It was written by hand \
                 (migration/units/u-mem/driver.c), so it is yours to edit: take out what it \
                 prints that such a build changes"
            )
            && !words.contains("gen-driver"),
        "{words}"
    );
    // The harness's own has its record beside it, and is measured again.
    let own = [("src/mem/unit.c", unit_c.as_str()), RECORDED];
    let words = not_judged("cmem-own-guard-recorded", FFI_RS, &own);
    assert!(
        words.contains("what must change: run `harness gen-driver u-mem --measure-again`")
            && !words.contains("by hand"),
        "{words}"
    );
}

/// What says that the harness wrote the test program.
const RECORDED: (&str, &str) = ("migration/units/u-mem/driver-validation.json", "{}\n");

/// A test program that fails with the C alone: what is said does not claim
/// that a file changed, and one written by hand is sent to no command.
#[test]
fn a_test_program_that_fails_with_the_c_alone_is_said_to() {
    let driver = DRIVER_C.replace(
        "printf(\"done",
        "char* c = malloc(8);\n  volatile int nine = 9;\n  c[nine] = 1;\n  free(c);\n  \
         printf(\"done",
    );
    assert_ne!(driver, DRIVER_C);
    let file = ("migration/units/u-mem/driver.c", driver.as_str());
    let words = not_judged("cmem-c-fails", FFI_RS, &[file]);
    assert!(
        words.contains("fails with every piece as C, so with no Rust at all")
            && words.contains("written by hand (migration/units/u-mem/driver.c), so it is yours")
            && !words.contains("gen-driver"),
        "{words}"
    );
    let words = not_judged("cmem-c-fails-recorded", FFI_RS, &[file, RECORDED]);
    assert!(
        words.contains(
            "It did not when it was accepted: something changed since, or it does not happen on \
             every run. Run `harness gen-driver u-mem --measure-again`."
        ),
        "{words}"
    );
}

/// C that marks a block as off-limits when it is built with the
/// memory checker, and unmarks it before it reads it: the Rust, which knows
/// nothing of the marks, reads it marked.
#[test]
fn memory_the_c_marks_itself_is_said_to_be_that() {
    let marks = "#if defined(__has_feature)\n#  if __has_feature(address_sanitizer)\n\
                 #    include <sanitizer/asan_interface.h>\n\
                 #    define UNIT_MARK(p) __asan_poison_memory_region((p), 8)\n\
                 #    define UNIT_UNMARK(p) __asan_unpoison_memory_region((p), 6)\n\
                 #  endif\n#endif\n#ifndef UNIT_MARK\n#  define UNIT_MARK(p) ((void)(p))\n\
                 #  define UNIT_UNMARK(p) ((void)(p))\n#endif\n";
    let unit_h = format!("{marks}{UNIT_H}");
    let unit_c = UNIT_C.replace("return p[0];", "UNIT_UNMARK(p); return p[0];");
    assert_ne!(unit_c, UNIT_C);
    let driver = DRIVER_C.replace("printf(\"peek", "UNIT_MARK(a);\nprintf(\"peek");
    assert_ne!(driver, DRIVER_C);
    let verdict = verify_with_files(
        "cmem-marked",
        FFI_RS,
        &[
            ("src/mem/unit.h", &unit_h),
            ("src/mem/unit.c", &unit_c),
            ("migration/units/u-mem/driver.c", &driver),
        ],
    );
    let san = check(&verdict, "sanitizers-rust");
    assert!(
        !san.passed
            && san.detail.starts_with(
                "memory was used that the C itself marks as off-limits when it is built with the \
                 memory checker ("
            )
            && san.detail.contains("src/mem/unit.h"),
        "{}",
        describe(&verdict)
    );
}

#[test]
fn a_release_the_plain_run_does_not_notice_is_caught() {
    // The test program reads the string after the peek and never gives it
    // back itself: the Rust's early release is a read of freed memory only.
    let driver = DRIVER_C.replace("free(a);\n", "");
    assert_ne!(driver, DRIVER_C);
    let ffi = FFI_RS.replace(
        PEEK,
        "let byte = *p as u8;\n    crate::cmem::release(p as *mut u8);\n    \
         crate::logic::first(byte)\n",
    );
    let verdict = verify_with_driver("cmem-quiet-use", &ffi, &driver);
    assert!(!verdict.green, "{}", describe(&verdict));
    let san = check(&verdict, "sanitizers-rust");
    assert!(
        san.detail.starts_with(
            "memory was used after it was given back (ERROR: AddressSanitizer: heap-use-after-free"
        ),
        "{}",
        san.detail
    );
}

/// [`verify`] of the correct Rust where `unit_peek` first waits for this
/// run's turn in the builds `when` names, and the runs are told `turns`: `h`
/// stands for one a busy machine does not let end.
fn verify_in_turns(
    tag: &str,
    when: &str,
    turns: &str,
) -> Result<Verdict, harness_core::error::Error> {
    let told = common::Turns::new(tag);
    told.say(turns);
    let c = UNIT_C.replace(
        "int unit_peek(const char* p) {",
        &format!(
            "#include <fcntl.h>\n#include <unistd.h>\n#if defined(__SANITIZE_ADDRESS__)\n\
             #define CHECKED 1\n#elif defined(__has_feature)\n#if \
             __has_feature(address_sanitizer)\n#define CHECKED 1\n#endif\n#endif\n\
             static void wait_for_the_turn(void) {{\n{when}\n  {}\n#endif\n}}\n\
             int unit_peek(const char* p) {{\n  wait_for_the_turn();",
            told.c()
        ),
    );
    let tmp = TempDir::new(tag);
    let (target, unit) = memory_target(tmp.path(), LIB_RS_WITH_CMEM, FFI_RS, true);
    write(&tmp.path().join("src/mem/unit.c"), &c);
    let toml = tmp.path().join("harness.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    write(&toml, &format!("{text}timeout_secs = 20\n"));
    harness_core::adopt::testing::adopt(tmp.path());
    let target = TargetContext::load(target.root).expect("target loads");
    CAbiDifferential.verify(&target, &unit)
}

/// A run of the C that a busy machine cut off is nothing to hold a Rust to:
/// with the memory checker it is made again, and the good Rust passes; cut
/// off again, or in the run without the checker, nothing is said of the Rust.
#[test]
fn a_good_rust_is_not_blamed_for_a_run_of_the_c_that_was_cut_off() {
    let checked = "#ifdef CHECKED";
    let verdict = verify_in_turns("cmem-busy-once", checked, "xhx").expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let by_the_c = "sanitizers-rust: C-side run failed: ";
    for (tag, when, turns, judge) in [
        ("cmem-busy-first", checked, "h", "sanitizers: "),
        ("cmem-busy-twice", checked, "xhh", by_the_c),
        (
            "cmem-busy-plain",
            "#ifndef CHECKED",
            "h",
            "differential-driver: C-side run failed: ",
        ),
    ] {
        let said = match verify_in_turns(tag, when, turns) {
            Err(e @ harness_core::error::Error::NotJudged { .. }) => e.to_string(),
            other => panic!("a verdict: {other:?}"),
        };
        assert!(
            harness_core::did_not_end::says_so(&said)
                && said.contains(&format!("The judge said: {judge}timed out after 20s")),
            "{said}"
        );
    }
}
