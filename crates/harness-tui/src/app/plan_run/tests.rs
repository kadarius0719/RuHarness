//! Run the plan (docs/RUN-THE-PLAN-DESIGN.md, tasks 1 and 2) against the
//! fake chat: a live `cat` records what the cockpit writes, the chat's asks
//! and turn ends are driven in as the chat module reports them, and each
//! command is played with its events, its exit and the read after it — the
//! run's own Accept and Re-check too, with the ledger each outcome leaves.

use super::*;
use crate::app::asks::tests::{
    no_denial, press, said, sent, transcript, wait_denial, write_test_program, MODEL,
};
use crate::app::tests::{app_of, arm};
use crate::chat::{Event as ChatEvent, Problem, Trouble};
use crate::testutil::TmpDir;
use harness_core::attempts;
use serde_json::{json, Value};
use std::os::unix::process::ExitStatusExt;

const ZOPFLI: &str = "targets/zopfli";
const TRY: &str = "a-0123456789ab";

/// A cockpit over zopfli whose chat is live (a sink) and idle: its log.
fn run_app(tag: &str, tmp: &TmpDir) -> (App, PathBuf) {
    let mut a = app_of(ZOPFLI, tag);
    a.chat_on = true;
    let log = a.chat.test_live(&tmp.0, MODEL);
    a.chat.turn = false;
    (a, log)
}

/// A run started over what is pending now, each green piece left for the
/// person's Accept (task 1's run).
fn started(tag: &str, tmp: &TmpDir) -> (App, PathBuf) {
    started_with(tag, tmp, RunChoice::LeaveAccepting)
}

/// A run started over what is pending now, with `choice`.
fn started_with(tag: &str, tmp: &TmpDir, choice: RunChoice) -> (App, PathBuf) {
    let (mut a, log) = run_app(tag, tmp);
    let pieces = a.plan_run_pieces();
    a.plan_run_start(pieces, choice);
    assert!(a.plan_run.is_some(), "{}", said(&a));
    (a, log)
}

/// Later than every quiet the run waits for.
fn quiet() -> Instant {
    Instant::now() + Duration::from_secs(2)
}

