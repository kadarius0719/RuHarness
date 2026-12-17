//! The C program kept between checks (`migration/build/.c-program/`): a
//! check that takes it stores the verdict a check that builds it stores,
//! byte for byte; a changed C file or header is built again, and the
//! verdict is then the one a check from nothing gives.

mod common;

use common::{two, write, TempDir};
use harness_core::facts::{FileRecord, RefRecord, SymbolRecord};
use harness_core::features::FeatureSnapshot;
use harness_core::timings::RunTimes;
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, Plan, TargetContext, Unit};
use harness_oracle::{sandbox_mode, CAbiDifferential};
use std::path::{Path, PathBuf};

const A_H: &str = "#define SCALE 1\nextern int a_counter;\nint a_next(int x);\nint twice(int x);\n";
const A_C: &str = "#include \"a.h\"\nint a_counter = 5;\n\
int a_next(int x) { return x + 5; }\n";
const UTIL_C: &str = "#include \"a.h\"\nint twice(int x) { return 2 * x; }\n";
/// `main.c`, the program's file with `main`: every byte of the sample
/// through `a_next` and `twice`; `counter` says whether it also prints
/// `a_counter`, which the piece's Rust does not have.
fn main_c(counter: bool) -> String {
    let print = if counter {
        "printf(\"%d %d\\n\", acc * SCALE, a_counter);"
    } else {
        "printf(\"%d\\n\", acc * SCALE);"
    };
    format!(
        "#include <stdio.h>\n#include \"a.h\"\n\
         int main(int argc, char** argv) {{\n\
           FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
           if (!f) return 2;\n\
           int acc = 0, c;\n\
           while ((c = fgetc(f)) != EOF) acc = (twice(a_next(acc)) ^ c) & 0xffff;\n\
           fclose(f);\n\
           {print}\n\
           return 0;\n\
         }}\n"
    )
}
const DRIVER: &str = "#include <stdio.h>\n#include \"a.h\"\n\
int main(void) {\n\
  for (int x = -5; x <= 5; x++) printf(\"%d %d\\n\", x, a_next(x));\n\
  return 0;\n\
}\n";
const A_RS: &str = "#[no_mangle]\n\
pub extern \"C\" fn a_next(x: i32) -> i32 {\n    x.wrapping_add(5)\n}\n";

fn file(path: &str, includes: &[&str]) -> FileRecord {
    FileRecord {
        path: path.into(),
        hash: String::new(),
        includes: includes.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn symbol(name: &str, path: &str, signature: &str) -> SymbolRecord {
    SymbolRecord {
        name: name.into(),
        kind: "function".into(),
        file: path.into(),
        visibility: "public".into(),
        signature: signature.into(),
        span: (1, 3),
    }
}

fn call(from: &str, path: &str, to: &str) -> RefRecord {
    RefRecord {
        from: from.into(),
        file: path.into(),
        to: to.into(),
        refkind: "call".into(),
        resolved: true,
    }
}

/// Three C files (`a.c`, `main.c`, `util.c`) behind `a.h`, the
/// whole-program check on; the piece moves `a.c`'s function.
fn lay_out(root: &Path, counter: bool) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"trio\"\nsource_dir = \"src/trio\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
         [oracle.whole_program]\nargs = [\"-c\"]\n",
    );
    write(&root.join("src/trio/a.h"), A_H);
    write(&root.join("src/trio/a.c"), A_C);
    write(&root.join("src/trio/util.c"), UTIL_C);
    write(&root.join("src/trio/main.c"), &main_c(counter));
    write(&root.join("migration/units/u-a/driver.c"), DRIVER);
    write(
        &root.join("migration/plan.toml"),
        "schema_version = 1\ntarget = \"trio\"\n\n\
         [[unit]]\nid = \"u-a\"\nstatus = \"pending\"\nfiles = [\"src/trio/a.c\"]\n\
         symbols = [\"a_next\"]\ninterface = [\"int a_next(int x)\"]\ndepends_on = []\n\n\
         [unit.oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-a/driver.c\"\nrust_crate = \"a_rs\"\n\
         replaces = [\"src/trio/a.c\"]\n",
    );
    two::write_crate(root, "u-a", "a_rs", A_RS);
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            file("src/trio/a.c", &["src/trio/a.h"]),
            file("src/trio/a.h", &[]),
            file("src/trio/main.c", &["src/trio/a.h"]),
            file("src/trio/util.c", &["src/trio/a.h"]),
        ],
        symbols: vec![
            symbol("a_next", "src/trio/a.c", "int a_next(int x)"),
            symbol("twice", "src/trio/util.c", "int twice(int x)"),
            symbol("main", "src/trio/main.c", "int main(int argc, char** argv)"),
        ],
        refs: vec![
            call("main", "src/trio/main.c", "a_next"),
            call("main", "src/trio/main.c", "twice"),
        ],
    };
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    harness_core::adopt::testing::adopt(root);
    let target = TargetContext::load(root).expect("target loads");
    let plan = Plan::load(&root.join("migration/plan.toml")).expect("plan loads");
    let unit = plan.unit("u-a").expect("unit").clone();
    (target, unit)
}

