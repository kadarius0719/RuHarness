//! How long one reading of a project's state takes as the project grows:
//! the cockpit's ([`Snapshot::load`], every 2 seconds while a command runs)
//! and the command line's (`harness state status`). Ignored by default; run
//! by name, the command line built first (`cargo build -p harness-cli`):
//!
//! ```text
//! cargo test -p harness-tui --test state_reading_scale -- --ignored --nocapture
//! ```
//!
//! The project is made up: N pieces, one C file each, most depending on one
//! to three earlier pieces (mostly near ones, so chains form), seven in ten
//! accepted with a crate and a fresh green verdict, the last one holding
//! `main`. `RUH_SCALE_SIZES` (e.g. `20,200`) picks the sizes, `RUH_SCALE_DIR`
//! where the projects are written (default: this build's `target/tmp`).
//!
//! `state_reading_of_projects` times the same readings of projects made
//! elsewhere (a mapped tool of N listed files, as `devtools/scale-probe`
//! writes them), release builds alike:
//! `cargo build --release -p harness-cli` then `cargo test --release …`.
//!
//! `dump_state_for_comparison` writes what both readings show of the
//! targets in `RUH_STATE_DUMP_TARGETS` (`:`-separated, each `<folder>` or
//! `<folder>@<tool>`) into
//! `RUH_STATE_DUMP_OUT`, to compare two builds byte for byte.

use harness_core::config::TargetContext;
use harness_core::facts::{FileRecord, RefRecord, SymbolRecord};
use harness_core::ledger::Ledger;
use harness_core::verdict::{Check, VerdictInputs};
use harness_core::{Facts, Plan, Verdict};
use harness_tui::model::Snapshot;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn harness_bin() -> PathBuf {
    harness_core::adopt::testing::adoption_file();
    // `RUH_HARNESS_BIN` names another build's `harness` (an older one kept
    // aside, to time two builds alike).
    let path = std::env::var_os("RUH_HARNESS_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_BIN_EXE_harness-tui")).with_file_name("harness"));
    assert!(
        path.is_file(),
        "{} is missing: build the CLI first (`cargo build -p harness-cli`)",
        path.display()
    );
    path
}

/// A small deterministic generator (no crate for it).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn id(i: usize) -> String {
    format!("u{i:04}")
}

