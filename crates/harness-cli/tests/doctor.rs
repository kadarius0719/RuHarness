//! `harness doctor` through the binary: on this computer (which has
//! everything the harness's own tests need) it says ok on every required
//! line and that the computer is ready, exit 0, in plain lines and in
//! `--json` events, and leaves nothing behind. With a `PATH` that holds no
//! `cc` it says the compiler is MISSING with the way out, the checks that
//! need it "not checked", exit 1; with no `claude`, a note, exit 0. The
//! words themselves are tested in `src/doctor.rs`, without a compiler.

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

/// Run `harness <args>`, with `path` as its `PATH` when given.
fn harness(args: &[&str], path: Option<&Path>) -> Run {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_harness"));
    cmd.args(args);
    if let Some(path) = path {
        cmd.env("PATH", path);
    }
    let out = cmd.output().expect("run harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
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
fn links_to(tag: &str, tools: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "ruharness-doctor-test-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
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
    let started = std::time::Instant::now();
    let run = harness(&["doctor"], None);
    assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
    let lines: Vec<&str> = run.stdout.lines().collect();
    assert_eq!(lines.len(), 9, "{}", run.stdout);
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
    assert_eq!(
        lines[8],
        "doctor: this computer is ready to migrate a C program"
    );
    // A few seconds on a warm machine; generous for a loaded one.
    assert!(started.elapsed() < std::time::Duration::from_secs(90));

    // The same in events: one per check, then the result.
    let run = harness(&["--json", "doctor"], None);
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
            "cockpit"
        ]
    );
    for check in &checks[..5] {
        assert_eq!(check["state"], "ok", "{check}");
        assert_eq!(check["required"], true);
        assert!(check["words"].as_str().unwrap().starts_with("ok — "));
    }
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
    let run = harness(&["--json", "doctor"], Some(&bin));
    let pid = run
        .stdout
        .lines()
        .next()
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .map(|h| h["pid"].to_string())
        .unwrap_or_default();
    assert_eq!(run.code, 1, "{}\n{}", run.stdout, run.stderr);
    assert_eq!(left_behind(&pid), Vec::<String>::new());

    let run = harness(&["doctor"], Some(&bin));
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
         without it; everything else works"
    );
    assert_eq!(
        lines.last().copied(),
        Some("doctor: 1 thing is missing; fix it and run harness doctor again")
    );
    let _ = std::fs::remove_dir_all(&bin);
}

#[test]
fn with_no_claude_the_chat_is_a_note_and_the_computer_is_still_ready() {
    let bin = links_to("no-claude", &["cc", "cargo", "rustc", "nm"]);
    let run = harness(&["doctor"], Some(&bin));
    assert_eq!(run.code, 0, "{}\n{}", run.stdout, run.stderr);
    let lines: Vec<&str> = run.stdout.lines().collect();
    for line in &lines[..5] {
        assert!(line.starts_with("doctor: ok — "), "{line}");
    }
    assert_eq!(
        lines[6],
        "doctor: note — the chat's program (claude): not found: the cockpit's chat is off \
         without it; everything else works"
    );
    assert_eq!(
        lines.last().copied(),
        Some("doctor: this computer is ready to migrate a C program")
    );
    let _ = std::fs::remove_dir_all(&bin);
}
