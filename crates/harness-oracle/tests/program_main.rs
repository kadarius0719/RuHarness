//! The piece holding `main`, judged as the program (DECISIONS 2026-12-13,
//! "The program's start in Rust: the design") on the two-piece fixture with
//! a third piece, `u-main` (`main.c`): with both pieces in Rust and the two
//! model-written files placed by hand, cargo builds the program and it is
//! compared with the all-C program on the samples, the scenarios and real
//! inputs; a wrong `main` is red and says what differed; the refusals come
//! before anything is built; the harness's two files are written fresh; the
//! other pieces are still judged with the C `main`.

mod common;

use common::{two, write, TempDir};
use harness_core::deps::DependencyKind;
use harness_core::ledger::Ledger;
use harness_core::traits::OracleStrategy;
use harness_core::{Plan, TargetContext, Verdict};
use harness_oracle::{CAbiDifferential, ProgramDifferential};
use std::path::Path;

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Two scenarios: one with an input, one without (a missing file: exit 2).
const FEATURES: &str = "schema_version = 1\n\n\
[[feature]]\nid = \"count\"\nname = \"Count a file\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\n\
input = \"sample:text\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"no-file\"\nargs = [\"-c\"]\n";

/// The fixture with both pieces' Rust accepted (crates as the harness lays
/// them out), `u-main` at `main_status`, the person's features, and the
/// program crate's two files placed by hand with `ffi_rs`.
fn everything_in_rust(root: &Path, main_status: &str, ffi_rs: &str) -> TargetContext {
    let target = two::lay_out(root);
    two::write_piece_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(root, "u-caller", "caller_rs", two::CALLER_RS);
    two::set_plan_with_main(root, "verified", "verified", main_status);
    write(&root.join("migration/features/features.toml"), FEATURES);
    two::place_main(root, ffi_rs);
    target
}

fn verify_main(root: &Path, target: &TargetContext) -> Verdict {
    ProgramDifferential
        .verify(target, &two::unit(root, "u-main"))
        .expect("the program's judge runs")
}

/// The program's own judge keeps the same rule: when the C program does not
/// end on a sample, the Rust that starts the program is not judged.
#[test]
fn a_c_program_that_does_not_end_leaves_the_programs_start_not_judged() {
    match start_judged_cut_off_once("main-cut-off", &two::main_ffi_rs()) {
        Err(harness_core::Error::NotJudged { words, .. }) => {
            assert!(words.contains("a run of the whole program"), "{words}")
        }
        other => panic!("{other:?}"),
    }
}

/// Beside a fault in the Rust that starts the program, a sample on which the C
/// program did not end says nothing, and is not listed: the repair is asked for
/// in the same words whether or not the machine was busy.
#[test]
fn a_cut_off_c_program_is_not_listed_beside_a_fault_in_the_programs_start() {
    let verdict = start_judged_cut_off_once("main-cut-off-wrong", &two::main_ffi_rs_wrong())
        .expect("a verdict");
    assert!(!verdict.green && verdict.only_cut_off().is_none());
    let named = |name: &str| verdict.checks.iter().find(|c| c.name == name);
    assert!(
        named("whole-program:sample_text.txt").is_none(),
        "{}",
        describe(&verdict)
    );
    let other = named("whole-program:sample_rand.bin").expect("the next sample");
    assert!(
        !other.passed && other.detail.starts_with("outputs differ"),
        "{}",
        describe(&verdict)
    );
}

/// The start of the program, whose door is `ffi_rs`, judged while the C
/// program does not end on the first sample, however often it is run.
fn start_judged_cut_off_once(tag: &str, ffi_rs: &str) -> Result<Verdict, harness_core::Error> {
    let tmp = TempDir::new(tag);
    let root = tmp.path();
    everything_in_rust(root, "pending", ffi_rs);
    let told = common::Turns::new(tag);
    told.say(&format!("hh{}", "x".repeat(400)));
    let main = root.join("src/two/main.c");
    let text = std::fs::read_to_string(&main).unwrap();
    let waits = text.replace(
        "int count = 0, c;",
        &format!("int count = 0, c;\n{}", told.c()),
    );
    assert_ne!(waits, text);
    write(
        &main,
        &format!("#include <fcntl.h>\n#include <unistd.h>\n{waits}"),
    );
    two::scanned(root, &[]);
    let toml = root.join("harness.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    write(
        &toml,
        &text.replace("\"nm\"]\n", "\"nm\"]\ntimeout_secs = 20\n"),
    );
    harness_core::adopt::testing::adopt(root);
    let target = TargetContext::load(root).expect("target loads");
    ProgramDifferential.verify(&target, &two::unit(root, "u-main"))
}

