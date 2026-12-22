//! A piece that calls another (docs/BEYOND-LEAVES-DESIGN.md §7), through
//! the whole judge: the caller's test program validates with the callee's
//! C linked and only the caller's C mutated; the caller's Rust with an
//! `extern` block for the callee goes green; a Rust that names the callee
//! wrongly is a red `rust-build`, never an error; a plan that does not know
//! the callee is a red C side.

mod common;

use common::two;
use common::TempDir;
use harness_core::deps::DependencyKind;
use harness_core::traits::OracleStrategy;
use harness_core::Verdict;
use harness_oracle::{validate_driver, CAbiDifferential};

fn describe(verdict: &Verdict) -> String {
    verdict
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_callers_test_program_validates_with_the_callees_c_linked() {
    let tmp = TempDir::new("two-dv");
    let target = two::lay_out(tmp.path());
    let unit = two::unit(tmp.path(), "u-caller");
    let driver = tmp.path().join("migration/units/u-caller/driver.c");
    let v = validate_driver(&target, &unit, &driver).expect("validation runs");
    let detail: Vec<String> = v
        .checks
        .iter()
        .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
        .collect();
    assert!(v.green, "{}", detail.join("\n"));
    assert!(
        v.checks[0]
            .detail
            .ends_with("links against 1 unit file(s) and 1 C file(s) of the pieces it calls"),
        "{}",
        v.checks[0].detail
    );
    // The record names the callee, as its C.
    assert_eq!(v.inputs.dependencies.len(), 1);
    assert_eq!(v.inputs.dependencies[0].unit, "u-callee");
    assert_eq!(v.inputs.dependencies[0].kind, DependencyKind::C);
    // Only the caller's own C is mutated.
    let mutants: Vec<_> = std::fs::read_dir(tmp.path().join("migration/build/u-caller/dv"))
        .expect("dv")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("mut-"))
        .collect();
    assert!(!mutants.is_empty());
    for m in &mutants {
        assert!(m.path().join("caller.c").exists(), "{:?}", m.path());
        assert!(!m.path().join("callee.c").exists(), "{:?}", m.path());
    }
}

#[test]
fn the_callers_rust_calling_the_callee_goes_green() {
    let tmp = TempDir::new("two-green");
    let target = two::lay_out(tmp.path());
    let unit = two::unit(tmp.path(), "u-caller");
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    let names: Vec<&str> = verdict.checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "symbol-set",
            "capabilities",
            "driver-shape",
            "differential-driver",
            "whole-program:sample_text.txt",
            "whole-program:sample_rand.bin",
            "whole-program:sample_empty",
            "sanitizers",
        ]
    );
    let deps = &verdict.inputs.dependencies;
    assert_eq!(deps.len(), 1, "{deps:?}");
    assert_eq!(deps[0].unit, "u-callee");
    assert_eq!(deps[0].kind, DependencyKind::C);
    assert!(deps[0].digest.starts_with("blake3:"));
}

#[test]
fn a_rust_side_that_forgets_the_callee_is_a_red_rust_build() {
    let tmp = TempDir::new("two-forgets");
    let target = two::lay_out(tmp.path());
    two::write_crate(tmp.path(), "u-caller", "caller_rs", two::CALLER_RS_FORGETS);
    let unit = two::unit(tmp.path(), "u-caller");
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("a failed link is a verdict, not an error");
    assert!(!verdict.green);
    let last = verdict.checks.last().expect("checks");
    assert_eq!(last.name, "rust-build", "{}", describe(&verdict));
    assert!(!last.passed);
    assert!(
        last.detail
            .starts_with("the unit's Rust does not link into the test program: ")
            && last.detail.contains("callee_mixx"),
        "{}",
        last.detail
    );
}

