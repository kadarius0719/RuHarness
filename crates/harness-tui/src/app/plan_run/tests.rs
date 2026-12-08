//! Run the plan (docs/RUN-THE-PLAN-DESIGN.md, task 1) against the fake chat:
//! a live `cat` records what the cockpit writes, the chat's asks and turn
//! ends are driven in as the chat module reports them, and each command is
//! played with its events, its exit and the read after it.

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

/// A run started over what is pending now.
fn started(tag: &str, tmp: &TmpDir) -> (App, PathBuf) {
    let (mut a, log) = run_app(tag, tmp);
    let pieces = a.plan_run_pieces();
    a.plan_run_start(pieces);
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
            assert_eq!(c.dialog.buttons.len(), 2);
        }
        other => panic!("no dialog: {other:?} ({})", said(&a)),
    }
    arm(&mut a);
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
            "Each piece that goes green is left for you to accept. A piece that does not go \
             green is left red, and the run goes on.",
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
