//! A piece whose C uses what the rules cannot grant (DECISIONS 2026-11-28,
//! "A piece that reads and writes files"): `harness gen-driver` and `harness
//! migrate` refuse it in one plain line with the way out, before any request
//! is written — on a temp copy of the vendored zopfli target whose facts say
//! `u-hash`'s C calls `popen` and `getenv`.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::Path;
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

fn zopfli_where_hash_starts_programs(tag: &str) -> common::Scratch {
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
    common::Scratch::new(t)
}

#[test]
fn a_piece_whose_c_starts_programs_is_refused_before_any_question() {
    let t = zopfli_where_hash_starts_programs("refuse");
    let target = t.to_str().unwrap();
    let words = "error: u-hash stays in C for now: its C starts or signals other programs \
                 (popen), which the harness cannot yet move — nothing else is affected";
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
}

/// A temp copy of zopfli where `u-lz77`'s one try at its test program was
/// answered `<blocked>` on today's C (`source` its `unit_source`), its test
/// linked with the pieces it links under today's plan (the try's `linked`:
/// the answer holds only for that link).
fn zopfli_where_lz77_cannot_be_tested(tag: &str, source: &str) -> common::Scratch {
    zopfli_where_lz77_was_answered(tag, source, "[]", "")
}

/// [`zopfli_where_lz77_cannot_be_tested`] with the try's `turns` (JSON)
/// and `extra` fields (JSON members, each with a leading comma).
fn zopfli_where_lz77_was_answered(
    tag: &str,
    source: &str,
    turns: &str,
    extra: &str,
) -> common::Scratch {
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
             \"toolchain\": [], \"outcome\": \"blocked\", \"turns\": {turns}, \
             \"candidate_digest\": \"\", \"promoted\": false, \"requester\": \"chat\", \
             \"linked\": {linked}{extra}}}\n"
        ),
    )
    .unwrap();
    common::Scratch::new(t)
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
    // The programs built for the person's own tests count the same, and name
    // the one that is left out.
    let programs = common::Scratch::new(t.with_extension("programs"));
    let to = programs.to_str().unwrap();
    let r = harness(&["build", "--target", target, "--to", to]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("build: the program as it stands (1 of 10 pieces in Rust; 1 more stays C): "),
        "{}",
        r.stdout
    );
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
}

/// Every count of the program's pieces is the status' own, also once the C of
/// the piece no test program can check changes: the answer was about other C,
/// so the piece counts as any other, in the status' line, in `build --to` and
/// in what `inputs check` records, and none waits for the plan to be made
/// again. Before that `inputs check` names the piece that stays C, and never
/// calls the program the Rust program.
#[test]
fn every_count_of_the_pieces_follows_the_c_on_disk() {
    let t = zopfli_where_lz77_cannot_be_tested("counts", &lz77_source());
    let target = t.to_str().unwrap();
    let programs = common::Scratch::new(t.with_extension("programs"));
    let to = programs.to_str().unwrap();
    // The three, one after another: `state status`' line, `build --to`'s and
    // the last of `inputs check`, with the two counts of its report.
    let said = || {
        let line = |args: &[&str], start: &str| {
            let r = harness(args);
            assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
            (r.stdout.lines())
                .find(|l| l.starts_with(start))
                .unwrap_or_else(|| panic!("{}", r.stdout))
                .to_string()
        };
        let status = line(
            &["state", "status", "--target", target],
            "status: the program as it stands:",
        );
        let build = line(
            &["build", "--target", target, "--to", to],
            "build: the program as it stands (",
        );
        let check = line(
            &["inputs", "check", "--target", target, "--max-inputs", "4"],
            "inputs check: 20 runs",
        );
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(t.join("migration/inputs-check.json")).unwrap())
                .unwrap();
        let counts = (report["plan_pieces"].clone(), report["stay_c"].clone());
        (status, build, check, counts)
    };
    let (status, build, check, counts) = said();
    assert!(status.contains(": 1 of 10 pieces in Rust"), "{status}");
    let one_left_out = "the program as it stands (1 of 10 pieces in Rust; 1 more stays C)";
    assert!(build.contains(one_left_out), "{build}");
    assert_eq!(
        check,
        format!(
            "inputs check: 20 runs (4 inputs, 5 ways): {one_left_out} and the all-C program agree \
             on every one"
        )
    );
    assert_eq!(counts, (10.into(), 1.into()));

    let c = t.join("src/zopfli/lz77.c");
    let mut text = std::fs::read_to_string(&c).unwrap();
    text.push('\n');
    std::fs::write(&c, text).unwrap();
    let (status, build, check, counts) = said();
    assert!(status.contains(": 1 of 11 pieces in Rust"), "{status}");
    let every_one = "the program as it stands (1 of 11 pieces in Rust)";
    assert!(build.contains(every_one), "{build}");
    assert_eq!(
        check,
        format!(
            "inputs check: 20 runs (4 inputs, 5 ways): {every_one} and the all-C program agree on \
             every one"
        )
    );
    assert_eq!(counts, (11.into(), serde_json::Value::Null));
}

