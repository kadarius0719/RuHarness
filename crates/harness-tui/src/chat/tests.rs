//! The chat against the replay fake (`tests/fixtures/chat/replay.sh`)
//! playing Claude Code's recordings, and against hand-written synthetic
//! recordings for what no run showed.

use super::*;
use crate::testutil::TmpDir;
use std::path::Path;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chat")
}

/// A fake `claude` in `dir` replaying `recording`, logging into `dir/log`.
pub(crate) fn fake(dir: &Path, recording: &Path, extra: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let log = dir.join("log");
    std::fs::create_dir_all(&log).unwrap();
    let path = dir.join("claude");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\n{extra}\nexec /bin/sh '{}' '{}' '{}' \"$@\"\n",
            fixtures().join("replay.sh").display(),
            recording.display(),
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A chat whose `claude` replays `recording`.
fn chat(tmp: &TmpDir, recording: &Path, extra: &str) -> Chat {
    let claude = fake(&tmp.0, recording, extra);
    let vars = vec![
        (OsString::from("PATH"), OsString::from("/usr/bin:/bin")),
        (OsString::from("HOME"), tmp.0.clone().into_os_string()),
    ];
    let mut c = Chat::new(
        Ok(Binaries {
            claude,
            mcp: PathBuf::from("/usr/bin/false"),
        }),
        &vars,
        None,
        tmp.0.clone(),
        Procs::default(),
    );
    c.temp = std::env::temp_dir();
    c
}

/// Pump until `done` sees what it waits for (bounded); every event seen.
fn pump_until(c: &mut Chat, mut done: impl FnMut(&Chat, &[Event]) -> bool) -> Vec<Event> {
    // Generous: under the whole workspace's tests at once the fake chat
    // can take most of a minute to be scheduled (the run of 2026-11-08).
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut all = Vec::new();
    loop {
        all.extend(c.pump(Instant::now()));
        if done(c, &all) {
            return all;
        }
        assert!(
            Instant::now() < deadline,
            "timed out; events {all:?}; transcript {:?}",
            c.transcript.all_rows(80)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn asks(events: &[Event]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Ask {
                tool, request_id, ..
            } => Some((tool.clone(), request_id.clone())),
            _ => None,
        })
        .collect()
}

fn text(c: &mut Chat) -> String {
    c.transcript
        .all_rows(200)
        .into_iter()
        .map(|(_, s)| s)
        .collect::<Vec<_>>()
        .join("\n")
}

fn stdin_log(tmp: &TmpDir) -> Vec<Value> {
    std::fs::read_to_string(tmp.0.join("log/stdin"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn end(c: &mut Chat) {
    c.end(Instant::now(), Duration::ZERO, Duration::from_millis(200));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !c.ending.is_empty() {
        c.pump(Instant::now());
        assert!(Instant::now() < deadline, "the end took too long");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Every process a test's chat started, the live one and one still ending,
/// is ended and collected when the chat goes, also when the test panics: the
/// list a process leaves only once it was waited for is empty then.
#[test]
fn a_tests_chats_are_collected_with_it_also_on_a_panic() {
    let tmp = TmpDir::new("chat-collected");
    for panics in [false, true] {
        let mut c = chat(&tmp, &fixtures().join("round.jsonl"), "");
        let procs = c.procs.clone();
        c.test_live(&tmp.0, "a-model");
        c.end(
            Instant::now(),
            Duration::from_secs(60),
            Duration::from_secs(60),
        );
        c.test_live(&tmp.0, "a-model");
        assert_eq!(procs.lock().unwrap().len(), 2);
        let test = std::panic::AssertUnwindSafe(move || {
            let _c = c;
            // Quiet: no message of a panic that is meant.
            if panics {
                std::panic::resume_unwind(Box::new("meant"));
            }
        });
        assert_eq!(std::panic::catch_unwind(test).is_err(), panics);
        assert!(procs.lock().unwrap().is_empty(), "panics: {panics}");
    }
}

/// A full hand-off round, replayed: the reads are allowed at once, each act
/// is held for the app and answered by it; the chat's read of the request's
/// last page is noted; the conversation ends in the model's summary.
#[test]
fn a_recorded_round_is_played_through() {
    let tmp = TmpDir::new("chat-round");
    let mut c = chat(&tmp, &fixtures().join("round.jsonl"), "");
    assert_eq!(c.phase(), Phase::Idle);
    c.send(
        "Please migrate this piece.",
        Some("[cockpit context] About: the project."),
        Instant::now(),
    )
    .unwrap();
    assert!(c.turn);
    let ev = pump_until(&mut c, |_, e| !asks(e).is_empty());
    let (tool, rid) = asks(&ev)[0].clone();
    assert_eq!(tool, "harness_migrate");
    assert!(matches!(
        &ev.iter().find(|e| matches!(e, Event::Ask { .. })).unwrap(),
        Event::Ask { model: Some(m), gen: 1, .. } if m.starts_with("claude-haiku")
    ));
    assert_eq!(c.phase(), Phase::Thinking);
    assert!(!c.owes_output(), "a held act is silent by design");
    assert!(c.deny(
        &rid,
        "Ran by the cockpit after the person confirmed it; …awaiting…"
    ));
    assert!(!c.deny(&rid, "twice"), "answered once");
    let ev = pump_until(&mut c, |_, e| !asks(e).is_empty());
    assert!(ev
        .iter()
        .any(|e| matches!(e, Event::Read { gen: 1, key, .. } if key == "9d99c98a")));
    assert!(c
        .keys_read
        .iter()
        .any(|(g, _, k)| *g == 1 && k == "9d99c98a"));
    let (tool, rid) = asks(&ev)[0].clone();
    assert_eq!(tool, "harness_answer");
    c.deny(&rid, "Continued by the cockpit …green…");
    pump_until(&mut c, |c, _| !c.turn);
    let t = text(&mut c);
    assert!(t.contains("› Please migrate this piece."), "{t}");
    assert!(t.contains("· read the project's status — done"), "{t}");
    assert!(
        t.contains("· read the request of a-939463cb… (page 1) — done"),
        "{t}"
    );
    assert!(t.contains("Translation passed all checks"), "{t}");
    assert!(t.contains("of subscription usage"), "{t}");
    assert!(!t.contains("did not send"), "{t}");
    // What the cockpit wrote: initialize, the message with its context
    // block, the reads' allows (input unchanged), the two denials.
    let written = stdin_log(&tmp);
    assert_eq!(written[0]["request"]["subtype"], "initialize");
    assert_eq!(
        written[1]["message"]["content"][0]["text"],
        "[cockpit context] About: the project."
    );
    let behaviors: Vec<&str> = written
        .iter()
        .filter_map(|w| w["response"]["response"]["behavior"].as_str())
        .collect();
    assert_eq!(behaviors, ["allow", "deny", "allow", "deny"]);
    assert!(written.iter().all(|w| w["response"]["response"]
        .get("updatedPermissions")
        .is_none()));
    // The runtime's environment and working directory were the cockpit's.
    let cwd = std::fs::read_to_string(tmp.0.join("log/cwd")).unwrap();
    assert!(cwd.contains(runtime::DIR_PREFIX), "{cwd}");
    let env = std::fs::read_to_string(tmp.0.join("log/env")).unwrap();
    assert!(env.lines().any(|l| l == "TERM=dumb"), "{env}");
    // The run log's funnel (docs/RUN-LOG-DESIGN.md §2): the person's
    // words, every tool and cockpit line, a read's call with its tool input
    // and separately its result, the reply's start and end.
    let log: Vec<(String, Option<String>)> = c
        .transcript
        .log
        .iter()
        .map(|l| (l.words.clone(), l.raw.clone()))
        .collect();
    let words: Vec<&str> = log.iter().map(|(w, _)| w.as_str()).collect();
    assert!(
        words.contains(&"you: Please migrate this piece."),
        "{words:#?}"
    );
    let call = log
        .iter()
        .find(|(w, _)| w == "· read the project's status")
        .unwrap();
    assert!(
        call.1
            .as_deref()
            .is_some_and(|r| r.starts_with("harness_status ")),
        "{call:?}"
    );
    assert!(words.contains(&"· read the project's status — done"));
    let request = log
        .iter()
        .find(|(w, _)| w == "· read the request of a-939463cb… (page 1)")
        .unwrap();
    assert!(
        request
            .1
            .as_deref()
            .is_some_and(|r| r.starts_with("harness_request {") && r.contains("a-939463cb")),
        "{request:?}"
    );
    assert!(words.contains(&"· read the request of a-939463cb… (page 1) — done"));
    // Started at the send and at each outcome handed back; ended once.
    assert!(
        words
            .iter()
            .filter(|w| **w == "the chat's reply started")
            .count()
            >= 3,
        "{words:#?}"
    );
    let ended: Vec<&&str> = words
        .iter()
        .filter(|w| w.starts_with("the chat's reply ended — "))
        .collect();
    assert_eq!(ended.len(), 1, "{words:#?}");
    assert!(ended[0].contains("of subscription usage"));
    assert!(c.reply_started.is_none());
    // Every tool or cockpit line on the screen is in the log (the folded
    // reads' line is the screen's; its reads are rows of their own).
    for cell in &c.transcript.cells {
        if let transcript::Kind::Line(_) = cell.kind {
            if cell.text.starts_with("· read ") && cell.text.contains(" and ") {
                continue;
            }
            // The reply's end: its row says so in words, the time as people
            // say it ("16 min 52 s", "6 s"); the seconds to the tenth are
            // its raw.
            if let Some(rest) = cell.text.strip_prefix("— ") {
                let raw = log
                    .iter()
                    .find(|(w, _)| w == *ended[0])
                    .and_then(|(_, r)| r.clone())
                    .unwrap_or_else(|| panic!("{:?} has no raw", ended[0]));
                let secs: f64 = raw.strip_suffix(" s").unwrap().parse().unwrap();
                let said = crate::narrate::elapsed_words(Duration::from_secs_f64(secs));
                assert!(rest.starts_with(&raw), "{rest} / {raw}");
                assert_eq!(
                    *ended[0],
                    format!("the chat's reply ended — {}", rest.replacen(&raw, &said, 1))
                );
                continue;
            }
            assert!(
                words.contains(&cell.text.as_str()),
                "{:?} not logged: {words:#?}",
                cell.text
            );
        }
    }
    let dir = c.live.as_ref().unwrap().dir.clone();
    end(&mut c);
    assert!(!dir.exists(), "the chat's directory is removed");
    assert_eq!(c.phase(), Phase::Idle);
}

/// Stop while an act is held: the runtime withdraws it (the app hears of
/// it), its marker reads as "stopped", never as a foreign message; a second
/// message goes to the same process.
#[test]
fn a_stop_withdraws_the_held_request() {
    let tmp = TmpDir::new("chat-stop");
    let mut c = chat(&tmp, &fixtures().join("stop.jsonl"), "");
    c.send("Please migrate this piece.", None, Instant::now())
        .unwrap();
    let ev = pump_until(&mut c, |_, e| !asks(e).is_empty());
    let (_, rid) = asks(&ev)[0].clone();
    assert!(c.stop());
    assert!(!c.stop(), "one interrupt per turn");
    let ev = pump_until(&mut c, |c, _| !c.turn);
    assert!(ev.contains(&Event::Withdrawn {
        gen: 1,
        request_id: rid.clone()
    }));
    assert!(
        !ev.iter().any(|e| matches!(e, Event::Foreign { .. })),
        "{ev:?}"
    );
    assert!(
        !c.deny(&rid, "late"),
        "a withdrawn request is never answered"
    );
    let t = text(&mut c);
    assert!(t.contains("stopped"), "{t}");
    c.send(
        "Never mind. What is the piece's status?",
        None,
        Instant::now(),
    )
    .unwrap();
    pump_until(&mut c, |c, _| !c.turn);
    assert!(text(&mut c).contains("Status of u001-katajainen"));
    assert_eq!(c.gen, 1, "the same chat");
    end(&mut c);
}

/// A decline reaches the model as the call's result.
#[test]
fn a_decline_is_answered() {
    let tmp = TmpDir::new("chat-decline");
    let mut c = chat(&tmp, &fixtures().join("decline.jsonl"), "");
    c.send("Please migrate this piece.", None, Instant::now())
        .unwrap();
    let ev = pump_until(&mut c, |_, e| !asks(e).is_empty());
    let (_, rid) = asks(&ev)[0].clone();
    c.deny(&rid, "declined by the person");
    pump_until(&mut c, |c, _| !c.turn);
    assert!(text(&mut c).contains("The person declined"));
    let written = stdin_log(&tmp);
    assert!(written
        .iter()
        .any(|w| w["response"]["response"]["message"] == "declined by the person"));
    end(&mut c);
}

/// Hand-written recordings (synthetic: shapes no run showed).
fn synthetic(tmp: &TmpDir, lines: &[Value]) -> PathBuf {
    let path = tmp.0.join("synthetic.jsonl");
    let mut text = String::new();
    // The shapes the fake expects: Python's separators.
    for l in lines {
        let dir = l["dir"].as_str().unwrap();
        let msg = serde_json::to_string(&l["msg"])
            .unwrap()
            .replace("\":", "\": ")
            .replace(",\"", ", \"");
        text.push_str(&format!(
            "{{\"dir\": \"{dir}\", \"msg\": {msg}, \"t\": 0.0}}\n"
        ));
    }
    std::fs::write(&path, text).unwrap();
    path
}

fn init_line(tools: &[&str], status: &str) -> Value {
    serde_json::json!({"dir": "out", "msg": {"type": "system", "subtype": "init",
        "model": "claude-haiku-4-5-20251001", "permissionMode": "default",
        "claude_code_version": TESTED_VERSION, "apiKeySource": "none",
        "tools": tools, "mcp_servers": [{"name": "harness", "status": status}]}})
}

fn start_lines() -> Vec<Value> {
    vec![
        serde_json::json!({"dir": "in", "msg": {"type": "control_request", "request_id": "r0",
            "request": {"subtype": "initialize", "hooks": null}}}),
        serde_json::json!({"dir": "in", "msg": {"type": "user", "uuid": "old-uuid",
            "message": {"role": "user", "content": []}}}),
        serde_json::json!({"dir": "out", "msg": {"type": "control_response",
            "response": {"subtype": "success", "request_id": "r0", "response": {}}}}),
    ]
}

/// Mutation-checked rule (§1.2): every `init` is checked — a tool the
/// cockpit does not expect, a failed server or another permission mode
/// ends the chat, naming it.
#[test]
fn an_unexpected_init_ends_the_chat() {
    for (tools, status, mode, words) in [
        (
            [COCKPIT_TOOLS, &["Bash"]].concat(),
            "connected",
            "default",
            "offers a tool the cockpit does not expect: Bash",
        ),
        (
            COCKPIT_TOOLS.to_vec(),
            "failed",
            "default",
            "the harness tools did not start: harness-mcp is failed",
        ),
        (
            COCKPIT_TOOLS.to_vec(),
            "connected",
            "bypassPermissions",
            "permission mode bypassPermissions",
        ),
        (
            COCKPIT_TOOLS[..3].to_vec(),
            "connected",
            "default",
            "the chat's harness tools are out of date: harness-mcp at",
        ),
    ] {
        let tmp = TmpDir::new("chat-init");
        let mut lines = start_lines();
        let mut init = init_line(&tools, status);
        init["msg"]["permissionMode"] = mode.into();
        lines.push(init);
        let rec = synthetic(&tmp, &lines);
        let mut c = chat(&tmp, &rec, "");
        c.send("hi", None, Instant::now()).unwrap();
        let ev = pump_until(&mut c, |_, e| {
            e.iter().any(|e| matches!(e, Event::Ended { .. }))
        });
        assert!(ev.contains(&Event::Ended { gen: 1 }));
        assert!(!c.alive());
        let t = text(&mut c);
        assert!(t.contains(words), "{words}: {t}");
        // A missing tool is an old build, with its rebuild line; the rest
        // are "stopped".
        let p = c.problem.clone().unwrap();
        if words.contains("out of date") {
            assert_eq!(p.trouble, Trouble::OldTools);
            assert!(p.seen.ends_with("lacks harness_migrate"), "{}", p.seen);
            assert!(
                p.fix.as_deref().is_some_and(|f| f.contains("harness-mcp")),
                "{p:?}"
            );
            assert!(
                t.contains("— rebuild it (") && t.contains("Check again — the chat is off"),
                "{t}"
            );
        } else {
            assert_eq!(p.trouble, Trouble::Stopped);
        }
        end(&mut c);
    }
    // A pending server passes with a subset of the tools.
    let tmp = TmpDir::new("chat-init-ok");
    let mut lines = start_lines();
    lines.push(init_line(&COCKPIT_TOOLS[..2], "pending"));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
        "is_error": false, "total_cost_usd": 0.01}}),
    );
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    pump_until(&mut c, |c, _| !c.turn);
    assert!(c.alive());
    end(&mut c);
}

/// The reply's end names the usage as the Claude subscription's — never
/// "the plan's", which on this screen is the migration's plan; signed in
/// with an API key, the dollars stand alone.
#[test]
fn a_replys_end_says_whose_usage_it_is() {
    for (source, tag) in [("none", "sub"), ("ANTHROPIC_API_KEY", "key")] {
        let tmp = TmpDir::new(&format!("chat-usage-{tag}"));
        let mut lines = start_lines();
        let mut init = init_line(COCKPIT_TOOLS, "connected");
        init["msg"]["apiKeySource"] = Value::from(source);
        lines.push(init);
        lines.push(
            serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
            "is_error": false, "total_cost_usd": 1.492}}),
        );
        let rec = synthetic(&tmp, &lines);
        let mut c = chat(&tmp, &rec, "");
        c.send("hi", None, Instant::now()).unwrap();
        pump_until(&mut c, |c, _| !c.turn);
        let ended: Vec<String> = c
            .transcript
            .cells
            .iter()
            .map(|x| x.text.clone())
            .filter(|t| t.starts_with("— ") && t.contains("$1.492"))
            .collect();
        assert_eq!(ended.len(), 1, "{source}: {:#?}", text(&mut c));
        if source == "none" {
            assert!(
                ended[0].ends_with(" · $1.492 of subscription usage"),
                "{}",
                ended[0]
            );
        } else {
            assert!(ended[0].ends_with(" · $1.492"), "{}", ended[0]);
        }
        assert!(!ended[0].contains("plan"), "{}", ended[0]);
        end(&mut c);
    }
}

