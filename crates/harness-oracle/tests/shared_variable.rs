//! A piece that owns exported variables (the cmark run of 2026-12-08):
//! `counter.c` defines two variables and the functions that use them, and
//! `user.c` uses the variables by name, one through a header macro, and
//! compares an address. The real scan records the variables, the real
//! planner gives them to the piece, and the whole judge runs on two Rusts:
//! one that keeps a private copy of the variables is red on "same exports",
//! naming them; one that exports them, in the form the Rust request
//! prescribes (`harness_llm::EXPORTED_STATIC_FORM`, built with the harness's
//! own `src/lib.rs` and manifest), is green — its test program reads the
//! variables, and the whole program, whose `user.c` uses them, links with
//! the Rust in place.

mod common;

use common::{write, TempDir};
use harness_core::plan::{self, OracleValue};
use harness_core::traits::{LanguageFrontend, OracleStrategy};
use harness_core::{planner, Plan, TargetContext, Unit, Verdict};
use harness_oracle::CAbiDifferential;
use std::path::Path;

const COUNTER_H: &str = "extern int counter_base;\nextern unsigned char counter_empty[1];\n\
#define COUNTER_EMPTY counter_empty\n\
int counter_next(int x);\nint counter_is_empty(const unsigned char *p);\n";
const COUNTER_C: &str = "#include \"counter.h\"\n\
int counter_base = 7;\n\
unsigned char counter_empty[1];\n\
int counter_next(int x) { return x * 3 + counter_base; }\n\
int counter_is_empty(const unsigned char *p) { return p == counter_empty; }\n";
const USER_H: &str = "int user_sum(int n);\n";
const USER_C: &str = "#include \"user.h\"\n#include \"counter.h\"\n\
int user_sum(int n) {\n\
  unsigned char local[1] = {0};\n\
  int s = counter_base;\n\
  for (int i = 0; i < n; i++) s += counter_next(i);\n\
  return s + counter_is_empty(COUNTER_EMPTY) * 1000 + counter_is_empty(local) * 100;\n\
}\n";
const MAIN_C: &str = "#include <stdio.h>\n#include \"user.h\"\n\
int main(int argc, char** argv) {\n\
  int count = 0, c;\n\
  FILE* f = argc > 2 ? fopen(argv[2], \"rb\") : NULL;\n\
  if (!f) return 2;\n\
  while ((c = fgetc(f)) != EOF) count++;\n\
  fclose(f);\n\
  printf(\"%d\\n\", user_sum(count % 40));\n\
  return 0;\n\
}\n";
/// The piece's test program: it reads one variable and passes the other's
/// address through the header's macro, as the program's own code does.
const COUNTER_DRIVER: &str = "#include <stdio.h>\n#include \"counter.h\"\n\
int main(void) {\n\
  unsigned char local[1] = {0};\n\
  printf(\"base %d\\n\", counter_base);\n\
  for (int x = -200; x <= 200; x++) printf(\"%d %d\\n\", x, counter_next(x));\n\
  printf(\"empty %d local %d\\n\", counter_is_empty(COUNTER_EMPTY), counter_is_empty(local));\n\
  return 0;\n\
}\n";

/// The Rust that keeps a private copy of each variable: its functions
/// behave, but no other file can reach the variables.
const FFI_PRIVATE: &str = "static mut BASE: i32 = 7;\n\
static mut EMPTY: [u8; 1] = [0; 1];\n\n\
#[no_mangle]\npub unsafe extern \"C\" fn counter_next(x: i32) -> i32 {\n    \
crate::logic::next(x, unsafe { *(&raw const BASE) })\n}\n\n\
#[no_mangle]\npub unsafe extern \"C\" fn counter_is_empty(p: *const u8) -> i32 {\n    \
crate::logic::is_empty(p, (&raw const EMPTY).cast()) as i32\n}\n";