#[test]
fn a_plan_that_does_not_know_the_callee_is_a_red_c_side() {
    let tmp = TempDir::new("two-unknown");
    let target = two::lay_out(tmp.path());
    two::set_plan(tmp.path(), "pending", "pending", "");
    // A Rust that computes the callee itself, so the import rule has
    // nothing to say: only the C side's link is left to fail.
    two::write_crate(
        tmp.path(),
        "u-caller",
        "caller_rs",
        "#[no_mangle]\npub extern \"C\" fn caller_sum(n: i32) -> i32 {\n    \
         let mut s: u32 = 0;\n    let mut i = 0;\n    while i < n {\n        \
         s = s.wrapping_add((i as u32).wrapping_mul(31).wrapping_add(7) ^ (i as u32));\n        \
         i += 1;\n    }\n    (s % 100000) as i32\n}\n",
    );
    let unit = two::unit(tmp.path(), "u-caller");
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("a failed link is a verdict, not an error");
    assert!(!verdict.green);
    let last = verdict.checks.last().expect("checks");
    assert_eq!(last.name, "differential-driver", "{}", describe(&verdict));
    assert!(
        last.detail
            .starts_with(harness_core::verdict::DIFFERENTIAL_C_SIDE_LEAD_IN),
        "{}",
        last.detail
    );
    assert!(verdict.inputs.dependencies.is_empty());
}

/// Freshness (docs/BEYOND-LEAVES-DESIGN.md §4): the caller's verdict
/// recorded the callee as its C; once the callee's Rust is accepted, the
/// verdict is out of date for that reason alone, and a re-check tests the
/// caller against the callee's Rust — green, recorded as `rust`.
#[test]
fn accepting_the_callees_rust_makes_the_callers_verdict_out_of_date() {
    let tmp = TempDir::new("two-fresh");
    let target = two::lay_out(tmp.path());
    let ledger = harness_core::ledger::Ledger::of(&target);
    let facts = harness_core::Facts::load(&ledger.facts_path()).expect("facts");
    let report = |id: &str| {
        let plan = harness_core::plan::Plan::load(&ledger.plan_path()).expect("plan");
        harness_core::status::unit_report(
            &target,
            &ledger,
            &facts,
            &plan,
            &two::unit(tmp.path(), id),
            None,
        )
        .expect("report")
    };
    let unit = two::unit(tmp.path(), "u-caller");
    let first = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(first.green, "{}", describe(&first));
    first
        .store(&ledger.verdict_latest_path("u-caller"))
        .expect("stored");
    two::set_plan(tmp.path(), "pending", "verified", "\"u-callee\"");
    assert!(report("u-caller").fresh_green());

    // The callee's Rust accepted.
    two::write_crate(tmp.path(), "u-callee", "callee_rs", two::CALLEE_RS);
    two::set_plan(tmp.path(), "verified", "verified", "\"u-callee\"");
    let stale = report("u-caller");
    assert_eq!(stale.verdict.stale, ["dependencies"]);
    // In the cockpit's words, and no contradiction marker: the caller is
    // out of date, not in contradiction (the live proof's fourth gap).
    let line = stale.render_line(None);
    assert!(
        line.contains("verdict=green (out of date: a piece it is checked with changed (u-callee))"),
        "{line}"
    );
    assert!(!line.contains("CONTRADICTION"), "{line}");
    assert_eq!(stale.changed_callees, ["u-callee"]);

    // Re-checked: against the callee's Rust, green and fresh.
    let unit = two::unit(tmp.path(), "u-caller");
    let again = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(again.green, "{}", describe(&again));
    let deps = &again.inputs.dependencies;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].kind, DependencyKind::Rust);
    assert!(tmp
        .path()
        .join("migration/units/u-callee/callee_rs/target/release/libcallee_rs.a")
        .exists());
    again
        .store(&ledger.verdict_latest_path("u-caller"))
        .expect("stored");
    assert!(report("u-caller").fresh_green());

    // The callee's Rust edited: out of date again.
    two::write_crate(
        tmp.path(),
        "u-callee",
        "callee_rs",
        &format!("{}// edited\n", two::CALLEE_RS),
    );
    assert_eq!(report("u-caller").verdict.stale, ["dependencies"]);
}

