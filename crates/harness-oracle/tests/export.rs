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
    // The facts as a scan records them, each file with its hash: without
    // them the program the features run on reads as changed since the facts.
    let facts_path = root.join("migration/facts.jsonl");
    let mut facts = harness_core::Facts::load(&facts_path).expect("facts");
    for file in &mut facts.files {
        file.hash = harness_core::hash::file_hash(&root.join(&file.path)).expect("hashed");
    }
    facts.store(&facts_path).expect("stored");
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
            "| ✓ | Each piece against its C, with its own test program | 2 of 2 pieces |\n\
             | ✓ | The whole program against the C program | same output on 3 samples and 2 \
             scenarios |\n\
             |   | The whole program on many real inputs | not run since the last change |\n"
        ),
        "{readme}"
    );
    assert!(readme.contains(" UTC.\n"), "{readme}");
    // Nothing worth knowing in these pieces: the section holds only what
    // the translation is and is not.
    assert!(
        readme.contains("## Worth knowing\n\nIt is a faithful translation:"),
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
        harness_oracle::InputsCheck::Done(report) => {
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
        readme.contains("| ✓ | The whole program on many real inputs | ")
            && readme.contains(" runs, all agree |\n"),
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

/// `harness_core::program::crate_digest_of` of `unit`'s accepted crate
/// `name`: the digest the record holds.
fn digest_of(root: &Path, unit: &str, name: &str) -> String {
    let dir = root.join("migration/units").join(unit).join(name);
    harness_core::program::crate_digest_of(&two::unit(root, unit), &dir).expect("digest")
}

/// What the plan only keeps does not stop an export, is not called behind
/// and is not in it: a unit whose file left the project, one whose C other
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
    let with = |units: &[(&str, &str, &str)]| {
        let kept: String = (units.iter())
            .map(|(id, file, symbol)| {
                format!(
                    "[[unit]]\nid = \"{id}\"\nstatus = \"blocked\"\nfiles = [\"{file}\"]\n\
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
        ("u-old_main", "src/two/start.c", "main"),
        ("u-gone", "tests/gone.c", "gone"),
        ("u-held", "src/two/callee.c", "callee_mix"),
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
    let facts_path = root.join("migration/facts.jsonl");
    let mut facts = harness_core::Facts::load(&facts_path).expect("facts");
    let mut own = facts.files[0].clone();
    own.path = "src/two/own.c".into();
    facts.files.push(own);
    facts.store(&facts_path).expect("stored");
    with(&[("u-own", "src/two/own.c", "own")]);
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
