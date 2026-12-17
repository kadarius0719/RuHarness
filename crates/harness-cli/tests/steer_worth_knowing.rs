//! `harness migrate <piece> --steer-worth-knowing` end to end on a temp copy
//! of the vendored zopfli target, through the `external` hand-off (no model
//! is called): the refusals (no Rust in use, nothing worth knowing, memory
//! alone, with `--steer` or `--steer-speed`, with replay), the note written
//! from what is worth knowing of the Rust in use — the state per thread
//! asked for with its places, memory left alone — and kept on the try's
//! record, the resume of a waiting one with its stored note, the green
//! ending that says what the revision changed, and the caution after a
//! person's own note that gives memory back. The line that names the
//! command after a green `promote` (and its absence for memory alone) is
//! checked here too. That run is on a piece without the memory grant (its
//! C's calls to C's allocator taken out of the facts); a second run, on the
//! same piece with the grant, asks for its kept memory too.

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

/// The text of every `message` event, one per line.
fn messages(run: &Run) -> String {
    events(run)
        .iter()
        .filter(|e| e["k"] == "message")
        .filter_map(|e| e["text"].as_str().map(str::to_string))
        .collect::<Vec<_>>()
        .join("\n")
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

fn write_response(request: &Path, logic: &str, ffi: &str) {
    let text = format!(
        "src/logic.rs\n```rust\n{logic}```\nsrc/ffi.rs\n```rust\n{ffi}```\n\
         RUHARNESS_END_OF_OUTPUT\n"
    );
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

fn tries(unit_dir: &Path) -> usize {
    std::fs::read_dir(unit_dir.join("attempts"))
        .map(|d| d.count())
        .unwrap_or(0)
}

/// The line (from 1) of `text` that holds `what`.
fn line_of(text: &str, what: &str) -> usize {
    text.lines()
        .position(|l| l.contains(what))
        .unwrap_or_else(|| panic!("no {what}"))
        + 1
}

/// Take piece katajainen's memory grant away: its C's calls to C's
/// allocator are taken out of the facts (the file's hash is kept, so the
/// facts stay current), as for a piece whose C calls none.
fn drop_memory_grant(root: &Path) {
    let path = root.join("migration/facts.jsonl");
    let text = std::fs::read_to_string(&path).unwrap();
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            !(v["k"] == "ref"
                && v["file"] == "src/zopfli/katajainen.c"
                && v["resolved"] == false
                && harness_core::grants::MEMORY_FNS.contains(&v["to"].as_str().unwrap_or("")))
        })
        .collect();
    assert!(
        kept.len() < text.lines().count(),
        "its C calls malloc and free"
    );
    std::fs::write(&path, format!("{}\n", kept.join("\n"))).unwrap();
}

const UNIT: &str = "u001-katajainen";
const START: &str = "    /* Initialize all bitlengths at 0. */\n";
const COUNT: &str = "    CALLS.with(|c| c.set(c.get() + 1));\n";
const LEAK: &str = "    let _kept: &'static mut u8 = Box::leak(Box::new(0u8));\n";
const PER_THREAD: &str = "\nthread_local! {\n    static CALLS: std::cell::Cell<u32> = const { \
                          std::cell::Cell::new(0) };\n}\n";

