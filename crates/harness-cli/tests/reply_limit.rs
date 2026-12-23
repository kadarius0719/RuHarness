//! `harness migrate <piece>` against the reply limit (`max_tokens`) on a
//! temp copy of the vendored zopfli target: a first translation whose Rust
//! cannot fit a direct model connection's limit is refused before anything
//! is sent or recorded, one that may not fit is warned of, the hand-off is
//! never checked, no count an answer reports makes a handed-off one cut
//! short, and one that says it was cut short is told no limit did it and is
//! asked again by a way out that leaves another piece's question where it is.
//!
//! The direct connection is the built-in `anthropic` with no key in the
//! environment: any request would fail at its missing key, so a refusal in
//! the check's words is proof that none was made.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn copy_dir(src: &Path, dst: &Path) {
    // Every child inherits the test process's own adoption file, never the
    // person's (docs/PROJECT-MAP-DESIGN.md §3.7).
    harness_core::adopt::testing::adoption_file();
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "build" || name_str == "target" || name_str == ".git" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
    if dst.join("migration").is_dir() {
        harness_core::adopt::testing::adopt(dst);
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn harness(args: &[&str]) -> Run {
    harness_core::adopt::testing::adoption_file();
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(args)
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn events(run: &Run) -> Vec<serde_json::Value> {
    run.stdout
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn messages(run: &Run) -> Vec<String> {
    events(run)
        .iter()
        .filter(|e| e["k"] == "message")
        .filter_map(|e| e["text"].as_str().map(str::to_string))
        .collect()
}

fn pending_request(dir: &Path) -> Option<PathBuf> {
    let mut pending: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(".request.json"))
        .filter(|p| !Path::new(&p.to_string_lossy().replace(".request.", ".response.")).exists())
        .collect();
    pending.sort();
    pending.pop()
}

fn requests_under(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .map(|p| {
            if p.is_dir() {
                requests_under(&p)
            } else {
                usize::from(p.to_string_lossy().ends_with(".request.json"))
            }
        })
        .sum()
}

const UNIT: &str = "u001-katajainen";
/// Another piece, whose question (for its test program) waits meanwhile.
const OTHER: &str = "u-cache";

#[test]
fn a_first_translation_too_large_for_the_reply_limit() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reply-limit-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    copy_dir(&repo_root.join("targets/zopfli"), &tmp);
    let target = tmp.to_str().unwrap();
    let unit_dir = tmp.join("migration/units").join(UNIT);
    let traces = unit_dir.join("traces");
    let _ = std::fs::remove_dir_all(&traces);
    let _ = std::fs::remove_dir_all(unit_dir.join("attempts"));
    let run = |args: &[&str]| {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        all.extend(["--target", target]);
        harness(&all)
    };
    let migrate = |provider: &str| {
        run(&[
            "migrate",
            "--allow-unsandboxed",
            UNIT,
            "--no-promote",
            "--provider",
            provider,
        ])
    };
    let r = run(&["scan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = run(&["plan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let toml = tmp.join("harness.toml");
    let config = std::fs::read_to_string(&toml).unwrap();
    assert!(config.contains("max_tokens = 8192"), "{config}");
    let limit = |n: u32| {
        std::fs::write(
            &toml,
            config.replace("max_tokens = 8192", &format!("max_tokens = {n}")),
        )
        .unwrap();
    };
    // The piece's C: 7,993 characters → its Rust 1,998 to 4,530 tokens.
    let c = std::fs::metadata(tmp.join("src/zopfli/katajainen.c"))
        .unwrap()
        .len();
    assert_eq!(c, 7993, "the vendored file changed: redo the numbers below");

    // ---- past the fewest: refused, nothing sent, nothing recorded.
    limit(1000);
    let r = migrate("anthropic");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "{UNIT}'s Rust will be about 2,000 to 5,000 tokens, and this model's reply stops at \
             1,000 tokens (max_tokens): the reply would be cut short, so nothing was sent. To \
             translate it, set max_tokens = 8192 under [llm] (or [llm.migrate], for this stage \
             alone) in harness.toml, or answer through the hand-off (--provider external), which \
             has no such limit"
        )),
        "{}",
        r.stderr
    );
    assert!(!r.stderr.contains("ANTHROPIC_API_KEY"), "{}", r.stderr);
    assert!(!unit_dir.join("attempts").exists());
    assert_eq!(requests_under(&traces), 0);

    // ---- between the fewest and the most: one line, then the run goes on
    // (here to the missing key: the request was about to be made).
    limit(3000);
    let r = migrate("anthropic");
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let warned: Vec<String> = messages(&r)
        .into_iter()
        .filter(|m| m.contains("may be cut short"))
        .collect();
    assert_eq!(
        warned,
        [format!(
            "migrate: {UNIT}'s Rust may be about 2,000 to 5,000 tokens, and this model's reply \
             stops at 3,000 tokens (max_tokens): the reply may be cut short. To be safe, set \
             max_tokens = 8192 under [llm] (or [llm.migrate], for this stage alone) in \
             harness.toml, or answer through the hand-off (--provider external), which has no \
             such limit"
        )]
    );
    assert!(r.stderr.contains("ANTHROPIC_API_KEY"), "{}", r.stderr);

    // ---- under the most: nothing said.
    limit(8192);
    let r = migrate("anthropic");
    assert!(
        !r.stdout.contains("cut short") && !r.stderr.contains("cut short"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    assert!(r.stderr.contains("ANTHROPIC_API_KEY"), "{}", r.stderr);

    // ---- the hand-off is never checked: posed, at the smallest limit.
    limit(1000);
    let r = migrate("external");
    assert!(
        !r.stdout.contains("cut short") && !r.stderr.contains("cut short"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    assert!(
        events(&r).iter().any(|e| e["k"] == "awaiting"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );

    // ---- a whole answer whose writer honestly counted more tokens than the
    // request's limit is whole: it is judged (here refused for what it holds,
    // before anything is built), never thrown away as cut short.
    let answer = |text: &str, output_tokens: u32, stop: &str| {
        let request = pending_request(&traces).expect("a request was posed");
        let response = PathBuf::from(
            request
                .to_string_lossy()
                .replace(".request.json", ".response.json"),
        );
        assert!(!response.exists(), "a new question was posed");
        let body = serde_json::json!({
            "text": text, "input_tokens": 0, "output_tokens": output_tokens, "stop_reason": stop
        });
        std::fs::write(response, serde_json::to_string_pretty(&body).unwrap()).unwrap();
    };
    let whole = "src/logic.rs\n```rust\n// unsafe is not for this file\n```\n\
                 src/ffi.rs\n```rust\n// nothing yet\n```\nRUHARNESS_END_OF_OUTPUT\n";
    answer(whole, 5000, "end_turn");
    let r = migrate("external");
    let turns: Vec<String> = events(&r)
        .iter()
        .filter(|e| e["k"] == "turn-end")
        .filter_map(|e| e["result"].as_str().map(str::to_string))
        .collect();
    assert_eq!(turns, ["check"], "{}\n{}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("cut short"), "{}", r.stdout);
    // The awaiting line says that the number in the request is no limit.
    assert!(
        r.stderr.contains(
            "the harness sets no limit on the reply's length here: the request's \
             `max_tokens_if_called_directly` is only for a model the harness calls itself"
        ),
        "{}",
        r.stderr
    );

    // ---- another piece's question waits meanwhile, in its own folder.
    let other = || {
        run(&[
            "gen-driver",
            "--allow-unsandboxed",
            OTHER,
            "--provider",
            "external",
        ])
    };
    let r = other();
    assert!(
        events(&r).iter().any(|e| e["k"] == "awaiting"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    let others = tmp
        .join("migration/units")
        .join(OTHER)
        .join("driver-traces");
    let waits = pending_request(&others).expect("the other piece's question");

    // ---- a reply that says it was cut short: no limit is named, and the
    // way out is this piece's own command with --retry.
    let cut = pending_request(&traces).expect("a request was posed");
    answer("src/logic.rs\n```rust\npub fn half(", 0, "max_tokens");
    let r = migrate("external");
    assert_eq!(
        r.code,
        i32::from(harness_core::error::EXIT_RED),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    let attempt = events(&r)
        .into_iter()
        .find(|e| e["k"] == "attempt")
        .expect("an attempt event");
    assert_eq!(attempt["outcome"], "truncated");
    let said = messages(&r)
        .into_iter()
        .find(|m| m.contains("cut short"))
        .expect("the line on it");
    let again = said
        .strip_prefix(
            "migrate: the model's answer was cut short: it stops before its end, or whoever \
             wrote it says so. No reply limit cut it: a handed-off answer has none. To ask \
             again, run `harness ",
        )
        .and_then(|rest| {
            rest.strip_suffix(
                "`: the cut answer is put aside, kept with its try, and no other piece's \
                 question changes",
            )
        })
        .unwrap_or_else(|| panic!("{said}"))
        .to_string();
    assert!(again.ends_with(" --retry"), "{again}");
    assert!(!said.contains("max_tokens"), "{said}");
    // Run as it is written: the same question waits again, in the same
    // file, and the cut answer is in its try's own folder.
    let again: Vec<&str> = ["--json"].into_iter().chain(again.split(' ')).collect();
    let r = harness(&again);
    assert!(
        events(&r).iter().any(|e| e["k"] == "awaiting"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    assert_eq!(pending_request(&traces).as_ref(), Some(&cut));
    let key = cut.file_name().unwrap().to_string_lossy();
    let answer_file = key.replace(".request.", ".response.");
    assert!(!traces.join(&answer_file).exists());
    let id = attempt["id"].as_str().unwrap();
    let kept = std::fs::read_to_string(traces.join(id).join(&answer_file)).unwrap();
    assert!(kept.contains("pub fn half("), "{kept}");
    // The other piece's question is the one it was, in its file.
    let r = other();
    assert!(events(&r).iter().any(|e| e["k"] == "awaiting"));
    assert_eq!(requests_under(&others), 1);
    assert_eq!(pending_request(&others), Some(waits));
    // Answered whole, this piece's is judged.
    answer(whole, 0, "end_turn");
    let r = harness(&again);
    assert!(
        events(&r)
            .iter()
            .any(|e| e["k"] == "turn-end" && e["result"] == "check"),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    std::fs::write(&toml, &config).unwrap();
}