/// The user messages the cockpit sent, their text.
fn messages(log: &Path, at_least: usize) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let m: Vec<String> = sent(log, 0)
            .into_iter()
            .filter(|v| v["type"] == "user")
            .map(|v| {
                v["message"]["content"][1]["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        if m.len() >= at_least || Instant::now() >= deadline {
            return m;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The chat asks (in generation `gen`): held as the chat module holds it.
fn ask_in(a: &mut App, gen: u64, rid: &str, tool: &str, input: Value) {
    a.chat.held.insert(rid.to_string());
    a.on_chat_event(
        ChatEvent::Ask {
            gen,
            request_id: rid.into(),
            tool_use_id: Some(format!("toolu_{rid}")),
            tool: tool.into(),
            input,
            model: Some(MODEL.into()),
        },
        Instant::now(),
    );
}

fn ask(a: &mut App, rid: &str, tool: &str, unit: &str) {
    let gen = a.chat.gen;
    ask_in(a, gen, rid, tool, json!({ "unit": unit }));
}

/// The chat's turn ends.
fn turn_ends(a: &mut App) {
    a.chat.turn = false;
    let gen = a.chat.gen;
    a.on_chat_event(
        ChatEvent::TurnEnded {
            gen,
            secs: Some(12.0),
            spent: None,
            error: None,
            stopped: false,
        },
        Instant::now(),
    );
}

fn event(a: &mut App, line: &str) {
    a.on_child_msg(ChildMsg::event(crate::events::parse_line(line)));
}

fn attempt_event(a: &mut App, unit: &str, id: &str, outcome: &str) {
    event(
        a,
        &format!(
            r#"{{"k":"attempt","unit":"{unit}","id":"{id}","outcome":"{outcome}","provider":"external","model":"{MODEL}","promoted":false,"promotion":""}}"#
        ),
    );
}

/// The command ends with `code`, and the read after it lands.
fn reaped(a: &mut App, code: i32) {
    let _ = a.on_child_exit(ExitStatus::from_raw(code << 8));
    assert!(a.load_now(), "the read after the reap");
}

/// The run's step, which must spawn: the command.
fn spawned(a: &mut App) -> Pending {
    match a.plan_run_step(quiet()) {
        Command::Spawn(p) => {
            a.on_spawned(&p);
            p
        }
        other => panic!("the run spawns: {other:?} ({})", said(a)),
    }
}

/// A try of `unit`'s Rust, chat-asked, bound to today's inputs:
/// `in-progress` (no turn) or finished with `outcome`.
fn rust_try(a: &mut App, unit: &str, id: &str, outcome: &str) {
    let ledger = Ledger::new(&a.config.target);
    let from = attempts::attempt_dir(&ledger, "u001-katajainen", "a-ef81857896e5");
    let mut r = AttemptRecord::load(&from).unwrap();
    let ctx = harness_core::TargetContext::open(&a.config.target, None).unwrap();
    let facts = harness_core::Facts::load(&ledger.facts_path()).unwrap();
    let u = a.snapshot.unit(unit).unwrap().unit.clone();
    let (source, driver) = attempts::current_binding(&ctx, &facts, &u).unwrap();
    r.id = id.into();
    r.unit = unit.into();
    r.unit_source = source;
    r.driver = driver;
    r.outcome = outcome.into();
    r.provider = "external".into();
    r.provider_kind = "external".into();
    r.model = MODEL.into();
    r.promoted = false;
    r.seeded_from = None;
    r.steer_note = None;
    r.note_by = None;
    if outcome == "in-progress" {
        r.turns.clear();
    } else if let Some(t) = r.turns.last_mut() {
        t.result = if outcome == "green" {
            "green".into()
        } else {
            "oracle".into()
        };
    }
    r.requester = Some(attempts::REQUESTER_CHAT.into());
    r.schema_version = attempts::schema_version_for(r.requester.as_deref());
    let to = attempts::attempt_dir(&ledger, unit, id);
    std::fs::create_dir_all(&to).unwrap();
    r.store(&to).unwrap();
}

/// The test program asked for, confirmed by the run, played to `outcome`
/// (green: the test program written and validated).
fn test_program_step(a: &mut App, log: &Path, rid: &str, unit: &str, outcome: &str) {
    ask(a, rid, "harness_gen_driver", unit);
    assert!(a.asks.shown().is_none(), "never on the request line");
    let p = spawned(a);
    assert_eq!(p.act, Act::GenDriver);
    attempt_event(a, unit, "d-0123456789ab", outcome);
    if outcome == "green" {
        write_test_program(a, unit);
    }
    reaped(a, if outcome == "green" { 0 } else { 3 });
    assert!(told(log, rid, outcome));
}

/// The chat was told `rid`'s outcome: `word`.
fn told(log: &Path, rid: &str, word: &str) -> bool {
    let m = wait_denial(log, rid);
    m.contains(&format!("\"outcome\":\"{word}\""))
}

/// The Rust asked for, confirmed by the run, played straight to `outcome`.
fn rust_step(a: &mut App, log: &Path, rid: &str, unit: &str, outcome: &str) {
    ask(a, rid, "harness_migrate", unit);
    let p = spawned(a);
    assert_eq!(p.act, Act::Migrate);
    rust_try(a, unit, TRY, outcome);
    attempt_event(a, unit, TRY, outcome);
    reaped(a, if outcome == "green" { 0 } else { 3 });
    assert!(told(log, rid, outcome));
}

fn status(a: &App) -> String {
    a.plan_run_line().unwrap_or_default()
}

fn last(a: &App) -> String {
    a.last.clone().unwrap_or_default()
}

/// The happy path, two pieces: the dialog from Space, each message, the
/// asks confirmed without a dialog, a hand-off and its permitted Continue,
/// green, the turn's end, the next piece — the status line at each stage,
/// the person's draft and the focus never touched.
#[test]
fn two_pieces_go_green_one_after_another() {
    let tmp = TmpDir::new("plan-happy");
    let (mut a, log) = run_app("plan-happy", &tmp);
    a.focus = Focus::Files;
    a.chat.input.insert("my own draft");
    // The tool row's Next line, and Space: the dialog.
    let next = a.next_step().unwrap();
    assert_eq!(next.text, "Run the plan — 9 pieces, one after another");
    assert_eq!(next.action, Some(Action::RunPlan));
    assert_eq!(press(&mut a, KeyCode::Char(' ')), Command::None);
    match &a.mode {
        Mode::Dialog(c) => {
            assert_eq!(c.title, "Run the plan?");
            assert!(matches!(&c.purpose, Purpose::RunPlan(p) if p.len() == 9));
            assert_eq!(c.dialog.buttons.len(), 3);
        }
        other => panic!("no dialog: {other:?} ({})", said(&a)),
    }
    // Run, I accept: the third button.
    arm(&mut a);
    press(&mut a, KeyCode::Right);
    press(&mut a, KeyCode::Right);
    assert_eq!(press(&mut a, KeyCode::Enter), Command::None);
    let run = a.plan_run.as_ref().expect("the run");
    assert_eq!(run.choice, RunChoice::LeaveAccepting);
    // Piece 1: its message, the piece selected.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.selection, Selection::Unit("u-cache".into()));
    let m = messages(&log, 1);
    assert_eq!(m.len(), 1);
    assert!(m[0].starts_with("Migrate u-cache. The cockpit's plan run sent this message"));
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 9 — u-cache, its test program · 0 green · 0 left red · \
         Esc stops after this step"
    );
    assert!(a
        .runlog
        .events
        .iter()
        .any(|e| e.words == "the plan run asked the chat to migrate u-cache (piece 1 of 9)"));
    // On screen: the status line under the panes.
    a.notice = None;
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(200, 40)).unwrap();
    term.draw(|f| crate::view::draw(f, &mut a)).unwrap();
    let screen: String = term
        .backend()
        .buffer()
        .content()
        .chunks(200)
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>() + "\n")
        .collect();
    assert!(
        screen.contains("Running the plan: piece 1 of 9 — u-cache, its test program"),
        "{screen}"
    );
    // Its test program: confirmed by the run, through the gates.
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    a.log_pass();
    assert!(a.runlog.events.iter().any(|e| e.words
        == "Make u-cache's test program (asked in chat) — started (allowed by the plan run you \
            confirmed)"));
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 9 — u-cache, its Rust · 0 green · 0 left red · Esc stops \
         after this step"
    );
    // The diary names the step that finished — its test program — not the
    // step the piece has moved on to (the first real run's diary said "its
    // Rust — green" after each test program, 2026-12-09).
    assert!(
        logged(&a, "the plan run: its test program — green"),
        "{:?}",
        a.runlog.events.iter().map(|e| &e.words).collect::<Vec<_>>()
    );
    assert!(!logged(&a, "the plan run: its Rust — green"));
    // Its Rust: a hand-off, the permission granted, the chat's answer run
    // as a permitted Continue.
    ask(&mut a, "r2", "harness_migrate", "u-cache");
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::Migrate);
    rust_try(&mut a, "u-cache", TRY, "in-progress");
    event(
        &mut a,
        &format!(
            r#"{{"k":"turn-start","unit":"u-cache","attempt":"{TRY}","index":1,"kind":"translate","request_key":"0123abcd"}}"#
        ),
    );
    event(
        &mut a,
        &format!(
            r#"{{"k":"awaiting","attempt":"{TRY}","path":"/t/units/u-cache/traces/chat/0123abcd.response.json","resume":"r","request_key":"0123abcd"}}"#
        ),
    );
    event(
        &mut a,
        r#"{"k":"error","kind":"awaiting","message":"waiting"}"#,
    );
    assert!(a.asks.permits.contains_key(TRY), "the permission granted");
    reaped(&mut a, 1);
    assert!(told(&log, "r2", "awaiting"));
    assert!(a.plan_run.is_some());
    let gen = a.chat.gen;
    a.chat
        .keys_read
        .insert((gen, TRY.into(), "0123abcd".into()));
    ask_in(
        &mut a,
        gen,
        "r3",
        "harness_answer",
        json!({"unit": "u-cache", "attempt": TRY, "request_key": "0123abcd", "text": "t"}),
    );
    assert!(a.asks.waiting.is_some(), "a permitted Continue");
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the run waits");
    let Command::Spawn(c) = a.chat_step(quiet()) else {
        panic!("the Continue runs: {}", said(&a));
    };
    a.on_spawned(&c);
    rust_try(&mut a, "u-cache", TRY, "green");
    attempt_event(&mut a, "u-cache", TRY, "green");
    reaped(&mut a, 0);
    assert!(told(&log, "r3", "green"));
    // Not decided before the turn's end.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().at, 0);
    turn_ends(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().green, ["u-cache"]);
    assert!(status(&a).starts_with(
        "Running the plan: piece 2 of 9 — u-hash, its test program · 1 green · 0 left red"
    ));
    // Piece 2: its message, then straight to green.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let m = messages(&log, 2);
    assert!(m[1].starts_with("Migrate u-hash. The cockpit's plan run sent this message"));
    assert_eq!(a.selection, Selection::Unit("u-hash".into()));
    test_program_step(&mut a, &log, "r4", "u-hash", "green");
    rust_step(&mut a, &log, "r5", "u-hash", "green");
    turn_ends(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(status(&a).starts_with(
        "Running the plan: piece 3 of 9 — u-lz77, its test program · 2 green · 0 left red"
    ));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(messages(&log, 3)[2].starts_with("Migrate u-lz77."));
    // Throughout: the person's draft and the focus untouched; nothing on
    // the request line.
    assert_eq!(a.chat.input.text, "my own draft");
    assert_eq!(a.focus, Focus::Files);
    assert!(a.asks.requests.is_empty());
    let t = transcript(&mut a);
    assert!(t.contains("the plan run confirms it"), "{t}");
    // Green pieces wait for the person's Accept: nothing accepted.
    for id in ["u-cache", "u-hash"] {
        let u = a.snapshot.unit(id).unwrap();
        assert!(files::acceptable(u).is_some(), "{id} waits for Accept");
    }
}