/// The whole program as it stands (docs/BEYOND-LEAVES-DESIGN.md §2, last
/// row): with the callee accepted, the caller's mixed program links both
/// staticlibs and runs like the C. Proof that the callee's Rust is the one
/// linked: an accepted callee that differs from its C only on large inputs
/// (which only the whole program reaches) turns the whole-program check
/// red, while the caller's own differential stays green.
#[test]
fn the_whole_program_links_every_accepted_piece() {
    let tmp = TempDir::new("two-whole");
    let target = two::lay_out(tmp.path());
    two::write_crate(tmp.path(), "u-callee", "callee_rs", two::CALLEE_RS);
    two::set_plan(tmp.path(), "verified", "pending", "\"u-callee\"");
    let unit = two::unit(tmp.path(), "u-caller");
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    assert_eq!(
        verdict
            .checks
            .iter()
            .filter(|c| c.name.starts_with("whole-program:"))
            .count(),
        3
    );

    // The accepted callee off on large inputs only.
    two::write_crate(
        tmp.path(),
        "u-callee",
        "callee_rs",
        "#[no_mangle]\npub extern \"C\" fn callee_mix(a: i32) -> i32 {\n    \
         let r = (a as u32).wrapping_mul(31).wrapping_add(7) as i32;\n    \
         if a >= 1000 { r ^ 1 } else { r }\n}\n",
    );
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    let check = |name: &str| {
        verdict
            .checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name}: {}", describe(&verdict)))
            .passed
    };
    assert!(check("differential-driver"), "{}", describe(&verdict));
    assert!(
        !check("whole-program:sample_text.txt"),
        "{}",
        describe(&verdict)
    );
    assert!(
        check("whole-program:sample_empty"),
        "{}",
        describe(&verdict)
    );
}

/// The import rule (docs/BEYOND-LEAVES-DESIGN.md §3): a Rust that calls a
/// function of the program outside the pieces it depends on fails
/// `capabilities`, by name, and is never linked.
#[test]
fn an_import_of_a_program_function_outside_the_dependencies_fails_capabilities() {
    let tmp = TempDir::new("two-import");
    let target = two::lay_out(tmp.path());
    two::write_crate(
        tmp.path(),
        "u-callee",
        "callee_rs",
        "extern \"C\" {\n    fn caller_sum(n: i32) -> i32;\n}\n\
         #[no_mangle]\npub extern \"C\" fn callee_mix(a: i32) -> i32 {\n    \
         if a == i32::MIN { unsafe { caller_sum(1) } } else {\n        \
         (a as u32).wrapping_mul(31).wrapping_add(7) as i32\n    }\n}\n",
    );
    let unit = two::unit(tmp.path(), "u-callee");
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(!verdict.green);
    let caps = verdict
        .checks
        .iter()
        .find(|c| c.name == "capabilities")
        .expect("capabilities ran");
    assert!(!caps.passed, "{}", describe(&verdict));
    assert_eq!(
        caps.detail,
        "calls caller_sum, which belongs to a piece it does not depend on"
    );
    assert_eq!(
        verdict.checks.last().map(|c| c.name.as_str()),
        Some("capabilities")
    );
}

/// The live proof's second gap: the features ran on the program as it
/// stands, so the caller's verdict records a program digest that folds in
/// the accepted callee's Rust — a change there makes the caller's features
/// behind (`program`), though the caller's own verdict is only out of date
/// for its dependency.
#[test]
fn a_changed_accepted_rust_puts_the_other_pieces_features_behind() {
    use harness_core::features::{Coverage, FeatureSnapshot, FeaturesNow};
    let tmp = TempDir::new("two-features");
    let target = two::lay_out(tmp.path());
    let ledger = harness_core::ledger::Ledger::of(&target);
    // The facts as a scan records them (their hashes), so the program's
    // digest is a digest, not "facts-stale".
    let mut facts = harness_core::Facts::load(&ledger.facts_path()).expect("facts");
    for f in &mut facts.files {
        f.hash = harness_core::hash::file_hash(&tmp.path().join(&f.path)).expect("hash");
    }
    facts.store(&ledger.facts_path()).expect("stored");
    common::write(
        &tmp.path().join("migration/features/features.toml"),
        "schema_version = 1\n\n[[feature]]\nid = \"count\"\nname = \"Count a file\"\n\n\
         [[scenario]]\nfeature = \"count\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\n\
         input = \"sample:text\"\n",
    );
    two::write_crate(tmp.path(), "u-callee", "callee_rs", two::CALLEE_RS);
    two::set_plan(tmp.path(), "verified", "pending", "\"u-callee\"");
    let unit = two::unit(tmp.path(), "u-caller");
    let verdict = CAbiDifferential
        .verify(&target, &unit)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    assert!(
        verdict
            .checks
            .iter()
            .any(|c| c.name == "feature:count/text"),
        "{}",
        describe(&verdict)
    );
    let now =
        || FeaturesNow::compute(&target, &facts, &FeatureSnapshot::load(&target)).expect("a file");
    // Not the C program's digest: the callee's Rust is folded in.
    assert_ne!(verdict.inputs.program, now().program);
    assert_eq!(verdict.inputs.program, now().program_for("u-caller"));
    assert_eq!(
        now().coverage("u-caller", &verdict.inputs),
        Coverage::Current
    );
    // The callee's accepted Rust changed: the caller's features are behind.
    two::write_crate(
        tmp.path(),
        "u-callee",
        "callee_rs",
        &format!("{}// edited\n", two::CALLEE_RS),
    );
    assert_eq!(
        now().coverage("u-caller", &verdict.inputs),
        Coverage::Behind(vec!["program".into()])
    );
}