#[test]
fn everything_in_rust_the_program_built_by_cargo_alone_is_green() {
    let tmp = TempDir::new("main-green");
    let root = tmp.path();
    let target = everything_in_rust(root, "pending", &two::main_ffi_rs());
    let verdict = verify_main(root, &target);
    assert!(verdict.green, "{}", describe(&verdict));
    let names: Vec<&str> = verdict.checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "whole-program:sample_text.txt",
            "whole-program:sample_rand.bin",
            "whole-program:sample_empty",
            "feature:count/text",
            "feature:count/no-file",
            "real-inputs",
        ]
    );
    let real = verdict.checks.last().expect("real inputs");
    assert!(
        real.detail
            .ends_with("the Rust program and the C program agree on every one"),
        "{}",
        real.detail
    );
    // No test program; the crate as tested; every piece's Rust, so the
    // verdict goes behind when one changes.
    assert_eq!(verdict.inputs.driver, "");
    assert!(verdict.inputs.rust_crate.starts_with("blake3:"));
    let deps: Vec<(&str, DependencyKind)> = verdict
        .inputs
        .dependencies
        .iter()
        .map(|d| (d.unit.as_str(), d.kind))
        .collect();
    assert_eq!(
        deps,
        [
            ("u-callee", DependencyKind::Rust),
            ("u-caller", DependencyKind::Rust)
        ]
    );
    // The harness wrote its two files; cargo built the program into the
    // crate's own target/ under the program's name.
    let crate_dir = root.join("migration/units/u-main/u_main_rs");
    let manifest = std::fs::read_to_string(crate_dir.join("Cargo.toml")).expect("manifest");
    assert!(manifest.contains("[[bin]]\nname = \"two\"\n"), "{manifest}");
    assert!(manifest.contains("callee_rs = { path = \"../../u-callee/callee_rs\" }\n"));
    assert!(manifest.contains("caller_rs = { path = \"../../u-caller/caller_rs\" }\n"));
    let main_rs = std::fs::read_to_string(crate_dir.join("src/main.rs")).expect("root");
    assert!(main_rs.starts_with("#![no_main]\n"), "{main_rs}");
    assert!(crate_dir.join("target/release/two").is_file());
    // No C file reached the program's build: cargo's own folder holds no
    // object of the project's C (a `.o` of main.c would be `main.o`).
    let c_objects = walk(&crate_dir.join("target"))
        .into_iter()
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| matches!(n, "main.o" | "callee.o" | "caller.o"))
        })
        .count();
    assert_eq!(c_objects, 0);

    // Stored as verify stores it, the verdict reads current; a piece's
    // changed Rust puts it behind.
    let ledger = Ledger::of(&target);
    verdict
        .store(&ledger.verdict_latest_path("u-main"))
        .expect("stored");
    let report = |target: &TargetContext| {
        let facts = harness_core::Facts::load(&ledger.facts_path()).expect("facts");
        let plan = Plan::load(&ledger.plan_path()).expect("plan");
        let unit = plan.unit("u-main").expect("unit").clone();
        harness_core::status::unit_report(target, &ledger, &facts, &plan, &unit, None)
            .expect("report")
    };
    let before = report(&target);
    assert!(
        !before.verdict.stale.contains(&"dependencies".to_string()),
        "{:?}",
        before.verdict.stale
    );
    write(
        &root.join("migration/units/u-callee/callee_rs/src/lib.rs"),
        &format!("{}\n// changed\n", two::CALLEE_RS),
    );
    let after = report(&target);
    assert!(
        after.verdict.stale.contains(&"dependencies".to_string()),
        "{:?}",
        after.verdict.stale
    );
    assert_eq!(after.changed_callees, ["u-callee"]);
}