/// A piece left red, the next goes on; two in a row stop the run, both
/// named; Space after it starts a new run over what is left.
#[test]
fn a_red_piece_goes_on_and_two_in_a_row_stop() {
    let tmp = TmpDir::new("plan-red");
    let (mut a, log) = started("plan-red", &tmp);
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "red");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert_eq!(a.plan_run.as_ref().unwrap().red, ["u-cache"]);
    assert!(status(&a).contains("piece 2 of 9 — u-hash, its test program · 0 green · 1 left red"));
    // Piece 2: its test program never goes green — left red, and the run
    // stops, the two named.
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r3", "u-hash", "red");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-hash: two pieces in a row did not go green, u-cache and \
         u-hash — something may be wrong with the setup — open them and read why; then Space \
         on the tool row starts a new run over what is left. No piece went green; 2 were left \
         red."
    );
    assert_eq!(a.selection, Selection::Unit("u-hash".into()));
    // A new run covers what is still pending (u-cache red is pending).
    assert_eq!(a.plan_run_pieces().len(), 9);
}

/// After a stop, the new run skips a piece whose green try waits; the
/// green-try line comes back only once no run is offered.
#[test]
fn a_new_run_skips_a_piece_whose_green_try_waits() {
    let tmp = TmpDir::new("plan-again");
    let (mut a, _log) = run_app("plan-again", &tmp);
    write_test_program(&mut a, "u-cache");
    rust_try(&mut a, "u-cache", TRY, "green");
    assert!(a.reload(true));
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces.len(), 8);
    assert!(!pieces.contains(&"u-cache".to_string()));
    assert_eq!(
        a.next_step().unwrap().text,
        "Run the plan — 8 pieces, one after another"
    );
    // The chat off: today's line, the green try first.
    a.chat_on = false;
    assert!(a
        .next_step()
        .unwrap()
        .text
        .starts_with("u-cache has a GREEN try waiting for you"));
}

/// Each stop: the line names the piece, what happened and the way out;
/// nothing confirmed that was not expected.
#[test]
fn each_stop_says_what_happened_and_the_way_out() {
    type Cause = fn(&mut App);
    let after_message = |a: &mut App| {
        a.plan_run_step(quiet());
    };
    let cases: Vec<(&str, Cause, &str)> = vec![
        (
            "another-piece",
            |a| ask(a, "x1", "harness_gen_driver", "u-hash"),
            "the chat asked for something the run did not expect (Make u-hash's test program \
             — a model call, answered here in chat) — answer it on the chat's request line",
        ),
        (
            "another-tool",
            |a| {
                // With its test program and a red try, the run expects its
                // Rust: a Retry is another tool.
                write_test_program(a, "u-cache");
                rust_try(a, "u-cache", TRY, "red");
                assert!(a.reload(true));
                let gen = a.chat.gen;
                ask_in(a, gen, "x1", "harness_retry", json!({"unit": "u-cache", "attempt": TRY}));
            },
            "the chat asked for something the run did not expect (Retry",
        ),
        (
            "older-generation",
            |a| {
                let gen = a.chat.gen - 1;
                ask_in(a, gen, "x1", "harness_gen_driver", json!({"unit": "u-cache"}));
            },
            "the chat asked for something the run did not expect",
        ),
        (
            "refused-ask",
            |a| ask(a, "x1", "harness_frobnicate", "u-cache"),
            "a request was refused: not available in the cockpit",
        ),
        (
            "refused-at-the-gate",
            |a| {
                ask(a, "x1", "harness_gen_driver", "u-cache");
                a.last_load_error = Some("the plan is torn".into());
                a.plan_run_step(quiet());
            },
            "a request was refused: the ledger could not be re-read (the plan is torn)",
        ),
        (
            "chat-ended",
            |a| {
                let gen = a.chat.gen;
                a.on_chat_event(ChatEvent::Ended { gen }, Instant::now());
            },
            "the chat ended — Space on the tool row starts a new run over what is left",
        ),
        (
            "unavailable",
            |a| {
                a.on_chat_event(
                    ChatEvent::Unavailable {
                        problem: Problem {
                            trouble: Trouble::NotSignedIn,
                            seen: "Not logged in".into(),
                            fix: None,
                        },
                    },
                    Instant::now(),
                );
            },
            "the chat cannot be used:",
        ),
        (
            "silent",
            |a| {
                a.chat.turn = true;
                let later = quiet() + SILENCE + Duration::from_secs(1);
                a.plan_run_step(later);
            },
            "the chat said nothing for 15 minutes",
        ),
        (
            "esc",
            |a| {
                a.focus = Focus::Files;
                press(a, KeyCode::Esc);
                a.plan_run_step(quiet());
            },
            "you pressed Esc — Space on the tool row starts a new run over what is left",
        ),
        (
            "chat-stopped",
            |a| {
                a.chat.turn = true;
                a.chat_stop();
            },
            "you stopped the chat",
        ),
        (
            "withdrawn",
            |a| {
                let gen = a.chat.gen;
                a.on_chat_event(
                    ChatEvent::Withdrawn {
                        gen,
                        request_id: "x9".into(),
                    },
                    Instant::now(),
                );
            },
            "the chat withdrew its request",
        ),
        (
            "foreign",
            |a| {
                let gen = a.chat.gen;
                a.on_chat_event(ChatEvent::Foreign { gen }, Instant::now());
            },
            "a message the cockpit did not send reached the chat",
        ),
        (
            "turn-error",
            |a| {
                a.chat.turn = false;
                let gen = a.chat.gen;
                a.on_chat_event(
                    ChatEvent::TurnEnded {
                        gen,
                        secs: None,
                        spent: None,
                        error: Some("API Error: overloaded".into()),
                        stopped: false,
                    },
                    Instant::now(),
                );
                a.plan_run_step(quiet());
            },
            "an error: the chat's reply ended in an error: API Error: overloaded — read the log (L)",
        ),
    ];
    for (name, cause, words) in cases {
        let tmp = TmpDir::new(&format!("plan-stop-{name}"));
        let (mut a, _log) = started(&format!("plan-stop-{name}"), &tmp);
        after_message(&mut a);
        assert!(a.plan_run.as_ref().unwrap().sent, "{name}");
        cause(&mut a);
        assert!(a.plan_run.is_none(), "{name}: still running ({})", said(&a));
        let line = last(&a);
        assert!(
            line.starts_with("The plan run stopped at u-cache: "),
            "{name}: {line}"
        );
        assert!(line.contains(words), "{name}: {line}");
        assert!(
            line.ends_with("No piece went green; none was left red."),
            "{name}: {line}"
        );
        assert!(a.last_stopped, "{name}");
        assert_eq!(a.selection, Selection::Unit("u-cache".into()), "{name}");
        assert!(a
            .runlog
            .events
            .iter()
            .any(|e| e.words == line && e.piece.as_deref() == Some("u-cache")));
        // Nothing the run did not expect was confirmed: an ask stays on the
        // request line, unanswered.
        if name.starts_with("another") || name == "older-generation" {
            assert!(a.asks.shown().is_some(), "{name}");
            assert!(no_denial(&tmp.0.join("sent.jsonl"), "x1"), "{name}");
        }
    }
}