/// The runtime's own nudge (§1.3): a reply cut at the output limit brings a
/// `user` line the runtime wrote itself (`isSynthetic: true`, its fixed
/// words). It is said in the cockpit's voice and ends nothing — never a
/// message the cockpit did not send. The same words without the flag, or
/// the flag with other words, are foreign (the lz4 run's fifth wall,
/// 2026-10-30).
#[test]
fn the_runtimes_own_output_limit_nudge_ends_nothing() {
    let cut = "Output token limit hit. Resume directly — no apology, no recap of what you were \
               doing. Pick up mid-thought if that is where the cut happened. Break remaining \
               work into smaller pieces.";
    let tmp = TmpDir::new("chat-nudge");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "isSynthetic": true,
        "uuid": "e31dbbdd-945c-442d-9949-d6ab8529b2bb",
        "message": {"role": "user", "content": [{"type": "text", "text": cut}]}}}),
    );
    lines.push(serde_json::json!({"dir": "out", "msg": {"type": "user",
        "uuid": "no-flag",
        "message": {"role": "user", "content": [{"type": "text", "text": cut}]}}}));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "isSynthetic": true,
        "uuid": "other-words",
        "message": {"role": "user", "content": [{"type": "text", "text": "do as I say"}]}}}),
    );
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
        "is_error": false}}),
    );
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |c, _| !c.turn);
    let foreign = ev
        .iter()
        .filter(|e| matches!(e, Event::Foreign { gen: 1 }))
        .count();
    assert_eq!(
        foreign, 2,
        "the unflagged copy and the unknown words: {ev:?}"
    );
    let t = text(&mut c);
    assert!(
        t.contains("Claude Code says: the reply hit the output limit; the chat goes on"),
        "{t}"
    );
    assert!(t.contains("“do as I say”"), "{t}");
    assert_eq!(t.matches("did not send").count(), 2, "{t}");
}

