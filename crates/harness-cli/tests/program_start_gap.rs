//! A program whose `main` the scan cannot read (the cJSON cold run of
//! 2026-12-14: `int CJSON_CDECL main(void)` was found by no one, and the
//! program could never have been finished, silently). Here `main` is made
//! by a function-like macro, `int NAMED(main)(void)`, which the scanner
//! leaves unread on purpose. The project map compiles each file and knows
//! better: `scan` says which functions the compiler made that the scan did
//! not find, `plan` and `state status` say no piece holds the program's
//! start. Warnings only: the exit codes and the other pieces are unchanged.
//! Nothing is said for a library tool or a program whose `main` is read.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A scratch folder removed when the test ends — passed or failed.
struct Tmp(PathBuf);

impl std::ops::Deref for Tmp {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        common::remove_unless_failed(std::slice::from_ref(&self.0));
    }
}

/// A fresh scratch folder named after `tag`.
fn tmp(tag: &str) -> Tmp {
    let dir = std::env::temp_dir().join(format!(
        "harness-cli-start-gap-{tag}-{}-{}",
        std::process::id(),
        harness_core::hash::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Tmp(dir.canonicalize().unwrap())
}

/// One run of the harness binary.
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

/// Run the harness binary with `args`.
fn harness(args: &[&str]) -> Run {
    let file = harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .env(harness_core::adopt::ADOPTED_ENV, file)
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Write `text` at `rel` under `root`.
fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The macro that makes a name the scanner does not read.
const NAMED: &str = "#define NAMED(x) x\n";

/// A project of three tools, each a folder of its own, mapped by the real
/// `project map` (which compiles every file): `t-test`, a program whose
/// `main` is macro-made, beside a helper and a file of seven macro-made
/// functions; `t-ok`, a program written plainly; `l-lib`, a library.
fn project(tag: &str) -> Tmp {
    let root = tmp(tag);
    put(
        &root,
        "src/t/test.c",
        &format!("{NAMED}int helper(void);\nint NAMED(main)(void)\n{{\n    return helper();\n}}\n"),
    );
    put(&root, "src/t/helper.c", "int helper(void) { return 0; }\n");
    let seven: String = (1..=7)
        .map(|k| format!("int NAMED(f{k})(void) {{ return {k}; }}\n"))
        .collect();
    put(&root, "src/t/seven.c", &format!("{NAMED}{seven}"));
    put(&root, "src/ok/ok.c", "int main(void) { return 0; }\n");
    put(
        &root,
        "src/lib/lib.c",
        &format!("{NAMED}int lib_add(int a, int b) {{ return a + b; }}\n"),
    );
    for (id, dir) in [
        ("t-test", "src/t"),
        ("t-ok", "src/ok"),
        ("l-lib", "src/lib"),
    ] {
        put(
            &root,
            &format!("migration/tools/{id}/harness.toml"),
            &format!("schema_version = 1\n[target]\nname = \"{id}\"\nsource_dir = \"{dir}\"\n"),
        );
    }
    let run = harness(&["project", "map", "--target", root.to_str().unwrap()]);
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    root
}

/// The lines of `stdout` that start with `prefix`.
fn lines<'a>(stdout: &'a str, prefix: &str) -> Vec<&'a str> {
    stdout.lines().filter(|l| l.starts_with(prefix)).collect()
}

/// The events of a `--json` run's stdout of kind `k`.
fn events(stdout: &str, k: &str) -> Vec<serde_json::Value> {
    stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|e| e["k"] == k)
        .collect()
}

/// The sentence for `src/t/test.c`.
const GAP: &str = "no piece holds the program's start: the map says src/t/test.c defines main, \
                   but the scan found no definition of it — the harness could not read how it is \
                   written there; the other pieces can still move, but the program cannot be \
                   finished until this is fixed";

