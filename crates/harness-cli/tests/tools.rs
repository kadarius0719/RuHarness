//! Mapped tools through the binary (docs/PROJECT-MAP-DESIGN.md §3.7): the
//! lookup order of `--target` and `--tool`, every ledger path of a tool
//! under `migration/tools/<id>/`, one `sync-runtime` block per tool, and a
//! file-list target read by every command (tests/file_list.rs runs them in
//! full).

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

fn tmp(tag: &str) -> Tmp {
    let dir = std::env::temp_dir().join(format!(
        "harness-cli-tools-{tag}-{}-{}",
        std::process::id(),
        harness_core::hash::random_hex(4)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Tmp(dir.canonicalize().unwrap())
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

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

fn folder_toml(name: &str, source_dir: &str) -> String {
    format!("schema_version = 1\n[target]\nname = \"{name}\"\nsource_dir = \"{source_dir}\"\n")
}

/// A project of two programs, `src/a` and `src/b`, each mapped as a tool
/// whose `harness.toml` is the folder form over its own folder.
fn project(tag: &str) -> Tmp {
    let root = tmp(tag);
    for (dir, body) in [
        ("src/a", "int a_twice(int x) { return 2 * x; }\n"),
        ("src/b", "int b_plus(int x) { return x + 1; }\n"),
    ] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
        let name = dir.rsplit('/').next().unwrap();
        std::fs::write(root.join(dir).join(format!("{name}.c")), body).unwrap();
    }
    for (id, dir) in [("t-a", "src/a"), ("t-b", "src/b")] {
        let tool = harness_core::config::tool_dir(&root, id);
        std::fs::create_dir_all(&tool).unwrap();
        std::fs::write(tool.join("harness.toml"), folder_toml(id, dir)).unwrap();
    }
    root
}

#[test]
fn the_lookup_order_and_every_ledger_path_of_a_tool() {
    let root = project("lookup");
    let target = root.to_str().unwrap();
    // Two tools, no --tool: refused, both named (and no adoption asked: a
    // migration/ of hand-written tools holds no results).
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains("2 mapped tools") && r.stderr.contains("t-a, t-b"),
        "{}",
        r.stderr
    );
    // A bad id: a usage error, in one sentence.
    let r = harness(&["scan", "--target", target, "--tool", "T-A"]);
    assert_eq!(r.code, 2, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("is not a tool id"), "{}", r.stderr);
    let r = harness(&["scan", "--target", target, "--tool", "t-c"]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(r.stderr.contains("no mapped tool t-c"), "{}", r.stderr);
    // --tool t-a: its ledger, and only its.
    for cmd in ["scan", "plan"] {
        let r = harness(&[cmd, "--target", target, "--tool", "t-a"]);
        assert_eq!(r.code, 0, "{cmd}: {}\n{}", r.stdout, r.stderr);
    }
    let a = root.join("migration/tools/t-a");
    assert!(a.join("facts.jsonl").is_file());
    assert!(a.join("plan.toml").is_file());
    assert!(!root.join("migration/facts.jsonl").exists());
    assert!(!root.join("migration/plan.toml").exists());
    let facts = std::fs::read_to_string(a.join("facts.jsonl")).unwrap();
    assert!(facts.contains("src/a/a.c") && !facts.contains("src/b/b.c"));
    // The detectors write under the tool's ledger too.
    let r = harness(&["detect", "--target", target, "--tool", "t-a"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(a.join("observer").is_dir());
    assert!(!root.join("migration/observer").exists());
    // `features init` and `perf init` write in the tool's ledger.
    for args in [["features", "init"], ["perf", "init"]] {
        let r = harness(&[args[0], args[1], "--target", target, "--tool", "t-a"]);
        assert_eq!(r.code, 0, "{args:?}: {}\n{}", r.stdout, r.stderr);
    }
    assert!(a.join("features/features.toml").is_file());
    assert!(a.join("perf/workloads.toml").is_file());
    assert!(!root.join("migration/features").exists());
    assert!(!root.join("migration/perf").exists());
    // Everything the tool's commands wrote lies under its folder (the
    // root's migration/ holds the token, its ignore rules, the lock-free
    // tools/ and nothing else).
    let mut top: Vec<String> = std::fs::read_dir(root.join("migration"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    top.sort();
    assert_eq!(
        top,
        [".gitignore", ".ruharness-adopted", "tools"],
        "{top:?}"
    );

    // Only one tool left: opened without --tool.
    std::fs::remove_dir_all(root.join("migration/tools/t-b")).unwrap();
    let r = harness(&["state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    // A root harness.toml wins without --tool: its ledger is migration/.
    std::fs::write(root.join("harness.toml"), folder_toml("whole", "src")).unwrap();
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(root.join("migration/facts.jsonl").is_file());
    // ...and --tool still opens the tool, never the root file.
    let before = std::fs::read(a.join("facts.jsonl")).unwrap();
    std::fs::write(root.join("src/a/a2.c"), "int a_more(void) { return 3; }\n").unwrap();
    let r = harness(&["scan", "--target", target, "--tool", "t-a"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let after = std::fs::read_to_string(a.join("facts.jsonl")).unwrap();
    assert_ne!(before, after.as_bytes());
    assert!(after.contains("src/a/a2.c") && !after.contains("src/b/b.c"));
}

/// `harness` with `stdin` piped in.
fn harness_in(args: &[&str], stdin: &str) -> Run {
    use std::io::Write;
    let file = harness_core::adopt::testing::adoption_file();
    let mut child = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .env(harness_core::adopt::ADOPTED_ENV, file)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn harness");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Every command that takes `--tool` opens the tool's ledger with it,
/// through the binary: without it a project of two tools is refused; with
/// it the command reaches its own work (or its own reason) in that tool's
/// ledger, and its next-step hints spell `--tool` so they open it again.
#[test]
fn every_tool_command_opens_the_tool_it_names() {
    let root = project("commands");
    let target = root.to_str().unwrap();
    let a = root.join("migration/tools/t-a");
    let edit = root.join("edit");
    std::fs::create_dir_all(edit.join("src")).unwrap();
    let edit = edit.to_str().unwrap();
    let with_tool = |args: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        v.extend(["--target", target, "--tool", "t-a"].map(String::from));
        v
    };
    let run = |args: &[String]| harness(&args.iter().map(String::as_str).collect::<Vec<_>>());
    // Before a scan: each reaches the tool's ledger and says to scan it.
    // The test stands elsewhere, so each hint names the folder too.
    let detect = format!("run `harness detect --tool t-a --target {target}` first");
    let cases: [(&[&str], &str); 4] = [
        (&["review", "f-x", "--uphold-dismiss"], detect.as_str()),
        (
            &["migrate", "u-x", "--allow-unsandboxed"],
            "migration/tools/t-a",
        ),
        (
            &["override", "u-x", edit, "--allow-unsandboxed"],
            "migration/tools/t-a",
        ),
        (
            &["promote", "u-x", "a-1", "--allow-unsandboxed"],
            "migration/tools/t-a",
        ),
    ];
    for (args, says) in cases {
        let r = harness(&[args, &["--target", target]].concat());
        assert_eq!(r.code, 1, "{args:?} without --tool: {}", r.stderr);
        assert!(
            r.stderr.contains("2 mapped tools"),
            "{args:?}: {}",
            r.stderr
        );
        let r = run(&with_tool(args));
        assert_eq!(r.code, 1, "{args:?}: {}\n{}", r.stdout, r.stderr);
        assert!(
            r.stderr.contains(says) && !r.stderr.contains("mapped tools"),
            "{args:?}: {}",
            r.stderr
        );
    }
    // perf show before anything: the starter's command carries --tool.
    let r = run(&with_tool(&["perf", "show", "--no-check"]));
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("write your workloads file first — harness perf init --tool t-a"),
        "{}",
        r.stdout
    );
    // features save and perf save write the tool's files, named by its path.
    let features = "schema_version = 1\n";
    let r = harness_in(
        &with_tool(&["features", "save", "--expect", "none", "--bytes", "19"])
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        features,
    );
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("features: saved migration/tools/t-a/features/features.toml"),
        "{}",
        r.stdout
    );
    assert!(a.join("features/features.toml").is_file());
    let r = harness_in(
        &with_tool(&["perf", "save", "--expect", "none", "--bytes", "19"])
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        features,
    );
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(a.join("perf/workloads.toml").is_file());
    assert!(!root.join("migration/features").exists() && !root.join("migration/perf").exists());
    // perf show: the workloads file it names is the tool's.
    let r = run(&with_tool(&["perf", "show", "--no-check"]));
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("add a [[workload]] to migration/tools/t-a/perf/workloads.toml"),
        "{}",
        r.stdout
    );
    // A features file with an error is named by the tool's path.
    let bad = "schema_version = 1\nnope = 1\n";
    let expect = harness_core::hash::bytes_hash(features.as_bytes());
    let bytes = bad.len().to_string();
    let r = harness_in(
        &with_tool(&["features", "save", "--expect", &expect, "--bytes", &bytes])
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        bad,
    );
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr
            .contains("error: migration/tools/t-a/features/features.toml:"),
        "{}",
        r.stderr
    );
}

/// Each refusal a person meets on a tool is one plain sentence that names
/// the thing and the next step, spelled for the tool: no facts yet, a unit
/// with no oracle, a features file with an error or with no scenario; and
/// `sync-runtime` says "updated" only when it wrote.
#[test]
fn a_tools_refusals_name_the_next_step() {
    let root = project("sentences");
    let t = root.to_str().unwrap();
    let on_tool = |args: &[&str]| {
        let mut v: Vec<&str> = args.to_vec();
        v.extend(["--target", t, "--tool", "t-a"]);
        harness(&v)
    };
    // No facts yet: the scan to run, once, never the file system's error.
    let r = on_tool(&["sync-runtime"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert_eq!(
        r.stderr.trim_end(),
        format!("error: there are no facts yet: run `harness scan --tool t-a --target {t}` first")
    );
    assert_eq!(on_tool(&["scan"]).code, 0);
    assert_eq!(on_tool(&["plan"]).code, 0);
    // Written once; the second run writes nothing and says so.
    let r = on_tool(&["sync-runtime"]);
    assert!(r.stdout.ends_with("AGENTS.md updated\n"), "{}", r.stdout);
    let r = on_tool(&["sync-runtime"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .ends_with("AGENTS.md was already up to date; nothing written\n"),
        "{}",
        r.stdout
    );
    // A unit with no oracle: the command that writes its driver.
    let plan = std::fs::read_to_string(root.join("migration/tools/t-a/plan.toml")).unwrap();
    let unit = plan
        .lines()
        .find_map(|l| l.strip_prefix("id = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap();
    // Migrate names the stage that was skipped, and the command spelled
    // for this tool (cockpit design §9.4).
    // No "invalid plan:" (the plan is fine), and the person's own --model
    // repeated (fix pass, item 9).
    let r = on_tool(&[
        "migrate",
        unit,
        "--allow-unsandboxed",
        "--model",
        "my-model",
    ]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert_eq!(
        r.stderr.trim_end(),
        format!(
            "error: {unit} has no test program yet: make one first (`harness gen-driver {unit} \
             --tool t-a --target {t} --model my-model`, or Make the test program in the cockpit)"
        )
    );
    let r = on_tool(&["verify", unit, "--allow-unsandboxed"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "piece `{unit}` has no test program yet, so nothing can check it; make one: \
             `harness gen-driver {unit} --tool t-a --target {t} --provider <name> --model \
             <model>`"
        )),
        "{}",
        r.stderr
    );
    // A features file with no scenario: where to add one.
    assert_eq!(on_tool(&["features", "init"]).code, 0);
    let r = on_tool(&["features", "map", "--allow-unsandboxed"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "your features file has no scenario to map: add a [[scenario]] to \
             migration/tools/t-a/features/features.toml"
        ),
        "{}",
        r.stderr
    );
    // A features file with an error: verify names the tool's own file.
    std::fs::write(
        root.join("migration/tools/t-a/features/features.toml"),
        "bogus = 3\n",
    )
    .unwrap();
    let r = on_tool(&["verify", unit, "--allow-unsandboxed"]);
    assert!(
        r.stdout.contains(
            "verify: your features file has an error — no feature scenario runs \
             (migration/tools/t-a/features/features.toml: unknown key \"bogus\""
        ),
        "{}{}",
        r.stdout,
        r.stderr
    );
}

/// The cJSON cold run (2026-12-14): the first piece not yet verified holds
/// the program's start, so the plan's next line is about it — never to
/// write a test program `gen-driver` refuses — and so is `verify`. With its
/// judge off it cannot move: the line says so and how to turn it on, rather
/// than name a translation that would be refused.
#[test]
fn the_next_step_for_the_piece_holding_the_start_is_to_translate_it() {
    let root = tmp("next-main");
    std::fs::create_dir_all(root.join("src/m")).unwrap();
    std::fs::write(
        root.join("src/m/main.c"),
        "#include <stdio.h>\nint main(void) { puts(\"hi\"); return 0; }\n",
    )
    .unwrap();
    let tool = harness_core::config::tool_dir(&root, "t-m");
    std::fs::create_dir_all(&tool).unwrap();
    std::fs::write(tool.join("harness.toml"), folder_toml("t-m", "src/m")).unwrap();
    let target = root.to_str().unwrap();
    let r = harness(&["scan", "--target", target, "--tool", "t-m"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = harness(&["plan", "--target", target, "--tool", "t-m"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let line = r
        .stdout
        .lines()
        .find(|l| l.starts_with("plan: next, "))
        .unwrap_or_else(|| panic!("no next line: {}", r.stdout));
    assert!(
        line.starts_with("plan: next, no piece can move now — u-")
            && line.ends_with(
                ": cannot move yet: it is judged as the whole program, and the whole-program \
                 check is not configured for this target (add [oracle.whole_program] args = \
                 [...] to migration/tools/t-m/harness.toml)"
            ),
        "{line}"
    );
    assert!(!r.stdout.contains("gen-driver"), "{}", r.stdout);
    let unit = line
        .strip_prefix("plan: next, no piece can move now — ")
        .and_then(|rest| rest.split(':').next())
        .unwrap();
    let r = harness(&[
        "verify",
        unit,
        "--target",
        target,
        "--tool",
        "t-m",
        "--allow-unsandboxed",
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains("holds the program's start")
            && r.stderr
                .contains(&format!("`harness migrate {unit} --tool t-m"))
            && !r.stderr.contains("gen-driver"),
        "{}",
        r.stderr
    );
}

/// The small silences of the newcomer's walk: `project --help` gives the
/// order; scan and plan end with the next step (spelled with the tool);
/// `state status` says which tool it read when it picked the only one.
#[test]
fn the_person_is_told_the_order_the_next_step_and_the_tool_read() {
    let r = harness(&["project", "--help"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for step in [
        "1. harness project map",
        "migration/map/config.toml",
        "harness project ask --build",
        "4. harness project ask",
        "5. harness project accept <ID>",
        "6. harness scan --tool <ID>",
    ] {
        assert!(r.stdout.contains(step), "{step}: {}", r.stdout);
    }

    let root = project("next-step");
    let target = root.to_str().unwrap();
    let r = harness(&["scan", "--target", target, "--tool", "t-a"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("scan: next, cut the code into units: `harness plan --tool t-a"),
        "{}",
        r.stdout
    );
    let r = harness(&["plan", "--target", target, "--tool", "t-a"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("plan: next, move u-a: `harness run --tool t-a --target ")
            && r.stdout.contains(
                " --provider <name> --model <model>`, or alone: `harness gen-driver u-a --tool \
                 t-a --target "
            )
            && r.stdout.contains(" --provider <name> --model <model>`"),
        "{}",
        r.stdout
    );

    // Two tools: status needs --tool, and with it says nothing of a pick.
    let r = harness(&["state", "status", "--target", target, "--tool", "t-a"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        !r.stdout.contains("the project's only mapped tool"),
        "{}",
        r.stdout
    );
    std::fs::remove_dir_all(root.join("migration/tools/t-b")).unwrap();
    let r = harness(&["state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.starts_with(
            "status: reading tool t-a, the project's only mapped tool (its ledger is \
             migration/tools/t-a)"
        ),
        "{}",
        r.stdout
    );
}

/// A compiler that does not know the flag which takes the project's folder
/// out of `__FILE__` (gcc before 8, clang before 10; here a stand-in that
/// refuses it): the C is built without it, and the test program's writer is
/// told to keep `__FILE__` out of what is printed.
#[test]
fn an_older_compiler_keeps_full_paths_and_the_question_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let root = project("older-cc");
    let target = root.to_str().unwrap();
    std::fs::write(
        harness_core::config::tool_dir(&root, "t-a").join("harness.toml"),
        folder_toml("t-a", "src/a")
            + "\n[oracle]\nallowlist = [\"cc\", \"cargo\", \"rustc\", \"nm\"]\n",
    )
    .unwrap();
    harness_core::adopt::testing::adopt(&*root);
    std::fs::write(
        root.join("src/a/a.c"),
        "#include <stdio.h>\nint a_twice(int x) {\n\
         \x20 if (x > 9) fprintf(stderr, \"%s\\n\", __FILE__);\n  return 2 * x;\n}\n",
    )
    .unwrap();
    for cmd in ["scan", "plan"] {
        let r = harness(&[cmd, "--target", target, "--tool", "t-a"]);
        assert_eq!(r.code, 0, "{cmd}: {}\n{}", r.stdout, r.stderr);
    }
    // A `cc` found before the computer's: `script`, then the real one.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let stand_in = |tag: &str, script: &str| {
        let bin = tmp(tag);
        let cc = bin.join("cc");
        std::fs::write(&cc, format!("#!/bin/sh\n{script}exec /usr/bin/cc \"$@\"\n")).unwrap();
        std::fs::set_permissions(&cc, std::fs::Permissions::from_mode(0o755)).unwrap();
        let first = std::iter::once(bin.to_path_buf());
        let path = std::env::join_paths(first.chain(std::env::split_paths(&path))).unwrap();
        (bin, path)
    };
    let run = |path: &std::ffi::OsStr, model: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["gen-driver", "u-a", "--target", target, "--tool", "t-a"])
            .args(["--model", model])
            .env("PATH", path)
            .env(
                harness_core::adopt::ADOPTED_ENV,
                harness_core::adopt::testing::adoption_file(),
            )
            .output()
            .expect("spawn harness");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let asked = |path: &std::ffi::OsStr, model: &str| {
        let said = run(path, model);
        let traces = root.join("migration/tools/t-a/units/u-a/driver-traces");
        let requests = std::fs::read_dir(&traces).unwrap_or_else(|e| panic!("{e}: {said}"));
        let text = requests
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .find(|t| t.contains(&format!("\"{model}\"")));
        text.unwrap_or_else(|| panic!("no request: {said}"))
    };
    let new = asked(&path, "with-the-flag");
    assert!(
        new.contains("__FILE__ in src/a/a.c stands for \\\"src/a/a.c\\\" as the judge"),
        "{new}"
    );
    let leave_out = "Leave out every call that makes the unit print a message holding __FILE__";
    let (_bin, old) = stand_in(
        "older-cc-bin",
        "for a in \"$@\"; do case \"$a\" in -fmacro-prefix-map=*)\n\
         echo \"cc: error: unrecognized command line option '$a'\" >&2; exit 1;; esac; done\n",
    );
    let old = asked(&old, "without-the-flag");
    assert!(old.contains(leave_out), "{old}");

    // One that takes the flag and does nothing with it: the full path is in
    // the build, so that is what is said, and never which one.
    let (_bin, deaf_path) = stand_in(
        "deaf-cc-bin",
        "n=$#; i=0; while [ $i -lt $n ]; do a=$1; shift; i=$((i+1))\n\
         case \"$a\" in -fmacro-prefix-map=*) ;; *) set -- \"$@\" \"$a\";; esac; done\n",
    );
    let deaf = asked(&deaf_path, "deaf-to-the-flag");
    assert!(deaf.contains(leave_out), "{deaf}");
    assert!(!deaf.contains("stands for \\\"src/a/a.c"), "{deaf}");
    let here = root.canonicalize().unwrap();
    assert!(!deaf.contains(here.to_str().unwrap()), "{deaf}");
    // An answer that prints it all the same passes against the C itself, and
    // no Rust could match it: it is refused, and the next question says why.
    let traces = root.join("migration/tools/t-a/units/u-a/driver-traces");
    let request = (std::fs::read_dir(&traces)
        .unwrap()
        .map(|e| e.unwrap().path()))
    .find(|p| {
        let text = std::fs::read_to_string(p).unwrap();
        p.to_str().unwrap().ends_with(".request.json") && text.contains("\"deaf-to-the-flag\"")
    })
    .unwrap();
    let driver = "driver.c\n```c\n#include <stdio.h>\nint a_twice(int x);\n\
                  int main(void) {\n  for (int i = 0; i < 12; i++) printf(\"%d\\n\", a_twice(i));\n  \
                  return 0;\n}\n```\nRUHARNESS_END_OF_OUTPUT\n";
    let reply = serde_json::json!({
        "text": driver, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    let to = request.to_str().unwrap().replace(".request.", ".response.");
    std::fs::write(to, reply.to_string()).unwrap();
    let said = run(&deaf_path, "deaf-to-the-flag");
    assert!(said.contains("awaiting response"), "{said}");
    let next = (std::fs::read_dir(&traces)
        .unwrap()
        .map(|e| e.unwrap().path()))
    .map(|p| std::fs::read_to_string(p).unwrap())
    .find(|t| t.contains("holds the project's folder on this computer, on stderr at line 1"));
    let next = next.expect("the next question says why");
    assert!(
        next.contains("Remove what prints it, and keep the rest"),
        "{next}"
    );
    assert!(!next.contains(here.to_str().unwrap()), "{next}");

    // One that fails with and without the flag has said nothing of it.
    let (_bin, broken) = stand_in(
        "broken-cc-bin",
        "case \"$*\" in *\" -E -x c /dev/null\") echo 'cc: no licence today' >&2; exit 1;; esac\n\
         case \"$*\" in \"-E -x c /dev/null\") echo 'cc: no licence today' >&2; exit 1;; esac\n",
    );
    let said = run(&broken, "broken");
    assert!(
        said.contains("the C compiler does not work here") && said.contains("no licence today"),
        "{said}"
    );
    // Nor has one that is stopped from outside, though it takes the line
    // without the flag.
    let (_bin, stopped) = stand_in(
        "stopped-cc-bin",
        "case \"$*\" in \"-fmacro-prefix-map=/ruharness/= -E -x c /dev/null\") kill -9 $$;; esac\n",
    );
    let said = run(&stopped, "stopped");
    assert!(
        said.contains("the C compiler does not work here") && said.contains("it was stopped"),
        "{said}"
    );
    // Stopped once and then well: asked once more, it takes the flag.
    let (_bin, once) = stand_in(
        "once-cc-bin",
        "case \"$*\" in \"-fmacro-prefix-map=/ruharness/= -E -x c /dev/null\")\n\
         mkdir \"${0%/*}/once\" 2>/dev/null && kill -9 $$;; esac\n",
    );
    let text = asked(&once, "stopped-once");
    assert!(_bin.join("once").exists(), "never stopped: {text}");
    assert!(
        text.contains("__FILE__ in src/a/a.c stands for \\\"src/a/a.c\\\" as the judge"),
        "{text}"
    );

    // C that does not compile without its full path: the refusal before any
    // question names the setting, after the compiler's word; with it, the
    // question is asked.
    std::fs::write(
        root.join("src/a/a.c"),
        "#ifndef AGAIN\n#define AGAIN\n#define PASTE(a, b) a##b\n#include PASTE(__FI, LE__)\n\
         #else\nint a_twice(int x) { return 2 * x; }\n#endif\n",
    )
    .unwrap();
    for cmd in ["scan", "plan"] {
        let r = harness(&[cmd, "--target", target, "--tool", "t-a"]);
        assert_eq!(r.code, 0, "{cmd}: {}\n{}", r.stdout, r.stderr);
    }
    let said = run(&path, "pasted");
    let line = "If the C names itself with __FILE__ in a way the tool did not see, try \
                full_file_paths = true under [oracle] in migration/tools/t-a/harness.toml";
    let (error, way_on) = (said.find("file not found"), said.find(line));
    assert!(error.is_some() && error < way_on, "{said}");
    let config = harness_core::config::tool_dir(&root, "t-a").join("harness.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text + "full_file_paths = true\n").unwrap();
    let said = run(&path, "pasted-full");
    assert!(said.contains("awaiting response"), "{said}");
}

/// `gen-driver` through the hand-off: the awaiting line names the envelope
/// and `--model`; a reply that is not the envelope is refused saying what
/// to write; a driver being checked prints a progress line first (the check
/// takes tens of seconds on a real project).
#[test]
fn gen_driver_names_the_envelope_and_says_while_it_checks() {
    let root = project("gen-driver");
    let target = root.to_str().unwrap();
    for cmd in ["scan", "plan"] {
        let r = harness(&[cmd, "--target", target, "--tool", "t-a"]);
        assert_eq!(r.code, 0, "{cmd}: {}\n{}", r.stdout, r.stderr);
    }
    let plan = std::fs::read_to_string(root.join("migration/tools/t-a/plan.toml")).unwrap();
    let unit = plan
        .lines()
        .find_map(|l| l.strip_prefix("id = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or_else(|| panic!("no unit: {plan}"))
        .to_string();
    let args = [
        "gen-driver",
        unit.as_str(),
        "--target",
        target,
        "--tool",
        "t-a",
        "--allow-unsandboxed",
    ];
    let r = harness(&args);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "as the envelope {{\"text\": <the reply>, \"input_tokens\": 0, \"output_tokens\": \
             0, \"stop_reason\": \"end_turn\"}} (the model's reply as its \"text\"; the harness \
             sets no limit on the reply's length here: the request's \
             `max_tokens_if_called_directly` is only for a model the harness calls itself), then re-run: harness gen-driver {unit} --target="
        )) && r.stderr.contains(
            "(the answer is recorded as `claude-sonnet-5`'s; if another model or a person \
             answers, first run it with --model naming who answers: that writes the request \
             to answer)"
        ),
        "{}",
        r.stderr
    );
    let traces = root.join(format!("migration/tools/t-a/units/{unit}/driver-traces"));
    let request = std::fs::read_dir(&traces)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".request.json"))
        .expect("a request");
    let response = PathBuf::from(
        request
            .to_string_lossy()
            .replace(".request.json", ".response.json"),
    );
    // The bare reply, without the envelope: refused, saying what to write.
    let driver = "driver.c\n```c\nint main(void) { return 0; }\n```\nRUHARNESS_END_OF_OUTPUT\n";
    std::fs::write(&response, driver).unwrap();
    let r = harness(&args);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(
            "the response file must hold the envelope {\"text\": <the reply>, \
             \"input_tokens\": 0, \"output_tokens\": 0, \"stop_reason\": \"end_turn\"}: write \
             the model's reply as its \"text\""
        ),
        "{}",
        r.stderr
    );
    // In the envelope: read, and checked (a driver that calls nothing is
    // red), with the progress line before the check.
    let envelope = serde_json::json!({
        "text": driver, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn",
    });
    std::fs::write(&response, envelope.to_string()).unwrap();
    let r = harness(&args);
    assert!(
        r.stdout.contains(
            "gen-driver: checking the driver against the original C (it is built and run \
             several times; this can take a minute) …"
        ),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
}

/// `gen-driver --requester=chat` (the cockpit's Make the test program,
/// docs/COCKPIT-WRAPPER-DESIGN.md §9.4): its hand-off is posed under
/// `driver-traces/chat/`, the `awaiting` event names its key and keeps the
/// label; `--answer FILE --answer-key KEY` files the answer and resumes the
/// attempt, which is labelled `chat`; an answer to a key it does not wait
/// on is refused, and one without `--requester` is refused by clap.
#[test]
fn gen_driver_asked_in_chat_is_answered_through_the_cli() {
    let root = project("gen-driver-chat");
    let target = root.to_str().unwrap();
    for cmd in ["scan", "plan"] {
        let r = harness(&[cmd, "--target", target, "--tool", "t-a"]);
        assert_eq!(r.code, 0, "{cmd}: {}\n{}", r.stdout, r.stderr);
    }
    let plan = std::fs::read_to_string(root.join("migration/tools/t-a/plan.toml")).unwrap();
    let unit = plan
        .lines()
        .find_map(|l| l.strip_prefix("id = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or_else(|| panic!("no unit: {plan}"))
        .to_string();
    let run = |extra: &[&str]| {
        let mut args = vec![
            "--json",
            "gen-driver",
            unit.as_str(),
            "--target",
            target,
            "--tool",
            "t-a",
            "--allow-unsandboxed",
            "--provider=external",
            "--model=claude-chat-test",
            "--requester=chat",
        ];
        args.extend_from_slice(extra);
        harness(&args)
    };
    let events = |r: &Run| -> Vec<serde_json::Value> {
        r.stdout
            .lines()
            .chain(r.stderr.lines())
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    };
    let awaiting = |r: &Run| {
        events(r)
            .into_iter()
            .find(|e| e["k"] == "awaiting")
            .unwrap_or_else(|| panic!("no awaiting: {}\n{}", r.stdout, r.stderr))
    };
    let r = run(&[]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let aw = awaiting(&r);
    let chat = root.join(format!(
        "migration/tools/t-a/units/{unit}/driver-traces/chat"
    ));
    assert!(std::path::Path::new(aw["path"].as_str().unwrap()).starts_with(&chat));
    assert!(aw["resume"].as_str().unwrap().contains("--requester=chat"));
    let attempt = aw["attempt"].as_str().unwrap().to_string();
    let key = aw["request_key"].as_str().unwrap().to_string();
    assert!(attempt.starts_with("d-"), "{attempt}");
    let record = root.join(format!(
        "migration/tools/t-a/units/{unit}/driver-attempts/{attempt}/attempt.json"
    ));
    let rec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    assert_eq!(rec["requester"], "chat");
    // An answer needs the requester (clap), and the key it waits on.
    let answer = root.join("answer.txt");
    std::fs::write(
        &answer,
        "driver.c\n```c\nint main(void) { return 0; }\n```\nRUHARNESS_END_OF_OUTPUT\n",
    )
    .unwrap();
    let file = answer.to_str().unwrap();
    let r = harness(&[
        "gen-driver",
        unit.as_str(),
        "--target",
        target,
        "--tool",
        "t-a",
        "--answer",
        file,
        "--answer-key",
        &key,
    ]);
    assert_eq!(r.code, 2, "clap refuses it: {}", r.stderr);
    let r = run(&["--answer", file, "--answer-key", "0123abcd"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("0123abcd"), "{}", r.stderr);
    // The right key: filed, and the same attempt resumed to its check (this
    // tool's harness.toml allows no compiler, so the check stops there).
    let r = run(&["--answer", file, "--answer-key", &key]);
    assert!(
        r.stdout
            .contains("gen-driver: checking the driver against the original C"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    assert!(chat.join(format!("{key}.response.json")).is_file());
    assert!(events(&r)
        .iter()
        .any(|e| e["k"] == "turn-start" && e["attempt"] == attempt.as_str()));
}

/// No target here, and `--tool` on a project without tools: one sentence
/// each, exit 1.
#[test]
fn a_folder_that_names_no_target_is_told_so_plainly() {
    let root = tmp("no-target");
    let target = root.to_str().unwrap();
    let r = harness(&["state", "status", "--target", target]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert_eq!(
        r.stderr.trim_end(),
        format!(
            "error: {target} is not a harness target (no harness.toml, and no mapped tool under \
             migration/tools/); point --target at a folder that holds a harness.toml"
        )
    );
    std::fs::write(root.join("harness.toml"), folder_toml("x", ".")).unwrap();
    let r = harness(&["state", "status", "--target", target, "--tool", "t-a"]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert_eq!(
        r.stderr.trim_end(),
        format!(
            "error: {target}: this project has no mapped tools; drop --tool (its harness.toml \
             is the target)"
        )
    );
}

#[test]
fn sync_runtime_keeps_one_block_per_tool() {
    let root = project("sync");
    let target = root.to_str().unwrap();
    for id in ["t-a", "t-b"] {
        for cmd in ["scan", "plan"] {
            let r = harness(&[cmd, "--target", target, "--tool", id]);
            assert_eq!(r.code, 0, "{id} {cmd}: {}\n{}", r.stdout, r.stderr);
        }
    }
    for id in ["t-a", "t-b"] {
        let r = harness(&["sync-runtime", "--target", target, "--tool", id]);
        assert_eq!(r.code, 0, "{id}: {}\n{}", r.stdout, r.stderr);
    }
    let agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert_eq!(
        agents.matches("BEGIN RUHARNESS GENERATED").count(),
        2,
        "{agents}"
    );
    for id in ["t-a", "t-b"] {
        assert!(
            agents.contains(&format!(
                "tool={id} (source: migration/tools/{id}/ — do not edit; run `harness \
                 sync-runtime --tool {id}`)"
            )),
            "{agents}"
        );
        assert!(agents.contains(&format!("`migration/tools/{id}/plan.toml`")));
        let r = harness(&["sync-runtime", "--target", target, "--tool", id, "--check"]);
        assert_eq!(r.code, 0, "{id} check: {}\n{}", r.stdout, r.stderr);
    }
    // Syncing one again leaves the other's block as it was.
    let r = harness(&["sync-runtime", "--target", target, "--tool", "t-a"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        std::fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        agents
    );
    // A drifted block is named with its own command.
    std::fs::write(
        root.join("AGENTS.md"),
        agents.replace("(tool t-b)", "(tool x)"),
    )
    .unwrap();
    let r = harness(&[
        "sync-runtime",
        "--target",
        target,
        "--tool",
        "t-b",
        "--check",
    ]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "run `harness sync-runtime --tool t-b --target {target}`"
        )),
        "{}",
        r.stderr
    );
    let r = harness(&[
        "sync-runtime",
        "--target",
        target,
        "--tool",
        "t-a",
        "--check",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
}

#[test]
fn a_file_list_target_is_refused_by_no_command() {
    let root = tmp("file-list");
    for dir in ["src/lib", "src/include"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("src/lib/lzg.c"), "int lzg(void) { return 0; }\n").unwrap();
    let tool = harness_core::config::tool_dir(&root, "t-lzg");
    std::fs::create_dir_all(&tool).unwrap();
    std::fs::write(
        tool.join("harness.toml"),
        "schema_version = 2\n[target]\nname = \"lzg\"\n\
         files = [{ path = \"src/lib/lzg.c\", include_dirs = [\"src/include\"] }]\n\
         configuration = { name = \"make\", from = \"stated\", flags = [\"-std=c99\"] }\n",
    )
    .unwrap();
    let target = root.to_str().unwrap();
    // The scanner and the detectors read the file list.
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let facts = std::fs::read_to_string(tool.join("facts.jsonl")).unwrap();
    assert!(facts.contains("src/lib/lzg.c"), "{facts}");
    let r = harness(&["detect", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    // Every other command opens it: plan writes the tool's plan; verify,
    // gen-driver and perf go as far as their own reasons (no such unit; no
    // workloads file), observe all the way — each by its exit code and its
    // own words, never refusing the form.
    let r = harness(&["plan", "--target", target, "--tool", "t-lzg"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(Path::new(&tool).join("plan.toml").is_file());
    let starter = format!(
        "error: write your workloads file first — harness perf init --tool t-lzg --target \
         {target} gives a starter"
    );
    for (args, code, why) in [
        (
            vec!["verify", "u-x", "--allow-unsandboxed"],
            1,
            "error: unknown unit `u-x`",
        ),
        (vec!["observe"], 0, ""),
        (vec!["gen-driver", "u-x"], 1, "error: unknown unit `u-x`"),
        (vec!["perf", "run"], 1, starter.as_str()),
    ] {
        let mut argv = args.clone();
        argv.extend(["--target", target, "--tool", "t-lzg"]);
        let r = harness(&argv);
        assert_eq!(r.code, code, "{args:?}: {}\n{}", r.stdout, r.stderr);
        assert_eq!(r.stderr.trim_end(), why, "{args:?}: {}", r.stdout);
    }
    // A too-new schema says so, before anything else.
    std::fs::write(tool.join("harness.toml"), "schema_version = 3\n").unwrap();
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(
        r.stderr.contains("schema_version 3") && r.stderr.contains("upgrade the harness"),
        "{}",
        r.stderr
    );
}