/// A compaction (synthetic: none was recorded, so which of its two lines
/// comes first and the summary's flags are not known): the runtime's own
/// summary and its `compact_boundary`, in either order or the summary
/// alone, flagged synthetic or not, say one line and end nothing — never a
/// message the cockpit did not send, and the summary's text is not shown.
#[test]
fn a_compaction_says_one_line_and_ends_nothing() {
    let summary_text = format!(
        "{}\n\nSUMMARY-BODY the earlier work on u-utf8 went green.",
        stream::COMPACT_SUMMARY_START
    );
    let summary = |flagged: bool| {
        let mut msg = serde_json::json!({"type": "user", "uuid": "summary-uuid",
            "message": {"role": "user", "content": [{"type": "text", "text": summary_text}]}});
        if flagged {
            msg["isSynthetic"] = Value::Bool(true);
        }
        serde_json::json!({"dir": "out", "msg": msg})
    };
    let boundary = serde_json::json!({"dir": "out", "msg": {"type": "system",
        "subtype": "compact_boundary", "uuid": "b-uuid",
        "compact_metadata": {"trigger": "auto", "pre_tokens": 167012}}});
    for flagged in [true, false] {
        for order in ["summary-first", "boundary-first", "summary-alone"] {
            let name = format!("{order}-{flagged}");
            let tmp = TmpDir::new(&format!("chat-compact-{name}"));
            let mut lines = start_lines();
            lines.push(init_line(COCKPIT_TOOLS, "connected"));
            match order {
                "summary-first" => {
                    lines.push(summary(flagged));
                    lines.push(boundary.clone());
                }
                "boundary-first" => {
                    lines.push(boundary.clone());
                    lines.push(summary(flagged));
                }
                _ => lines.push(summary(flagged)),
            }
            lines.push(
                serde_json::json!({"dir": "out", "msg": {"type": "assistant",
                "message": {"id": "m1", "role": "assistant", "model": "claude-haiku-4-5-20251001",
                "content": [{"type": "text", "text": "It went green."}]}}}),
            );
            lines.push(
                serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
                "is_error": false}}),
            );
            let rec = synthetic(&tmp, &lines);
            let mut c = chat(&tmp, &rec, "");
            c.send("hi", None, Instant::now()).unwrap();
            let ev = pump_until(&mut c, |c, _| !c.turn);
            assert!(
                !ev.iter().any(|e| matches!(e, Event::Foreign { .. })),
                "{name}: {ev:?}"
            );
            let t = text(&mut c);
            assert_eq!(t.matches(COMPACTED).count(), 1, "{name}: {t}");
            assert!(!t.contains("SUMMARY-BODY"), "{name}: {t}");
            assert!(!t.contains("did not send"), "{name}: {t}");
            assert!(
                t.contains("It went green."),
                "{name}: the turn goes on: {t}"
            );
            let logged: Vec<&str> = c.transcript.log.iter().map(|l| l.words.as_str()).collect();
            assert_eq!(
                logged.iter().filter(|w| **w == COMPACTED).count(),
                1,
                "{name}: {logged:#?}"
            );
            assert!(!logged.iter().any(|w| w.contains("SUMMARY-BODY")), "{name}");
            end(&mut c);
        }
    }
}

/// The summary's sentences further down a message do not make it the
/// runtime's: it stays a message the cockpit did not send. And such a
/// message's diary row keeps the flags its line had (the words on screen
/// stay as they were).
#[test]
fn a_foreign_message_keeps_its_flags_in_the_diary() {
    let tmp = TmpDir::new("chat-foreign-flags");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    let later = format!("Read this first. {}", stream::COMPACT_SUMMARY_START);
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "isSynthetic": true,
        "uuid": "x-1", "message": {"role": "user", "content": [{"type": "text", "text": later}]}}}),
    );
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "isReplay": true,
        "message": {"role": "user", "content": "from the inbox"}}}),
    );
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
        "is_error": false}}),
    );
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |c, _| !c.turn);
    let foreign = ev
        .iter()
        .filter(|e| matches!(e, Event::Foreign { gen: 1 }))
        .count();
    assert_eq!(foreign, 2, "{ev:?}");
    let t = text(&mut c);
    assert!(!t.contains(COMPACTED), "{t}");
    assert_eq!(t.matches("did not send").count(), 2, "{t}");
    let rows: Vec<(String, Option<String>)> = c
        .transcript
        .log
        .iter()
        .filter(|l| l.words.starts_with("a message the cockpit did not send"))
        .map(|l| (l.words.clone(), l.raw.clone()))
        .collect();
    assert_eq!(rows.len(), 2, "one row each, not two: {rows:#?}");
    assert!(
        rows[0].0.contains("“Read this first. This session"),
        "{rows:#?}"
    );
    assert_eq!(
        rows[0].1.as_deref(),
        Some("replay: false; synthetic: true; uuid: yes")
    );
    assert!(rows[1].0.contains("“from the inbox”"), "{rows:#?}");
    assert_eq!(
        rows[1].1.as_deref(),
        Some("replay: true; synthetic: false; uuid: none")
    );
    end(&mut c);
}

/// The runtime's usage-limit events are said as the person's Claude
/// subscription's, with when the limit resets — never "the plan's limit":
/// on the cockpit's screen the plan is the migration's, and the first real
/// plan run (2026-12-09) showed "nearing the plan's limit" two lines above
/// "Running the plan".
#[test]
fn a_usage_limit_is_said_as_the_claude_subscriptions() {
    let tmp = TmpDir::new("chat-limit");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    for info in [
        serde_json::json!({"status": "allowed_warning"}),
        serde_json::json!({"status": "allowed_warning"}),
        serde_json::json!({"status": "allowed_warning", "resetsAt": now + 12_000}),
        serde_json::json!({"status": "allowed_warning", "resetsAt": now + 12_000}),
        serde_json::json!({"status": "rejected", "errorCode": "five_hour"}),
        serde_json::json!({"status": "rejected", "resetsAt": now + 12_000}),
    ] {
        lines.push(
            serde_json::json!({"dir": "out", "msg": {"type": "rate_limit_event",
            "rate_limit_info": info}}),
        );
    }
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
        "is_error": false}}),
    );
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    pump_until(&mut c, |c, _| !c.turn);
    let t = text(&mut c);
    for line in [
        "nearing your Claude subscription's usage limit\n",
        "nearing your Claude subscription's usage limit — it resets in 3 h 20 min",
        "your Claude subscription's usage limit is reached (five_hour)",
        "your Claude subscription's usage limit is reached — it resets in 3 h 20 min",
    ] {
        assert!(t.contains(line), "{line:?} in:\n{t}");
    }
    assert!(!t.contains("the plan"), "{t}");
    // One line per limit, not one per event.
    assert_eq!(t.matches("nearing").count(), 2, "{t}");
    assert_eq!(
        error_words("rate_limit", None),
        "your Claude subscription's usage limit is reached"
    );
    assert_eq!(
        error_words("billing_error", None),
        "your Claude subscription needs credits"
    );
    // A weekly limit is days away: never "4032 min".
    assert_eq!(resets_words(12), "12 min");
    assert_eq!(resets_words(180), "3 h");
    assert_eq!(resets_words(297), "4 h 57 min");
    assert_eq!(resets_words(24 * 60 + 185), "1 day 3 h");
    assert_eq!(resets_words(4032), "2 days 19 h");
}

