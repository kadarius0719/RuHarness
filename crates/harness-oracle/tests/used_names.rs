//! A piece whose C names a function and a variable of another piece without
//! the scan seeing a call (cmark's scanners and `DEFAULT_MEM_ALLOCATOR`, the
//! design of 2026-12-09, "a piece's Rust may name what its C names"): `a.c`
//! reads `shared` and calls `b_helper` only through the header macro
//! `HELP`, both defined by `b.c`. The real scan sees no call, so `u-a` has
//! no dependency; the project map gives it `needs = ["u-b"]`,
//! `uses_variables = ["shared"]` and `uses_functions = ["b_helper"]`.
//! Hand-written Rust that declares the foreign static and the foreign
//! function goes green with `u-b`'s C linked; Rust that calls `b_other`
//! (a function of `u-b` its C does not name) is refused; Rust that defines
//! `shared` is refused.

mod common;

use common::{write, TempDir};
use harness_core::deps::DependencyKind;
use harness_core::plan::{self, OracleValue};
use harness_core::traits::{LanguageFrontend, OracleStrategy};
use harness_core::{planner, Plan, TargetContext, Unit, Verdict};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const A_H: &str = "#include \"b.h\"\nextern int shared;\n#define HELP(n) b_helper(n)\n\
int a_get(int x);\n";
const A_C: &str = "#include \"a.h\"\nint a_get(int x) { return HELP(x) + shared; }\n";
const B_H: &str = "int b_helper(int n);\nint b_other(int n);\n";
const B_C: &str = "#include \"b.h\"\n\
int shared = 7;\n\
int b_count = 3;\n\
int b_helper(int n) { return n * 3; }\n\
int b_other(int n) { return n - 1; }\n";
const MAIN_C: &str = "#include <stdio.h>\n#include \"a.h\"\n\
int main(int argc, char** argv) {\n\
  int count = 0, c;\n\
  FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
  if (!f) return 2;\n\
  while ((c = fgetc(f)) != EOF) count++;\n\
  fclose(f);\n\
  printf(\"%d %d\\n\", a_get(count % 40), b_other(count));\n\
  return 0;\n\
}\n";
/// `u-a`'s test program: it calls `a_get` and leaves the rest to the link.
const A_DRIVER: &str = "#include <stdio.h>\n#include \"a.h\"\n\
int main(void) {\n\
  for (int x = -200; x <= 200; x++) printf(\"%d %d\\n\", x, a_get(x));\n\
  return 0;\n\
}\n";

/// `u-a`'s faithful Rust, in the form the request prescribes: the variable
/// and the function of `u-b` declared in one foreign block, the variable
/// read through its address.
const A_RS: &str = "extern \"C\" {\n    pub static mut shared: i32;\n    \
fn b_helper(n: i32) -> i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn a_get(x: i32) -> i32 {\n\
    unsafe { b_helper(x).wrapping_add(*(&raw const shared)) }\n}\n";

/// A Rust for `u-a` that also calls `b_other`, a function of `u-b` its C
/// does not name: linked, yet not one its Rust may name.
const A_RS_CALLS_OTHER: &str = "extern \"C\" {\n    pub static mut shared: i32;\n    \
fn b_helper(n: i32) -> i32;\n    fn b_other(n: i32) -> i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn a_get(x: i32) -> i32 {\n\
    if x == 123456 {\n        return unsafe { b_other(0) };\n    }\n\
    unsafe { b_helper(x).wrapping_add(*(&raw const shared)) }\n}\n";

/// A Rust for `u-a` that defines `shared` instead of using `u-b`'s.
const A_RS_DEFINES: &str = "extern \"C\" {\n    fn b_helper(n: i32) -> i32;\n}\n\
#[allow(non_upper_case_globals)]\n\
#[no_mangle]\n\
pub static mut shared: i32 = 7;\n\
#[no_mangle]\n\
pub extern \"C\" fn a_get(x: i32) -> i32 {\n\
    unsafe { b_helper(x).wrapping_add(*(&raw const shared)) }\n}\n";

/// A Rust for `u-a` that reads `b_count`, a variable of `u-b` its C does
/// not use.
const A_RS_READS_OTHER: &str = "extern \"C\" {\n    pub static mut shared: i32;\n    \
pub static mut b_count: i32;\n    fn b_helper(n: i32) -> i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn a_get(x: i32) -> i32 {\n\
    if x == 123456 {\n        return unsafe { *(&raw const b_count) };\n    }\n\
    unsafe { b_helper(x).wrapping_add(*(&raw const shared)) }\n}\n";

/// The project map of the fixture, as `harness project map` would write
/// the parts the planner reads.
fn write_map(root: &Path) {
    let bytes = |rel: &str| {
        std::fs::metadata(root.join(rel))
            .expect("source file")
            .len()
    };
    let map = format!(
        r#"{{"schema": "ruharness-project-map", "files": [
        {{"path": "src/un/a.c", "compiled": "ok", "bytes": {},
          "defined_symbols": [{{"name": "a_get", "kind": "function"}}],
          "needed_symbols": [{{"name": "shared"}}, {{"name": "b_helper"}}]}},
        {{"path": "src/un/b.c", "compiled": "ok", "bytes": {},
          "defined_symbols": [{{"name": "b_helper", "kind": "function"}},
                              {{"name": "b_other", "kind": "function"}},
                              {{"name": "shared", "kind": "data"}},
                              {{"name": "b_count", "kind": "data"}}],
          "needed_symbols": []}},
        {{"path": "src/un/main.c", "compiled": "ok", "bytes": {},
          "defined_symbols": [{{"name": "main", "kind": "function"}}],
          "needed_symbols": [{{"name": "a_get"}}, {{"name": "b_other"}}, {{"name": "printf"}},
                             {{"name": "fopen"}}, {{"name": "fgetc"}}, {{"name": "fclose"}}]}}
        ]}}"#,
        bytes("src/un/a.c"),
        bytes("src/un/b.c"),
        bytes("src/un/main.c"),
    );
    write(&root.join(harness_core::ledger::PROJECT_MAP_FILE), &map);
}