/// Every file under `dir`, links not followed.
fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => stack.push(path),
                Ok(t) if t.is_file() => out.push(path),
                _ => {}
            }
        }
    }
    out
}

#[test]
fn a_wrong_main_is_red_and_says_what_differed() {
    let tmp = TempDir::new("main-wrong");
    let root = tmp.path();
    let target = everything_in_rust(root, "pending", &two::main_ffi_rs_wrong());
    let verdict = verify_main(root, &target);
    assert!(!verdict.green, "{}", describe(&verdict));
    let check = |name: &str| {
        verdict
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name}: {}", describe(&verdict)))
    };
    let text = check("whole-program:sample_text.txt");
    assert!(!text.passed);
    assert!(text.detail.starts_with("outputs differ"), "{}", text.detail);
    // The scenario without an input ends the same way on both sides.
    assert!(check("feature:count/no-file").passed);
    let real = check("real-inputs");
    assert!(!real.passed);
    assert!(real.detail.contains(" runs differ."), "{}", real.detail);
    assert!(
        real.detail.contains("stdout differs at byte"),
        "{}",
        real.detail
    );
    // Both sides of a difference: the empty sample's line, the C's space and
    // the Rust's `;`.
    assert!(
        real.detail
            .contains("-c on sample:empty (stdout differs at byte 1): stdout differs at byte 1: C \"0 7\\n\" / Rust \"0;7\\n\""),
        "{}",
        real.detail
    );
}

#[test]
fn the_refusals_come_before_anything_is_built() {
    let tmp = TempDir::new("main-refused");
    let root = tmp.path();
    let target = everything_in_rust(root, "pending", &two::main_ffi_rs());
    let crate_dir = root.join("migration/units/u-main/u_main_rs");
    let refusal = |target: &TargetContext| -> String {
        ProgramDifferential
            .verify(target, &two::unit(root, "u-main"))
            .expect_err("refused")
            .to_string()
    };

    // A piece still C: named, and nothing written into the crate.
    two::set_plan_with_main(root, "verified", "pending", "pending");
    assert_eq!(
        refusal(&target),
        "u-main moves last: this piece is still C: u-caller"
    );
    two::set_plan_with_main(root, "pending", "blocked", "pending");
    assert_eq!(
        refusal(&target),
        "u-main moves last: these pieces are still C: u-callee, u-caller"
    );
    assert!(!crate_dir.join("Cargo.toml").exists());
    assert!(!crate_dir.join("target").exists());

    // A model-written file missing.
    two::set_plan_with_main(root, "verified", "verified", "pending");
    std::fs::remove_file(crate_dir.join("src/ffi.rs")).expect("rm");
    let words = refusal(&target);
    assert!(
        words.starts_with(
            "u-main's program crate is not complete: migration/units/u-main/u_main_rs/src/ffi.rs \
             is missing"
        ),
        "{words}"
    );
    // The crate folder missing.
    std::fs::remove_dir_all(&crate_dir).expect("rm");
    let words = refusal(&target);
    assert!(
        words.starts_with(
            "u-main's program crate is not there: migration/units/u-main/u_main_rs is missing"
        ),
        "{words}"
    );

    // The whole-program check off: in its own words.
    two::place_main(root, &two::main_ffi_rs());
    let config = std::fs::read_to_string(root.join("harness.toml")).expect("config");
    write(
        &root.join("harness.toml"),
        &config.replace("[oracle.whole_program]\nargs = [\"-c\"]\n", ""),
    );
    let off = TargetContext::load(root).expect("target");
    let words = refusal(&off);
    assert!(
        words.starts_with(
            "u-main cannot be judged: not run: the whole-program check is not configured"
        ),
        "{words}"
    );
    assert!(!crate_dir.join("Cargo.toml").exists());
}

