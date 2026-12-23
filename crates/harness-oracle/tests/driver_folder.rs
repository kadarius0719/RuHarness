//! A unit's test program runs in its own empty folder (2026-11-29), end to
//! end through `validate_driver`: the test program of a unit whose C opens
//! files may make, read and remove files there, and what each run leaves is
//! compared too, times aside.
//!
//! - A test program that makes an input file, calls the unit, and reads its
//!   output file back validates green; the record says it looked at files.
//! - A mutant that changes only the bytes the unit writes (the test program
//!   prints their count, never the bytes) is killed by what it left.
//! - A test program that leaves another file on each run fails determinism.
//! - Each run starts empty: a test program that prints whether a file of an
//!   earlier run is there prints the same on every run.
//! - The same test program, for a unit whose C opens no file, is refused by
//!   the shape check in today's words.

mod common;

use common::{write, TempDir};
use harness_core::driver::DriverValidation;
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::{Facts, TargetContext, Unit};
use harness_oracle::validate_driver;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Writes a buffer to a named file (each byte shifted by one), and reads a
/// file's length back.
const UNIT_C: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int unit_save(const char *path, const char *text, int len) {\n\
  FILE *f = fopen(path, \"wb\");\n\
  if (!f) return -1;\n\
  int i;\n\
  for (i = 0; i < len; i++)\n\
    fputc(text[i] + 1, f);\n\
  fclose(f);\n\
  return i;\n\
}\n\
long unit_size(const char *path) {\n\
  FILE *f = fopen(path, \"rb\");\n\
  if (!f) return -1;\n\
  long n = 0;\n\
  while (fgetc(f) != EOF) n++;\n\
  fclose(f);\n\
  return n;\n\
}\n";

/// The 1-based line of `fputc(text[i] + 1, f)` in [`UNIT_C`]: a mutant there
/// changes the bytes written, never their count.
const CONTENT_LINE: u32 = 8;

const UNIT_H: &str =
    "int unit_save(const char *path, const char *text, int len);\nlong unit_size(const char *path);\n";

/// Makes an input file, calls the unit, reads each output file back and
/// prints how many bytes it read (never the bytes); first, whether an
/// earlier run's mark is in its folder.
const FILE_DRIVER: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  FILE *m = fopen(\"mark\", \"rb\");\n\
  printf(\"mark %s\\n\", m ? \"seen\" : \"fresh\");\n\
  if (m) fclose(m);\n\
  m = fopen(\"mark\", \"wb\");\n\
  if (m) { fputs(\"here\\n\", m); fclose(m); }\n\
  FILE *in = fopen(\"input.txt\", \"wb\");\n\
  if (!in) { printf(\"no input\\n\"); return 1; }\n\
  for (int i = 0; i < 37; i++) fputc('a' + i % 26, in);\n\
  fclose(in);\n\
  printf(\"input size %ld\\n\", unit_size(\"input.txt\"));\n\
  printf(\"missing size %ld\\n\", unit_size(\"missing.txt\"));\n\
  static const char text[] = \"hello, files\";\n\
  for (int len = 0; len <= 12; len += 4) {\n\
    char name[32];\n\
    snprintf(name, sizeof name, \"out-%d.bin\", len);\n\
    int wrote = unit_save(name, text, len);\n\
    long size = unit_size(name);\n\
    FILE *back = fopen(name, \"rb\");\n\
    char buf[64];\n\
    size_t got = back ? fread(buf, 1, sizeof buf, back) : 0;\n\
    if (back) fclose(back);\n\
    printf(\"save %d: wrote %d size %ld read %zu\\n\", len, wrote, size, got);\n\
  }\n\
  printf(\"removed %d\\n\", remove(\"input.txt\"));\n\
  printf(\"into no name %d\\n\", unit_save(\"\", text, 3));\n\
  return 0;\n\
}\n";

/// A target with one unit; `file_unit` gives its facts the C's file calls
/// (the file grant), else none.
fn target(root: &Path, file_unit: bool) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"files\"\nsource_dir = \"src/files\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"nm\"]\n",
    );
    write(&root.join("src/files/unit.h"), UNIT_H);
    write(&root.join("src/files/unit.c"), UNIT_C);
    let call = |from: &str, to: &str| RefRecord {
        from: from.into(),
        file: "src/files/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
    };
    let refs = if file_unit {
        vec![
            call("unit_save", "fopen"),
            call("unit_save", "fputc"),
            call("unit_save", "fclose"),
            call("unit_size", "fopen"),
            call("unit_size", "fgetc"),
            call("unit_size", "fclose"),
        ]
    } else {
        Vec::new()
    };
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            FileRecord {
                path: "src/files/unit.c".to_string(),
                hash: String::new(),
                includes: vec!["src/files/unit.h".to_string()],
            },
            FileRecord {
                path: "src/files/unit.h".to_string(),
                hash: String::new(),
                includes: Vec::new(),
            },
        ],
        refs,
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-files\"\nstatus = \"pending\"\nfiles = [\"src/files/unit.c\"]\n\
         symbols = [\"unit_save\", \"unit_size\"]\n",
    )
    .expect("unit parses");
    assert_eq!(harness_core::grants::file_grant(&facts, &unit), file_unit);
    harness_core::adopt::testing::adopt(root);
    (TargetContext::load(root).expect("target loads"), unit)
}

