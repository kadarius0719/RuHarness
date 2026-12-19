//! A piece that reads and writes files (DECISIONS 2026-11-28), judged end to
//! end through the public API: a tiny C unit that opens a file, and Rust
//! candidates laid out as the migrate stage writes them for a unit with the
//! file grant — the harness-owned `src/lib.rs` that declares `mod sys;` and
//! the harness-owned `src/sys.rs`, both the very texts of harness-llm.
//!
//! - A candidate that uses `std::fs` and `crate::sys` is judged normally: the
//!   module compiles under the candidate's lints, adds nothing to the
//!   exported symbol set, and its output through C's own stdout keeps its
//!   place between the driver's lines.
//! - One that uses `std::net` is refused by `capabilities`: the grant is the
//!   C's classes, not more.
//! - One that reads the processor clock through the module when its C does
//!   not is refused too: `clock` stays the `time` class, granted only when
//!   the C calls it (and the module's unused functions import nothing).

mod common;

use common::{write, TempDir};
use harness_core::facts::{FileRecord, RefRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, TargetContext, Unit, Verdict};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const UNIT_C: &str = "#include <stdio.h>\n#include <string.h>\n#include <errno.h>\n\
#include \"unit.h\"\n\
int unit_probe(const char* path) {\n\
  FILE* f = fopen(path, \"rb\");\n\
  if (!f) { printf(\"cannot open %s: %s\\n\", path, strerror(errno)); return -1; }\n\
  int n = 0;\n\
  while (fgetc(f) != EOF) n++;\n\
  fclose(f);\n\
  return n;\n\
}\n";

const DRIVER_C: &str = "#include <stdio.h>\n#include \"unit.h\"\n\
int main(void) {\n\
  printf(\"before\\n\");\n\
  int r = unit_probe(\"no-such-file-for-the-probe\");\n\
  printf(\"after %d\\n\", r);\n\
  r = unit_probe(\"\");\n\
  printf(\"empty %d\\n\", r);\n\
  return 0;\n\
}\n";

const FFI_RS: &str = "#[no_mangle]\n\
pub unsafe extern \"C\" fn unit_probe(path: *const std::ffi::c_char) -> i32 {\n    \
crate::logic::probe(std::ffi::CStr::from_ptr(path).to_bytes())\n}\n";

/// The faithful Rust: the file through `std::fs`, the error's words through
/// `sys::error_text`, the line through C's own stdout.
const LOGIC_RS: &str = "use crate::sys;\nuse std::io::Read;\n\n\
pub fn probe(path: &[u8]) -> i32 {\n    \
let name = String::from_utf8_lossy(path).into_owned();\n    \
match std::fs::File::open(&name) {\n        \
Ok(mut f) => {\n            \
let mut bytes = Vec::new();\n            \
match f.read_to_end(&mut bytes) {\n                \
Ok(n) => n as i32,\n                \
Err(_) => -1,\n            \
}\n        \
}\n        \
Err(e) => {\n            \
let words = sys::error_text(e.raw_os_error().unwrap_or(0));\n            \
sys::stdout_write(format!(\"cannot open {name}: {words}\\n\").as_bytes());\n            \
-1\n        \
}\n    \
}\n}\n";

/// A tiny target whose one unit opens a file, with the candidate crate laid
/// out as migrate writes it for a granted unit, `logic.rs` as given.
fn file_target(root: &Path, logic: &str) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"files\"\nsource_dir = \"src/files\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    );
    write(
        &root.join("src/files/unit.h"),
        "int unit_probe(const char* path);\n",
    );
    write(&root.join("src/files/unit.c"), UNIT_C);
    write(&root.join("migration/units/u-files/driver.c"), DRIVER_C);
    let crate_dir = root.join("migration/units/u-files/files_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("files_rs"),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(true, false, false),
    );
    write(&crate_dir.join(harness_llm::SYS_PATH), harness_llm::SYS_RS);
    write(&crate_dir.join("src/logic.rs"), logic);
    write(&crate_dir.join("src/ffi.rs"), FFI_RS);

    let call = |to: &str| RefRecord {
        from: "unit_probe".into(),
        file: "src/files/unit.c".into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: false,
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
        refs: ["fopen", "printf", "strerror", "fgetc", "fclose"]
            .into_iter()
            .map(call)
            .collect(),
        ..Facts::default()
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let unit: Unit = toml::from_str(
        "id = \"u-files\"\nstatus = \"pending\"\nfiles = [\"src/files/unit.c\"]\n\
         symbols = [\"unit_probe\"]\n\n[oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-files/driver.c\"\nrust_crate = \"files_rs\"\n\
         replaces = [\"src/files/unit.c\"]\n",
    )
    .expect("unit parses");
    // The unit the judge sees has the file grant, from the same list.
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

fn check<'v>(verdict: &'v Verdict, name: &str) -> &'v harness_core::verdict::Check {
    verdict
        .checks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no {name} check:\n{}", describe(verdict)))
}