/// A piece whose manifest makes it a procedural macro, changed after the piece
/// was accepted: the compiler would load it, and run its code, as it builds the
/// program that takes it in. Neither the program's judge nor the check over the
/// input files gives it to cargo.
#[test]
fn a_piece_made_a_procedural_macro_is_never_given_to_cargo() {
    let tmp = TempDir::new("main-proc-macro");
    let root = tmp.path();
    let target = everything_in_rust(root, "verified", &two::main_ffi_rs());
    let manifest = root.join("migration/units/u-callee/callee_rs/Cargo.toml");
    let text = std::fs::read_to_string(&manifest).expect("manifest");
    let kinds = "crate-type = [\"staticlib\", \"rlib\"]";
    assert!(text.contains(kinds), "{text}");
    write(&manifest, &text.replace(kinds, "proc-macro = true"));
    // What starts inside the compiler leaves a mark, where such a build may
    // write.
    let built = root.join("migration/units/u-main/u_main_rs/target");
    let mark = built.join("ran-in-the-compiler");
    let lib = root.join("migration/units/u-callee/callee_rs/src/lib.rs");
    write(
        &lib,
        &format!(
            "extern \"C\" fn early() {{ let _ = std::fs::write({:?}, \"\"); }}\n\
             #[used]\n#[link_section = \"__DATA,__mod_init_func\"]\n\
             static EARLY: extern \"C\" fn() = early;\n",
            mark.display().to_string()
        ),
    );
    let judged = ProgramDifferential
        .verify(&target, &two::unit(root, "u-main"))
        .expect_err("refused")
        .to_string();
    let checked = match harness_oracle::inputs_check(&target, 6, &mut Quiet) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("the check over the input files ran"),
    };
    for words in [judged, checked] {
        assert!(words.contains("unit `u-callee`"), "{words}");
        assert!(
            words.contains("a procedural macro (`lib.proc-macro`"),
            "{words}"
        );
        assert!(words.contains("cargo is not run on it"), "{words}");
    }
    assert!(!mark.exists(), "a piece's code ran inside the compiler");
    assert!(!built.exists(), "cargo was started");
}

#[test]
fn each_kind_is_refused_on_the_wrong_piece() {
    let tmp = TempDir::new("main-kinds");
    let root = tmp.path();
    let target = everything_in_rust(root, "pending", &two::main_ffi_rs());
    // The piece holding main with a test program's kind.
    write(
        &root.join("migration/plan.toml"),
        &two::plan_with_main(
            "verified",
            "verified",
            "pending",
            Some("c-abi-differential"),
        ),
    );
    let words = CAbiDifferential
        .verify(&target, &two::unit(root, "u-main"))
        .expect_err("refused")
        .to_string();
    assert!(words.contains("holds the program's main"), "{words}");
    // A piece that does not hold main with the program's kind.
    two::set_plan_with_main(root, "verified", "verified", "pending");
    let plan = std::fs::read_to_string(root.join("migration/plan.toml")).expect("plan");
    write(
        &root.join("migration/plan.toml"),
        &plan.replacen(
            "kind = \"c-abi-differential\"\ndriver = \"migration/units/u-caller/driver.c\"",
            "kind = \"program-differential\"\ndriver = \"migration/units/u-caller/driver.c\"",
            1,
        ),
    );
    let words = ProgramDifferential
        .verify(&target, &two::unit(root, "u-caller"))
        .expect_err("refused")
        .to_string();
    assert!(
        words.contains("does not hold the program's main"),
        "{words}"
    );
}

