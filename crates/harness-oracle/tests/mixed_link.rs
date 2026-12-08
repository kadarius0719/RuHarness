//! The program with a piece in Rust does not link (cmark, 2026-12-08: a
//! piece's Rust lacked a variable other files use): when the all-C program
//! built, that is a fact about the Rust — one red `whole-program` check that
//! names what is missing and the files that use it, never an error. The
//! all-C program not building stays an error: the set-up is broken.

mod common;

use common::{two, write, TempDir};
use harness_core::facts::{FileRecord, RefRecord, SymbolRecord};
use harness_core::traits::OracleStrategy;
use harness_core::{Facts, Plan, TargetContext, Unit, Verdict};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const A_H: &str = "extern int a_counter;\nint a_next(int x);\n";
/// File A: a variable and a function; the piece moves only the function.
const A_C: &str = "#include \"a.h\"\nint a_counter = 5;\n\
int a_next(int x) { return x + 5; }\n";
/// File B, with `main`: uses both.
const MAIN_C: &str = "#include <stdio.h>\n#include \"a.h\"\n\
int main(int argc, char** argv) {\n\
  (void)argv;\n\
  a_counter += argc;\n\
  printf(\"%d %d\\n\", a_next(1), a_counter);\n\
  return 0;\n\
}\n";
const DRIVER: &str = "#include <stdio.h>\n#include \"a.h\"\n\
int main(void) {\n\
  for (int x = -5; x <= 5; x++) printf(\"%d %d\\n\", x, a_next(x));\n\
  return 0;\n\
}\n";
/// A's Rust without the variable.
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

fn call(from: &str, path: &str, to: &str, resolved: bool) -> RefRecord {
    RefRecord {
        from: from.into(),
        file: path.into(),
        to: to.into(),
        refkind: "call".into(),
        resolved,
    }
}

/// The two-file program under `root`, the whole-program check on, `main_c`
/// as its file B, the piece moving A's function with [`A_RS`].
fn lay_out(root: &Path, main_c: &str) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"pair\"\nsource_dir = \"src/pair\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
         [oracle.whole_program]\nargs = [\"-c\"]\n",
    );
    write(&root.join("src/pair/a.h"), A_H);
    write(&root.join("src/pair/a.c"), A_C);
    write(&root.join("src/pair/main.c"), main_c);
    write(&root.join("migration/units/u-a/driver.c"), DRIVER);
    write(
        &root.join("migration/plan.toml"),
        "schema_version = 1\ntarget = \"pair\"\n\n\
         [[unit]]\nid = \"u-a\"\nstatus = \"pending\"\nfiles = [\"src/pair/a.c\"]\n\
         symbols = [\"a_next\"]\ninterface = [\"int a_next(int x)\"]\ndepends_on = []\n\n\
         [unit.oracle]\nkind = \"c-abi-differential\"\n\
         driver = \"migration/units/u-a/driver.c\"\nrust_crate = \"a_rs\"\n\
         replaces = [\"src/pair/a.c\"]\n",
    );
    two::write_crate(root, "u-a", "a_rs", A_RS);
    let facts = Facts {
        frontend: "test-inline".to_string(),
        files: vec![
            file("src/pair/a.c", &["src/pair/a.h"]),
            file("src/pair/a.h", &[]),
            file("src/pair/main.c", &["src/pair/a.h"]),
        ],
        symbols: vec![
            symbol("a_next", "src/pair/a.c", "int a_next(int x)"),
            symbol("main", "src/pair/main.c", "int main(int argc, char** argv)"),
        ],
        refs: vec![
            call("main", "src/pair/main.c", "a_next", true),
            call("main", "src/pair/main.c", "printf", false),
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

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_mixed_program_that_does_not_link_is_one_red_whole_program_check() {
    let tmp = TempDir::new("mixed-link");
    let (target, unit) = lay_out(tmp.path(), MAIN_C);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("a mixed program that does not link is a verdict, not an error");
    assert!(!verdict.green, "{}", describe(&verdict));
    let whole: Vec<_> = verdict
        .checks
        .iter()
        .filter(|c| c.name.starts_with("whole-program"))
        .collect();
    assert_eq!(whole.len(), 1, "no samples run:\n{}", describe(&verdict));
    assert_eq!(whole[0].name, "whole-program");
    assert!(!whole[0].passed);
    assert_eq!(
        whole[0].detail,
        "the program does not link with this piece in Rust: `a_counter` is missing — main.c \
         uses it"
    );
    // The only red check: the piece's own checks passed, and the judgement
    // went on past it.
    let red: Vec<&str> = verdict
        .checks
        .iter()
        .filter(|c| !c.passed)
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(red, ["whole-program"], "{}", describe(&verdict));
    assert_eq!(
        verdict.checks.last().map(|c| c.name.as_str()),
        Some("sanitizers"),
        "{}",
        describe(&verdict)
    );
}

#[test]
fn an_all_c_program_that_does_not_link_is_still_an_error() {
    let tmp = TempDir::new("mixed-link-c");
    let broken = MAIN_C
        .replace("int main(", "void nowhere_at_all(void);\nint main(")
        .replace("return 0;", "nowhere_at_all();\nreturn 0;");
    assert!(broken.contains("nowhere_at_all();"), "{broken}");
    let (target, unit) = lay_out(tmp.path(), &broken);
    let result = CAbiDifferential.verify(&target, &unit);
    let err = match result {
        Ok(verdict) => panic!("a verdict, not an error:\n{}", describe(&verdict)),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("nowhere_at_all"), "{err}");
}