#[test]
fn a_file_piece_using_std_fs_and_the_module_is_judged_normally() {
    let tmp = TempDir::new("file-piece-green");
    let (target, unit) = file_target(tmp.path(), LOGIC_RS);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    // The module adds nothing to what the crate exports.
    assert!(
        check(&verdict, "symbol-set").passed,
        "{}",
        describe(&verdict)
    );
    // The grant is its C's: files (and `os`), not the clock.
    let caps = check(&verdict, "capabilities");
    assert!(caps.detail.contains("(allowed: fs, os)"), "{}", caps.detail);
    // The line written through C's own stdout sits between the driver's.
    let out = std::fs::read_to_string(tmp.path().join("migration/build/u-files/drv_rs.out"))
        .expect("the Rust side's output is kept");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.first(), Some(&"before"), "{out}");
    assert!(
        lines
            .get(1)
            .is_some_and(|l| l.starts_with("cannot open no-such-file-for-the-probe: ")),
        "{out}"
    );
    assert_eq!(lines.get(2), Some(&"after -1"), "{out}");
}

#[test]
fn a_file_piece_that_reaches_the_network_is_refused_by_capabilities() {
    let tmp = TempDir::new("file-piece-net");
    let logic = LOGIC_RS.replace(
        "    let name = String::from_utf8_lossy(path).into_owned();\n",
        "    let name = String::from_utf8_lossy(path).into_owned();\n    \
         if name == \"never-this-name\" {\n        \
         let _ = std::net::TcpStream::connect(\"127.0.0.1:9\");\n    }\n",
    );
    assert_ne!(logic, LOGIC_RS);
    let (target, unit) = file_target(tmp.path(), &logic);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green, "{}", describe(&verdict));
    let caps = check(&verdict, "capabilities");
    assert!(!caps.passed, "{}", describe(&verdict));
    assert!(caps.detail.contains("(net)"), "{}", caps.detail);
    // Gating: never linked.
    assert!(!tmp.path().join("migration/build/u-files/drv_rs").exists());
}

#[test]
fn the_modules_clock_is_granted_only_when_the_c_reads_the_clock() {
    let tmp = TempDir::new("file-piece-clock");
    let logic = LOGIC_RS.replace(
        "Ok(n) => n as i32,",
        "Ok(n) => (n as u64).wrapping_add(sys::cpu_clock() & 0) as i32,",
    );
    assert_ne!(logic, LOGIC_RS);
    let (target, unit) = file_target(tmp.path(), &logic);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    let caps = check(&verdict, "capabilities");
    assert!(!caps.passed, "{}", describe(&verdict));
    assert!(caps.detail.contains("clock (time)"), "{}", caps.detail);
}

/// What a crate accepted before `stdout_seek` existed holds: the harness's
/// module as it was then, without that function and the two C names it
/// calls.
fn older_sys_rs() -> String {
    let cut = |text: &str, from: &str, to: &str| {
        let start = text.find(from).expect("start marker");
        let end = start + text[start..].find(to).expect("end marker");
        format!("{}{}", &text[..start], &text[end..])
    };
    let older = cut(
        &cut(
            harness_llm::SYS_RS,
            "    /// C's `fseeko`",
            "    /// C's `getchar`",
        ),
        "\n/// Move the place",
        "\n/// Read up to",
    );
    assert!(!older.contains("stdout_seek") && !older.contains("fseeko"));
    older
}