/// One turn of a recorded try, as JSON.
fn turn(kind: &str, result: &str, key: &str) -> String {
    format!(
        "{{\"kind\": \"{kind}\", \"result\": \"{result}\", \"request_key\": \"{key}\", \
         \"response_hash\": \"blake3:x\", \"input_tokens\": null, \"output_tokens\": null}}"
    )
}

/// The answer "no test program can check it", given after the check had
/// refused the model's test programs under older rules (cmark's
/// u-scanners, 2026-12-09: the mutation check was made fairer since), no
/// longer binds: the piece is offered its test program again. Given under
/// today's rules it still binds; and a try `harness gen-driver` starts
/// records today's rules.
#[test]
fn an_answer_after_refusals_under_older_rules_no_longer_binds() {
    let rules = harness_core::driver::DRIVER_RULES;
    let turns = format!(
        "[{}, {}, {}]",
        turn("generate", "oracle", "00000001"),
        turn("repair", "oracle", "00000002"),
        turn("repair", "blocked", "00000003")
    );
    let line_of = |target: &str| {
        let r = harness(&["state", "status", "--target", target]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
            .lines()
            .find(|l| l.starts_with("status: u-lz77 "))
            .unwrap_or_else(|| panic!("{}", r.stdout))
            .to_string()
    };
    for (tag, extra, binds) in [
        ("old-rules", String::new(), false),
        (
            "lower-rules",
            format!(", \"driver_rules\": {}", rules - 1),
            false,
        ),
        ("todays-rules", format!(", \"driver_rules\": {rules}"), true),
    ] {
        let t = zopfli_where_lz77_was_answered(tag, &lz77_source(), &turns, &extra);
        let target = t.to_str().unwrap();
        let line = line_of(target);
        assert_eq!(line.contains("stays C"), binds, "{tag}: {line}");
        let r = harness(&[
            "migrate",
            "u-lz77",
            "--target",
            target,
            "--provider=external",
            "--model=m",
        ]);
        assert_eq!(
            r.stderr.contains("stays in C"),
            binds,
            "{tag}: {}",
            r.stderr
        );
        if !binds {
            // Asked again, the new try records today's rules.
            let r = harness(&[
                "gen-driver",
                "u-lz77",
                "--target",
                target,
                "--provider=external",
                "--model=m",
            ]);
            let tries = t.join("migration/units/u-lz77/driver-attempts");
            let fresh: Vec<_> = std::fs::read_dir(&tries)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| !p.ends_with("d-0123456789ab"))
                .collect();
            assert_eq!(fresh.len(), 1, "{tag}: {fresh:?} {}", r.stderr);
            let record: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(fresh[0].join("attempt.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(record["driver_rules"], rules, "{tag}: {record}");
            assert!(!line_of(target).contains("stays C"), "{tag}");
        }
        let _ = std::fs::remove_dir_all(&t);
    }
}