/// A stale plan stops the run before its message; so does a try left in
/// progress at the turn's end.
#[test]
fn a_stale_plan_and_a_try_in_progress_stop() {
    let tmp = TmpDir::new("plan-stale");
    let (mut a, log) = started("plan-stale", &tmp);
    let at = a
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-cache")
        .unwrap();
    let lib = a
        .files
        .files
        .iter()
        .find(|f| f.owner == Some(at))
        .unwrap()
        .path
        .clone();
    let path = a.snapshot.root.join(&lib);
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("\n/* changed */\n");
    std::fs::write(&path, text).unwrap();
    assert!(a.reload(true));
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).starts_with("The plan run stopped at u-cache: the plan is out of date: "),
        "{}",
        last(&a)
    );
    assert!(messages(&log, 0).is_empty(), "no message sent");

    let tmp = TmpDir::new("plan-in-progress");
    let (mut a, log) = started("plan-in-progress", &tmp);
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    ask(&mut a, "r2", "harness_migrate", "u-cache");
    spawned(&mut a);
    rust_try(&mut a, "u-cache", TRY, "in-progress");
    event(
        &mut a,
        &format!(
            r#"{{"k":"awaiting","attempt":"{TRY}","path":"/t/x.response.json","resume":"r","request_key":"0123abcd"}}"#
        ),
    );
    reaped(&mut a, 1);
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).contains("its try still waits for an answer — open the piece to answer it"),
        "{}",
        last(&a)
    );
}

/// Esc stops after the step in hand: the act running finishes, its outcome
/// told; then the run stops, the next ask on the request line.
#[test]
fn esc_stops_after_the_step_in_hand() {
    let tmp = TmpDir::new("plan-esc");
    let (mut a, _log) = started("plan-esc", &tmp);
    a.plan_run_step(quiet());
    ask(&mut a, "r1", "harness_gen_driver", "u-cache");
    let p = spawned(&mut a);
    a.focus = Focus::Chat;
    press(&mut a, KeyCode::Esc);
    assert!(a.plan_run.as_ref().unwrap().esc);
    assert!(status(&a).ends_with("stopping after this step"));
    assert!(!a.chat.stopping(), "the chat is not stopped");
    // The step in hand goes on.
    attempt_event(&mut a, "u-cache", "d-0123456789ab", "green");
    write_test_program(&mut a, "u-cache");
    a.running = true;
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "not while it runs");
    a.running = false;
    let _ = p;
    reaped(&mut a, 0);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    assert!(last(&a).contains("you pressed Esc"), "{}", last(&a));
    // The chat's next ask is the person's, on the request line.
    ask(&mut a, "r2", "harness_migrate", "u-cache");
    assert!(a.asks.shown().is_some());
}

/// The person's own acts during a run: greyed and refused with the exact
/// words; Space too. Quit and New chat say the run stops, and stop it.
#[test]
fn the_persons_acts_wait_and_quit_or_new_chat_stop_the_run() {
    let tmp = TmpDir::new("plan-guard");
    let (mut a, _log) = started("plan-guard", &tmp);
    a.plan_run_step(quiet());
    a.focus = Focus::Files;
    a.select(Selection::Project);
    let items = a.menu_items();
    let scan = items
        .iter()
        .find(|i| i.action == Action::Act(Act::Scan))
        .unwrap();
    assert_eq!(scan.greyed.as_deref(), Some(PLAN_RUNNING));
    assert_eq!(
        PLAN_RUNNING,
        "the plan is running — Esc stops it after this step"
    );
    assert!(items
        .iter()
        .find(|i| i.action == Action::Reread)
        .unwrap()
        .greyed
        .is_none());
    // A dialog opened before is refused at confirm.
    let p = scan.pending.clone().unwrap();
    assert_eq!(a.confirm_gate(&p), Err(PLAN_RUNNING.to_string()));
    press(&mut a, KeyCode::Char(' '));
    assert_eq!(said(&a), PLAN_RUNNING);
    assert_eq!(
        a.next_step().unwrap().text,
        "The plan is running — Esc stops it after this step"
    );
    // Quit: asked, saying the run stops; Cancel keeps it.
    press(&mut a, KeyCode::Char('q'));
    match &a.mode {
        Mode::Dialog(c) => assert!(c.body.iter().any(|l| l == "The plan run stops.")),
        other => panic!("{other:?}"),
    }
    arm(&mut a);
    press(&mut a, KeyCode::Esc);
    assert!(a.plan_run.is_some());
    press(&mut a, KeyCode::Char('q'));
    arm(&mut a);
    press(&mut a, KeyCode::Right);
    assert_eq!(press(&mut a, KeyCode::Enter), Command::Quit);
    assert!(a.plan_run.is_none());
    assert!(last(&a).contains("you quit"));
    // New chat.
    let tmp = TmpDir::new("plan-guard-new");
    let (mut a, _log) = started("plan-guard-new", &tmp);
    a.plan_run_step(quiet());
    a.chat_ask_new();
    match &a.mode {
        Mode::Dialog(c) => assert!(c.body.iter().any(|l| l == "The plan run stops.")),
        other => panic!("{other:?}"),
    }
    arm(&mut a);
    press(&mut a, KeyCode::Right);
    press(&mut a, KeyCode::Enter);
    assert!(a.plan_run.is_none());
    assert!(last(&a).contains("you started a new chat"), "{}", last(&a));
    // Back to the project view: asked, saying the run stops; it stops.
    let tmp = TmpDir::new("plan-guard-leave");
    let (mut a, _log) = started("plan-guard-leave", &tmp);
    a.plan_run_step(quiet());
    a.choose(&crate::menu::item("Back", Action::BackToProject, None));
    match &a.mode {
        Mode::Dialog(c) => {
            assert!(matches!(c.purpose, Purpose::Switch(_)));
            assert!(c.body.iter().any(|l| l == "The plan run stops."));
        }
        other => panic!("{other:?} ({})", said(&a)),
    }
    arm(&mut a);
    press(&mut a, KeyCode::Right);
    press(&mut a, KeyCode::Enter);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).contains("you left the tool's screen"),
        "{}",
        last(&a)
    );
    // The person's own message stops it too.
    let tmp = TmpDir::new("plan-guard-wrote");
    let (mut a, _log) = started("plan-guard-wrote", &tmp);
    a.plan_run_step(quiet());
    a.chat.input.insert("hello");
    a.chat_send(Instant::now());
    assert!(
        last(&a).contains("you sent the chat a message"),
        "{}",
        last(&a)
    );
}

