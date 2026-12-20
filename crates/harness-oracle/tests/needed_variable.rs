//! A piece that needs a variable another piece defines (cmark's `u-node`,
//! the plan run of 2026-12-09): `a.c` reads `shared`, which `b.c` defines,
//! and `b.c` calls `a.c` — a cycle through the variable only. The real scan
//! and the real planner steps, with a project map that says what each
//! object defines and needs, give `u-a` `needs = ["u-b"]` and
//! `uses_variables = ["shared"]` and merge nothing. The judge then links
//! `u-b`'s C into every build of `u-a`: its test program (which does not
//! define `shared`) validates, and a hand-written Rust for `u-a` reaches the
//! differential run with both sides linked. A function of `u-b`, linked only
//! because `u-a` needs it, is still no function `u-a`'s Rust may call.

mod common;

use common::{write, TempDir};
use harness_core::deps::DependencyKind;
use harness_core::plan::{self, OracleValue};
use harness_core::traits::{LanguageFrontend, OracleStrategy};
use harness_core::{planner, Plan, TargetContext, Unit, Verdict};
use harness_oracle::{validate_driver, CAbiDifferential};
use std::path::Path;

const A_H: &str = "extern int shared;\nint a_get(int x);\n";
const A_C: &str = "#include \"a.h\"\nint a_get(int x) { return x * 2 + shared; }\n";
const B_H: &str = "int b_use(int n);\n";
const B_C: &str = "#include \"a.h\"\n#include \"b.h\"\n\
int shared = 7;\n\
int b_use(int n) { return a_get(n) + 1; }\n";
const MAIN_C: &str = "#include <stdio.h>\n#include \"b.h\"\n\
int main(int argc, char** argv) {\n\
  int count = 0, c;\n\
  FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
  if (!f) return 2;\n\
  while ((c = fgetc(f)) != EOF) count++;\n\
  fclose(f);\n\
  printf(\"%d\\n\", b_use(count % 40));\n\
  return 0;\n\
}\n";
/// `u-a`'s test program: it calls `a_get` and leaves `shared` to the link.
const A_DRIVER: &str = "#include <stdio.h>\n#include \"a.h\"\n\
int main(void) {\n\
  for (int x = -200; x <= 200; x++) printf(\"%d %d\\n\", x, a_get(x));\n\
  return 0;\n\
}\n";

/// `u-a`'s faithful Rust: it reads the variable `u-b` defines.
const A_RS: &str = "extern \"C\" {\n    static mut shared: i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn a_get(x: i32) -> i32 {\n\
    x.wrapping_mul(2).wrapping_add(unsafe { shared })\n}\n";

/// A Rust for `u-a` that calls `b_use`, a function of a piece it only
/// needs: linked, yet not one it may call.
const A_RS_CALLS_NEEDED: &str = "extern \"C\" {\n    static mut shared: i32;\n    \
fn b_use(n: i32) -> i32;\n}\n\
#[no_mangle]\n\
pub extern \"C\" fn a_get(x: i32) -> i32 {\n\
    if x == 123456 {\n        return unsafe { b_use(0) };\n    }\n\
    x.wrapping_mul(2).wrapping_add(unsafe { shared })\n}\n";

/// The project map of the fixture, as `harness project map` would write
/// the parts the planner reads: each compiled file's size, what its object
/// defines and what it needs.
fn write_map(root: &Path) {
    let bytes = |rel: &str| {
        std::fs::metadata(root.join(rel))
            .expect("source file")
            .len()
    };
    let map = format!(
        r#"{{"schema": "ruharness-project-map", "files": [
        {{"path": "src/nv/a.c", "compiled": "ok", "bytes": {},
          "defined_symbols": [{{"name": "a_get", "kind": "function"}}],
          "needed_symbols": [{{"name": "shared"}}]}},
        {{"path": "src/nv/b.c", "compiled": "ok", "bytes": {},
          "defined_symbols": [{{"name": "b_use", "kind": "function"}},
                              {{"name": "shared", "kind": "data"}}],
          "needed_symbols": [{{"name": "a_get"}}]}},
        {{"path": "src/nv/main.c", "compiled": "ok", "bytes": {},
          "defined_symbols": [{{"name": "main", "kind": "function"}}],
          "needed_symbols": [{{"name": "b_use"}}, {{"name": "printf"}}, {{"name": "fopen"}},
                             {{"name": "fgetc"}}, {{"name": "fclose"}}]}}
        ]}}"#,
        bytes("src/nv/a.c"),
        bytes("src/nv/b.c"),
        bytes("src/nv/main.c"),
    );
    write(&root.join(harness_core::ledger::PROJECT_MAP_FILE), &map);
}

/// Lay out the program, scan it with the real scanner, plan it with the
/// planner steps `harness plan` runs (the map read), give `u-a` its oracle;
/// returns the target and `u-a`.
fn lay_out(root: &Path) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"nv\"\nsource_dir = \"src/nv\"\n\n\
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
        write(&root.join("src/nv").join(name), text);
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
    plan::reconcile(&plan_path, "nv", &units).expect("plan written");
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
                OracleValue::List(vec!["src/nv/a.c".to_string()]),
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

