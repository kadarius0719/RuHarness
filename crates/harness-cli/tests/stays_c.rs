//! A piece whose C uses what the rules cannot grant (DECISIONS 2026-11-28,
//! "A piece that reads and writes files"): `harness gen-driver` and `harness
//! migrate` refuse it in one plain line with the way out, before any request
//! is written — on a temp copy of the vendored zopfli target whose facts say
//! `u-hash`'s C calls `popen` and `getenv`.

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
        .output()
        .expect("spawn harness");
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn zopfli_where_hash_starts_programs(tag: &str) -> PathBuf {
    let t = std::env::temp_dir().join(format!("harness-stays-c-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &t,
    );
    let facts = t.join("migration/facts.jsonl");
    let mut text = std::fs::read_to_string(&facts).unwrap();
    for to in ["popen", "getenv"] {
        text.push_str(&format!(
            "{{\"k\":\"ref\",\"from\":\"ZopfliResetHash\",\"file\":\"src/zopfli/hash.c\",\
             \"to\":\"{to}\",\"refkind\":\"call\",\"resolved\":false}}\n"
        ));
    }
    std::fs::write(&facts, text).unwrap();
    t
}

#[test]
fn a_piece_whose_c_starts_programs_is_refused_before_any_question() {
    let t = zopfli_where_hash_starts_programs("refuse");
    let target = t.to_str().unwrap();
    let words = "error: u-hash stays in C for now: its C starts or signals other programs \
                 (popen) and reads or sets the environment (getenv), which the harness cannot \
                 yet move — nothing else is affected";
    for command in ["gen-driver", "migrate"] {
        let r = harness(&[
            command,
            "u-hash",
            "--target",
            target,
            "--provider=external",
            "--model=m",
        ]);
        assert_eq!(r.code, 1, "{command}: {}", r.stderr);
        assert!(r.stderr.contains(words), "{command}: {}", r.stderr);
        assert!(!r.stderr.contains("invalid plan"), "{}", r.stderr);
    }
    // Nothing was written: no hand-off, no try.
    let dir = t.join("migration/units/u-hash");
    for sub in ["traces", "driver-traces", "attempts", "driver-attempts"] {
        assert!(!dir.join(sub).exists(), "u-hash/{sub}");
    }
    // A piece that calls it moves as before: only u-hash stays C.
    let r = harness(&[
        "migrate",
        "u-lz77",
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ]);
    assert!(!r.stderr.contains("stays in C"), "{}", r.stderr);
    let _ = std::fs::remove_dir_all(&t);
}

/// A temp copy of zopfli where `u-lz77`'s one try at its test program was
/// answered `<blocked>` on today's C (`source` its `unit_source`), its test
/// linked with the pieces it links under today's plan (the try's `linked`:
/// the answer holds only for that link).
fn zopfli_where_lz77_cannot_be_tested(tag: &str, source: &str) -> PathBuf {
    let t = std::env::temp_dir().join(format!("harness-no-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&t);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli"),
        &t,
    );
    let plan =
        harness_core::plan::Plan::load(&t.join("migration/plan.toml")).expect("zopfli's plan");
    let linked = harness_core::status::linked_ids(&plan, plan.unit("u-lz77").expect("u-lz77"))
        .expect("u-lz77's link");
    assert!(!linked.is_empty(), "u-lz77 calls other pieces");
    let linked = serde_json::to_string(&linked).unwrap();
    let dir = t.join("migration/units/u-lz77/driver-attempts/d-0123456789ab");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("attempt.json"),
        format!(
            "{{\"schema\": \"ruharness-attempt\", \"schema_version\": 2, \"id\": \
             \"d-0123456789ab\", \"unit\": \"u-lz77\", \"stage\": \"driver\", \"provider\": \
             \"external\", \"provider_kind\": \"external\", \"model\": \"m\", \
             \"prompt_digest\": \"\", \"unit_source\": \"{source}\", \"driver\": \"\", \
             \"toolchain\": [], \"outcome\": \"blocked\", \"turns\": [], \
             \"candidate_digest\": \"\", \"promoted\": false, \"requester\": \"chat\", \
             \"linked\": {linked}}}\n"
        ),
    )
    .unwrap();
    t
}

/// The plan's `source_hash` of zopfli's `u-lz77`.
fn lz77_source() -> String {
    let plan = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../targets/zopfli/migration/plan.toml"),
    )
    .unwrap();
    let at = plan.find("id = \"u-lz77\"").unwrap();
    plan[at..]
        .lines()
        .find_map(|l| l.strip_prefix("source_hash = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap()
        .to_string()
}

/// A piece whose test program the model, asked, answered none can check
/// (on today's C) stays C: `state status` says so on its line and leaves it
/// out of the pieces that can move, `migrate` refuses it in one line before
/// any request is written, and `gen-driver` — asking again — is not
/// refused. Asked about other C, it is an ordinary piece.
#[test]
fn a_piece_no_test_program_can_check_stays_c_and_says_so() {
    let t = zopfli_where_lz77_cannot_be_tested("refuse", &lz77_source());
    let target = t.to_str().unwrap();
    let r = harness(&["state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let line = r
        .stdout
        .lines()
        .find(|l| l.starts_with("status: u-lz77 "))
        .unwrap_or_else(|| panic!("{}", r.stdout));
    assert!(
        line.starts_with(
            "status: u-lz77 [pending] stays C — asked for its test program, the model answered \
             that none can check it plan=fresh"
        ),
        "{line}"
    );
    let program = r
        .stdout
        .lines()
        .find(|l| l.starts_with("status: the program as it stands:"))
        .unwrap_or_else(|| panic!("{}", r.stdout));
    assert!(
        program.ends_with("u-lz77 has no test program that can check it)"),
        "{program}"
    );
    // Zopfli's plan has 11 pieces, none blocked: u-lz77 is not counted.
    assert!(program.contains(" of 10 pieces in Rust"), "{program}");
    let r = harness(&[
        "migrate",
        "u-lz77",
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert_eq!(
        r.stderr.trim_end(),
        format!(
            "error: u-lz77 stays in C for now: asked for its test program, the model answered \
             that none can check it — nothing else is affected (to ask again: harness gen-driver \
             u-lz77 --target {target})"
        )
    );
    let dir = t.join("migration/units/u-lz77");
    for sub in ["traces", "attempts"] {
        assert!(!dir.join(sub).exists(), "u-lz77/{sub}");
    }
    // Asking again is the way out: not refused for it.
    let r = harness(&[
        "gen-driver",
        "u-lz77",
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ]);
    assert!(!r.stderr.contains("stays in C"), "{}", r.stderr);
    let _ = std::fs::remove_dir_all(&t);
    // The answer was about other C: an ordinary piece.
    let t = zopfli_where_lz77_cannot_be_tested("other-c", "blake3:other");
    let target = t.to_str().unwrap();
    let r = harness(&["state", "status", "--target", target]);
    assert!(!r.stdout.contains("stays C —"), "{}", r.stdout);
    let r = harness(&[
        "migrate",
        "u-lz77",
        "--target",
        target,
        "--provider=external",
        "--model=m",
    ]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(!r.stderr.contains("stays in C"), "{}", r.stderr);
    let _ = std::fs::remove_dir_all(&t);
}