/// The Next line and its count (several, one, none), the menu item, the
/// dialog's sentences with and without the whole-program warning, Cancel.
#[test]
fn the_offer_the_menu_item_and_the_dialog() {
    let tmp = TmpDir::new("plan-offer");
    let (mut a, _log) = run_app("plan-offer", &tmp);
    a.select(Selection::Project);
    let items = a.menu_items();
    let it = items.iter().find(|i| i.action == Action::RunPlan).unwrap();
    assert_eq!(it.label, "Run the plan — every piece, one after another");
    assert!(it.model && it.greyed.is_none());
    assert!(it.about.len() <= 76, "{}", it.about);
    // A piece row keeps its by-hand steps.
    a.select(Selection::Unit("u-hash".into()));
    assert!(a.menu_items().iter().all(|i| i.action != Action::RunPlan));
    assert_ne!(
        a.pane_next(&Selection::Unit("u-hash".into()))
            .and_then(|n| n.action),
        Some(Action::RunPlan)
    );
    // One piece; none.
    assert_eq!(next_words(1), "Run the plan — 1 piece, one after another");
    for i in 0..a.files.units.len() {
        let id = a.snapshot.units[i].unit.id.clone();
        if id != "u-zopfli_lib" && a.files.units[i].state.before_rust() {
            a.files.units[i].state = UnitState::OriginUnknown;
        }
    }
    assert_eq!(
        a.next_step().unwrap().text,
        "Run the plan — 1 piece, one after another"
    );
    for u in &mut a.files.units {
        if u.state.before_rust() {
            u.state = UnitState::OriginUnknown;
        }
    }
    assert_eq!(a.plan_run_offered(), 0);
    assert_ne!(a.next_step().and_then(|n| n.action), Some(Action::RunPlan));
    // The dialog's words: what it does (the repairs read, not assumed),
    // who writes, Accept left to the person, the stops.
    let tmp = TmpDir::new("plan-offer-2");
    let (mut a, _log) = run_app("plan-offer-2", &tmp);
    a.migrate_turns = 6;
    a.driver_repairs = 2;
    let body = a.plan_run_body(&a.plan_run_pieces());
    assert_eq!(
        body,
        [
            "For each of the 9 pieces with no Rust yet, in the plan's order: its test program, \
             its Rust, and the judge on both, with up to 2 repairs of the test program and 5 \
             of the Rust.",
            "The chat's model writes them, signed in with your Claude subscription. No time or \
             cost can be told in advance; the chat shows each reply's time and usage.",
            "y: each green piece is accepted at once, through Accept's own checks (left red if \
             they fail). At the end, the pieces not yet checked on the program as it then \
             stands are re-checked.",
            "l: each green piece waits for your Accept.",
            "A piece that does not go green is left red, and the run goes on.",
            "It stops for a question for you, a refusal, an error, two pieces in a row not \
             green, 15 minutes with no word from the chat, or Esc (after the step in hand).",
        ]
    );
    a.migrate_turns = 4;
    a.driver_repairs = 3;
    assert!(a.plan_run_body(&["u-cache".into()])[0].starts_with(
        "For the one piece with no Rust yet, u-cache: its test program, its Rust, and the \
         judge on both, with up to 3 repairs each."
    ));
    // Without the whole-program check: the warning line.
    let toml = a.config.config_file();
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("[oracle.whole_program]", "[oracle.not_whole]"),
    )
    .unwrap();
    let body = a.plan_run_body(&a.plan_run_pieces());
    assert_eq!(
        body.last().unwrap(),
        "The whole-program check is not set up: each piece is checked on its own only."
    );
    // Cancel: nothing runs.
    a.focus = Focus::Files;
    a.select(Selection::Project);
    press(&mut a, KeyCode::Char(' '));
    assert!(matches!(&a.mode, Mode::Dialog(c) if c.title == "Run the plan?"));
    arm(&mut a);
    press(&mut a, KeyCode::Esc);
    assert!(a.plan_run.is_none());
    assert_eq!(said(&a), "Run the plan: not run");
    // The chat unavailable: the line leads to the connection check.
    a.chat.problem = Some(Problem {
        trouble: Trouble::NotSignedIn,
        seen: "Not logged in".into(),
        fix: None,
    });
    let next = a.pane_next(&Selection::Project).unwrap();
    assert!(
        next.text
            .starts_with("Run the plan — the chat does that, and it is unavailable"),
        "{}",
        next.text
    );
    assert_eq!(next.action, Some(Action::CheckChat));
}

/// An ask is never confirmed by the run when no run is on, and never
/// before the quiet a permitted Continue waits for.
#[test]
fn the_run_confirms_only_its_own_ask_and_only_when_quiet() {
    let tmp = TmpDir::new("plan-quiet");
    let (mut a, log) = run_app("plan-quiet", &tmp);
    ask(&mut a, "r0", "harness_gen_driver", "u-cache");
    assert!(
        a.asks.shown().is_some(),
        "no run: the person's request line"
    );
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(no_denial(&log, "r0"));

    let tmp = TmpDir::new("plan-quiet-2");
    let (mut a, _log) = started("plan-quiet-2", &tmp);
    a.plan_run_step(quiet());
    ask(&mut a, "r1", "harness_gen_driver", "u-cache");
    // A menu open, a key just pressed, a command running: it waits.
    a.open_menu();
    assert!(matches!(a.mode, Mode::Menu(_)));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    a.mode = Mode::Normal;
    let now = Instant::now();
    a.asks.last_press = Some(now);
    assert_eq!(a.plan_run_step(now), Command::None);
    a.running = true;
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    a.running = false;
    assert!(matches!(a.plan_run_step(quiet()), Command::Spawn(_)));
}

// Task 2: the run accepts its own green tries.

/// The ledger as `promote` leaves it when the Accept held: the try marked
/// promoted, the piece verified.
fn promoted(a: &App, unit: &str, id: &str) {
    let ledger = Ledger::new(&a.config.target);
    let dir = attempts::attempt_dir(&ledger, unit, id);
    let mut r = AttemptRecord::load(&dir).unwrap();
    r.promoted = true;
    r.store(&dir).unwrap();
    let plan = ledger.plan_path();
    let text = std::fs::read_to_string(&plan).unwrap();
    let from = format!("id = \"{unit}\"\nstatus = \"pending\"");
    assert!(text.contains(&from), "{unit} pending in the plan");
    std::fs::write(
        &plan,
        text.replace(&from, &format!("id = \"{unit}\"\nstatus = \"verified\"")),
    )
    .unwrap();
}

