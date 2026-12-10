//! A piece that reads a C stdio stream it is handed, judged end to end
//! through the public API: a tiny C unit with `int count_bytes(FILE *f)`
//! that reads with `fread`, and the Rust a model writes under the prompt's
//! `[STREAMS]` section — `fread` declared in `src/ffi.rs`'s foreign block,
//! `src/logic.rs` handed a safe closure over it.
//!
//! - The reply screen lets that `src/ffi.rs` through for a unit whose C calls
//!   `fread` (from the one list, `STDIO_STREAM_READ_FNS`), and refuses it
//!   for one whose C does not.
//! - The judge's verdict is green: `fread` is in no capability class, and
//!   the driver, which reads the rest of the stream after the call, sees the
//!   Rust leave it exactly where the C does.
//!
//! The unit also opens a file (`file_size`), so it has the file grant: a
//! test program may make a stream to hand over only with the file grant's
//! functions (`fopen` in its own folder); without the grant the driver's
//! allowlist offers no way to make one (no `fmemopen`, no `tmpfile`).

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_llm::emission::{deny_scan_naming, STDIO_STREAM_READ_FNS};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const UNIT_H: &str =
    "#include <stdio.h>\nint count_bytes(FILE *f);\nint file_size(const char *path);\n";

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
}\n\
int file_size(const char *path) {\n\
  FILE *f = fopen(path, \"rb\");\n\
  if (!f) return -1;\n\
  int n = 0;\n\
  while (fgetc(f) != EOF) n++;\n\
  fclose(f);\n\
  return n;\n\
}\n";

/// Writes a file in the run's own folder, hands the unit a stream on it,
/// then prints what the unit left of it.
const DRIVER_C: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  const char *inputs[] = {\"a\", \"abcdefg\", \"abcdefghijkl\"};\n\
  for (int i = 0; i < 3; i++) {\n\
    FILE *w = fopen(\"input.txt\", \"wb\");\n\
    if (!w) { printf(\"no file\\n\"); return 1; }\n\
    fputs(inputs[i], w);\n\
    fclose(w);\n\
    FILE *f = fopen(\"input.txt\", \"rb\");\n\
    if (!f) { printf(\"no stream\\n\"); return 1; }\n\
    int n = count_bytes(f);\n\
    printf(\"%d:\", n);\n\
    int c;\n\
    while ((c = fgetc(f)) != EOF) putchar(c);\n\
    fclose(f);\n\
    printf(\" size %d\\n\", file_size(\"input.txt\"));\n\
  }\n\
  remove(\"input.txt\");\n\
  printf(\"missing %d\\n\", file_size(\"no-such-file\"));\n\
  return 0;\n\
}\n";

const FFI_RS: &str = "use core::ffi::{c_char, c_void, CStr};\n\n\
extern \"C\" {\n    \
fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;\n}\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn count_bytes(f: *mut c_void) -> i32 {\n    \
crate::logic::count_bytes(&mut |buf: &mut [u8]| unsafe {\n        \
fread(buf.as_mut_ptr().cast(), 1, buf.len(), f)\n    \
})\n}\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn file_size(path: *const c_char) -> i32 {\n    \
crate::logic::file_size(CStr::from_ptr(path).to_bytes())\n}\n";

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
n\n}\n\n\
pub fn file_size(path: &[u8]) -> i32 {\n    \
match std::fs::read(String::from_utf8_lossy(path).as_ref()) {\n        \
Ok(bytes) => bytes.len() as i32,\n        \
Err(_) => -1,\n    \
}\n}\n";

/// A tiny target whose one unit reads a stream it is handed (and opens a
/// file), with the candidate crate laid out as migrate writes it.
fn stream_target(root: &Path) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"streams\"\nsource_dir = \"src/streams\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/streams/unit.h"), UNIT_H);
    write(&root.join("src/streams/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-streams/driver.c"), DRIVER_C);
    let crate_dir = root.join("migration/units/u-streams/streams_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("streams_rs"),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        harness_llm::candidate_lib_rs(true),
    );
    write(&crate_dir.join(harness_llm::SYS_PATH), harness_llm::SYS_RS);
    write(&crate_dir.join("src/logic.rs"), LOGIC_RS);
    write(&crate_dir.join("src/ffi.rs"), FFI_RS);

    let call = |from: &str, to: &str| RefRecord {
        from: from.into(),
        file: "src/streams/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
    };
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
        refs: vec![
            call("count_bytes", "fread"),
            call("file_size", "fopen"),
            call("file_size", "fgetc"),
            call("file_size", "fclose"),
        ],
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-streams\"\nstatus = \"pending\"\nfiles = [\"src/streams/unit.c\"]\n\
         symbols = [\"count_bytes\", \"file_size\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-streams/driver.c\"\nrust_crate = \"streams_rs\"\n\
         replaces = [\"src/streams/unit.c\"]\n",
    )
    .expect("unit parses");
    assert!(harness_core::grants::file_grant(&facts, &unit));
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

#[test]
fn a_piece_reading_a_handed_stream_with_fread_is_screened_in_and_judged_green() {
    // The reply screen: allowed with the stream-reading list, refused
    // without it.
    assert_eq!(
        deny_scan_naming(LOGIC_RS, FFI_RS, &STDIO_STREAM_READ_FNS, &[], &[], true),
        Vec::<String>::new()
    );
    let refused = deny_scan_naming(LOGIC_RS, FFI_RS, &[], &[], &[], true);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].contains("foreign `extern"), "{refused:?}");

    let tmp = TempDir::new("stream-piece");
    let (target, unit) = stream_target(tmp.path());
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let caps = verdict
        .checks
        .iter()
        .find(|c| c.name == "capabilities")
        .expect("a capabilities check");
    assert!(caps.passed, "{}", describe(&verdict));
    // The Rust left each stream where the C leaves it.
    let out = std::fs::read_to_string(tmp.path().join("migration/build/u-streams/drv_rs.out"))
        .expect("the Rust side's output is kept");
    assert_eq!(
        out,
        "1: size 1\n7: size 7\n8:ijkl size 12\nmissing -1\n",
        "{}",
        describe(&verdict)
    );
}
