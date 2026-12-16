//! A test program written the way the `[DRIVER MEMORY]` section of the
//! test-program request asks (harness-llm's `driver_gen.rs`) passes the
//! harness's own validation of it, `driver-shape` and every check after it:
//! the section's advice is allowed by the judge's rules.
//!
//! The piece lets its caller install the allocator it uses
//! (`u_set_hooks`), hands out strings the caller releases with C's
//! `free()` or with the piece's own `u_release`, and releases a block the
//! caller hands in (`u_take`). The test program installs two static
//! counting functions of its own (passing its own functions is allowed;
//! only the piece's are never passed), prints both counts, puts C's
//! allocator back, frees a returned string with plain `free()`, hands in a
//! block of its own `malloc`, and goes on using the piece after releasing.

mod common;

use common::{write, TempDir};
use harness_core::driver::DriverValidation;
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::grants::DriverGrant;
use harness_core::{Facts, TargetContext, Unit};
use harness_oracle::validate_driver;
use std::path::Path;

const UNIT_H: &str = "#include <stddef.h>\n\
/* Installs the functions the unit takes and gives back memory with;\n\
   NULL for either puts back C's own malloc and free. */\n\
void u_set_hooks(void *(*take)(size_t), void (*give)(void *));\n\
/* A copy of s. Under C's own allocator the caller releases it with free()\n\
   or with u_release; under installed functions, with u_release only. */\n\
char *u_dup(const char *s);\n\
void u_release(char *p);\n\
/* Takes over a block from malloc (or from u_dup) and releases it; returns\n\
   its first byte, or -1 for NULL. */\n\
int u_take(char *block);\n";

const UNIT_C: &str = "#include <stdlib.h>\n#include <string.h>\n#include \"unit.h\"\n\
static void *(*u_take_fn)(size_t) = malloc;\n\
static void (*u_give_fn)(void *) = free;\n\
void u_set_hooks(void *(*take)(size_t), void (*give)(void *)) {\n\
  u_take_fn = take ? take : malloc;\n\
  u_give_fn = give ? give : free;\n\
}\n\
char *u_dup(const char *s) {\n\
  size_t n = strlen(s);\n\
  char *out = u_take_fn(n + 1);\n\
  if (!out) return NULL;\n\
  memcpy(out, s, n + 1);\n\
  return out;\n\
}\n\
void u_release(char *p) {\n\
  if (p) u_give_fn(p);\n\
}\n\
int u_take(char *block) {\n\
  if (!block) return -1;\n\
  int first = (unsigned char)block[0];\n\
  u_give_fn(block);\n\
  return first;\n\
}\n";

