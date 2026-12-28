//! `harness doctor` through the binary: on this computer (which has
//! everything the harness's own tests need) it says ok on every required
//! line and that the computer is ready, exit 0, in plain lines and in
//! `--json` events, and leaves nothing behind. With a `PATH` that holds no
//! `cc` it says the compiler is MISSING with the way out, the checks that
//! need it "not checked", exit 1; with no `claude`, a note, exit 0, and
//! the last line says nothing here can write the Rust unless the key is set
//! (its value said nowhere). Each run sees only the key and the providers
//! file the test gives it, never the person's own. The words themselves are
//! tested in `src/doctor.rs`, without a compiler.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// What a run of the harness gave.
struct Run {
    /// Its exit code.
    code: i32,
    /// Its stdout.
    stdout: String,
    /// Its stderr.
    stderr: String,
}

/// What the run sees of the ways besides the chat: the key variable, and
/// where the providers file is read from (never the person's own).
struct Ways<'a> {
    /// `ANTHROPIC_API_KEY`'s value, when set.
    key: Option<&'a str>,
    /// `RUHARNESS_PROVIDERS`: a file made by the test, or a place with none.
    providers: &'a Path,
}

/// Run `harness <args>`, with `path` as its `PATH` when given, and only the
/// ways besides the chat `ways` gives.
fn harness_with(args: &[&str], path: Option<&Path>, ways: &Ways<'_>) -> Run {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_harness"));
    cmd.args(args);
    if let Some(path) = path {
        cmd.env("PATH", path);
    }
    match ways.key {
        Some(key) => cmd.env("ANTHROPIC_API_KEY", key),
        None => cmd.env_remove("ANTHROPIC_API_KEY"),
    };
    cmd.env("RUHARNESS_PROVIDERS", ways.providers);
    let out = cmd.output().expect("run harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// A fresh folder of the test's own, in the system's temporary folder.
fn scratch(tag: &str) -> common::Scratch {
    let dir = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "ruharness-doctor-test-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    common::Scratch::new(dir)
}

/// A providers file with one profile (nothing is contacted), in `dir`.
fn one_profile(dir: &Path) -> PathBuf {
    let file = dir.join("providers.toml");
    std::fs::write(
        &file,
        "[providers.local]\nkind = \"anthropic\"\nbase_url = \"http://127.0.0.1:9\"\n",
    )
    .unwrap();
    file
}

/// `name` on this test's `PATH`.
fn which(name: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} is not on PATH"))
}

/// A fresh folder of links to just `tools` (each found on this test's
/// `PATH`, linked under its own name: a rustup proxy reads its name), in
/// the system's temporary folder — outside the home folder, so the
/// sandboxed tool run can still start them.
fn links_to(tag: &str, tools: &[&str]) -> common::Scratch {
    let dir = scratch(tag);
    for tool in tools {
        std::os::unix::fs::symlink(which(tool), dir.join(tool)).unwrap();
    }
    dir
}

/// The check-up's folders of the run whose process id is `pid` still in
/// the system's temporary folder.
fn left_behind(pid: &str) -> Vec<String> {
    let prefix = format!("ruharness-doctor-{pid}-");
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(&prefix))
        .collect()
}

/// The harness's work folder, as the runner makes it.
fn work_folder() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap())
        .canonicalize()
        .unwrap();
    if cfg!(target_os = "macos") {
        home.join("Library/Caches/ruharness/work")
    } else {
        home.join(".cache/ruharness/work")
    }
}

