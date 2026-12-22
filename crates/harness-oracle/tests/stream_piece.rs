//! A piece that reads a C stdio stream it is handed, judged end to end
//! through the public API: a tiny C unit with `int count_bytes(FILE *f)`
//! that reads with `fread`, and the Rust a model writes under the prompt's
//! `[STREAMS]` section — `fread` declared in `src/ffi.rs`'s foreign block,
//! `src/logic.rs` handed a safe closure over it.
//!
//! - The reply screen lets that `src/ffi.rs` through for a unit whose C calls
//!   `fread` (from the one list, `STDIO_STREAM_READ_FNS`), and refuses it
//!   for one whose C does not.
//! - The unit opens no file, so it has no file grant: it has the stream
//!   allowance, and its test program makes the streams it hands the unit in
//!   memory, with `fmemopen`. Such a test program passes every check of its
//!   validation, the planted bugs included, and its record says it was made
//!   under the allowance.
//! - The judge's verdict is green: `fread` is in no capability class, and
//!   the driver, which reads the rest of the stream after the call, sees the
//!   Rust leave it exactly where the C does.
//! - A test program that hands the unit `stdout` instead (what a model
//!   wrote on a real project when no stream could be made) reads nothing,
//!   checks nothing, and is refused by `driver-shape`, in validation and in
//!   the judge's own run.

mod common;

use common::{write, TempDir};
use harness_core::driver::DriverValidation;
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::grants::DriverGrant;
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_llm::emission::{deny_scan_naming, STDIO_STREAM_READ_FNS};
use harness_oracle::{validate_driver, CAbiDifferential};
use std::path::Path;

const UNIT_H: &str = "#include <stdio.h>\nint count_bytes(FILE *f);\n";

/// `count_bytes` reads at most two chunks of four bytes, so where it leaves
/// the stream matters to the caller.
const UNIT_C: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int count_bytes(FILE *f) {\n\
  char buf[4];\n\
  int n = 0;\n\
  for (int i = 0; i < 2; i++) {\n\
    size_t got = fread(buf, 1, sizeof(buf), f);\n\
    if (got == 0) break;\n\
    n += (int)got;\n\
  }\n\
  return n;\n\
}\n";

/// Makes each stream in memory over bytes it owns, hands it to the unit,
/// then prints what the unit returned, where the stream stands and what is
/// left of it.
const DRIVER_C: &str = "#include <stdio.h>\n#include <string.h>\n#include \"unit.h\"\n\
static void feed(const char *label, char *bytes, size_t len) {\n\
  FILE *f = fmemopen(bytes, len, \"rb\");\n\
  if (f == NULL) { printf(\"%s: no stream\\n\", label); return; }\n\
  int n = count_bytes(f);\n\
  long at = ftell(f);\n\
  printf(\"%s: %d at %ld rest:\", label, n, at);\n\
  int c;\n\
  while ((c = fgetc(f)) != EOF) putchar(c);\n\
  printf(\" eof %d\\n\", feof(f) != 0);\n\
  fclose(f);\n\
}\n\
int main(void) {\n\
  char one[] = \"a\";\n\
  char short_[] = \"abcdefg\";\n\
  char four[] = \"abcd\";\n\
  char eight[] = \"abcdefgh\";\n\
  char nine[] = \"abcdefghi\";\n\
  char longer[] = \"abcdefghijkl\";\n\
  feed(\"one\", one, strlen(one));\n\
  feed(\"short\", short_, strlen(short_));\n\
  feed(\"four\", four, strlen(four));\n\
  feed(\"eight\", eight, strlen(eight));\n\
  feed(\"nine\", nine, strlen(nine));\n\
  feed(\"long\", longer, strlen(longer));\n\
  return 0;\n\
}\n";

/// What [`DRIVER_C`] prints, with the C and with the Rust.
const DRIVER_OUT: &str = "one: 1 at 1 rest: eof 1\nshort: 7 at 7 rest: eof 1\n\
four: 4 at 4 rest: eof 1\neight: 8 at 8 rest: eof 1\nnine: 8 at 8 rest:i eof 1\n\
long: 8 at 8 rest:ijkl eof 1\n";