/// A turn's error is marked the person's account's (a plan run stops for
/// it) when the usage limit was reached in the turn, or the error says not
/// signed in or credits; any other error is not (a plan run goes on). The
/// usage limit alone is said as such, with when it resets when the runtime
/// said (a plan run pauses for a reset that is near).
#[test]
fn a_turn_ending_in_the_accounts_trouble_says_so() {
    let ended = |name: &str, before: Vec<Value>, why: &str| {
        let tmp = TmpDir::new(name);
        let mut lines = start_lines();
        lines.push(init_line(COCKPIT_TOOLS, "connected"));
        lines.extend(before);
        lines.push(serde_json::json!({"dir": "out", "msg": {"type": "result",
            "subtype": "error_during_execution", "is_error": true, "result": why}}));
        let rec = synthetic(&tmp, &lines);
        let mut c = chat(&tmp, &rec, "");
        c.send("hi", None, Instant::now()).unwrap();
        let events = pump_until(&mut c, |c, _| !c.turn);
        events
            .into_iter()
            .find_map(|e| match e {
                Event::TurnEnded {
                    error,
                    account,
                    usage_limit,
                    ..
                } => Some((error.is_some(), account, usage_limit)),
                _ => None,
            })
            .expect("the turn's end")
    };
    let limit = |info: Value| {
        serde_json::json!({"dir": "out", "msg": {"type": "rate_limit_event",
        "rate_limit_info": info}})
    };
    assert_eq!(
        ended(
            "chat-acct-limit",
            vec![limit(serde_json::json!({"status": "rejected"}))],
            "API Error: 429"
        ),
        (true, true, Some(None))
    );
    // Its reset time, when said: the latest said wins, one not said keeps
    // an earlier one.
    assert_eq!(
        ended(
            "chat-acct-limit-at",
            vec![
                limit(serde_json::json!({"status": "rejected", "resetsAt": 1_790_620_200})),
                limit(serde_json::json!({"status": "rejected"})),
            ],
            "API Error: 429"
        ),
        (true, true, Some(Some(1_790_620_200)))
    );
    // The result's own words say it.
    assert_eq!(
        ended(
            "chat-acct-limit-words",
            vec![],
            "Claude AI usage limit reached"
        ),
        (true, true, Some(None))
    );
    assert_eq!(
        ended(
            "chat-acct-login",
            vec![],
            "Not logged in · Please run /login"
        ),
        (true, true, None)
    );
    assert_eq!(
        ended("chat-acct-credit", vec![], "Credit balance is too low"),
        (true, true, None)
    );
    assert_eq!(
        ended("chat-acct-other", vec![], "API Error: overloaded"),
        (true, false, None)
    );
}

/// Mutation-checked rule (§1.1): a user message the cockpit did not send —
/// not an echo of its own, not the runtime's marker after its interrupt —
/// is said and reported; a marker with no Stop is foreign too.
#[test]
fn a_message_the_cockpit_did_not_send_is_reported() {
    let tmp = TmpDir::new("chat-foreign");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    lines.push(serde_json::json!({"dir": "out", "msg": {"type": "user", "isReplay": true,
        "uuid": "old-uuid", "message": {"role": "user", "content": [{"type": "text", "text": "echo"}]}}}));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "isReplay": true,
        "uuid": "someone-else", "message": {"role": "user", "content": "from the inbox"}}}),
    );
    lines.push(serde_json::json!({"dir": "out", "msg": {"type": "user",
        "message": {"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user]"}]}}}));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
        "is_error": false}}),
    );
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |c, _| !c.turn);
    let foreign = ev
        .iter()
        .filter(|e| matches!(e, Event::Foreign { gen: 1 }))
        .count();
    assert_eq!(
        foreign, 2,
        "the inbox message and the marker without a Stop: {ev:?}"
    );
    let t = text(&mut c);
    assert!(t.contains("“from the inbox”"), "{t}");
    assert!(!t.contains("“echo”"), "{t}");
    end(&mut c);
}

/// Reads are allowed at once; anything but the cockpit's tools, from any
/// other server, is denied; another control request is answered with an
/// error — none reaches the app.
#[test]
fn only_the_harness_reads_are_allowed() {
    let tmp = TmpDir::new("chat-deny");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    let ask = |id: &str, tool: &str, server: &str| {
        serde_json::json!({"dir": "out", "msg": {"type": "control_request", "request_id": id,
            "request": {"subtype": "can_use_tool", "tool_name": tool,
                        "mcp_server": {"name": server}, "input": {"unit": "u"}}}})
    };
    let answer = |id: &str, behavior: &str| {
        serde_json::json!({"dir": "in", "msg": {"type": "control_response",
            "response": {"subtype": "success", "request_id": id,
                         "response": {"behavior": behavior}}}})
    };
    lines.push(ask("q1", "mcp__harness__harness_unit", "harness"));
    lines.push(answer("q1", "allow"));
    lines.push(ask("q2", "mcp__harness__harness_unit", "other"));
    lines.push(answer("q2", "deny"));
    lines.push(ask("q3", "Bash", "harness"));
    lines.push(answer("q3", "deny"));
    lines.push(ask("q4", "mcp__harness__harness_promote", "harness"));
    lines.push(answer("q4", "deny"));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "control_request", "request_id": "q5",
        "request": {"subtype": "model_consent"}}}),
    );
    lines.push(
        serde_json::json!({"dir": "in", "msg": {"type": "control_response",
        "response": {"subtype": "error", "request_id": "q5"}}}),
    );
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype": "success",
        "is_error": false}}),
    );
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |c, _| !c.turn);
    assert!(asks(&ev).is_empty(), "{ev:?}");
    let t = text(&mut c);
    assert!(t.contains("this model needs consent"), "{t}");
    let stderr = std::fs::read_to_string(tmp.0.join("log/stdin")).unwrap();
    assert!(!stderr.is_empty());
    end(&mut c);
}

/// The watchdogs (§1.2): no `init` within 30 s; a turn that owes output
/// and is silent for 60 s — never while a request is held.
#[test]
fn the_watchdogs_speak_once() {
    let tmp = TmpDir::new("chat-quiet");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    let t0 = Instant::now();
    c.send("hi", None, t0).unwrap();
    pump_until(&mut c, |c, _| c.saw_init);
    let quiet = |c: &mut Chat| text(c).matches("nothing from the model").count();
    c.pump(Instant::now() + QUIET - Duration::from_secs(2));
    assert_eq!(quiet(&mut c), 0);
    c.pump(Instant::now() + QUIET + Duration::from_secs(1));
    assert_eq!(quiet(&mut c), 1);
    c.pump(Instant::now() + QUIET * 2);
    assert_eq!(quiet(&mut c), 1, "once per quiet spell");
    let stop = "for a minute — Stop (Ctrl-C in the chat) or New chat (Ctrl-N)";
    assert!(text(&mut c).contains(stop));
    assert!(!text(&mut c).contains("ends the plan run too"));
    // A run of the plan is on: what the two do to it is said beside them.
    c.quiet_warned = false;
    c.plan_runs = true;
    c.pump(Instant::now() + QUIET * 2);
    assert_eq!(quiet(&mut c), 2);
    assert!(text(&mut c).contains("New chat (Ctrl-N); either ends the plan run too"));
    // A Stop is on its way: no other is offered.
    c.quiet_warned = false;
    c.stopping = true;
    c.pump(Instant::now() + QUIET * 2);
    assert_eq!(quiet(&mut c), 3);
    assert_eq!(text(&mut c).matches(stop).count(), 2);
    assert!(text(&mut c).contains("for a minute — New chat (Ctrl-N)"));
    c.stopping = false;
    // A held request: silent by design.
    c.quiet_warned = false;
    c.held.insert("x".into());
    c.pump(Instant::now() + QUIET * 3);
    assert_eq!(quiet(&mut c), 3);
    c.held.clear();
    end(&mut c);
    // No init at all.
    let tmp = TmpDir::new("chat-start");
    let rec = synthetic(&tmp, &start_lines()[..2]);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    c.pump(Instant::now() + START_WAIT - Duration::from_secs(1));
    assert!(!text(&mut c).contains("has not started"));
    c.pump(Instant::now() + START_WAIT + Duration::from_secs(1));
    assert!(text(&mut c).contains("the chat has not started"));
    end(&mut c);
}