#[test]
fn the_harness_files_are_written_fresh_and_a_stray_file_is_refused() {
    let tmp = TempDir::new("main-files");
    let root = tmp.path();
    let target = everything_in_rust(root, "pending", &two::main_ffi_rs());
    let crate_dir = root.join("migration/units/u-main/u_main_rs");
    // Edited by hand before the first verify: rewritten.
    write(
        &crate_dir.join("Cargo.toml"),
        "[package]\nname = \"mine\"\n",
    );
    write(&crate_dir.join("src/main.rs"), "fn main() {}\n");
    let verdict = verify_main(root, &target);
    assert!(verdict.green, "{}", describe(&verdict));
    let manifest = std::fs::read_to_string(crate_dir.join("Cargo.toml")).expect("manifest");
    assert!(
        manifest.starts_with("# Generated by RuHarness"),
        "{manifest}"
    );

    // A third piece accepted: the next verify depends on it too.
    write(
        &root.join("src/two/extra.c"),
        "int extra_fn(int a) { return a + 1; }\n",
    );
    two::scanned(
        root,
        &[("src/two/extra.c", "extra_fn", "int extra_fn(int a)")],
    );
    two::write_piece_crate(
        root,
        "u-extra",
        "extra_rs",
        "#[no_mangle]\npub extern \"C\" fn extra_fn(a: i32) -> i32 {\n    a.wrapping_add(1)\n}\n",
    );
    let plan = two::plan_with_main("verified", "verified", "pending", None);
    write(
        &root.join("migration/plan.toml"),
        &format!(
            "{plan}\n[[unit]]\nid = \"u-extra\"\nstatus = \"verified\"\n\
             files = [\"src/two/extra.c\"]\nsymbols = [\"extra_fn\"]\ndepends_on = []\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-extra/driver.c\"\nrust_crate = \"extra_rs\"\n\
             replaces = [\"src/two/extra.c\"]\n"
        ),
    );
    let verdict = verify_main(root, &target);
    assert!(verdict.green, "{}", describe(&verdict));
    let manifest = std::fs::read_to_string(crate_dir.join("Cargo.toml")).expect("manifest");
    assert!(
        manifest.contains("extra_rs = { path = \"../../u-extra/extra_rs\" }\n"),
        "{manifest}"
    );
    let main_rs = std::fs::read_to_string(crate_dir.join("src/main.rs")).expect("root");
    assert!(main_rs.contains("use extra_rs as _;\n"), "{main_rs}");
    assert_eq!(verdict.inputs.dependencies.len(), 3);

    // A stray file in src/: refused by name, cargo not run.
    write(&crate_dir.join("src/build.rs"), "fn main() {}\n");
    let words = ProgramDifferential
        .verify(&target, &two::unit(root, "u-main"))
        .expect_err("refused")
        .to_string();
    assert!(words.contains("holds `src/build.rs`"), "{words}");
    assert!(
        words.contains("a program crate holds only Cargo.toml, Cargo.lock, src/main.rs"),
        "{words}"
    );
}

#[test]
fn an_ordinary_piece_is_judged_with_the_c_main_while_main_is_accepted() {
    let tmp = TempDir::new("main-accepted");
    let root = tmp.path();
    let target = everything_in_rust(root, "verified", &two::main_ffi_rs());
    // The program crate as accepted: built once by its judge.
    assert!(verify_main(root, &target).green);
    let verdict = CAbiDifferential
        .verify(&target, &two::unit(root, "u-caller"))
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let names: Vec<&str> = verdict.checks.iter().map(|c| c.name.as_str()).collect();
    assert!(
        names.contains(&"whole-program:sample_text.txt"),
        "{names:?}"
    );
    // What it was checked with: its callee's Rust, never the program crate.
    let deps: Vec<&str> = verdict
        .inputs
        .dependencies
        .iter()
        .map(|d| d.unit.as_str())
        .collect();
    assert_eq!(deps, ["u-callee"]);
    // The program as it stands for the features links the pieces, not main.
    assert_eq!(
        harness_core::features::accepted_rust(&target)
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        ["u-callee", "u-caller"]
    );
}

/// Progress nobody reads.
struct Quiet;

impl harness_oracle::InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}

    fn runs(&mut self, _: u64, _: u64) {}
}

/// The real-inputs check's report, at most `max` inputs.
fn inputs_report(target: &TargetContext, max: usize) -> harness_core::inputs_check::Report {
    match harness_oracle::inputs_check(target, max, &mut Quiet).expect("the check runs") {
        harness_oracle::InputsCheck::Done(report, _) => *report,
        harness_oracle::InputsCheck::Refused(why) => panic!("refused: {why}"),
    }
}

/// The pieces a report lists, with what was in use.
fn pieces(report: &harness_core::inputs_check::Report) -> Vec<(String, String)> {
    report
        .pieces
        .iter()
        .map(|p| (p.unit.clone(), p.in_use.clone()))
        .collect()
}