/// A build that renames the callee's function (lz4's xxhash, 2026-11-27):
/// its test program validates (the object calls the built name), its Rust
/// is judged by the built name — exporting it is green through the whole
/// program, exporting the source's name is a red `symbol-set` — and the
/// caller's Rust that declares the built name goes green.
#[test]
fn a_renamed_piece_is_judged_by_the_names_its_build_has() {
    let tmp = TempDir::new("two-renamed");
    let target = two::lay_out(tmp.path());
    two::rename_callee(tmp.path(), "pending", "pending");
    let callee = two::unit(tmp.path(), "u-callee");
    assert_eq!(callee.symbols, ["callee_mix"]);
    assert_eq!(callee.link_symbols(), ["NS_callee_mix"]);

    // The test program: written with the source's name, through the header.
    let driver = tmp.path().join("migration/units/u-callee/driver.c");
    let v = validate_driver(&target, &callee, &driver).expect("validation runs");
    assert!(
        v.green,
        "{}",
        v.checks
            .iter()
            .map(|c| format!("[{}] {} — {}", c.passed, c.name, c.detail))
            .collect::<Vec<_>>()
            .join("\n")
    );

    // The callee's Rust under the source's name: the link has no such name.
    two::write_crate(tmp.path(), "u-callee", "callee_rs", two::CALLEE_RS);
    let verdict = CAbiDifferential
        .verify(&target, &callee)
        .expect("oracle runs");
    let first = &verdict.checks[0];
    assert_eq!(first.name, "symbol-set", "{}", describe(&verdict));
    assert!(!first.passed, "{}", describe(&verdict));
    assert!(first.detail.contains("NS_callee_mix"), "{}", first.detail);

    // Under the built name: green, whole program included.
    two::write_crate(tmp.path(), "u-callee", "callee_rs", two::CALLEE_RS_RENAMED);
    let verdict = CAbiDifferential
        .verify(&target, &callee)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
    assert!(verdict
        .checks
        .iter()
        .any(|c| c.name == "whole-program:sample_text.txt" && c.passed));

    // The caller declares the callee by its built name.
    two::write_crate(tmp.path(), "u-caller", "caller_rs", two::CALLER_RS_RENAMED);
    let caller = two::unit(tmp.path(), "u-caller");
    let verdict = CAbiDifferential
        .verify(&target, &caller)
        .expect("oracle runs");
    assert!(verdict.green, "{}", describe(&verdict));
}

/// The import rule knows a renamed function by its built name too: a
/// piece that does not depend on the renamed one and imports it under the
/// built name fails `capabilities`, by that name.
#[test]
fn an_import_of_a_renamed_function_outside_the_dependencies_fails_capabilities() {
    let tmp = TempDir::new("two-renamed-import");
    let target = two::lay_out(tmp.path());
    two::rename_callee(tmp.path(), "pending", "pending");
    // The callee's Rust is fine; the caller's plan entry loses its
    // dependency, so its import of the built name is a foreign call.
    let plan = std::fs::read_to_string(tmp.path().join("migration/plan.toml")).expect("plan");
    std::fs::write(
        tmp.path().join("migration/plan.toml"),
        plan.replace("depends_on = [\"u-callee\"]", "depends_on = []"),
    )
    .expect("plan written");
    two::write_crate(tmp.path(), "u-caller", "caller_rs", two::CALLER_RS_RENAMED);
    let caller = two::unit(tmp.path(), "u-caller");
    let verdict = CAbiDifferential
        .verify(&target, &caller)
        .expect("oracle runs");
    let caps = verdict
        .checks
        .iter()
        .find(|c| c.name == "capabilities")
        .expect("capabilities ran");
    assert!(!caps.passed, "{}", describe(&verdict));
    assert_eq!(
        caps.detail,
        "calls NS_callee_mix, which belongs to a piece it does not depend on"
    );
}