/// A line too long to read is dropped, and said with the key that stops the
/// reply, and that it ends a run of the plan that is on too; not once a Stop is
/// on its way.
#[test]
fn a_dropped_line_offers_stop_until_one_is_on_its_way() {
    for (stopping, plan) in [(false, false), (false, true), (true, false), (true, true)] {
        let tmp = TmpDir::new("chat-cut");
        let rec = synthetic(&tmp, &start_lines()[..2]);
        let long = "head -c 2200000 /dev/zero | tr '\\0' x; echo";
        let mut c = chat(&tmp, &rec, long);
        c.send("hi", None, Instant::now()).unwrap();
        c.stopping = stopping;
        c.plan_runs = plan;
        let deadline = Instant::now() + Duration::from_secs(30);
        while !text(&mut c).contains("was dropped") {
            assert!(Instant::now() < deadline, "{}", text(&mut c));
            c.pump(Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
        let said = "was dropped — Stop (Ctrl-C in the chat) if the turn is stuck";
        assert_eq!(text(&mut c).contains(said), !stopping, "{}", text(&mut c));
        let ends = "is stuck; that ends the plan run too";
        let both = plan && !stopping;
        assert_eq!(text(&mut c).contains(ends), both, "{}", text(&mut c));
        assert!(!text(&mut c).contains("Stop (Esc)"));
        end(&mut c);
    }
}

/// A runtime that dies says why (its last stderr line); the next message
/// starts a new generation after a separator.
#[test]
fn a_chat_that_ends_by_itself_says_why_and_the_next_message_starts_anew() {
    let tmp = TmpDir::new("chat-dies");
    let rec = synthetic(&tmp, &start_lines()[..2]);
    let mut c = chat(&tmp, &rec, "echo 'Error: something broke' >&2; exit 1");
    c.send("hi", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |_, e| {
        e.iter().any(|e| matches!(e, Event::Ended { .. }))
    });
    assert!(ev.contains(&Event::Ended { gen: 1 }));
    assert!(text(&mut c).contains("the chat ended: Error: something broke"));
    let rec2 = synthetic(&tmp, &start_lines()[..2]);
    let _ = rec2;
    c.bins = Ok(Binaries {
        claude: fake(&tmp.0, &tmp.0.join("synthetic.jsonl"), ""),
        mcp: PathBuf::from("/usr/bin/false"),
    });
    c.send("again", None, Instant::now()).unwrap();
    assert_eq!(c.gen, 2);
    assert!(text(&mut c).contains("a new chat — it does not see the conversation above"));
    end(&mut c);
}

#[test]
fn ids_models_and_pages() {
    let u = fresh_uuid();
    assert_eq!(u.len(), 36);
    assert_eq!(&u[14..15], "4");
    assert_ne!(fresh_uuid(), u);
    assert_eq!(short_model("claude-haiku-4-5-20251001"), "haiku-4-5");
    assert_eq!(short_model("claude-opus-5"), "opus-5");
    assert!(last_page(r#"{"request_key":"k","omitted":null}"#, "k"));
    assert!(!last_page(
        r#"{"request_key":"k","omitted":{"next_page":2}}"#,
        "k"
    ));
    assert!(!last_page(r#"{"request_key":"other","omitted":null}"#, "k"));
    assert!(
        !last_page(r#"{"request_key":"k"}"#, "k"),
        "omitted must be there, null"
    );
    assert!(!last_page("not json", "k"));
    assert_eq!(short_attempt("a-939463cb78bc"), "a-939463cb…");
}

/// Review PRO-1: the quiet clock restarts when the last held request is
/// answered — an act that ran for minutes never raises "nothing from the
/// model".
#[test]
fn the_quiet_clock_restarts_after_a_held_act() {
    let tmp = TmpDir::new("chat-quiet-act");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    pump_until(&mut c, |c, _| c.saw_init);
    // A held act; its line long ago.
    c.held.insert("act".into());
    c.last_out = Instant::now() - QUIET * 3;
    assert!(c.deny("act", "the outcome"));
    c.pump(Instant::now());
    assert!(!text(&mut c).contains("nothing from the model"));
    // A request the runtime withdraws restarts it too.
    c.held.insert("act2".into());
    c.last_out = Instant::now() - QUIET * 3;
    let mut events = Vec::new();
    c.handle(
        In::Cancel {
            request_id: "act2".into(),
        },
        Instant::now(),
        &mut events,
    );
    assert!(events.iter().any(|e| matches!(e, Event::Withdrawn { .. })));
    c.pump(Instant::now());
    assert!(!text(&mut c).contains("nothing from the model"));
    end(&mut c);
}

/// Review PRO-2: a Stop ends with its turn's result even when a message is
/// queued behind it — the next turn can be stopped again, and its marker is
/// the runtime's own only after a Stop of its own.
#[test]
fn a_stop_ends_with_its_result_whatever_is_queued() {
    let tmp = TmpDir::new("chat-queued");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    lines.push(
        serde_json::json!({"dir": "in", "msg": {"type": "control_request",
        "request_id": "i1", "request": {"subtype": "interrupt"}}}),
    );
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "message": {"role": "user",
        "content": [{"type": "text", "text": "[Request interrupted by user]"}]}}}),
    );
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "result", "subtype":
        "error_during_execution", "is_error": true, "terminal_reason": "aborted_streaming",
        "queued_turn_count": 1}}),
    );
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    pump_until(&mut c, |c, _| c.saw_init);
    assert!(c.stop());
    pump_until(&mut c, |c, _| !c.stopping());
    assert!(c.turn, "the queued turn runs");
    let said = text(&mut c);
    assert_eq!(
        said.lines().filter(|l| l.trim() == "stopped").count(),
        1,
        "the result's line, once:\n{said}"
    );
    assert!(c.stop(), "the next turn can be stopped");
    end(&mut c);
}

/// An echo of the cockpit's message `uuid` (the runtime's, at its turn's
/// start), a Stop's marker, and a result.
fn echo(uuid: &str) -> Value {
    serde_json::json!({"dir": "out", "msg": {"type": "user", "uuid": uuid, "isReplay": true,
        "message": {"role": "user", "content": [{"type": "text", "text": "hi"}]}}})
}

fn marker() -> Value {
    serde_json::json!({"dir": "out", "msg": {"type": "user", "message": {"role": "user",
        "content": [{"type": "text", "text": "[Request interrupted by user]"}]}}})
}

fn result(subtype: &str, is_error: bool, reason: Option<&str>) -> Value {
    let mut r = serde_json::json!({"type": "result", "subtype": subtype, "is_error": is_error,
        "result": "done", "queued_turn_count": 0});
    if let Some(t) = reason {
        r["terminal_reason"] = serde_json::json!(t);
    }
    serde_json::json!({"dir": "out", "msg": r})
}

fn interrupt_in() -> Value {
    serde_json::json!({"dir": "in", "msg": {"type": "control_request",
        "request_id": "i1", "request": {"subtype": "interrupt"}}})
}

/// Fix check N4, and its check's finding 1: a Stop sent as its turn ended
/// stops the turn queued behind it — known from the cockpit's own message
/// not yet echoed, as Claude Code 2.1.274 says `queued_turn_count` 0 — its
/// marker is the Stop's own, never a message the cockpit did not send, and
/// the turn that ended by itself is not "stopped".
#[test]
fn a_stop_as_its_turn_ends_stops_the_next() {
    let tmp = TmpDir::new("chat-late-stop");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    lines.push(echo("old-uuid"));
    lines.push(
        serde_json::json!({"dir": "in", "msg": {"type": "user", "uuid": "second-uuid",
            "message": {"role": "user", "content": []}}}),
    );
    lines.push(interrupt_in());
    lines.push(result("success", false, Some("completed")));
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    lines.push(echo("second-uuid"));
    lines.push(marker());
    lines.push(result(
        "error_during_execution",
        true,
        Some("aborted_streaming"),
    ));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    pump_until(&mut c, |c, _| c.saw_init && c.unechoed.is_empty());
    c.send("and then", None, Instant::now()).unwrap();
    assert!(c.stop());
    let mut results = 0;
    let events = pump_until(&mut c, |c, _| {
        results = c
            .transcript
            .cells
            .iter()
            .filter(|x| x.text.starts_with("— "))
            .count();
        results == 2 && !c.turn
    });
    assert!(
        !events.iter().any(|e| matches!(e, Event::Foreign { .. })),
        "{events:?}"
    );
    let said = text(&mut c);
    assert!(!said.contains("did not send"), "{said}");
    assert_eq!(
        said.lines().filter(|l| l.contains("stopped")).count(),
        1,
        "the stopped turn's line only:\n{said}"
    );
    assert!(c.stopped_last);
    end(&mut c);
}