/// The Rust that exports the variables in the prescribed form; its own
/// code uses those very variables.
fn ffi_exported() -> String {
    let form = |name: &str, ty: &str, init: &str| {
        harness_llm::EXPORTED_STATIC_FORM
            .replace("NAME", name)
            .replace("CType", ty)
            .replace("INITIAL", init)
    };
    format!(
        "{}\n\n{}\n\n\
         #[no_mangle]\npub unsafe extern \"C\" fn counter_next(x: i32) -> i32 {{\n    \
         crate::logic::next(x, unsafe {{ *(&raw const counter_base) }})\n}}\n\n\
         #[no_mangle]\npub unsafe extern \"C\" fn counter_is_empty(p: *const u8) -> i32 {{\n    \
         crate::logic::is_empty(p, crate::logic::empty_address()) as i32\n}}\n",
        form("counter_base", "i32", "7"),
        form("counter_empty", "[u8; 1]", "[0; 1]"),
    )
}

/// The safe logic both Rusts share; the exported one also takes the
/// variable's address here, as the request allows.
const LOGIC: &str = "pub fn next(x: i32, base: i32) -> i32 {\n    \
x.wrapping_mul(3).wrapping_add(base)\n}\n\n\
pub fn is_empty(p: *const u8, empty: *const u8) -> bool {\n    core::ptr::eq(p, empty)\n}\n";
const LOGIC_ADDRESS: &str = "\npub fn empty_address() -> *const u8 {\n    \
(&raw const crate::ffi::counter_empty).cast()\n}\n";

/// The unit crate `migration/units/u-counter/counter_rs`, as the harness
/// writes a candidate: its manifest and `src/lib.rs`, and the two files.
fn write_crate(root: &Path, logic: &str, ffi: &str) {
    let dir = root.join("migration/units/u-counter/counter_rs");
    let _ = std::fs::remove_dir_all(&dir);
    write(
        &dir.join("Cargo.toml"),
        &harness_llm::candidate_manifest("counter_rs"),
    );
    write(&dir.join("src/lib.rs"), harness_llm::CANDIDATE_LIB_RS);
    write(&dir.join("src/logic.rs"), logic);
    write(&dir.join("src/ffi.rs"), ffi);
}

/// Lay out the program, scan it with the real scanner, plan it with the
/// real planner, give `u-counter` its oracle; returns the target and the
/// piece.
fn lay_out(root: &Path) -> (TargetContext, Unit) {
    write(
        &root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"shared\"\nsource_dir = \"src/shared\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n\n\
         [oracle.whole_program]\nargs = [\"-c\"]\n",
    );
    for (name, text) in [
        ("counter.h", COUNTER_H),
        ("counter.c", COUNTER_C),
        ("user.h", USER_H),
        ("user.c", USER_C),
        ("main.c", MAIN_C),
    ] {
        write(&root.join("src/shared").join(name), text);
    }
    write(
        &root.join("migration/units/u-counter/driver.c"),
        COUNTER_DRIVER,
    );
    harness_core::adopt::testing::adopt(root);
    let target = TargetContext::load(root).expect("target loads");
    let facts = harness_scan::CFrontend.scan(&target).expect("scan");
    facts
        .store(&root.join("migration/facts.jsonl"))
        .expect("facts stored");
    let units = planner::compute_units(&facts).expect("plan");
    let plan_path = root.join("migration/plan.toml");
    plan::reconcile(&plan_path, "shared", &units).expect("plan written");
    let str_ = |s: &str| OracleValue::Str(s.to_string());
    plan::set_oracle_table_if_absent(
        &plan_path,
        "u-counter",
        &[
            ("kind", str_("c-abi-differential")),
            ("driver", str_("migration/units/u-counter/driver.c")),
            ("rust_crate", str_("counter_rs")),
            (
                "replaces",
                OracleValue::List(vec!["src/shared/counter.c".to_string()]),
            ),
        ],
    )
    .expect("oracle set");
    let plan = Plan::load(&plan_path).expect("plan loads");
    let unit = plan.unit("u-counter").expect("u-counter").clone();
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

/// The scan and the planner: the variables are the piece's, never among
/// its functions.
#[test]
fn the_piece_owns_its_variables_through_scan_and_plan() {
    let tmp = TempDir::new("shared-plan");
    let (_, unit) = lay_out(tmp.path());
    assert_eq!(unit.symbols, ["counter_next", "counter_is_empty"]);
    assert_eq!(unit.variables, ["counter_base", "counter_empty"]);
    assert_eq!(
        unit.variable_interface,
        ["int counter_base", "unsigned char counter_empty[1]"]
    );
    let plan = Plan::load(&tmp.path().join("migration/plan.toml")).expect("plan");
    let user = plan.unit("u-user").expect("u-user");
    assert_eq!(user.symbols, ["user_sum"]);
    assert!(user.variables.is_empty());
}

#[test]
fn a_rust_with_a_private_copy_is_red_on_same_exports_naming_the_variables() {
    let tmp = TempDir::new("shared-private");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), LOGIC, FFI_PRIVATE);
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green, "{}", describe(&verdict));
    let last = verdict.checks.last().expect("checks");
    assert_eq!(last.name, "symbol-set", "{}", describe(&verdict));
    assert!(!last.passed);
    assert_eq!(
        last.detail,
        "staticlib exports differ from the unit's symbols — missing: counter_base, \
         counter_empty"
    );
    // A red verdict records them as well: it judged the Rust against them.
    assert_eq!(verdict.inputs.variables, ["counter_base", "counter_empty"]);
}

