//! `harness export` on the two-piece fixture with its program's start
//! (`u-main`) accepted: the folder's layout, built by cargo alone outside
//! the project and printing what the C program prints; every refusal, with
//! nothing written; a second export into the same folder, a stranger's file
//! left alone and a collision with one refused; the licence files; and a
//! wrong program caught by the check before the hand-over.

mod common;

use common::{two, write, TempDir};
use harness_core::export::{self as ex, Marker, MARKER_FILE};
use harness_core::ledger::Ledger;
use harness_core::traits::OracleStrategy;
use harness_core::{TargetContext, Verdict};
use harness_oracle::{
    export, CAbiDifferential, ExportOutcome, ExportProgress, ExportRequest, Exported,
    ProgramDifferential,
};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Two scenarios: one with an input, one without.
const FEATURES: &str = "schema_version = 1\n\n\
[[feature]]\nid = \"count\"\nname = \"Count a file\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\n\
input = \"sample:text\"\n\n\
[[scenario]]\nfeature = \"count\"\nid = \"no-file\"\nargs = [\"-c\"]\n";

/// Progress nobody reads.
struct Quiet;

impl ExportProgress for Quiet {
    fn message(&mut self, _: &str) {}
}

impl harness_oracle::InputsProgress for Quiet {
    fn message(&mut self, _: &str) {}

    fn runs(&mut self, _: u64, _: u64) {}
}

/// Verify `unit` with `judge` and store its verdict as `verify` does; with
/// `forge_green`, every check is stored as passed (a verdict that missed
/// what the export's own check must catch).
fn verify_and_store(
    root: &Path,
    target: &TargetContext,
    judge: &dyn OracleStrategy,
    unit: &str,
    forge_green: bool,
) {
    let verdict = judge
        .verify(target, &two::unit(root, unit))
        .expect("the judge runs");
    let verdict = if forge_green {
        let mut checks = verdict.checks.clone();
        for check in &mut checks {
            check.passed = true;
        }
        Verdict::new(verdict.unit.clone(), verdict.inputs.clone(), checks)
    } else {
        assert!(verdict.green, "{unit}: {:#?}", verdict.checks);
        verdict
    };
    verdict
        .store(&Ledger::of(target).verdict_latest_path(unit))
        .expect("stored");
}

/// The fixture with both pieces and `u-main` accepted and each one's
/// verdict green and current; `ffi_rs` is the program's door.
fn accepted(root: &Path, ffi_rs: &str, forge_main: bool) -> TargetContext {
    let target = two::lay_out(root);
    two::write_piece_crate(root, "u-callee", "callee_rs", two::CALLEE_RS);
    two::write_piece_crate(root, "u-caller", "caller_rs", two::CALLER_RS);
    two::set_plan_with_main(root, "verified", "verified", "verified");
    write(&root.join("migration/features/features.toml"), FEATURES);
    two::place_main(root, ffi_rs);
    verify_and_store(root, &target, &CAbiDifferential, "u-callee", false);
    verify_and_store(root, &target, &CAbiDifferential, "u-caller", false);
    verify_and_store(root, &target, &ProgramDifferential, "u-main", forge_main);
    target
}

/// Export into `to`, named `name` when given.
fn run(target: &TargetContext, to: &Path, name: Option<&str>) -> ExportOutcome {
    export(target, &ExportRequest { to, name }, &mut Quiet).expect("the export runs")
}

/// The refusal's words.
fn refused(outcome: ExportOutcome) -> String {
    match outcome {
        ExportOutcome::Refused(words) => words,
        other => panic!("not refused: {other:?}"),
    }
}

/// The folder written.
fn written(outcome: ExportOutcome) -> Exported {
    match outcome {
        ExportOutcome::Written(done) => *done,
        other => panic!("not written: {other:?}"),
    }
}

