//! CLI hardening (docs/CLI-HARDENING.md) end to end on a temp copy of the
//! vendored zopfli target: the `--json` events stream, `migrate
//! --no-promote` + `harness promote` with its refusals, promotion crash
//! recovery by evidence, the writer lock, and cancellation that kills the
//! sandboxed process group and dies BY the signal.

#[path = "../../harness-oracle/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    // A copied ledger is adopted for this test process, as the person's
    // `--adopt` would (docs/PROJECT-MAP-DESIGN.md §3.7).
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
    // Every child inherits the test process's own adoption file, never the
    // person's (docs/PROJECT-MAP-DESIGN.md §3.7).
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

/// Every stdout line parsed as JSON (a stray human line fails the test).
fn events(run: &Run) -> Vec<serde_json::Value> {
    run.stdout
        .lines()
        .map(|l| {
            serde_json::from_str(l).unwrap_or_else(|e| panic!("not an event line: {l:?}: {e}"))
        })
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

fn emission(logic: &str, ffi: &str) -> String {
    format!(
        "src/logic.rs\n```rust\n{logic}```\nsrc/ffi.rs\n```rust\n{ffi}```\nRUHARNESS_END_OF_OUTPUT\n"
    )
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

/// The `unit` event of `harness --json state status` for `unit`.
fn unit_event(target: &str, unit: &str) -> serde_json::Value {
    let r = harness(&["--json", "state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    events(&r)
        .into_iter()
        .find(|e| e["k"] == "unit" && e["id"] == unit)
        .unwrap_or_else(|| panic!("no unit event for {unit}:\n{}", r.stdout))
}

fn comm_of(pid: u32) -> String {
    let out = Command::new("ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .output()
        .expect("ps");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn children_of(pid: u32) -> Vec<u32> {
    let out = Command::new("pgrep")
        .args(["-P", &pid.to_string()])
        .output()
        .expect("pgrep");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

#[test]
fn hardening_on_zopfli() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("ruharness-hardening-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    copy_dir(&repo_root.join("targets/zopfli"), &tmp);
    let target = tmp.to_str().unwrap();
    let unit = "u001-katajainen";
    let unit_dir = tmp.join("migration/units").join(unit);
    let crate_dir = unit_dir.join("katajainen_rs");

    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = harness(&["plan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    // A clean release leaves an empty holder line.
    assert_eq!(
        std::fs::read_to_string(tmp.join("migration/.lock")).unwrap(),
        ""
    );

    // ---- 1. `--json state status` is NDJSON only, with the pinned shapes.
    let r = harness(&["--json", "state", "status", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let header = &evs[0];
    assert_eq!(header["k"], "header");
    assert_eq!(header["schema"], "ruharness-events");
    assert_eq!(header["schema_version"], 1);
    assert_eq!(header["command"], "state");
    assert_eq!(
        header["args"],
        serde_json::json!(["status", "--target", target])
    );
    assert!(find(&evs, "facts").is_some(), "{}", r.stdout);
    let u = evs
        .iter()
        .find(|e| e["k"] == "unit" && e["id"] == unit)
        .unwrap_or_else(|| panic!("no unit event for {unit}:\n{}", r.stdout));
    for key in [
        "status",
        "source_fresh",
        "verdict",
        "contradiction",
        "attempts",
    ] {
        assert!(u.get(key).is_some(), "unit event lacks {key}: {u}");
    }
    assert_eq!(u["verdict"]["state"], "present", "{u}");
    let last = evs.last().unwrap();
    assert_eq!(last["k"], "result");
    assert_eq!(last["exit"], 0);

    // ---- 2. migrate --no-promote through the external hand-off, in json mode.
    let traces_dir = unit_dir.join("traces");
    let _ = std::fs::remove_dir_all(&traces_dir);
    let _ = std::fs::remove_dir_all(unit_dir.join("attempts"));
    let logic = include_str!("fixtures/katajainen_logic.rs");
    let ffi = include_str!("fixtures/katajainen_ffi.rs");
    let migrate = [
        "--json",
        "migrate",
        "--allow-unsandboxed",
        unit,
        "--target",
        target,
        "--no-promote",
    ];
    let r = harness(&migrate);
    assert_eq!(r.code, 1, "expected awaiting: {}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let awaiting = find(&evs, "awaiting").expect("awaiting event");
    assert!(
        awaiting["resume"]
            .as_str()
            .unwrap()
            .contains("--no-promote"),
        "{awaiting}"
    );
    assert!(
        awaiting["attempt"].as_str().unwrap().starts_with("a-"),
        "{awaiting}"
    );
    assert_eq!(find(&evs, "error").unwrap()["kind"], "awaiting");
    assert_eq!(evs.last().unwrap()["exit"], 1);
    assert!(r.stderr.contains("awaiting response"), "{}", r.stderr);
    assert!(r.stderr.contains("--no-promote"), "{}", r.stderr);

    let request = pending_request(&traces_dir).expect("translate request written");
    write_response(&request, &emission(logic, ffi));
    let r = harness(&migrate);
    assert_eq!(
        r.code, 0,
        "migrate should be green: {}\n{}",
        r.stdout, r.stderr
    );
    let evs = events(&r);
    let start = find(&evs, "turn-start").expect("turn-start");
    assert_eq!(start["index"], 1);
    assert_eq!(start["kind"], "translate");
    assert_eq!(start["unit"], unit);
    let end = find(&evs, "turn-end").expect("turn-end");
    assert_eq!(end["result"], "green");
    assert!(
        end["request_key"].is_string() && end["response_hash"].is_string(),
        "{end}"
    );
    let attempt = find(&evs, "attempt").expect("attempt event");
    assert_eq!(attempt["outcome"], "green");
    assert_eq!(attempt["promoted"], false);
    assert_eq!(attempt["promotion"], "not promoted: --no-promote");
    let id = attempt["id"].as_str().unwrap().to_string();
    // The final turn's stored verdict: one `check` per check, then the
    // `verdict` line naming attempt-verdict.json, before `attempt`.
    let pos = |k: &str| evs.iter().position(|e| e["k"] == k).unwrap();
    assert!(
        evs.iter().any(|e| e["k"] == "check" && e["unit"] == unit),
        "{}",
        r.stdout
    );
    let verdict = find(&evs, "verdict").expect("verdict event");
    assert!(
        verdict["path"]
            .as_str()
            .unwrap()
            .ends_with("attempt-verdict.json"),
        "{verdict}"
    );
    assert_eq!(verdict["green"], true);
    assert!(pos("turn-end") < pos("check") && pos("verdict") < pos("attempt"));
    assert_eq!(end["request_key"], evs_turn_key(&unit_dir, &id));
    let attempt_dir = unit_dir.join("attempts").join(&id);
    assert!(std::fs::read_to_string(attempt_dir.join("attempt.json"))
        .unwrap()
        .contains("\"promoted\": false"));
    assert!(!unit_dir.join(format!(".promote-{id}")).exists());

    // ---- 3. promote's refusals, before any write.
    let r = harness(&[
        "promote",
        "--allow-unsandboxed",
        unit,
        "../x",
        "--target",
        target,
    ]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("is not an attempt id"), "{}", r.stderr);
    let r = harness(&[
        "promote",
        "--allow-unsandboxed",
        unit,
        "a-000000000000",
        "--target",
        target,
    ]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("has no attempt"), "{}", r.stderr);
    let r = harness(&[
        "promote",
        "--allow-unsandboxed",
        unit,
        &id,
        "--target",
        target,
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("--replace"), "{}", r.stderr);
    // Binding: a driver that changed since the record → stale, typed.
    let driver = unit_dir.join("driver.c");
    let driver_src = std::fs::read(&driver).unwrap();
    let mut touched = driver_src.clone();
    touched.extend_from_slice(b"\n/* touched */\n");
    std::fs::write(&driver, &touched).unwrap();
    let r = harness(&[
        "--json",
        "promote",
        "--allow-unsandboxed",
        unit,
        &id,
        "--target",
        target,
        "--replace",
    ]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains("bound to superseded inputs"),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains("driver is not the current one"),
        "{}",
        r.stderr
    );
    assert_eq!(find(&events(&r), "error").unwrap()["kind"], "stale");
    std::fs::write(&driver, &driver_src).unwrap();
    assert!(!unit_dir.join(format!(".promote-{id}")).exists());
    assert!(!unit_dir.join(".katajainen_rs.prev").exists());

    // ---- 4. the explicit act: promote --replace verifies in place.
    // The try was built where it stands; what the status says of the tries
    // is kept, to compare once its build folder is gone.
    let try_build = attempt_dir.join("candidate/target");
    assert!(try_build.is_dir(), "the try was built in its own folder");
    let tries_before = unit_event(target, unit)["attempts"].clone();
    let r = harness(&[
        "--json",
        "promote",
        "--allow-unsandboxed",
        unit,
        &id,
        "--target",
        target,
        "--replace",
    ]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let p = find(&evs, "promote").expect("promote event");
    assert_eq!(p["result"], "verified");
    assert!(evs.iter().any(|e| e["k"] == "check"), "{}", r.stdout);
    assert_eq!(find(&evs, "verdict").unwrap()["green"], true);
    assert!(std::fs::read_to_string(attempt_dir.join("attempt.json"))
        .unwrap()
        .contains("\"promoted\": true"));
    assert!(!unit_dir.join(format!(".promote-{id}")).exists());
    assert!(!unit_dir.join(".katajainen_rs.prev").exists());
    assert!(crate_dir.join("src/logic.rs").exists());
    let r = harness(&["state", "status", "--target", target]);
    assert!(r.stdout.contains("verdict=green (fresh)"), "{}", r.stdout);
    assert!(!r.stdout.contains("CONTRADICTION"), "{}", r.stdout);
    // ---- 4a. accepting removed the try's build folder, said in one line,
    //      and nothing else: its sources and record stay, the status says
    //      the same of the tries, the piece's crate keeps its build, and
    //      the try is checked again (a replay) as before.
    let said: Vec<&str> = evs
        .iter()
        .filter(|e| e["k"] == "message")
        .filter_map(|e| e["text"].as_str())
        .collect();
    assert!(
        said.contains(
            &"promote: removed the build folder of this piece's 1 try (sources and records stay)"
        ),
        "{said:?}"
    );
    assert!(!try_build.exists());
    assert!(attempt_dir.join("candidate/src/logic.rs").is_file());
    assert!(attempt_dir.join("candidate/Cargo.toml").is_file());
    assert!(crate_dir.join("target").is_dir());
    assert_eq!(unit_event(target, unit)["attempts"], tries_before);
    let r = harness(&[
        "migrate",
        "--allow-unsandboxed",
        unit,
        "--target",
        target,
        "--provider",
        "replay",
        "--attempt",
        &id,
    ]);
    assert_eq!(r.code, 0, "replay: {}\n{}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("removed the build"), "{}", r.stdout);
    // ---- 4b. the status report's shapes: contradiction, write in flight,
    //      a stale input list — every one pinned in JSON.
    let plan_path = tmp.join("migration/plan.toml");
    let plan_src = std::fs::read_to_string(&plan_path).unwrap();
    std::fs::write(
        &plan_path,
        plan_src.replacen("status = \"verified\"", "status = \"in-progress\"", 1),
    )
    .unwrap();
    let u = unit_event(target, unit);
    assert_eq!(u["status"], "in-progress");
    assert_eq!(u["contradiction"], true, "{u}");
    assert!(u.get("write_in_flight").is_none(), "{u}");
    assert_eq!(u["verdict"]["state"], "present");
    assert_eq!(u["verdict"]["green"], true);
    assert_eq!(u["verdict"]["stale"], serde_json::json!([]));
    let r = harness(&["state", "status", "--target", target]);
    assert!(r.stdout.contains("CONTRADICTION"), "{}", r.stdout);
    // A LIVE writer holding the ledger turns the same picture into
    // "write in flight" (CONC-H1); releasing it restores the contradiction.
    {
        let held = harness_core::ledger::WriterLock::acquire(
            &harness_core::ledger::Ledger::new(&tmp),
            &format!("verify {unit}"),
        )
        .unwrap();
        let u = unit_event(target, unit);
        assert_eq!(u["write_in_flight"]["pid"], std::process::id(), "{u}");
        assert_eq!(u["write_in_flight"]["command"], format!("verify {unit}"));
        assert_eq!(u["contradiction"], false);
        let r = harness(&["state", "status", "--target", target]);
        assert!(r.stdout.contains("write in flight (pid"), "{}", r.stdout);
        assert!(!r.stdout.contains("CONTRADICTION"), "{}", r.stdout);
        drop(held);
    }
    let u = unit_event(target, unit);
    assert_eq!(u["contradiction"], true);
    assert!(u.get("write_in_flight").is_none());
    std::fs::write(&plan_path, &plan_src).unwrap();
    // A stale driver under a verified status: the stale list names it.
    std::fs::write(&driver, &touched).unwrap();
    let u = unit_event(target, unit);
    assert_eq!(u["verdict"]["stale"], serde_json::json!(["driver"]), "{u}");
    assert_eq!(u["contradiction"], true);
    assert_eq!(u["source_fresh"], true);
    std::fs::write(&driver, &driver_src).unwrap();

    // ---- 4c. a red in-place verdict rolls back: `check` events and
    //      `promote{rolled-back}`, but no `verdict` line (nothing stored);
    //      the committed verdict stays green.
    let candidate = attempt_dir.join("candidate");
    let cand_logic = candidate.join("src/logic.rs");
    let cand_src = std::fs::read(&cand_logic).unwrap();
    let mut broken = cand_src.clone();
    broken.extend_from_slice(b"\nfn __broken( {\n");
    std::fs::write(&cand_logic, &broken).unwrap();
    let record_path = attempt_dir.join("attempt.json");
    let record_src = std::fs::read_to_string(&record_path).unwrap();
    let mut record: serde_json::Value = serde_json::from_str(&record_src).unwrap();
    record["candidate_digest"] =
        serde_json::Value::String(harness_core::hash::crate_content_hash(&candidate).unwrap());
    std::fs::write(&record_path, serde_json::to_string_pretty(&record).unwrap()).unwrap();
    let r = harness(&[
        "--json",
        "promote",
        "--allow-unsandboxed",
        unit,
        &id,
        "--target",
        target,
        "--replace",
    ]);
    assert_eq!(
        r.code,
        i32::from(harness_core::error::EXIT_RED),
        "{}\n{}",
        r.stdout,
        r.stderr
    );
    let evs = events(&r);
    assert_eq!(find(&evs, "promote").unwrap()["result"], "rolled-back");
    assert!(
        evs.iter()
            .any(|e| e["k"] == "check" && e["passed"] == false),
        "{}",
        r.stdout
    );
    assert!(
        find(&evs, "verdict").is_none(),
        "no verdict was stored:\n{}",
        r.stdout
    );
    assert!(
        harness_core::Verdict::load(&unit_dir.join("oracle-latest.json"))
            .unwrap()
            .green
    );
    assert!(crate_dir.join("src/logic.rs").exists());
    assert!(!unit_dir.join(format!(".promote-{id}")).exists());
    assert!(!unit_dir.join(".katajainen_rs.prev").exists());
    std::fs::write(&cand_logic, &cand_src).unwrap();
    std::fs::write(&record_path, &record_src).unwrap();

    // 5. already promoted.
    let r = harness(&[
        "promote",
        "--allow-unsandboxed",
        unit,
        &id,
        "--target",
        target,
    ]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("already promoted"), "{}", r.stderr);

    // ---- 6. crash recovery by evidence.
    // (a) A marker left after the tail completed: finished, marker removed
    //     — and, the promotion done, the try's build folder (one stood in
    //     for here) removed as the promotion itself would have.
    let marker = unit_dir.join(format!(".promote-{id}"));
    std::fs::create_dir(&marker).unwrap();
    std::fs::create_dir_all(try_build.join("release")).unwrap();
    let r = harness(&["verify", "--allow-unsandboxed", unit, "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("finished its bookkeeping"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains(
            "recover: removed the build folder of this piece's 1 try (sources and records stay)"
        ),
        "{}",
        r.stdout
    );
    assert!(!try_build.exists());
    assert!(!marker.exists());
    // (b) A marker with the candidate swapped in but no verdict bound to it:
    //     the in-place verify never completed → rolled back (a FIRST
    //     promotion has no `.prev`, so the crate is gone) — and the next
    //     promote re-establishes everything.
    std::fs::create_dir(&marker).unwrap();
    std::fs::remove_file(unit_dir.join("oracle-latest.json")).unwrap();
    let r = harness(&[
        "promote",
        "--allow-unsandboxed",
        unit,
        &id,
        "--target",
        target,
        "--replace",
    ]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("recover: rolled back"), "{}", r.stdout);
    assert!(r.stdout.contains("promoted and verified"), "{}", r.stdout);
    assert!(!marker.exists());
    assert!(crate_dir.join("src/logic.rs").exists());
    let r = harness(&["state", "status", "--target", target]);
    assert!(!r.stdout.contains("CONTRADICTION"), "{}", r.stdout);

    // ---- 7. the writer lock and cancellation. `sleep` is not on the
    //      driver libc allowlist, so the design's "sleeping driver" is a
    //      spin: it lives until the 120 s oracle timeout, and the only way
    //      its group ends within the test is the harness's kill.
    std::fs::write(
        unit_dir.join("driver.c"),
        "int main(void) { volatile unsigned long x = 0; for (;;) { x++; } }\n",
    )
    .unwrap();
    let long = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(["verify", "--allow-unsandboxed", unit, "--target", target])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn harness verify");
    let pid = long.id();
    // Wait until it holds the lock and the spinning C driver is there, a child
    // of the launcher it started (the build and the toolchain probes come
    // first).
    let mut kids = Vec::new();
    for _ in 0..900 {
        let holder = std::fs::read_to_string(tmp.join("migration/.lock")).unwrap_or_default();
        kids = children_of(pid)
            .into_iter()
            .flat_map(children_of)
            .filter(|k| comm_of(*k).ends_with("drv_c"))
            .collect();
        if holder.contains(&format!("\"pid\":{pid}")) && !kids.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!kids.is_empty(), "verify never ran the spinning driver");
    let r = harness(&["--json", "scan", "--target", target]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "ledger is locked by another harness command (pid {pid}, `verify {unit}`"
        )),
        "{}",
        r.stderr
    );
    let evs = events(&r);
    let err = find(&evs, "error").unwrap();
    assert_eq!(err["kind"], harness_core::error::ERROR_KIND_LOCKED);
    assert_eq!(err["holder"]["pid"], pid);
    // Ctrl-C: the group dies, the harness dies BY SIGINT.
    assert!(
        kids.iter().all(|k| alive(*k)),
        "driver not alive at cancellation time"
    );
    assert!(Command::new("/bin/kill")
        .args(["-INT", &pid.to_string()])
        .status()
        .unwrap()
        .success());
    let out = long.wait_with_output().unwrap();
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(out.status.signal(), Some(2), "{out:?}");
        assert!(out.status.code().is_none());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("SIGINT"), "{stderr}");
    for kid in kids {
        let mut gone = false;
        for _ in 0..50 {
            if !alive(kid) {
                gone = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(gone, "child {kid} survived the cancellation");
    }
    // The kernel released the lock with the holder's death; the stale line
    // names the dead pid until the next holder truncates it.
    assert!(std::fs::read_to_string(tmp.join("migration/.lock"))
        .unwrap()
        .contains(&format!("\"pid\":{pid}")));
    // The dead holder's line is diagnostics, not a writer at work: a real
    // contradiction is still reported as one (LOCK-READ-1). The verdict is
    // fresh again once the original driver is back.
    std::fs::write(&driver, &driver_src).unwrap();
    std::fs::write(
        &plan_path,
        plan_src.replacen("status = \"verified\"", "status = \"in-progress\"", 1),
    )
    .unwrap();
    let u = unit_event(target, unit);
    assert_eq!(u["contradiction"], true, "{u}");
    assert!(u.get("write_in_flight").is_none(), "{u}");
    std::fs::write(&plan_path, &plan_src).unwrap();
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert_eq!(
        std::fs::read_to_string(tmp.join("migration/.lock")).unwrap(),
        ""
    );

    // ---- 8. observe's hand-off is typed too: `awaiting` with no attempt.
    let _ = std::fs::remove_dir_all(tmp.join("migration/observer/traces"));
    let r = harness(&["detect", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let r = harness(&["--json", "observe", "--target", target]);
    assert_eq!(r.code, 1, "{}\n{}", r.stdout, r.stderr);
    let evs = events(&r);
    let awaiting = find(&evs, "awaiting").expect("awaiting event");
    assert!(awaiting["attempt"].is_null(), "{awaiting}");
    assert!(awaiting["path"]
        .as_str()
        .unwrap()
        .ends_with(".response.json"));
    assert_eq!(find(&evs, "error").unwrap()["kind"], "awaiting");
    assert!(
        r.stderr
            .contains("observe: external provider mode — write the reply beside its request")
            && r.stderr.contains("as the envelope {\"text\": <the reply>"),
        "{}",
        r.stderr
    );
}

/// A consumer that stopped reading must not keep the harness alive: with
/// stdout a full pipe nobody drains, the very first `--json` write parks the
/// main thread holding the stdout mutex; SIGINT must still end the process
/// BY the signal (the courtesy output is bounded).
#[cfg(unix)]
#[test]
fn a_signal_ends_the_harness_even_when_stdout_is_stalled() {
    use std::io::Write;
    use std::os::unix::process::ExitStatusExt;
    let (reader, writer) = std::io::pipe().unwrap();
    let mut filler = writer.try_clone().unwrap();
    // Fill the pipe (the filler parks once it is full; the test exits later).
    std::thread::spawn(move || {
        let chunk = vec![b'x'; 1 << 16];
        for _ in 0..64 {
            if filler.write_all(&chunk).is_err() {
                break;
            }
        }
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    let mut child = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(["--json", "state", "status", "--target", "."])
        .stdout(Stdio::from(writer))
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn harness");
    let pid = child.id();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        child.try_wait().unwrap().is_none(),
        "the harness should be parked on its stalled stdout"
    );
    assert!(Command::new("/bin/kill")
        .args(["-INT", &pid.to_string()])
        .status()
        .unwrap()
        .success());
    let mut status = None;
    for _ in 0..100 {
        if let Some(s) = child.try_wait().unwrap() {
            status = Some(s);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let status = status.expect("the harness did not die within 10 s");
    assert_eq!(status.signal(), Some(2), "{status:?}");
    drop(reader);
}

/// `nohup`-style: an inherited SIG_IGN on SIGHUP is honoured when our output
/// is not a terminal (the handler is not installed for it), so a detached
/// run survives a hangup; SIGTERM still ends it BY the signal.
#[cfg(unix)]
#[test]
fn an_ignored_sighup_stays_ignored_when_detached() {
    use std::os::unix::process::ExitStatusExt;
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("ruharness-sighup-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    copy_dir(&repo_root.join("targets/zopfli"), &tmp);
    let target = tmp.to_str().unwrap();
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let mut child = Command::new("/bin/sh")
        .args([
            "-c",
            "trap '' HUP; exec \"$0\" \"$@\"",
            env!("CARGO_BIN_EXE_harness"),
            "verify",
            "--allow-unsandboxed",
            "u001-katajainen",
            "--target",
            target,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn via sh");
    let pid = child.id();
    for _ in 0..600 {
        let holder = std::fs::read_to_string(tmp.join("migration/.lock")).unwrap_or_default();
        if holder.contains(&format!("\"pid\":{pid}")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(Command::new("/bin/kill")
        .args(["-HUP", &pid.to_string()])
        .status()
        .unwrap()
        .success());
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert!(
        child.try_wait().unwrap().is_none(),
        "a detached run died on an ignored SIGHUP"
    );
    assert!(Command::new("/bin/kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .unwrap()
        .success());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.signal(), Some(15), "{out:?}");
}

/// Review: a signal during `features map` leaves no random folder behind —
/// the process dies by the signal, so the folder's drop never runs; the
/// signal thread removes it.
#[cfg(unix)]
#[test]
fn a_signal_during_a_map_leaves_no_scratch_folder() {
    use std::os::unix::process::ExitStatusExt;
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = std::env::temp_dir().join(format!("ruharness-map-sig-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    let target_dir = tmp.join("t");
    copy_dir(&repo_root.join("targets/zopfli"), &target_dir);
    let own_tmp = tmp.join("tmp");
    std::fs::create_dir_all(&own_tmp).unwrap();
    let own_tmp = own_tmp.canonicalize().unwrap();
    let target = target_dir.to_str().unwrap();
    let r = harness(&["scan", "--target", target]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let scratch = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("ruharness-map-"))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_harness"))
        // Linux has no sandbox: the map runs unconfined there.
        .args(["features", "map", "--allow-unsandboxed", "--target", target])
        .env("TMPDIR", &own_tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn harness");
    let pid = child.id();
    let mut seen = false;
    for _ in 0..6000 {
        if !scratch(&own_tmp).is_empty() {
            seen = true;
            break;
        }
        if child.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(seen, "the map made no scratch folder under its TMPDIR");
    assert!(Command::new("/bin/kill")
        .args(["-INT", &pid.to_string()])
        .status()
        .unwrap()
        .success());
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(2), "{status:?}");
    assert!(
        scratch(&own_tmp).is_empty(),
        "left behind: {:?}",
        scratch(&own_tmp)
    );
}

/// §4 (§3.4 step 2), review: a probed compile that does not finish is
/// refused by name — "raise [oracle] timeout_secs" — never read as a
/// compile error. A `cc` on PATH that hangs only on the probed compiles
/// (the only ones with `-ferror-limit=0` or `-fmax-errors=0`).
#[cfg(unix)]
#[test]
fn a_probed_compile_that_hangs_is_refused_by_name() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = std::env::temp_dir().join(format!("ruharness-map-hang-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    let target = tmp.join("t");
    std::fs::create_dir_all(target.join("src")).unwrap();
    std::fs::create_dir_all(target.join("migration/features")).unwrap();
    std::fs::write(
        target.join("harness.toml"),
        "schema_version = 1\n[target]\nname = \"p\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\"]\ntimeout_secs = 5\n",
    )
    .unwrap();
    std::fs::write(
        target.join("src/main.c"),
        "int f(int x) { return x + 1; }\nint main(void) { return f(-1); }\n",
    )
    .unwrap();
    std::fs::write(
        target.join("migration/features/features.toml"),
        "schema_version = 1\n[[feature]]\nid = \"run\"\nname = \"Run\"\n\
         [[scenario]]\nfeature = \"run\"\nid = \"none\"\nargs = []\n",
    )
    .unwrap();
    let t = target.to_str().unwrap();
    harness_core::adopt::testing::adopt(&target);
    let r = harness(&["scan", "--target", t]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    // Which compile hangs: a probed compile (the only ones with clang's
    // -ferror-limit=0 or gcc's -fmax-errors=0), then the copy's listing (-E
    // with the probe header).
    // Last, a probed compile whose compiler proper (cc1) is killed: the
    // driver exits 1 and says so — refused in those words, never searched.
    let hang = "sleep 100; exit 0";
    let killed = "echo 'clang: error: unable to execute command: Killed: 9' >&2; exit 1";
    for (name, pattern, action, words) in [
        (
            "probed",
            "*\" -ferror-limit=0 \"*|*\" -fmax-errors=0 \"*",
            hang,
            "src/main.c did not finish in 5 s — raise [oracle] timeout_secs",
        ),
        (
            "listing",
            "*\" -include \"*\" -E \"*",
            hang,
            "the compiler's listing of main.c did not finish in 5 s — raise [oracle] timeout_secs",
        ),
        (
            "killed",
            "*\" -ferror-limit=0 \"*|*\" -fmax-errors=0 \"*",
            killed,
            "src/main.c was ended from outside (clang: error: unable to execute command: Killed: 9)",
        ),
    ] {
        let fake = tmp.join(format!("bin-{name}"));
        std::fs::create_dir_all(&fake).unwrap();
        let cc = fake.join("cc");
        std::fs::write(
            &cc,
            format!(
                "#!/bin/sh\ncase \" $* \" in\n  {pattern}) {action} ;;\nesac\n\
                 exec /usr/bin/cc \"$@\"\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&cc, std::fs::Permissions::from_mode(0o755)).unwrap();
        // A fresh script's first exec can take seconds here (the system's
        // first-run check): run it once before the timed map.
        let _ = Command::new(&cc).arg("--version").output();
        let path = format!("{}:/usr/bin:/bin", fake.display());
        let started = std::time::Instant::now();
        let out = Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["features", "map", "--allow-unsandboxed", "--target", t])
            .env("PATH", &path)
            .output()
            .expect("spawn harness");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {stderr}");
        assert!(stderr.contains(words), "{name}: {stderr}");
        assert!(
            !stderr.contains("cannot find what the program includes"),
            "{stderr}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(60));
    }
}

/// The first turn's `request_key` as the ledger journaled it.
fn evs_turn_key(unit_dir: &Path, id: &str) -> serde_json::Value {
    let text =
        std::fs::read_to_string(unit_dir.join("attempts").join(id).join("attempt.json")).unwrap();
    let record: serde_json::Value = serde_json::from_str(&text).unwrap();
    record["turns"][0]["request_key"].clone()
}

/// Fix pass 2's check: every compiler and linker run of a features map gets
/// its `TMPDIR` inside the map's random folder, so a driver's own
/// temporaries (an object per `.c`) leave with it on every way out.
#[cfg(unix)]
#[test]
fn a_maps_compilers_keep_their_temporaries_in_its_folder() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = std::env::temp_dir().join(format!("ruharness-map-tmpdir-{}", std::process::id()));
    let _cleanup = common::Scratch::new(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    let target = tmp.join("t");
    std::fs::create_dir_all(target.join("src")).unwrap();
    std::fs::create_dir_all(target.join("migration/features")).unwrap();
    std::fs::write(
        target.join("harness.toml"),
        "schema_version = 1\n[target]\nname = \"p\"\nsource_dir = \"src\"\n\n\
         [oracle]\nallowlist = [\"cc\"]\n",
    )
    .unwrap();
    std::fs::write(
        target.join("src/main.c"),
        "int f(int x) { return x + 1; }\nint main(void) { return f(-1); }\n",
    )
    .unwrap();
    std::fs::write(
        target.join("migration/features/features.toml"),
        "schema_version = 1\n[[feature]]\nid = \"run\"\nname = \"Run\"\n\
         [[scenario]]\nfeature = \"run\"\nid = \"none\"\nargs = []\n",
    )
    .unwrap();
    let own_tmp = tmp.join("tmp");
    std::fs::create_dir_all(&own_tmp).unwrap();
    let own_tmp = own_tmp.canonicalize().unwrap();
    let log = own_tmp.join("cc.log");
    let fake = tmp.join("bin");
    std::fs::create_dir_all(&fake).unwrap();
    let cc = fake.join("cc");
    std::fs::write(
        &cc,
        format!(
            "#!/bin/sh\necho \"$TMPDIR\" >> '{}'\nexec /usr/bin/cc \"$@\"\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&cc, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _ = Command::new(&cc)
        .arg("--version")
        .env("TMPDIR", &own_tmp)
        .output();
    std::fs::remove_file(&log).unwrap();
    let t = target.to_str().unwrap();
    harness_core::adopt::testing::adopt(&target);
    let r = harness(&["scan", "--target", t]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    let out = Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(["features", "map", "--allow-unsandboxed", "--target", t])
        .env("PATH", format!("{}:/usr/bin:/bin", fake.display()))
        .env("TMPDIR", &own_tmp)
        .output()
        .expect("spawn harness");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let logged = std::fs::read_to_string(&log).expect("cc ran");
    let prefix = format!("{}/ruharness-map-", own_tmp.display());
    assert!(!logged.trim().is_empty());
    for line in logged.lines() {
        assert!(
            line.starts_with(&prefix) && line.ends_with("/tmp"),
            "a compiler ran with TMPDIR {line}"
        );
    }
}