#[test]
fn ask_for_a_revision_end_to_end() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("steer-worth-knowing-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    copy_dir(&repo_root.join("targets/zopfli"), &tmp);
    let target = tmp.to_str().unwrap();
    let unit_dir = tmp.join("migration/units").join(UNIT);
    let traces = unit_dir.join("traces");
    let _ = std::fs::remove_dir_all(&traces);
    let _ = std::fs::remove_dir_all(unit_dir.join("attempts"));
    let logic = include_str!("fixtures/katajainen_logic.rs");
    let ffi = include_str!("fixtures/katajainen_ffi.rs");
    // The Rust with both kinds: a counter kept per thread, a byte never
    // given back; and its revision, the counter gone, the byte kept.
    let both = format!(
        "{}{PER_THREAD}",
        logic.replacen(START, &format!("{COUNT}{LEAK}{START}"), 1)
    );
    let revised = logic.replacen(START, &format!("{LEAK}{START}"), 1);
    assert_ne!(both, logic);
    let run = |args: &[&str]| {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        all.extend(["--target", target]);
        harness(&all)
    };
    let external = ["--provider", "external", "--model", "claude-opus-5-5"];
    let revise = |extra: &[&str]| {
        let mut args = vec![
            "migrate",
            "--allow-unsandboxed",
            UNIT,
            "--no-promote",
            "--steer-worth-knowing",
        ];
        args.extend_from_slice(extra);
        run(&args)
    };
    let r = run(&["scan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    drop_memory_grant(&tmp);
    let r = run(&["plan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);

    // ---- a piece with no Rust in use.
    let r = run(&[
        "migrate",
        "--allow-unsandboxed",
        "u-cache",
        "--steer-worth-knowing",
    ]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr
            .contains("u-cache has no Rust in use — accept a try first: harness migrate u-cache"),
        "{}",
        r.stderr
    );
    assert!(!r.stderr.contains("measure its speed"), "{}", r.stderr);
    // ---- with --steer or --steer-speed: refused by the parser.
    for other in [&["--steer", "x"][..], &["--steer-speed"][..]] {
        let r = revise(other);
        assert_eq!(r.code, 2, "{}", r.stderr);
        assert!(r.stderr.contains("cannot be used with"), "{}", r.stderr);
    }

    // ---- a plain seed, through the hand-off, accepted: nothing worth
    // knowing in it.
    let r = run(&["migrate", "--allow-unsandboxed", UNIT, "--no-promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    write_response(&pending_request(&traces).unwrap(), logic, ffi);
    let r = run(&["migrate", "--allow-unsandboxed", UNIT, "--no-promote"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let plain = find(&events(&r), "attempt").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = run(&["promote", "--allow-unsandboxed", UNIT, &plain, "--replace"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(!messages(&r).contains("worth knowing"), "{}", r.stdout);
    let before = tries(&unit_dir);
    let r = revise(&external);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "nothing worth knowing in {UNIT}'s Rust: there is no revision to ask for"
        )),
        "{}",
        r.stderr
    );
    assert_eq!(tries(&unit_dir), before, "nothing is changed");
    assert!(pending_request(&traces).is_none());

    // ---- a seed with both kinds, steered by hand from the plain one and
    // accepted: promote names the way to ask for a revision of the state
    // kept per thread, and no more.
    let make = ["--from", plain.as_str(), "--steer", "count the calls"];
    let mut args = vec!["migrate", "--allow-unsandboxed", UNIT, "--no-promote"];
    args.extend_from_slice(&make);
    let r = run(&args);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    write_response(&pending_request(&traces).unwrap(), &both, ffi);
    let r = run(&args);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let seed = find(&events(&r), "attempt").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // Not promoted: its notes, but no way to ask (it is not in use).
    assert!(messages(&r).contains("migrate: worth knowing: Some memory"));
    assert!(!messages(&r).contains("To ask a model"), "{}", r.stdout);
    let r = run(&["promote", "--allow-unsandboxed", UNIT, &seed, "--replace"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let said = messages(&r);
    assert!(
        said.contains(&format!(
            "promote: worth knowing: The judge compares the C and the Rust from outside, so it \
             cannot see this.\npromote: worth knowing: To ask a model to revise the state kept \
             per thread: harness migrate {UNIT} --steer-worth-knowing --target "
        )),
        "{said}"
    );

    // ---- replay poses nothing.
    let r = revise(&["--provider", "replay"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr
            .contains("--steer-worth-knowing poses a new try; replay only verifies a recorded one"),
        "{}",
        r.stderr
    );

    // ---- the note, written from what is worth knowing, posed: it asks
    // for the state per thread and tells the model to leave memory alone.
    let r = revise(&external);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        messages(&r).contains(&format!(
            "migrate: revising {UNIT}'s Rust from {seed} with a note written from what is worth \
             knowing ("
        )),
        "{}",
        r.stdout
    );
    let evs = events(&r);
    let awaiting = find(&evs, "awaiting").expect("awaiting");
    let id = awaiting["attempt"].as_str().unwrap().to_string();
    let key = awaiting["request_key"].as_str().unwrap().to_string();
    let resume = awaiting["resume"].as_str().unwrap();
    assert!(resume.contains(" --steer-worth-knowing"), "{resume}");
    assert!(
        !resume.contains("--steer="),
        "the flag, never the note: {resume}"
    );
    let rec = record(&unit_dir, &id);
    assert_eq!(rec["seeded_from"], seed.as_str());
    assert_eq!(rec["note_by"], "worth-knowing");
    let note = rec["steer_note"].as_str().unwrap().to_string();
    let leak_at = line_of(&both, "Box::leak");
    assert!(!note.contains("Box::leak"), "{note}");
    let thread_at = line_of(&both, "thread_local!");
    assert_eq!(
        note,
        format!(
            "The judge passed this Rust, but it differs from the C in ways the judge cannot \
             see, since it compares the two from outside.\n\n\
             This Rust keeps state once per thread (`thread_local!` at logic.rs:{thread_at}). \
             The C keeps one copy for the whole program. Revise it so that this state is one \
             copy shared by every thread.\n\n\
             Leave the way this Rust takes, keeps and releases memory exactly as it is: do not \
             start releasing memory it keeps now.\n\n\
             Keep every output identical. Keep to every rule of the original request. If a rule \
             makes part of this impossible, do as much as the rules allow and say which rule \
             stopped which part in a comment at the top of src/logic.rs."
        )
    );
    // The request carries the note, with its places, as the guidance.
    let request = std::fs::read_to_string(pending_request(&traces).unwrap()).unwrap();
    assert!(request.contains("[GUIDANCE]"), "{request}");
    assert!(
        !request.contains(&format!("`Box::leak` at logic.rs:{leak_at}")),
        "memory is not asked for: {request}"
    );
    assert!(
        request.contains(&format!("(`thread_local!` at logic.rs:{thread_at})")),
        "{request}"
    );
    // `state status` says where the note came from.
    let r = harness(&["state", "status", "--target", target]);
    assert!(
        r.stdout.contains(&format!(
            "{id}:external:in-progress (note written from what is worth knowing)"
        )),
        "{}",
        r.stdout
    );

    // ---- asked again: the waiting try resumes with its stored note,
    // through the resume hint too.
    let r = revise(&external);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        messages(&r).contains(&format!(
            "migrate: resuming {id}, waiting to revise {UNIT}'s Rust from {seed} (its note, \
             written from what is worth knowing, is kept)"
        )),
        "{}",
        r.stdout
    );
    let evs = events(&r);
    let again = find(&evs, "awaiting").expect("awaiting");
    assert_eq!(again["attempt"], id.as_str());
    assert_eq!(again["request_key"], key.as_str());
    assert_eq!(record(&unit_dir, &id)["steer_note"], note.as_str());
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
    let r = revise(&["--from", &plain]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "--from {plain}: not the try {UNIT}'s Rust in use came from ({seed})"
        )),
        "{}",
        r.stderr
    );
    let mut from_seed = vec!["--from", seed.as_str()];
    from_seed.extend_from_slice(&external);
    let r = revise(&from_seed);
    assert_eq!(
        find(&events(&r), "awaiting").unwrap()["attempt"],
        id.as_str()
    );

    // ---- the answer: the counter gone, the byte kept. Green: what the
    // revision changed, after the usual lines, then the line about
    // promoting; its own notes, never the way to ask again.
    write_response(&pending_request(&traces).unwrap(), &revised, ffi);
    let r = revise(&external);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let said = messages(&r);
    // … and what the judge does not measure about what was asked for.
    let changed = format!(
        "migrate: the revision no longer keeps state per thread; it still keeps some memory \
         (`Box::leak` at logic.rs:{})\nmigrate: worth weighing: one copy shared by every thread \
         sits behind a lock, so a program that works on several threads at once can run slower \
         with it\nmigrate: green attempt recorded; not promoted",
        line_of(&revised, "Box::leak")
    );
    assert!(said.contains(&changed), "{said}");
    assert!(
        said.contains("migrate: worth knowing: Some memory"),
        "{said}"
    );
    assert!(!said.contains("To ask a model"), "{said}");
    assert!(!said.contains("once per thread"), "{said}");
    assert!(!said.contains("Careful"), "memory kept: no caution: {said}");

    // ---- the revision accepted: its Rust keeps memory alone. Nothing to
    // ask for: no line names a way, and asking is refused with why.
    let r = run(&["promote", "--allow-unsandboxed", UNIT, &id, "--replace"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let said = messages(&r);
    assert!(
        said.contains("promote: worth knowing: Some memory"),
        "{said}"
    );
    assert!(
        said.contains(
            "The tool offers no revision for this yet: under its rules the Rust cannot give \
             memory back the way C does."
        ),
        "{said}"
    );
    assert!(!said.contains("To ask a model"), "{said}");
    let before = tries(&unit_dir);
    let r = revise(&external);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "error: {UNIT}'s Rust keeps some memory, and the tool asks for no revision of that \
             yet (under its rules the Rust cannot give memory back the way C does): there is no \
             revision to ask for"
        )),
        "{}",
        r.stderr
    );
    assert_eq!(tries(&unit_dir), before, "nothing is changed");
    assert!(pending_request(&traces).is_none());

    // ---- a person's own note that gives the memory back: green, and the
    // caution after what it changed.
    let mut args = vec!["migrate", "--allow-unsandboxed", UNIT, "--no-promote"];
    args.extend_from_slice(&["--from", id.as_str(), "--steer", "give the byte back"]);
    args.extend_from_slice(&external);
    let r = run(&args);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    write_response(&pending_request(&traces).unwrap(), logic, ffi);
    let r = run(&args);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        messages(&r).contains(
            "migrate: the revision no longer keeps some memory. Careful: the judge does not \
             check what happens when the program's C side frees memory this Rust handed it, \
             and a revision that gives memory back has broken exactly there.\nmigrate: green \
             attempt recorded; not promoted"
        ),
        "{}",
        r.stdout
    );

    // ---- the Rust in use edited by hand: the way out by hand.
    let logic_rs = unit_dir.join("katajainen_rs/src/logic.rs");
    let kept = std::fs::read_to_string(&logic_rs).unwrap();
    std::fs::write(&logic_rs, format!("{kept}\n// edited by hand\n")).unwrap();
    let r = revise(&[]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stderr.contains(&format!(
            "{UNIT}'s Rust in use matches no try (it was changed outside the harness): the \
             harness writes its note on what is worth knowing only over the try the Rust came \
             from. A note can still be given by hand over one of its tries: harness migrate \
             {UNIT} --from "
        )),
        "{}",
        r.stderr
    );
    std::fs::write(&logic_rs, &kept).unwrap();
}

/// The same piece with the memory grant (its C calls `malloc` and `free`):
/// a Rust that only keeps memory is asked about, not refused — the hint
/// names the way, the note asks for the memory through the harness's
/// module with its places and never says to leave it, the request holds
/// the `[MEMORY]` section; the green answer that gives the memory back
/// says what changed and what it costs, with no caution (its crate holds
/// the memory module, so the judge ran the memory checker).
#[test]
fn with_the_memory_grant_kept_memory_is_asked_for_end_to_end() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "steer-worth-knowing-granted-{}",
        std::process::id()
    ));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    copy_dir(&repo_root.join("targets/zopfli"), &tmp);
    let target = tmp.to_str().unwrap();
    let unit_dir = tmp.join("migration/units").join(UNIT);
    let traces = unit_dir.join("traces");
    let _ = std::fs::remove_dir_all(&traces);
    let _ = std::fs::remove_dir_all(unit_dir.join("attempts"));
    let logic = include_str!("fixtures/katajainen_logic.rs");
    let ffi = include_str!("fixtures/katajainen_ffi.rs");
    // The Rust that only keeps memory: a byte never given back.
    let memory = logic.replacen(START, &format!("{LEAK}{START}"), 1);
    assert_ne!(memory, logic);
    let run = |args: &[&str]| {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        all.extend(["--target", target]);
        harness(&all)
    };
    let external = ["--provider", "external", "--model", "claude-opus-5-5"];
    let revise = || {
        let mut args = vec![
            "migrate",
            "--allow-unsandboxed",
            UNIT,
            "--no-promote",
            "--steer-worth-knowing",
        ];
        args.extend_from_slice(&external);
        run(&args)
    };
    let r = run(&["scan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = run(&["plan"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);

    // ---- a plain seed, then the one that keeps a byte, steered by hand
    // from it and accepted.
    let r = run(&["migrate", "--allow-unsandboxed", UNIT, "--no-promote"]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    write_response(&pending_request(&traces).unwrap(), logic, ffi);
    let r = run(&["migrate", "--allow-unsandboxed", UNIT, "--no-promote"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let plain = find(&events(&r), "attempt").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut args = vec!["migrate", "--allow-unsandboxed", UNIT, "--no-promote"];
    args.extend_from_slice(&["--from", plain.as_str(), "--steer", "keep a byte"]);
    args.extend_from_slice(&external);
    let r = run(&args);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    write_response(&pending_request(&traces).unwrap(), &memory, ffi);
    let r = run(&args);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let seed = find(&events(&r), "attempt").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        attempt_candidate(&unit_dir, &seed)
            .join("src/cmem.rs")
            .is_file(),
        "a new try of a granted piece holds the memory module"
    );
    let r = run(&["promote", "--allow-unsandboxed", UNIT, &seed, "--replace"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let said = messages(&r);
    let leak_at = line_of(&memory, "Box::leak");
    // The long form without "no revision for this yet", then the way to
    // ask for a revision of the whole Rust.
    assert!(
        said.contains(&format!(
            "promote: worth knowing: Some memory this Rust takes may never be given back while \
             the program runs (`Box::leak` at logic.rs:{leak_at}). C code usually gives memory \
             back with `free`. A program that runs and ends will not notice; one that runs for \
             hours can grow.\npromote: worth knowing: The judge compares the C and the Rust \
             from outside, so it cannot see this.\npromote: worth knowing: To ask a model to \
             revise this Rust: harness migrate {UNIT} --steer-worth-knowing --target "
        )),
        "{said}"
    );
    assert!(!said.contains("offers no revision"), "{said}");

    // ---- asked: not refused; the note asks for the memory.
    let r = revise();
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        messages(&r).contains(&format!(
            "migrate: revising {UNIT}'s Rust from {seed} with a note written from what is worth \
             knowing ("
        )),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    let awaiting = find(&events(&r), "awaiting").expect("awaiting").clone();
    let id = awaiting["attempt"].as_str().unwrap().to_string();
    let rec = record(&unit_dir, &id);
    assert_eq!(rec["seeded_from"], seed.as_str());
    assert_eq!(rec["note_by"], "worth-knowing");
    let note = rec["steer_note"].as_str().unwrap().to_string();
    let paragraph = format!(
        "This Rust keeps memory it takes (`Box::leak` at logic.rs:{leak_at}). The C gives its \
         memory back with `free`, and the C side of the program may release what this piece \
         hands out, or hand it blocks to release. Revise it so that memory which crosses the C \
         interface is taken from C's allocator and given back to it through crate::cmem, as the \
         [MEMORY] section says, and nothing the C frees is kept."
    );
    assert_eq!(
        note,
        format!(
            "The judge passed this Rust, but it differs from the C in ways the judge cannot \
             see, since it compares the two from outside.\n\n\
             {paragraph}\n\n\
             Keep every output identical. Keep to every rule of the original request. If a rule \
             makes part of this impossible, do as much as the rules allow and say which rule \
             stopped which part in a comment at the top of src/logic.rs."
        )
    );
    assert!(!note.contains("Leave the way"), "{note}");
    // The request: the [MEMORY] section, and the note with its places.
    let request = std::fs::read_to_string(pending_request(&traces).unwrap()).unwrap();
    assert!(request.contains("[MEMORY]"), "{request}");
    assert!(request.contains("[GUIDANCE]"), "{request}");
    assert!(
        request.contains(&format!(
            "This Rust keeps memory it takes (`Box::leak` at logic.rs:{leak_at})"
        )),
        "{request}"
    );
    assert!(!request.contains("Leave the way"), "{request}");

    // ---- the answer gives the byte back, its wrapper giving back what
    // the call lists through the module (nothing, here). Green: what
    // changed (no longer kept; now given back by the Rust itself, at its
    // place), then what it costs, no caution.
    let call = "    crate::logic::length_limited_code_lengths(freqs, maxbits, bits)\n";
    let finished = ffi.replacen(
        call,
        "    crate::cmem::finish((\n        \
         crate::logic::length_limited_code_lengths(freqs, maxbits, bits),\n        \
         crate::cmem::Released::new(crate::cmem::Allocator::C),\n    ))\n",
        1,
    );
    assert_ne!(finished, ffi);
    let finish_at = line_of(&finished, "cmem::finish");
    write_response(&pending_request(&traces).unwrap(), logic, &finished);
    let r = revise();
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let said = messages(&r);
    assert!(
        said.contains(&format!(
            "migrate: the revision no longer keeps some memory; it now gives memory back itself \
             (`cmem::finish` at ffi.rs:{finish_at})\nmigrate: worth weighing: the compiler \
             cannot check that each release is right; the judge runs the test program under a \
             memory checker with the new Rust linked, which sees what that program does and no \
             more\nmigrate: green attempt recorded; not promoted"
        )),
        "{said}"
    );
    assert!(
        !said.contains("Careful"),
        "the releases were checked: {said}"
    );

    // ---- accepted: the long form, no closing sentence, no line naming
    // a revision; asked again, refused saying the Rust does it already.
    let revised = find(&events(&r), "attempt").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = run(&[
        "promote",
        "--allow-unsandboxed",
        UNIT,
        &revised,
        "--replace",
    ]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let said = messages(&r);
    assert!(
        said.contains(&format!(
            "promote: worth knowing: This Rust takes memory from C's allocator and gives it back \
             itself (`cmem::finish` at ffi.rs:{finish_at}). The compiler cannot check that each \
             release is right. The judge ran the test program under a memory checker with this \
             Rust linked, which sees what that program does and no more."
        )),
        "{said}"
    );
    // The last line said: no closing sentence, no line naming a revision.
    assert!(said.trim_end().ends_with("does and no more."), "{said}");
    assert_eq!(said.matches("worth knowing:").count(), 1, "{said}");
    assert!(!said.contains("--steer-worth-knowing"), "{said}");
    let r = revise();
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "{UNIT}'s Rust gives memory back itself already: there is no revision to ask for"
        )),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
}

/// The candidate folder of try `id`.
fn attempt_candidate(unit_dir: &Path, id: &str) -> PathBuf {
    unit_dir.join("attempts").join(id).join("candidate")
}