/// Write a made-up project of `n` pieces at `root` (replacing one there).
fn build_project(root: &Path, n: usize) {
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root.join("src")).expect("src");
    std::fs::write(
        root.join("harness.toml"),
        "schema_version = 1\n\n[target]\nname = \"scale\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    )
    .expect("harness.toml");
    harness_core::adopt::testing::adopt(root);
    let mut rng = Lcg(0x5eed ^ n as u64);
    // Who depends on whom.
    let mut deps: Vec<Vec<usize>> = Vec::with_capacity(n);
    for i in 0..n {
        let mut mine: Vec<usize> = Vec::new();
        if i == n - 1 && n > 1 {
            // `main` calls a handful of pieces.
            for k in 1..=5.min(i) {
                mine.push(i - k);
            }
        } else if i > 0 {
            let count = [0, 1, 1, 2, 2, 3][(rng.next() % 6) as usize];
            for _ in 0..count {
                let d = if rng.next() % 10 < 7 {
                    i - 1 - (rng.next() as usize % i.min(8))
                } else {
                    rng.next() as usize % i
                };
                if !mine.contains(&d) {
                    mine.push(d);
                }
            }
        }
        mine.sort_unstable();
        deps.push(mine);
    }
    let accepted: Vec<bool> = (0..n).map(|i| i + 1 < n && rng.next() % 10 < 7).collect();
    // The C, its facts, and the accepted pieces' crates.
    let header = "#ifndef COMMON_H\n#define COMMON_H\nint helper(int x);\n#endif\n";
    std::fs::write(root.join("src/common.h"), header).expect("common.h");
    let mut facts = Facts {
        frontend: "c-tree-sitter".into(),
        ..Facts::default()
    };
    let ledger_dir = root.join("migration");
    for i in 0..n {
        let name = if i == n - 1 {
            "main".to_string()
        } else {
            format!("f{i:04}")
        };
        let rel = format!("src/{}.c", id(i));
        let calls: String = deps[i].iter().map(|&d| format!(" + f{d:04}(x)")).collect();
        let body = if name == "main" {
            format!("#include \"common.h\"\nint main(void) {{ int x = 1; return 0{calls}; }}\n")
        } else {
            format!("#include \"common.h\"\nint {name}(int x) {{ return x{calls}; }}\n")
        };
        std::fs::write(root.join(&rel), &body).expect("c file");
        facts.files.push(FileRecord {
            path: rel.clone(),
            hash: harness_core::hash::file_hash(&root.join(&rel)).expect("hash"),
            includes: vec!["src/common.h".into()],
        });
        facts.symbols.push(SymbolRecord {
            name: name.clone(),
            kind: "function".into(),
            file: rel.clone(),
            visibility: "public".into(),
            signature: if name == "main" {
                "int main(void)".into()
            } else {
                format!("int {name}(int x)")
            },
            span: (2, 2),
        });
        for &d in &deps[i] {
            facts.refs.push(RefRecord {
                from: name.clone(),
                file: rel.clone(),
                to: format!("f{d:04}"),
                refkind: "call".into(),
                resolved: true,
            });
        }
        let unit_dir = ledger_dir.join("units").join(id(i));
        std::fs::create_dir_all(&unit_dir).expect("unit dir");
        std::fs::write(unit_dir.join("driver.c"), "int main(void) { return 0; }\n")
            .expect("driver");
        if accepted[i] {
            let krate = unit_dir.join(format!("{}_rs", id(i)));
            std::fs::create_dir_all(krate.join("src")).expect("crate");
            std::fs::write(
                krate.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{}_rs\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                     [lib]\ncrate-type = [\"staticlib\"]\n",
                    id(i)
                ),
            )
            .expect("Cargo.toml");
            std::fs::write(
                krate.join("src/lib.rs"),
                format!("#[no_mangle]\npub extern \"C\" fn {name}(x: i32) -> i32 {{ x }}\n"),
            )
            .expect("lib.rs");
        }
    }
    facts.files.push(FileRecord {
        path: "src/common.h".into(),
        hash: harness_core::hash::file_hash(&root.join("src/common.h")).expect("hash"),
        includes: Vec::new(),
    });
    facts.files.sort_by(|a, b| a.path.cmp(&b.path));
    facts
        .symbols
        .sort_by(|a, b| (&a.file, &a.name).cmp(&(&b.file, &b.name)));
    facts.store(&ledger_dir.join("facts.jsonl")).expect("facts");
    // The plan: its source hashes taken from the files as written.
    let ctx = TargetContext::open(root, None).expect("target");
    let mut text = String::from("schema_version = 1\ntarget = \"scale\"\n");
    for i in 0..n {
        let rel = format!("src/{}.c", id(i));
        let closure = harness_core::sources::unit_closure(&ctx, &facts, std::slice::from_ref(&rel));
        let source = harness_core::hash::file_set_hash_on_disk(&ctx.root, &closure).expect("hash");
        let sym = if i == n - 1 {
            "main".to_string()
        } else {
            format!("f{i:04}")
        };
        let depends: Vec<String> = deps[i].iter().map(|&d| format!("\"{}\"", id(d))).collect();
        text.push_str(&format!(
            "\n[[unit]]\nid = \"{u}\"\nstatus = \"{status}\"\nfiles = [\"{rel}\"]\n\
             source_hash = \"{source}\"\nsymbols = [\"{sym}\"]\ndepends_on = [{depends}]\n\
             test_strategy = \"\"\ndone_criteria = \"\"\n\n[unit.oracle]\n\
             kind = \"c-abi-differential\"\ndriver = \"migration/units/{u}/driver.c\"\n\
             rust_crate = \"{u}_rs\"\nreplaces = [\"{rel}\"]\n",
            u = id(i),
            status = if accepted[i] { "verified" } else { "pending" },
            depends = depends.join(", "),
        ));
    }
    std::fs::write(ledger_dir.join("plan.toml"), text).expect("plan");
    // The accepted pieces' verdicts: green and fresh, as verify left them.
    let ledger = Ledger::of(&ctx);
    let plan = Plan::load(&ledger.plan_path()).expect("plan reads");
    for (i, unit) in plan.units.iter().enumerate() {
        if !accepted[i] {
            continue;
        }
        let closure = harness_core::sources::unit_closure(&ctx, &facts, &unit.files);
        let krate = ledger.unit_dir(&unit.id).join(format!("{}_rs", unit.id));
        let inputs = VerdictInputs {
            unit_source: harness_core::hash::file_set_hash_on_disk(&ctx.root, &closure)
                .expect("hash"),
            driver: harness_core::hash::file_hash(
                &ctx.root
                    .join(unit.oracle_param_str("driver").expect("driver")),
            )
            .expect("hash"),
            rust_crate: harness_core::hash::unit_crate_file_set_hash(&ctx.root, &krate)
                .expect("hash"),
            replaces: unit.files.clone(),
            dependencies: harness_core::deps::now(
                &ctx,
                &facts,
                &plan,
                unit,
                harness_core::deps::Stand::AsItStands,
            )
            .expect("deps"),
            ..VerdictInputs::default()
        };
        Verdict::new(
            unit.id.clone(),
            inputs,
            vec![Check {
                name: "differential-driver".into(),
                passed: true,
                detail: String::new(),
            }],
        )
        .store(&ledger.verdict_latest_path(&unit.id))
        .expect("verdict");
    }
}

/// The lowest of `runs` timings of `f`.
fn lowest_of(runs: usize, mut f: impl FnMut()) -> Duration {
    (0..runs.max(1))
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed()
        })
        .min()
        .expect("at least one")
}

fn status_run(root: &Path, tool: Option<&str>, json: bool) -> std::process::Output {
    let mut cmd = Command::new(harness_bin());
    if json {
        cmd.arg("--json");
    }
    cmd.args(["state", "status", "--target"]).arg(root);
    if let Some(tool) = tool {
        cmd.args(["--tool", tool]);
    }
    cmd.output().expect("harness runs")
}