#[test]
fn the_inputs_check_takes_the_cargo_built_program_once_main_is_accepted() {
    use harness_core::inputs_check as ic;
    let tmp = TempDir::new("main-inputs");
    let root = tmp.path();
    let target = everything_in_rust(root, "verified", &two::main_ffi_rs());
    let report = inputs_report(&target, 6);
    assert!(report.agrees(), "{report:#?}");
    assert_eq!(
        pieces(&report),
        [
            ("u-callee".to_string(), "rust".to_string()),
            ("u-caller".to_string(), "rust".to_string()),
            ("u-main".to_string(), "rust".to_string())
        ]
    );
    // The program as it stands is the one cargo built.
    let cargo_built = root.join("migration/units/u-main/u_main_rs/target/release/two");
    assert_eq!(
        report.programs.mixed.as_deref(),
        Some(
            harness_core::hash::file_hash(&cargo_built)
                .expect("hashed")
                .as_str()
        )
    );
    // The report goes out of date when main's Rust changes.
    let now = ic::pieces_now(&target);
    assert_eq!(ic::state(root, Some(&report), &now), ic::State::Fresh);
    write(
        &root.join("migration/units/u-main/u_main_rs/src/logic.rs"),
        &format!("{}\n// changed\n", two::MAIN_LOGIC_RS),
    );
    let now = ic::pieces_now(&target);
    assert_eq!(ic::state(root, Some(&report), &now), ic::State::OutOfDate);
}

/// The lines the check says while it works.
#[derive(Default)]
struct Lines(Vec<String>);

impl harness_oracle::InputsProgress for Lines {
    fn message(&mut self, text: &str) {
        self.0.push(text.to_string());
    }

    fn runs(&mut self, _: u64, _: u64) {}
}

/// What the check says of the pieces: its report, its lines, and the pieces
/// with what the report says is in use.
fn said(target: &TargetContext) -> (harness_core::inputs_check::Report, Vec<String>) {
    let mut lines = Lines::default();
    match harness_oracle::inputs_check(target, 4, &mut lines).expect("the check runs") {
        harness_oracle::InputsCheck::Done(report, _) => (*report, lines.0),
        harness_oracle::InputsCheck::Refused(why) => panic!("refused: {why}"),
    }
}

