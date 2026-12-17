//! `harness migrate <piece> --steer-speed` (docs/SPEED-BUDGET-DESIGN.md §4)
//! end to end on a temp copy of the vendored zopfli target: the try in use
//! found by the harness, the note written from the stored rows and kept on
//! the try's record, the resume with the stored note after the rows
//! changed, each refusal in its words, and the answer-size check of a
//! direct model connection.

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

fn find<'a>(evs: &'a [serde_json::Value], k: &str) -> Option<&'a serde_json::Value> {
    evs.iter().find(|e| e["k"] == k)
}

fn pending_request(dir: &Path) -> Option<PathBuf> {
    let mut pending: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(".request.json"))
        .filter(|p| {
            !PathBuf::from(
                p.to_string_lossy()
                    .replace(".request.json", ".response.json"),
            )
            .exists()
        })
        .collect();
    pending.sort();
    pending.pop()
}

fn write_response(request: &Path, text: &str) {
    let response = PathBuf::from(
        request
            .to_string_lossy()
            .replace(".request.json", ".response.json"),
    );
    let body = serde_json::json!({
        "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
    });
    std::fs::write(response, serde_json::to_string_pretty(&body).unwrap()).unwrap();
}

fn record(unit_dir: &Path, id: &str) -> serde_json::Value {
    let text =
        std::fs::read_to_string(unit_dir.join("attempts").join(id).join("attempt.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

const UNIT: &str = "u001-katajainen";
const WORKLOADS: &str = "schema_version = 1\n[[workload]]\nid = \"w\"\nargs = [\"-h\"]\n";

/// u001's results file with one measured row on `w`, its Rust `factor`
/// times the C's CPU time (5 runs, the C's spread by 0.1 % a run), with the
/// target's digests today — so it reads current.
fn store_rows(t: &Path, factor: f64) {
    use harness_core::perf::results as res;
    use harness_core::perf::workloads::{self as wl, WorkloadsState};
    std::fs::create_dir_all(t.join("migration/perf/units")).unwrap();
    std::fs::write(t.join("migration/perf/workloads.toml"), WORKLOADS).unwrap();
    let ctx = harness_core::TargetContext::load(t).unwrap();
    let facts = harness_core::Facts::load(&t.join("migration/facts.jsonl")).unwrap();
    let WorkloadsState::Ready(workloads) = wl::load(&harness_core::ledger::Ledger::new(t)).unwrap()
    else {
        panic!("no workloads file");
    };
    let digest = harness_core::hash::unit_crate_file_set_hash(
        t,
        &t.join("migration/units").join(UNIT).join("katajainen_rs"),
    )
    .unwrap();
    let c: Vec<serde_json::Value> = (0..5)
        .map(|i| {
            let us = 1_300_000.0 * (1.0 + 0.001 * i as f64);
            serde_json::json!({"cpu_us": us as u64, "wall_us": us as u64, "memory": 2_400_000,
                               "end": "exit 0"})
        })
        .collect();
    let other: Vec<serde_json::Value> = c
        .iter()
        .map(|r| {
            let us = (r["cpu_us"].as_u64().unwrap() as f64 * factor) as u64;
            serde_json::json!({"cpu_us": us, "wall_us": us, "memory": 2_500_000, "end": "exit 0"})
        })
        .collect();
    let row = serde_json::json!({
        "workload": "w",
        "outcome": "measured",
        "short": false,
        "runs": 5,
        "platform_metrics": "cpu-time",
        "inputs": {
            "workload": wl::digest(workloads.get("w").unwrap(), None),
            "program": harness_core::features::program_digest_now(&ctx, &facts),
            "program_name": harness_core::features::program_name(&ctx.config),
            "recipe": harness_core::perf::PERF_RECIPE,
            "launcher": harness_core::perf::PERF_LAUNCHER,
            "computer": {"os": "15.6", "build": "24G84", "arch": "arm64", "cpu": "Apple M3",
                         "two_kinds": true, "fast_cores": 4},
            "compilers": {"cc": "cc 1.0 (stand-in)", "rustc": "rustc 1.94.1 (stand-in)"},
            "crates": [{"id": UNIT, "digest": digest}],
        },
        "c": c,
        "other": other,
    });
    let mut file = res::UnitResults::new(UNIT);
    file.rows.push(serde_json::from_value(row).unwrap());
    res::write_unit(
        &t.join("migration/perf/units").join(format!("{UNIT}.json")),
        &file,
    )
    .unwrap();
}

#[test]
fn make_it_faster_end_to_end() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("steer-speed-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    copy_dir(&repo_root.join("targets/zopfli"), &tmp);
    let _ = std::fs::remove_dir_all(tmp.join("migration/perf"));
    let target = tmp.to_str().unwrap();
    let unit_dir = tmp.join("migration/units").join(UNIT);
    let traces = unit_dir.join("traces");
    let _ = std::fs::remove_dir_all(&traces);
    let _ = std::fs::remove_dir_all(unit_dir.join("attempts"));
    let logic = include_str!("fixtures/katajainen_logic.rs");
    let ffi = include_str!("fixtures/katajainen_ffi.rs");
    let run = |args: &[&str]| {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        all.extend(["--target", target]);
        harness(&all)
    };
    let speed = |extra: &[&str]| {
        let mut args = vec![
            "migrate",
            "--allow-unsandboxed",
            UNIT,
            "--no-promote",
            "--steer-speed",
        ];
        args.extend_from_slice(extra);
        run(&args)
    };
    let r = run(&["scan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = run(&["plan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);

    // ---- a piece with no Rust in use.
    let r = run(&["migrate", "--allow-unsandboxed", "u-cache", "--steer-speed"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr
            .contains("u-cache has no Rust in use — accept a try first: harness migrate u-cache"),
        "{}",
        r.stderr
    );
    // ---- --steer-speed and --steer together: refused by the parser.
    let r = speed(&["--steer", "x"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(r.stderr.contains("cannot be used with"), "{}", r.stderr);

    // ---- Rust in use that no try made (nothing recorded yet).
    let r = speed(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "{UNIT}'s Rust in use matches no try (it was changed outside the harness)"
        )),
        "{}",
        r.stderr
    );

    // ---- a seed, through the hand-off, accepted: the try in use.
    let r = run(&["migrate", "--allow-unsandboxed", UNIT, "--no-promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    write_response(
        &pending_request(&traces).unwrap(),
        &format!(
            "src/logic.rs\n```rust\n{logic}```\nsrc/ffi.rs\n```rust\n{ffi}```\n\
             RUHARNESS_END_OF_OUTPUT\n"
        ),
    );
    let r = run(&["migrate", "--allow-unsandboxed", UNIT, "--no-promote"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let seed = find(&events(&r), "attempt").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = run(&["promote", "--allow-unsandboxed", UNIT, &seed, "--replace"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);

    // ---- no measurement of the Rust in use.
    let r = speed(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "{UNIT} has no current speed measurement of the Rust it uses — measure it first: \
             harness perf run --unit {UNIT}"
        )),
        "{}",
        r.stderr
    );
    // ---- measured, about as fast: nothing to make faster.
    store_rows(&tmp, 1.0);
    let r = speed(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "{UNIT} is not slower than the C on any workload measured now"
        )),
        "{}",
        r.stderr
    );

    // ---- surely slower: the note, written from the rows, posed.
    store_rows(&tmp, 1.2);
    let r = speed(&["--provider", "external", "--model", "claude-opus-5-5"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let awaiting = find(&evs, "awaiting").expect("awaiting");
    let id = awaiting["attempt"].as_str().unwrap().to_string();
    let key = awaiting["request_key"].as_str().unwrap().to_string();
    let resume = awaiting["resume"].as_str().unwrap();
    assert!(resume.contains(" --steer-speed"), "{resume}");
    assert!(
        !resume.contains("--steer="),
        "the flag, never the note: {resume}"
    );
    let rec = record(&unit_dir, &id);
    assert_eq!(rec["seeded_from"], seed.as_str());
    assert_eq!(rec["note_by"], "speed");
    let note = rec["steer_note"].as_str().unwrap().to_string();
    assert!(
        note.starts_with(
            "Speed. The harness measured the whole program with this piece's Rust against the \
             all-C program (Apple M3, rustc 1.94.1 (stand-in), 5 runs a side):\n- zopfli -h: 20 % \
             slower ("
        ),
        "{note}"
    );
    assert!(note.contains("; memory 2.50 MB for 2.40 MB."), "{note}");
    assert!(
        note.ends_with("Change only what these runs need."),
        "{note}"
    );
    // The request carries the note as the steer's guidance.
    let request = std::fs::read_to_string(pending_request(&traces).unwrap()).unwrap();
    assert!(request.contains("[GUIDANCE]"), "{request}");
    assert!(request.contains("Speed. The harness measured"), "{request}");
    // `state status` says where the note came from.
    let r = harness(&["state", "status", "--target", target]);
    assert!(
        r.stdout.contains(&format!(
            "{id}:external:in-progress (note written from the Speed measurement)"
        )),
        "{}",
        r.stdout
    );

    // ---- measured again in between: the waiting try keeps its note.
    store_rows(&tmp, 1.5);
    let r = speed(&["--provider", "external", "--model", "claude-opus-5-5"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let again = find(&evs, "awaiting").expect("awaiting");
    assert_eq!(again["attempt"], id.as_str());
    assert_eq!(again["request_key"], key.as_str());
    assert_eq!(record(&unit_dir, &id)["steer_note"], note.as_str());
    // The resume hint, through a shell, resumes the same try.
    let bin_dir = PathBuf::from(env!("CARGO_BIN_EXE_harness"))
        .parent()
        .unwrap()
        .to_path_buf();
    let path = format!(
        "{}:{}",
        bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("/bin/sh")
        .args(["-c", resume])
        .env("PATH", &path)
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        said.contains(&format!("migrate: resuming {id}")) && said.contains(&key),
        "{said}"
    );

    // ---- --from: the try in use, or refused.
    let r = speed(&["--from", &id]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "--from {id}: not the try {UNIT}'s Rust in use came from ({seed})"
        )),
        "{}",
        r.stderr
    );
    let r = speed(&[
        "--from",
        &seed,
        "--provider",
        "external",
        "--model",
        "claude-opus-5-5",
    ]);
    assert_eq!(
        find(&events(&r), "awaiting").unwrap()["attempt"],
        id.as_str()
    );

    // ---- a direct model connection whose reply cannot hold the files.
    let toml = tmp.join("harness.toml");
    let config = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        config.replace("max_tokens = 8192", "max_tokens = 1000"),
    )
    .unwrap();
    let bytes = std::fs::metadata(unit_dir.join("katajainen_rs/src/logic.rs"))
        .unwrap()
        .len()
        + std::fs::metadata(unit_dir.join("katajainen_rs/src/ffi.rs"))
            .unwrap()
            .len();
    let need = bytes.div_ceil(3);
    let refusal = format!(
        "the answer would not fit: a steer reply carries {UNIT}'s two Rust files whole ({bytes} \
         bytes, about {need} tokens), and max_tokens is 1000 — set max_tokens = {} under [llm] \
         (or [llm.migrate], for this stage alone) in harness.toml, or answer through the \
         hand-off (--provider external)",
        need.div_ceil(1024) * 1024
    );
    let r = speed(&["--provider", "anthropic"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stderr.contains(&refusal), "{}", r.stderr);
    // A note by hand has the same problem.
    let r = run(&[
        "migrate",
        "--allow-unsandboxed",
        UNIT,
        "--provider",
        "anthropic",
        "--from",
        &seed,
        "--steer",
        "a note",
    ]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stderr.contains(&refusal), "{}", r.stderr);
    // Through the hand-off nothing is refused: posed with the stored note
    // (a new try: max_tokens is part of the request).
    let r = speed(&["--provider", "external", "--model", "claude-opus-5-5"]);
    assert!(!r.stderr.contains("would not fit"), "{}", r.stderr);
    let other = find(&events(&r), "awaiting").unwrap()["attempt"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(record(&unit_dir, &other)["steer_note"], note.as_str());
    std::fs::write(&toml, &config).unwrap();

    // ---- the Rust in use edited by hand.
    let logic_rs = unit_dir.join("katajainen_rs/src/logic.rs");
    let kept = std::fs::read_to_string(&logic_rs).unwrap();
    std::fs::write(&logic_rs, format!("{kept}\n// edited by hand\n")).unwrap();
    let r = speed(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "{UNIT}'s Rust in use matches no try (it was changed outside the harness): the \
             harness writes a speed note only over the try the Rust came from. A note can still \
             be given by hand over one of its tries: harness migrate {UNIT} --from {seed} --steer \
             \"<your note>\""
        )),
        "{}",
        r.stderr
    );
    std::fs::write(&logic_rs, &kept).unwrap();

    // ---- the try in use cannot be continued: its files are gone.
    let candidate = unit_dir.join("attempts").join(&seed).join("candidate");
    let aside = unit_dir.join("candidate-aside");
    std::fs::rename(&candidate, &aside).unwrap();
    let r = speed(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "the try {UNIT}'s Rust in use came from, {seed}, cannot be continued: its files are \
             gone"
        )),
        "{}",
        r.stderr
    );
    std::fs::rename(&aside, &candidate).unwrap();

    // ---- …or it was judged against an older test program.
    let driver = unit_dir.join("driver.c");
    let text = std::fs::read_to_string(&driver).unwrap();
    std::fs::write(&driver, format!("{text}\n/* a newer test program */\n")).unwrap();
    let r = speed(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "the try {UNIT}'s Rust in use came from, {seed}, cannot be continued: it was judged \
             against an older test program — make a new try first: harness migrate {UNIT}"
        )),
        "{}",
        r.stderr
    );
    std::fs::write(&driver, &text).unwrap();
}