/// The run's Accept of `unit`'s try: spawned (exactly `promote <unit> <the
/// run's try>`, no `--replace`), its event, the ledger it leaves (`holds`:
/// accepted; else rolled back, nothing changed), its exit, the read after.
fn accept_step(a: &mut App, unit: &str, holds: bool) {
    let p = spawned(a);
    assert_eq!(p.act, Act::Accept);
    assert!(p.chat.is_none());
    assert_eq!(p.attempt.as_deref(), Some(TRY));
    assert_eq!(
        crate::app::tests::strs(&p.argv),
        [
            crate::app::tests::HARNESS,
            "--json",
            "promote",
            unit,
            TRY,
            &format!("--target={}", a.config.target.display()),
        ]
    );
    event(
        a,
        &format!(
            r#"{{"k":"promote","unit":"{unit}","attempt":"{TRY}","result":"{}"}}"#,
            if holds { "verified" } else { "rolled-back" }
        ),
    );
    if holds {
        promoted(a, unit, TRY);
    }
    let code = if holds { 0 } else { 3 };
    event(a, &format!(r#"{{"k":"result","exit":{code}}}"#));
    reaped(a, code);
}

/// The end's Re-check ends with `code`: its result, its exit, the read.
fn recheck_ends(a: &mut App, code: i32) {
    event(a, &format!(r#"{{"k":"result","exit":{code}}}"#));
    reaped(a, code);
}

/// A piece's whole step up to its green try, its turn ended: the message,
/// its test program, its Rust.
fn green_piece(a: &mut App, log: &Path, rids: (&str, &str), unit: &str) {
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
    test_program_step(a, log, rids.0, unit, "green");
    rust_step(a, log, rids.1, unit, "green");
    turn_ends(a);
}

/// The log has a row with exactly these words.
fn logged(a: &App, words: &str) -> bool {
    a.runlog.events.iter().any(|e| e.words == words)
}

/// u001-katajainen, whose Rust is accepted, not yet checked on the program
/// as it stands (its features behind): the tool row's Re-check is offered.
fn u001_behind(a: &mut App) {
    let u = a
        .snapshot
        .units
        .iter_mut()
        .find(|u| u.unit.id == "u001-katajainen")
        .unwrap();
    u.report.features = Some(harness_core::features::Coverage::Behind(vec![
        "program".into()
    ]));
    assert_eq!(a.behind_pieces(), ["u001-katajainen"]);
}

/// Two pieces go green and the run accepts each, one after another, with
/// exactly the Accept a person's runs (no dialog); the status line at each
/// stage, the log's who-allowed-it, the draft and focus untouched.
#[test]
fn two_pieces_go_green_and_are_accepted_one_after_another() {
    let tmp = TmpDir::new("plan-accept");
    let (mut a, log) = run_app("plan-accept", &tmp);
    a.focus = Focus::Files;
    a.chat.input.insert("my own draft");
    // The dialog: y is Run and accept green pieces.
    press(&mut a, KeyCode::Char(' '));
    assert!(matches!(&a.mode, Mode::Dialog(c) if c.title == "Run the plan?"));
    arm(&mut a);
    assert_eq!(press(&mut a, KeyCode::Char('y')), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().choice, RunChoice::Accept);
    assert!(a.runlog.events.iter().any(|e| e.words.starts_with(
        "the plan run started, accepting each green piece: 9 pieces — u-cache, u-hash"
    )));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 9 — u-cache, its test program · 0 accepted · 0 left red · \
         Esc stops after this step"
    );
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 9 — u-cache, its Rust · 0 accepted · 0 left red · Esc \
         stops after this step"
    );
    rust_step(&mut a, &log, "r2", "u-cache", "green");
    turn_ends(&mut a);
    // Green: the run's Accept comes next, as part of the piece's step.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 9 — u-cache, accepting it · 0 accepted · 0 left red · Esc \
         stops after this step"
    );
    assert!(logged(
        &a,
        "the plan run: u-cache went green — the run accepts its try a-0123"
    ));
    // Not before the quiet a person's act waits for.
    let now = Instant::now();
    a.asks.last_press = Some(now);
    assert_eq!(a.plan_run_step(now), Command::None);
    accept_step(&mut a, "u-cache", true);
    a.log_pass();
    assert!(
        a.runlog
            .events
            .iter()
            .any(|e| e.words.starts_with("Accept ")
                && e.words.ends_with(
                    "as u-cache's Rust — started (allowed by the plan run you confirmed)"
                )),
        "{:#?}",
        a.runlog.events.iter().map(|e| &e.words).collect::<Vec<_>>()
    );
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(logged(
        &a,
        "the plan run: u-cache is accepted — its Rust is in the program"
    ));
    assert_eq!(a.plan_run.as_ref().unwrap().accepted, ["u-cache"]);
    assert_eq!(
        status(&a),
        "Running the plan: piece 2 of 9 — u-hash, its test program · 1 accepted · 0 left red · \
         Esc stops after this step"
    );
    // Piece 2, the same way.
    green_piece(&mut a, &log, ("r3", "r4"), "u-hash");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(status(&a).contains("u-hash, accepting it · 1 accepted"));
    accept_step(&mut a, "u-hash", true);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        status(&a),
        "Running the plan: piece 3 of 9 — u-lz77, its test program · 2 accepted · 0 left red · \
         Esc stops after this step"
    );
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(messages(&log, 3)[2].starts_with("Migrate u-lz77."));
    // Both accepted in the ledger as read: no green try waits.
    for id in ["u-cache", "u-hash"] {
        let u = a.snapshot.unit(id).unwrap();
        assert!(u.attempt(TRY).unwrap().record.promoted, "{id}");
        assert!(files::acceptable(u).is_none(), "{id}");
    }
    assert_eq!(a.chat.input.text, "my own draft");
    assert_eq!(a.focus, Focus::Files);
    assert!(a.asks.requests.is_empty());
}

/// With l, nothing is accepted: the green piece's step ends at green, the
/// next piece's message comes next, and the end line is task 1's.
#[test]
fn with_l_nothing_is_accepted() {
    let tmp = TmpDir::new("plan-leave");
    let (mut a, log) = started("plan-leave", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece went green and waits for your Accept; none was left red."
    );
    assert!(logged(
        &a,
        "the plan run: u-cache went green — it waits for your Accept"
    ));
    let u = a.snapshot.unit("u-cache").unwrap();
    assert_eq!(files::acceptable(u), Some(TRY), "waits for the person");
    assert!(!a
        .runlog
        .events
        .iter()
        .any(|e| e.words.starts_with("Accept ")));
}