/// `u-callee`'s crate builds as a part of the program and not as a library
/// of its own ([`two::break_own_library`]). In the program cargo builds it is
/// Rust, and nothing the check says or writes says C of it. Where that
/// program is not there to compare (cargo could not build it), only that its
/// Rust does not build is said; while the start is C, that its C is used.
#[test]
fn a_piece_whose_own_library_does_not_build_is_rust_in_the_program_cargo_built() {
    use harness_core::inputs_check as ic;
    let tmp = TempDir::new("main-inputs-own-library");
    let root = tmp.path();
    let target = everything_in_rust(root, "verified", &two::main_ffi_rs());
    two::break_own_library(root, "u-callee", "callee_rs");
    let in_use = |callee: &str| {
        vec![
            ("u-callee".to_string(), callee.to_string()),
            ("u-caller".to_string(), "rust".to_string()),
        ]
    };
    let with_main = |callee: &str| {
        let mut all = in_use(callee);
        all.push(("u-main".to_string(), "rust".to_string()));
        all
    };
    const NO_PROGRAM: &str = "u-callee's Rust does not build now (verify it to see why)";
    const ITS_C: &str = "u-callee's Rust does not build now: its C is used (verify it to see why)";
    const NO_LIBRARY: &str = "u-callee's Rust did not build as a library of its own this time; \
                              its Rust is in the program cargo built";

    // The start in Rust: the program cargo built is the one that ran.
    let (report, lines) = said(&target);
    assert!(lines.iter().any(|l| l == NO_LIBRARY), "{lines:#?}");
    assert!(!lines.iter().any(|l| l.contains("its C")), "{lines:#?}");
    assert_eq!(pieces(&report), with_main("rust"));
    assert_eq!(
        ic::summary_line(&report),
        "inputs check: 4 runs (4 inputs, 1 way): the Rust program and the C program agree on \
         every one"
    );
    let cargo_built = root.join("migration/units/u-main/u_main_rs/target/release/two");
    assert_eq!(
        report.programs.mixed,
        Some(harness_core::hash::file_hash(&cargo_built).expect("hashed"))
    );
    // What makes a report current is as it was: an older one that says C of
    // that piece is current too.
    let now = ic::pieces_now(&target);
    assert_eq!(ic::state(root, Some(&report), &now), ic::State::Fresh);
    let mut older = report.clone();
    older.pieces[0].in_use = "c".into();
    assert_eq!(ic::state(root, Some(&older), &now), ic::State::Fresh);

    // Cargo cannot build the program: nothing ran, and that is the result.
    two::place_main(root, "this is not Rust\n");
    let (report, lines) = said(&target);
    assert!(report.mixed_link.is_some() && report.programs.mixed.is_none());
    assert_eq!(report.counts.runs, 0);
    assert_eq!(pieces(&report), with_main("c"));
    assert!(lines.iter().any(|l| l == NO_PROGRAM), "{lines:#?}");
    assert!(!lines.iter().any(|l| l.contains("its C")), "{lines:#?}");
    assert!(!lines.iter().any(|l| l == NO_LIBRARY), "{lines:#?}");

    // The start still C: the piece's C really is in the program.
    two::set_plan_with_main(root, "verified", "verified", "pending");
    let (report, lines) = said(&target);
    assert!(lines.iter().any(|l| l == ITS_C), "{lines:#?}");
    assert!(!lines.iter().any(|l| l == NO_LIBRARY), "{lines:#?}");
    assert_eq!(pieces(&report), in_use("c"));
    assert_eq!(
        ic::summary_line(&report),
        "inputs check: 4 runs (4 inputs, 1 way): the program as it stands (1 of 3 pieces in \
         Rust) and the all-C program agree on every one"
    );
}

#[test]
fn a_difference_from_main_names_main_and_one_from_a_piece_names_the_piece() {
    let tmp = TempDir::new("main-inputs-named");
    let root = tmp.path();
    // A wrong main: the C main with every piece's Rust agrees with the C.
    let target = everything_in_rust(root, "verified", &two::main_ffi_rs_wrong());
    let report = inputs_report(&target, 4);
    assert!(!report.agrees());
    let named = report.named.as_ref().expect("named");
    assert_eq!(named.goes_away_with, ["u-main"]);
    let tried: Vec<(&str, &str)> = named
        .tried
        .iter()
        .map(|t| (t.unit.as_str(), t.outcome.as_str()))
        .collect();
    assert_eq!(tried, [("u-main", "goes-away")]);

    // A faithful main and a wrong callee: main is tried and stays; the
    // callee's C makes it go away.
    two::place_main(root, &two::main_ffi_rs());
    two::write_piece_crate(
        root,
        "u-callee",
        "callee_rs",
        "#[no_mangle]\npub extern \"C\" fn callee_mix(a: i32) -> i32 {\n    \
         if a == 5 { return 0; }\n    \
         (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n}\n",
    );
    write(&root.join("migration/inputs/five.txt"), "abcde");
    let report = inputs_report(&target, 8);
    assert!(!report.agrees());
    let named = report.named.as_ref().expect("named");
    let tried: Vec<(&str, &str)> = named
        .tried
        .iter()
        .map(|t| (t.unit.as_str(), t.outcome.as_str()))
        .collect();
    assert_eq!(
        tried,
        [
            ("u-main", "stays"),
            ("u-callee", "goes-away"),
            ("u-caller", "stays")
        ]
    );
    assert_eq!(named.goes_away_with, ["u-callee"]);
}