/// The real scan and planner: two pieces (and `main`'s), not merged;
/// `u-a` needs `u-b` and uses its variable; `u-b` calls `u-a`.
#[test]
fn the_plan_records_what_a_needs_and_merges_nothing() {
    let tmp = TempDir::new("nv-plan");
    let (_, a) = lay_out(tmp.path());
    assert!(a.depends_on.is_empty());
    assert_eq!(a.needs, ["u-b"]);
    assert_eq!(a.uses_variables, ["shared"]);
    let plan = Plan::load(&tmp.path().join("migration/plan.toml")).expect("plan");
    let b = plan.unit("u-b").expect("u-b");
    assert_eq!(b.depends_on, ["u-a"]);
    assert!(b.needs.is_empty());
    assert_eq!(b.variables, ["shared"]);
    let ids: Vec<&str> = plan.units.iter().map(|u| u.id.as_str()).collect();
    assert_eq!(ids, ["u-a", "u-b", "u-main"]);
}

/// The test program, which calls `a_get` and does not define `shared`,
/// validates: every build links `u-b`'s C, and the words say why.
#[test]
fn the_test_program_validates_with_the_needed_piece_linked() {
    let tmp = TempDir::new("nv-dv");
    let (target, unit) = lay_out(tmp.path());
    let driver = tmp.path().join("migration/units/u-a/driver.c");
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    let detail: Vec<String> = v
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect();
    assert!(v.green, "{}", detail.join("\n"));
    assert_eq!(v.checks[0].name, "driver-build");
    assert!(
        v.checks[0].detail.ends_with(
            "links against 1 unit file(s) and 1 C file(s) of the pieces it calls or needs"
        ),
        "{}",
        v.checks[0].detail
    );
    assert_eq!(v.inputs.dependencies.len(), 1);
    assert_eq!(v.inputs.dependencies[0].unit, "u-b");
    assert_eq!(v.inputs.dependencies[0].kind, DependencyKind::C);
}

/// A Rust for `u-a` that reads `shared`: both sides of the differential
/// run link (with `u-b`'s C), and it is green; the verdict records `u-b`.
#[test]
fn the_rust_reaches_the_differential_run_with_both_sides_linked() {
    let tmp = TempDir::new("nv-verify");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), A_RS);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let diff = verdict
        .checks
        .iter()
        .find(|c| c.name == "differential-driver")
        .unwrap_or_else(|| panic!("{}", describe(&verdict)));
    assert!(diff.passed, "{}", describe(&verdict));
    let deps = &verdict.inputs.dependencies;
    assert_eq!(deps.len(), 1, "{deps:?}");
    assert_eq!(deps[0].unit, "u-b");
    assert_eq!(deps[0].kind, DependencyKind::C);
}

/// What `u-a`'s Rust may call does not widen with `needs`: calling
/// `b_use`, a function of the piece it only needs, is refused by the
/// import rule, by name.
#[test]
fn a_function_of_a_piece_only_needed_is_no_call_the_rust_may_make() {
    let tmp = TempDir::new("nv-foreign");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), A_RS_CALLS_NEEDED);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green, "{}", describe(&verdict));
    let caps = verdict
        .checks
        .iter()
        .find(|c| c.name == "capabilities")
        .unwrap_or_else(|| panic!("{}", describe(&verdict)));
    assert!(!caps.passed, "{}", describe(&verdict));
    assert!(
        caps.detail
            .contains("calls b_use, which belongs to a piece it does not depend on"),
        "{}",
        caps.detail
    );
}

/// Freshness: `u-a`'s verdict recorded `u-b`'s C; a changed `u-b` makes it
/// out of date for that reason.
#[test]
fn a_changed_needed_piece_makes_the_verdict_out_of_date() {
    let tmp = TempDir::new("nv-fresh");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), A_RS);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let ledger = harness_core::ledger::Ledger::of(&target);
    verdict
        .store(&ledger.verdict_latest_path("u-a"))
        .expect("stored");
    let facts = harness_core::Facts::load(&ledger.facts_path()).expect("facts");
    let report = || {
        let plan = harness_core::plan::Plan::load(&ledger.plan_path()).expect("plan");
        harness_core::status::unit_report(&target, &ledger, &facts, &plan, &unit, None)
            .expect("report")
    };
    assert!(!report().verdict.stale.iter().any(|s| s == "dependencies"));
    write(
        &tmp.path().join("src/nv/b.c"),
        &B_C.replace("shared = 7", "shared = 8"),
    );
    let stale = report();
    assert!(
        stale.verdict.stale.iter().any(|s| s == "dependencies"),
        "{:?}",
        stale.verdict.stale
    );
    assert_eq!(stale.changed_callees, ["u-b"]);
}