/// An Accept rolled back (the judge's check in place was red) leaves the
/// piece red with its try, and the run goes on; a second in a row stops it.
#[test]
fn a_rolled_back_accept_leaves_the_piece_red_and_two_in_a_row_stop() {
    let tmp = TmpDir::new("plan-rollback");
    let (mut a, log) = started_with("plan-rollback", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", false);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().red, ["u-cache"]);
    assert_eq!(
        status(&a),
        "Running the plan: piece 2 of 9 — u-hash, its test program · 0 accepted · 1 left red · \
         Esc stops after this step"
    );
    assert!(a.runlog.events.iter().any(|e| e
        .words
        .starts_with("the plan run: u-cache's Accept did not hold — left red, its try kept")));
    // The try is kept, still green, for the person.
    let u = a.snapshot.unit("u-cache").unwrap();
    assert_eq!(files::acceptable(u), Some(TRY));
    // Piece 2: its Accept rolled back too — the run stops, both named.
    green_piece(&mut a, &log, ("r3", "r4"), "u-hash");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-hash", false);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-hash: two pieces in a row were left red, u-cache and u-hash — \
         something may be wrong with the setup — open them and read why; then Space on the tool \
         row starts a new run over what is left. No piece was accepted; 2 were left red."
    );
    assert_eq!(a.selection, Selection::Unit("u-hash".into()));
}

/// An Accept a gate refuses before it starts stops the run, with the
/// reason and the way out; the green try waits for the person.
#[test]
fn an_accept_refused_by_a_gate_stops_the_run() {
    let tmp = TmpDir::new("plan-accept-refused");
    let (mut a, log) = started_with("plan-accept-refused", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.as_ref().unwrap().accepting.is_some());
    // Another writer holds the ledger.
    std::fs::write(
        Ledger::new(&a.config.target).lock_path(),
        format!(
            "{{\"pid\":{},\"command\":\"verify u-lib\",\"started\":\"2026-09-25T00:00:00Z\"}}\n",
            std::process::id()
        ),
    )
    .unwrap();
    assert_eq!(a.plan_run_step(quiet()), Command::None, "nothing spawned");
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-cache: its Accept was refused: busy: re-checking u-lib — wait \
         for it to finish — its green try waits for your Accept on the try's row; then Space on \
         the tool row starts a new run over what is left. No piece was accepted; none was left \
         red. u-cache went green and waits for your Accept."
    );
    assert!(a.last_stopped);
    let u = a.snapshot.unit("u-cache").unwrap();
    assert_eq!(files::acceptable(u), Some(TRY));
}

/// The run never accepts a try that existed before its message, even once
/// it is green: the piece is left red, and no Accept is spawned.
#[test]
fn the_run_never_accepts_a_try_from_before_its_message() {
    const OLD: &str = "a-00000000aaaa";
    let tmp = TmpDir::new("plan-accept-old");
    let (mut a, log) = run_app("plan-accept-old", &tmp);
    write_test_program(&mut a, "u-cache");
    rust_try(&mut a, "u-cache", OLD, "red");
    assert!(a.reload(true));
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces[0], "u-cache", "a red try: still pending");
    a.plan_run_start(pieces, RunChoice::Accept);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(messages(&log, 1).len(), 1);
    // The older try turns green meanwhile; the chat asks for nothing.
    rust_try(&mut a, "u-cache", OLD, "green");
    assert!(a.reload(true));
    let u = a.snapshot.unit("u-cache").unwrap();
    assert_eq!(
        files::acceptable(u),
        Some(OLD),
        "green, and acceptable by hand"
    );
    turn_ends(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().red, ["u-cache"]);
    assert!(a.plan_run.as_ref().unwrap().accepting.is_none());
    // The next step is piece 2's message, never an Accept.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(messages(&log, 2)[1].starts_with("Migrate u-hash."));
    assert!(!a
        .runlog
        .events
        .iter()
        .any(|e| e.words.starts_with("Accept ")));
    let u = a.snapshot.unit("u-cache").unwrap();
    assert!(!u.attempt(OLD).unwrap().record.promoted);
}

/// The dialog: its three buttons (the safe one first), both choices said,
/// and the line for pieces whose green try already waits (0, 1, 2).
#[test]
fn the_dialog_offers_both_runs_and_names_green_tries_left_out() {
    let tmp = TmpDir::new("plan-dialog");
    let (mut a, _log) = run_app("plan-dialog", &tmp);
    a.focus = Focus::Files;
    a.select(Selection::Project);
    press(&mut a, KeyCode::Char(' '));
    let Mode::Dialog(c) = &a.mode else {
        panic!("{:?} ({})", a.mode, said(&a))
    };
    let buttons: Vec<(String, &str)> = c
        .dialog
        .buttons
        .iter()
        .map(|b| (b.label.to_string(), b.key))
        .collect();
    assert_eq!(
        buttons,
        [
            ("Cancel".to_string(), "Esc"),
            ("Run and accept green pieces".to_string(), "y"),
            ("Run, I accept".to_string(), "l"),
        ]
    );
    assert!(c.body.iter().any(|l| l
        == "y: each green piece is accepted at once, through Accept's own checks (left red if \
            they fail). At the end, the pieces not yet checked on the program as it then \
            stands are re-checked."));
    assert!(c
        .body
        .iter()
        .any(|l| l == "l: each green piece waits for your Accept."));
    assert!(!c.body.iter().any(|l| l.contains("already")), "none waits");
    // l: the run leaves accepting to the person.
    arm(&mut a);
    press(&mut a, KeyCode::Char('l'));
    assert_eq!(
        a.plan_run.as_ref().unwrap().choice,
        RunChoice::LeaveAccepting
    );
    // One, then two pieces with a green try waiting: left out, said.
    let tmp = TmpDir::new("plan-dialog-2");
    let (mut a, _log) = run_app("plan-dialog-2", &tmp);
    write_test_program(&mut a, "u-cache");
    rust_try(&mut a, "u-cache", TRY, "green");
    assert!(a.reload(true));
    let body = a.plan_run_body(&a.plan_run_pieces());
    assert!(body.iter().any(|l| l
        == "1 piece already has a green try waiting for your Accept: the run leaves it to you."));
    write_test_program(&mut a, "u-hash");
    rust_try(&mut a, "u-hash", TRY, "green");
    assert!(a.reload(true));
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces.len(), 7);
    let body = a.plan_run_body(&pieces);
    assert!(body.iter().any(|l| l
        == "2 pieces already have a green try waiting for your Accept: the run leaves them to \
            you."));
    assert!(body[0].starts_with("For each of the 7 pieces with no Rust yet"));
}

/// The end's Re-check: run by the run itself after it accepted a piece,
/// when the cockpit says pieces need one — its green said in the end line.
#[test]
fn the_end_re_checks_the_pieces_not_yet_checked() {
    let tmp = TmpDir::new("plan-recheck");
    let (mut a, log) = started_with("plan-recheck", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", true);
    u001_behind(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "{}", last(&a));
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 1 — the last re-check · 1 accepted · 0 left red · Esc \
         stops after this step"
    );
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::RecheckBehind);
    assert_eq!(
        crate::app::tests::strs(&p.argv)[2..4],
        ["verify".to_string(), "--behind".to_string()]
    );
    a.log_pass();
    assert!(logged(
        &a,
        "Re-check 1 piece — started (allowed by the plan run you confirmed)"
    ));
    recheck_ends(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece is in Rust and accepted; none was left red. The last \
         re-check is green: u001-katajainen is checked on the program as it now stands."
    );
    assert!(!a.last_stopped);
}