/// An accepted crate holding the older module is re-judged as it is: the
/// judge builds the crate's own `src/sys.rs` and never compares it with the
/// harness's current text.
#[test]
fn an_accepted_crate_holding_the_older_module_is_judged_as_it_is() {
    let tmp = TempDir::new("file-piece-older-sys");
    let (target, unit) = file_target(tmp.path(), LOGIC_RS);
    write(
        &tmp.path()
            .join("migration/units/u-files/files_rs")
            .join(harness_llm::SYS_PATH),
        &older_sys_rs(),
    );
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
}

/// The seek on C's own stdout, run for real under a C `main`: a crate laid
/// out as migrate writes it for a granted unit, whose one export writes
/// `A`, moves 4096 bytes on, writes `B` and returns the seek's error number
/// (0 when it moved), which the C prints to stderr.
fn sparse_program(root: &Path) -> std::path::PathBuf {
    let crate_dir = root.join("sparse_rs");
    write(
        &crate_dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("sparse_rs"),
    );
    write(
        &crate_dir.join("src/lib.rs"),
        &harness_llm::candidate_lib_rs(true, false, false),
    );
    write(&crate_dir.join(harness_llm::SYS_PATH), harness_llm::SYS_RS);
    write(
        &crate_dir.join("src/logic.rs"),
        "use crate::sys;\n\npub fn sparse() -> i32 {\n    \
         sys::stdout_write(b\"A\");\n    \
         let moved = sys::stdout_seek(4096);\n    \
         sys::stdout_write(b\"B\");\n    \
         sys::stdout_flush();\n    \
         match moved {\n        Ok(()) => 0,\n        Err(code) => code,\n    }\n}\n",
    );
    write(
        &crate_dir.join("src/ffi.rs"),
        "#[no_mangle]\npub extern \"C\" fn unit_sparse() -> i32 {\n    \
         crate::logic::sparse()\n}\n",
    );
    let built = std::process::Command::new("cargo")
        .args([
            "rustc",
            "--release",
            "--offline",
            "--quiet",
            "--manifest-path",
        ])
        .arg(crate_dir.join("Cargo.toml"))
        // The harness's manifest names a Rust library only: the static
        // library is asked for, as the judge asks for it.
        .args(["--crate-type", "staticlib"])
        .env_remove("RUSTFLAGS")
        .output()
        .expect("cargo runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let main_c = root.join("main.c");
    write(
        &main_c,
        "#include <stdio.h>\nint unit_sparse(void);\n\
         int main(void) {\n  int r = unit_sparse();\n  fflush(stdout);\n  \
         fprintf(stderr, \"seek %d\\n\", r);\n  return 0;\n}\n",
    );
    let program = root.join("sparse");
    let mut cc = std::process::Command::new("cc");
    cc.arg(&main_c)
        .arg(crate_dir.join("target/release/libsparse_rs.a"))
        .arg("-o")
        .arg(&program);
    if !cfg!(target_vendor = "apple") {
        // Rust's std in a static library, on glibc: never built here.
        cc.args(["-lpthread", "-ldl", "-lm"]);
    }
    let linked = cc.output().expect("cc runs");
    assert!(
        linked.status.success(),
        "{}",
        String::from_utf8_lossy(&linked.stderr)
    );
    program
}

#[test]
fn the_modules_seek_moves_within_a_regular_file_and_says_29_on_a_pipe() {
    let tmp = TempDir::new("file-piece-seek");
    let program = sparse_program(tmp.path());

    // Standard output is a regular file: the seek leaves a hole of zeros.
    let out_path = tmp.path().join("sparse.out");
    let out = std::fs::File::create(&out_path).expect("output file");
    let run = std::process::Command::new(&program)
        .stdout(out)
        .output()
        .expect("program runs");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stderr), "seek 0\n");
    let bytes = std::fs::read(&out_path).expect("output read");
    assert_eq!(bytes.len(), 4098);
    assert_eq!(bytes[0], b'A');
    assert!(bytes[1..4097].iter().all(|&b| b == 0));
    assert_eq!(bytes[4097], b'B');

    // Standard output is a pipe: C's error number for it, 29 (ESPIPE).
    let run = std::process::Command::new(&program)
        .output()
        .expect("program runs");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stderr), "seek 29\n");
    assert_eq!(run.stdout, b"AB");
}