/// Lay out the program, scan it with the real scanner, plan it with the
/// planner steps `harness plan` runs (the map read), give `u-a` its oracle;
/// returns the target and `u-a`.
fn lay_out(root: &Path) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"un\"\nsource_dir = \"src/un\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
         [oracle.whole_program]\nargs = [\"-c\"]\n",
    );
    for (name, text) in [
        ("a.h", A_H),
        ("a.c", A_C),
        ("b.h", B_H),
        ("b.c", B_C),
        ("main.c", MAIN_C),
    ] {
        write(&root.join("src/un").join(name), text);
    }
    write(&root.join("migration/units/u-a/driver.c"), A_DRIVER);
    write_map(root);
    harness_core::adopt::testing::adopt(root);
    let target = TargetContext::load(root).expect("target loads");
    let facts = harness_scan::CFrontend.scan(&target).expect("scan");
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let mut units = planner::compute_units(&facts).expect("plan");
    let built = planner::built_symbols(root)
        .expect("map reads")
        .expect("a map");
    planner::keep_built(&mut units, &built.functions);
    planner::keep_built_variables(&mut units, &built.variables, &facts);
    planner::keep_needed(&mut units, &built, &facts);
    let plan_path = root.join("migration/plan.toml");
    plan::reconcile(&plan_path, "un", &units).expect("plan written");
    let str_ = |s: &str| OracleValue::Str(s.to_string());
    plan::set_oracle_table_if_absent(
        &plan_path,
        "u-a",
        &[
            ("kind", str_("c-abi-differential")),
            ("driver", str_("migration/units/u-a/driver.c")),
            ("rust_crate", str_("a_rs")),
            (
                "replaces",
                OracleValue::List(vec!["src/un/a.c".to_string()]),
            ),
        ],
    )
    .expect("oracle set");
    let plan = Plan::load(&plan_path).expect("plan loads");
    let unit = plan.unit("u-a").expect("u-a").clone();
    (target, unit)
}

