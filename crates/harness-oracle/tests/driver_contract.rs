//! What the question for a test program promises (`harness-llm`'s driver
//! contract), held to the judge end to end (the zstd run of 2026-12-21):
//! what a piece prints to the error stream is compared, for the C and for a
//! Rust that writes with `eprint!`, and a line of the test program's own
//! names the case; a function of another piece is refused though it is
//! linked; a test program may wait for a piece's threads through `_Atomic`;
//! and a refusal by the sanitizers says what they said.

mod common;

use common::{two, write, TempDir};
use harness_core::driver::DriverValidation;
use harness_core::facts::FileRecord;
use harness_core::traits::OracleStrategy;
use harness_core::verdict::Check;
use harness_core::{Facts, TargetContext, Unit};
use harness_oracle::{validate_driver, CAbiDifferential};
use std::path::Path;

/// A piece whose messages go to the error stream, at the level it is told.
const TALK_C: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int talk_check(int level, int n) {\n\
  if (n < 0) {\n\
    if (level >= 1) fprintf(stderr, \"a negative count\\n\");\n\
    return -1;\n\
  }\n\
  if (n > 100) {\n\
    if (level >= 2) fprintf(stderr, \"a large count: %d\\n\", n);\n\
    return 100;\n\
  }\n\
  return n;\n\
}\n";
const TALK_H: &str = "int talk_check(int level, int n);\n";

/// The approved way: the messages asked for, each case named on the error
/// stream right before its call.
const TALK_DRIVER: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  int k = 0;\n\
  for (int level = 0; level <= 2; level++)\n\
    for (int n = -2; n <= 104; n += 1) {\n\
      fprintf(stderr, \"case %d\\n\", ++k);\n\
      printf(\"case %d ret=%d\\n\", k, talk_check(level, n));\n\
    }\n\
  return 0;\n\
}\n";

/// The same calls at the level that prints nothing.
const QUIET_DRIVER: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  for (int n = -2; n <= 104; n += 1) printf(\"n=%d ret=%d\\n\", n, talk_check(0, n));\n\
  return 0;\n\
}\n";

fn talk_rs(body: &str) -> String {
    format!(
        "#[no_mangle]\npub extern \"C\" fn talk_check(level: i32, n: i32) -> i32 {{\n{body}\n}}\n"
    )
}

const TALK_RS: &str = "    if n < 0 {\n        if level >= 1 { eprintln!(\"a negative count\"); }\n        \
     return -1;\n    }\n    if n > 100 {\n        if level >= 2 { eprintln!(\"a large count: {n}\"); }\n        \
     return 100;\n    }\n    n";

/// A one-file target `u-one` with `unit.c`, `unit.h`, its test program and,
/// when given, its Rust.
fn target(
    root: &Path,
    symbols: &str,
    c: &str,
    h: &str,
    driver: &str,
    rust: Option<&str>,
) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"one\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/unit.c"), c);
    write(&root.join("src/unit.h"), h);
    write(&root.join("migration/units/u-one/driver.c"), driver);
    if let Some(rust) = rust {
        let dir = root.join("migration/units/u-one/one_rs");
        write(
            &dir.join("Cargo.toml"),
            "[package]\nname = \"one_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n\
             [profile.release]\npanic = \"abort\"\n",
        );
        write(&dir.join("src/lib.rs"), rust);
    }
    let file = |path: &str, includes: &[&str]| FileRecord {
        path: path.to_string(),
        hash: String::new(),
        includes: includes.iter().map(|i| (*i).to_string()).collect(),
    };
    Facts {
        frontend: "test-inline".to_string(),
        files: vec![file("src/unit.c", &["src/unit.h"]), file("src/unit.h", &[])],
        ..Facts::default()
    }
    .store(&root.join("migration/facts.jsonl"))
    .expect("facts stored");
    let unit: Unit = toml::from_str(&format!(
        "id = \"u-one\"\nstatus = \"pending\"\nfiles = [\"src/unit.c\"]\nsymbols = [{symbols}]\n\n\
         [oracle]\nkind = \"c-abi-differential\"\ndriver = \"migration/units/u-one/driver.c\"\n\
         rust_crate = \"one_rs\"\nreplaces = [\"src/unit.c\"]\n"
    ))
    .expect("unit parses");
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

fn validated(
    tag: &str,
    symbols: &str,
    c: &str,
    h: &str,
    driver: &str,
) -> (TempDir, DriverValidation) {
    let tmp = TempDir::new(tag);
    let (target, unit) = target(tmp.path(), symbols, c, h, driver, None);
    let path = tmp.path().join("migration/units/u-one/driver.c");
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    (tmp, v)
}

fn describe(checks: &[Check]) -> String {
    checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The planted bugs a validation missed that only change a message's text.
fn missed_messages(v: &DriverValidation) -> usize {
    v.mutation
        .as_ref()
        .expect("measured")
        .survivors
        .iter()
        .filter(|s| s.operator == "string-literal")
        .count()
}

#[test]
fn a_planted_bug_that_only_changes_a_message_is_caught_on_the_error_stream() {
    let (_tmp, v) = validated(
        "contract-talk",
        "\"talk_check\"",
        TALK_C,
        TALK_H,
        TALK_DRIVER,
    );
    assert!(v.green, "{}", describe(&v.checks));
    assert_eq!(missed_messages(&v), 0, "{:?}", v.mutation);
    // The same calls without the messages asked for: those bugs are missed.
    let (_tmp, v) = validated(
        "contract-quiet",
        "\"talk_check\"",
        TALK_C,
        TALK_H,
        QUIET_DRIVER,
    );
    assert_eq!(missed_messages(&v), 2, "{}", describe(&v.checks));
}

#[test]
fn a_rust_that_writes_with_eprint_is_held_to_the_same_error_stream() {
    let judge = |tag: &str, body: &str| {
        let tmp = TempDir::new(tag);
        let (target, unit) = target(
            tmp.path(),
            "\"talk_check\"",
            TALK_C,
            TALK_H,
            TALK_DRIVER,
            Some(&talk_rs(body)),
        );
        CAbiDifferential
            .verify(&target, &unit)
            .expect("oracle runs")
    };
    let same = judge("contract-rust-same", TALK_RS);
    assert!(same.green, "{}", describe(&same.checks));
    let diff = |v: &harness_core::Verdict| {
        v.checks
            .iter()
            .find(|c| c.name == "differential-driver")
            .expect("compared")
            .clone()
    };
    assert!(
        diff(&same).detail.contains("(stderr: "),
        "{:?}",
        diff(&same)
    );

    let other = judge(
        "contract-rust-other",
        &TALK_RS.replace("a large count: {n}", "a big count: {n}"),
    );
    assert!(!diff(&other).passed);
    assert!(diff(&other).detail.contains("stderr differs"), "{other:?}");

    // The same messages in the same order, one of them in another case:
    // only the test program's own lines tell.
    let moved = judge(
        "contract-rust-moved",
        &TALK_RS
            .replace(
                "if level >= 1 { eprintln!(\"a negative count\"); }",
                "if level >= 1 && n == -2 { eprintln!(\"a negative count\"); }",
            )
            .replace(
                "    n",
                "    if n == 0 && level >= 1 { eprintln!(\"a negative count\"); }\n    n",
            ),
    );
    assert!(!diff(&moved).passed, "{}", describe(&moved.checks));
}

/// A function of another piece is refused although it is linked and its
/// header is one the test program may include: only the piece's own symbols
/// and the C library's list.
#[test]
fn a_function_of_a_linked_piece_is_refused_by_name() {
    let tmp = TempDir::new("contract-linked");
    let root = tmp.path();
    let target = two::lay_out(root);
    let unit = two::unit(root, "u-caller");
    let driver = root.join("migration/units/u-caller/driver.c");
    write(
        &driver,
        "#include <stdio.h>\n#include \"caller.h\"\n#include \"callee.h\"\nint main(void) {\n  \
         printf(\"%d %d\\n\", caller_sum(3), callee_mix(4));\n  return 0;\n}\n",
    );
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    let said = describe(&v.checks);
    assert!(v.checks[0].passed, "it links: {said}");
    assert_eq!(
        v.checks[1].detail,
        "the driver references functions outside the unit and the driver libc allowlist: \
         callee_mix",
        "{said}"
    );
}

/// A type only the piece's `.c` file defines, written again in the test
/// program: accepted, and the planted bugs in what the piece does with it are
/// caught. The bans hold inside it, and so a type that needs a banned word is
/// not to be copied.
#[test]
fn a_type_only_the_c_file_defines_may_be_written_again() {
    let types = "enum edge { FLAT = 2, ROUND };\nstruct box { int width, height; enum edge edge; \
                 union { char tag[4]; int number; } mark; struct box *next; };\n";
    let c = format!(
        "#include \"unit.h\"\n{types}int box_area(const struct box *b) {{\n  int n = 0;\n  \
         for (; b; b = b->next) n += b->width * b->height + (b->edge == ROUND) + b->mark.number;\n  \
         return n;\n}}\nvoid box_turn(struct box *b) {{ int w = b->width; b->width = b->height; \
         b->height = w; }}\n"
    );
    let h = "struct box;\nint box_area(const struct box *b);\nvoid box_turn(struct box *b);\n";
    let driver = |types: &str| {
        format!(
            "#include <stdio.h>\n#include \"unit.h\"\n{types}int main(void) {{\n  \
             struct box last = {{ 3, 4, ROUND, {{ .number = 9 }}, NULL }};\n  \
             struct box first = {{ 5, 7, FLAT, {{ .number = 1 }}, &last }};\n  \
             for (int i = 0; i < 3; i++) {{\n    first.width += i;\n    box_turn(&first);\n    \
             printf(\"%d %d %d %d\\n\", box_area(&first), box_area(&last), first.width, \
             first.height);\n  }}\n  printf(\"%d\\n\", box_area(NULL));\n  return 0;\n}}\n"
        )
    };
    let symbols = "\"box_area\", \"box_turn\"";
    let (_tmp, v) = validated("contract-own-type", symbols, &c, h, &driver(types));
    assert!(v.green, "{}", describe(&v.checks));
    for (from, to, words) in [
        (
            "struct box *next; }",
            "struct box *next; uintptr_t at; }",
            "uintptr_t",
        ),
        (
            "struct box *next; }",
            "struct box *next; } __attribute__((packed))",
            "__attribute__",
        ),
    ] {
        let banned = types.replace(from, to);
        assert_ne!(banned, types);
        let (_tmp, v) = validated("contract-banned-type", symbols, &c, h, &driver(&banned));
        let said = describe(&v.checks);
        assert!(!v.green && said.contains(words), "{said}");
    }
}

/// The contract's way to wait for a thread of the piece's: `_Atomic`
/// integers shared with a function the piece calls back, and a loop.
#[test]
fn a_test_program_may_wait_for_a_thread_with_atomic() {
    let c = "#include <pthread.h>\n#include \"unit.h\"\n\
static pthread_t worker;\nstatic work_fn todo;\nstatic int given;\n\
static void* run(void* p) { (void)p; todo(given * 3); return 0; }\n\
int work_start(work_fn f, int n) { todo = f; given = n + 1; return pthread_create(&worker, 0, run, 0); }\n\
int work_finish(void) { return pthread_join(worker, 0); }\n";
    let h = "typedef void (*work_fn)(int);\nint work_start(work_fn f, int n);\nint work_finish(void);\n";
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
static _Atomic int done;\nstatic _Atomic int sum;\n\
static void note(int n) { sum += n; done++; }\n\
int main(void) {\n\
  for (int i = 0; i < 20; i++) {\n\
    int r = work_start(note, i);\n\
    while (done <= i) { }\n\
    printf(\"case %d start=%d sum=%d finish=%d\\n\", i, r, sum, work_finish());\n\
  }\n\
  return 0;\n\
}\n";
    let (_tmp, v) = validated(
        "contract-atomic",
        "\"work_start\", \"work_finish\"",
        c,
        h,
        driver,
    );
    let shape = v.checks.iter().find(|c| c.name == "driver-shape");
    assert!(shape.is_some_and(|c| c.passed), "{}", describe(&v.checks));
    let clean = v.checks.iter().find(|c| c.name == "sanitizers");
    assert!(clean.is_some_and(|c| c.passed), "{}", describe(&v.checks));
    // The other way to write it does not pass, as the contract says.
    let (_tmp, v) = validated(
        "contract-atomic-parens",
        "\"work_start\", \"work_finish\"",
        c,
        h,
        &driver.replace("_Atomic int sum", "_Atomic(int) sum"),
    );
    assert!(!v.checks[1].passed, "{}", describe(&v.checks));
}

/// A test program that reads past a buffer it hands the piece is told what
/// the sanitizer saw, where, and in the same words when it runs again.
#[test]
fn a_read_past_a_buffer_is_refused_with_what_the_sanitizer_said() {
    let c = "#include \"unit.h\"\nint sum_bytes(const unsigned char* p, int n) {\n  \
             int s = 0;\n  for (int i = 0; i < n; i++) s += p[i];\n  return s & 1;\n}\n";
    let h = "int sum_bytes(const unsigned char* p, int n);\n";
    let driver = |call: &str| {
        format!(
            "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include \"unit.h\"\n\
             static void one_block(void) {{\n  unsigned char* p = malloc(10);\n  \
             memset(p, 2, 10);\n  int r = {call};\n  printf(\"ret=%d\\n\", r > 5);\n  free(p);\n}}\n\
             int main(void) {{ one_block(); return 0; }}\n"
        )
    };
    let refusal = |tag: &str| {
        let (_tmp, v) = validated(tag, "\"sum_bytes\"", c, h, &driver("sum_bytes(p, 11)"));
        let last = v.checks.last().expect("a check").clone();
        assert_eq!(last.name, "sanitizers", "{}", describe(&v.checks));
        assert!(!last.passed);
        last.detail
    };
    let said = refusal("contract-past-1");
    eprintln!("{said}");
    for part in [
        "sanitizer reported errors:\nAddressSanitizer: heap-buffer-overflow on address <address>\n",
        "READ of size 1 at <address> thread T0\n",
        "in sum_bytes, called from ",
        "is located 0 bytes after 10-byte region",
    ] {
        assert!(said.contains(part), "{part:?} in {said}");
    }
    assert_eq!(refusal("contract-past-2"), said);
}
