//! `harness demo`: a newcomer's first minute, end to end in a scratch
//! folder — no model, no download. The judge says no to the first piece's
//! wrong Rust (read from its records), the repair turn's right one is
//! accepted, every piece ends in Rust and the program is written beside
//! the demo's folder; every record names the demo's provider. A second
//! demo into the same folder is refused and changes nothing, and no other
//! command reaches the demo's provider by name.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use common::TempDir;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

/// `harness <args>` in `dir`, its list of trusted projects a file in
/// `scratch`.
fn harness(scratch: &Path, dir: &Path, args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .current_dir(dir)
        .args(args)
        .env("RUHARNESS_ADOPTED", scratch.join("adopted.toml"))
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// The `demo:` lines of `stdout`, the ones that vary cut to what does not.
fn demo_lines(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter(|l| l.starts_with("demo:"))
        .map(|l| {
            for fixed in [
                "demo: its test program caught ",
                "demo: turn 1, the judge said no: ",
            ] {
                if l.starts_with(fixed) {
                    return format!("{fixed}…");
                }
            }
            match (l.find("done in "), l.find(". The Rust")) {
                (Some(from), Some(to)) => format!("{}…{}", &l[..from + "done in ".len()], &l[to..]),
                _ => l.to_string(),
            }
        })
        .collect()
}

/// Every file under `dir`: its path, size and time written.
fn snapshot(dir: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut all = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let meta = std::fs::symlink_metadata(e.path()).unwrap();
            if meta.is_dir() {
                todo.push(e.path());
            } else {
                all.push((e.path(), meta.len(), meta.modified().unwrap()));
            }
        }
    }
    all.sort();
    all
}

/// Every `attempt.json` under `units`, read.
fn records(units: &Path) -> Vec<serde_json::Value> {
    let mut found = Vec::new();
    for unit in std::fs::read_dir(units).unwrap().flatten() {
        for kind in ["attempts", "driver-attempts"] {
            let Ok(tries) = std::fs::read_dir(unit.path().join(kind)) else {
                continue;
            };
            for t in tries.flatten() {
                let text = std::fs::read_to_string(t.path().join("attempt.json")).unwrap();
                found.push(serde_json::from_str(&text).unwrap());
            }
        }
    }
    found
}