/// The verdict's inputs name the piece's variables, sorted; a piece that
/// owns none writes no such field, so its verdict keeps the bytes it always
/// had.
#[test]
fn the_inputs_record_the_variables_and_a_piece_without_writes_none() {
    let tmp = TempDir::new("shared-inputs");
    let (target, unit) = lay_out(tmp.path());
    write_crate(tmp.path(), LOGIC, FFI_PRIVATE);
    let facts =
        harness_core::Facts::load(&tmp.path().join("migration/facts.jsonl")).expect("facts load");
    let mut reordered = unit.clone();
    reordered.variables.reverse();
    let inputs = harness_oracle::compute_inputs(&target, &reordered, &facts).expect("inputs");
    assert_eq!(inputs.variables, ["counter_base", "counter_empty"]);
    let text = serde_json::to_string(&inputs).expect("json");
    assert!(
        text.contains("\"variables\":[\"counter_base\",\"counter_empty\"]"),
        "{text}"
    );
    let mut none = unit.clone();
    none.variables.clear();
    none.variable_interface.clear();
    let inputs = harness_oracle::compute_inputs(&target, &none, &facts).expect("inputs");
    let text = serde_json::to_string(&inputs).expect("json");
    assert!(!text.contains("variables"), "{text}");
}

#[test]
fn a_rust_that_exports_the_variables_is_green() {
    let tmp = TempDir::new("shared-exported");
    let (target, unit) = lay_out(tmp.path());
    write_crate(
        tmp.path(),
        &format!("{LOGIC}{LOGIC_ADDRESS}"),
        &ffi_exported(),
    );
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let symbol_set = &verdict.checks[0];
    assert_eq!(symbol_set.name, "symbol-set");
    assert!(
        symbol_set.detail.starts_with(
            "4 exported symbol(s) match the unit's symbols exactly (2 function(s), 2 variable(s))"
        ),
        "{}",
        symbol_set.detail
    );
    // The verdict records the variables "same exports" expected, so a plan
    // that changes them later makes it out of date.
    assert_eq!(verdict.inputs.variables, ["counter_base", "counter_empty"]);
    // The whole program, whose user.c uses the variables, ran with the Rust.
    assert!(
        verdict
            .checks
            .iter()
            .any(|c| c.name.starts_with("whole-program") && c.passed),
        "{}",
        describe(&verdict)
    );
}