#[test]
fn an_unread_main_is_said_at_scan_plan_and_status() {
    let root = project("gap");
    let target = root.to_str().unwrap();
    let tool = ["--target", target, "--tool", "t-test"];
    let with = |cmd: &[&str]| -> Vec<String> {
        cmd.iter()
            .chain(tool.iter())
            .map(|s| s.to_string())
            .collect()
    };
    let run_with = |cmd: &[&str]| {
        let args = with(cmd);
        harness(&args.iter().map(String::as_str).collect::<Vec<_>>())
    };

    // The scan: one bounded line per file the compiler disagrees with.
    let scan = run_with(&["scan"]);
    assert_eq!(scan.code, 0, "{}{}", scan.stdout, scan.stderr);
    assert_eq!(
        lines(&scan.stdout, "scan: src/t/"),
        [
            "scan: src/t/seven.c: the compiler made 7 functions the scan did not find: f1, f2, \
             f3, f4, f5 and 2 more — code in them will not get a piece",
            "scan: src/t/test.c: the compiler made 1 function the scan did not find: main — \
             code in it will not get a piece",
        ],
        "{}",
        scan.stdout
    );

    // The plan: the warning once, the other pieces still planned, exit 0.
    let plan = run_with(&["plan"]);
    assert_eq!(plan.code, 0, "{}{}", plan.stdout, plan.stderr);
    assert_eq!(
        lines(&plan.stdout, "plan: no piece"),
        [format!("plan: {GAP}")],
        "{}",
        plan.stdout
    );
    let plan_text = std::fs::read_to_string(root.join("migration/tools/t-test/plan.toml")).unwrap();
    assert!(plan_text.contains("\"helper\""), "{plan_text}");
    assert!(!plan_text.contains("\"main\""), "{plan_text}");

    // The status: the same sentence, once, exit 0.
    let status = run_with(&["state", "status"]);
    assert_eq!(status.code, 0, "{}{}", status.stdout, status.stderr);
    assert_eq!(
        lines(&status.stdout, "status: no piece"),
        [format!("status: {GAP}")],
        "{}",
        status.stdout
    );

    // The events: each line is a message, and its own event besides.
    let mut json = vec!["--json".to_string()];
    json.extend(with(&["scan"]));
    let scan = harness(&json.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(scan.code, 0, "{}{}", scan.stdout, scan.stderr);
    let missed = events(&scan.stdout, "scan-missed");
    assert_eq!(missed.len(), 2, "{}", scan.stdout);
    assert_eq!(missed[1]["file"], "src/t/test.c");
    assert_eq!(missed[1]["functions"], serde_json::json!(["main"]));
    assert_eq!(missed[0]["functions"].as_array().unwrap().len(), 7);
    for cmd in [vec!["plan"], vec!["state", "status"]] {
        let mut json = vec!["--json".to_string()];
        json.extend(with(&cmd));
        let run = harness(&json.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(run.code, 0, "{cmd:?}: {}{}", run.stdout, run.stderr);
        let gap = events(&run.stdout, "no-program-start");
        assert_eq!(gap.len(), 1, "{cmd:?}: {}", run.stdout);
        assert_eq!(gap[0]["files"], serde_json::json!(["src/t/test.c"]));
        assert_eq!(gap[0]["words"], GAP);
        assert!(
            events(&run.stdout, "message")
                .iter()
                .any(|m| m["text"].as_str().is_some_and(|t| t.ends_with(GAP))),
            "{cmd:?}: {}",
            run.stdout
        );
    }

    // Without the map (a project set up before it): the program tool's
    // kind still says it, without a file.
    std::fs::remove_file(root.join("migration/map/project-map.json")).unwrap();
    let plan = run_with(&["plan"]);
    assert_eq!(plan.code, 0, "{}{}", plan.stdout, plan.stderr);
    assert_eq!(
        lines(&plan.stdout, "plan: no piece"),
        [
            "plan: no piece holds the program's start: this tool is a program, but the scan \
             found no definition of main — the harness could not read how it is written; the \
             other pieces can still move, but the program cannot be finished until this is fixed"
        ],
        "{}",
        plan.stdout
    );
    let scan = run_with(&["scan"]);
    assert_eq!(scan.code, 0, "{}{}", scan.stdout, scan.stderr);
    assert!(
        lines(&scan.stdout, "scan: src/").is_empty(),
        "{}",
        scan.stdout
    );
}

#[test]
fn nothing_is_said_for_a_library_or_a_main_that_is_read() {
    let root = project("quiet");
    let target = root.to_str().unwrap();
    for id in ["t-ok", "l-lib"] {
        for cmd in [vec!["scan"], vec!["plan"], vec!["state", "status"]] {
            let mut args = vec!["--json"];
            args.extend(cmd.iter().copied());
            args.extend(["--target", target, "--tool", id]);
            let run = harness(&args);
            assert_eq!(run.code, 0, "{id} {cmd:?}: {}{}", run.stdout, run.stderr);
            assert!(
                events(&run.stdout, "no-program-start").is_empty()
                    && events(&run.stdout, "scan-missed").is_empty()
                    && !run.stdout.contains("no piece holds")
                    && !run.stdout.contains("the compiler made"),
                "{id} {cmd:?}: {}",
                run.stdout
            );
        }
    }
    // The library stays quiet without the map too.
    std::fs::remove_file(root.join("migration/map/project-map.json")).unwrap();
    let run = harness(&["plan", "--target", target, "--tool", "l-lib"]);
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    assert!(!run.stdout.contains("no piece holds"), "{}", run.stdout);
}