/// Hands the unit its own output: the unit reads nothing from it, so no
/// planted bug in the reading could ever show.
const STDOUT_DRIVER_C: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  for (int i = 0; i < 3; i++) printf(\"%d\\n\", count_bytes(stdout));\n\
  return 0;\n\
}\n";

const FFI_RS: &str = "use core::ffi::c_void;\n\n\
extern \"C\" {\n    \
fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;\n}\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn count_bytes(f: *mut c_void) -> i32 {\n    \
crate::logic::count_bytes(&mut |buf: &mut [u8]| unsafe {\n        \
fread(buf.as_mut_ptr().cast(), 1, buf.len(), f)\n    \
})\n}\n";

const LOGIC_RS: &str =
    "pub fn count_bytes(read: &mut dyn FnMut(&mut [u8]) -> usize) -> i32 {\n    \
let mut buf = [0u8; 4];\n    \
let mut n = 0i32;\n    \
for _ in 0..2 {\n        \
let got = read(&mut buf);\n        \
if got == 0 {\n            \
break;\n        \
}\n        \
n += got as i32;\n    \
}\n    \
n\n}\n";

/// A tiny target whose one unit reads a stream it is handed and opens no
/// file, with `driver` as its test program and the candidate crate laid
/// out as migrate writes it.
fn stream_target(root: &Path, driver: &str) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"streams\"\nsource_dir = \"src/streams\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/streams/unit.h"), UNIT_H);
    write(&root.join("src/streams/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-streams/driver.c"), driver);
    let crate_dir = root.join("migration/units/u-streams/streams_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("streams_rs"),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(false, false, false),
    );
    write(&crate_dir.join("src/logic.rs"), LOGIC_RS);
    write(&crate_dir.join("src/ffi.rs"), FFI_RS);

    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            FileRecord {
                path: "src/streams/unit.c".to_string(),
                hash: String::new(),
                includes: vec!["src/streams/unit.h".to_string()],
            },
            FileRecord {
                path: "src/streams/unit.h".to_string(),
                hash: String::new(),
                includes: Vec::new(),
            },
        ],
        refs: vec![RefRecord {
            from: "count_bytes".into(),
            file: "src/streams/unit.c".into(),
            to: "fread".into(),
            refkind: "call".into(),
            resolved: false,
        }],
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-streams\"\nstatus = \"pending\"\nfiles = [\"src/streams/unit.c\"]\n\
         symbols = [\"count_bytes\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-streams/driver.c\"\nrust_crate = \"streams_rs\"\n\
         replaces = [\"src/streams/unit.c\"]\n",
    )
    .expect("unit parses");
    assert!(!harness_core::grants::file_grant(&facts, &unit));
    assert_eq!(
        harness_core::grants::driver_grant(&facts, &unit),
        DriverGrant::Streams
    );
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

fn describe_validation(v: &DriverValidation) -> String {
    v.checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The refusal `driver-shape` gives a test program of a unit handed a
/// stream that never makes one.
const NO_STREAM_MADE: &str = "the unit reads a stream it is handed, and this test program never \
                              makes one: it must make its input streams in memory with fmemopen";

#[test]
fn a_piece_reading_a_handed_stream_is_tested_on_streams_made_in_memory_and_judged_green() {
    // The reply screen: allowed with the stream-reading list, refused
    // without it.
    assert_eq!(
        deny_scan_naming(LOGIC_RS, FFI_RS, &STDIO_STREAM_READ_FNS, &[], &[], false),
        Vec::<String>::new()
    );
    let refused = deny_scan_naming(LOGIC_RS, FFI_RS, &[], &[], &[], false);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("foreign `extern"), "{refused:?}");

    let tmp = TempDir::new("stream-piece");
    let (target, unit) = stream_target(tmp.path(), DRIVER_C);

    // The test program's own validation, sandboxed as every run of it is:
    // every check passes, the planted bugs included, and the record says
    // it was made under the stream allowance.
    let driver = tmp.path().join("migration/units/u-streams/driver.c");
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    assert!(v.green, "{}", describe_validation(&v));
    let mutation = v
        .checks
        .iter()
        .find(|c| c.name == "mutation")
        .expect("a mutation check");
    assert!(mutation.passed, "{}", describe_validation(&v));
    let stats = v.mutation.as_ref().expect("mutation stats");
    assert!(stats.killed > 0, "{stats:?}");
    let says: Vec<&str> = (v.inputs.toolchain.iter().map(String::as_str))
        .filter(|t| t.starts_with("observable: ") || t.starts_with("driver "))
        .collect();
    assert_eq!(
        says,
        [
            "observable: stdout+stderr",
            "driver streams: made in memory"
        ],
        "{:?}",
        v.inputs.toolchain
    );
    assert!(v.made_streams_in_memory());
    assert!(!v.looked_at_files());

    // The judge: green, and the Rust left each stream where the C leaves it.
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    for name in ["capabilities", "driver-shape"] {
        let check = verdict
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("a {name} check"));
        assert!(check.passed, "{}", describe(&verdict));
    }
    let out = std::fs::read_to_string(tmp.path().join("migration/build/u-streams/drv_rs.out"))
        .expect("the Rust side's output is kept");
    assert_eq!(out, DRIVER_OUT, "{}", describe(&verdict));
}

#[test]
fn a_test_program_that_hands_the_piece_its_own_output_is_refused() {
    let tmp = TempDir::new("stream-piece-stdout");
    let (target, unit) = stream_target(tmp.path(), STDOUT_DRIVER_C);
    let driver = tmp.path().join("migration/units/u-streams/driver.c");

    // Validation: it builds, and `driver-shape` refuses it in one sentence;
    // nothing after it runs.
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    assert!(!v.green, "{}", describe_validation(&v));
    let names: Vec<&str> = v.checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["driver-build", "driver-shape"], "{names:?}");
    assert!(v.checks[0].passed, "{}", describe_validation(&v));
    assert_eq!(v.checks[1].detail, NO_STREAM_MADE);

    // The judge's own run refuses it the same way.
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green, "{}", describe(&verdict));
    let shape = verdict
        .checks
        .iter()
        .find(|c| c.name == "driver-shape")
        .expect("a driver-shape check");
    assert!(!shape.passed, "{}", describe(&verdict));
    assert_eq!(shape.detail, NO_STREAM_MADE);
}