#[test]
fn this_computer_is_ready_in_lines_and_in_events_and_nothing_is_left() {
    // A providers file of the test's own: someone can write the Rust,
    // whether or not this computer has `claude`.
    let dir = scratch("ready");
    let ways = Ways {
        key: None,
        providers: &one_profile(&dir),
    };
    let started = std::time::Instant::now();
    let run = harness_with(&["doctor"], None, &ways);
    assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
    let lines: Vec<&str> = run.stdout.lines().collect();
    assert_eq!(lines.len(), 10, "{}", run.stdout);
    assert!(lines.iter().all(|l| l.starts_with("doctor: ")));
    for (line, thing) in lines.iter().zip([
        "the C compiler: ",
        "the C compiler's memory checks",
        "Rust: cargo ",
        "C and Rust together: a small C program calling Rust builds and runs",
        "the symbol reader (nm): found",
    ]) {
        assert!(line.starts_with(&format!("doctor: ok — {thing}")), "{line}");
    }
    let box_line = if Path::new("/usr/bin/sandbox-exec").exists() {
        "doctor: ok — the safety box: on: "
    } else {
        "doctor: note — the safety box: not available on this system: "
    };
    assert!(lines[5].starts_with(box_line), "{}", lines[5]);
    assert!(lines[6].contains("— the chat's program (claude): "));
    assert!(lines[7].contains("— the cockpit and the chat's helper: "));
    assert!(
        lines[8].starts_with("doctor: ok — who writes the Rust: "),
        "{}",
        lines[8]
    );
    assert!(
        lines[8].ends_with(&format!(
            "a providers file ({}) with 1 profile: local; nothing was contacted",
            ways.providers.display()
        )),
        "{}",
        lines[8]
    );
    assert_eq!(
        lines[9],
        "doctor: this computer is ready to migrate a C program"
    );
    // A few seconds on a warm machine; generous for a loaded one.
    assert!(started.elapsed() < std::time::Duration::from_secs(90));

    // The same in events: one per check, then the result.
    let run = harness_with(&["--json", "doctor"], None, &ways);
    assert_eq!(run.code, 0, "{}", run.stderr);
    let events: Vec<serde_json::Value> = run
        .stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("one JSON object a line"))
        .collect();
    assert_eq!(events[0]["k"], "header");
    assert_eq!(events[0]["command"], "doctor");
    let checks: Vec<&serde_json::Value> =
        events.iter().filter(|e| e["k"] == "doctor-check").collect();
    let names: Vec<&str> = checks.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "c-compiler",
            "memory-checks",
            "rust",
            "c-and-rust",
            "nm",
            "safety-box",
            "chat",
            "cockpit",
            "who-writes"
        ]
    );
    for check in &checks[..5] {
        assert_eq!(check["state"], "ok", "{check}");
        assert_eq!(check["required"], true);
        assert!(check["words"].as_str().unwrap().starts_with("ok — "));
    }
    assert_eq!(checks[8]["state"], "ok");
    assert_eq!(checks[8]["required"], false);
    assert_eq!(checks[8]["words"], lines[8].trim_start_matches("doctor: "));
    let done: Vec<&serde_json::Value> = events.iter().filter(|e| e["k"] == "doctor").collect();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0]["ready"], true);
    assert_eq!(done[0]["missing"], 0);
    assert_eq!(
        done[0]["words"],
        "this computer is ready to migrate a C program"
    );
    assert_eq!(events.last().unwrap()["k"], "result");
    assert_eq!(events.last().unwrap()["exit"], 0);

    // Nothing left: the check-up's own folder is gone, and nothing of it is
    // in the harness's work folder.
    let pid = events[0]["pid"].to_string();
    assert_eq!(left_behind(&pid), Vec::<String>::new());
    if let Ok(entries) = std::fs::read_dir(work_folder()) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(!name.contains("doctor"), "{name}");
        }
    }
}