/// The end's Re-check found a piece red: said in the end line, not hidden.
#[test]
fn a_red_end_re_check_is_said() {
    let tmp = TmpDir::new("plan-recheck-red");
    let (mut a, log) = started_with("plan-recheck-red", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", true);
    u001_behind(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    spawned(&mut a);
    recheck_ends(&mut a, 3);
    // The verdict the re-check wrote: red.
    a.snapshot
        .units
        .iter_mut()
        .find(|u| u.unit.id == "u001-katajainen")
        .unwrap()
        .report
        .verdict
        .green = Some(false);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece is in Rust and accepted; none was left red. The last \
         re-check found u001-katajainen red on the program as it now stands — open it and read \
         why."
    );
    assert!(a
        .runlog
        .events
        .iter()
        .any(|e| e.words == last(&a) && e.tone == runlog::Tone::Warn));
    // A re-check that failed with no red verdict: said, with the way out.
    let tmp = TmpDir::new("plan-recheck-failed");
    let (mut a, log) = started_with("plan-recheck-failed", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", true);
    u001_behind(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    spawned(&mut a);
    recheck_ends(&mut a, 2);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece is in Rust and accepted; none was left red. The last \
         re-check did not finish: failed (exit 2) — read the log (L), then choose Re-check the 1 \
         piece not yet checked in the tool row's menu."
    );
}

/// No Re-check when none is needed, nor after a run that accepted nothing;
/// and when it cannot start, the end line says it is still to do and how.
#[test]
fn the_end_re_check_runs_only_when_needed_and_says_when_it_cannot_start() {
    // Accepted, nothing behind: the end at once.
    let tmp = TmpDir::new("plan-recheck-none");
    let (mut a, log) = started_with("plan-recheck-none", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", true);
    assert!(a.behind_pieces().is_empty());
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece is in Rust and accepted; none was left red."
    );
    // Nothing accepted (rolled back), pieces behind: no Re-check.
    let tmp = TmpDir::new("plan-recheck-red-only");
    let (mut a, log) = started_with("plan-recheck-red-only", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", false);
    u001_behind(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: no piece was accepted; 1 was left red."
    );
    // Needed, and its gate refuses: still to do, and how.
    let tmp = TmpDir::new("plan-recheck-cannot");
    let (mut a, log) = started_with("plan-recheck-cannot", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", true);
    u001_behind(&mut a);
    a.snapshot
        .units
        .iter_mut()
        .find(|u| u.unit.id == "u001-katajainen")
        .unwrap()
        .crate_dir = None;
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the end begins");
    assert_eq!(a.plan_run_step(quiet()), Command::None, "nothing spawned");
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece is in Rust and accepted; none was left red. The re-check \
         of the pieces not yet checked is still to do (u001-katajainen has no Rust — press g and \
         look again) — choose Re-check the 1 piece not yet checked in the tool row's menu."
    );
}

/// Esc pressed while the run's Accept runs: the Accept finishes, then the
/// run stops; no next message.
#[test]
fn esc_during_the_accept_stops_the_run_after_it() {
    let tmp = TmpDir::new("plan-accept-esc");
    let (mut a, log) = started_with("plan-accept-esc", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::Accept);
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert!(a.plan_run.as_ref().unwrap().esc);
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 9 — u-cache, accepting it · 0 accepted · 0 left red · \
         stopping after this step"
    );
    promoted(&a, "u-cache", TRY);
    reaped(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-cache: you pressed Esc — Space on the tool row starts a new \
         run over what is left. 1 piece was accepted; none was left red."
    );
    assert!(
        a.snapshot
            .unit("u-cache")
            .unwrap()
            .attempt(TRY)
            .unwrap()
            .record
            .promoted
    );
    assert_eq!(messages(&log, 1).len(), 1, "no next message");
}

/// The dialog drawn on an 80-column screen: its three buttons whole on
/// their one row (a label cut off at the dialog's edge cannot be read),
/// and every line of its body.
#[test]
fn the_dialogs_three_buttons_fit_an_80_column_screen() {
    let tmp = TmpDir::new("plan-dialog-fits");
    let (mut a, _log) = run_app("plan-dialog-fits", &tmp);
    a.focus = Focus::Files;
    a.select(Selection::Project);
    press(&mut a, KeyCode::Char(' '));
    assert!(matches!(a.mode, Mode::Dialog(_)), "{}", said(&a));
    for (w, h) in [(80u16, 24u16), (100, 30), (160, 50)] {
        let screen = crate::view::tests::text(&crate::view::tests::render(&mut a, w, h));
        assert!(
            screen.contains(
                "[ Cancel  Esc ] [ Run and accept green pieces  y ] [ Run, I accept  l ]"
            ),
            "{w}x{h}:\n{screen}"
        );
        assert!(screen.contains("l: each green piece waits for your Accept."));
        assert!(
            screen.contains("or Esc (after the step"),
            "{w}x{h}:\n{screen}"
        );
    }
}

/// Esc pressed before the run's Accept began (the piece just went green):
/// the Accept is never started, the run stops, and the green try waits
/// for the person's own Accept.
#[test]
fn esc_before_the_accept_begins_leaves_the_green_try_to_the_person() {
    let tmp = TmpDir::new("plan-accept-esc-before");
    let (mut a, log) = started_with("plan-accept-esc-before", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    // Decided green: its Accept is next.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert!(a.plan_run.as_ref().unwrap().esc);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "no Accept");
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-cache: you pressed Esc — Space on the tool row starts a new \
         run over what is left. No piece was accepted; none was left red. u-cache went green and \
         waits for your Accept."
    );
    let u = a.snapshot.unit("u-cache").unwrap();
    assert!(!u.attempt(TRY).unwrap().record.promoted);
    assert_eq!(crate::files::acceptable(u), Some(TRY));
    assert_eq!(messages(&log, 1).len(), 1, "no next message");
}

/// The run's Accept that cannot be started stops the run as an error; it
/// is never offered again with `t` (the person's Accept is on the try's
/// row).
#[test]
fn an_accept_that_cannot_start_stops_the_run() {
    let tmp = TmpDir::new("plan-accept-nostart");
    let (mut a, log) = started_with("plan-accept-nostart", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let Command::Spawn(p) = a.plan_run_step(quiet()) else {
        panic!("the Accept spawns: {}", said(&a))
    };
    a.on_spawn_failed(p, "no such file");
    assert!(a.plan_run.is_none());
    assert!(a.try_again.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-cache: an error: the Accept could not start: no such file — \
         read the log (L); then Space on the tool row starts a new run over what is left. No \
         piece was accepted; none was left red. u-cache went green and waits for your Accept."
    );
}