fn validate(tag: &str, file_unit: bool, driver: &str) -> (TempDir, DriverValidation) {
    let tmp = TempDir::new(tag);
    let (target, unit) = target(tmp.path(), file_unit);
    let path: PathBuf = tmp
        .path()
        .join("migration/units/u-files/driver-attempts/d-000000000000/candidate/driver.c");
    write(&path, driver);
    let v = validate_driver(&target, &unit, &path).expect("validation runs");
    (tmp, v)
}

fn describe(v: &DriverValidation) -> String {
    v.checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

fn check<'v>(v: &'v DriverValidation, name: &str) -> &'v harness_core::verdict::Check {
    v.checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no {name} check:\n{}", describe(v)))
}

/// What the test program prints with `unit_c` as the unit, run (unconfined)
/// in a fresh folder of its own.
fn printed_with(dir: &Path, unit_c: &str) -> String {
    std::fs::create_dir_all(dir).expect("dir");
    write(&dir.join("unit.h"), UNIT_H);
    write(&dir.join("unit.c"), unit_c);
    write(&dir.join("driver.c"), FILE_DRIVER);
    let bin = dir.join("drv");
    let status = Command::new("cc")
        .arg("-o")
        .arg(&bin)
        .arg(dir.join("driver.c"))
        .arg(dir.join("unit.c"))
        .status()
        .expect("cc runs");
    assert!(status.success());
    let run = dir.join("run");
    std::fs::create_dir(&run).expect("run folder");
    let out = Command::new(&bin).current_dir(&run).output().expect("runs");
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn a_file_units_test_program_works_with_files_and_is_checked_on_them() {
    let (tmp, v) = validate("drvdir-green", true, FILE_DRIVER);
    eprintln!("{}\n{:?}", describe(&v), v.mutation);
    assert!(v.green, "{}", describe(&v));
    // The record says the files were looked at.
    assert_eq!(
        (v.inputs.toolchain.iter().map(String::as_str)).find(|t| t.starts_with("observable: ")),
        Some("observable: stdout+stderr+files"),
        "{:?}",
        v.inputs.toolchain
    );
    assert!(v.looked_at_files());
    // Each run started empty: run 2 and 3 printed "mark fresh" as run 1 did
    // (determinism compares them), and nothing was written in the project.
    assert!(check(&v, "determinism").passed);
    assert!(!tmp.path().join("mark").exists());
    assert!(!tmp.path().join("input.txt").exists());

    // Every site was sampled, and none at the line whose mutants change only
    // the bytes written survived: they print what the original prints
    // (checked here by hand), so only what they left kills them.
    let stats = v.mutation.as_ref().expect("mutation stats");
    assert_eq!(stats.sampled, stats.sites, "{stats:?}");
    assert!(
        !stats.survivors.iter().any(|s| s.line == CONTENT_LINE),
        "{stats:?}"
    );
    let mutated = UNIT_C.replace("text[i] + 1", "text[i] - 1");
    assert_ne!(mutated, UNIT_C);
    assert_eq!(
        printed_with(&tmp.path().join("by-hand/original"), UNIT_C),
        printed_with(&tmp.path().join("by-hand/mutant"), &mutated),
        "the mutant changes only what is written"
    );
    let original = printed_with(&tmp.path().join("by-hand/again"), UNIT_C);
    assert!(
        original.starts_with("mark fresh\ninput size 37\nmissing size -1\n"),
        "{original}"
    );
    assert!(
        original.contains("save 12: wrote 12 size 12 read 12\n"),
        "{original}"
    );
    assert!(
        original.contains("removed 0\ninto no name -1\n"),
        "{original}"
    );
}

/// Slow runs that leave other files too: that difference is what is said.
#[test]
fn slow_runs_that_leave_other_files_say_which() {
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  static volatile unsigned long long spin;\n\
                  int main(void) {\n\
                    int local = 0;\n\
                    FILE *f = fopen(\"where.txt\", \"wb\");\n\
                    if (f) { fprintf(f, \"%lu\\n\", (unsigned long)&local); fclose(f); }\n\
                    for (unsigned long long i = 0; i < 16000000000ULL; i++) spin += i;\n\
                    printf(\"%d %d\\n\", unit_size(\"where.txt\") > 0, unit_save(\"o\", \"ab\", 2));\n\
                    return local;\n\
                  }\n";
    let (_tmp, v) = validate("drvdir-slow-nondet", true, driver);
    let det = check(&v, "determinism");
    assert!(
        !det.passed && det.detail.contains(" left other files than run 1: "),
        "{}",
        describe(&v)
    );
}

#[test]
fn a_test_program_that_leaves_other_files_on_each_run_fails_determinism() {
    // The same lines printed on every run; an address written to a file.
    let driver = "#include <stdio.h>\n#include \"unit.h\"\n\
                  int main(void) {\n\
                    int local = 0;\n\
                    FILE *f = fopen(\"where.txt\", \"wb\");\n\
                    if (f) { fprintf(f, \"%lu\\n\", (unsigned long)&local); fclose(f); }\n\
                    printf(\"%d %d\\n\", unit_size(\"where.txt\") > 0, unit_save(\"o\", \"ab\", 2));\n\
                    return local;\n\
                  }\n";
    let (_tmp, v) = validate("drvdir-nondet", true, driver);
    assert!(!v.green);
    let det = check(&v, "determinism");
    assert!(!det.passed, "{}", describe(&v));
    assert!(
        det.detail
            .starts_with("run 2 left other files than run 1: file 2 of 2 differs: contents")
            || det
                .detail
                .starts_with("run 3 left other files than run 1: file 2 of 2 differs: contents"),
        "{}",
        det.detail
    );
    assert!(
        det.detail.ends_with(
            "— what the test program leaves depends on the time, addresses or other run state"
        ),
        "{}",
        det.detail
    );
    assert!(!det.detail.contains("where.txt"), "no name: {}", det.detail);
    assert!(v.mutation.is_none());
}

#[test]
fn the_same_test_program_for_a_unit_without_files_is_refused_by_its_shape() {
    let (_tmp, v) = validate("drvdir-nofile", false, FILE_DRIVER);
    assert!(!v.green);
    let shape = check(&v, "driver-shape");
    assert!(!shape.passed, "{}", describe(&v));
    assert_eq!(
        shape.detail,
        "the driver references functions outside the unit and the driver libc allowlist: \
         fclose, fopen, fread, remove"
    );
    // Its record is today's.
    assert_eq!(
        (v.inputs.toolchain.iter().map(String::as_str)).find(|t| t.starts_with("observable: ")),
        Some("observable: stdout+stderr")
    );
    assert!(!v.looked_at_files());
}