/// `<folder>` or `<folder>@<tool>`: a project, and the mapped tool to read.
fn project_and_tool(spec: &str) -> (PathBuf, Option<&str>) {
    match spec.rsplit_once('@') {
        Some((root, tool)) => (PathBuf::from(root), Some(tool)),
        None => (PathBuf::from(spec), None),
    }
}

#[test]
#[ignore = "a measurement: run by name"]
fn state_reading_at_scale() {
    harness_bin();
    let base = std::env::var_os("RUH_SCALE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("state-scale"));
    let sizes: Vec<usize> = std::env::var("RUH_SCALE_SIZES")
        .unwrap_or_else(|_| "20,200,2000".into())
        .split(',')
        .map(|s| s.trim().parse().expect("a size"))
        .collect();
    // How many timings of each (the lowest is given), and whether a project
    // already written at that size is kept (it is the same, made the same).
    let runs: usize = std::env::var("RUH_SCALE_RUNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3);
    let reuse = std::env::var_os("RUH_SCALE_REUSE").is_some();
    println!("pieces | cockpit reading | `harness state status`  (lowest of {runs})");
    for n in sizes {
        let root = base.join(format!("n{n}"));
        if reuse && root.join("migration/plan.toml").is_file() {
            harness_core::adopt::testing::adopt(&root);
        } else {
            let start = Instant::now();
            build_project(&root, n);
            println!("  (n = {n}: project written in {:.3?})", start.elapsed());
        }
        let mut fresh = 0;
        let cockpit = lowest_of(runs, || {
            let snap = Snapshot::load(&root).expect("the cockpit reads it");
            assert_eq!(snap.units.len(), n);
            fresh = snap.units.iter().filter(|u| u.report.fresh_green()).count();
            assert!(fresh > 0 && snap.units.iter().all(|u| !u.report.contradiction));
        });
        let cli = lowest_of(runs, || {
            let out = status_run(&root, None, false);
            assert!(out.status.success(), "{out:?}");
        });
        println!("{n:>6} | {cockpit:>15.3?} | {cli:>15.3?}   ({fresh} fresh green)");
    }
}

/// The same readings of projects made elsewhere (`RUH_SCALE_PROJECTS`,
/// `:`-separated, each `<folder>` or `<folder>@<tool>`: say those
/// `devtools/scale-probe/probe.py --stages-only` writes, a mapped tool of
/// N listed files), each timed `RUH_SCALE_RUNS` times (the lowest given):
/// the cockpit's reading, `state status` and `--json state status`.
#[test]
#[ignore = "a measurement: run by name"]
fn state_reading_of_projects() {
    harness_bin();
    let projects = std::env::var("RUH_SCALE_PROJECTS").expect("set RUH_SCALE_PROJECTS");
    let runs: usize = std::env::var("RUH_SCALE_RUNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3);
    println!(
        "pieces | cockpit reading | `state status` | `--json state status`  (lowest of {runs})"
    );
    for spec in projects.split(':') {
        let (root, tool) = project_and_tool(spec);
        harness_core::adopt::testing::adopt(&root);
        let mut pieces = 0;
        let cockpit = lowest_of(runs, || {
            let snap = Snapshot::open(&root, tool).expect("the cockpit reads it");
            pieces = snap.units.len();
        });
        let plain = lowest_of(runs, || {
            let out = status_run(&root, tool, false);
            assert!(out.status.success(), "{out:?}");
        });
        let json = lowest_of(runs, || {
            let out = status_run(&root, tool, true);
            assert!(out.status.success(), "{out:?}");
        });
        println!("{pieces:>6} | {cockpit:>15.3?} | {plain:>14.3?} | {json:>14.3?}   {spec}");
    }
}

#[test]
#[ignore = "writes what both readings show, for a comparison of two builds"]
fn dump_state_for_comparison() {
    let (Ok(targets), Some(out)) = (
        std::env::var("RUH_STATE_DUMP_TARGETS"),
        std::env::var_os("RUH_STATE_DUMP_OUT").map(PathBuf::from),
    ) else {
        panic!("set RUH_STATE_DUMP_TARGETS and RUH_STATE_DUMP_OUT");
    };
    std::fs::create_dir_all(&out).expect("out");
    for (k, target) in targets.split(':').enumerate() {
        let (root, tool) = project_and_tool(target);
        harness_core::adopt::testing::adopt(&root);
        let cockpit = format!("{:#?}", Snapshot::open(&root, tool));
        std::fs::write(out.join(format!("{k}.cockpit.txt")), cockpit).expect("write");
        for (json, tag) in [(false, "status"), (true, "json")] {
            let run = status_run(&root, tool, json);
            let text = format!(
                "exit: {:?}\n--- stdout\n{}--- stderr\n{}",
                run.status.code(),
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr)
            );
            std::fs::write(out.join(format!("{k}.{tag}.txt")), text).expect("write");
        }
    }
}