/// Follows `[DRIVER MEMORY]`: both ways of release on cases of their own,
/// blocks of its own malloc handed in, the caller's copy overwritten after
/// the call, the piece used again after releasing, the counting functions
/// installed with both counts printed, C's allocator put back. The counting
/// function also adds up the bytes asked for, and hands out blocks seven
/// bytes longer than asked, filled with fixed bytes and ended: a copy of the piece that asks for too
/// little, or copies the string without its end, then prints something
/// else without reading memory it does not own.
const DRIVER_C: &str = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\
#include \"unit.h\"\n\
static long taken;\n\
static long given;\n\
static long asked;\n\
static void *count_take(size_t n) {\n\
  char *p = malloc(n + 8);\n\
  if (p == NULL) return NULL;\n\
  taken++;\n\
  asked += (long)n;\n\
  memset(p, '#', n + 7);\n\
  p[n + 7] = 0;\n\
  return p;\n\
}\n\
static void count_give(void *p) {\n\
  if (p) given++;\n\
  free(p);\n\
}\n\
static void counts(const char *label) {\n\
  printf(\"%s taken=%ld given=%ld asked=%ld\\n\", label, taken, given, asked);\n\
}\n\
static const char *words[] = { \"\", \"a\", \"hello\", \"memory crosses\" };\n\
static void own_allocator_cases(int round) {\n\
  for (int i = 0; i < 4; i++) {\n\
    char mine[32];\n\
    strcpy(mine, words[i]);\n\
    char *d = u_dup(mine);\n\
    memset(mine, 'X', strlen(mine));\n\
    if (d == NULL) { printf(\"c %d %d null\\n\", round, i); continue; }\n\
    printf(\"c %d %d [%s] len=%d\\n\", round, i, d, (int)strlen(d));\n\
    if (i % 2) free(d); else u_release(d);\n\
  }\n\
  char *b = malloc(4);\n\
  if (b == NULL) return;\n\
  memcpy(b, \"xyz\", 4);\n\
  b[0] = (char)(round % 2 ? 0xE9 : 'a' + round);\n\
  printf(\"c %d take %d\\n\", round, u_take(b));\n\
  printf(\"c %d take null %d\\n\", round, u_take(NULL));\n\
  printf(\"c %d take dup %d\\n\", round, u_take(u_dup(words[round % 4])));\n\
}\n\
static void counted_cases(int round) {\n\
  for (int i = 0; i < 4; i++) {\n\
    char *d = u_dup(words[i]);\n\
    if (d == NULL) { printf(\"h %d %d null\\n\", round, i); continue; }\n\
    printf(\"h %d %d [%s]\\n\", round, i, d);\n\
    counts(\"h dup\");\n\
    u_release(d);\n\
    counts(\"h release\");\n\
  }\n\
  printf(\"h %d take %d\\n\", round, u_take(u_dup(words[3 - round % 4])));\n\
  counts(\"h take\");\n\
}\n\
int main(void) {\n\
  for (int round = 0; round < 3; round++) own_allocator_cases(round);\n\
  u_set_hooks(count_take, count_give);\n\
  for (int round = 0; round < 3; round++) counted_cases(round);\n\
  counts(\"h all released\");\n\
  u_set_hooks(NULL, NULL);\n\
  for (int round = 3; round < 5; round++) own_allocator_cases(round);\n\
  counts(\"after restore\");\n\
  return 0;\n\
}\n";

/// A tiny target whose one unit takes memory from an allocator its caller
/// can replace, with [`DRIVER_C`] as its test program.
fn memory_driver_target(root: &Path) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"memdrv\"\nsource_dir = \"src/memdrv\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(&root.join("src/memdrv/unit.h"), UNIT_H);
    write(&root.join("src/memdrv/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-memdrv/driver.c"), DRIVER_C);

    let call = |to: &str| RefRecord {
        from: "u_dup".into(),
        file: "src/memdrv/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
    };
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            FileRecord {
                path: "src/memdrv/unit.c".to_string(),
                hash: String::new(),
                includes: vec!["src/memdrv/unit.h".to_string()],
            },
            FileRecord {
                path: "src/memdrv/unit.h".to_string(),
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
        "id = \"u-memdrv\"\nstatus = \"pending\"\nfiles = [\"src/memdrv/unit.c\"]\n\
         symbols = [\"u_set_hooks\", \"u_dup\", \"u_release\", \"u_take\"]\n\n\
         [oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-memdrv/driver.c\"\nrust_crate = \"memdrv_rs\"\n\
         replaces = [\"src/memdrv/unit.c\"]\n",
    )
    .expect("unit parses");
    // The unit has the memory grant and no other: its request carries
    // `[DRIVER MEMORY]` alone.
    assert_eq!(
        harness_core::grants::memory_calls(&facts, &unit),
        ["malloc", "free"]
    );
    assert_eq!(
        harness_core::grants::driver_grant(&facts, &unit),
        DriverGrant::Plain
    );
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

fn describe_validation(v: &DriverValidation) -> String {
    v.checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_test_program_following_the_driver_memory_section_passes_validation() {
    let tmp = TempDir::new("memory-driver");
    let (target, unit) = memory_driver_target(tmp.path());
    let driver = tmp.path().join("migration/units/u-memdrv/driver.c");
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    assert!(v.green, "{}", describe_validation(&v));
    for name in [
        "driver-build",
        "driver-shape",
        "symbols-called",
        "sanitizers",
    ] {
        let check = v
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("a {name} check:\n{}", describe_validation(&v)));
        assert!(check.passed, "{}", describe_validation(&v));
    }
}