/// The fault is in `u-callee`. With every library built it is named. When its
/// own library does not build, the program with the start back in C would hold
/// its C too and agree with the C program: the start would be blamed for it.
/// So no piece is named, and why is said.
#[test]
fn no_piece_is_named_when_a_piece_has_no_library_of_its_own() {
    use harness_core::inputs_check as ic;
    let tmp = TempDir::new("main-inputs-unnamed");
    let root = tmp.path();
    let target = everything_in_rust(root, "verified", &two::main_ffi_rs());
    two::write_piece_crate(
        root,
        "u-callee",
        "callee_rs",
        &two::CALLEE_RS.replace("wrapping_add(7)", "wrapping_add(8)"),
    );
    let on_disk = |report: &ic::Report| -> serde_json::Value {
        serde_json::from_slice(&report.to_bytes().expect("bytes")).expect("JSON")
    };
    let trying = "putting each piece's C back in turn, to name the piece behind the first \
                  difference…";

    // Every library builds.
    let (report, lines) = said(&target);
    assert_eq!(report.counts.different, 4);
    assert!(lines.iter().any(|l| l == trying), "{lines:#?}");
    assert_eq!(
        report.named.as_ref().expect("named").goes_away_with,
        ["u-callee"]
    );
    assert!(on_disk(&report).get("no_library").is_none());
    let line = ic::summary_line(&report);
    assert!(
        line.ends_with(" It goes away when u-callee is C again."),
        "{line}"
    );

    // The callee's does not.
    two::break_own_library(root, "u-callee", "callee_rs");
    let (report, lines) = said(&target);
    assert_eq!(report.counts.different, 4);
    assert!(!lines.iter().any(|l| l == trying), "{lines:#?}");
    assert!(!lines.iter().any(|l| l.contains("as C…")), "{lines:#?}");
    let written = on_disk(&report);
    assert_eq!(written["named"], serde_json::Value::Null);
    assert_eq!(written["no_library"], serde_json::json!(["u-callee"]));
    let line = ic::summary_line(&report);
    assert!(
        line.ends_with(
            " Which piece is behind the first difference could not be found: u-callee's Rust did \
             not build as a library of its own, so the trial programs that look for it would hold \
             u-callee's C. Verify u-callee, or run the check again."
        ),
        "{line}"
    );
    assert!(!line.contains("u-main"), "{line}");
    assert!(!line.contains("goes away"), "{line}");

    // The start still C: the callee's C is in the program, and nothing differs.
    two::set_plan_with_main(root, "verified", "verified", "pending");
    let (report, _) = said(&target);
    assert!(report.agrees(), "{report:#?}");
    // A fault of the caller's is named there as it always was.
    two::write_piece_crate(
        root,
        "u-caller",
        "caller_rs",
        &two::CALLER_RS.replace("let mut s: u32 = 0", "let mut s: u32 = 1"),
    );
    let (report, _) = said(&target);
    assert_eq!(
        report.named.as_ref().expect("named").goes_away_with,
        ["u-caller"]
    );
    assert!(on_disk(&report).get("no_library").is_none());
}

#[test]
fn the_status_words_for_the_piece_holding_main() {
    let tmp = TempDir::new("main-status");
    let root = tmp.path();
    let target = everything_in_rust(root, "pending", &two::main_ffi_rs());
    let ledger = Ledger::of(&target);
    let facts = harness_core::Facts::load(&ledger.facts_path()).expect("facts");
    let line = |status: &str| {
        two::set_plan_with_main(root, "verified", "verified", status);
        let plan = Plan::load(&ledger.plan_path()).expect("plan");
        let unit = plan.unit("u-main").expect("unit").clone();
        let report =
            harness_core::status::unit_report(&target, &ledger, &facts, &plan, &unit, None)
                .expect("report");
        (
            report.render_line(None),
            harness_core::status::program_line(&ledger, &plan, &[]),
        )
    };
    let (unit_line, program) = line("pending");
    assert!(
        unit_line.contains("[pending] holds main — moves last, when every other piece is in Rust"),
        "{unit_line}"
    );
    assert_eq!(
        program,
        "the program as it stands: 2 of 3 pieces in Rust (u-main holds main)"
    );
    let (unit_line, program) = line("verified");
    assert!(!unit_line.contains("holds main"), "{unit_line}");
    assert_eq!(
        program,
        "the program as it stands: 3 of 3 pieces in Rust, its crate in \
         migration/units/u-main/u_main_rs — it builds with cargo alone"
    );
}