#[test]
fn the_demo_shows_a_no_then_a_yes_and_ends_with_the_program_in_rust() {
    let scratch = TempDir::new("demo");
    let root = scratch.path();
    let r = harness(root, root, &["demo"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert_eq!(
        demo_lines(&r.stdout),
        [
            "demo: no model is asked here. The test programs and the Rust below were written \
             beforehand;",
            "demo: the judge does not know that, and checks them as it checks a model's.",
            "demo: step 1 of 5: a small C program (4 C files and their headers) is written to \
             ./harness-demo, read, and cut into pieces",
            "demo: step 2 of 5: the first piece, u-mix: its test program, checked against the C",
            "demo: its test program caught …",
            "demo: step 3 of 5: u-mix in Rust. The first answer is WRONG on purpose (it adds 8 \
             where the C adds 7); the second is right",
            "demo: turn 1, the judge said no: …",
            "demo: turn 2: the judge's words went back to the writer, and its second answer \
             passed every check",
            "demo: u-mix is in Rust and accepted",
            "demo: step 4 of 5: the other pieces, then the one that holds main, with `harness \
             run`",
            "demo: step 5 of 5: the whole program, C against Rust, on real inputs; then written \
             out",
            "demo: done in …. The Rust program is in ./harness-demo-rust: `cargo build \
             --release` there builds it.",
            "demo: what you saw: a wrong answer caught, a right one accepted, the program whole \
             at every step.",
            "demo: next, your own C program: `cd` to its folder and run `harness-tui`, or read \
             docs/FIRST-HOUR.md",
        ],
        "{}",
        r.stdout
    );
    // The steps' own lines come between the demo's.
    for own in [
        "plan: execution order: u-mix -> u-fold -> u-twist -> u-main",
        "migrate: turn 2 repair -> green",
        "run: done in ",
        "inputs check: wrote migration/inputs-check.json",
        "export: wrote ",
    ] {
        assert!(r.stdout.contains(own), "{own}: {}", r.stdout);
    }
    // The "no" names a failed check in the cockpit's words, and the input
    // with both outputs, as the judge recorded them.
    let no = r
        .stdout
        .lines()
        .find(|l| l.starts_with("demo: turn 1, the judge said no: "))
        .unwrap();
    assert!(no.contains("\u{201c}same outputs as C\u{201d}"), "{no}");
    assert!(no.contains("case mix(-300) ret=-9293"), "{no}");
    assert!(no.contains("case mix(-300) ret=-9292"), "{no}");
    let caught = r
        .stdout
        .lines()
        .find(|l| l.starts_with("demo: its test program caught "))
        .unwrap();
    assert!(
        caught.contains(" bugs the judge planted in the C"),
        "{caught}"
    );

    let demo = root.join("harness-demo");
    let units = demo.join("migration/units");
    // The first piece: one try of two turns, the first not green.
    let tries = std::fs::read_dir(units.join("u-mix/attempts"))
        .unwrap()
        .flatten()
        .count();
    assert_eq!(tries, 1);
    let mix = records(&units)
        .into_iter()
        .find(|r| r["unit"] == "u-mix" && r.get("stage").is_none())
        .unwrap();
    let turns = mix["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 2, "{mix}");
    assert_ne!(turns[0]["result"], "green", "{mix}");
    assert_eq!(
        (&turns[1]["kind"], &turns[1]["result"], &mix["outcome"]),
        (
            &serde_json::json!("repair"),
            &serde_json::json!("green"),
            &serde_json::json!("green")
        )
    );
    // Every record says who answered: the demo, no model.
    let all = records(&units);
    assert_eq!(all.len(), 7, "four pieces' Rust, three test programs");
    for r in &all {
        assert_eq!(
            (&r["provider"], &r["provider_kind"], &r["model"]),
            (
                &serde_json::json!("demo"),
                &serde_json::json!("demo"),
                &serde_json::json!("written-beforehand")
            ),
            "{r}"
        );
    }
    // Every piece in Rust and accepted.
    let plan = harness_core::Plan::load(&demo.join("migration/plan.toml")).unwrap();
    for id in ["u-mix", "u-fold", "u-twist", "u-main"] {
        assert!(
            matches!(
                plan.unit(id).unwrap().status,
                harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
            ),
            "{id}"
        );
    }
    // The program, written beside it, with its build file.
    let rust = root.join("harness-demo-rust");
    assert!(rust.join("Cargo.toml").is_file());
    assert!(rust.join(".ruharness-export").is_file());

    // Again into the same folder: refused with the way out, nothing changed.
    let before = (snapshot(&demo), snapshot(&rust));
    let again = harness(root, root, &["demo"]);
    assert_eq!(again.code, 1, "{}{}", again.stdout, again.stderr);
    assert!(
        again.stderr.contains(
            "./harness-demo is there already: the demo writes only into new folders, never \
             into or over one that exists"
        ),
        "{}",
        again.stderr
    );
    assert!(
        again.stderr.contains("`harness demo --to <folder>`"),
        "{}",
        again.stderr
    );
    assert!(!again.stdout.contains("demo: step"), "{}", again.stdout);
    assert_eq!((snapshot(&demo), snapshot(&rust)), before);

    // No other command reaches the demo's provider by name.
    let migrate = harness(
        root,
        &demo,
        &["migrate", "u-mix", "--provider", "demo", "--model", "m"],
    );
    assert_eq!(migrate.code, 1, "{}{}", migrate.stdout, migrate.stderr);
    assert!(
        migrate
            .stderr
            .contains("the provider `demo` answers only inside `harness demo`"),
        "{}",
        migrate.stderr
    );
}

/// The program written into a folder that exists beside the demo's is
/// refused before anything is written.
#[test]
fn a_rust_folder_already_there_is_refused_up_front() {
    let scratch = TempDir::new("demo-rust-there");
    let root = scratch.path();
    std::fs::create_dir(root.join("mine-rust")).unwrap();
    let r = harness(root, root, &["demo", "--to", "mine"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains("mine-rust is there already"),
        "{}",
        r.stderr
    );
    assert!(!root.join("mine").exists());
}