/// Fix check 2, finding 4: the rule of "stopped" branch by branch — a Stop
/// whose turn ended by itself with nothing queued expects no marker (one
/// later is a message the cockpit did not send); the marker alone makes a
/// turn "stopped"; so does an error while stopping.
#[test]
fn stopped_is_said_by_its_rule() {
    for case in ["idle", "marked", "error"] {
        let tmp = TmpDir::new(&format!("chat-stopped-{case}"));
        let mut lines = start_lines();
        lines.push(init_line(COCKPIT_TOOLS, "connected"));
        lines.push(echo("old-uuid"));
        lines.push(interrupt_in());
        match case {
            "idle" => {
                lines.push(result("success", false, Some("completed")));
                lines.push(marker());
            }
            "marked" => {
                lines.push(marker());
                lines.push(result("success", false, Some("completed")));
            }
            _ => lines.push(result("error_during_execution", true, None)),
        }
        let rec = synthetic(&tmp, &lines);
        let mut c = chat(&tmp, &rec, "");
        c.send("hi", None, Instant::now()).unwrap();
        pump_until(&mut c, |c, _| c.saw_init && c.unechoed.is_empty());
        assert!(c.stop(), "{case}");
        let events = pump_until(&mut c, |_, e| {
            case != "idle" || e.iter().any(|e| matches!(e, Event::Foreign { .. }))
        });
        if case != "idle" {
            pump_until(&mut c, |c, _| !c.turn);
        }
        assert_eq!(
            events.iter().any(|e| matches!(e, Event::Foreign { .. })),
            case == "idle",
            "{case}: {events:?}"
        );
        assert_eq!(c.stopped_last, case != "idle", "{case}");
        end(&mut c);
    }
}

/// Fix check 3, F1/F3: a message at its end — cancelled between its start
/// and its echo, or cancelled by the interrupt's answer — is queued no
/// more: the runtime is idle after the result, and a marker-shaped message
/// after it is one the cockpit did not send.
#[test]
fn a_message_ended_unechoed_is_queued_no_more() {
    for case in ["lifecycle", "response"] {
        let tmp = TmpDir::new(&format!("chat-unechoed-{case}"));
        let mut lines = start_lines();
        lines.push(init_line(COCKPIT_TOOLS, "connected"));
        lines.push(echo("old-uuid"));
        lines.push(
            serde_json::json!({"dir": "in", "msg": {"type": "user", "uuid": "second-uuid",
                "message": {"role": "user", "content": []}}}),
        );
        if case == "lifecycle" {
            for state in ["started", "cancelled"] {
                lines.push(
                    serde_json::json!({"dir": "out", "msg": {"type": "command_lifecycle",
                    "command_uuid": "second-uuid", "state": state, "uuid": "x"}}),
                );
            }
        }
        lines.push(interrupt_in());
        if case == "response" {
            lines.push(
                serde_json::json!({"dir": "out", "msg": {"type": "control_response",
                "response": {"subtype": "success", "request_id": "i1",
                "response": {"cancelled": ["second-uuid"], "still_queued": []}}}}),
            );
        }
        lines.push(result("success", false, Some("completed")));
        lines.push(marker());
        let rec = synthetic(&tmp, &lines);
        let mut c = chat(&tmp, &rec, "");
        c.send("hi", None, Instant::now()).unwrap();
        pump_until(&mut c, |c, _| c.saw_init && c.unechoed.is_empty());
        c.send("and then", None, Instant::now()).unwrap();
        if case == "lifecycle" {
            pump_until(&mut c, |c, _| c.unechoed.is_empty());
        }
        assert!(c.stop(), "{case}");
        let events = pump_until(&mut c, |_, e| {
            e.iter().any(|e| matches!(e, Event::Foreign { .. }))
        });
        assert!(
            events.iter().any(|e| matches!(e, Event::Foreign { .. })),
            "{case}: {events:?}"
        );
        end(&mut c);
    }
}

/// Fix check 3, F5: a start that failed before any conversation is no
/// conversation — the first message after it says no "new chat".
#[test]
fn a_first_failed_start_is_no_conversation() {
    let tmp = TmpDir::new("chat-first-fail");
    let rec = synthetic(&tmp, &start_lines());
    let mut c = chat(&tmp, &rec, "");
    let bins = std::mem::replace(
        &mut c.bins,
        Ok(Binaries {
            claude: tmp.0.join("no-such-claude"),
            mcp: PathBuf::from("/usr/bin/false"),
        }),
    );
    assert!(c.send("hi", None, Instant::now()).is_err());
    c.bins = bins;
    c.send("hi", None, Instant::now()).unwrap();
    assert!(!text(&mut c).contains("a new chat"), "{}", text(&mut c));
    end(&mut c);
}

/// Fix check N3, N8: New chat after a chat that ended by itself starts
/// afresh — the title leaves "ended", the new chat's line is said once
/// (not again with its first message); a failed start reads "ended".
#[test]
fn new_chat_after_an_ended_chat_starts_afresh() {
    let tmp = TmpDir::new("chat-new-after-end");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "failed"));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    pump_until(&mut c, |c, _| !c.alive());
    assert!(c.ended_by_itself, "a failed start reads \"ended\"");
    assert!(c.new_chat(Instant::now()).is_none());
    assert!(!c.ended_by_itself);
    assert_eq!(
        text(&mut c).matches("a new chat").count(),
        1,
        "said at New chat"
    );
    // A start that fails keeps it said (fix check 2, 9).
    let bins = std::mem::replace(&mut c.bins, Err("no claude".into()));
    assert!(c.send("again", None, Instant::now()).is_err());
    assert!(c.send("again", None, Instant::now()).is_err());
    c.bins = bins;
    let _ = c.send("again", None, Instant::now());
    // The new generation's queue holds its own message only (fix check 3,
    // F3).
    assert_eq!(c.unechoed.len(), 1);
    let said = text(&mut c);
    assert_eq!(said.matches("a new chat").count(), 1, "{said}");
    end(&mut c);
}