/// One check: the verdict as it is stored, and the whole-program check's
/// stretches.
fn check(root: &Path, target: &TargetContext, unit: &Unit, name: &str) -> (Vec<u8>, Vec<String>) {
    let (verdict, times): (_, RunTimes) = CAbiDifferential
        .verify_timed(target, unit, &FeatureSnapshot::load(target))
        .expect("the judge runs");
    let path = root.join(format!("verdict-{name}.json"));
    verdict.store(&path).expect("stored");
    let bytes = std::fs::read(&path).expect("read back");
    std::fs::remove_file(&path).expect("removed");
    let parts = times
        .checks
        .iter()
        .find(|c| c.name == "whole-program")
        .map(|c| c.parts.iter().map(|p| p.name.clone()).collect())
        .unwrap_or_default();
    (bytes, parts)
}

/// The kept folders.
fn folders(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(root.join("migration/build/.c-program"))
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
    found.sort();
    found
}

fn keeps() -> bool {
    sandbox_mode() == "sandbox-exec"
}

const BUILT: &str = "build the C program";
const KEPT: &str = "use the kept C program";

#[test]
fn a_kept_c_program_gives_the_verdict_a_build_gives() {
    let tmp = TempDir::new("kept-same");
    let root = tmp.path();
    let (target, unit) = lay_out(root, false);
    let (cold, cold_parts) = check(root, &target, &unit, "cold");
    let text = String::from_utf8_lossy(&cold);
    assert!(text.contains("\"green\": true"), "{text}");
    assert!(cold_parts.iter().any(|p| p == BUILT), "{cold_parts:?}");
    let (warm, warm_parts) = check(root, &target, &unit, "warm");
    assert_eq!(
        String::from_utf8_lossy(&warm),
        String::from_utf8_lossy(&cold),
        "the stored verdict, byte for byte"
    );
    if keeps() {
        assert_eq!(folders(root).len(), 1);
        assert!(warm_parts.iter().any(|p| p == KEPT), "{warm_parts:?}");
        assert!(!warm_parts.iter().any(|p| p == BUILT), "{warm_parts:?}");
    } else {
        assert!(folders(root).is_empty());
        assert!(warm_parts.iter().any(|p| p == BUILT), "{warm_parts:?}");
    }
}

/// The program with the Rust in it does not link: its detail names the
/// file whose object uses what is missing — the same from kept objects,
/// which the all-C build numbered otherwise.
#[test]
fn a_mixed_link_that_fails_says_the_same_from_kept_objects() {
    let tmp = TempDir::new("kept-link");
    let root = tmp.path();
    let (target, unit) = lay_out(root, true);
    let (cold, _) = check(root, &target, &unit, "cold");
    let text = String::from_utf8_lossy(&cold).into_owned();
    assert!(
        text.contains(
            "the program does not link with this piece in Rust: `a_counter` is missing — \
             main.c uses it"
        ),
        "{text}"
    );
    let (warm, warm_parts) = check(root, &target, &unit, "warm");
    assert_eq!(String::from_utf8_lossy(&warm), text);
    if keeps() {
        assert!(warm_parts.iter().any(|p| p == KEPT), "{warm_parts:?}");
    }
}

/// A C file changed, then a header: each time the folder is built again
/// under a new name, the old one gone, and the verdict is the one a check
/// with no kept folder at all gives.
#[test]
fn a_changed_c_file_or_header_gives_the_verdict_of_a_cold_check() {
    let tmp = TempDir::new("kept-change");
    let root = tmp.path();
    let (target, unit) = lay_out(root, false);
    let (first, _) = check(root, &target, &unit, "first");
    let before = folders(root);
    let changes: [(&str, String); 2] = [
        (
            "src/trio/main.c",
            main_c(false).replace("printf(\"%d\\n\"", "printf(\"sum %d\\n\""),
        ),
        ("src/trio/a.h", A_H.replace("SCALE 1", "SCALE 1000")),
    ];
    let mut last = first;
    let mut was = before;
    for (rel, text) in changes {
        write(&root.join(rel), &text);
        let (rebuilt, parts) = check(root, &target, &unit, "rebuilt");
        assert!(parts.iter().any(|p| p == BUILT), "{rel}: {parts:?}");
        assert_ne!(
            String::from_utf8_lossy(&rebuilt),
            String::from_utf8_lossy(&last),
            "{rel}: the change shows in the verdict"
        );
        let now = folders(root);
        if keeps() {
            assert_eq!(now.len(), 1, "{rel}: {now:?}");
            assert_ne!(now, was, "{rel}: a new folder, the old one gone");
        }
        std::fs::remove_dir_all(root.join("migration/build/.c-program")).ok();
        let (cold, _) = check(root, &target, &unit, "cold");
        assert_eq!(
            String::from_utf8_lossy(&rebuilt),
            String::from_utf8_lossy(&cold),
            "{rel}: the verdict a check from nothing gives"
        );
        last = rebuilt;
        was = folders(root);
    }
}
