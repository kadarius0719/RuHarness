//! A piece whose C hands memory to its caller and releases memory its
//! caller hands in (DECISIONS 2026-12-15, "The memory module, proved by
//! hand"), judged end to end through the public API: a tiny C unit, and a
//! Rust candidate laid out as the migrate stage writes it for a unit with
//! the memory grant — the harness-owned `src/lib.rs` that declares
//! `mod cmem;` and the harness-owned `src/cmem.rs`, both the very texts of
//! harness-llm.
//!
//! The test program releases the string the piece returns with plain
//! `free()`, and hands the piece a block of its own `malloc` to release:
//! with the Rust linked in, both go through C's one allocator.

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const UNIT_H: &str = "char *unit_greet(const char *name);\nint unit_take(char *block);\n";

const UNIT_C: &str = "#include <stdlib.h>\n#include <string.h>\n#include \"unit.h\"\n\
char *unit_greet(const char *name) {\n\
  size_t n = strlen(name);\n\
  char *out = malloc(n + 7);\n\
  if (!out) return NULL;\n\
  memcpy(out, \"hello \", 6);\n\
  memcpy(out + 6, name, n + 1);\n\
  return out;\n\
}\n\
int unit_take(char *block) {\n\
  int first = block ? (unsigned char)block[0] : -1;\n\
  free(block);\n\
  return first;\n\
}\n";

const DRIVER_C: &str = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\
#include \"unit.h\"\n\
int main(void) {\n\
  const char *names[] = { \"world\", \"\", \"cmem\" };\n\
  for (int i = 0; i < 3; i++) {\n\
    char *s = unit_greet(names[i]);\n\
    printf(\"greet %s\\n\", s ? s : \"(null)\");\n\
    free(s);\n\
  }\n\
  for (int i = 0; i < 1000; i++) free(unit_greet(\"again\"));\n\
  char *b = malloc(4);\n\
  memcpy(b, \"xyz\", 4);\n\
  printf(\"take %d\\n\", unit_take(b));\n\
  printf(\"take %d\\n\", unit_take(NULL));\n\
  return 0;\n\
}\n";

/// The Rust: the string handed out is a `cmem::Block` of the C's size,
/// handed to the C side with `into_raw`; the block handed in is listed in
/// a `cmem::Released`, which the wrapper gives back with `cmem::finish`.
const LOGIC_RS: &str = "use crate::cmem::{Allocator, Block, Released};\n\
use std::ffi::c_void;\n\n\
pub fn greet(name: &[u8]) -> *mut c_void {\n    \
let n = name.len();\n    \
let Some(mut out) = Block::new(n + 7, Allocator::C) else {\n        \
return std::ptr::null_mut();\n    \
};\n    \
let bytes = out.bytes_mut();\n    \
bytes[..6].copy_from_slice(b\"hello \");\n    \
bytes[6..6 + n].copy_from_slice(name);\n    \
bytes[6 + n] = 0;\n    \
out.into_raw()\n}\n\n\
pub fn take(block: *mut c_void, first: Option<u8>) -> (i32, Released) {\n    \
let mut released = Released::new(Allocator::C);\n    \
released.push(block);\n    \
(first.map_or(-1, i32::from), released)\n}\n";

const FFI_RS: &str = "use crate::cmem;\nuse std::ffi::{c_char, CStr};\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn unit_greet(name: *const c_char) -> *mut c_char {\n    \
crate::logic::greet(CStr::from_ptr(name).to_bytes()).cast()\n}\n\n\
#[no_mangle]\n\
pub unsafe extern \"C\" fn unit_take(block: *mut c_char) -> i32 {\n    \
let first = if block.is_null() { None } else { Some(*block.cast::<u8>()) };\n    \
cmem::finish(crate::logic::take(block.cast(), first))\n}\n";

/// A tiny target whose one unit takes memory from C's allocator and gives
/// memory back to it, with the candidate crate laid out as migrate writes
/// it for a unit with the memory grant.
fn memory_target(root: &Path) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"memory\"\nsource_dir = \"src/memory\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/memory/unit.h"), UNIT_H);
    write(&root.join("src/memory/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-memory/driver.c"), DRIVER_C);
    let crate_dir = root.join("migration/units/u-memory/memory_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("memory_rs"),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(false, true, false),
    );
    write(
        &crate_dir.join(harness_llm::CMEM_PATH),
        harness_llm::CMEM_RS,
    );
    write(&crate_dir.join("src/logic.rs"), LOGIC_RS);
    write(&crate_dir.join("src/ffi.rs"), FFI_RS);

    let call = |to: &str| RefRecord {
        from: "unit_greet".into(),
        file: "src/memory/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
    };
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            FileRecord {
                path: "src/memory/unit.c".to_string(),
                hash: String::new(),
                includes: vec!["src/memory/unit.h".to_string()],
            },
            FileRecord {
                path: "src/memory/unit.h".to_string(),
                hash: String::new(),
                includes: Vec::new(),
            },
        ],
        refs: ["strlen", "malloc", "memcpy", "free"]
            .into_iter()
            .map(call)
            .collect(),
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-memory\"\nstatus = \"pending\"\nfiles = [\"src/memory/unit.c\"]\n\
         symbols = [\"unit_greet\", \"unit_take\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-memory/driver.c\"\nrust_crate = \"memory_rs\"\n\
         replaces = [\"src/memory/unit.c\"]\n",
    )
    .expect("unit parses");
    // The unit the judge sees has the memory grant, from the same facts.
    assert_eq!(
        harness_core::grants::memory_calls(&facts, &unit),
        ["malloc", "free"]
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

#[test]
fn a_memory_piece_written_with_the_module_is_judged_green() {
    let tmp = TempDir::new("memory-piece-green");
    let (target, unit) = memory_target(tmp.path());
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    // The module adds nothing to what the crate exports, and C's
    // allocator is no capability the judge withholds.
    for name in ["symbol-set", "capabilities"] {
        let c = verdict
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no {name} check:\n{}", describe(&verdict)));
        assert!(c.passed, "{}", describe(&verdict));
    }
    let out = std::fs::read_to_string(tmp.path().join("migration/build/u-memory/drv_rs.out"))
        .expect("the Rust side's output is kept");
    assert_eq!(
        out,
        "greet hello world\ngreet hello \ngreet hello cmem\ntake 120\ntake -1\n"
    );
}