#[test]
fn with_no_c_compiler_it_says_missing_with_the_way_out_and_exits_1() {
    let bin = links_to("no-cc", &["cargo", "rustc", "nm"]);
    let none = bin.join("no-providers.toml");
    let ways = Ways {
        key: None,
        providers: &none,
    };
    let run = harness_with(&["--json", "doctor"], Some(&bin), &ways);
    let pid = run
        .stdout
        .lines()
        .next()
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .map(|h| h["pid"].to_string())
        .unwrap_or_default();
    assert_eq!(run.code, 1, "{}\n{}", run.stdout, run.stderr);
    assert_eq!(left_behind(&pid), Vec::<String>::new());

    let run = harness_with(&["doctor"], Some(&bin), &ways);
    assert_eq!(run.code, 1, "{}\n{}", run.stdout, run.stderr);
    let lines: Vec<&str> = run.stdout.lines().collect();
    let way_out = if cfg!(target_os = "macos") {
        "install Apple's developer tools: xcode-select --install"
    } else {
        "install clang or gcc (on Debian or Ubuntu: sudo apt install build-essential)"
    };
    assert_eq!(
        lines[0],
        format!("doctor: MISSING — the C compiler: cc not found; {way_out}")
    );
    assert_eq!(
        lines[1],
        "doctor: note — the C compiler's memory checks: not checked: it needs the C compiler"
    );
    assert!(
        lines[2].starts_with("doctor: ok — Rust: cargo "),
        "{}",
        lines[2]
    );
    assert_eq!(
        lines[3],
        "doctor: note — C and Rust together: not checked: it needs the C compiler"
    );
    assert_eq!(lines[4], "doctor: ok — the symbol reader (nm): found");
    assert_eq!(
        lines[6],
        "doctor: note — the chat's program (claude): not found: the cockpit's chat is off \
         without it; docs/topics/models.md, \"Without Claude Code\", says how to write the Rust \
         without it"
    );
    assert_eq!(
        lines[8],
        "doctor: note — who writes the Rust: nobody yet (docs/topics/models.md, \"Without Claude \
         Code\", says the ways)"
    );
    assert_eq!(
        lines.last().copied(),
        Some("doctor: 1 thing is missing; fix it and run harness doctor again")
    );
}

#[test]
fn with_no_claude_and_no_other_way_it_says_nothing_can_write_the_rust_and_exits_0() {
    let bin = links_to("no-claude", &["cc", "cargo", "rustc", "nm"]);
    let none = bin.join("no-providers.toml");
    let nothing = Ways {
        key: None,
        providers: &none,
    };
    let run = harness_with(&["doctor"], Some(&bin), &nothing);
    assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
    let lines: Vec<&str> = run.stdout.lines().collect();
    for line in &lines[..5] {
        assert!(line.starts_with("doctor: ok — "), "{line}");
    }
    assert_eq!(
        lines[6],
        "doctor: note — the chat's program (claude): not found: the cockpit's chat is off \
         without it; the last line says how to write the Rust without it"
    );
    assert_eq!(
        lines[8],
        "doctor: note — who writes the Rust: nobody yet (the last line says the ways)"
    );
    assert_eq!(
        lines.last().copied(),
        Some(
            "doctor: this computer can map, plan and judge a C program, but nothing here can \
             write the Rust yet: install Claude Code for the cockpit's chat; or set \
             ANTHROPIC_API_KEY and use --provider anthropic --model <model>; or add a providers \
             file (docs/topics/models.md, \"Without Claude Code\")"
        )
    );

    // With the key set, the computer is ready again, and the key's value
    // is said nowhere: not in the lines, not in the events, not on stderr.
    let secret = "sk-ant-test-NEVER-SHOWN-4f1c";
    let key = Ways {
        key: Some(secret),
        providers: &none,
    };
    let run = harness_with(&["doctor"], Some(&bin), &key);
    assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
    let lines: Vec<&str> = run.stdout.lines().collect();
    assert_eq!(
        lines[6],
        "doctor: note — the chat's program (claude): not found: the cockpit's chat is off \
         without it; the command line can still write the Rust (see who writes the Rust)"
    );
    assert_eq!(
        lines[8],
        "doctor: ok — who writes the Rust: an API key (ANTHROPIC_API_KEY is set, for \
         --provider anthropic)"
    );
    assert_eq!(
        lines.last().copied(),
        Some("doctor: this computer is ready to migrate a C program")
    );
    let json = harness_with(&["--json", "doctor"], Some(&bin), &key);
    for said in [&run.stdout, &run.stderr, &json.stdout, &json.stderr] {
        assert!(!said.contains("NEVER-SHOWN"), "{said}");
    }
}