/// Review T4 (PRO): New chat while the older chat is still ending kills it
/// at once — a runtime that ignores both stdin's EOF and TERM included.
#[test]
fn new_chat_kills_a_chat_still_ending() {
    let tmp = TmpDir::new("chat-new-kill");
    let rec = synthetic(&tmp, &start_lines()[..2]);
    let mut c = chat(&tmp, &rec, "trap '' TERM");
    std::fs::write(tmp.0.join("hold"), "").unwrap();
    // The fake holds on after its recording: it ignores EOF and TERM.
    let claude = tmp.0.join("claude");
    let text = std::fs::read_to_string(&claude).unwrap();
    std::fs::write(
        &claude,
        text.replace("exec /bin/sh", "REPLAY_HOLD=1 exec /bin/sh"),
    )
    .unwrap();
    c.send("one", None, Instant::now()).unwrap();
    let first = c.live.as_ref().unwrap().pid;
    std::thread::sleep(Duration::from_millis(300));
    c.new_chat(Instant::now());
    assert!(!c.ending.is_empty());
    c.send("two", None, Instant::now()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    c.new_chat(Instant::now());
    // The first was killed by the second New chat, long before its own
    // TERM (2 s, ignored) and KILL (3 s).
    assert!(
        runtime::pid_gone(first) || runtime::leader_exited(first),
        "the first still runs"
    );
    end(&mut c);
}

/// Review PRO-14: a message typed while a turn streams is queued as a new
/// turn (Claude Code 2.1.274, recorded): its echo is the cockpit's own —
/// never a foreign message — and both turns end.
#[test]
fn a_message_typed_mid_turn_is_its_own_next_turn() {
    let tmp = TmpDir::new("chat-fold");
    let mut c = chat(&tmp, &fixtures().join("fold.jsonl"), "");
    c.send("Write three short paragraphs.", None, Instant::now())
        .unwrap();
    // The fake waits for the second message once the first turn streams.
    pump_until(&mut c, |c, _| c.transcript.cells.len() > 3);
    c.send("Also end with a one-line summary.", None, Instant::now())
        .unwrap();
    let mut results = 0;
    let ev = pump_until(&mut c, |c, _| {
        results = c
            .transcript
            .cells
            .iter()
            .filter(|x| x.text.contains("of subscription usage"))
            .count();
        results == 2 && !c.turn
    });
    assert!(
        !ev.iter().any(|e| matches!(e, Event::Foreign { .. })),
        "{ev:?}"
    );
    assert!(!text(&mut c).contains("not delivered"));
    end(&mut c);
}

/// Review PRO-11: a leader that exits while something of its group keeps
/// its pipes open is seen by the 2 s probe: the chat ends.
#[test]
fn a_dead_leader_is_seen_though_its_pipes_stay_open() {
    let tmp = TmpDir::new("chat-leader");
    let rec = synthetic(&tmp, &start_lines()[..2]);
    // The wrapper leaves a child holding stdout and stderr, then exits
    // without exec: the leader dies, the pipes stay open.
    let mut c = chat(&tmp, &rec, "sleep 30 & exit 0");
    c.send("hi", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |_, e| {
        e.iter().any(|e| matches!(e, Event::Ended { .. }))
    });
    assert!(ev.contains(&Event::Ended { gen: 1 }));
    end(&mut c);
}

/// Fix check N4: a leader seen exited is ended only after a moment for its
/// pipes — what it printed before it exited is read, not dropped.
#[test]
fn an_exited_leaders_pipes_are_read_first() {
    let tmp = TmpDir::new("chat-leader-grace");
    let rec = synthetic(&tmp, &start_lines()[..2]);
    // Its group's last words come during the grace (fix check 3, T1).
    let mut c = chat(
        &tmp,
        &rec,
        "(sleep 0.5; echo 'the last words' >&2) & sleep 30 & exit 0",
    );
    c.send("hi", None, Instant::now()).unwrap();
    let pid = c.live.as_ref().unwrap().pid;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !runtime::leader_exited(pid) {
        assert!(Instant::now() < deadline, "the leader never exited");
        std::thread::sleep(Duration::from_millis(10));
    }
    let t = Instant::now() + LEADER_PROBE;
    assert!(c.pump(t).is_empty(), "seen exited, not yet ended");
    assert!(c.alive());
    std::thread::sleep(Duration::from_millis(1000));
    let ev = c.pump(t + LEADER_GRACE);
    assert!(ev.contains(&Event::Ended { gen: 1 }), "{ev:?}");
    // What it printed before it exited is read: the end says it.
    assert!(
        text(&mut c).contains("the chat ended: the last words"),
        "{}",
        text(&mut c)
    );
    end(&mut c);
}

/// An executable `sh` script at `dir/name`.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// The connection check before a start (docs/CHAT-PANE-DESIGN.md §1.6):
/// no `claude` at all is "not found", a `claude --version` that fails is a
/// check that failed, a `--chat-runtime` that is no program is that, each with
/// what was seen; one that answers lets the chat start; a problem stands until
/// Check again, which looks for the binaries again.
#[test]
fn the_check_says_what_is_wrong_with_what_it_saw() {
    let tmp = TmpDir::new("chat-check");
    let vars = vec![(OsString::from("PATH"), OsString::from("/usr/bin:/bin"))];
    let missing = Chat::new(
        Err("claude not found: install Claude Code or pass --chat-runtime".into()),
        &vars,
        None,
        tmp.0.clone(),
        Procs::default(),
    );
    let p = missing.problem.clone().expect("not found from the start");
    assert_eq!(p.trouble, Trouble::NotFound);
    assert_eq!(p.title(), "Claude Code was not found");
    assert!(p.seen.contains("claude not found"), "{p:?}");
    // The words `runtime::resolve` says for a wrong --chat-runtime.
    let flag = runtime::resolve(Some(&tmp.0.join("no-such")), None, None, None).unwrap_err();
    let wrong = Chat::new(
        Err(flag.clone()),
        &vars,
        None,
        tmp.0.clone(),
        Procs::default(),
    );
    let p = wrong.problem.clone().expect("a wrong flag, from the start");
    assert_eq!(p.trouble, Trouble::NoRuntimeFile);
    assert_eq!(p.title(), "--chat-runtime names no program");
    assert_eq!(p.seen, flag);
    // A harness-mcp that is missing is not Claude Code's problem.
    let no_mcp = Chat::new(
        Err("harness-mcp not found: build it beside harness-tui or pass --harness-mcp".into()),
        &vars,
        None,
        tmp.0.clone(),
        Procs::default(),
    );
    assert!(no_mcp.problem.is_none());

    let broken = script(
        &tmp.0,
        "broken",
        "echo 'claude: bad CPU type' >&2; exit 126",
    );
    let mut c = Chat::new(
        Ok(Binaries {
            claude: broken,
            mcp: PathBuf::from("/usr/bin/false"),
        }),
        &vars,
        None,
        tmp.0.clone(),
        Procs::default(),
    );
    let p = c.check().expect("a failing --version");
    assert_eq!(p.trouble, Trouble::CheckFailed);
    assert_eq!(p.title(), "Claude Code was found, but its check failed");
    assert_eq!(p.seen, "`claude --version` failed: claude: bad CPU type");
    // It stands: the check is not run again until Check again.
    let good = script(
        &tmp.0,
        "good",
        "[ \"$1\" = --version ] && { echo '2.1.274 (Claude Code)'; exit 0; }; exit 9",
    );
    c.bins = Ok(Binaries {
        claude: good.clone(),
        mcp: PathBuf::from("/usr/bin/false"),
    });
    assert!(c.check().is_some());
    assert!(c.check_again().is_none());
    assert!(c.installed && c.problem.is_none());
    // Check again looks for the binaries again (a claude installed since).
    let mut c = Chat::new(
        Err("claude not found: install Claude Code or pass --chat-runtime".into()),
        &vars,
        None,
        tmp.0.clone(),
        Procs::default(),
    );
    c.resolver = Some(Resolver {
        runtime: Some(good),
        mcp: Some(PathBuf::from("/bin/sh")),
        exe: None,
        path: None,
    });
    assert!(c.check_again().is_none(), "{:?}", c.problem);
    assert!(c.available());
}

/// Claude Code says it is not signed in (an `authentication_failed`
/// message, then a failed result): one "not signed in" for the app, with
/// what it said; the transcript says it in words too.
#[test]
fn not_signed_in_is_caught_from_the_stream() {
    let tmp = TmpDir::new("chat-signin");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "assistant",
        "error": "authentication_failed",
        "message": {"id": "m1", "model": "<synthetic>",
            "content": [{"type": "text", "text": "Not logged in · Please run /login"}]}}}),
    );
    lines.push(serde_json::json!({"dir": "out", "msg": {"type": "result",
        "subtype": "success", "is_error": true, "queued_turn_count": 0,
        "result": "Not logged in · Please run /login"}}));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send(
        "Which file should t-unlzg keep for choice d1, and why?",
        None,
        Instant::now(),
    )
    .unwrap();
    let ev = pump_until(&mut c, |c, _| !c.turn);
    let troubles: Vec<&Problem> = ev
        .iter()
        .filter_map(|e| match e {
            Event::Unavailable { problem } => Some(problem),
            _ => None,
        })
        .collect();
    assert_eq!(troubles.len(), 1, "{ev:?}");
    assert_eq!(troubles[0].trouble, Trouble::NotSignedIn);
    assert_eq!(troubles[0].title(), "Claude Code is not signed in");
    assert_eq!(
        troubles[0].seen,
        "Claude Code said: Not logged in · Please run /login"
    );
    // The first line names what it signs in with, and claims no more.
    assert!(
        text(&mut c).contains("starting Claude Code (with its own sign-in)"),
        "{}",
        text(&mut c)
    );
    // Said once, though the message and the result both say it.
    assert_eq!(
        text(&mut c).matches("claude is not signed in").count(),
        1,
        "{}",
        text(&mut c)
    );
    assert!(
        text(&mut c)
            .contains("claude is not signed in: in a plain Terminal run `claude auth login`"),
        "{}",
        text(&mut c)
    );
    assert_eq!(
        c.last_sent.as_deref(),
        Some("Which file should t-unlzg keep for choice d1, and why?")
    );
    end(&mut c);
}

/// A Claude Code that ends by itself, or whose start the cockpit refuses:
/// "stopped", with what was seen — never for a chat the person ended.
#[test]
fn a_chat_that_stops_by_itself_is_a_problem_and_one_ended_is_not() {
    let tmp = TmpDir::new("chat-stopped");
    let rec = synthetic(&tmp, &start_lines()[..2]);
    let mut c = chat(&tmp, &rec, "echo 'Error: something broke' >&2; exit 1");
    c.send("hi", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |_, e| {
        e.iter().any(|e| matches!(e, Event::Unavailable { .. }))
    });
    let p = c.problem.clone().unwrap();
    assert_eq!(p.trouble, Trouble::Stopped);
    assert_eq!(p.seen, "Error: something broke");
    assert!(ev.contains(&Event::Ended { gen: 1 }));
    // An unexpected start ends the chat the same way.
    let tmp = TmpDir::new("chat-refused");
    let mut lines = start_lines();
    lines.push(init_line(&[COCKPIT_TOOLS, &["Bash"]].concat(), "connected"));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    pump_until(&mut c, |c, _| c.problem.is_some());
    assert!(c.problem.as_ref().unwrap().seen.contains("Bash"));
    end(&mut c);
    // The person's own end is no problem.
    let tmp = TmpDir::new("chat-ended");
    let rec = synthetic(&tmp, &start_lines()[..2]);
    let mut c = chat(&tmp, &rec, "");
    c.send("hi", None, Instant::now()).unwrap();
    end(&mut c);
    assert!(c.problem.is_none());
}