/// Every file under `dir`, relative and sorted, links not followed.
fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).expect("read").flatten() {
            let path = entry.path();
            let t = entry.file_type().expect("type");
            if t.is_dir() {
                stack.push(path);
            } else {
                out.push(
                    path.strip_prefix(dir)
                        .expect("inside")
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    out.sort();
    out
}

/// The exported layout for the fixture, `extra` added (sorted after).
fn layout(extra: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = [
        ".ruharness-export",
        "Cargo.toml",
        "README.md",
        "pieces/callee_rs/Cargo.toml",
        "pieces/callee_rs/src/lib.rs",
        "pieces/caller_rs/Cargo.toml",
        "pieces/caller_rs/src/lib.rs",
        "two/Cargo.toml",
        "two/src/ffi.rs",
        "two/src/logic.rs",
        "two/src/main.rs",
    ]
    .iter()
    .chain(extra)
    .map(|s| s.to_string())
    .collect();
    all.sort();
    all
}

/// A command's exit code and stdout.
fn output(cmd: &mut Command) -> (i32, String) {
    let out = cmd.output().expect("runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

/// The fixture's C program built with `cc` into `dir`.
fn c_program(root: &Path, dir: &Path) -> PathBuf {
    let bin = dir.join("c_two");
    let status = Command::new("cc")
        .arg("-o")
        .arg(&bin)
        .args(["callee.c", "caller.c", "main.c"])
        .current_dir(root.join("src/two"))
        .status()
        .expect("cc runs");
    assert!(status.success());
    bin
}

#[test]
fn a_green_export_its_refusals_and_a_second_export_into_the_same_folder() {
    let tmp = TempDir::new("export");
    let root = tmp.path();
    let target = accepted(root, &two::main_ffi_rs(), false);
    let outside = TempDir::new("export-out");
    let out = outside.path().join("two-rust");

    // The name: main.c does not say it.
    assert_eq!(
        refused(run(&target, &out, None)),
        format!(
            "the program's name is not known: main.c does not say it. Give it with --name, for \
             example --name {}",
            root.file_name().unwrap().to_string_lossy()
        )
    );
    for bad in ["test", "9lives", "a.b", "main"] {
        let words = refused(run(&target, &out, Some(bad)));
        assert!(
            words.ends_with("give another with --name"),
            "{bad}: {words}"
        );
    }
    let words = refused(run(&target, &out, Some("callee-rs")));
    assert!(
        words.contains("is also the name of u-callee's crate"),
        "{words}"
    );
    // The folder: inside the project, a link, not empty without a marker.
    let words = refused(run(&target, &root.join("exported"), Some("two")));
    assert!(words.contains("is inside the project"), "{words}");
    assert!(!root.join("exported").exists());
    let busy = outside.path().join("busy");
    write(&busy.join("mine.txt"), "mine\n");
    let words = refused(run(&target, &busy, Some("two")));
    assert!(
        words.ends_with(
            "is not empty and holds no earlier export: export to an empty folder, or to a new one"
        ),
        "{words}"
    );
    let link = outside.path().join("link");
    std::os::unix::fs::symlink(outside.path().join("elsewhere"), &link).expect("link");
    let words = refused(run(&target, &link, Some("two")));
    assert!(words.contains("is a link"), "{words}");
    assert!(!out.exists(), "a refusal writes nothing");
    let ledger = Ledger::of(&target);
    assert_eq!(ex::load_record(&ledger), None, "a refusal leaves no record");
    assert_eq!(ex::record_state(&target), None);

    // Green: exactly the layout, nothing of the ledger in it.
    let done = written(run(&target, &out, Some("two")));
    assert_eq!(done.name, "two");
    assert_eq!(done.pieces, 2);
    assert_eq!(done.replaced, 0);
    assert_eq!(done.checks.len(), 3, "{:#?}", done.checks);
    assert!(done.checks.iter().all(|c| c.passed));
    assert_eq!(files(&out), layout(&[]));
    let root_str = root.to_string_lossy().into_owned();
    for rel in files(&out) {
        let text = std::fs::read_to_string(out.join(&rel)).expect("text");
        assert!(
            !text.contains(&root_str) && !text.contains("migration/") && !text.contains("units/"),
            "{rel} names the ledger:\n{text}"
        );
    }
    let readme = std::fs::read_to_string(out.join("README.md")).expect("readme");
    assert!(readme.starts_with("# two, as a Rust program\n"), "{readme}");
    assert!(
        readme.contains(
            "| ✓ | Each piece against its C, with its own test program | 2 of 2 pieces, the program's start not counted |\n\
             | ✓ | The whole program against the C program | same output on 3 samples and 2 \
             scenarios |\n\
             |   | The whole program on many real inputs | no report of it is here |\n\
             |   | The project's own tests | no report of them is here |\n"
        ),
        "{readme}"
    );
    assert!(
        readme.contains("\nAs the tool's records stood on 20")
            && readme.contains(" UTC, when this file was written.\n"),
        "{readme}"
    );
    // Nothing worth knowing in these pieces: the section holds only what
    // the translation is and is not.
    assert!(
        readme.contains(
            "## Worth knowing\n\nIt is meant as a faithful translation of the C. \"How far the \
             checks reach\", above, says what was compared with the C and what was found. Inside,"
        ),
        "{readme}"
    );
    assert_eq!(done.worth_knowing, 0);
    assert!(
        readme.contains("No licence file was found in the root of"),
        "{readme}"
    );
    let marker =
        Marker::parse(&std::fs::read(out.join(MARKER_FILE)).expect("marker")).expect("reads");
    assert_eq!(marker.program, "two");
    assert_eq!(marker.program_crate.unit, "u-main");
    let units: Vec<&str> = marker.pieces.iter().map(|p| p.unit.as_str()).collect();
    assert_eq!(units, ["u-callee", "u-caller"]);
    assert!(marker.program_crate.digest.starts_with("blake3:"));
    assert_eq!(
        marker.files,
        layout(&[])
            .into_iter()
            .filter(|f| f != MARKER_FILE)
            .collect::<Vec<_>>()
    );
    // The ledger: the scratch folder, and the export's record.
    assert!(root
        .join("migration/build")
        .join(harness_oracle::EXPORT_BUILD_DIR)
        .is_dir());
    let record = ex::load_record(&ledger).expect("the record");
    assert_eq!(record.schema, ex::RECORD_SCHEMA_NAME);
    assert_eq!(record.schema_version, ex::RECORD_SCHEMA_VERSION);
    assert_eq!(
        record.to,
        out.canonicalize().expect("canonical").to_string_lossy()
    );
    assert_eq!(done.dir, out.canonicalize().expect("canonical"));
    assert_eq!(record.name, "two");
    assert_eq!(record.written_at, marker.written_at);
    assert_eq!(record.files, marker.files.len());
    assert_eq!(record.files, 10);
    assert_eq!(record.program.unit, "u-main");
    assert_eq!(
        record.program.digest,
        digest_of(root, "u-main", "u_main_rs")
    );
    let pieces: Vec<(&str, String)> = record
        .pieces
        .iter()
        .map(|p| (p.unit.as_str(), p.digest.clone()))
        .collect();
    assert_eq!(
        pieces,
        [
            ("u-callee", digest_of(root, "u-callee", "callee_rs")),
            ("u-caller", digest_of(root, "u-caller", "caller_rs")),
        ]
    );
    assert_eq!(
        ex::record_state(&target).map(|(_, s)| s),
        Some(ex::ExportState::Written)
    );

    // Built by cargo alone in the exported folder, quietly (no warning),
    // it prints what the C program prints.
    let built = Command::new("cargo")
        .args(["build", "--release", "--offline"])
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .current_dir(&out)
        .output()
        .expect("cargo runs");
    let said = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{said}");
    assert!(!said.contains("warning"), "{said}");
    let rust = out.join("target/release/two");
    assert!(rust.is_file());
    let input = outside.path().join("input.txt");
    write(&input, "hello, exported world\n");
    let c = c_program(root, outside.path());
    let c_run = output(Command::new(&c).arg("-c").arg(&input));
    let rust_run = output(Command::new(&rust).arg("-c").arg(&input));
    assert_eq!(c_run.0, 0);
    assert!(!c_run.1.is_empty());
    assert_eq!(rust_run, c_run);
    // Cargo's own files are the person's now: not the export's to list.
    std::fs::remove_dir_all(out.join("target")).expect("rm target");
    std::fs::remove_file(out.join("Cargo.lock")).expect("rm lock");

    // A second export: a stranger's file where it would write is refused,
    // one elsewhere is left alone.
    write(&root.join("LICENSE"), "Permission is granted.\n");
    write(&out.join("notes.txt"), "my notes\n");
    write(&out.join("LICENSE"), "someone else's\n");
    let words = refused(run(&target, &out, Some("two")));
    assert!(
        words.contains(
            "holds LICENSE, which this export would write and the earlier export did not"
        ),
        "{words}"
    );
    std::fs::remove_file(out.join("LICENSE")).expect("rm");
    // The real-inputs report, up to date, goes into the README.
    match harness_oracle::inputs_check(&target, 4, &mut Quiet).expect("the check runs") {
        harness_oracle::InputsCheck::Done(report, _) => {
            assert!(report.agrees());
            harness_core::ledger::write_atomic(
                &harness_core::inputs_check::report_path(&Ledger::of(&target)),
                &report.to_bytes().expect("bytes"),
            )
            .expect("written");
        }
        harness_oracle::InputsCheck::Refused(why) => panic!("refused: {why}"),
    }
    let again = written(run(&target, &out, Some("two")));
    assert_eq!(again.replaced, 10);
    assert_eq!(files(&out), layout(&["LICENSE", "notes.txt"]));
    assert_eq!(
        std::fs::read_to_string(out.join("notes.txt")).expect("notes"),
        "my notes\n"
    );
    assert_eq!(
        std::fs::read_to_string(out.join("LICENSE")).expect("licence"),
        "Permission is granted.\n"
    );
    let readme = std::fs::read_to_string(out.join("README.md")).expect("readme");
    assert!(
        readme.contains("beside this README: `LICENSE`.\n"),
        "{readme}"
    );
    assert!(
        readme.contains(
            "| ✓ | The whole program on many real inputs | 4 runs: 4 files, 3 of them the judge's \
             own samples, in 1 form, all agree |\n"
        ),
        "{readme}"
    );
    let marker =
        Marker::parse(&std::fs::read(out.join(MARKER_FILE)).expect("marker")).expect("reads");
    assert!(marker.files.contains(&"LICENSE".to_string()));
    assert!(!marker.files.contains(&"notes.txt".to_string()));
    // The second export's record replaces the first's.
    let record = ex::load_record(&ledger).expect("the record");
    assert_eq!(record.files, 11);
    assert_eq!(record.written_at, marker.written_at);

    // The program's start not accepted; a piece still C.
    let fresh = outside.path().join("fresh");
    two::set_plan_with_main(root, "verified", "verified", "pending");
    assert_eq!(
        refused(run(&target, &fresh, Some("two"))),
        "the program's start is not in Rust yet: u-main is not accepted — run `harness verify \
         u-main` once its Rust is in place, then export again"
    );
    two::set_plan_with_main(root, "verified", "pending", "verified");
    assert_eq!(
        refused(run(&target, &fresh, Some("two"))),
        "u-main moves last: this piece is still C: u-caller; the program can be handed over \
         once every piece and its start are in Rust"
    );
    two::set_plan_with_main(root, "verified", "verified", "verified");
    assert!(matches!(
        run(&target, &fresh, Some("two")),
        ExportOutcome::Written(_)
    ));
    let fresh_canonical = fresh.canonicalize().expect("canonical");
    assert_eq!(
        ex::load_record(&ledger).expect("the record").to,
        fresh_canonical.to_string_lossy()
    );

    // A piece behind: its Rust changed since its last green check.
    write(
        &root.join("migration/units/u-callee/callee_rs/src/lib.rs"),
        &format!("{}\n// changed\n", two::CALLEE_RS),
    );
    // The record says so, before any export.
    assert_eq!(
        ex::record_state(&target).map(|(_, s)| s),
        Some(ex::ExportState::Changed {
            units: vec!["u-callee".to_string()]
        })
    );
    let behind = outside.path().join("behind");
    let words = refused(run(&target, &behind, Some("two")));
    assert!(
        words.starts_with("re-check first: u-callee, u-caller, u-main are behind"),
        "{words}"
    );
    assert!(!behind.exists());
    // A refusal leaves the record as it was.
    assert_eq!(
        ex::load_record(&ledger).expect("the record").to,
        fresh_canonical.to_string_lossy()
    );
    // The folder moved away: gone, said before the change.
    std::fs::rename(&fresh, outside.path().join("moved")).expect("move");
    assert_eq!(
        ex::record_state(&target).map(|(_, s)| s),
        Some(ex::ExportState::Gone)
    );
}

/// A try that was accepted and made the Rust `unit` has in use.
fn accepted_try(ledger: &Ledger, unit: &harness_core::Unit, id: &str, kind: &str, model: &str) {
    let digest = harness_core::attempts::unit_crate_digest(ledger, unit)
        .expect("reads")
        .expect("a crate");
    let record: harness_core::attempts::AttemptRecord = serde_json::from_value(serde_json::json!({
        "schema": "ruharness-attempt", "schema_version": 1, "id": id, "unit": unit.id,
        "provider": kind, "provider_kind": kind, "model": model, "prompt_digest": "",
        "unit_source": "", "driver": "", "toolchain": [], "outcome": "green", "turns": [],
        "candidate_digest": digest, "promoted": true
    }))
    .expect("a record");
    let dir = ledger.unit_dir(&unit.id).join("attempts").join(id);
    std::fs::create_dir_all(&dir).expect("folder");
    record.store(&dir).expect("stored");
}

/// A measure of the program as it stands on one workload, `held` in Rust.
fn measured(target: &TargetContext, held: &[&str]) {
    recorded(target, held, |_| {});
}

/// [`measured`], and what `change` makes of the record before it is stored.
fn recorded(target: &TargetContext, held: &[&str], change: impl Fn(&mut serde_json::Value)) {
    use harness_core::perf::{results, workloads, PERF_LAUNCHER, PERF_RECIPE};
    let ledger = Ledger::of(target);
    let dir = harness_core::perf::perf_dir(&ledger);
    write(
        &dir.join("workloads.toml"),
        "schema_version = 1\n\n[[workload]]\nid = \"usage\"\nargs = [\"-c\"]\n",
    );
    let workloads::WorkloadsState::Ready(list) = workloads::load(&ledger).expect("loads") else {
        panic!("a workload")
    };
    let facts = harness_core::Facts::load(&ledger.facts_path()).expect("facts");
    let units: Vec<serde_json::Value> = held
        .iter()
        .map(|id| {
            let krate = ledger.unit_dir(id).join(id.replace("u-", "") + "_rs");
            let digest = harness_core::hash::unit_crate_file_set_hash(&target.root, &krate);
            serde_json::json!({"id": id, "crate": digest.expect("digest")})
        })
        .collect();
    let runs: Vec<serde_json::Value> = (0..5)
        .map(|_| serde_json::json!({"cpu_us": 9, "end": "exit 2"}))
        .collect();
    let mut program = serde_json::json!({
        "schema": results::RESULTS_SCHEMA, "schema_version": results::RESULTS_SCHEMA_VERSION,
        "c_alone": [],
        "as_it_stands": [{
            "workload": "usage", "outcome": "measured", "short": true, "runs": 5,
            "platform_metrics": results::PLATFORM_METRICS[0],
            "inputs": {
                "workload": workloads::digest(list.get("usage").expect("usage"), None),
                "program": harness_core::features::program_digest_now(target, &facts),
                "program_name": harness_core::features::program_name(&target.config),
                "units": units, "left_out": [],
                "recipe": PERF_RECIPE, "launcher": PERF_LAUNCHER,
                "computer": {"os": "1", "build": "1", "arch": "a", "cpu": "c",
                             "two_kinds": false, "fast_cores": 1},
                "compilers": {"cc": "cc", "rustc": "rustc"}
            },
            "c": runs, "other": runs
        }]
    });
    change(&mut program);
    let program: results::ProgramResults = serde_json::from_value(program).expect("results");
    results::write_program(&results::program_path(&dir), &program).expect("written");
}

/// The section "How far the checks reach", first with hardly a record, then
/// with each one there: the whole of it, as a person reads it.
#[test]
fn the_readme_says_how_far_the_checks_reach() {
    let tmp = TempDir::new("export-reach");
    let outside = TempDir::new("export-reach-out");
    let root = tmp.path();
    let target = accepted(root, &two::main_ffi_rs(), false);
    let ledger = Ledger::of(&target);
    let to = outside.path().join("out");
    let section = |done: &Exported| -> String {
        let readme = std::fs::read_to_string(done.dir.join("README.md")).expect("readme");
        let from = readme.find("## How far the checks reach\n").expect("there");
        let upto = readme.find("## Worth knowing\n").expect("there");
        readme[from..upto].to_string()
    };
    let bare = written(run(&target, &to, Some("two")));
    assert_eq!(
        bare.reaches,
        "how far the checks reach: the judge's 3 samples and 2 scenarios; no report of a check \
         on many real inputs is here. The README says the rest"
    );
    let text = section(&bare);
    for said in [
        "**The real inputs.** No report of the check of the whole program on many real inputs is \
         here.\n",
        "**How much of the C the scenarios run.** Not recorded: no map of it was made (`harness \
         features map` makes one).\n\nWhich of the C's functions run on real inputs is not \
         recorded: \
         `harness inputs check`, in the project's folder, records it.\n",
        "No record of that counts for any piece of this program. Written by a person and never \
         measured: `pieces/callee_rs`, `pieces/caller_rs`.\n",
        "**Speed.** Not measured.\n",
        "- not recorded: 3 (`two`, `pieces/callee_rs`, `pieces/caller_rs`)\n",
    ] {
        assert!(text.contains(said), "not in it: {said}\n---\n{text}");
    }

    // The map, the check on real inputs, who wrote it, and the speed.
    let facts = harness_core::Facts::load(&ledger.facts_path()).expect("facts");
    let harness_core::features::FeatureSnapshot::Valid { features, digest } =
        harness_core::features::FeatureSnapshot::load(&target)
    else {
        panic!("valid")
    };
    struct Silent;
    impl harness_oracle::MapProgress for Silent {
        fn message(&mut self, _: &str) {}

        fn scenario(&mut self, _: &harness_core::features::ScenarioRecord, _: usize, _: usize) {}
    }
    let map = harness_oracle::map_features(&target, &facts, &features, &digest, &mut Silent)
        .expect("maps");
    harness_core::ledger::write_atomic(
        &harness_core::features::map_path(&ledger),
        &map.to_bytes().expect("bytes"),
    )
    .expect("written");
    let harness_oracle::InputsCheck::Done(report, ran_on) =
        harness_oracle::inputs_check(&target, 4, &mut Quiet).expect("the check runs")
    else {
        panic!("it runs")
    };
    // Made just now, and so since the project was adopted: on this computer.
    let day = report.ran_at[..10].to_string();
    harness_core::ledger::write_atomic(
        &harness_core::inputs_check::report_path(&ledger),
        &report.to_bytes().expect("bytes"),
    )
    .expect("written");
    // And which of the C's functions those runs run, as the check records
    // it after that.
    let watched = harness_oracle::watch_real_inputs(&target, &report, &ran_on, &mut Quiet)
        .expect("no error")
        .expect("something ran");
    let watched_path = harness_core::watched::path(&ledger);
    harness_core::ledger::write_atomic(&watched_path, &watched.to_bytes().expect("bytes"))
        .expect("written");
    let plan = harness_core::Plan::load(&ledger.plan_path()).expect("plan");
    let unit = |id: &str| plan.unit(id).expect("unit");
    accepted_try(&ledger, unit("u-callee"), "a1", "external", "model-one");
    accepted_try(&ledger, unit("u-caller"), "a1", "human", "none");
    accepted_try(&ledger, unit("u-main"), "a1", "anthropic", "model-two");
    // One accepted piece was measured as C: not a measure of this program.
    measured(&target, &["u-callee"]);
    let text = section(&written(run(&target, &to, Some("two"))));
    let said = "**Speed.** It was measured beside the C, and the measure does not count for the \
                program as it stands: on 1 workload, 1 piece was measured as C, the program's \
                start not counted. `harness perf show`, in the project's folder, shows the \
                record.\n";
    assert!(text.contains(said), "{text}");
    measured(&target, &["u-caller", "u-callee"]);

    let done = written(run(&target, &to, Some("two")));
    assert_eq!(
        done.reaches,
        "how far the checks reach: the judge's 3 samples and 2 scenarios; on real inputs 4 \
         runs (4 files, 3 of them the judge's own samples, in 1 form of the command), 0 ending \
         with the same error on both sides. The README says the rest"
    );
    assert_eq!(
        section(&done).replace(&day, "2026-12-23"),
        "\
## How far the checks reach

All of this is counted from the tool's own records, as they were when this file was written.

**The runs of the whole program.** 2 scenarios and the judge's three samples were run by the C \
program and by this one, with the same result:

- `two -c sample_text.txt`, about 30 000 bytes of repeated English text
- `two -c sample_rand.bin`, 16 KiB of pseudo-random bytes
- `two -c sample_empty`, an empty file
- `two -c sample_text.txt`
- `two -c`

A way of calling the program that is neither listed here nor among the forms below was not \
compared in any run counted here.

**The real inputs.** 4 runs: 4 files, 3 of them the judge's own samples, in 1 form of the \
command. None ended with the same error on both sides. 5 files were left out by the check's limit \
on files. The pieces' Rust is the same as when this check ran (2026-12-23 UTC; 3 of 3 pieces in Rust); \
the C or the scenarios may have changed since.

| Form (`FILE` is each file in turn) | Runs | Same result | Of those, the same error |
|---|---|---|---|
| `two -c FILE` | 4 | 4 | 0 |

**How much of the C the scenarios run.** Together they ran 3 of the 3 functions in the program's \
C that the tool could watch. Functions that this build leaves out may be among them: the record \
does not tell. Every piece that has functions in its own files had at least one of them run.

Runs on real inputs were watched too, on a copy of the C that notes each function that runs. Of the \
4 runs that `harness inputs check` counted on 2026-12-23 UTC, 4 were chosen for it, on 4 of its 4 \
files, the judge's three samples among them. They were seen to run 3 functions, each of which a \
scenario ran too. The scenarios and these runs together were seen to run 3 functions. Watching tells what the \
C runs, and compares nothing: what was compared on real inputs is told under \"The real inputs\" \
above and under \"The program's start\" below.

**The program's start.** It has no test program of its own: only runs of the whole program \
checked it. When it was last checked, the whole program was run on real inputs too, the judge's \
three samples among them: 9 runs (9 inputs, 1 way): the Rust program and the C program agree on every one.

**The pieces' test programs.** To see whether a test program notices a mistake, the tool plants \
mistakes in the piece's C and counts those it catches. No record of that counts for any piece of \
this program. Written by a person and never measured: `pieces/callee_rs`, `pieces/caller_rs`.

**`unsafe` Rust.** How often the word stands in the code of this folder, comments and texts not \
counted:

- what the pieces do (`logic.rs`, 1 file): none; the tool takes no answer that has it there
- what joins a piece to the others (`ffi.rs`, 1 file): 1
- what the tool writes itself (1 file): 0
- other Rust files (2 files): 1

**Speed.** Measured beside the C on 1 workload, every piece in Rust and the program's start still \
in C. `harness perf show`, in the project's folder, gives the figures.

**Who wrote the Rust.** As the accepted answers are recorded, of the 3 pieces (the program's \
start is one):

- `model-two`: 1. The tool called it.
- `model-one`: 1. Its answers were handed to the tool as files, so the name is the one given with \
them: the tool did not call the model.
- written or changed by a person: 1 (`pieces/caller_rs`)

"
    );
    // The same measure once its workload changed: older than what is there.
    let workloads = harness_core::perf::workloads::workloads_path(&ledger);
    let as_it_was = std::fs::read_to_string(&workloads).expect("workloads");
    write(&workloads, &as_it_was.replace("[\"-c\"]", "[\"-d\"]"));
    // A record that is there and cannot be read is not one that is missing.
    let inputs = harness_core::inputs_check::report_path(&ledger);
    write(&inputs, "{");
    write(&watched_path, "{");
    let done = written(run(&target, &to, Some("two")));
    let text = section(&done);
    for said in [
        "**Speed.** It was measured beside the C, and the measure does not count for the program \
         as it stands: on 1 workload, it is older than what stands today (the workload changed). `harness perf \
         show`, in the project's folder, shows the record.\n",
        "**The real inputs.** There is a record of the check of the whole program on many real \
         inputs, and it could not be read (`migration/inputs-check.json`). Nothing of it is \
         counted here.\n",
        "at least one of them run.\n\nThere is a record of which of the C's functions ran on \
         real inputs, and it could not be read (`migration/features/real-inputs.json`). Nothing \
         of it is counted \
         here; `harness inputs check`, in the project's folder, makes it again.\n",
    ] {
        assert!(text.contains(said), "not in it: {said}\n---\n{text}");
    }
    assert!(
        done.reaches
            .contains("the record of the check on many real inputs could not be read"),
        "{}",
        done.reaches
    );
    // A piece's Rust changed since the check on real inputs: the report is
    // of another program, and none of it is counted. The file that lists the
    // workloads cannot be read.
    write(&workloads, "schema_version = 1\n[[workload]]\n");
    let mut old = report.clone();
    old.pieces.retain(|p| p.unit != "u-callee");
    harness_core::ledger::write_atomic(
        &harness_core::inputs_check::report_path(&ledger),
        &old.to_bytes().expect("bytes"),
    )
    .expect("written");
    let text = section(&written(run(&target, &to, Some("two"))));
    // Of what it came to nothing is told: that was another program.
    assert!(
        text.contains(&format!(
            "on many real inputs: its last result ({day} UTC) is from before 1 piece came into \
             Rust. That result does not count for the program as it stands.\n"
        )) && !text.contains("| Form"),
        "{text}"
    );
    old.counts.different = 1;
    old.counts.identical -= 1;
    harness_core::ledger::write_atomic(
        &harness_core::inputs_check::report_path(&ledger),
        &old.to_bytes().expect("bytes"),
    )
    .expect("written");
    let done = written(run(&target, &to, Some("two")));
    // A finding is, whatever became since.
    let found = format!(
        "on many real inputs: 1 of 4 runs differed (4 files, 3 of them the judge's own samples, in \
         1 form) ({day} UTC; 2 of 3 pieces in Rust); since then 1 piece came into Rust. "
    );
    assert!(section(&done).contains(&found), "{}", section(&done));
    assert!(done.reaches.contains(&found), "{}", done.reaches);
    assert!(
        text.contains(
            "**Speed.** It was measured beside the C, and the measure does not count for the \
             program as it stands: on 1 workload, whether it still holds could not be worked out. \
             The file that lists the workloads, `migration/perf/workloads.toml`, could not be \
             used. `harness perf show`, in the project's folder, shows the record.\n"
        ),
        "{text}"
    );
    // The same file cannot be read at all: that is said, and not that it
    // cannot be used.
    std::fs::remove_file(&workloads).expect("the test's own file");
    std::fs::create_dir(&workloads).expect("a folder in its place");
    let text = section(&written(run(&target, &to, Some("two"))));
    assert!(
        text.contains("`migration/perf/workloads.toml`, could not be read. `harness perf show`"),
        "{text}"
    );
    std::fs::remove_dir(&workloads).expect("the test's own folder");
    // The record itself cannot be read.
    write(&workloads, &as_it_was);
    let program = harness_core::perf::results::program_path(&harness_core::perf::perf_dir(&ledger));
    write(&program, "[]");
    let text = section(&written(run(&target, &to, Some("two"))));
    assert!(
        text.contains(
            "**Speed.** There is a record of it, and what it says is not known: \
             `migration/perf/program.json` could not be used.\n"
        ),
        "{text}"
    );
}

/// A row of the program's record that is no figure, as perf stores one.
fn no_figure(row: &serde_json::Value, workload: &str, outcome: &str) -> serde_json::Value {
    serde_json::json!({
        "workload": workload, "outcome": outcome, "inputs": row["inputs"]
    })
}

/// A difference the speed measure recorded is in the README, however few or
/// many workloads came to a figure; so is every other row of its record.
#[test]
fn the_readme_tells_every_row_of_the_record_of_the_speed() {
    let tmp = TempDir::new("export-speed-rows");
    let outside = TempDir::new("export-speed-rows-out");
    let target = accepted(tmp.path(), &two::main_ffi_rs(), false);
    let to = outside.path().join("out");
    let readme = || {
        written(run(&target, &to, Some("two")));
        std::fs::read_to_string(to.join("README.md")).expect("the README")
    };
    let speed = |readme: &str| {
        let text = &readme[readme.find("**Speed.** ").expect("there")..];
        text[..text.find("\n\n").expect("its end")].to_string()
    };
    let differs = serde_json::json!({
        "stream": "stdout", "c_len": 4, "other_len": 4, "offset": 2,
        "c_end": "exit 0", "other_end": "exit 0"
    });
    let held = ["u-caller", "u-callee"];
    // One workload, and the program printed something else.
    recorded(&target, &held, |program| {
        let mut row = no_figure(&program["as_it_stands"][0], "usage", "behaves-differently");
        row["first_difference"] = differs.clone();
        program["as_it_stands"] = serde_json::json!([row]);
    });
    assert_eq!(
        speed(&readme()),
        "**Speed.** The speed measure, in runs of its own, found a difference: on 1 workload \
         (`usage`), the program behaved differently from the C (this is the program as it stands, \
         its start still in C). `harness perf show`, in the project's folder, shows the record."
    );
    // Beside one that came to a figure: the difference, on a workload taken
    // out since; a run that failed, with an earlier difference kept beside
    // it and a later try; and one the C alone was measured on.
    recorded(&target, &held, |program| {
        let measured = program["as_it_stands"][0].clone();
        let mut different = no_figure(&measured, "odd", "behaves-differently");
        different["first_difference"] = differs.clone();
        let mut failed = no_figure(&measured, "bad", "run-failed: exit");
        failed["failed_run"] = serde_json::json!({"side": "other", "index": 2, "end": "exit 3"});
        failed["found_before"] = differs.clone();
        failed["last_try"] = serde_json::json!({"outcome": "could-not-start"});
        let mut c = no_figure(&measured, "slow", "c-timed-out");
        c["inputs"]["units"] = serde_json::Value::Null;
        c["inputs"]["left_out"] = serde_json::Value::Null;
        c["inputs"]["compilers"] = serde_json::json!({"cc": "cc"});
        program["as_it_stands"] = serde_json::json!([different, measured, failed]);
        program["c_alone"] = serde_json::json!([c]);
    });
    assert_eq!(
        speed(&readme()),
        "**Speed.** Measured beside the C on 1 workload, every piece in Rust and the program's \
         start still in C. `harness perf show`, in the project's folder, gives the figures. The \
         speed measure, in runs of its own, found a difference: on 1 workload (`bad`), a timed run of \
         the program did not end as its first run did, which had ended as the C's had (exit 3) \
         (this is older than what stands today: the workload is gone or its input cannot be read); \
         on 1 workload (`odd`), the program behaved differently from the C (this is older than \
         what stands today: the workload is gone or its input cannot be read). An earlier speed \
         measure found, on 1 workload (`bad`), that the program behaved differently from the C. \
         The record keeps that as not cleared by a later one, and does not tell which Rust it was. \
         Of the workloads above, a later try came to no measure: on 1 workload, the program could \
         not be started. On 1 workload, the record holds a row of the C alone and none of the \
         program as it stands."
    );
}

/// The file of the piece `id` alone in the record of the speed, its rows made
/// by `rows` from one that came to a figure.
fn piece_file(
    target: &TargetContext,
    id: &str,
    rows: impl Fn(&serde_json::Value) -> serde_json::Value,
) {
    use harness_core::perf::results;
    let ledger = Ledger::of(target);
    let dir = harness_core::perf::perf_dir(&ledger);
    let krate = ledger.unit_dir(id).join(id.replace("u-", "") + "_rs");
    let digest = harness_core::hash::unit_crate_file_set_hash(&target.root, &krate);
    let program = std::fs::read_to_string(results::program_path(&dir)).expect("the program's");
    let program: serde_json::Value = serde_json::from_str(&program).expect("JSON");
    let mut row = program["as_it_stands"][0].clone();
    let inputs = row["inputs"].as_object_mut().expect("inputs");
    inputs.remove("units");
    inputs.remove("left_out");
    inputs.insert(
        "crates".into(),
        serde_json::json!([{"id": id, "digest": digest.expect("digest")}]),
    );
    let plan = harness_core::Plan::load(&ledger.plan_path()).expect("plan");
    let replaces = plan.unit(id).expect("unit").oracle_param_list("replaces");
    inputs.insert("replaces".into(), serde_json::json!(replaces));
    let file: results::UnitResults = serde_json::from_value(serde_json::json!({
        "schema": results::RESULTS_SCHEMA, "schema_version": results::RESULTS_SCHEMA_VERSION,
        "unit": id, "rows": rows(&row)
    }))
    .expect("results");
    results::write_unit(&results::unit_path(&dir, id), &file).expect("written");
}

/// What was measured of single pieces is in the README, each row of each file
/// of it, and never as the program: a difference found in one is told there,
/// under "Worth knowing" and on the line the export ends with.
#[test]
fn the_readme_tells_every_row_of_the_speed_of_single_pieces() {
    let tmp = TempDir::new("export-speed-pieces");
    let outside = TempDir::new("export-speed-pieces-out");
    let target = accepted(tmp.path(), &two::main_ffi_rs(), false);
    let to = outside.path().join("out");
    let made = || {
        let done = written(run(&target, &to, Some("two")));
        let readme = std::fs::read_to_string(to.join("README.md")).expect("the README");
        let from = readme.find("**Speed.** ").expect("there");
        let upto = readme.find("\n\n**Who wrote").expect("its end");
        let speed = readme[from..upto].to_string();
        (speed, readme, done.reaches)
    };
    let found = "that section tells of it";
    let differs = serde_json::json!({
        "stream": "stdout", "c_len": 4, "other_len": 4, "offset": 2,
        "c_end": "exit 0", "other_end": "exit 0"
    });
    // One piece alone was measured, and it printed something else.
    recorded(&target, &["u-caller", "u-callee"], |_| {});
    piece_file(&target, "u-caller", |row| {
        let mut row = no_figure(row, "usage", "behaves-differently");
        row["first_difference"] = differs.clone();
        serde_json::json!([row])
    });
    let program = harness_core::perf::results::program_path(&harness_core::perf::perf_dir(
        &Ledger::of(&target),
    ));
    let measured = std::fs::read(&program).expect("the program's");
    std::fs::remove_file(&program).expect("the test's own file");
    let (speed, readme, line) = made();
    assert_eq!(
        speed,
        "**Speed.** The program as it stands was not measured beside the C. The next paragraph \
         is on the speed of single pieces.\n\n\
         **The speed of single pieces.** One piece was in Rust each time, and the rest of the \
         program in C: that is not the program as it stands. The record holds 1 such measure, of \
         one piece on one workload:\n\n\
         - 1 found a difference (`pieces/caller_rs` on the workload `usage`): the program behaved \
         differently from the C (this is the piece as it stands)\n\n\
         `harness perf show`, in the project's folder, shows them."
    );
    assert!(readme.contains(found), "{readme}");
    assert!(
        line.contains("the speed measure found a difference on 1 workload, with a single piece"),
        "{line}"
    );
    // Fewer than two pieces to measure: no row of the program, one of the C.
    std::fs::write(&program, &measured).expect("put back");
    recorded(&target, &["u-caller", "u-callee"], |program| {
        let mut c = no_figure(&program["as_it_stands"][0], "usage", "c-timed-out");
        c["inputs"]["units"] = serde_json::Value::Null;
        c["inputs"]["left_out"] = serde_json::Value::Null;
        c["inputs"]["compilers"] = serde_json::json!({"cc": "cc"});
        program["c_alone"] = serde_json::json!([c]);
    });
    piece_file(&target, "u-caller", |row| serde_json::json!([row]));
    recorded(&target, &["u-caller", "u-callee"], |program| {
        let mut c = no_figure(&program["as_it_stands"][0], "usage", "c-timed-out");
        c["inputs"]["units"] = serde_json::Value::Null;
        c["inputs"]["left_out"] = serde_json::Value::Null;
        c["inputs"]["compilers"] = serde_json::json!({"cc": "cc"});
        program["c_alone"] = serde_json::json!([c]);
        program["as_it_stands"] = serde_json::json!([]);
    });
    let (speed, readme, line) = made();
    assert_eq!(
        speed,
        "**Speed.** The program as it stands was not measured beside the C: on 1 workload, the \
         record holds a row of the C alone. `harness perf show`, in the project's folder, shows \
         the record. The next paragraph is on the speed of single pieces.\n\n\
         **The speed of single pieces.** One piece was in Rust each time, and the rest of the \
         program in C: that is not the program as it stands. The record holds 1 such measure, of \
         one piece on one workload:\n\n\
         - 1, of 1 piece, came to a figure (this is the piece as it stands)\n\n\
         `harness perf show`, in the project's folder, shows them."
    );
    assert!(!readme.contains(found), "{readme}");
    assert!(!line.contains("speed"), "{line}");
    // Both measured: a piece on a workload taken out since, with an earlier
    // difference kept beside it; one whose Rust changed; one no longer a piece
    // of the plan; and a file that cannot be used.
    recorded(&target, &["u-caller", "u-callee"], |_| {});
    piece_file(&target, "u-caller", |row| {
        let mut gone = row.clone();
        gone["workload"] = "gone".into();
        gone["found_before"] = differs.clone();
        serde_json::json!([row, gone])
    });
    piece_file(&target, "u-callee", |row| {
        let mut row = no_figure(row, "usage", "too-short");
        row["inputs"]["crates"][0]["digest"] = format!("blake3:{}", "0".repeat(64)).into();
        serde_json::json!([row])
    });
    let units = harness_core::perf::perf_dir(&Ledger::of(&target)).join("units");
    let text = std::fs::read_to_string(units.join("u-caller.json")).expect("the file");
    write(
        &units.join("u-old.json"),
        &text.replace("\"unit\": \"u-caller\"", "\"unit\": \"u-old\""),
    );
    write(&units.join("u-torn.json"), "{");
    let (speed, readme, line) = made();
    assert_eq!(
        speed,
        "**Speed.** Measured beside the C on 1 workload, every piece in Rust and the program's \
         start still in C. `harness perf show`, in the project's folder, gives the figures. The \
         next paragraph is on the speed of single pieces.\n\n\
         **The speed of single pieces.** One piece was in Rust each time, and the rest of the \
         program in C: that is not the program as it stands. The record holds 5 such measures, \
         each of one piece on one workload:\n\n\
         - 1, of 1 piece, came to a figure (this is the piece as it stands)\n\
         - 2, of 1 piece, came to a figure (this is older than what stands today: the program has \
         no such piece)\n\
         - 1, of 1 piece, came to a figure (this is older than what stands today: the workload is \
         gone or its input cannot be read)\n\
         - 1, of 1 piece, came to no figure: the runs were too short to time (this is older than \
         what stands today: the Rust changed)\n\n\
         There is more of the record, and what it says is not known: \
         `migration/perf/units/u-torn.json` could not be used. An earlier speed measure found, \
         with `pieces/caller_rs` on the workload `gone`, `migration/perf/units/u-old.json` on the \
         workload `gone`, that the program behaved differently from the C. The record keeps that \
         as not cleared by a later one, and does not tell which Rust it was. `harness perf show`, \
         in the project's folder, shows them."
    );
    assert!(readme.contains(found), "{readme}");
    assert!(
        line.contains("an earlier speed measure found a difference on 1 workload, with a single"),
        "{line}"
    );
}

/// The Rust in use passed its check, and another check, with other C, once saw
/// it do otherwise from run to run: that is told, and what was seen of other
/// Rust is not. A damaged note beside it is named, and hides nothing.
#[test]
fn the_readme_tells_what_a_check_saw_vary_of_the_rust_in_use() {
    let tmp = TempDir::new("export-varied");
    let outside = TempDir::new("export-varied-out");
    let target = accepted(tmp.path(), &two::main_ffi_rs(), false);
    let ledger = Ledger::of(&target);
    let to = outside.path().join("out");
    let dir = ledger.unit_dir("u-main").join("u_main_rs/src");
    let text = |name: &str| std::fs::read_to_string(dir.join(name)).expect("the file");
    let list = ledger.rust_found_to_vary_path("u-main");
    let line = |files: &str| {
        serde_json::json!({
            "files": files, "inputs": "blake3:other", "check": "differential-driver",
            "detail": "2 of 5 runs did not match the C", "on": "2026-12-20"
        })
        .to_string()
            + "\n"
    };
    let files = harness_core::rust_varied::files_digest(&text("logic.rs"), &text("ffi.rs"));
    write(&list, &(line("blake3:another") + &line(&files)));
    let done = written(run(&target, &to, Some("two")));
    let readme = std::fs::read_to_string(to.join("README.md")).expect("the README");
    assert!(
        readme.contains(
            "saw this:\n\n- `two`, on 2026-12-20 UTC: `2 of 5 runs did not match the \
             C`\n\n"
        ),
        "{readme}"
    );
    assert_eq!(readme.matches("on 2026-12-20").count(), 1, "{readme}");
    assert!(readme.contains("that section tells of it"), "{readme}");
    assert!(
        done.reaches
            .contains("another check saw the Rust of 1 piece do otherwise on some of its runs"),
        "{}",
        done.reaches
    );
    let note = ledger.rust_not_ended_dir("u-main").join("0123.json");
    write(&note, "{");
    let damaged = written(run(&target, &to, Some("two")));
    let readme = std::fs::read_to_string(to.join("README.md")).expect("the README");
    assert!(
        readme.contains(
            "saw this:\n\n- `two`, on 2026-12-20 UTC: `2 of 5 runs did not match the C`\n\n\
             What else an earlier check may have seen is not known: \
             `migration/units/u-main/rust-not-ended/0123.json` could not be read.\n\n"
        ),
        "{readme}"
    );
    assert!(readme.contains("that section tells of it"), "{readme}");
    assert_eq!(damaged.reaches, done.reaches);
}

/// The start's last check runs a scenario's form on real inputs whether or not
/// the scenario itself could be compared: the README says so while the check is
/// of today's scenarios.
#[test]
fn the_readme_says_which_forms_the_starts_check_ran() {
    let tmp = TempDir::new("export-start-forms");
    let outside = TempDir::new("export-start-forms-out");
    let target = accepted(tmp.path(), &two::main_ffi_rs(), false);
    // As if its own sample had not been compared.
    let path = Ledger::of(&target).verdict_latest_path("u-main");
    let verdict = Verdict::load(&path).expect("the verdict");
    let mut checks = verdict.checks.clone();
    checks.retain(|c| c.name != "feature:count/text");
    assert_eq!(checks.len() + 1, verdict.checks.len());
    (Verdict::new(verdict.unit.clone(), verdict.inputs.clone(), checks).store(&path))
        .expect("stored");
    let to = outside.path().join("out");
    written(run(&target, &to, Some("two")));
    let readme = std::fs::read_to_string(to.join("README.md")).expect("the README");
    let said = "Described, and not compared with the C:\n\n\
                - `two -c sample_text.txt`: no check of it is recorded for the program as it \
                stands; this form of the command was run on real inputs when the program's start \
                was last checked\n\n";
    assert!(readme.contains(said), "{readme}");
    assert!(!readme.contains("may have run others"), "{readme}");
}

/// Of an answer the tool did not ask a model for, the README does not say
/// that it did: neither of one written beforehand, nor of one kept from an
/// earlier run, nor of one whose record names a kind this tool does not know.
#[test]
fn the_readme_says_the_tool_called_a_model_only_when_it_did() {
    let tmp = TempDir::new("export-asked");
    let outside = TempDir::new("export-asked-out");
    let target = accepted(tmp.path(), &two::main_ffi_rs(), false);
    let ledger = Ledger::of(&target);
    let plan = harness_core::Plan::load(&ledger.plan_path()).expect("plan");
    for (unit, kind, model) in [
        ("u-main", "demo", "written-beforehand"),
        ("u-callee", "replay", "model-one"),
        ("u-caller", "someday", "model-two"),
    ] {
        accepted_try(&ledger, plan.unit(unit).expect("unit"), "a1", kind, model);
    }
    written(run(&target, &outside.path().join("out"), Some("two")));
    let readme = std::fs::read_to_string(outside.path().join("out/README.md")).expect("the README");
    let who = &readme[readme.find("**Who wrote the Rust.**").expect("there")..];
    let who = &who[..who.find("\n\n## ").expect("its end")];
    assert_eq!(
        who,
        "**Who wrote the Rust.** As the accepted answers are recorded, of the 3 pieces (the \
         program's start is one):\n\n\
         - `written-beforehand`: 1. What it gave was written beforehand for the demonstration: no \
         model was asked.\n\
         - `model-one`: 1. An answer kept from an earlier run was used again: how it was first \
         asked is not recorded.\n\
         - `model-two`: 1. How it was asked is not recorded."
    );
}

/// `harness_core::program::crate_digest_of` of `unit`'s accepted crate
/// `name`: the digest the record holds.
fn digest_of(root: &Path, unit: &str, name: &str) -> String {
    let dir = root.join("migration/units").join(unit).join(name);
    harness_core::program::crate_digest_of(&two::unit(root, unit), &dir).expect("digest")
}

/// What the plan only keeps does not stop an export, is not called behind
/// and is not in it: a unit whose file left the project, one whose C two other
/// pieces hold now, and one that held `main` before its file was renamed,
/// though it stands first in the plan. One set aside whose C is still its
/// own is a piece that is still C, and the export is refused.
#[test]
fn an_export_passes_over_the_units_that_are_no_piece() {
    let tmp = TempDir::new("export-no-piece");
    let root = tmp.path();
    let target = accepted(root, &two::main_ffi_rs(), false);
    let outside = TempDir::new("export-no-piece-out");
    let out = outside.path().join("two-rust");
    let plan_path = root.join("migration/plan.toml");
    let plan = std::fs::read_to_string(&plan_path).expect("plan");
    let first = plan.find("[[unit]]").expect("a unit");
    let with = |units: &[(&str, &[&str], &str)]| {
        let kept: String = (units.iter())
            .map(|(id, files, symbol)| {
                format!(
                    "[[unit]]\nid = \"{id}\"\nstatus = \"blocked\"\nfiles = {files:?}\n\
                     symbols = [\"{symbol}\"]\n\n"
                )
            })
            .collect();
        write(
            &plan_path,
            &format!("{}{kept}{}", &plan[..first], &plan[first..]),
        );
    };
    with(&[
        ("u-old_main", &["src/two/start.c"], "main"),
        ("u-gone", &["tests/gone.c"], "gone"),
        (
            "u-held",
            &["src/two/callee.c", "src/two/caller.c"],
            "callee_mix",
        ),
    ]);
    let done = written(run(&target, &out, Some("two")));
    assert_eq!(done.pieces, 2);
    assert_eq!(files(&out), layout(&[]));
    assert_eq!(done.attention, Vec::new());
    let readme = std::fs::read_to_string(out.join("README.md")).expect("README");
    for id in ["u-old_main", "u-gone", "u-held"] {
        assert!(!readme.contains(id), "{readme}");
    }

    // Set aside, its C still its own.
    write(&root.join("src/two/own.c"), "int own(void) { return 1; }\n");
    two::scanned(root, &[("src/two/own.c", "own", "int own(void)")]);
    with(&[("u-own", &["src/two/own.c"], "own")]);
    let words = refused(run(&target, &out, Some("two")));
    assert!(
        words.contains("u-main moves last: this piece is still C: u-own"),
        "{words}"
    );
}

#[test]
fn a_wrong_program_fails_the_check_and_writes_nothing() {
    let tmp = TempDir::new("export-wrong");
    let root = tmp.path();
    let target = accepted(root, &two::main_ffi_rs_wrong(), true);
    let outside = TempDir::new("export-wrong-out");
    let out = outside.path().join("two-rust");
    match run(&target, &out, Some("two")) {
        ExportOutcome::Failed(failed) => {
            assert_eq!(
                failed.words,
                "the exported program does not behave like the C program on the judge's \
                 samples, so nothing was written"
            );
            let text = failed
                .checks
                .iter()
                .find(|c| c.name == "whole-program:sample_text.txt")
                .expect("the text sample");
            assert!(!text.passed);
            assert!(text.detail.starts_with("outputs differ"), "{}", text.detail);
        }
        other => panic!("not failed: {other:?}"),
    }
    assert!(!out.exists());
    assert_eq!(
        ex::load_record(&Ledger::of(&target)),
        None,
        "a failed comparison leaves no record"
    );
}