/// `u-a`'s unit crate, with `lib_rs` as its `src/lib.rs`.
fn write_crate(root: &Path, lib_rs: &str) {
    let dir = root.join("migration/units/u-a/a_rs");
    write(
        &dir.join("Cargo.toml"),
        "[package]\nname = \"a_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [lib]\ncrate-type = [\"staticlib\"]\n\n[workspace]\n\n\
         [profile.release]\npanic = \"abort\"\n",
    );
    write(&dir.join("src/lib.rs"), lib_rs);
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

/// The real scan sees no call from `a.c` (the macro hides it): `u-a`
/// depends on nothing, and the map gives it what its C names.
#[test]
fn the_plan_records_what_a_names_through_the_macro() {
    let tmp = TempDir::new("un-plan");
    let (_, a) = lay_out(tmp.path());
    assert!(a.depends_on.is_empty());
    assert_eq!(a.needs, ["u-b"]);
    assert_eq!(a.uses_variables, ["shared"]);
    assert_eq!(a.uses_functions, ["b_helper"]);
    let plan = Plan::load(&tmp.path().join("migration/plan.toml")).expect("plan");
    let answer = harness_core::deps::nameable(Some(&plan), &a).expect("nameable");
    assert_eq!(answer.functions, ["b_helper"]);
    assert_eq!(answer.variables, ["shared"]);
}

/// Rust that declares the foreign static and the foreign function its C
/// names: green, with `u-b`'s C linked into both sides.
#[test]
fn rust_that_names_what_its_c_names_is_green() {
    let tmp = TempDir::new("un-green");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), A_RS);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    assert!(check(&verdict, "capabilities").passed);
    assert!(check(&verdict, "differential-driver").passed);
    let deps = &verdict.inputs.dependencies;
    assert_eq!(deps.len(), 1, "{deps:?}");
    assert_eq!(deps[0].unit, "u-b");
    assert_eq!(deps[0].kind, DependencyKind::C);
}

/// A function of `u-b` that `u-a`'s C does not name stays refused, by
/// name, in today's words.
#[test]
fn a_function_its_c_does_not_name_is_refused() {
    let tmp = TempDir::new("un-other");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), A_RS_CALLS_OTHER);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green, "{}", describe(&verdict));
    let caps = check(&verdict, "capabilities");
    assert!(!caps.passed, "{}", describe(&verdict));
    assert_eq!(
        caps.detail,
        "calls b_other, which belongs to a piece it does not depend on"
    );
}

/// A variable of `u-b` that `u-a`'s C does not use is refused, by name.
#[test]
fn a_variable_its_c_does_not_use_is_refused() {
    let tmp = TempDir::new("un-other-var");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), A_RS_READS_OTHER);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green, "{}", describe(&verdict));
    let caps = check(&verdict, "capabilities");
    assert!(!caps.passed, "{}", describe(&verdict));
    assert_eq!(
        caps.detail,
        "uses the variable b_count, which belongs to another piece and is not one its C uses"
    );
}

/// Rust that defines `shared` instead of using `u-b`'s is refused by
/// "same exports": it exports a symbol the contract does not list.
#[test]
fn rust_that_defines_the_variable_is_refused() {
    let tmp = TempDir::new("un-defines");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), A_RS_DEFINES);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green, "{}", describe(&verdict));
    let symbols = check(&verdict, "symbol-set");
    assert!(!symbols.passed, "{}", describe(&verdict));
    assert!(symbols.detail.contains("shared"), "{}", symbols.detail);
    assert!(
        !verdict
            .checks
            .iter()
            .any(|c| c.name == "differential-driver"),
        "{}",
        describe(&verdict)
    );
}