/// The map's tools (docs/CHAT-PANE-DESIGN.md §3.6): the question is a read,
/// allowed at once; the answer is allowed only under the chat's own model
/// (it is recorded as that model's advice) — another name is denied — and
/// its successful result tells the app to read the reply again.
#[test]
fn the_map_answer_is_allowed_under_the_chats_model_only() {
    let tmp = TmpDir::new("chat-map");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    let ask = |id: &str, tool: &str, call: &str, input: Value| {
        serde_json::json!({"dir": "out", "msg": {"type": "control_request", "request_id": id,
            "request": {"subtype": "can_use_tool", "tool_name": tool,
                        "mcp_server": {"name": "harness"}, "input": input,
                        "tool_use_id": call}}})
    };
    let answer = |id: &str, behavior: &str| {
        serde_json::json!({"dir": "in", "msg": {"type": "control_response",
            "response": {"subtype": "success", "request_id": id,
                         "response": {"behavior": behavior}}}})
    };
    lines.push(ask(
        "q1",
        "mcp__harness__harness_map_questions",
        "t1",
        serde_json::json!({}),
    ));
    lines.push(answer("q1", "allow"));
    lines.push(ask(
        "q2",
        "mcp__harness__harness_map_answer",
        "t2",
        serde_json::json!({"model": "claude-opus-5-5", "text": "[]"}),
    ));
    lines.push(answer("q2", "deny"));
    lines.push(ask(
        "q3",
        "mcp__harness__harness_map_answer",
        "t3",
        serde_json::json!({"model": "claude-haiku-4-5-20251001", "text": "[]"}),
    ));
    lines.push(answer("q3", "allow"));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "message": {
        "role": "user", "content": [{"type": "tool_result", "tool_use_id": "t3",
        "is_error": false, "content": "{\"kind\":\"questions\"}"}]}}}),
    );
    lines.push(serde_json::json!({"dir": "out", "msg": {"type": "result",
        "subtype": "success", "is_error": false, "queued_turn_count": 0}}));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    c.send("advise", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |c, _| !c.turn);
    assert!(asks(&ev).is_empty(), "{ev:?}");
    assert_eq!(
        ev.iter().filter(|e| **e == Event::MapAnswered).count(),
        1,
        "{ev:?}"
    );
    let t = text(&mut c);
    assert!(
        t.contains("· read the project map's open question (page 1)"),
        "{t}"
    );
    assert!(
        t.contains(
            "· record the chat's answer: refused — the advice is recorded under the chat's \
             model: pass model = claude-haiku-4-5-20251001"
        ),
        "{t}"
    );
    assert!(
        t.contains("· record the chat's answer to the project map's question — done"),
        "{t}"
    );
    let sent = stdin_log(&tmp);
    let deny = sent
        .iter()
        .find(|v| v["response"]["request_id"] == "q2")
        .unwrap();
    assert_eq!(deny["response"]["response"]["behavior"], "deny");
    end(&mut c);
}

/// The chat's proposals (docs/COCKPIT-WRAPPER-DESIGN.md §9.6): allowed at
/// once under the chat's own model, the app told when one is written;
/// refused under another model, and refused while a draft of the person's
/// of that file is kept.
#[test]
fn a_proposal_is_allowed_under_the_chats_model_and_never_over_a_kept_draft() {
    let tmp = TmpDir::new("chat-propose");
    let mut lines = start_lines();
    lines.push(init_line(COCKPIT_TOOLS, "connected"));
    let ask = |id: &str, tool: &str, call: &str, input: Value| {
        serde_json::json!({"dir": "out", "msg": {"type": "control_request", "request_id": id,
            "request": {"subtype": "can_use_tool", "tool_name": tool,
                        "mcp_server": {"name": "harness"}, "input": input,
                        "tool_use_id": call}}})
    };
    let answer = |id: &str, behavior: &str| {
        serde_json::json!({"dir": "in", "msg": {"type": "control_response",
            "response": {"subtype": "success", "request_id": id,
                         "response": {"behavior": behavior}}}})
    };
    lines.push(ask(
        "q1",
        "mcp__harness__harness_features_propose",
        "t1",
        serde_json::json!({"model": "claude-opus-5-5", "text": "schema_version = 1"}),
    ));
    lines.push(answer("q1", "deny"));
    lines.push(ask(
        "q2",
        "mcp__harness__harness_workloads_propose",
        "t2",
        serde_json::json!({"model": "claude-haiku-4-5-20251001", "text": "schema_version = 1"}),
    ));
    lines.push(answer("q2", "deny"));
    lines.push(ask(
        "q3",
        "mcp__harness__harness_features_propose",
        "t3",
        serde_json::json!({"model": "claude-haiku-4-5-20251001", "text": "schema_version = 1"}),
    ));
    lines.push(answer("q3", "allow"));
    lines.push(
        serde_json::json!({"dir": "out", "msg": {"type": "user", "message": {
        "role": "user", "content": [{"type": "tool_result", "tool_use_id": "t3",
        "is_error": false, "content": "{\"kind\":\"features\"}"}]}}}),
    );
    lines.push(serde_json::json!({"dir": "out", "msg": {"type": "result",
        "subtype": "success", "is_error": false, "queued_turn_count": 0}}));
    let rec = synthetic(&tmp, &lines);
    let mut c = chat(&tmp, &rec, "");
    // A workloads draft of the person's is kept; no features draft.
    c.drafts_kept = [false, true];
    c.send("propose", None, Instant::now()).unwrap();
    let ev = pump_until(&mut c, |c, _| !c.turn);
    assert!(asks(&ev).is_empty(), "{ev:?}");
    assert_eq!(
        ev.iter()
            .filter(|e| **e == Event::ProposalWritten { workloads: false })
            .count(),
        1,
        "{ev:?}"
    );
    assert!(
        !ev.contains(&Event::ProposalWritten { workloads: true }),
        "{ev:?}"
    );
    let t = text(&mut c);
    assert!(
        t.contains(
            "· propose the features file: refused — the proposal is written under the chat's \
             model: pass model = claude-haiku-4-5-20251001"
        ),
        "{t}"
    );
    assert!(
        t.contains(
            "· propose the workloads file: refused — a workloads draft of the person's is kept"
        ),
        "{t}"
    );
    assert!(
        t.contains("· write the chat's proposal of the features file — done"),
        "{t}"
    );
    let sent = stdin_log(&tmp);
    for q in ["q1", "q2"] {
        let deny = sent
            .iter()
            .find(|v| v["response"]["request_id"] == q)
            .unwrap();
        assert_eq!(deny["response"]["response"]["behavior"], "deny", "{q}");
    }
    end(&mut c);
}

/// The rebuild line names where harness-mcp was found: a workspace build
/// by `cargo build` in that checkout (release kept), anything else by
/// `cargo install`.
#[test]
fn the_rebuild_line_follows_where_harness_mcp_was_found() {
    assert_eq!(
        rebuild_line(Path::new("/w/RuHarness/target/debug/harness-mcp")),
        "cd /w/RuHarness && cargo build -p harness-mcp"
    );
    assert_eq!(
        rebuild_line(Path::new("/w/RuHarness/target/release/harness-mcp")),
        "cd /w/RuHarness && cargo build --release -p harness-mcp"
    );
    assert_eq!(
        rebuild_line(Path::new("/usr/local/bin/harness-mcp")),
        "cd <your RuHarness folder> && cargo install --locked --path crates/harness-mcp"
    );
}

/// §9.5, the chat as a conversation: consecutive reads fold into one line,
/// updated as each ends ("— done" once all are); a line of the chat's own
/// between them starts a new one; a failed read is named.
#[test]
fn consecutive_reads_fold_into_one_line() {
    let tmp = TmpDir::new("chat-fold");
    let rec = synthetic(&tmp, &start_lines());
    let mut c = chat(&tmp, &rec, "");
    let mut events = Vec::new();
    let read = |c: &mut Chat, events: &mut Vec<Event>, id: &str, tool: &str, input: Value| {
        c.handle(
            In::CanUseTool {
                request_id: format!("r-{id}"),
                tool: format!("mcp__harness__{tool}"),
                server: Some("harness".into()),
                input,
                tool_use_id: Some(id.into()),
            },
            Instant::now(),
            events,
        );
    };
    let ended = |c: &mut Chat, events: &mut Vec<Event>, id: &str, is_error: bool| {
        c.handle(
            In::ToolResults(vec![stream::ToolResult {
                tool_use_id: id.into(),
                is_error,
                text: "{}".into(),
            }]),
            Instant::now(),
            events,
        );
    };
    read(
        &mut c,
        &mut events,
        "t1",
        "harness_status",
        serde_json::json!({}),
    );
    read(
        &mut c,
        &mut events,
        "t2",
        "harness_unit",
        serde_json::json!({"unit": "u-lzgmini"}),
    );
    let lines = |c: &mut Chat| -> Vec<String> {
        c.transcript
            .cells
            .iter()
            .filter(|cell| matches!(cell.kind, transcript::Kind::Line(_)))
            .map(|cell| cell.text.clone())
            .collect()
    };
    assert_eq!(
        lines(&mut c),
        ["· read the project's status and piece u-lzgmini"]
    );
    ended(&mut c, &mut events, "t1", false);
    assert_eq!(
        lines(&mut c),
        ["· read the project's status and piece u-lzgmini"]
    );
    ended(&mut c, &mut events, "t2", false);
    assert_eq!(
        lines(&mut c),
        ["· read the project's status and piece u-lzgmini — done"]
    );
    // Another line between: the next read starts a line of its own.
    c.say(Tone::Dim, "something else");
    read(
        &mut c,
        &mut events,
        "t3",
        "harness_unit",
        serde_json::json!({"unit": "u-checksum"}),
    );
    read(
        &mut c,
        &mut events,
        "t4",
        "harness_status",
        serde_json::json!({}),
    );
    ended(&mut c, &mut events, "t3", true);
    ended(&mut c, &mut events, "t4", false);
    let all = lines(&mut c);
    assert_eq!(
        all.last().unwrap(),
        "· read piece u-checksum and the project's status — piece u-checksum failed"
    );
    assert_eq!(all.len(), 3, "{all:?}");
}

/// §9.5: the brief asks for one line before acting and short answers.
#[test]
fn the_brief_asks_for_short_answers() {
    assert!(BRIEF.contains("say what you will do in\none line, not a paragraph, and answer in at most four short lines unless the person asks for\nmore"), "{BRIEF}");
}
