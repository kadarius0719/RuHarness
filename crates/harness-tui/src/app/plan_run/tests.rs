//! Run the plan (docs/RUN-THE-PLAN-DESIGN.md, tasks 1 and 2) against the
//! fake chat: a live `cat` records what the cockpit writes, the chat's asks
//! and turn ends are driven in as the chat module reports them, and each
//! command is played with its events, its exit and the read after it — the
//! run's own Accept and Re-check too, with the ledger each outcome leaves.

use super::*;
use crate::app::asks::tests::{
    no_denial, press, said, sent, stream_piece_with_old_test_program, test_program_blocked,
    transcript, wait_denial, write_test_program, MODEL,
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
    live(app_of(ZOPFLI, tag), tmp)
}

/// [`run_app`] over a copy without the person's features, as the person's
/// real project is.
fn run_app_without_features(tag: &str, tmp: &TmpDir) -> (App, PathBuf) {
    live(crate::app::tests::app_of_without_features(ZOPFLI, tag), tmp)
}

/// `a` with its chat live (a sink) and idle: its log.
fn live(mut a: App, tmp: &TmpDir) -> (App, PathBuf) {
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

/// [`started_with`] in a copy without the person's features.
fn started_without_features(tag: &str, tmp: &TmpDir, choice: RunChoice) -> (App, PathBuf) {
    let (mut a, log) = run_app_without_features(tag, tmp);
    assert!(matches!(
        a.snapshot.features,
        harness_core::features::FeatureSnapshot::None
    ));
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
    // Generous: each piece's message goes to a new chat process, which
    // under a full test run can take seconds to be scheduled.
    let deadline = Instant::now() + Duration::from_secs(30);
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

/// The chat's turn ends, saying no time or usage (the run's lines then
/// carry no figures).
fn turn_ends(a: &mut App) {
    turn_ends_after(a, None, None);
}

/// The chat's turn ends after `secs`, having used `usd`.
fn turn_ends_after(a: &mut App, secs: Option<f64>, usd: Option<f64>) {
    a.chat.turn = false;
    let gen = a.chat.gen;
    a.on_chat_event(
        ChatEvent::TurnEnded {
            gen,
            secs,
            spent: usd,
            error: None,
            stopped: false,
            account: false,
            usage_limit: None,
        },
        Instant::now(),
    );
}

/// The chat's turn ends in `error` (`account`: the person's account's).
fn turn_ends_in(a: &mut App, error: &str, account: bool) {
    a.chat.turn = false;
    let gen = a.chat.gen;
    a.on_chat_event(
        ChatEvent::TurnEnded {
            gen,
            secs: None,
            spent: None,
            error: Some(error.into()),
            stopped: false,
            account,
            usage_limit: None,
        },
        Instant::now(),
    );
}

/// The chat's turn ends at the usage limit, after `secs`: the limit
/// resets at `reset` (seconds since the epoch), or at a time not said.
fn turn_ends_at_limit(a: &mut App, reset: Option<i64>, secs: Option<f64>) {
    a.chat.turn = false;
    let gen = a.chat.gen;
    a.on_chat_event(
        ChatEvent::TurnEnded {
            gen,
            secs,
            spent: None,
            error: Some("your Claude subscription's usage limit is reached".into()),
            stopped: false,
            account: true,
            usage_limit: Some(reset),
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

/// Why the judge could say nothing of `unit`'s Rust: the memory checker stops
/// its test program with the C itself.
fn stopped_by_the_checker(_unit: &str) -> String {
    "seen before its Rust".into()
}

/// The same when it was a run of the C that did not end, as the judge says it.
fn c_did_not_end(unit: &str) -> String {
    let said = "timed out after 120s";
    match harness_core::did_not_end::not_judged(Some("t"), unit, said, &[]) {
        harness_core::Error::NotJudged { words, .. } => words,
        e => panic!("{e}"),
    }
}

/// A plan run stopped by three pieces in a row whose Rust is kept, each for
/// its reason in `whys`: what it said. On the way, each piece says so on its
/// row and what judges it, and the check-up of this computer is not run.
fn three_kept(tag: &str, whys: [fn(&str) -> String; 3]) -> String {
    let tmp = TmpDir::new(tag);
    let (mut a, log) = started(tag, &tmp);
    let units = ["u-cache", "u-hash", "u-lz77"];
    for (n, (unit, why)) in units.iter().zip(whys).enumerate() {
        a.plan_run_step(quiet());
        test_program_step(&mut a, &log, &format!("t{n}"), unit, "green");
        ask(&mut a, &format!("m{n}"), "harness_migrate", unit);
        assert_eq!(spawned(&mut a).act, Act::Migrate);
        rust_try(&mut a, unit, TRY, "in-progress");
        crate::view::tests::support::keep_answer(&a, unit, TRY, &why(unit));
        reaped(&mut a, 1);
        turn_ends(&mut a);
        a.plan_run_step(quiet());
        assert_eq!(a.plan_run_not_moved_reason(unit), Some(KEPT_REASON));
        let i = (a.snapshot.units.iter())
            .position(|u| u.unit.id == **unit)
            .unwrap();
        assert_eq!(a.files.units[i].state, UnitState::Kept);
        // What to do with it judges it, as the command that does.
        let next = a.advice(&Selection::Unit(unit.to_string())).unwrap();
        assert!(
            next.text.contains(&format!("`harness migrate {unit} "))
                && next.text.contains("asks a model only if the judge says no"),
            "{}",
            next.text
        );
    }
    assert!(a.plan_run.is_none());
    let said = last(&a);
    assert!(
        said.starts_with(
            "The plan run stopped at u-lz77: the judge could say nothing of the Rust of three \
             pieces in a row, u-cache, u-hash and u-lz77: "
        ),
        "{said}"
    );
    assert!(!said.contains(SETUP_DOUBT), "{said}");
    assert_eq!(a.checkup_step(), Command::None);
    // The next run goes on past them, whatever becomes of them.
    assert!(said.contains("it goes on with the later pieces"), "{said}");
    let next = a.plan_run_pieces();
    assert!(!next.is_empty() && units.iter().all(|u| !next.contains(&u.to_string())));
    said
}

/// Three pieces in a row whose test programs the memory checker stops: the
/// run says so, and never that the set-up or the machine is wrong.
#[test]
fn three_kept_in_a_row_stop_the_run_and_blame_no_set_up() {
    let said = three_kept("plan-kept", [stopped_by_the_checker; 3]);
    assert!(
        said.contains("the memory checker stops their test programs before that Rust")
            && said.contains("nothing is wrong with your set-up"),
        "{said}"
    );
    assert!(
        !said.contains("machine") && !said.contains("timeout_secs"),
        "{said}"
    );
}

/// Three pieces in a row whose C did not end: the run names the machine and
/// the setting for the time, never the memory checker, and does not say that
/// the set-up is right.
#[test]
fn three_kept_in_a_row_whose_c_did_not_end_name_the_machine() {
    let said = three_kept("plan-kept-slow", [c_did_not_end; 3]);
    assert!(
        said.contains(
            "runs with the C itself did not end in time or could not be started while the Rust of \
             u-cache, u-hash and u-lz77 was judged"
        ) && said.contains("this machine is too busy or too slow")
            && said.contains("`timeout_secs` under `[oracle]` in harness.toml")
            && said.contains("when the machine has little else to do")
            && said.contains("no verdict"),
        "{said}"
    );
    assert!(
        !said.contains("memory checker") && !said.contains("nothing is wrong"),
        "{said}"
    );
}

/// The same when it was a run of the Rust that did not end, for the first time.
fn rust_did_not_end(unit: &str) -> String {
    harness_core::rust_varied::while_judging(unit, "timed out after 120s")
}

/// Three pieces in a row of which a run of the Rust did not end, where the C
/// did: the machine and the setting for the time, never the memory checker,
/// and never the C.
#[test]
fn three_kept_in_a_row_whose_rust_did_not_end_name_the_machine() {
    let said = three_kept("plan-kept-rust", [rust_did_not_end; 3]);
    assert!(
        said.contains(
            "runs with the Rust of u-cache, u-hash and u-lz77 did not end in time or could not be \
             started, for the first time, where the C ended, so this machine is too busy"
        ) && said.contains("`timeout_secs` under `[oracle]` in harness.toml")
            && said.contains("no verdict"),
        "{said}"
    );
    for not in ["memory checker", "the C itself", "nothing is wrong"] {
        assert!(!said.contains(not), "{not}: {said}");
    }
}

/// Some of each: each piece is named with its own reason.
#[test]
fn three_kept_in_a_row_for_two_reasons_say_which_is_which() {
    let said = three_kept(
        "plan-kept-both",
        [c_did_not_end, stopped_by_the_checker, c_did_not_end],
    );
    assert!(
        said.contains("while the Rust of u-cache and u-lz77 was judged")
            && said.contains("the memory checker stops the test programs of u-hash before"),
        "{said}"
    );
    assert!(!said.contains("nothing is wrong"), "{said}");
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

/// A piece handed a stream whose test program was checked before test
/// programs could make streams: the run takes it, makes its test program
/// again first (replacing the old one), and never goes straight to its
/// Rust.
#[test]
fn a_stream_pieces_old_test_program_is_made_again_before_its_rust() {
    let tmp = TmpDir::new("plan-stream-old");
    let (mut a, log) = run_app("plan-stream-old", &tmp);
    stream_piece_with_old_test_program(&mut a, "u-cache");
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces.first().map(String::as_str), Some("u-cache"));
    a.plan_run_start(pieces, RunChoice::LeaveAccepting);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.plan_run.as_ref().and_then(|r| r.piece()), Some("u-cache"));
    assert_eq!(a.plan_run_step_words("u-cache"), "its test program");
    assert!(
        status(&a).contains("u-cache, its test program"),
        "{}",
        status(&a)
    );
    assert_eq!(messages(&log, 1).len(), 1);
    // Its Rust asked first: not the run's step, so the run declines it.
    ask(&mut a, "r1", "harness_migrate", "u-cache");
    assert!(!wait_denial(&log, "r1").is_empty());
    assert!(a.asks.shown().is_none(), "{}", said(&a));
    // Its test program: confirmed by the run, made again over the old one.
    ask(&mut a, "r2", "harness_gen_driver", "u-cache");
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::GenDriver);
    let argv = crate::app::tests::strs(&p.argv);
    assert!(argv.iter().any(|x| x == "--promote"), "{argv:?}");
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
    assert_eq!(next.text, "Run the plan — 10 pieces, one after another");
    assert_eq!(next.action, Some(Action::RunPlan));
    assert_eq!(press(&mut a, KeyCode::Char(' ')), Command::None);
    match &a.mode {
        Mode::Dialog(c) => {
            assert_eq!(c.title, "Run the plan?");
            assert!(matches!(&c.purpose, Purpose::RunPlan(p) if p.len() == 10));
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
        "Running the plan: piece 1 of 10 — u-cache, its test program · 0 green · 0 not moved · \
         Esc stops after this step"
    );
    assert!(a
        .runlog
        .events
        .iter()
        .any(|e| e.words == "the plan run asked the chat to migrate u-cache (piece 1 of 10)"));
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
        screen.contains("Running the plan: piece 1 of 10 — u-cache, its test program"),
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
        "Running the plan: piece 1 of 10 — u-cache, its Rust · 0 green · 0 not moved · Esc stops \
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
        "Running the plan: piece 2 of 10 — u-hash, its test program · 1 green · 0 not moved"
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
        "Running the plan: piece 3 of 10 — u-lz77, its test program · 2 green · 0 not moved"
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

/// A piece not moved, the next goes on, each with its reason kept and
/// logged; two in a row do not stop the run, three do, all three named;
/// Space after it starts a new run over what is left.
/// The person's screen of 2026-12-13: the last run's reason for a piece
/// said "its try is unfinished (open the piece to answer it or drop the
/// try)" after that try had been dropped. The card leaves that part out once
/// the piece has no unfinished try (the stored words of an older report
/// too), keeps the chat's own words, and says it in full while one waits.
#[test]
fn a_dropped_trys_reason_no_longer_says_unfinished() {
    let tmp = TmpDir::new("run-reason-dropped");
    let (mut a, _log) = run_app("run-reason-dropped", &tmp);
    assert!(UNANSWERED_REASON.ends_with(UNFINISHED_TRY_PARTS[0]));
    for part in UNFINISHED_TRY_PARTS {
        a.last_not_moved = vec![(
            "u-cache".into(),
            format!("the chat ended its reply before answering{part} — it said: “too long”"),
        )];
        assert_eq!(
            a.plan_run_not_moved_line("u-cache").as_deref(),
            Some(
                "The last plan run did not move it: the chat ended its reply before answering \
                 — it said: “too long”"
            )
        );
    }
    // While the try still waits, the reason is said in full.
    rust_try(&mut a, "u-cache", TRY, "in-progress");
    assert!(a.reload(true));
    assert!(!a.snapshot.unit("u-cache").unwrap().waiting.is_empty());
    assert!(a
        .plan_run_not_moved_line("u-cache")
        .unwrap()
        .contains("its try is unfinished (open the piece to answer it or drop the try)"));
    // Another reason is never touched.
    a.last_not_moved = vec![("u-hash".into(), NOTHING_ASKED_REASON.into())];
    assert_eq!(
        a.plan_run_not_moved_line("u-hash"),
        Some(format!(
            "The last plan run did not move it: {NOTHING_ASKED_REASON}"
        ))
    );
}

#[test]
fn a_piece_not_moved_goes_on_and_three_in_a_row_stop() {
    let tmp = TmpDir::new("plan-red");
    let (mut a, log) = started("plan-red", &tmp);
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "red");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert_eq!(
        a.plan_run.as_ref().unwrap().not_moved,
        [(
            "u-cache".to_string(),
            "its Rust did not pass the checks".to_string()
        )]
    );
    assert!(logged(
        &a,
        "the plan run: u-cache was not moved — its Rust did not pass the checks"
    ));
    assert!(status(&a).contains("piece 2 of 10 — u-hash, its test program · 0 green · 1 not moved"));
    // Piece 2: its test program never goes green — the second in a row, and
    // the run goes on.
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r3", "u-hash", "red");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_some(), "two in a row go on: {}", last(&a));
    assert!(logged(
        &a,
        "the plan run: u-hash was not moved — its test program did not pass the checks"
    ));
    assert!(status(&a).contains("piece 3 of 10 — u-lz77, its test program · 0 green · 2 not moved"));
    // Piece 3: the chat asks for nothing — the third in a row: the run
    // stops, the three named.
    a.plan_run_step(quiet());
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-lz77: three pieces in a row could not be moved, u-cache, \
         u-hash and u-lz77 — something may be wrong with the setup — open them and read why; \
         then Space on the tool row starts a new run over what is left. No piece went green; 3 \
         were not moved (u-cache, u-hash, u-lz77) — each card says why."
    );
    assert_eq!(a.selection, Selection::Unit("u-lz77".into()));
    // Each one's reason stays for its card after the run.
    assert_eq!(
        a.plan_run_not_moved_reason("u-lz77"),
        Some("the chat ended its reply without asking for its test program or its Rust")
    );
    assert_eq!(
        a.plan_run_not_moved_reason("u-hash"),
        Some("its test program did not pass the checks")
    );
    assert_eq!(a.plan_run_not_moved_reason("u-deflate"), None);
    // A new run covers what is still pending (u-cache red is pending), and
    // the last run's reasons go.
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces.len(), 10);
    a.plan_run_start(pieces, RunChoice::LeaveAccepting);
    assert!(a.plan_run.is_some(), "{}", said(&a));
    assert_eq!(a.plan_run_not_moved_reason("u-hash"), None);
    assert!(a.last_not_moved.is_empty());
}

/// A piece that goes green resets the count: two not moved, one green,
/// two more not moved — the run still goes on.
#[test]
fn a_green_piece_resets_the_count() {
    let tmp = TmpDir::new("plan-reset");
    let (mut a, log) = started("plan-reset", &tmp);
    let nothing_asked = |a: &mut App| {
        assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
        turn_ends(a);
        assert_eq!(a.plan_run_step(quiet()), Command::None, "decided");
    };
    nothing_asked(&mut a);
    nothing_asked(&mut a);
    assert_eq!(a.plan_run.as_ref().unwrap().at, 2);
    green_piece(&mut a, &log, ("r1", "r2"), "u-lz77");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().green, ["u-lz77"]);
    nothing_asked(&mut a);
    nothing_asked(&mut a);
    let run = a.plan_run.as_ref().expect("still running");
    assert_eq!(run.at, 5);
    assert_eq!(run.not_moved.len(), 4);
    assert!(
        status(&a).contains("· 1 green · 4 not moved ·"),
        "{}",
        status(&a)
    );
    // The third in a row since the green one stops it.
    nothing_asked(&mut a);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).ends_with(
            "1 piece went green and waits for your Accept; 5 were not moved (u-cache, u-hash, \
             u-util and 2 more) — each card says why."
        ),
        "{}",
        last(&a)
    );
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
            "older-generation",
            |a| {
                let gen = a.chat.gen - 1;
                ask_in(
                    a,
                    gen,
                    "x1",
                    "harness_gen_driver",
                    json!({"unit": "u-cache"}),
                );
            },
            "the chat asked for something the run did not expect",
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
            "usage-limit",
            |a| {
                turn_ends_at_limit(a, None, None);
                a.plan_run_step(quiet());
            },
            "your Claude subscription's usage limit is reached; Space on the tool row starts a \
             new run when it resets.",
        ),
        (
            "not-signed-in",
            |a| {
                turn_ends_in(a, "claude is not signed in", true);
                a.plan_run_step(quiet());
            },
            "an error: the chat's reply ended in an error: claude is not signed in",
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
        assert!(line.ends_with("No piece went green."), "{name}: {line}");
        assert!(a.last_stopped, "{name}");
        assert_eq!(a.selection, Selection::Unit("u-cache".into()), "{name}");
        assert!(a
            .runlog
            .events
            .iter()
            .any(|e| e.words == line && e.piece.as_deref() == Some("u-cache")));
        // Nothing the run did not expect was confirmed: an ask stays on the
        // request line, unanswered.
        if name == "older-generation" {
            assert!(a.asks.shown().is_some(), "{name}");
            assert!(no_denial(&tmp.0.join("sent.jsonl"), "x1"), "{name}");
        }
    }
}

/// A stale plan stops the run before its message; a try left in progress
/// at the turn's end is not moved, its reason the way to finish it, and the
/// run goes on.
#[test]
fn a_stale_plan_stops_and_a_try_in_progress_goes_on() {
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
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.at, 1);
    assert_eq!(
        run.not_moved,
        [(
            "u-cache".to_string(),
            "the chat ended its reply before answering — its try is unfinished (its card \
             offers to drop it and ask again)"
                .to_string()
        )]
    );
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(messages(&log, 2)[1].starts_with("Migrate u-hash."));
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

/// Esc pressed again: the chat's Stop is named only while there is a reply to
/// stop.
#[test]
fn a_second_esc_names_stop_only_while_a_reply_is_on() {
    let tmp = TmpDir::new("plan-esc-twice");
    let (mut a, _log) = started("plan-esc-twice", &tmp);
    a.plan_run_step(quiet());
    ask(&mut a, "r1", "harness_gen_driver", "u-cache");
    spawned(&mut a);
    a.focus = Focus::Chat;
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Esc);
    assert_eq!(
        said(&a),
        "the plan run stops after this step — [Stop] in the chat (or Ctrl-C there) stops the \
         chat now"
    );
    // It stays while that is so.
    a.expire_notice(Instant::now());
    let named = a.notice.clone().unwrap();
    assert!(named.text.contains("Ctrl-C there"));
    // The reply has ended by itself.
    a.chat.turn = false;
    a.expire_notice(Instant::now());
    assert_eq!(said(&a), "the plan run stops after this step");
    a.chat.turn = true;
    a.notice = Some(named.clone());
    // The reply is being stopped already, as the run stops a silent one; then
    // it has ended. The command goes on. The line on the screen follows, and the
    // log gets no second one.
    a.log_pass();
    let logged = |a: &App| {
        let is = |e: &&runlog::Event| e.words.contains("run stops after this step");
        a.runlog.events.iter().filter(is).count()
    };
    let before = logged(&a);
    assert!(a.chat.stop() && a.chat.stopping());
    a.expire_notice(Instant::now());
    assert_eq!(said(&a), "the plan run stops after this step");
    a.log_pass();
    assert_eq!(logged(&a), before);
    press(&mut a, KeyCode::Esc);
    assert_eq!(said(&a), "the plan run stops after this step");
    a.notice = Some(named);
    turn_ends(&mut a);
    a.expire_notice(Instant::now());
    assert_eq!(said(&a), "the plan run stops after this step");
    press(&mut a, KeyCode::Esc);
    assert_eq!(said(&a), "the plan run stops after this step");
    assert!(a.plan_run.is_some());
}

/// What a greyed item and a notice say of the run follows it: at work, paused
/// at the usage limit, at work again, stopping, over.
#[test]
fn what_is_said_of_a_run_follows_it() {
    let tmp = TmpDir::new("plan-says-now");
    let (mut a, _log) = started("plan-says-now", &tmp);
    at_wall(&mut a, None);
    a.plan_run_step(quiet());
    a.focus = Focus::Files;
    a.select(Selection::Project);
    let _ = a.open_menu();
    let greyed = |a: &mut App| {
        a.expire_notice(Instant::now());
        let Mode::Menu(m) = &a.mode else {
            panic!("the menu stays open: {:?}", a.mode)
        };
        let scan = (m.items.iter()).find(|i| i.action == Action::Act(Act::Scan));
        scan.unwrap().greyed.clone()
    };
    assert_eq!(greyed(&mut a).as_deref(), Some(PLAN_RUNNING));
    turn_ends_at_limit(&mut a, Some(WALL + 2 * 3600), None);
    let t0 = quiet();
    a.plan_run_step(t0);
    let paused = "the plan run is paused at your usage limit — Esc ends it";
    assert_eq!(greyed(&mut a).as_deref(), Some(paused));
    // Space's notice of the pause goes with the pause.
    let menu = std::mem::replace(&mut a.mode, Mode::Normal);
    press(&mut a, KeyCode::Char(' '));
    assert_eq!(said(&a), paused);
    a.mode = menu;
    a.plan_run_step(t0 + Duration::from_secs(2 * 3600) + AFTER_RESET);
    assert_eq!(greyed(&mut a).as_deref(), Some(PLAN_RUNNING));
    assert_ne!(said(&a), paused);
    // Stopping; then over. That selects the run's piece, whose menu has no
    // Scan: the item says so.
    a.plan_run.as_mut().unwrap().esc = true;
    let stopping = "the plan run is stopping after this step";
    assert_eq!(greyed(&mut a).as_deref(), Some(stopping));
    a.plan_run_stop(Stop::Esc);
    let over = "the run is over — open the menu again";
    assert_eq!(greyed(&mut a).as_deref(), Some(over));
    // The same of a re-check.
    let pieces = vec![("u-cache".into(), "d".into())];
    a.recheck_run = Some(super::recheck_run::RecheckRun::new(pieces, Instant::now()));
    a.select(Selection::Project);
    let _ = a.open_menu();
    let on = crate::app::recheck_run::RECHECK_RUNNING;
    assert_eq!(greyed(&mut a).as_deref(), Some(on));
    a.recheck_run.as_mut().unwrap().esc = true;
    let stopping = "the re-check is stopping after the piece in hand";
    assert_eq!(greyed(&mut a).as_deref(), Some(stopping));
    a.recheck_run = None;
    assert_eq!(greyed(&mut a), None);
}

/// `Open piece …` says that Backspace comes back: it does, from the list and
/// from the View, with a run on and with none.
#[test]
fn backspace_comes_back_from_an_opened_piece() {
    let tmp = TmpDir::new("plan-open-piece");
    let (mut a, _log) = started("plan-open-piece", &tmp);
    let open = crate::menu::item("Open piece u-hash", Action::OpenUnit("u-hash".into()), None);
    assert_eq!(
        open.about,
        "Goes to that piece's row; Backspace comes back here."
    );
    for run in [true, false] {
        if !run {
            a.plan_run = None;
        }
        for focus in [Focus::Files, Focus::View] {
            a.focus = focus;
            a.select(Selection::Project);
            a.choose(&open);
            assert_eq!(a.selection, Selection::Unit("u-hash".into()));
            press(&mut a, KeyCode::Backspace);
            assert_eq!(a.selection, Selection::Project, "{run} {focus:?}");
        }
    }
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
            "For each of the 10 pieces with no Rust yet, in the plan's order: its test program, \
             its Rust, and the judge on both, with up to 2 repairs of the test program and 5 \
             of the Rust.",
            "The chat's model writes them, with its own sign-in; its sign-in is checked when the \
             chat starts. No time or cost can be told in advance; the chat shows each reply's \
             time and usage.",
            "y: each green piece is accepted at once, through Accept's own checks (not moved if \
             they fail). At the end, the pieces not yet checked on the program as it then \
             stands are re-checked.",
            &format!(
                "With y, once the last piece is accepted the program is also checked on real \
                 inputs and written to {} as zopfli_bin (a folder of its own, outside this \
                 project), unless a check speaks against it: the run then stops before the write \
                 and says which.",
                a.shown_path(&beside(&a.config.target), 40)
            ),
            "l: each green piece waits for your Accept.",
            "Each piece is given at most an hour; one that cannot be moved is left as it is, \
             with the reason, and the run goes on.",
            "It stops for three pieces in a row not moved, for Esc (after the step in hand), \
             and at a usage limit, unless that is said to reset within 5 h 30 min: then it \
             waits and goes on.",
        ]
    );
    a.migrate_turns = 4;
    a.driver_repairs = 3;
    assert!(a.plan_run_body(&["u-cache".into()])[0].starts_with(
        "For the one piece with no Rust yet, u-cache: its test program, its Rust, and the \
         judge on both, with up to 3 repairs each."
    ));
    // The program's start has no test program; one repair is one.
    let start = (a.snapshot.units.iter())
        .find(|u| u.program_start().is_some())
        .unwrap()
        .unit
        .id
        .clone();
    for (driver, turns, both, rust) in [
        (1, 2, "up to 1 repair each", "up to 1 repair"),
        (0, 1, "no repairs", "no repairs"),
        (
            1,
            1,
            "up to 1 repair of the test program and none of the Rust",
            "no repairs",
        ),
    ] {
        (a.driver_repairs, a.migrate_turns) = (driver, turns);
        let said = a.plan_run_body(&["u-cache".into()])[0].clone();
        assert!(
            said.ends_with(&format!("the judge on both, with {both}.")),
            "{said}"
        );
        let said = a.plan_run_body(std::slice::from_ref(&start))[0].clone();
        assert!(
            said.ends_with(&format!("the judge on it, with {rust}.")),
            "{said}"
        );
    }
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
            == "Run the plan — it needs the chat, and the chat is off: Claude Code is not \
                signed in — see how to fix it",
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

/// u001-katajainen, whose Rust is accepted, with no features: its green
/// check out of date only because a piece it is checked with changed (a
/// re-check due) — behind all the same.
fn u001_due(a: &mut App) {
    let u = a
        .snapshot
        .units
        .iter_mut()
        .find(|u| u.unit.id == "u001-katajainen")
        .unwrap();
    assert!(u.report.features.is_none(), "no features");
    u.report.verdict.state = harness_core::status::VerdictState::Present;
    u.report.verdict.green = Some(true);
    u.report.verdict.stale = vec!["dependencies".into()];
    assert_eq!(a.behind_pieces(), ["u001-katajainen"]);
}

/// In a project without features: a run that accepts re-checks, at its
/// end, the pieces whose check went out of date.
#[test]
fn without_features_the_end_re_checks_the_pieces_due() {
    let tmp = TmpDir::new("plan-due-nofeat");
    let (mut a, log) = started_without_features("plan-due-nofeat", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", true);
    u001_due(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "{}", last(&a));
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::RecheckBehind);
    assert_eq!(
        crate::app::tests::strs(&p.argv)[2..4],
        ["verify".to_string(), "--behind".to_string()]
    );
    recheck_ends(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece is in Rust and accepted. The last \
         re-check is green: u001-katajainen is checked on the program as it now stands."
    );
}

/// A run that chose Accept but accepted nothing still re-checks the
/// pieces due from before it; a run with the other choice re-checks
/// nothing.
#[test]
fn a_run_that_accepted_nothing_still_re_checks_the_pieces_due() {
    let tmp = TmpDir::new("plan-due-none");
    let (mut a, log) = started_without_features("plan-due-none", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", false);
    u001_due(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "{}", last(&a));
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::RecheckBehind);
    recheck_ends(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).starts_with("The plan run is done: no piece was accepted; 1 was not moved"),
        "{}",
        last(&a)
    );
    assert!(
        last(&a).ends_with(
            "The last re-check is green: u001-katajainen is checked on the program as it now \
             stands."
        ),
        "{}",
        last(&a)
    );
    // The other choice: the green piece left for the person, no Re-check.
    let tmp = TmpDir::new("plan-due-leave");
    let (mut a, log) = started_without_features("plan-due-leave", &tmp, RunChoice::LeaveAccepting);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    u001_due(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece went green and waits for your Accept."
    );
    assert_eq!(a.behind_pieces(), ["u001-katajainen"], "still due");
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
        "the plan run started, accepting each green piece: 10 pieces — u-cache, u-hash"
    )));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 10 — u-cache, its test program · 0 accepted · 0 not moved · \
         Esc stops after this step"
    );
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 10 — u-cache, its Rust · 0 accepted · 0 not moved · Esc \
         stops after this step"
    );
    rust_step(&mut a, &log, "r2", "u-cache", "green");
    turn_ends(&mut a);
    // Green: the run's Accept comes next, as part of the piece's step.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 10 — u-cache, accepting it · 0 accepted · 0 not moved · Esc \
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
        "Running the plan: piece 2 of 10 — u-hash, its test program · 1 accepted · 0 not moved · \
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
        "Running the plan: piece 3 of 10 — u-lz77, its test program · 2 accepted · 0 not moved · \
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
        "The plan run is done: 1 piece went green and waits for your Accept."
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

/// An Accept rolled back (the judge's check in place was red): the piece
/// is not moved, its try kept, and the run goes on; a second in a row too;
/// the third stops it.
#[test]
fn a_rolled_back_accept_is_not_moved_and_three_in_a_row_stop() {
    let tmp = TmpDir::new("plan-rollback");
    let (mut a, log) = started_with("plan-rollback", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", false);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().not_moved.len(), 1);
    assert!(a.plan_run.as_ref().unwrap().not_moved[0]
        .1
        .starts_with("its Accept did not hold — its try is kept ("));
    assert_eq!(
        status(&a),
        "Running the plan: piece 2 of 10 — u-hash, its test program · 0 accepted · 1 not moved · \
         Esc stops after this step"
    );
    assert!(a.runlog.events.iter().any(|e| e.words.starts_with(
        "the plan run: u-cache was not moved — its Accept did not hold — its try is kept ("
    )));
    // The try is kept, still green, for the person.
    let u = a.snapshot.unit("u-cache").unwrap();
    assert_eq!(files::acceptable(u), Some(TRY));
    // Piece 2: its Accept rolled back too — the run goes on.
    green_piece(&mut a, &log, ("r3", "r4"), "u-hash");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-hash", false);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "{}", last(&a));
    // Piece 3: rolled back — the third in a row: the run stops, all named.
    green_piece(&mut a, &log, ("r5", "r6"), "u-lz77");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-lz77", false);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-lz77: three pieces in a row could not be moved, u-cache, \
         u-hash and u-lz77 — something may be wrong with the setup — open them and read why; \
         then Space on the tool row starts a new run over what is left. No piece was accepted; 3 \
         were not moved (u-cache, u-hash, u-lz77) — each card says why."
    );
    assert_eq!(a.selection, Selection::Unit("u-lz77".into()));
}

/// An Accept a gate refuses before it starts: the piece is not moved, the
/// reason and the way out kept; the green try waits for the person, and
/// the run goes on.
#[test]
fn an_accept_refused_by_a_gate_is_not_moved_and_the_run_goes_on() {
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
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.at, 1);
    assert!(run.green.is_empty());
    assert_eq!(
        run.not_moved,
        [(
            "u-cache".to_string(),
            "the run could not accept it: busy: re-checking u-lib — wait for it to finish — its \
             green try waits for your Accept"
                .to_string()
        )]
    );
    assert!(logged(
        &a,
        "the plan run: u-cache was not moved — the run could not accept it: busy: re-checking \
         u-lib — wait for it to finish — its green try waits for your Accept"
    ));
    let u = a.snapshot.unit("u-cache").unwrap();
    assert_eq!(files::acceptable(u), Some(TRY));
}

/// The run never accepts a try that existed before its message, even once
/// it is green: the piece is not moved, and no Accept is spawned.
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
    assert_eq!(
        a.plan_run.as_ref().unwrap().not_moved,
        [(
            "u-cache".to_string(),
            "the chat ended its reply without asking for its test program or its Rust".to_string()
        )]
    );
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
        == "y: each green piece is accepted at once, through Accept's own checks (not moved if \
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
        "Running the plan: piece 1 of 1 — the last re-check · 1 accepted · 0 not moved · Esc \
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
        "The plan run is done: 1 piece is in Rust and accepted. The last \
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
        "The plan run is done: 1 piece is in Rust and accepted. The last \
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
        "The plan run is done: 1 piece is in Rust and accepted. The last \
         re-check did not finish: failed (exit 2) — read the log (L), then choose Re-check the 1 \
         piece not yet checked in the tool row's menu."
    );
}

/// No Re-check when none is needed; one after a run that chose Accept but
/// accepted nothing, when pieces are behind; and when it cannot start, the end line says it is still to do and how.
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
        "The plan run is done: 1 piece is in Rust and accepted."
    );
    // Nothing accepted (rolled back), pieces behind from before: the run
    // chose Accept, so its end re-checks them all the same.
    let tmp = TmpDir::new("plan-recheck-red-only");
    let (mut a, log) = started_with("plan-recheck-red-only", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", false);
    u001_behind(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "{}", last(&a));
    assert_eq!(spawned(&mut a).act, Act::RecheckBehind);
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
        "The plan run is done: 1 piece is in Rust and accepted. The re-check \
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
        "Running the plan: piece 1 of 10 — u-cache, accepting it · 0 accepted · 0 not moved · \
         stopping after this step"
    );
    promoted(&a, "u-cache", TRY);
    reaped(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-cache: you pressed Esc — Space on the tool row starts a new \
         run over what is left. 1 piece was accepted."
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
        // Every body sentence whole, read across its wrapped rows; the
        // one that went (15 minutes of silence is no longer a stop) gone.
        let words = boxed(&screen, "Run the plan?");
        for line in a.plan_run_body(&a.plan_run_pieces()) {
            assert!(words.contains(&line), "{w}x{h}: {line}\n{screen}");
        }
        assert!(
            words.contains(
                "It stops for three pieces in a row not moved, for Esc (after the step in \
                 hand), and at a usage limit, unless that is said to reset within 5 h 30 min: \
                 then it waits and goes on."
            ),
            "{w}x{h}:\n{screen}"
        );
        assert!(
            words.contains("Each piece is given at most an hour;"),
            "{w}x{h}:\n{screen}"
        );
        assert!(!words.contains("15 minutes"), "{w}x{h}:\n{screen}");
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
         run over what is left. No piece was accepted. u-cache went green and waits for your \
         Accept."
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
         piece was accepted. u-cache went green and waits for your Accept."
    );
}

// Going on: one piece's trouble never ends the run (2026-12-09).

/// The words inside the box whose top border starts with `┌ {title}`, its
/// rows joined with one space: a sentence wrapped over rows reads whole.
fn boxed(screen: &str, title: &str) -> String {
    let rows: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
    let top = format!("┌ {title}");
    let (y, x0) = rows
        .iter()
        .enumerate()
        .find_map(|(y, r)| {
            let line: String = r.iter().collect();
            let at = line.find(&top)?;
            Some((y, line[..at].chars().count()))
        })
        .unwrap_or_else(|| panic!("no box {title:?}:\n{screen}"));
    let x1 = (x0 + 1..rows[y].len())
        .find(|&x| rows[y][x] == '┐')
        .expect("its right corner");
    let mut out = Vec::new();
    for r in &rows[y + 1..] {
        if r.get(x0) == Some(&'└') {
            break;
        }
        let inner: String = r
            .iter()
            .skip(x0 + 1)
            .take(x1 - x0 - 1)
            .collect::<String>()
            .trim()
            .to_string();
        if !inner.is_empty() {
            out.push(inner);
        }
    }
    out.join(" ")
}

/// The View pane's rows, the way the card tests read them, joined with
/// one space.
fn view_words(screen: &str) -> String {
    screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim().to_string())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn screen_of(a: &mut App, w: u16, h: u16) -> String {
    crate::view::tests::text(&crate::view::tests::render(a, w, h))
}

/// The step up to a failed command of the piece's test program: the ask,
/// confirmed by the run, the command ending with `code` (an error event
/// with `message` first, when given); its outcome told.
fn failed_test_program(a: &mut App, log: &Path, message: Option<&str>, code: i32) {
    ask(a, "r1", "harness_gen_driver", "u-cache");
    let p = spawned(a);
    assert_eq!(p.act, Act::GenDriver);
    if let Some(m) = message {
        event(
            a,
            &format!(r#"{{"k":"error","kind":"build","message":"{m}"}}"#),
        );
    }
    reaped(a, code);
    assert!(told(log, "r1", "failed"));
}

/// Each piece's trouble: the piece is not moved, its reason in plain words
/// (never a bare exit code), logged, and the run goes on to the next piece.
#[test]
fn each_pieces_trouble_is_not_moved_and_the_run_goes_on() {
    type Cause = fn(&mut App, &Path);
    let cases: Vec<(&str, Cause, &str)> = vec![
        (
            "no-test-possible",
            |a, log| {
                ask(a, "r1", "harness_gen_driver", "u-cache");
                spawned(a);
                test_program_blocked(a, "u-cache", None);
                reaped(a, 10);
                assert!(told(log, "r1", "failed"));
            },
            "the model answered that no test program can check it",
        ),
        (
            "failed-with-message",
            |a, log| failed_test_program(a, log, Some("the driver did not build"), 2),
            "its test program could not be made: the driver did not build",
        ),
        (
            "failed-bare",
            |a, log| failed_test_program(a, log, None, 10),
            "its test program was not made (the command ended with exit 10)",
        ),
        (
            "refused-ask",
            |a, _| ask(a, "x1", "harness_frobnicate", "u-cache"),
            "a request for it was refused: not available in the cockpit",
        ),
        (
            "refused-at-the-gate",
            |a, log| {
                // The plan is damaged since the last read, which was good:
                // the gate reads it itself. (With a read that failed the run
                // waits: `waits`.)
                ask(a, "x1", "harness_gen_driver", "u-cache");
                let mistake = crate::view::tests::unread::Mistake::in_plan(a);
                assert_eq!(a.plan_run_step(quiet()), Command::None, "nothing spawned");
                assert!(wait_denial(log, "x1").contains("parse error in "));
                mistake.mend();
            },
            "a request for it was refused: the project cannot be read safely: parse error in \
             migration/plan.toml: line ",
        ),
        (
            "withdrawn",
            |a, _| {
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
            "reply-error",
            |a, _| turn_ends_in(a, "the turn failed: API Error: overloaded", false),
            "the chat's reply ended in an error: the turn failed: API Error: overloaded",
        ),
        (
            "another-piece",
            |a, log| {
                ask(a, "x1", "harness_gen_driver", "u-hash");
                assert_eq!(wait_denial(log, "x1"), DECLINED_BY_RUN);
            },
            "the chat asked for something the run does not do (Make u-hash's test program — a \
             model call, answered here in chat)",
        ),
        (
            "another-tool",
            |a, log| {
                // With its test program and a red try, the run expects its
                // Rust: a Retry is another tool.
                write_test_program(a, "u-cache");
                rust_try(a, "u-cache", TRY, "red");
                assert!(a.reload(true));
                let gen = a.chat.gen;
                ask_in(
                    a,
                    gen,
                    "x1",
                    "harness_retry",
                    json!({"unit": "u-cache", "attempt": TRY}),
                );
                assert_eq!(wait_denial(log, "x1"), DECLINED_BY_RUN);
            },
            "the chat asked for something the run does not do (Retry",
        ),
    ];
    for (name, cause, reason) in cases {
        let tag = format!("plan-trouble-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        assert_eq!(
            a.plan_run_step(quiet()),
            Command::None,
            "{name}: the message"
        );
        cause(&mut a, &log);
        assert!(a.plan_run.is_some(), "{name}: stopped: {}", last(&a));
        assert!(
            a.asks.requests.is_empty(),
            "{name}: nothing on the request line"
        );
        turn_ends(&mut a);
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}: decided");
        let run = a
            .plan_run
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: {}", last(&a)));
        assert_eq!(run.at, 1, "{name}: on to the next piece");
        assert_eq!(run.not_moved.len(), 1, "{name}");
        let (id, why) = run.not_moved[0].clone();
        assert_eq!(id, "u-cache", "{name}");
        assert!(why.starts_with(reason), "{name}: {why}");
        assert!(
            logged(&a, &format!("the plan run: u-cache was not moved — {why}")),
            "{name}"
        );
        assert!(
            status(&a).contains("piece 2 of 10 — u-hash, its test program · 0 green · 1 not moved"),
            "{name}: {}",
            status(&a)
        );
        // The next piece's message goes out.
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}");
        assert!(
            messages(&log, 2)
                .get(1)
                .is_some_and(|m| m.starts_with("Migrate u-hash.")),
            "{name}"
        );
    }
}

/// The run declines an ask it does not do — the chat told what the run
/// does, nothing on the request line — and the piece can still go green;
/// with Esc pressed the ask is the person's, and the run stops.
#[test]
fn the_run_declines_an_ask_it_does_not_do_and_the_piece_can_still_go_green() {
    let tmp = TmpDir::new("plan-decline");
    let (mut a, log) = started("plan-decline", &tmp);
    a.plan_run_step(quiet());
    ask(&mut a, "x1", "harness_gen_driver", "u-hash");
    assert_eq!(wait_denial(&log, "x1"), DECLINED_BY_RUN);
    assert_eq!(
        DECLINED_BY_RUN,
        "declined by the cockpit's plan run, which only makes a piece's test program and its Rust"
    );
    assert!(a.asks.shown().is_none());
    assert!(transcript(&mut a).contains("✗ declined"));
    assert!(a.runlog.events.iter().any(|e| e
        .words
        .starts_with("the plan run declined: Make u-hash's test program")
        && e.words
            .ends_with("it only makes a piece's test program and its Rust")));
    // The piece goes on, and goes green.
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "green");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    let run = a.plan_run.as_ref().expect("the run");
    assert_eq!(run.green, ["u-cache"]);
    assert!(run.not_moved.is_empty());
    // Esc pressed, then an ask the run does not do: the person's, and the
    // run stops at Esc's word.
    a.plan_run_step(quiet());
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    ask(&mut a, "x2", "harness_gen_driver", "u-lz77");
    assert!(a.plan_run.is_none());
    assert!(last(&a).contains("you pressed Esc"), "{}", last(&a));
    assert!(a.asks.shown().is_some());
    assert!(no_denial(&log, "x2"));
}

/// The chat's reply ending in an error of the person's account's (the
/// usage limit, not signed in, credits) stops the run; any other goes on.
#[test]
fn only_the_accounts_reply_errors_stop_the_run() {
    let tmp = TmpDir::new("plan-reply-error");
    let (mut a, _log) = started("plan-reply-error", &tmp);
    a.plan_run_step(quiet());
    turn_ends_in(&mut a, "your Claude subscription needs credits", true);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run stopped at u-cache: an error: the chat's reply ended in an error: your \
         Claude subscription needs credits — read the log (L); then Space on the tool row starts \
         a new run over what is left. No piece went green."
    );
    let tmp = TmpDir::new("plan-reply-error-2");
    let (mut a, _log) = started("plan-reply-error-2", &tmp);
    a.plan_run_step(quiet());
    turn_ends_in(&mut a, "the turn failed: API Error: overloaded", false);
    a.plan_run_step(quiet());
    assert_eq!(a.plan_run.as_ref().map(|r| r.at), Some(1), "{}", last(&a));
}

/// The end line names the pieces not moved, and each one's card says why
/// — drawn at 80 columns and wide, whole; the card's line goes once the
/// piece has accepted Rust, and when a new run starts.
#[test]
fn the_end_line_and_each_card_say_why_a_piece_was_not_moved() {
    let tmp = TmpDir::new("plan-why");
    let (mut a, log) = started_with("plan-why", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(3);
    // u-cache: its Rust red; u-hash: accepted; u-lz77: nothing asked.
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "red");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    green_piece(&mut a, &log, ("r3", "r4"), "u-hash");
    a.plan_run_step(quiet());
    accept_step(&mut a, "u-hash", true);
    a.plan_run_step(quiet());
    // The status line, drawn: whole at 80 columns in its short form, the
    // long form on a wide screen.
    a.notice = None;
    let wide = screen_of(&mut a, 200, 40);
    assert!(
        wide.contains(
            "Running the plan: piece 3 of 3 — u-lz77, its test program · 1 accepted · 1 not \
             moved · Esc stops after this step"
        ),
        "{wide}"
    );
    let narrow = screen_of(&mut a, 80, 24);
    assert!(
        narrow.contains(
            " Piece 3 of 3: u-lz77, its test program · 1 accepted · 1 not moved · Esc stops\n"
        ),
        "{narrow}"
    );
    a.plan_run_step(quiet());
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    let end = "The plan run is done: 1 piece is in Rust and accepted; 2 were not moved (u-cache, \
               u-lz77) — each card says why.";
    assert_eq!(last(&a), end);
    // The run reached its end: its report opened by itself; the person
    // closes it.
    report_closed(&mut a);
    // Drawn: on a wide screen whole; at 80 columns its end — the pieces
    // named and where to read why — whole.
    a.notice = None;
    a.focus = Focus::Files;
    a.select(Selection::Project);
    let wide = screen_of(&mut a, 220, 40);
    assert!(wide.contains(&format!("Ready. Last: {end}")), "{wide}");
    let narrow = screen_of(&mut a, 80, 24);
    assert!(
        narrow.contains("; 2 were not moved (u-cache, u-lz77) — each card says why."),
        "{narrow}"
    );
    // Each one's card: the line, drawn whole at 80 columns and wide.
    a.select(Selection::Unit("u-cache".into()));
    for (w, h) in [(80u16, 40u16), (160, 50)] {
        let words = view_words(&screen_of(&mut a, w, h));
        assert!(
            words.contains("The last plan run did not move it: its Rust did not pass the checks"),
            "{w}x{h}: {words}"
        );
    }
    a.select(Selection::Unit("u-lz77".into()));
    let words = view_words(&screen_of(&mut a, 80, 40));
    assert!(
        words.contains(
            "The last plan run did not move it: the chat ended its reply without asking for its \
             test program or its Rust"
        ),
        "{words}"
    );
    // Not on the accepted one's card.
    a.select(Selection::Unit("u-hash".into()));
    assert!(!view_words(&screen_of(&mut a, 80, 40)).contains("did not move it"));
    // Accepted Rust since: the line goes.
    promoted(&a, "u-cache", TRY);
    assert!(a.reload(true));
    a.select(Selection::Unit("u-cache".into()));
    assert!(!view_words(&screen_of(&mut a, 80, 40)).contains("did not move it"));
    // A new run: the last run's reasons go.
    a.select(Selection::Unit("u-lz77".into()));
    assert!(view_words(&screen_of(&mut a, 80, 40)).contains("did not move it"));
    let pieces = a.plan_run_pieces();
    a.plan_run_start(pieces, RunChoice::LeaveAccepting);
    a.plan_run_esc();
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none(), "{}", last(&a));
    a.select(Selection::Unit("u-lz77".into()));
    assert!(!view_words(&screen_of(&mut a, 80, 40)).contains("did not move it"));
}

/// The dialog's changed words drawn whole at 80 columns and wide.
#[test]
fn the_dialogs_going_on_words_are_drawn_whole() {
    let tmp = TmpDir::new("plan-dialog-words");
    let (mut a, _log) = run_app("plan-dialog-words", &tmp);
    a.focus = Focus::Files;
    a.select(Selection::Project);
    press(&mut a, KeyCode::Char(' '));
    assert!(matches!(a.mode, Mode::Dialog(_)), "{}", said(&a));
    for (w, h) in [(80u16, 30u16), (160, 50)] {
        let screen = screen_of(&mut a, w, h);
        let words = boxed(&screen, "Run the plan?");
        for line in [
            "Each piece is given at most an hour; one that cannot be moved is left as it is, \
             with the reason, and the run goes on.",
            "It stops for three pieces in a row not moved, for Esc (after the step in hand), \
             and at a usage limit, unless that is said to reset within 5 h 30 min: then it \
             waits and goes on.",
            "(not moved if they fail)",
        ] {
            assert!(words.contains(line), "{w}x{h}: {line}\n{screen}");
        }
        assert!(!words.contains("left red"), "{words}");
        assert!(!words.contains("set aside"), "{words}");
    }
}

// A fresh chat per piece, the silent or ended chat, the time limit, the
// time and usage per piece (2026-12-09, step (b)).

/// The chat's process ends by itself: the sink killed, the chat pumped
/// until it saw its end (its output closed) — the events as they come.
fn dies_by_itself(a: &mut App) {
    let pid = a.chat.live.as_ref().expect("a live chat").pid;
    let killed = std::process::Command::new("/bin/kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let deadline = Instant::now() + Duration::from_secs(20);
    while a.chat.alive() {
        assert!(Instant::now() < deadline, "the chat never saw its end");
        a.chat_pump(Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(a.chat.died_by_itself);
}

/// Each piece's message goes to a new chat: the old one ended as New chat
/// ends it (its permissions gone), one line in the pane at each piece's
/// start (the earlier pieces' lines stay above), one in the diary — and
/// the run's own new chat never stops the run.
#[test]
fn each_piece_goes_to_a_new_chat_and_the_old_ones_permissions_end() {
    let tmp = TmpDir::new("plan-fresh");
    let (mut a, log) = started("plan-fresh", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(2);
    let g0 = a.chat.gen;
    // Piece 1: the chat the cockpit had is ended, a new one takes it.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let g1 = a.chat.gen;
    assert!(g1 > g0, "a new chat for piece 1");
    assert!(a.chat.alive());
    assert_eq!(a.plan_run.as_ref().unwrap().gen, g1);
    assert!(logged(
        &a,
        "the plan run started a new chat for u-cache (piece 1 of 2)"
    ));
    assert!(transcript(&mut a).contains("— a new chat for u-cache (piece 1 of 2) —"));
    // Its test program, then its Rust handed to the chat: the permission
    // to continue it is granted in this chat.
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
    assert!(
        a.asks.permits.get(TRY).is_some_and(|p| p.gen == g1),
        "the permission granted in the first chat"
    );
    reaped(&mut a, 1);
    assert!(told(&log, "r2", "awaiting"));
    turn_ends_after(&mut a, Some(114.0), Some(1.45));
    assert_eq!(a.plan_run_step(quiet()), Command::None, "decided");
    assert!(logged(
        &a,
        "the plan run: u-cache was not moved — the chat ended its reply before answering — its \
         try is unfinished (its card offers to drop it and ask again) (1 min 54 s, $1.45)"
    ));
    // Piece 2: a new chat — the first one's permissions gone with it.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let g2 = a.chat.gen;
    assert!(g2 > g1, "a new chat for piece 2");
    assert!(a.chat.alive());
    assert!(a.asks.permits.is_empty(), "{:?}", a.asks.permits.keys());
    assert!(a.plan_run.is_some(), "the run's own new chat: {}", last(&a));
    let run = a.plan_run.as_ref().unwrap();
    assert_eq!((run.gen, run.at), (g2, 1));
    let m = messages(&log, 2);
    assert!(m[1].starts_with("Migrate u-hash."), "{m:?}");
    assert!(logged(
        &a,
        "the plan run started a new chat for u-hash (piece 2 of 2)"
    ));
    let t = transcript(&mut a);
    assert!(
        t.contains("— a new chat for u-cache (piece 1 of 2) —"),
        "{t}"
    );
    assert!(
        t.contains("— a new chat for u-hash (piece 2 of 2) —"),
        "{t}"
    );
    assert!(
        t.contains("the plan run confirms it"),
        "the first piece's lines stay: {t}"
    );
    assert!(
        !t.contains("it does not see the conversation above"),
        "the run's line, not the person's: {t}"
    );
    assert!(a.asks.requests.is_empty());
}

/// A chat silent for 15 minutes: the run stops it, the piece is not moved
/// with its reason (and the time its cut turn took), and the next piece
/// goes to a new chat.
#[test]
fn a_silent_chat_is_stopped_and_the_run_goes_on() {
    let tmp = TmpDir::new("plan-silent");
    let (mut a, log) = started("plan-silent", &tmp);
    let sent = quiet();
    assert_eq!(a.plan_run_step(sent), Command::None);
    let g1 = a.chat.gen;
    assert!(a.chat.owes_output());
    // Not before the 15 minutes.
    a.chat.heard_at(sent);
    let early = sent + SILENCE - Duration::from_secs(1);
    assert_eq!(a.plan_run_step(early), Command::None);
    assert_eq!(a.plan_run.as_ref().unwrap().at, 0);
    let later = sent + SILENCE + Duration::from_secs(1);
    assert_eq!(a.plan_run_step(later), Command::None);
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.at, 1);
    assert_eq!(
        run.not_moved,
        [(
            "u-cache".to_string(),
            "the chat said nothing for 15 minutes — the run stopped it".to_string()
        )]
    );
    assert!(!a.chat.alive(), "the run stopped that chat");
    assert!(logged(
        &a,
        "the plan run: u-cache was not moved — the chat said nothing for 15 minutes — the run \
         stopped it (15 min 1 s)"
    ));
    // The next piece: a new chat.
    assert_eq!(a.plan_run_step(later), Command::None);
    assert!(a.chat.gen > g1);
    assert!(messages(&log, 2)[1].starts_with("Migrate u-hash."));
}

/// A chat that ends by itself: the piece is not moved, no walk-through
/// opens, its problem does not stand in the next chat's way, and the next
/// piece goes to a new chat; three in a row stop the run. Claude Code
/// refused at its start (the harness's tools not connected) still stops it.
#[test]
fn a_chat_that_ends_by_itself_is_the_pieces_trouble() {
    let tmp = TmpDir::new("plan-died");
    let (mut a, log) = started("plan-died", &tmp);
    a.focus = Focus::Files;
    for (i, id) in ["u-cache", "u-hash", "u-lz77"].iter().enumerate() {
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{id}: its message");
        assert!(messages(&log, i + 1)[i].starts_with(&format!("Migrate {id}.")));
        dies_by_itself(&mut a);
        assert!(matches!(a.mode, Mode::Normal), "{id}: no walk-through");
        assert!(a.chat.problem.is_none(), "{id}");
        assert!(a.chat_unavailable().is_none(), "{id}");
        assert!(a.plan_run.is_some(), "{id}: {}", last(&a));
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{id}: decided");
        if i < 2 {
            let run = a.plan_run.as_ref().expect("the run goes on");
            assert_eq!(run.at, i + 1, "{id}");
            assert_eq!(
                run.not_moved[i],
                (
                    id.to_string(),
                    "the chat ended by itself before the piece was done".to_string()
                )
            );
        }
    }
    // The third in a row: the run stops, the three named.
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).starts_with(
            "The plan run stopped at u-lz77: three pieces in a row could not be moved, u-cache, \
             u-hash and u-lz77"
        ),
        "{}",
        last(&a)
    );
    assert_eq!(
        a.plan_run_not_moved_reason("u-hash"),
        Some("the chat ended by itself before the piece was done")
    );
    // Refused at its start — the harness's tools not connected: the chat
    // cannot be used at all, and the run stops.
    let tmp = TmpDir::new("plan-tools-off");
    let (mut a, _log) = started("plan-tools-off", &tmp);
    a.plan_run_step(quiet());
    let gen = a.chat.gen;
    let _ = a
        .chat
        .end(Instant::now(), Duration::ZERO, Duration::from_millis(300));
    let problem = Problem {
        trouble: Trouble::Stopped,
        seen: "the harness tools did not start: harness-mcp is failed — the chat is off".into(),
        fix: None,
    };
    a.chat.problem = Some(problem.clone());
    assert!(!a.chat.died_by_itself);
    a.on_chat_event(ChatEvent::Ended { gen }, Instant::now());
    a.on_chat_event(ChatEvent::Unavailable { problem }, Instant::now());
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).contains("the chat cannot be used: "),
        "{}",
        last(&a)
    );
}

/// The time limit: an hour from the piece's message, checked only while
/// no command runs and no Accept is in hand — then the run stops that
/// chat, and the piece is not moved with its reason.
#[test]
fn a_piece_past_its_hour_is_not_moved_but_a_command_or_an_accept_is_never_cut() {
    let tmp = TmpDir::new("plan-hour");
    let (mut a, log) = started("plan-hour", &tmp);
    let sent = quiet();
    assert_eq!(a.plan_run_step(sent), Command::None);
    let late = sent + PIECE_LIMIT + Duration::from_secs(1);
    // A command of the piece runs: never cut.
    ask(&mut a, "r1", "harness_gen_driver", "u-cache");
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::GenDriver);
    assert!(a.running);
    a.chat.heard_at(late);
    assert_eq!(a.plan_run_step(late), Command::None);
    assert!(a.plan_run.as_ref().unwrap().not_moved.is_empty());
    assert!(a.chat.alive());
    // It ends; its outcome told, nothing runs: the hour is up.
    attempt_event(&mut a, "u-cache", "d-0123456789ab", "green");
    write_test_program(&mut a, "u-cache");
    reaped(&mut a, 0);
    assert!(told(&log, "r1", "green"));
    a.chat.heard_at(late);
    assert_eq!(
        a.plan_run_step(late - Duration::from_secs(2)),
        Command::None
    );
    assert!(
        a.plan_run.as_ref().unwrap().not_moved.is_empty(),
        "not before the hour"
    );
    assert_eq!(a.plan_run_step(late), Command::None);
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.at, 1);
    assert_eq!(
        run.not_moved,
        [(
            "u-cache".to_string(),
            "it took longer than 60 minutes — the run stopped its chat (a try left unfinished \
             waits on the piece)"
                .to_string()
        )]
    );
    assert!(!a.chat.alive());
    assert_eq!(a.plan_run_step(late), Command::None);
    assert!(messages(&log, 2)[1].starts_with("Migrate u-hash."));

    // An Accept in hand is never cut: its piece is accepted.
    let tmp = TmpDir::new("plan-hour-accept");
    let (mut a, log) = started_with("plan-hour-accept", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    let late = Instant::now() + PIECE_LIMIT + Duration::from_secs(10);
    a.chat.heard_at(late);
    assert_eq!(a.plan_run_step(late), Command::None, "decided green");
    assert!(a.plan_run.as_ref().unwrap().accepting.is_some());
    let Command::Spawn(p) = a.plan_run_step(late) else {
        panic!("the Accept spawns past the hour: {}", said(&a))
    };
    assert_eq!(p.act, Act::Accept);
    a.on_spawned(&p);
    assert_eq!(a.plan_run_step(late), Command::None, "it runs");
    promoted(&a, "u-cache", TRY);
    event(&mut a, r#"{"k":"result","exit":0}"#);
    reaped(&mut a, 0);
    assert_eq!(a.plan_run_step(late), Command::None);
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.accepted, ["u-cache"]);
    assert!(run.not_moved.is_empty());
}

/// Each piece's time and usage: in the diary at its decision (the time
/// alone when no usage came), the run's totals in the end line, drawn at
/// 80 columns and wide, and on a not-moved piece's card.
#[test]
fn time_and_usage_per_piece_and_for_the_run() {
    let tmp = TmpDir::new("plan-spent");
    let (mut a, log) = started_with("plan-spent", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(3);
    // u-cache: two turns of its chat, green, accepted.
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    turn_ends_after(&mut a, Some(60.0), Some(1.0));
    a.chat.turn = true;
    rust_step(&mut a, &log, "r2", "u-cache", "green");
    turn_ends_after(&mut a, Some(54.0), Some(0.45));
    a.plan_run_step(quiet());
    assert!(logged(
        &a,
        "the plan run: u-cache went green — the run accepts its try a-0123 (1 min 54 s, $1.45)"
    ));
    accept_step(&mut a, "u-cache", true);
    a.plan_run_step(quiet());
    assert!(logged(
        &a,
        "the plan run: u-cache is accepted — its Rust is in the program (1 min 54 s, $1.45)"
    ));
    // u-hash: nothing asked, 8 min 46 s and $5.42.
    a.plan_run_step(quiet());
    turn_ends_after(&mut a, Some(526.0), Some(5.42));
    a.plan_run_step(quiet());
    assert!(logged(
        &a,
        "the plan run: u-hash was not moved — the chat ended its reply without asking for its \
         test program or its Rust (8 min 46 s, $5.42)"
    ));
    // u-lz77: no usage figure — the time alone.
    a.plan_run_step(quiet());
    turn_ends_after(&mut a, Some(40.0), None);
    let run = a.plan_run.as_ref().unwrap();
    let spent: Vec<(&str, u64, Option<u64>)> = run
        .spent
        .iter()
        .map(|(id, s)| {
            (
                id.as_str(),
                s.secs.round() as u64,
                s.usd.map(|d| (d * 100.0).round() as u64),
            )
        })
        .collect();
    assert_eq!(
        spent,
        [
            ("u-cache", 114, Some(145)),
            ("u-hash", 526, Some(542)),
            ("u-lz77", 40, None)
        ]
    );
    a.plan_run_step(quiet());
    assert!(logged(
        &a,
        "the plan run: u-lz77 was not moved — the chat ended its reply without asking for its \
         test program or its Rust (40 s)"
    ));
    assert!(a.plan_run.is_none());
    let end = "The plan run is done in 11 min, $6.87: 1 piece is in Rust and accepted; 2 were not \
               moved (u-hash, u-lz77) — each card says why.";
    assert_eq!(last(&a), end);
    // The run reached its end: its report opened by itself; the person
    // closes it.
    report_closed(&mut a);
    assert_eq!(a.last_spent.len(), 3);
    // Drawn: whole on a wide screen; at 80 columns its end whole.
    a.notice = None;
    a.focus = Focus::Files;
    a.select(Selection::Project);
    let wide = screen_of(&mut a, 220, 40);
    assert!(wide.contains(&format!("Ready. Last: {end}")), "{wide}");
    let narrow = screen_of(&mut a, 80, 24);
    assert!(
        narrow.contains("; 2 were not moved (u-hash, u-lz77) — each card says why."),
        "{narrow}"
    );
    // The card: the reason, then the piece's time and usage.
    a.select(Selection::Unit("u-hash".into()));
    for (w, h) in [(80u16, 40u16), (160, 50)] {
        let words = view_words(&screen_of(&mut a, w, h));
        assert!(
            words.contains(
                "The last plan run did not move it: the chat ended its reply without asking for \
                 its test program or its Rust (8 min 46 s, $5.42)"
            ),
            "{w}x{h}: {words}"
        );
    }
    a.select(Selection::Unit("u-lz77".into()));
    let words = view_words(&screen_of(&mut a, 80, 40));
    assert!(
        words.contains("its test program or its Rust (40 s)"),
        "{words}"
    );
}

/// A stop line carries the run's totals too: after the piece, before what
/// happened.
#[test]
fn a_stop_line_says_the_runs_time_and_usage() {
    let tmp = TmpDir::new("plan-spent-stop");
    let (mut a, _log) = started("plan-spent-stop", &tmp);
    a.plan_run_step(quiet());
    turn_ends_after(&mut a, Some(90.0), Some(0.5));
    a.plan_run_step(quiet());
    a.plan_run_step(quiet());
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    let line = "The plan run stopped at u-hash after 1 min, $0.50: you pressed Esc — Space on the \
                tool row starts a new run over what is left. No piece went green; 1 was not moved \
                (u-cache) — its card says why.";
    assert_eq!(last(&a), line);
    a.notice = None;
    a.select(Selection::Project);
    let narrow = screen_of(&mut a, 80, 24);
    assert!(
        narrow.contains("; 1 was not moved (u-cache) — its card says why."),
        "{narrow}"
    );
    let wide = screen_of(&mut a, 260, 40);
    assert!(wide.contains(line), "{wide}");
}

// The usage limit pauses the run (2026-12-09, step (d)).

/// The tests' wall clock: a day at 10:59:30 UTC. A reset two hours on is
/// at 12:59:30, and the run goes on a minute after it: at 13:00.
const WALL: i64 = 1_789_948_800 + 10 * 3600 + 59 * 60 + 30;

/// The run's wall clock fixed at [`WALL`], the local zone `offset` seconds
/// east of UTC (`None`: not known).
fn at_wall(a: &mut App, offset: Option<i32>) {
    a.runlog.set_wall_clock(Some(
        std::time::UNIX_EPOCH + Duration::from_secs(WALL as u64),
    ));
    a.runlog.set_offset(offset);
}

/// The screen drawn `w` columns wide (24 rows), the notice gone: the
/// status row under the panes shows the run's line.
fn status_drawn(a: &mut App, w: u16) -> String {
    a.notice = None;
    screen_of(a, w, 24)
}

/// The usage limit reached with its reset two hours away: the run pauses —
/// its chat ended, nothing sent, the piece not counted as not moved — and
/// says so on the status line (drawn whole at 80 columns and wide), in the
/// diary and in the pane. A minute after the reset it goes on: the same
/// piece's message to a new chat. The try the limit left waiting for its
/// answer is resumed by the new chat's ask for its Rust (the run's own try,
/// so its green is the run's), the piece's time adds up across the pause,
/// and the run finishes.
#[test]
fn the_usage_limit_pauses_the_run_and_it_goes_on_after_the_reset() {
    let tmp = TmpDir::new("plan-limit");
    let (mut a, log) = started("plan-limit", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(2);
    at_wall(&mut a, Some(0));
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    // Its Rust handed to the chat; the limit cuts the reply before it
    // answers: the try waits for its answer.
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
    assert!(told(&log, "r2", "awaiting"));
    let g1 = a.chat.gen;
    turn_ends_at_limit(&mut a, Some(WALL + 2 * 3600), Some(30.0));
    let t0 = quiet();
    assert_eq!(a.plan_run_step(t0), Command::None);
    let run = a.plan_run.as_ref().expect("paused, not ended");
    assert!(run.pause.is_some());
    assert_eq!(run.at, 0);
    assert!(run.not_moved.is_empty(), "{:?}", run.not_moved);
    assert!(run.in_a_row.is_empty());
    assert!(!a.chat.alive(), "its chat is ended");
    assert_eq!(
        status(&a),
        "Paused: your Claude subscription's usage limit is reached — the run goes on at 13:00 · \
         Esc ends it"
    );
    let paused =
        "the plan run paused: your Claude subscription's usage limit is reached — it goes \
                  on at 13:00";
    assert!(logged(&a, paused));
    assert!(transcript(&mut a).contains(paused));
    // Drawn: whole at 80 columns in its shorter form, and whole when wide.
    let narrow = status_drawn(&mut a, 80);
    assert!(
        narrow.contains(
            " Paused at your Claude usage limit — the run goes on at 13:00 · Esc ends it\n"
        ),
        "{narrow}"
    );
    let wide = status_drawn(&mut a, 200);
    assert!(
        wide.contains(
            " Paused: your Claude subscription's usage limit is reached — the run goes on at \
             13:00 · Esc ends it"
        ),
        "{wide}"
    );
    // Nothing is sent while it waits, up to a minute after the reset.
    let goes_on = t0 + Duration::from_secs(2 * 3600) + AFTER_RESET;
    assert_eq!(
        a.plan_run_step(goes_on - Duration::from_secs(1)),
        Command::None
    );
    assert!(a.plan_run.as_ref().unwrap().pause.is_some());
    assert_eq!(messages(&log, 1).len(), 1, "nothing sent while paused");
    // Then it goes on: the same piece, a new chat.
    assert_eq!(a.plan_run_step(goes_on), Command::None);
    assert!(logged(&a, "the plan run goes on after the pause"));
    assert!(transcript(&mut a).contains("the plan run goes on after the pause"));
    assert!(a.plan_run.as_ref().unwrap().pause.is_none());
    assert_eq!(a.plan_run_step(goes_on), Command::None);
    assert!(a.chat.gen > g1, "a new chat");
    assert!(a.chat.alive());
    let m = messages(&log, 2);
    assert!(m[1].starts_with("Migrate u-cache."), "{m:?}");
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 2 — u-cache, its Rust · 0 green · 0 not moved · Esc stops \
         after this step"
    );
    // The try left waiting: the new chat asks for the piece's Rust again,
    // the run confirms it (the harness resumes the waiting try and poses
    // its request again), and it goes green. (The piece is not passed over
    // for waiting, and the chat's Migrate is not refused for it.)
    assert!(!a.snapshot.unit("u-cache").unwrap().waiting.is_empty());
    ask(&mut a, "r3", "harness_migrate", "u-cache");
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::Migrate);
    assert_eq!(p.unit.as_deref(), Some("u-cache"));
    assert!(
        p.argv.iter().any(|a| a == "--requester=chat"),
        "{:?}",
        p.argv
    );
    rust_try(&mut a, "u-cache", TRY, "green");
    attempt_event(&mut a, "u-cache", TRY, "green");
    reaped(&mut a, 0);
    assert!(told(&log, "r3", "green"));
    turn_ends_after(&mut a, Some(40.0), Some(0.5));
    assert_eq!(a.plan_run_step(goes_on), Command::None);
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.green, ["u-cache"]);
    assert_eq!(run.at, 1);
    assert_eq!(run.spent.len(), 1, "one piece, its time across the pause");
    assert_eq!(run.spent[0].1.secs.round() as u64, 70);
    assert!(logged(
        &a,
        "the plan run: u-cache went green — it waits for your Accept (1 min 10 s, $0.50)"
    ));
    // The last piece, and the end.
    assert_eq!(a.plan_run_step(goes_on), Command::None);
    assert!(messages(&log, 3)[2].starts_with("Migrate u-hash."));
    turn_ends(&mut a);
    assert_eq!(a.plan_run_step(goes_on), Command::None);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).starts_with("The plan run is done in 1 min, $0.50: 1 piece went green"),
        "{}",
        last(&a)
    );
}

/// With the local zone not known, the paused line counts down instead,
/// kept current as time passes — changed at most once a minute, so the
/// screen is drawn once a minute while the run waits. Esc during the pause
/// ends the run at once (there is no step in hand), with the usual stop
/// line, drawn at 80 columns.
#[test]
fn a_paused_run_counts_down_and_esc_ends_it_at_once() {
    let tmp = TmpDir::new("plan-limit-esc");
    let (mut a, log) = started("plan-limit-esc", &tmp);
    at_wall(&mut a, None);
    a.plan_run_step(quiet());
    turn_ends_at_limit(&mut a, Some(WALL + 2 * 3600), None);
    let t0 = quiet();
    a.plan_run_step(t0);
    assert_eq!(
        status(&a),
        "Paused: your Claude subscription's usage limit is reached — the run goes on in 2 h 1 \
         min · Esc ends it"
    );
    assert!(logged(
        &a,
        "the plan run paused: your Claude subscription's usage limit is reached — it goes on in \
         2 h 1 min"
    ));
    let face = a.plan_run_face();
    a.plan_run_step(t0 + Duration::from_secs(30));
    assert_eq!(a.plan_run_face(), face, "the same minute: nothing to draw");
    a.plan_run_step(t0 + Duration::from_secs(61 * 60));
    assert_ne!(a.plan_run_face(), face, "a minute later: drawn again");
    assert_eq!(
        status(&a),
        "Paused: your Claude subscription's usage limit is reached — the run goes on in 1 h · Esc \
         ends it"
    );
    let narrow = status_drawn(&mut a, 80);
    assert!(
        narrow
            .contains(" Paused at your Claude usage limit — the run goes on in 1 h · Esc ends it"),
        "{narrow}"
    );
    // A countdown with hours and minutes still fits 80 columns whole.
    a.plan_run_step(t0 + Duration::from_secs(3 * 60));
    assert!(status(&a).contains("in 1 h 58 min"), "{}", status(&a));
    let narrow = status_drawn(&mut a, 80);
    assert!(
        narrow.contains(
            " Paused at your Claude usage limit — the run goes on in 1 h 58 min · Esc ends it"
        ),
        "{narrow}"
    );
    // Esc: the run ends at once, no step needed.
    a.focus = Focus::Files;
    press(&mut a, KeyCode::Esc);
    assert!(a.plan_run.is_none(), "ended at once");
    let line = "The plan run stopped at u-cache: you pressed Esc — Space on the tool row starts a \
                new run over what is left. No piece went green.";
    assert_eq!(last(&a), line);
    assert_eq!(messages(&log, 1).len(), 1, "nothing more sent");
    a.select(Selection::Project);
    // At 80 columns the status row shows its head (as every stop line with
    // nothing after a `; `); whole on a wide screen.
    let narrow = status_drawn(&mut a, 80);
    assert!(
        narrow.contains(" Ready. Last: The plan run stopped at u-cache: you pressed Esc — Space"),
        "{narrow}"
    );
    let wide = status_drawn(&mut a, 220);
    assert!(wide.contains(line), "{wide}");
}

/// A computer that slept through part of the wait: the monotonic clock
/// stood still while it slept, the wall clock did not. The countdown and
/// the moment the run goes on follow whichever clock says less is left.
#[test]
fn a_paused_run_goes_on_by_the_wall_clock_after_a_sleep() {
    let wall = |secs: i64| Some(std::time::UNIX_EPOCH + Duration::from_secs(secs as u64));
    let tmp = TmpDir::new("plan-limit-sleep");
    let (mut a, log) = started("plan-limit-sleep", &tmp);
    at_wall(&mut a, None);
    a.plan_run_step(quiet());
    turn_ends_at_limit(&mut a, Some(WALL + 2 * 3600), None);
    let t0 = quiet();
    a.plan_run_step(t0);
    assert!(
        status(&a).contains("goes on in 2 h 1 min"),
        "{}",
        status(&a)
    );
    // An hour asleep: the wall clock moved on, the monotonic one by a second.
    a.runlog.set_wall_clock(wall(WALL + 3600));
    a.plan_run_step(t0 + Duration::from_secs(1));
    assert!(
        status(&a).contains("goes on in 1 h 1 min"),
        "{}",
        status(&a)
    );
    assert!(!logged(&a, "the plan run goes on after the pause"));
    // Past the reset on the wall clock, two hours early on the other.
    a.runlog.set_wall_clock(wall(WALL + 2 * 3600 + 61));
    a.plan_run_step(t0 + Duration::from_secs(2));
    assert!(logged(&a, "the plan run goes on after the pause"));
    assert!(a.plan_run.is_some(), "the run is still on");
    assert_eq!(
        messages(&log, 1).len(),
        1,
        "the next step sends, not this one"
    );
}

/// The usage limit with its reset days away, or with no reset time: the run
/// ends, saying so in words with the way out — drawn at 80 columns, its
/// end whole. Not signed in still ends it as before.
#[test]
fn a_far_or_unknown_reset_ends_the_run_with_the_words() {
    let far = WALL + 3 * 86_400 + 2 * 3600;
    let cases = [
        (
            "plan-limit-far",
            Some(far),
            "The plan run stopped at u-cache: your Claude subscription's usage limit is reached \
             — it resets in 3 days 2 h; Space on the tool row starts a new run then. No piece \
             went green.",
            "Space on the tool row starts a new run then. No piece went green.",
        ),
        (
            "plan-limit-unknown",
            None,
            "The plan run stopped at u-cache: your Claude subscription's usage limit is reached; \
             Space on the tool row starts a new run when it resets. No piece went green.",
            "Space on the tool row starts a new run when it resets. No piece went green.",
        ),
    ];
    for (tag, reset, line, end) in cases {
        let tmp = TmpDir::new(tag);
        let (mut a, log) = started(tag, &tmp);
        at_wall(&mut a, Some(0));
        a.plan_run_step(quiet());
        turn_ends_at_limit(&mut a, reset, None);
        a.plan_run_step(quiet());
        assert!(a.plan_run.is_none(), "{tag}: ended");
        assert_eq!(last(&a), line, "{tag}");
        assert!(logged(&a, line), "{tag}");
        assert_eq!(messages(&log, 1).len(), 1, "{tag}");
        a.focus = Focus::Files;
        a.select(Selection::Project);
        let narrow = status_drawn(&mut a, 80);
        assert!(narrow.contains(end), "{tag}:\n{narrow}");
        let wide = status_drawn(&mut a, 220);
        assert!(wide.contains(line), "{tag}:\n{wide}");
    }
    // Not signed in: the run ends, as before.
    let tmp = TmpDir::new("plan-limit-login");
    let (mut a, _log) = started("plan-limit-login", &tmp);
    at_wall(&mut a, Some(0));
    a.plan_run_step(quiet());
    turn_ends_in(&mut a, "claude is not signed in", true);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).contains("an error: the chat's reply ended in an error: claude is not signed in"),
        "{}",
        last(&a)
    );
}

/// The limit reached twice: the run pauses again for a near reset, and the
/// piece is never counted as not moved; reached a third time with the reset
/// days away, the run ends with the words.
#[test]
fn the_limit_reached_twice_pauses_twice() {
    let tmp = TmpDir::new("plan-limit-twice");
    let (mut a, log) = started("plan-limit-twice", &tmp);
    at_wall(&mut a, Some(0));
    let mut now = quiet();
    a.plan_run_step(now);
    for (round, reset) in [(1, WALL + 3600), (2, WALL + 4 * 3600)] {
        turn_ends_at_limit(&mut a, Some(reset), Some(10.0));
        a.plan_run_step(now);
        let run = a.plan_run.as_ref().expect("paused");
        assert!(run.pause.is_some(), "round {round}");
        assert!(run.not_moved.is_empty(), "round {round}");
        now += Duration::from_secs((reset - WALL) as u64) + AFTER_RESET;
        a.plan_run_step(now);
        a.plan_run_step(now);
        assert_eq!(
            messages(&log, round + 1)[round],
            messages(&log, 1)[0],
            "round {round}: the same message again"
        );
    }
    assert_eq!(
        a.runlog
            .events
            .iter()
            .filter(|e| e.words == "the plan run goes on after the pause")
            .count(),
        2
    );
    let run = a.plan_run.as_ref().unwrap();
    assert_eq!(run.at, 0);
    assert_eq!(run.spent.len(), 1);
    assert_eq!(run.spent[0].1.secs.round() as u64, 20);
    turn_ends_at_limit(&mut a, Some(WALL + 3 * 86_400), None);
    a.plan_run_step(now);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a)
            .contains("— it resets in 3 days 0 h; Space on the tool row starts a new run then."),
        "{}",
        last(&a)
    );
}

/// The limit reached after the piece went green, accepting on: the piece is
/// decided green and accepted as usual (the Accept needs no chat), then the
/// run pauses before the next piece's message.
#[test]
fn a_green_piece_at_the_limit_is_accepted_then_the_run_pauses() {
    let tmp = TmpDir::new("plan-limit-green");
    let (mut a, log) = started_with("plan-limit-green", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(2);
    at_wall(&mut a, Some(0));
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "green");
    turn_ends_at_limit(&mut a, Some(WALL + 3600), None);
    let t0 = quiet();
    a.plan_run_step(t0);
    assert!(a.plan_run.as_ref().unwrap().accepting.is_some());
    assert!(
        status(&a).contains("u-cache, accepting it"),
        "{}",
        status(&a)
    );
    accept_step(&mut a, "u-cache", true);
    a.plan_run_step(t0);
    let run = a.plan_run.as_ref().expect("the run waits");
    assert_eq!(run.accepted, ["u-cache"]);
    assert_eq!(run.at, 1);
    assert!(run.pause.is_some());
    assert!(status(&a).starts_with("Paused: "), "{}", status(&a));
    a.plan_run_step(t0);
    assert_eq!(messages(&log, 1).len(), 1, "no message while paused");
    let goes_on = t0 + Duration::from_secs(3600) + AFTER_RESET;
    a.plan_run_step(goes_on);
    a.plan_run_step(goes_on);
    assert!(messages(&log, 2)[1].starts_with("Migrate u-hash."));
}

// The report of a plan run (2026-12-09, step (c)).

use crate::app::plan_report::{self, Ended, Outcome, Piece, Record};

/// The report's card is open: its lines.
fn report_open(a: &App) -> Vec<String> {
    match &a.mode {
        Mode::Explain { title, lines, .. } if title == plan_report::TITLE => lines.clone(),
        other => panic!("no report open: {other:?} ({})", said(a)),
    }
}

/// The report's card is open; the person closes it.
fn report_closed(a: &mut App) {
    report_open(a);
    press(a, KeyCode::Esc);
    assert_eq!(a.mode, Mode::Normal);
}

/// The record's file, read back.
fn record_file(a: &App) -> Value {
    let path = a.config.target.join("migration/build/plan-run.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}: {path:?}"));
    serde_json::from_str(&text).unwrap()
}

/// Each piece of the record's file with its outcome.
fn outcomes(a: &App) -> Vec<(String, String)> {
    record_file(a)["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_string(),
                p["outcome"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The piece in hand: its message, the chat asks for nothing, its turn
/// ends; decided (not moved).
fn nothing_asked(a: &mut App) {
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
    turn_ends(a);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "decided");
}

/// The diary's rows that start with these words.
fn logged_times(a: &App, starts: &str) -> usize {
    a.runlog
        .events
        .iter()
        .filter(|e| e.words.starts_with(starts))
        .count()
}

/// The record is written when the run starts, at each piece decided (not
/// moved, green, accepted) and at its end — read back from its file each
/// time — and the card opens by itself at the end.
#[test]
fn the_record_follows_the_run_and_its_end_opens_the_report() {
    let tmp = TmpDir::new("plan-record");
    let (mut a, log) = started_with("plan-record", &tmp, RunChoice::Accept);
    // Started: every piece waiting, no end, the wall clock in the diary's
    // form; no tool on a project without a map.
    let rec = record_file(&a);
    assert_eq!(rec["schema"], "ruharness-plan-run");
    assert_eq!(rec["version"], 1);
    assert!(rec.get("tool").is_none());
    assert_eq!(rec["accepting"], true);
    assert!(rec.get("ended").is_none());
    let started = rec["started"].as_str().unwrap();
    assert!(
        started.len() == 24 && started.ends_with('Z') && started.as_bytes()[10] == b'T',
        "{started}"
    );
    assert_eq!(outcomes(&a).len(), 10);
    assert!(outcomes(&a).iter().all(|(_, o)| o == "waiting"));
    a.plan_run.as_mut().unwrap().pieces.truncate(3);
    // u-cache: its Rust red — not moved, its reason and figures.
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "red");
    turn_ends_after(&mut a, Some(526.0), Some(5.42));
    a.plan_run_step(quiet());
    let rec = record_file(&a);
    assert_eq!(
        rec["pieces"][0],
        json!({"id": "u-cache", "outcome": "not_moved",
               "reason": "its Rust did not pass the checks", "secs": 526.0, "usd": 5.42})
    );
    assert_eq!(
        rec["pieces"][1],
        json!({"id": "u-hash", "outcome": "waiting"})
    );
    // u-hash: green, then accepted.
    green_piece(&mut a, &log, ("r3", "r4"), "u-hash");
    a.plan_run_step(quiet());
    assert_eq!(outcomes(&a)[1], ("u-hash".into(), "green".into()));
    accept_step(&mut a, "u-hash", true);
    a.plan_run_step(quiet());
    assert_eq!(outcomes(&a)[1], ("u-hash".into(), "accepted".into()));
    assert!(record_file(&a).get("ended").is_none(), "still on");
    // u-lz77: nothing asked; the run reaches its end.
    nothing_asked(&mut a);
    assert!(a.plan_run.is_none());
    let rec = record_file(&a);
    assert_eq!(rec["ended"]["stopped"], false);
    assert_eq!(rec["ended"]["words"], last(&a));
    assert!(rec["ended"]["at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        outcomes(&a),
        [
            ("u-cache".to_string(), "not_moved".to_string()),
            ("u-hash".to_string(), "accepted".to_string()),
            ("u-lz77".to_string(), "not_moved".to_string()),
        ]
    );
    // In memory as in the file.
    let mem: Value = serde_json::to_value(a.plan_report.as_ref().unwrap()).unwrap();
    assert_eq!(mem, rec);
    // Its report opened by itself.
    let lines = report_open(&a);
    assert!(
        lines[0].starts_with("Done in 8 min, $5.42 — "),
        "{lines:#?}"
    );
    assert!(
        lines.contains(&"What needs you (2)".to_string()),
        "{lines:#?}"
    );
    assert!(
        lines.contains(&"In Rust and accepted (1)".to_string()),
        "{lines:#?}"
    );
    assert!(lines.contains(&"  u-hash".to_string()), "{lines:#?}");
    assert!(
        lines.contains(&"  u-cache — its Rust did not pass the checks (8 min 46 s, $5.42)".into()),
        "{lines:#?}"
    );
    // Each piece's row is followed by its card's own Next line.
    let at = lines
        .iter()
        .position(|l| l.starts_with("  u-cache"))
        .unwrap();
    let next = a.pane_next(&Selection::Unit("u-cache".into())).unwrap();
    assert_eq!(lines[at + 1], format!("    {}", next.line()));
    assert_eq!(
        lines.last().unwrap(),
        "Space on the tool row starts a new run over what is left."
    );
    assert!(!lines
        .iter()
        .any(|l| l.starts_with(plan_report::NOT_REACHED)));
    // Card words only: no file name, no command name.
    let all = lines.join("\n");
    for internal in [
        "plan-run.json",
        "harness",
        "migration/",
        "promote",
        "gen-driver",
    ] {
        assert!(!all.contains(internal), "{internal}: {all}");
    }
}

/// Every kind of stop ends the record, its words the stop line; the report
/// opens by itself only for the stops the run decided itself.
#[test]
fn each_stop_ends_the_record_and_only_the_runs_own_open_the_report() {
    let cases: Vec<(&str, Stop, bool)> = vec![
        ("asked", Stop::Asked("x".into()), false),
        ("refused", Stop::Refused("x".into()), false),
        ("error", Stop::Error("failed (exit 10)".into()), true),
        (
            "unavailable",
            Stop::Unavailable("not signed in".into()),
            true,
        ),
        ("stale", Stop::Stale("1 C file changed".into()), true),
        (
            "three",
            Stop::ThreeInARow(["u-a".into(), "u-b".into(), "u-c".into()]),
            true,
        ),
        (
            "three-kept",
            Stop::ThreeNotJudged([
                ("u-a".into(), KeptFor::TheMemoryChecker),
                ("u-b".into(), KeptFor::TheC),
                ("u-c".into(), KeptFor::TheRust),
            ]),
            true,
        ),
        ("esc", Stop::Esc, false),
        ("chat-stopped", Stop::ChatStopped, false),
        ("cancelled", Stop::Cancelled, false),
        ("you-wrote", Stop::YouWrote, false),
        ("new-chat", Stop::NewChat, false),
        ("quit", Stop::Quit, false),
        ("left", Stop::LeftScreen, false),
        ("limit", Stop::UsageLimit(Some("3 days 2 h".into())), true),
        ("limit-unknown", Stop::UsageLimit(None), true),
    ];
    for (name, stop, opens) in cases {
        let tag = format!("plan-record-stop-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, _log) = started(&tag, &tmp);
        a.focus = Focus::Files;
        nothing_asked(&mut a);
        a.plan_run_step(quiet());
        a.plan_run_stop(stop);
        assert!(a.plan_run.is_none(), "{name}");
        let rec = record_file(&a);
        assert_eq!(rec["ended"]["stopped"], true, "{name}");
        assert_eq!(rec["ended"]["words"], last(&a), "{name}");
        assert_eq!(outcomes(&a)[0], ("u-cache".into(), "not_moved".into()));
        assert_eq!(outcomes(&a)[1], ("u-hash".into(), "waiting".into()));
        let open = matches!(&a.mode, Mode::Explain { title, .. } if title == plan_report::TITLE);
        assert_eq!(open, opens, "{name}: {:?}", a.mode);
        if opens {
            // The head line is the stop line, then its times.
            let head = &report_open(&a)[0];
            let stop_line = last(&a);
            assert!(
                head.starts_with(stop_line.trim_end_matches('.')) && head.ends_with('.'),
                "{name}: {head}"
            );
            assert!(head.contains(" to "), "{head}");
        }
    }
}

/// The real ways a run ends, with keys: three in a row opens the report by
/// itself; Esc does not; nor does an end while a menu is open, or while the
/// person types in the chat — they keep the keys.
#[test]
fn the_report_opens_by_itself_but_never_over_the_persons_keys() {
    // Three in a row.
    let tmp = TmpDir::new("plan-report-three");
    let (mut a, _log) = started("plan-report-three", &tmp);
    a.focus = Focus::Files;
    nothing_asked(&mut a);
    nothing_asked(&mut a);
    nothing_asked(&mut a);
    assert!(a.plan_run.is_none());
    let lines = report_open(&a);
    assert!(
        lines[0].starts_with("The plan run stopped at u-lz77: three pieces in a row"),
        "{lines:#?}"
    );
    assert!(lines.contains(&"What needs you (3)".to_string()));
    assert!(lines.contains(&"Not reached (7)".to_string()), "{lines:#?}");
    report_closed(&mut a);
    // Esc: the person ended it.
    let tmp = TmpDir::new("plan-report-esc");
    let (mut a, _log) = started("plan-report-esc", &tmp);
    a.focus = Focus::Files;
    nothing_asked(&mut a);
    a.plan_run_step(quiet());
    press(&mut a, KeyCode::Esc);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none(), "{}", last(&a));
    assert_eq!(a.mode, Mode::Normal);
    // A menu open at the run's end: it stays, with its keys.
    let tmp = TmpDir::new("plan-report-menu");
    let (mut a, _log) = started("plan-report-menu", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    a.focus = Focus::Files;
    a.plan_run_step(quiet());
    turn_ends(&mut a);
    a.select(Selection::Project);
    a.open_menu();
    assert!(matches!(a.mode, Mode::Menu(_)));
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none(), "{}", last(&a));
    assert!(matches!(a.mode, Mode::Menu(_)), "{:?}", a.mode);
    // The person typing in the chat keeps the keys too.
    let tmp = TmpDir::new("plan-report-typing");
    let (mut a, _log) = started("plan-report-typing", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    a.focus = Focus::Chat;
    a.chat.input.insert("half a sent");
    nothing_asked(&mut a);
    assert!(a.plan_run.is_none(), "{}", last(&a));
    assert_eq!(a.mode, Mode::Normal);
}

/// A record that cannot be written never disturbs the run: one diary line,
/// then silence; the report is kept in memory. A link in its place is
/// refused, what it names untouched.
#[test]
fn a_record_that_cannot_be_written_leaves_the_run_going() {
    let tmp = TmpDir::new("plan-record-fails");
    let (mut a, _log) = run_app("plan-record-fails", &tmp);
    // A folder where the record goes: never replaced.
    let path = a.config.target.join("migration/build/plan-run.json");
    std::fs::create_dir_all(&path).unwrap();
    let pieces = a.plan_run_pieces();
    a.plan_run_start(pieces, RunChoice::LeaveAccepting);
    assert!(a.plan_run.is_some(), "{}", said(&a));
    let words = "the plan run's record could not be written: migration/build/plan-run.json is \
                 not a regular file";
    assert_eq!(logged_times(&a, words), 1);
    a.focus = Focus::Files;
    nothing_asked(&mut a);
    nothing_asked(&mut a);
    let run = a.plan_run.as_ref().expect("still running");
    assert_eq!(run.at, 2);
    assert_eq!(logged_times(&a, words), 1, "said once");
    assert!(path.is_dir());
    let rec = a.plan_report.as_ref().unwrap();
    assert_eq!(rec.pieces[1].outcome, Outcome::NotMoved);
    // A link there is refused the same way.
    let tmp2 = TmpDir::new("plan-record-link");
    let (mut b, _log) = run_app("plan-record-link", &tmp2);
    let victim = tmp2.0.join("victim");
    std::fs::write(&victim, "mine").unwrap();
    std::fs::create_dir_all(b.config.target.join("migration/build")).unwrap();
    std::os::unix::fs::symlink(
        &victim,
        b.config.target.join("migration/build/plan-run.json"),
    )
    .unwrap();
    let pieces = b.plan_run_pieces();
    b.plan_run_start(pieces, RunChoice::LeaveAccepting);
    assert!(b.plan_run.is_some());
    assert_eq!(logged_times(&b, words), 1);
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "mine");
}

/// After a restart: each not-moved piece's card says its line again, and
/// the tool row's menu has the report; a record of another tool, another
/// schema or version, too large, or not JSON is ignored, nothing said.
#[test]
fn after_a_restart_the_record_is_read_back_only_when_it_is_the_tools() {
    let tmp = TmpDir::new("plan-record-restart");
    let (mut a, _log) = started("plan-record-restart", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(2);
    a.focus = Focus::Files;
    nothing_asked(&mut a);
    a.plan_run_step(quiet());
    turn_ends_after(&mut a, Some(526.0), Some(5.42));
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none());
    let target = a.config.target.clone();
    let good = std::fs::read_to_string(target.join("migration/build/plan-run.json")).unwrap();
    drop(a);
    // The cockpit started again.
    let mut b = crate::app::tests::app_of_path(&target);
    assert_eq!(
        b.plan_run_not_moved_reason("u-hash"),
        Some("the chat ended its reply without asking for its test program or its Rust")
    );
    b.focus = Focus::Files;
    b.select(Selection::Unit("u-hash".into()));
    let words = view_words(&screen_of(&mut b, 80, 40));
    assert!(
        words.contains(
            "The last plan run did not move it: the chat ended its reply without asking for its \
             test program or its Rust (8 min 46 s, $5.42)"
        ),
        "{words}"
    );
    // The menu item on the tool row opens the report.
    b.select(Selection::Project);
    b.open_menu();
    let Mode::Menu(m) = &mut b.mode else {
        panic!("no menu: {:?}", b.mode);
    };
    let at = m
        .items
        .iter()
        .position(|i| i.label == plan_report::ITEM)
        .expect("the report's item");
    assert!(m.items[at].greyed.is_none());
    m.focus = at;
    press(&mut b, KeyCode::Enter);
    let lines = report_open(&b);
    assert!(
        lines[0].starts_with("Done in 8 min, $5.42 — "),
        "{lines:#?}"
    );
    report_closed(&mut b);
    // Not offered while a run is on.
    b.chat_on = true;
    let _log = b.chat.test_live(&tmp.0, MODEL);
    b.chat.turn = false;
    let pieces = b.plan_run_pieces();
    b.plan_run_start(pieces, RunChoice::LeaveAccepting);
    assert!(b.plan_run.is_some(), "{}", said(&b));
    b.select(Selection::Project);
    assert!(!b.menu_items().iter().any(|i| i.label == plan_report::ITEM));
    b.plan_run_stop(Stop::Quit);
    drop(b);
    // Ignored, with nothing on screen: another tool's, another schema's or
    // version's, too large, not JSON.
    let rec: Value = serde_json::from_str(&good).unwrap();
    let with = |key: &str, v: Value| {
        let mut r = rec.clone();
        r[key] = v;
        r.to_string()
    };
    let big = with("started", json!("x".repeat(1 << 20)));
    for (name, text) in [
        ("another tool", with("tool", json!("t-other"))),
        (
            "another schema",
            with("schema", json!("ruharness-cockpit-log")),
        ),
        ("another version", with("version", json!(2))),
        ("too large", big),
        ("not JSON", "{\"schema\":".to_string()),
    ] {
        std::fs::write(target.join("migration/build/plan-run.json"), text).unwrap();
        let c = crate::app::tests::app_of_path(&target);
        assert!(c.plan_report.is_none(), "{name}");
        assert!(c.last_not_moved.is_empty(), "{name}");
        assert!(c.notice.is_none(), "{name}: {}", said(&c));
        assert!(
            !c.menu_items().iter().any(|i| i.label == plan_report::ITEM),
            "{name}"
        );
    }
}

/// A cockpit that ended while its run was on leaves a record with no end:
/// the next start says so once in the diary, and the report's head line
/// says where it was cut short.
#[test]
fn a_run_cut_short_is_said_once_and_its_report_says_so() {
    let tmp = TmpDir::new("plan-record-cut");
    let (mut a, _log) = started("plan-record-cut", &tmp);
    a.focus = Focus::Files;
    nothing_asked(&mut a);
    a.plan_run_step(quiet());
    // The cockpit dies here (killed, the computer restarted): nothing more
    // is written. Another starts on the same project.
    let target = a.config.target.clone();
    let mut b = crate::app::tests::app_of_path(&target);
    drop(a);
    let notice = "The last plan run was cut short at u-hash: the cockpit ended while it ran — \
                  Enter on the tool row has its report";
    let rows: Vec<&runlog::Event> = b
        .runlog
        .events
        .iter()
        .filter(|e| e.words == notice)
        .collect();
    assert_eq!(rows.len(), 1, "{:?}", b.runlog.events);
    assert_eq!(rows[0].k, runlog::Kind::Notice);
    assert_eq!(rows[0].piece.as_deref(), Some("u-hash"));
    b.plan_report_notice();
    assert_eq!(logged_times(&b, notice), 1, "once");
    b.runlog.set_offset(Some(0));
    b.open_plan_report();
    let lines = report_open(&b);
    assert!(
        lines[0]
            .starts_with("Cut short at u-hash: the cockpit ended while the run was on — started ")
            && lines[0].ends_with('.'),
        "{lines:#?}"
    );
    assert!(
        lines.contains(
            &"  u-cache — the chat ended its reply without asking for its test program or its \
              Rust"
                .to_string()
        ),
        "{lines:#?}"
    );
    assert!(lines.contains(&"Not reached (9)".to_string()), "{lines:#?}");
    assert!(b.last_not_moved.iter().any(|(id, _)| id == "u-cache"));
}

/// A piece not moved but accepted since leaves "What needs you" and is
/// named under it; with nothing left, the section says so.
#[test]
fn a_piece_accepted_since_the_run_and_nothing_needs_you() {
    let tmp = TmpDir::new("plan-report-since");
    let (mut a, log) = started("plan-report-since", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(2);
    a.focus = Focus::Files;
    // u-cache: its Rust red; u-hash: nothing asked.
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "red");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    nothing_asked(&mut a);
    report_closed(&mut a);
    // The person accepts u-cache's try since.
    promoted(&a, "u-cache", TRY);
    assert!(a.reload(true));
    a.open_plan_report();
    let lines = report_open(&a);
    assert!(
        lines.contains(&"What needs you (1)".to_string()),
        "{lines:#?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("  u-cache —")),
        "{lines:#?}"
    );
    assert!(
        lines.contains(&"  Since the run: u-cache was accepted.".to_string()),
        "{lines:#?}"
    );
    report_closed(&mut a);
    // A run whose one piece was accepted: nothing needs you, no count.
    let tmp = TmpDir::new("plan-report-nothing");
    let (mut a, log) = started_with("plan-report-nothing", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    a.focus = Focus::Files;
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    a.plan_run_step(quiet());
    accept_step(&mut a, "u-cache", true);
    a.plan_run_step(quiet());
    assert!(a.plan_run.is_none(), "{}", last(&a));
    let lines = report_open(&a);
    let at = lines
        .iter()
        .position(|l| l == "What needs you")
        .expect("no count");
    assert_eq!(
        lines[at + 1],
        "  Nothing needs you: every piece the run reached is in Rust and accepted."
    );
    assert!(lines.contains(&"In Rust and accepted (1)".to_string()));
}

/// The report drawn at 80 columns by 24 rows, then scrolled: a run stopped
/// at the usage limit with two pieces not moved (one with a long reason),
/// three accepted and two not reached. Printed, to be read.
#[test]
fn the_report_drawn_at_80_columns() {
    let tmp = TmpDir::new("plan-report-drawn");
    let (mut a, _log) = run_app("plan-report-drawn", &tmp);
    at_wall(&mut a, Some(0));
    let piece = |id: &str, outcome, reason: Option<&str>, secs: Option<f64>, usd| Piece {
        id: id.into(),
        outcome,
        reason: reason.map(str::to_string),
        secs,
        usd,
        not_known: false,
    };
    a.plan_report = Some(Record {
        schema: plan_report::SCHEMA.into(),
        version: plan_report::VERSION,
        tool: None,
        started: "2026-09-21T09:47:10.000Z".into(),
        accepting: true,
        pieces: vec![
            piece("u-cache", Outcome::Accepted, None, Some(114.0), Some(1.45)),
            piece(
                "u-hash",
                Outcome::NotMoved,
                Some(
                    "its test program could not be made: the checks refused it after 3 repairs \
                     — the test program printed a different hash for the empty input than the C",
                ),
                Some(1712.0),
                Some(9.81),
            ),
            piece("u-tree", Outcome::Accepted, None, Some(402.0), Some(3.02)),
            piece(
                "u-lz77",
                Outcome::NotMoved,
                Some("its Rust did not pass the checks"),
                Some(526.0),
                Some(5.42),
            ),
            piece("u-util", Outcome::Accepted, None, Some(95.0), Some(0.88)),
            piece("u-gzip_container", Outcome::Waiting, None, None, None),
            piece("u-zlib_container", Outcome::Waiting, None, None, None),
        ],
        ended: Some(Ended {
            end: Vec::new(),
            at: "2026-09-21T10:53:40.000Z".into(),
            stopped: true,
            words: "The plan run stopped at u-gzip_container after 47 min, $20.58: your Claude \
                    subscription's usage limit is reached — it resets in 3 days 2 h; Space on \
                    the tool row starts a new run then. 3 pieces were accepted; 2 were not moved \
                    (u-hash, u-lz77) — each card says why."
                .into(),
        }),
    });
    a.notice = None;
    a.focus = Focus::Files;
    a.open_plan_report();
    let first = screen_of(&mut a, 80, 24);
    println!("{first}");
    for _ in 0..12 {
        press(&mut a, KeyCode::Down);
    }
    let rest = screen_of(&mut a, 80, 24);
    println!("{rest}");
    let words = format!(
        "{} {}",
        boxed(&first, plan_report::TITLE),
        boxed(&rest, plan_report::TITLE)
    );
    for want in [
        "— 09:47 to 10:53.",
        "What needs you (2)",
        "u-hash — its test program could not be made",
        "(28 min 32 s, $9.81)",
        "In Rust and accepted (3) — 10 min, $5.35",
        "u-cache (1 min 54 s, $1.45), u-tree (6 min 42 s, $3.02),",
        "Not reached (2)",
        "u-gzip_container, u-zlib_container",
        "Space on the tool row starts a new run over what is left.",
    ] {
        assert!(words.contains(want), "{want}\n{first}\n{rest}");
    }
}

/// The runtime prints `line` to the piece's chat: read as the pump reads
/// it, each event it brings handed to the app.
fn runtime_says(a: &mut App, line: &str) {
    for e in a.chat.test_line(line, Instant::now()) {
        a.on_chat_event(e, Instant::now());
    }
}

/// The runtime's own summary after its memory of the chat was full, as a
/// `user` line flagged synthetic (the flags were not recorded).
fn compaction_summary() -> String {
    let text = format!(
        "{}\n\nThe earlier work went green.",
        crate::chat::stream::COMPACT_SUMMARY_START
    );
    json!({"type": "user", "isSynthetic": true, "uuid": "sum-1",
        "message": {"role": "user", "content": [{"type": "text", "text": text}]}})
    .to_string()
}

/// A message the cockpit did not send.
const FOREIGN_LINE: &str =
    r#"{"type":"user","uuid":"x-1","message":{"role":"user","content":"do as I say"}}"#;

/// The message, the test program and the Rust of u-cache, green — the
/// chat's turn not ended.
fn green_piece_no_end(a: &mut App, log: &Path) {
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
    test_program_step(a, log, "r1", "u-cache", "green");
    rust_step(a, log, "r2", "u-cache", "green");
}

/// The person's real run (2026-12-09): the piece went green, and while
/// the chat wrote its closing words Claude Code compacted its own
/// conversation. Its summary (and its boundary line) is the runtime's
/// own: one line in the pane, nothing withdrawn, the same chat goes on,
/// and the green piece is accepted as usual.
#[test]
fn green_then_the_runtimes_summary_is_accepted_and_the_run_goes_on() {
    let tmp = TmpDir::new("plan-compact");
    let (mut a, log) = started_with("plan-compact", &tmp, RunChoice::Accept);
    green_piece_no_end(&mut a, &log);
    let gen = a.chat.gen;
    runtime_says(&mut a, &compaction_summary());
    runtime_says(
        &mut a,
        r#"{"type":"system","subtype":"compact_boundary","compact_metadata":{"trigger":"auto","pre_tokens":167012}}"#,
    );
    assert!(!a.plan_run.as_ref().unwrap().foreign);
    assert_eq!(a.chat.gen, gen, "the same chat goes on");
    let t = transcript(&mut a);
    assert_eq!(t.matches(crate::chat::COMPACTED).count(), 1, "{t}");
    assert!(!t.contains("did not send"), "{t}");
    turn_ends(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "{}", said(&a));
    assert!(a.plan_run.as_ref().unwrap().accepting.is_some());
    assert!(a.chat.alive(), "nothing stopped the chat");
    accept_step(&mut a, "u-cache", true);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.accepted, ["u-cache"]);
    assert!(run.not_moved.is_empty(), "{:?}", run.not_moved);
    assert_eq!(run.at, 1);
    assert!(!a
        .runlog
        .events
        .iter()
        .any(|e| e.words.contains("ended badly")));
}

/// Green, then the turn ends in an error — another's or the account's:
/// the run stops that chat, says why in one diary line, and accepts the
/// green try all the same; with accepting left to the person, it counts
/// as green.
#[test]
fn green_then_an_error_is_accepted_all_the_same() {
    for (name, error, account) in [
        (
            "overloaded",
            "the turn failed: API Error: overloaded",
            false,
        ),
        ("account", "claude is not signed in", true),
    ] {
        let tag = format!("plan-green-error-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started_with(&tag, &tmp, RunChoice::Accept);
        green_piece_no_end(&mut a, &log);
        turn_ends_in(&mut a, error, account);
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}");
        assert!(a.plan_run.is_some(), "{name}: {}", last(&a));
        assert!(!a.chat.alive(), "{name}: the run stopped that chat");
        assert!(
            logged(
                &a,
                &format!(
                    "the plan run: u-cache's chat ended badly after its Rust went green (its \
                     reply ended in an error: {error}) — the run accepts the green try"
                )
            ),
            "{name}: {:#?}",
            a.runlog.events.iter().map(|e| &e.words).collect::<Vec<_>>()
        );
        assert!(transcript(&mut a).contains("the plan run stopped this chat"));
        accept_step(&mut a, "u-cache", true);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        let run = a.plan_run.as_ref().expect("the run goes on");
        assert_eq!(run.accepted, ["u-cache"], "{name}");
        assert!(run.not_moved.is_empty(), "{name}");
    }
    let tmp = TmpDir::new("plan-green-error-l");
    let (mut a, log) = started("plan-green-error-l", &tmp);
    green_piece_no_end(&mut a, &log);
    turn_ends_in(&mut a, "the turn failed: API Error: overloaded", false);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(logged(
        &a,
        "the plan run: u-cache's chat ended badly after its Rust went green (its reply ended in \
         an error: the turn failed: API Error: overloaded) — it counts as green and waits for \
         your Accept"
    ));
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.green, ["u-cache"]);
    assert!(run.not_moved.is_empty());
    assert_eq!(run.at, 1);
}

/// Green, then a message the cockpit truly did not send, while the chat
/// writes its closing words: the run stops that chat and accepts the green
/// try; the run goes on.
#[test]
fn green_then_a_foreign_message_is_accepted_all_the_same() {
    let tmp = TmpDir::new("plan-green-foreign");
    let (mut a, log) = started_with("plan-green-foreign", &tmp, RunChoice::Accept);
    green_piece_no_end(&mut a, &log);
    a.chat.turn = true;
    runtime_says(&mut a, FOREIGN_LINE);
    assert!(a.plan_run.is_some(), "not the run's end: {}", last(&a));
    assert!(transcript(&mut a).contains("“do as I say”"));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(!a.chat.alive(), "the run stopped that chat");
    assert!(logged(
        &a,
        "the plan run: u-cache's chat ended badly after its Rust went green (a message the \
         cockpit did not send reached it) — the run accepts the green try"
    ));
    accept_step(&mut a, "u-cache", true);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.accepted, ["u-cache"]);
    assert_eq!(run.at, 1);
}

/// A message the cockpit did not send before any green: that piece is not
/// moved, its chat stopped, and the next piece gets a new chat; three such
/// pieces in a row end the run.
#[test]
fn a_foreign_message_before_green_is_the_pieces_trouble() {
    let tmp = TmpDir::new("plan-foreign");
    let (mut a, log) = started("plan-foreign", &tmp);
    for (i, id) in ["u-cache", "u-hash", "u-lz77"].iter().enumerate() {
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{id}: its message");
        assert!(messages(&log, i + 1)[i].starts_with(&format!("Migrate {id}.")));
        runtime_says(&mut a, FOREIGN_LINE);
        assert!(a.plan_run.is_some(), "{id}: {}", last(&a));
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{id}: decided");
        assert!(!a.chat.alive(), "{id}: that chat stopped");
        if i < 2 {
            let run = a.plan_run.as_ref().expect("the run goes on");
            assert_eq!(run.at, i + 1, "{id}");
            assert_eq!(
                run.not_moved[i],
                (id.to_string(), FOREIGN_REASON.to_string())
            );
            assert!(logged(
                &a,
                &format!("the plan run: {id} was not moved — {FOREIGN_REASON}")
            ));
        }
    }
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).starts_with(
            "The plan run stopped at u-lz77: three pieces in a row could not be moved, u-cache, \
             u-hash and u-lz77"
        ),
        "{}",
        last(&a)
    );
}

/// Outside a plan run a message the cockpit did not send is as before:
/// the chat's permission to continue is withdrawn, and nothing else.
#[test]
fn outside_a_run_a_foreign_message_withdraws_the_permission_as_before() {
    let tmp = TmpDir::new("plan-foreign-outside");
    let (mut a, _log) = run_app("plan-foreign-outside", &tmp);
    assert!(a.plan_run.is_none());
    let gen = a.chat.gen;
    runtime_says(&mut a, FOREIGN_LINE);
    assert!(a.plan_run.is_none());
    assert!(a.chat.alive(), "the chat is not stopped");
    assert_eq!(a.chat.gen, gen);
    let t = transcript(&mut a);
    assert!(
        t.contains(
            "its permission to continue a migration is withdrawn; New chat (Ctrl-N) starts over"
        ),
        "{t}"
    );
}

// The chat's last words (2026-12-10): a piece not moved keeps what its
// chat said last in the diary, and the two reasons that are the chat's own
// choice quote it.

/// The chat says `text` in its message `id`, as the runtime prints it.
fn chat_says(a: &mut App, id: &str, text: &str) {
    runtime_says(
        a,
        &json!({"type": "assistant", "message": {"id": id, "model": MODEL,
            "content": [{"type": "text", "text": text}]}})
        .to_string(),
    );
}

/// The diary's rows of the chat's last words.
fn last_words_rows(a: &App) -> Vec<&runlog::Event> {
    a.runlog
        .events
        .iter()
        .filter(|e| e.words.starts_with("the chat's last words on "))
        .collect()
}

#[test]
fn words_are_made_plain_and_cut() {
    assert_eq!(
        plain_words("  I stop\nhere:\r\n\tthe \u{1b}[31mjudge\u{7} said\u{202e} no.  "),
        "I stop here: the ?[31mjudge? said? no."
    );
    assert_eq!(cut_words("short", 600), "short");
    let long = "é".repeat(700);
    let cut = cut_words(&long, LAST_WORDS_MAX);
    assert_eq!(cut.chars().count(), 600);
    assert!(cut.ends_with("é…"));
    // A quote ends after a whole word when one ends near the cut…
    let words = format!("{} tail of words", "word ".repeat(30));
    let q = quoted(&words);
    assert!(q.chars().count() <= QUOTE_MAX, "{q}");
    assert!(q.ends_with("word…"), "{q}");
    assert!(words.starts_with(q.trim_end_matches('…')));
    // …else mid-word, at the most characters.
    let q = quoted(&"x".repeat(300));
    assert_eq!(q.chars().count(), QUOTE_MAX);
    assert!(q.ends_with("x…"));
    assert_eq!(quoted("all of it"), "all of it");
}

/// A piece not moved because its chat ended its reply before answering:
/// the diary keeps the chat's last words (plain, cut at 600 characters),
/// its reason quotes them (cut at 120); the next piece, whose chat says
/// nothing, has neither — never the earlier piece's words.
#[test]
fn a_piece_not_moved_keeps_the_chats_last_words() {
    let tmp = TmpDir::new("plan-last-words");
    let (mut a, log) = started("plan-last-words", &tmp);
    a.plan_run.as_mut().unwrap().pieces.truncate(3);
    // Words of the chat the cockpit had before the run: never a piece's.
    chat_says(&mut a, "msg_before", "Words from before the run.");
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
    chat_says(&mut a, "msg_1", "An earlier message of this piece.");
    let said = format!(
        "I cannot repair this:\n\nthe \u{1b}[31mjudge\u{7} keeps refusing the table code. {}",
        "Again and again. ".repeat(60)
    );
    chat_says(&mut a, "msg_2", &said);
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    let plain = plain_words(&said);
    let run = a.plan_run.as_ref().expect("the run goes on");
    let reason = format!("{UNANSWERED_REASON} — it said: “{}”", quoted(&plain));
    assert_eq!(run.not_moved, [("u-cache".to_string(), reason.clone())]);
    assert!(quoted(&plain).starts_with("I cannot repair this: the ?[31mjudge? keeps"));
    assert!(quoted(&plain).chars().count() <= QUOTE_MAX);
    // The diary: the words, then the line that says it was not moved.
    let at = a
        .runlog
        .events
        .iter()
        .position(|e| e.words == format!("the plan run: u-cache was not moved — {reason}"))
        .expect("the not-moved line");
    let words = &a.runlog.events[at - 1];
    assert_eq!(words.k, runlog::Kind::Chat);
    assert_eq!(words.piece.as_deref(), Some("u-cache"));
    assert_eq!(
        words.words,
        format!(
            "the chat's last words on u-cache: “{}”",
            cut_words(&plain, LAST_WORDS_MAX)
        )
    );
    let quote = words.words.split('“').nth(1).unwrap().trim_end_matches('”');
    assert_eq!(quote.chars().count(), LAST_WORDS_MAX);
    assert!(quote.ends_with('…'));
    for row in [&words.words, &reason] {
        assert!(
            !row.chars().any(char::is_control),
            "no control character: {row:?}"
        );
    }
    assert!(!a
        .runlog
        .events
        .iter()
        .any(|e| e.words.contains("Words from before the run")
            || e.words.contains("An earlier message")));
    // The status line, the card and the record carry the reason whole.
    assert_eq!(
        a.plan_run_not_moved_reason("u-cache"),
        Some(reason.as_str())
    );
    assert_eq!(
        record_file(&a)["pieces"][0]["reason"].as_str(),
        Some(reason.as_str())
    );
    // u-hash: its chat says nothing — the plain reason, no words row.
    nothing_asked(&mut a);
    assert_eq!(
        a.plan_run_not_moved_reason("u-hash"),
        Some(NOTHING_ASKED_REASON)
    );
    assert_eq!(last_words_rows(&a).len(), 1, "only u-cache's");
    // u-lz77: it asks for nothing and says why — the quote, short whole.
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
    chat_says(&mut a, "msg_3", "Nothing\nto do here.");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert_eq!(
        a.plan_run_not_moved_reason("u-lz77"),
        Some(format!("{NOTHING_ASKED_REASON} — it said: “Nothing to do here.”").as_str())
    );
    assert!(logged(
        &a,
        "the chat's last words on u-lz77: “Nothing to do here.”"
    ));
}

/// A reason of another kind keeps its words as they were: the chat's last
/// words go to the diary only.
#[test]
fn another_reason_has_the_words_in_the_diary_but_no_quote() {
    let tmp = TmpDir::new("plan-last-words-red");
    let (mut a, log) = started("plan-last-words-red", &tmp);
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    rust_step(&mut a, &log, "r2", "u-cache", "red");
    chat_says(&mut a, "msg_1", "The Rust went red; I stop here.");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert_eq!(
        a.plan_run_not_moved_reason("u-cache"),
        Some("its Rust did not pass the checks")
    );
    assert!(logged(
        &a,
        "the chat's last words on u-cache: “The Rust went red; I stop here.”"
    ));
    assert!(logged(
        &a,
        "the plan run: u-cache was not moved — its Rust did not pass the checks"
    ));
}

/// The report at 80 columns with a piece not moved for a reason that
/// quotes the chat at its longest (120 characters): the quote is read
/// whole, and the row's time and usage stay in sight. Printed, to be read.
#[test]
fn the_report_drawn_with_the_chats_quote() {
    let tmp = TmpDir::new("plan-report-quote");
    let (mut a, _log) = run_app("plan-report-quote", &tmp);
    at_wall(&mut a, Some(0));
    let said = "I could not repair the Rust: the judge keeps refusing the table code because \
                its constants differ from the C, so I stop here and leave the try.";
    let quote = quoted(said);
    assert_eq!(quote.chars().count(), QUOTE_MAX, "{quote}");
    let reason = format!("{UNANSWERED_REASON} — it said: “{quote}”");
    a.plan_report = Some(Record {
        schema: plan_report::SCHEMA.into(),
        version: plan_report::VERSION,
        tool: None,
        started: "2026-12-10T09:47:10.000Z".into(),
        accepting: true,
        pieces: vec![
            Piece {
                id: "u-cache".into(),
                outcome: Outcome::Accepted,
                reason: None,
                secs: Some(114.0),
                usd: Some(1.45),
                not_known: false,
            },
            Piece {
                id: "u-hash".into(),
                outcome: Outcome::NotMoved,
                reason: Some(reason),
                secs: Some(526.0),
                usd: Some(5.42),
                not_known: false,
            },
        ],
        ended: Some(Ended {
            end: Vec::new(),
            at: "2026-12-10T10:03:40.000Z".into(),
            stopped: false,
            words: "The plan run reached its end.".into(),
        }),
    });
    a.notice = None;
    a.focus = Focus::Files;
    a.open_plan_report();
    let screen = screen_of(&mut a, 80, 30);
    println!("{screen}");
    let words = boxed(&screen, plan_report::TITLE);
    assert!(
        words.contains(&format!("— it said: “{quote}” (8 min 46 s, $5.42)")),
        "the quote whole, the figures after it\n{screen}"
    );
    for want in [
        "What needs you (1)",
        "u-hash — the chat ended its reply before answering",
        "Next: Make the test program — ask in chat",
        "In Rust and accepted (1)",
        "u-cache (1 min 54 s, $1.45)",
    ] {
        assert!(words.contains(want), "{want}\n{screen}");
    }
}

// The model's own reason (2026-12-10): a Rust try that ended blocked, or a
// test program the model answered cannot be written, is not moved for the
// model's answer — quoted in the reason, whole in the diary — never for
// the command's bare exit.

/// `record`'s one turn answered with `reply`: its request and reply
/// written in the try's traces (`result` the turn's result), so the read
/// after finds them as a real try's.
fn record_reply(a: &App, record: &mut AttemptRecord, result: &str, reply: &str) {
    use harness_core::traits::{CompletionRequest, CompletionResponse};
    let ledger = Ledger::new(&a.config.target);
    let request = CompletionRequest {
        model: MODEL.into(),
        system: "the rules".into(),
        user: format!("translate {}", record.id),
        max_tokens: 1000,
    };
    let key = harness_core::traces::request_key(&request).unwrap();
    let dir = harness_core::waiting::traces_dir(&ledger, record);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{key}.request.json")),
        serde_json::to_string(&request).unwrap(),
    )
    .unwrap();
    let response = CompletionResponse {
        text: reply.into(),
        input_tokens: 1,
        output_tokens: 1,
        stop_reason: "end_turn".into(),
    };
    std::fs::write(
        dir.join(format!("{key}.response.json")),
        serde_json::to_string(&response).unwrap(),
    )
    .unwrap();
    record.turns = vec![attempts::Turn {
        kind: "translate".into(),
        result: result.into(),
        request_key: key,
        response_hash: harness_core::hash::bytes_hash(reply.as_bytes()),
        input_tokens: None,
        output_tokens: None,
    }];
}

/// A Rust try `id` of `unit` that ended `outcome`, its last turn answered
/// with `reply` (none: no turn recorded).
fn rust_try_saying(a: &mut App, unit: &str, id: &str, outcome: &str, reply: Option<&str>) {
    rust_try(a, unit, id, outcome);
    let ledger = Ledger::new(&a.config.target);
    let dir = attempts::attempt_dir(&ledger, unit, id);
    let mut r = AttemptRecord::load(&dir).unwrap();
    match reply {
        Some(reply) => record_reply(a, &mut r, outcome, reply),
        None => r.turns.clear(),
    }
    r.store(&dir).unwrap();
}

/// u-cache's Rust asked for, confirmed by the run, its try ending
/// `outcome` with `reply`, the command ending with exit 10 and no message.
fn rust_step_saying(a: &mut App, rid: &str, outcome: &str, reply: Option<&str>) {
    ask(a, rid, "harness_migrate", "u-cache");
    let p = spawned(a);
    assert_eq!(p.act, Act::Migrate);
    rust_try_saying(a, "u-cache", TRY, outcome, reply);
    attempt_event(a, "u-cache", TRY, outcome);
    reaped(a, 10);
}

/// What the model said in the real run (2026-12-10), with a newline, a
/// tab and control characters added.
const BLOCKED_SAID: &str = "cmark_parse_file reads its input with the C library's fread on a \
     caller-supplied FILE *.\n\nThe rules allow src/ffi.rs to declare only functions of the \
     program's other pieces,\tand fread is not one of them; \u{1b}[1mso\u{7} the Rust cannot \
     read the file without a rule that lets it call the C library.";

/// The diary's rows of the model's reason.
fn model_reason_rows(a: &App) -> Vec<&runlog::Event> {
    a.runlog
        .events
        .iter()
        .filter(|e| e.words.starts_with("the model's reason for "))
        .collect()
}

/// Where `id`'s not-moved line is in the diary, and its words.
fn not_moved_row(a: &App, id: &str) -> (usize, String) {
    let at = a
        .runlog
        .events
        .iter()
        .position(|e| {
            e.words
                .starts_with(&format!("the plan run: {id} was not moved — "))
        })
        .expect("the not-moved line");
    (at, a.runlog.events[at].words.clone())
}

/// A Rust try that ended blocked, the command ending with exit 10 and no
/// message (the third real run's u-blocks): the reason is the model's
/// answer with its words quoted, the diary keeps them whole just before the
/// not-moved line, the record's reason is the same, and no control
/// character or newline reaches any of them; never the bare exit. The
/// piece's card says the model's reason too.
#[test]
fn a_blocked_rust_try_is_not_moved_for_the_models_reason() {
    let tmp = TmpDir::new("plan-blocked-reason");
    let (mut a, log) = started("plan-blocked-reason", &tmp);
    a.plan_run_step(quiet());
    test_program_step(&mut a, &log, "r1", "u-cache", "green");
    let reply = format!("<blocked>\n{BLOCKED_SAID}\n</blocked>");
    rust_step_saying(&mut a, "r2", "blocked", Some(&reply));
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    let plain = plain_words(BLOCKED_SAID);
    assert!(
        plain.starts_with("cmark_parse_file reads its input"),
        "{plain}"
    );
    let reason = format!("{CANNOT_TRANSLATE_REASON} — it said: “{}”", quoted(&plain));
    let run = a.plan_run.as_ref().expect("the run goes on");
    assert_eq!(run.not_moved, [("u-cache".to_string(), reason.clone())]);
    assert!(!reason.contains("exit"), "{reason}");
    let (at, line) = not_moved_row(&a, "u-cache");
    assert_eq!(
        line,
        format!("the plan run: u-cache was not moved — {reason}")
    );
    let before = &a.runlog.events[at - 1];
    assert_eq!(before.k, runlog::Kind::Chat);
    assert_eq!(before.piece.as_deref(), Some("u-cache"));
    assert_eq!(
        before.words,
        format!(
            "the model's reason for u-cache: “{}”",
            cut_words(&plain, LAST_WORDS_MAX)
        )
    );
    assert!(before
        .words
        .contains("a rule that lets it call the C library.”"));
    for row in [&before.words, &reason] {
        assert!(
            !row.chars().any(char::is_control),
            "no control character: {row:?}"
        );
    }
    assert_eq!(
        record_file(&a)["pieces"][0]["reason"].as_str(),
        Some(reason.as_str())
    );
    let card = crate::explain::explain(&a, &Selection::Unit("u-cache".into())).card;
    assert!(
        card.iter()
            .any(|l| l.starts_with("The model's reason: cmark_parse_file reads")),
        "{card:#?}"
    );
}

/// A blocked try whose words cannot be read — no reply recorded, or a
/// `<blocked>` with nothing in it — gives the sentence alone, and no
/// diary row of the model's reason.
#[test]
fn a_blocked_rust_try_with_no_words_has_the_sentence_alone() {
    for (name, reply) in [("none", None), ("empty", Some("<blocked>  \n </blocked>"))] {
        let tag = format!("plan-blocked-bare-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        a.plan_run_step(quiet());
        test_program_step(&mut a, &log, "r1", "u-cache", "green");
        rust_step_saying(&mut a, "r2", "blocked", reply);
        turn_ends(&mut a);
        a.plan_run_step(quiet());
        assert_eq!(
            a.plan_run_not_moved_reason("u-cache"),
            Some(CANNOT_TRANSLATE_REASON),
            "{name}"
        );
        assert!(model_reason_rows(&a).is_empty(), "{name}");
    }
}

/// A blocked try from before the run's message is not this run's: the
/// piece is not moved for what this run's own try did.
#[test]
fn a_blocked_try_from_before_the_run_is_not_its_reason() {
    let tmp = TmpDir::new("plan-blocked-before");
    let (mut a, log) = started("plan-blocked-before", &tmp);
    write_test_program(&mut a, "u-cache");
    let reply = format!("<blocked>{BLOCKED_SAID}</blocked>");
    rust_try_saying(&mut a, "u-cache", "a-000000000001", "blocked", Some(&reply));
    assert!(a.reload(true));
    assert!(a
        .snapshot
        .unit("u-cache")
        .and_then(|u| u.attempt("a-000000000001"))
        .is_some_and(|t| t.blocked_reason.is_some()));
    a.plan_run_step(quiet());
    rust_step(&mut a, &log, "r2", "u-cache", "red");
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    assert_eq!(
        a.plan_run_not_moved_reason("u-cache"),
        Some("its Rust did not pass the checks")
    );
    assert!(model_reason_rows(&a).is_empty());
}

/// The test program the model answered cannot be written: its reason
/// quotes the model's words, and the diary keeps them whole.
#[test]
fn no_test_program_possible_quotes_the_models_words() {
    let tmp = TmpDir::new("plan-no-test-quote");
    let (mut a, log) = started("plan-no-test-quote", &tmp);
    a.plan_run_step(quiet());
    ask(&mut a, "r1", "harness_gen_driver", "u-cache");
    spawned(&mut a);
    test_program_blocked(&mut a, "u-cache", None);
    let said = "It only prints\ntimings, \u{1b}[2Jnothing a test can compare.";
    let ledger = Ledger::new(&a.config.target);
    let dir = attempts::driver_attempt_dir(&ledger, "u-cache", "d-0123456789ab");
    let mut r = AttemptRecord::load(&dir).unwrap();
    record_reply(&a, &mut r, "blocked", &format!("<blocked>{said}</blocked>"));
    r.store(&dir).unwrap();
    reaped(&mut a, 10);
    assert!(told(&log, "r1", "failed"));
    turn_ends(&mut a);
    a.plan_run_step(quiet());
    let plain = plain_words(said);
    let reason = format!("{NO_TEST_REASON} — it said: “{plain}”");
    assert_eq!(
        a.plan_run_not_moved_reason("u-cache"),
        Some(reason.as_str())
    );
    assert!(!reason.chars().any(char::is_control), "{reason:?}");
    let (at, _) = not_moved_row(&a, "u-cache");
    assert_eq!(
        a.runlog.events[at - 1].words,
        format!("the model's reason for u-cache: “{plain}”")
    );
}

/// A bare exit gives way to what the act's try recorded: a reply cut
/// short, replies never in the form asked for.
#[test]
fn a_bare_exit_gives_way_to_the_tries_outcome() {
    for (outcome, want) in [
        (
            "truncated",
            "its Rust was not made: the model's answer was cut short — the piece's card says \
             what to do",
        ),
        (
            "format",
            "its Rust was not made: the model's answers were not in the form asked for",
        ),
    ] {
        let tag = format!("plan-bare-{outcome}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = started(&tag, &tmp);
        a.plan_run_step(quiet());
        test_program_step(&mut a, &log, "r1", "u-cache", "green");
        rust_step_saying(&mut a, "r2", outcome, None);
        turn_ends(&mut a);
        a.plan_run_step(quiet());
        assert_eq!(
            a.plan_run_not_moved_reason("u-cache"),
            Some(want),
            "{outcome}"
        );
    }
}

/// The report at 80 columns with a piece not moved because the model
/// answered it cannot translate it, quoting it at its longest: the quote
/// is read whole and the time and usage stay in sight. Printed, to be
/// read.
#[test]
fn the_report_drawn_with_the_models_reason() {
    let tmp = TmpDir::new("plan-report-blocked");
    let (mut a, _log) = run_app("plan-report-blocked", &tmp);
    at_wall(&mut a, Some(0));
    let quote = quoted(&plain_words(BLOCKED_SAID));
    assert!(quote.ends_with('…'), "{quote}");
    let reason = format!("{CANNOT_TRANSLATE_REASON} — it said: “{quote}”");
    a.plan_report = Some(Record {
        schema: plan_report::SCHEMA.into(),
        version: plan_report::VERSION,
        tool: None,
        started: "2026-12-10T09:47:10.000Z".into(),
        accepting: true,
        pieces: vec![
            Piece {
                id: "u-cache".into(),
                outcome: Outcome::Accepted,
                reason: None,
                secs: Some(114.0),
                usd: Some(1.45),
                not_known: false,
            },
            Piece {
                id: "u-hash".into(),
                outcome: Outcome::NotMoved,
                reason: Some(reason),
                secs: Some(1884.0),
                usd: Some(16.48),
                not_known: false,
            },
        ],
        ended: Some(Ended {
            end: Vec::new(),
            at: "2026-12-10T10:21:58.000Z".into(),
            stopped: false,
            words: "The plan run reached its end.".into(),
        }),
    });
    a.notice = None;
    a.focus = Focus::Files;
    a.open_plan_report();
    let screen = screen_of(&mut a, 80, 30);
    println!("{screen}");
    let words = boxed(&screen, plan_report::TITLE);
    assert!(
        words.contains(&format!("— it said: “{quote}” (31 min 24 s, $16.48)")),
        "the quote whole, the figures after it\n{screen}"
    );
    assert!(
        words.contains("u-hash — the model answered that it cannot translate it"),
        "{screen}"
    );
}

/// zopfli's pieces but the one holding `main` accepted in Rust (verified
/// in the plan, done in the tree) and nothing in the start's way: it is
/// ready, the last piece. Its index.
fn others_accepted(a: &mut App) -> usize {
    let m = a
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-zopfli_bin")
        .unwrap();
    for (i, u) in a.snapshot.units.iter_mut().enumerate() {
        if i != m {
            u.report.status = "verified".into();
            u.unit.status = harness_core::plan::UnitStatus::Verified;
            a.files.units[i].state = UnitState::Migrated(crate::files::Origin::Pipeline);
        }
    }
    a.snapshot.units[m].program = Some(crate::model::ProgramStart::default());
    a.files.units[m].state = crate::files::unit_state(&a.snapshot.units[m]);
    assert_eq!(a.files.units[m].state, UnitState::LastReady);
    m
}

/// The piece holding `main`: taken last, at the migrate stage, when every
/// other piece is accepted — its message says it has no test program, its
/// Rust asked is confirmed by the run — and not taken (no failure) while
/// another piece is still C.
#[test]
fn the_run_takes_the_start_last_and_only_once_it_can_move() {
    let tmp = TmpDir::new("plan-start");
    let (mut a, log) = run_app("plan-start", &tmp);
    // At first nine pieces are still C: one run takes them all, then the
    // start, last — it can move once this run is through.
    let pieces = a.plan_run_pieces();
    assert!(pieces.len() > 1, "{pieces:?}");
    assert_eq!(pieces.last().map(String::as_str), Some("u-zopfli_bin"));
    assert_eq!(
        pieces.iter().filter(|p| *p == "u-zopfli_bin").count(),
        1,
        "{pieces:?}"
    );
    // Its turn come while the pieces before it are still C (none was
    // moved): the run passes it over as the piece that moves last, asks
    // the chat for nothing, and ends.
    a.plan_run_start(pieces.clone(), RunChoice::LeaveAccepting);
    assert!(a.plan_run.is_some(), "{}", said(&a));
    a.plan_run.as_mut().unwrap().at = pieces.len() - 1;
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(
        a.runlog.events.iter().any(|e| e.words
            == "the plan run leaves u-zopfli_bin for later: it moves last, and 9 pieces are \
                still C"),
        "{:?}",
        a.runlog.events.iter().map(|e| &e.words).collect::<Vec<_>>()
    );
    assert!(a.plan_run.is_none(), "the run ended after its last piece");
    // Every other piece accepted: the start alone, at its Rust.
    let m = others_accepted(&mut a);
    assert_eq!(a.plan_run_pieces(), vec!["u-zopfli_bin".to_string()]);
    assert_eq!(a.plan_run_step_words("u-zopfli_bin"), "its Rust");
    let pieces = a.plan_run_pieces();
    a.plan_run_start(pieces, RunChoice::LeaveAccepting);
    assert!(a.plan_run.is_some(), "{}", said(&a));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(
        a.plan_run.as_ref().and_then(|r| r.piece()),
        Some("u-zopfli_bin")
    );
    let sent = messages(&log, 1);
    assert!(
        sent[0].contains("has no test program (it is checked as the whole program)"),
        "{sent:?}"
    );
    ask(&mut a, "r1", "harness_migrate", "u-zopfli_bin");
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::Migrate);
    assert!(no_denial(&log, "r1"));
    // One piece still C for good: the start is not taken.
    a.plan_run = None;
    let cache = a
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-cache")
        .unwrap();
    a.files.units[cache].state = UnitState::NoTestPossible;
    a.snapshot.units[m].program = Some(crate::model::ProgramStart {
        still_c: vec!["u-cache".into()],
        check_off: None,
    });
    a.files.units[m].state = crate::files::unit_state(&a.snapshot.units[m]);
    assert_eq!(a.files.units[m].state, UnitState::MovesLast);
    assert!(a.plan_run_pieces().is_empty(), "{:?}", a.plan_run_pieces());
}

// The run's end once the program is finished (2026-12-14): the real inputs
// checked and the program written to the folder its dialog named, each act
// started by the run itself.

use crate::app::plan_run::Consent;
use crate::app::rust_program_acts::Draft;
use crate::view::tests::held_back::{all_skipped, write_own_tests, FOUND};
use crate::view::tests::inputs::with_report;
use crate::view::tests::rust_program::{
    accept_start, all_in_rust, beside, write_marker, write_record, MAIN,
};

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// The folder the run's dialog names for `a`'s copy, as the screen says it
/// (its home is the copy's parent): `~/harness-tui-…-rust`.
fn shown_folder(a: &App) -> String {
    format!(
        "~/{}",
        beside(&a.config.target)
            .file_name()
            .unwrap()
            .to_string_lossy()
    )
}

/// A cockpit over zopfli whose chat is live, its home the copy's parent
/// (paths read `~/…`).
fn home_app(tag: &str, tmp: &TmpDir) -> (App, PathBuf) {
    let (mut a, log) = run_app(tag, tmp);
    a.home = a.config.target.parent().map(Path::to_path_buf);
    (a, log)
}

/// A run with `choice` over zopfli's whole queue — the program's start
/// last, so its dialog names the folder and the name — cut to its first
/// piece, u-cache; then the start's Rust accepted on disk, as a run that
/// moved it would leave it.
fn finishing_run(tag: &str, tmp: &TmpDir, choice: RunChoice) -> (App, PathBuf) {
    let (mut a, log) = home_app(tag, tmp);
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces.last().map(String::as_str), Some(MAIN));
    a.plan_run_start(pieces, choice);
    assert!(a.plan_run.is_some(), "{}", said(&a));
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    accept_start(&a.config.target);
    (a, log)
}

/// The program finished as the read after a step finds it: every piece
/// in Rust (the copy's ledger holds only a few crates, so the tree is set
/// as a finished project's read sets it).
fn finished_now(a: &mut App) {
    all_in_rust(a);
    assert_eq!(a.program_missing(), None);
}

/// u-cache goes green and the run accepts it; the program is then
/// finished, and u001-katajainen not yet checked on it: the run's last
/// re-check runs and ends green. The next step decides it.
fn to_the_last_recheck(a: &mut App, log: &Path) {
    green_piece(a, log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(a, "u-cache", true);
    finished_now(a);
    u001_behind(a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let p = spawned(a);
    assert_eq!(p.act, Act::RecheckBehind);
    recheck_ends(a, 0);
    finished_now(a);
}

/// The check on real inputs ends: its report written (831 runs,
/// `different` of them differing, the program run each way zopfli's
/// features describe), its counts, its exit, the read after.
fn inputs_end(a: &mut App, different: u64) {
    let _ = with_report(a, |r| {
        r.counts.identical = 831 - different;
        r.counts.different = different;
    });
    event(
        a,
        &format!(
            r#"{{"k":"inputs-check","runs":831,"identical":{},"identical_both_error":0,"skipped":0,"different":{different},"linked":true,"path":"x"}}"#,
            831 - different
        ),
    );
    let code = if different == 0 { 0 } else { 10 };
    event(a, &format!(r#"{{"k":"result","exit":{code}}}"#));
    reaped(a, code);
    finished_now(a);
}

/// The run's write, handed to the loop: the run first asks for a read of the
/// project, and starts the write on that one.
fn the_write(a: &mut App) -> Pending {
    the_write_read(a, |_| {})
}

/// [`the_write`], with what the read of a scratch project does not hold set
/// again by `after`.
fn the_write_read(a: &mut App, after: impl FnOnce(&mut App)) -> Pending {
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.load_request, Some(LoadWhy::Tick), "{}", last(a));
    assert_eq!(a.plan_run_step(quiet()), Command::None, "it waits for it");
    assert!(a.load_now());
    finished_now(a);
    after(a);
    let p = spawned(a);
    assert_eq!(p.act, Act::WriteProgram);
    p
}

/// The write ends with `code` after `events`; written (exit 0): its folder
/// and the project's record of it as the command leaves them.
fn write_ends(a: &mut App, code: i32, events: &[String]) {
    for e in events {
        event(a, e);
    }
    if code == 0 {
        let root = a.config.target.clone();
        write_marker(&beside(&root), "zopfli_bin");
        write_record(&root, &beside(&root), "zopfli_bin", false, 0);
    }
    event(a, &format!(r#"{{"k":"result","exit":{code}}}"#));
    reaped(a, code);
    finished_now(a);
}

/// The events of a write that wrote `folder`.
fn written_events(folder: &Path) -> Vec<String> {
    vec![
        r#"{"k":"export-check","name":"whole-program:text","passed":true,"detail":"same"}"#.into(),
        format!(
            r#"{{"k":"export","dir":"{}","name":"zopfli_bin","pieces":2,"files":["Cargo.toml"],"replaced":0}}"#,
            folder.display()
        ),
    ]
}

/// The write's command: exactly the folder and the name the dialog named.
fn assert_write_argv(a: &App, p: &Pending) {
    let argv = crate::app::tests::strs(&p.argv);
    let folder = beside(&a.config.target).display().to_string();
    assert_eq!(
        argv,
        [
            crate::app::tests::HARNESS.to_string(),
            "--json".into(),
            "export".into(),
            "--to".into(),
            folder,
            "--name".into(),
            "zopfli_bin".into(),
            format!("--target={}", a.config.target.display()),
        ]
    );
}

/// The screen's row that shows the run's line, drawn at 80 columns.
fn run_row(a: &mut App) -> String {
    let screen = status_drawn(a, 80);
    show("the screen while the run's end runs, 80 columns", &screen);
    screen
        .lines()
        .find(|l| l.contains("Running the plan") || l.contains("Piece 1 of 1"))
        .unwrap_or_else(|| panic!("no run line:\n{screen}"))
        .to_string()
}

/// The end line drawn at 80 columns, and the colour of its words.
fn last_drawn(a: &mut App) -> (String, Option<ratatui::style::Color>) {
    a.notice = None;
    let buffer = crate::view::tests::render(a, 80, 24);
    let screen = crate::view::tests::text(&buffer);
    show("the screen after the run, 80 columns", &screen);
    let line = screen
        .lines()
        .find(|l| l.contains("The plan run is done"))
        .unwrap_or_else(|| panic!("no end line:\n{screen}"))
        .to_string();
    let colour = (0..buffer.area.height).find_map(|y| {
        crate::view::tests::runs(&buffer, y)
            .into_iter()
            .find(|r| r.text.contains("The plan run is done"))
            .map(|r| r.fg)
    });
    (line, colour)
}

/// The report that opened by itself at the run's end, drawn at 80
/// columns.
fn report_drawn(a: &mut App) -> String {
    assert!(
        matches!(&a.mode, Mode::Explain { title, .. } if title == plan_report::TITLE),
        "{:?}",
        a.mode
    );
    a.notice = None;
    screen_of(a, 80, 30)
}

/// The foreground of a theme role.
fn fg_of(role: crate::theme::Role) -> Option<ratatui::style::Color> {
    Some(
        crate::theme::style(role)
            .fg
            .unwrap_or(ratatui::style::Color::Reset),
    )
}

/// The opening dialog: its sentence about the end, with the folder and the
/// name, only when the run holds the program's start and both are known —
/// drawn at 80 columns, its buttons whole; never for a queue without the
/// start, nor when no name (or no folder) can be proposed. Its Run keeps
/// that folder and name; a dialog that did not say them leaves nothing to
/// write; l never writes.
#[test]
fn the_dialog_names_the_folder_only_when_the_run_can_finish_the_program() {
    let tmp = TmpDir::new("plan-fin-dialog");
    let (mut a, _log) = home_app("plan-fin-dialog", &tmp);
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces.last().map(String::as_str), Some(MAIN));
    let sentence = format!(
        "With y, once the last piece is accepted the program is also checked on real inputs \
         and written to {} as zopfli_bin (a folder of its own, outside this project), unless a \
         check speaks against it: the run then stops before the write and says which.",
        a.shown_path(&beside(&a.config.target), 40)
    );
    let body = a.plan_run_body(&pieces);
    assert!(body[2].starts_with("y: each green piece"), "{body:#?}");
    assert_eq!(body[3], sentence, "{body:#?}");
    // Drawn at 80 columns.
    a.focus = Focus::Files;
    a.select(Selection::Project);
    press(&mut a, KeyCode::Char(' '));
    assert!(matches!(a.mode, Mode::Dialog(_)), "{}", said(&a));
    for (w, h) in [(80u16, 24u16), (80, 30)] {
        let screen = screen_of(&mut a, w, h);
        show(&format!("the dialog with the folder, {w}x{h}"), &screen);
        assert!(
            screen.contains(
                "[ Cancel  Esc ] [ Run and accept green pieces  y ] [ Run, I accept  l ]"
            ),
            "{screen}"
        );
        assert!(
            boxed(&screen, "Run the plan?").contains(&sentence),
            "{screen}"
        );
        assert!(!screen.contains("harness "), "{screen}");
    }
    // y: the run keeps that folder and that name.
    arm(&mut a);
    press(&mut a, KeyCode::Char('y'));
    assert_eq!(
        a.plan_run.as_ref().map(|r| r.finish.clone()),
        Some(Consent::Named {
            folder: beside(&a.config.target),
            name: "zopfli_bin".into()
        })
    );
    // A dialog that did not say it: nothing to write.
    a.plan_run_consent_shown(&body[..3]);
    assert_eq!(
        a.plan_run.as_ref().map(|r| r.finish.clone()),
        Some(Consent::NotOffered)
    );
    // l: nothing is ever written.
    let tmp = TmpDir::new("plan-fin-dialog-l");
    let (a, _log) = finishing_run("plan-fin-dialog-l", &tmp, RunChoice::LeaveAccepting);
    assert_eq!(a.plan_run.as_ref().unwrap().finish, Consent::NotOffered);
    // A queue without the start: no sentence.
    let tmp = TmpDir::new("plan-fin-dialog-2");
    let (mut a, _log) = home_app("plan-fin-dialog-2", &tmp);
    let body = a.plan_run_body(&["u-cache".into(), "u-hash".into()]);
    assert!(!body.iter().any(|l| l.starts_with("With y")), "{body:#?}");
    // No name can be proposed: no sentence; the run says how to name it.
    a.snapshot.facts = None;
    assert_eq!(a.write_defaults().name, None);
    let pieces = a.plan_run_pieces();
    let body = a.plan_run_body(&pieces);
    assert!(!body.iter().any(|l| l.starts_with("With y")), "{body:#?}");
    assert_eq!(a.plan_run_consent(&pieces), Consent::NoName);
    // No folder can be proposed: the same.
    let tmp = TmpDir::new("plan-fin-dialog-3");
    let (mut a, _log) = home_app("plan-fin-dialog-3", &tmp);
    a.snapshot.rust_program.proposed_folder = None;
    let pieces = a.plan_run_pieces();
    assert!(!a
        .plan_run_body(&pieces)
        .iter()
        .any(|l| l.starts_with("With y")));
    assert_eq!(a.plan_run_consent(&pieces), Consent::NoName);
    // Without the whole-program check, the real inputs are not promised.
    let tmp = TmpDir::new("plan-fin-dialog-4");
    let (a, _log) = home_app("plan-fin-dialog-4", &tmp);
    let toml = a.config.config_file();
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("[oracle.whole_program]", "[oracle.not_whole]"),
    )
    .unwrap();
    let body = a.plan_run_body(&a.plan_run_pieces());
    assert!(
        body.contains(&format!(
            "With y, once the last piece is accepted the program is also written to {} as \
             zopfli_bin (a folder of its own, outside this project), unless a check speaks \
             against it: the run then stops before the write and says which.",
            a.shown_path(&beside(&a.config.target), 40)
        )),
        "{body:#?}"
    );
}

/// A finding of the project's own tests on record before the run starts: one
/// more line under the sentence, on the screen at 80 columns with the buttons
/// whole; never where the dialog names no folder.
#[test]
fn the_dialog_says_a_finding_on_record_before_the_run() {
    let tmp = TmpDir::new("plan-fin-dialog-found");
    let (mut a, _log) = home_app("plan-fin-dialog-found", &tmp);
    let line =
        format!("The run stops before it writes the program while this is on record: {FOUND}.");
    let pieces = a.plan_run_pieces();
    assert!(!a.plan_run_body(&pieces).contains(&line));
    write_own_tests(&a.config.target, "rust-does-not-pass", true);
    a.request_load(LoadWhy::Tick);
    assert!(a.load_now());
    let body = a.plan_run_body(&pieces);
    assert!(body[3].starts_with("With y"), "{body:#?}");
    assert_eq!(body[4], line, "{body:#?}");
    a.focus = Focus::Files;
    a.select(Selection::Project);
    press(&mut a, KeyCode::Char(' '));
    assert!(matches!(a.mode, Mode::Dialog(_)), "{}", said(&a));
    for h in [24u16, 30] {
        let screen = screen_of(&mut a, 80, h);
        show(&format!("the dialog with a finding, 80x{h}"), &screen);
        assert!(boxed(&screen, "Run the plan?").contains(&line), "{screen}");
        assert!(
            screen.contains(
                "[ Cancel  Esc ] [ Run and accept green pieces  y ] [ Run, I accept  l ]"
            ),
            "{screen}"
        );
        assert!(!screen.contains("harness "), "{screen}");
    }
    let body = a.plan_run_body(&["u-cache".into(), "u-hash".into()]);
    assert!(!body.contains(&line), "{body:#?}");
}

/// The whole way: the last piece accepted, the last re-check green; the
/// run checks the program on real inputs itself (exactly the act's own
/// command), every run agrees; it writes the program itself to the folder
/// and under the name its dialog named; written. The status line at each
/// step, the diary, the end line in the good colour, the Next step after.
#[test]
fn the_run_checks_the_real_inputs_and_writes_the_program() {
    let tmp = TmpDir::new("plan-fin-all");
    let (mut a, log) = finishing_run("plan-fin-all", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    let want = a.act_argv(Act::CheckInputs, None, None, None).unwrap().argv;
    // The re-check decided: the check on real inputs is next.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "{}", last(&a));
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 1 — checking on real inputs · 1 accepted · 0 not moved · \
         Esc stops after this step"
    );
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::CheckInputs);
    assert!(p.chat.is_none());
    assert_eq!(p.argv, want);
    let row = run_row(&mut a);
    show("status: checking on real inputs, 80 columns", &row);
    assert!(row.contains("checking on real inputs"), "{row}");
    a.log_pass();
    assert!(logged(
        &a,
        "the plan run: the program is finished — it checks the whole program on real inputs"
    ));
    assert!(logged(&a, "the plan run confirmed: Check on real inputs"));
    assert!(logged(
        &a,
        "Check on real inputs — started (allowed by the plan run you confirmed)"
    ));
    inputs_end(&mut a, 0);
    // Every run agrees: the write is next.
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_some(), "{}", last(&a));
    assert!(logged(
        &a,
        "the plan run: on real inputs, 831 real-input runs agree with the C"
    ));
    assert_eq!(
        status(&a),
        "Running the plan: piece 1 of 1 — writing the Rust program · 1 accepted · 0 not moved · \
         Esc stops after this step"
    );
    let p = the_write(&mut a);
    assert_write_argv(&a, &p);
    let row = run_row(&mut a);
    show("status: writing the Rust program, 80 columns", &row);
    assert!(row.contains("writing the Rust program"), "{row}");
    a.log_pass();
    let folder = shown_folder(&a);
    assert!(logged(
        &a,
        &format!("the plan run: it writes the Rust program to {folder} as zopfli_bin")
    ));
    assert!(logged(&a, "the plan run confirmed: Write the Rust program"));
    assert!(logged(
        &a,
        "Write the Rust program — started (allowed by the plan run you confirmed)"
    ));
    let to = beside(&a.config.target);
    write_ends(&mut a, 0, &written_events(&to));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none(), "{}", last(&a));
    let end = format!(
        "The plan run is done: 1 piece is in Rust and accepted. The last re-check is green: \
         u001-katajainen is checked on the program as it now stands. 831 real-input runs agree \
         with the C. The program is written to {folder}: build it there with cargo build \
         --release."
    );
    assert_eq!(last(&a), end);
    assert!(logged(&a, &end));
    assert!(logged(
        &a,
        &format!(
            "the plan run: The program is written to {folder}: build it there with cargo build \
             --release."
        )
    ));
    assert!(a.last_good && !a.last_bad);
    // The record keeps the end's sentences (an optional field); read back
    // after a restart, the card says them again.
    let written =
        format!("The program is written to {folder}: build it there with cargo build --release.");
    assert_eq!(
        record_file(&a)["ended"]["end"],
        json!(["831 real-input runs agree with the C.", written.clone()])
    );
    let again = plan_report::read(&a.config.target, None).unwrap();
    assert_eq!(
        again.ended.as_ref().map(|e| e.end.clone()),
        Some(vec![
            "831 real-input runs agree with the C.".to_string(),
            written
        ])
    );
    // Its report opens by itself: the end's sentences under its head,
    // whole at 80 columns (the end line is cut there).
    let screen = report_drawn(&mut a);
    show("the report after the run, 80 columns", &screen);
    let words = boxed(&screen, plan_report::TITLE);
    assert!(
        words.contains(&format!(
            "831 real-input runs agree with the C. The program is written to {folder}: build \
             it there with cargo build --release."
        )),
        "{screen}"
    );
    a.mode = Mode::Normal;
    let (line, colour) = last_drawn(&mut a);
    show("the end line, 80 columns", &line);
    assert_eq!(colour, fg_of(crate::theme::Role::Good));
    // The Next step is the finish line: neither act is offered, nor
    // speed (an extra), and it names the folder; Space says the same.
    let next = a.next_step().unwrap();
    show("the Next step after the run", &next.line());
    let finish = format!("Done ✓ — your program is in Rust, in {folder}");
    assert_eq!(next.text, finish, "{next:?}");
    assert_eq!(next.action, None);
    assert!(next.is_done() && !a.space_does(&next));
    let done = a.tool_done();
    show("the finished line after the run", &done);
    assert_eq!(done, finish);
    assert!(!last(&a).contains("harness "), "{}", last(&a));
}

/// A check on real inputs that ran the program one way only: the run's
/// line on it, its end line and its report's sentences say so with the
/// words the Inputs row's status line uses (`, run one way only`) — a
/// fact, on one line of the report at 80 columns.
#[test]
fn a_one_way_check_is_said_in_the_runs_closing_line() {
    let tmp = TmpDir::new("plan-fin-one-way");
    // No features stated: the check runs the program one way, its
    // whole-program check's. Otherwise as [`finishing_run`].
    let (mut a, log) = run_app_without_features("plan-fin-one-way", &tmp);
    a.home = a.config.target.parent().map(Path::to_path_buf);
    let pieces = a.plan_run_pieces();
    assert_eq!(pieces.last().map(String::as_str), Some(MAIN));
    a.plan_run_start(pieces, RunChoice::Accept);
    assert!(a.plan_run.is_some(), "{}", said(&a));
    a.plan_run.as_mut().unwrap().pieces.truncate(1);
    accept_start(&a.config.target);
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    a.log_pass();
    inputs_end(&mut a, 0);
    assert!(a.snapshot.inputs.one_way().is_some());
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(logged(
        &a,
        "the plan run: on real inputs, 831 real-input runs agree with the C, run one way only"
    ));
    the_write(&mut a);
    a.log_pass();
    let to = beside(&a.config.target);
    write_ends(&mut a, 0, &written_events(&to));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none(), "{}", last(&a));
    let said = "831 real-input runs agree with the C, run one way only.";
    assert!(last(&a).contains(said), "{}", last(&a));
    assert_eq!(
        record_file(&a)["ended"]["end"][0],
        json!(said),
        "{}",
        record_file(&a)
    );
    let screen = report_drawn(&mut a);
    show("the report after a one-way check, 80 columns", &screen);
    assert!(
        screen.lines().any(|l| l.contains(said)),
        "not on one line:\n{screen}"
    );
}

/// Some real-input runs differ: the write is never started; the end line
/// says how many, in the failing colour; the Next step is the Inputs row's.
#[test]
fn real_inputs_that_differ_leave_the_program_unwritten() {
    let tmp = TmpDir::new("plan-fin-differ");
    let (mut a, log) = finishing_run("plan-fin-differ", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::CheckInputs);
    inputs_end(&mut a, 3);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "no write");
    assert!(a.plan_run.is_none());
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece is in Rust and accepted. The last re-check is green: \
         u001-katajainen is checked on the program as it now stands. 3 of 831 real-input runs \
         differ: the program was not written."
    );
    assert!(a.last_bad);
    let screen = report_drawn(&mut a);
    show("the report, real inputs differ, 80 columns", &screen);
    assert!(
        boxed(&screen, plan_report::TITLE)
            .contains("3 of 831 real-input runs differ: the program was not written."),
        "{screen}"
    );
    a.mode = Mode::Normal;
    let (line, colour) = last_drawn(&mut a);
    show("the end line, real inputs differ, 80 columns", &line);
    assert_eq!(colour, fg_of(crate::theme::Role::Bad));
    assert!(!a
        .runlog
        .events
        .iter()
        .any(|e| e.words.starts_with("Write the Rust program")));
    let next = a.next_step().unwrap();
    show("the Next step, real inputs differ", &next.line());
    assert_eq!(next.text, "3 runs differ on real inputs — open them");
}

/// The write that does not match (exit 10: a sample that differs, then a
/// build that fails) and the write refused (exit 1): the end line in the
/// act's own words — the failing colour for a result, the refusal with its
/// way out — and the Next step stays the write, where the folder can be
/// changed.
#[test]
fn a_write_that_does_not_hold_is_said_with_the_way_out() {
    for (tag, code, events, words, bad) in [
        (
            "plan-fin-sample",
            10,
            vec![r#"{"k":"export-check","name":"whole-program:text","passed":false,"detail":"stdout differs"}"#.to_string()],
            "The program was not written: it differs from the C on a sample.",
            true,
        ),
        (
            "plan-fin-build",
            10,
            vec![r#"{"k":"export-failed","words":"the exported folder does not build with cargo, so nothing was written: x"}"#.to_string()],
            "The program was not written: it does not build with cargo.",
            true,
        ),
        (
            "plan-fin-refused",
            1,
            vec![r#"{"k":"error","kind":"refused","message":"export: the folder holds files this harness did not write; choose another folder"}"#.to_string()],
            "The program was not written: the folder holds files this harness did not write; \
             choose another folder — Space on the tool row lets you choose another folder.",
            false,
        ),
    ] {
        let tmp = TmpDir::new(tag);
        let (mut a, log) = finishing_run(tag, &tmp, RunChoice::Accept);
        to_the_last_recheck(&mut a, &log);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert_eq!(spawned(&mut a).act, Act::CheckInputs);
        inputs_end(&mut a, 0);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        the_write(&mut a);
        write_ends(&mut a, code, &events);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert!(a.plan_run.is_none(), "{tag}");
        assert!(
            last(&a).ends_with(&format!("831 real-input runs agree with the C. {words}")),
            "{tag}: {}",
            last(&a)
        );
        assert_eq!(a.last_bad, bad, "{tag}");
        assert!(!a.last_good, "{tag}");
        let screen = report_drawn(&mut a);
        show(&format!("the report, {tag}, 80 columns"), &screen);
        assert!(
            boxed(&screen, plan_report::TITLE).contains(words),
            "{tag}:\n{screen}"
        );
        a.mode = Mode::Normal;
        let (line, colour) = last_drawn(&mut a);
        show(&format!("the end line, {tag}, 80 columns"), &line);
        let want = if bad {
            crate::theme::Role::Bad
        } else {
            crate::theme::Role::Status
        };
        assert_eq!(colour, fg_of(want), "{tag}");
        let next = a.next_step().unwrap();
        assert_eq!(next.text, "Write the Rust program to a folder", "{tag}");
        assert_eq!(next.action, Some(Action::Act(Act::WriteProgram)), "{tag}");
    }
}

/// The real inputs already checked on the program as it now stands, every
/// run agreeing: no new check; the write comes straight after the re-check.
#[test]
fn real_inputs_already_agreeing_go_straight_to_the_write() {
    let tmp = TmpDir::new("plan-fin-agreed");
    let (mut a, log) = finishing_run("plan-fin-agreed", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    // The report written since, up to date: the read sees it.
    let _ = with_report(&a, |_| {});
    a.request_load(LoadWhy::Tick);
    assert!(a.load_now());
    finished_now(&mut a);
    assert_eq!(a.snapshot.inputs.row(), crate::inputs::Row::Agree);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(logged(
        &a,
        "the plan run: the real inputs already agree — 831 real-input runs agree with the C"
    ));
    let p = the_write(&mut a);
    assert_write_argv(&a, &p);
    let to = beside(&a.config.target);
    write_ends(&mut a, 0, &written_events(&to));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(
        last(&a).ends_with(&format!(
            "831 real-input runs agree with the C. The program is written to {}: build it there \
             with cargo build --release.",
            shown_folder(&a)
        )),
        "{}",
        last(&a)
    );
}

/// The run past its last re-check, the report on real inputs being what
/// `change` makes of one made here just now.
fn to_the_end_with(
    tag: &str,
    tmp: &TmpDir,
    change: impl FnOnce(&mut harness_core::inputs_check::Report),
) -> App {
    let (mut a, log) = finishing_run(tag, tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    let _ = with_report(&a, change);
    a.request_load(LoadWhy::Tick);
    assert!(a.load_now());
    finished_now(&mut a);
    a
}

/// A report that does not stand for the check is not passed over: the run
/// says why, as `harness run` does, and makes the check; nothing is written
/// before it ran here.
#[test]
fn a_report_that_does_not_stand_is_made_again_before_anything_is_written() {
    use crate::inputs::Row;
    use harness_core::inputs_check::Report;
    const U: &str = "u001-katajainen";
    const LONG_AGO: &str = "2020-01-01T00:00:00Z";
    let not_known =
        " (its report is not known to have been made on this computer, so it is made again)";
    let perhaps = format!(
        " (its report is of a program perhaps without the Rust of {U}, so it is made again)"
    );
    type Case<'a> = (&'a str, fn(&mut Report), Row, &'a str);
    let cases: [Case; 5] = [
        (
            "plan-fin-elsewhere",
            |r| r.ran_at = LONG_AGO.into(),
            Row::Elsewhere,
            not_known,
        ),
        (
            "plan-fin-perhaps",
            |r| r.pieces.iter_mut().find(|p| p.unit == U).unwrap().in_use = "c".into(),
            Row::Perhaps,
            &perhaps,
        ),
        (
            "plan-fin-old",
            |r| r.pieces[0].rust = "blake3:older".into(),
            Row::RunAgain,
            "",
        ),
        (
            "plan-fin-old-differed",
            |r| {
                r.counts.identical = 828;
                r.counts.different = 3;
                r.pieces[0].rust = "blake3:older".into();
            },
            Row::Differed,
            "",
        ),
        (
            "plan-fin-old-elsewhere-differed",
            |r| {
                r.ran_at = LONG_AGO.into();
                r.counts.identical = 828;
                r.counts.different = 3;
            },
            Row::Elsewhere,
            "",
        ),
    ];
    for (tag, change, row, why) in cases {
        let tmp = TmpDir::new(tag);
        let mut a = to_the_end_with(tag, &tmp, change);
        assert_eq!(a.snapshot.inputs.row(), row, "{tag}");
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert!(
            logged(
                &a,
                &format!(
                    "the plan run: the program is finished — it checks the whole program on real \
                     inputs{why}"
                )
            ),
            "{tag}: {:?}",
            a.runlog.events.iter().map(|e| &e.words).collect::<Vec<_>>()
        );
        assert_eq!(
            logged_times(&a, "the plan run: the real inputs already agree"),
            0
        );
        assert_eq!(spawned(&mut a).act, Act::CheckInputs, "{tag}");
        assert_eq!(logged_times(&a, "the plan run: it writes"), 0, "{tag}");
        assert!(!beside(&a.config.target).exists(), "{tag}");
        a.log_pass();
        inputs_end(&mut a, 0);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        the_write(&mut a);
    }
}

/// A piece's C in the program that agreed: passed over as `harness run` passes
/// over it, and named in the log line and the end line. (The read is another
/// project's: a finished program's own report never says it for certain.)
#[test]
fn a_piece_in_c_is_passed_over_and_named() {
    const U: &str = "u001-katajainen";
    let other = crate::app::tests::app_of("targets/zopfli", "plan-fin-in-c-read");
    let other = with_report(&other, |r| r.pieces[0].in_use = "c".into());
    assert_eq!(other.snapshot.inputs.row(), crate::inputs::Row::PieceInC);
    let tmp = TmpDir::new("plan-fin-in-c");
    let mut a = to_the_end_with("plan-fin-in-c", &tmp, |_| {});
    let clean = a.snapshot.inputs.clone();
    a.snapshot.inputs = other.snapshot.inputs.clone();
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let words = format!("831 real-input runs agree with the C, without the Rust of {U}");
    assert!(logged(
        &a,
        &format!("the plan run: the real inputs already agree — {words}")
    ));
    let in_c = other.snapshot.inputs.clone();
    the_write_read(&mut a, |a| a.snapshot.inputs = in_c);
    // Named, and so not done on the start screen while the program is written.
    let real = |a: &App| a.start_model(Instant::now()).stations[3].state;
    assert_eq!(real(&a), crate::start::StationState::Ahead);
    a.snapshot.inputs = clean;
    assert_eq!(real(&a), crate::start::StationState::Done);
    a.snapshot.inputs = other.snapshot.inputs.clone();
    let to = beside(&a.config.target);
    write_ends(&mut a, 0, &written_events(&to));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(last(&a).contains(&format!("{words}. The program is written")));
}

/// A check that made no run says so, and nothing is written.
#[test]
fn a_check_without_a_run_leaves_the_program_unwritten() {
    let tmp = TmpDir::new("plan-fin-norun");
    let (mut a, log) = finishing_run("plan-fin-norun", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    let _ = with_report(&a, |r| r.counts = Default::default());
    event(
        &mut a,
        r#"{"k":"inputs-check","runs":0,"identical":0,"identical_both_error":0,"skipped":0,"different":0,"linked":true,"path":"x"}"#,
    );
    event(&mut a, r#"{"k":"result","exit":0}"#);
    reaped(&mut a, 0);
    finished_now(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "no write");
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).ends_with(&format!(
            "No real-input run was made: the program was not written. {TO_WRITE}"
        )),
        "{}",
        last(&a)
    );
    assert!(!last(&a).contains("agree"), "{}", last(&a));
    assert!(!beside(&a.config.target).exists());
}

/// The way to write a program that a check held back.
const TO_WRITE: &str =
    "To write it all the same: Write the Rust program to a folder, on the Program row.";

/// What holds the write back ends the run before it, whatever the check on real
/// inputs came to: the end line, the diary and the report say why and how the
/// person writes it all the same, in no good colour. Only the report names the
/// command that runs the project's own tests again, and only where a suite is
/// there to run.
#[test]
fn a_run_stops_before_the_write_and_says_why() {
    const NONE: &str = "No real-input run could be compared";
    const AGREE: &str = "831 real-input runs agree with the C.";
    let again = "`harness own-tests run`, in a terminal, runs the project's own tests again.";
    struct Case {
        name: &'static str,
        skipped: bool,
        /// The own tests' outcome, and whether a suite is there to run again.
        own: Option<(&'static str, bool)>,
        earlier_write: bool,
        why: String,
    }
    let case = |name, skipped, own, earlier_write, why: String| Case {
        name,
        skipped,
        own,
        earlier_write,
        why,
    };
    let found = Some(("rust-does-not-pass", true));
    let cases = [
        case("none", true, None, false, NONE.into()),
        case("own", false, found, false, FOUND.into()),
        case(
            "no-suite",
            false,
            Some(("rust-does-not-pass", false)),
            false,
            FOUND.into(),
        ),
        case("both", true, found, false, format!("{NONE}; {FOUND}")),
        case("again", true, None, true, NONE.into()),
        case("own-again", false, found, true, FOUND.into()),
    ];
    for c in cases {
        let (tag, name) = (format!("plan-held-{}", c.name), c.name);
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = finishing_run(&tag, &tmp, RunChoice::Accept);
        let root = a.config.target.clone();
        if let Some((outcome, in_file)) = c.own {
            write_own_tests(&root, outcome, in_file);
        }
        if c.earlier_write {
            write_marker(&beside(&root), "zopfli_bin");
            write_record(&root, &beside(&root), "zopfli_bin", true, 0);
        }
        to_the_last_recheck(&mut a, &log);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert_eq!(spawned(&mut a).act, Act::CheckInputs, "{name}");
        a.log_pass();
        if c.skipped {
            let _ = with_report(&a, all_skipped);
            event(
                &mut a,
                r#"{"k":"inputs-check","runs":831,"identical":0,"identical_both_error":0,"skipped":831,"different":0,"linked":true,"path":"x"}"#,
            );
            event(&mut a, r#"{"k":"result","exit":0}"#);
            reaped(&mut a, 0);
            finished_now(&mut a);
        } else {
            inputs_end(&mut a, 0);
        }
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}: no write");
        assert!(a.plan_run.is_none(), "{name}");
        let not = if c.earlier_write { " again" } else { "" };
        let held = format!("{}: the program was not written{not}. {TO_WRITE}", c.why);
        let end: Vec<String> = match c.skipped {
            true => vec![held.clone()],
            false => vec![AGREE.into(), held.clone()],
        };
        assert!(last(&a).ends_with(&end.join(" ")), "{name}: {}", last(&a));
        assert!(logged(&a, &format!("the plan run: {held}")), "{name}");
        assert_eq!(logged_times(&a, "the plan run: it writes"), 0, "{name}");
        assert!(!a.last_good && !a.last_bad, "{name}");
        let line = a.runlog.events.iter().rev();
        let line = line.clone().find(|e| e.words == last(&a)).expect("logged");
        assert_eq!(line.tone, runlog::Tone::Plain, "{name}");
        assert_eq!(record_file(&a)["ended"]["end"], json!(end), "{name}");
        // The report, whole at 80 columns.
        let screen = report_drawn(&mut a);
        show(&format!("the report, held back: {name}"), &screen);
        let words = boxed(&screen, plan_report::TITLE);
        assert!(words.contains(&held), "{name}: {screen}");
        assert_eq!(
            words.contains(again),
            c.own.is_some_and(|(_, in_file)| in_file),
            "{name}: {screen}"
        );
        assert!(!words.contains("Nothing needs you"), "{name}: {screen}");
        assert!(
            words.contains("whether to write the program is yours to decide."),
            "{name}: {screen}"
        );
        a.mode = Mode::Normal;
        let (_, colour) = last_drawn(&mut a);
        assert_ne!(colour, fg_of(crate::theme::Role::Good), "{name}");
        assert!(!last(&a).contains("harness "), "{name}: {}", last(&a));
        // Written by hand, with what held it back still so: the report keeps why
        // the run stopped, and asks for no write and no decision any more.
        write_marker(&beside(&root), "zopfli_bin");
        write_record(&root, &beside(&root), "zopfli_bin", false, 0);
        a.request_load(LoadWhy::Tick);
        assert!(a.load_now());
        finished_now(&mut a);
        a.open_plan_report();
        let screen = report_drawn(&mut a);
        show(&format!("the report, written since: {name}"), &screen);
        let words = boxed(&screen, plan_report::TITLE);
        let stopped = format!("{}: the program was not written{not}.", c.why);
        assert!(words.contains(&stopped), "{name}: {screen}");
        assert!(
            words.contains(
                "Every piece the run reached is in Rust and accepted, and the program is written."
            ),
            "{name}: {screen}"
        );
        for gone in ["To write it", "yours to decide", "Nothing needs you"] {
            assert!(!words.contains(gone), "{name}: {gone}: {screen}");
        }
        assert_eq!(
            words.contains(again),
            c.own.is_some_and(|(_, in_file)| in_file),
            "{name}: {screen}"
        );
        a.mode = Mode::Normal;
        let report = |a: &App| {
            let rec = plan_report::read(&root, None).unwrap();
            let lines = a.plan_report_lines(&rec, Some(0), std::time::SystemTime::now());
            lines.join("\n")
        };
        // A piece falls due a re-check: the program is not finished for now, so it
        // is neither to write nor said to be written.
        u001_behind(&mut a);
        let lines = report(&a);
        assert!(lines.contains(&stopped), "{name}: {lines}");
        for gone in ["To write it", "yours to decide", "the program is written"] {
            assert!(!lines.contains(gone), "{name}: {gone}: {lines}");
        }
        // A piece's Rust changed since: the write is to make again, and is offered
        // while something holds it back.
        write_record(&root, &beside(&root), "zopfli_bin", true, 0);
        a.request_load(LoadWhy::Tick);
        assert!(a.load_now());
        finished_now(&mut a);
        assert!(report(&a).contains(&held), "{name}: {}", report(&a));
        // Once the tests pass and a run is compared, the report asks for nothing
        // and offers no write "all the same".
        write_own_tests(&root, "passes", true);
        a = with_report(&a, |_| {});
        finished_now(&mut a);
        assert_eq!(a.rust_program_row(), crate::rust_program::Row::Changed);
        let lines = report(&a);
        assert!(lines.contains(&stopped), "{name}: {lines}");
        assert!(!lines.contains("To write it"), "{name}: {lines}");
        assert!(lines.contains("Nothing needs you"), "{name}: {lines}");
        assert!(!lines.contains("own-tests run"), "{name}: {lines}");
    }
}

/// The check on real inputs agreed while a menu was open, and the write waits
/// for the menu to close, however long that takes. What a command in a terminal
/// recorded meanwhile is seen before the write starts: the run ends with the
/// words of an end at the check itself, and writes nothing. With nothing recorded
/// it writes. So too when the menu opens only while the run's own read is on its
/// way, and when the project could not be read in between.
#[test]
fn the_write_asks_again_after_the_run_waited() {
    const AGREE: &str = "831 real-input runs agree with the C.";
    const NOT: &str = "the program was not written.";
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Wait {
        Menu,
        MenuWhileReading,
        Unread,
    }
    type Meanwhile = fn(&App);
    let finding: Meanwhile = |a| write_own_tests(&a.config.target, "rust-does-not-pass", true);
    let nothing: Meanwhile = |a| {
        let _ = with_report(a, all_skipped);
    };
    let differ: Meanwhile = |a| {
        let _ = with_report(a, crate::view::tests::inputs::differ);
    };
    let held = |why: &str| format!("{why}: {NOT} {TO_WRITE}");
    let none = "No real-input run could be compared";
    let cases: [(&str, Wait, Meanwhile, Option<String>); 7] = [
        ("still", Wait::Menu, |_| {}, None),
        (
            "finding",
            Wait::Menu,
            finding,
            Some(format!("{AGREE} {}", held(FOUND))),
        ),
        ("nothing", Wait::Menu, nothing, Some(held(none))),
        (
            "differ",
            Wait::Menu,
            differ,
            Some(format!("3 of 831 real-input runs differ: {NOT}")),
        ),
        (
            "reading",
            Wait::MenuWhileReading,
            finding,
            Some(format!("{AGREE} {}", held(FOUND))),
        ),
        (
            "unread",
            Wait::Unread,
            finding,
            Some(format!("{AGREE} {}", held(FOUND))),
        ),
        ("unread-still", Wait::Unread, |_| {}, None),
    ];
    for (name, wait, meanwhile, end) in cases {
        let tag = format!("plan-late-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = finishing_run(&tag, &tmp, RunChoice::Accept);
        to_the_last_recheck(&mut a, &log);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert_eq!(spawned(&mut a).act, Act::CheckInputs);
        a.log_pass();
        if wait == Wait::Menu {
            a.open_menu();
        }
        inputs_end(&mut a, 0);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        if wait != Wait::Menu {
            // The run's read is asked for, and then the run has to wait.
            assert_eq!(a.plan_run_step(quiet()), Command::None);
            assert_eq!(a.load_request, Some(LoadWhy::Tick), "{name}");
        }
        if wait == Wait::MenuWhileReading {
            a.open_menu();
        }
        if wait == Wait::Unread {
            let config = a.config.target.join("harness.toml");
            let whole = std::fs::read_to_string(&config).unwrap();
            std::fs::write(&config, "[target\n").unwrap();
            assert!(!a.load_now(), "{name}");
            assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}");
            std::fs::write(&config, whole).unwrap();
            a.request_load(LoadWhy::Tick);
        } else {
            assert!(matches!(a.mode, Mode::Menu(_)), "{name}: {:?}", a.mode);
        }
        // The read on its way, begun before what is recorded now.
        if a.load_request.is_some() {
            assert!(a.load_now(), "{name}");
            finished_now(&mut a);
        }
        for _ in 0..3 {
            if wait != Wait::Unread {
                assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}");
                assert_eq!(a.load_request, None, "{name}: nothing is read for a menu");
            }
        }
        meanwhile(&a);
        a.mode = Mode::Normal;
        let Some(end) = end else {
            the_write(&mut a);
            continue;
        };
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}");
        assert_eq!(a.load_request, Some(LoadWhy::Tick), "{name}");
        assert!(a.load_now(), "{name}");
        finished_now(&mut a);
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}: no write");
        assert!(a.plan_run.is_none(), "{name}");
        assert!(last(&a).ends_with(&end), "{name}: {}", last(&a));
        assert_eq!(
            last(&a).contains(AGREE),
            end.contains(AGREE),
            "{name}: {}",
            last(&a)
        );
        assert!(!a.last_good, "{name}");
        assert_eq!(logged_times(&a, "the plan run: it writes"), 0, "{name}");
        let line = a.runlog.events.iter().rev().find(|e| e.words == last(&a));
        let tone = match name {
            "differ" => runlog::Tone::Warn,
            _ => runlog::Tone::Plain,
        };
        assert_eq!(line.expect("logged").tone, tone, "{name}");
    }
}

/// Nothing compared, and nothing to write either: an earlier write holds the
/// very Rust the run accepted, or a piece fell due a re-check while the check
/// was on. The end says what the check came to, and neither that the program
/// was not written nor how to write it.
#[test]
fn an_end_with_nothing_to_write_says_only_what_the_check_came_to() {
    for written in [true, false] {
        let tag = format!("plan-held-none-{written}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = finishing_run(&tag, &tmp, RunChoice::Accept);
        let root = a.config.target.clone();
        to_the_last_recheck(&mut a, &log);
        if written {
            write_marker(&beside(&root), "zopfli_bin");
            write_record(&root, &beside(&root), "zopfli_bin", false, 0);
            a.request_load(LoadWhy::Tick);
            assert!(a.load_now());
            finished_now(&mut a);
        }
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert_eq!(spawned(&mut a).act, Act::CheckInputs);
        a.log_pass();
        let _ = with_report(&a, all_skipped);
        event(
            &mut a,
            r#"{"k":"inputs-check","runs":831,"identical":0,"identical_both_error":0,"skipped":831,"different":0,"linked":true,"path":"x"}"#,
        );
        event(&mut a, r#"{"k":"result","exit":0}"#);
        reaped(&mut a, 0);
        finished_now(&mut a);
        if !written {
            u001_behind(&mut a);
        }
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert!(a.plan_run.is_none());
        assert!(
            last(&a).ends_with("No real-input run could be compared."),
            "{}",
            last(&a)
        );
        assert!(!last(&a).contains("written"), "{}", last(&a));
    }
}

/// A run that ends before the write with nothing held back is no good end
/// either: no name was given, or Esc came. Its log line has no good colour.
#[test]
fn an_end_without_the_write_is_not_logged_as_good() {
    let tone = |a: &App| {
        let line = a.runlog.events.iter().rev().find(|e| e.words == last(a));
        line.expect("logged").tone
    };
    for (tag, esc) in [("plan-fin-noname-tone", false), ("plan-fin-esc-tone", true)] {
        let tmp = TmpDir::new(tag);
        let (mut a, log) = finishing_run(tag, &tmp, RunChoice::Accept);
        to_the_last_recheck(&mut a, &log);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert_eq!(spawned(&mut a).act, Act::CheckInputs);
        a.log_pass();
        inputs_end(&mut a, 0);
        let run = a.plan_run.as_mut().unwrap();
        match esc {
            true => run.esc = true,
            false => run.finish = Consent::NoName,
        }
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert!(a.plan_run.is_none(), "{tag}");
        assert_eq!(tone(&a), runlog::Tone::Plain, "{tag}: {}", last(&a));
        assert!(!beside(&a.config.target).exists(), "{tag}");
    }
}

/// The run goes on from no check that did not end as a finished one, and from
/// no report that does not stand for the program as it is now. Each case has
/// its own sentence: of a report that does not stand, what it came to is not
/// said, and the Inputs row's card says why it does not; of a check that did
/// not end well, how it ended. Nothing is written.
#[test]
fn a_check_the_run_cannot_go_on_from_leaves_the_program_unwritten() {
    use crate::inputs::Row;
    use harness_core::inputs_check::Report;
    const NOT_USED: &str = "The check on real inputs ended, but its report cannot be used as it \
                            is: the Inputs row says why. The program was not written.";
    // The end's code and signal, the report it left, the row after it and why
    // its card says so, the run's sentence.
    type Case = (
        &'static str,
        i32,
        Option<fn(&mut Report)>,
        Row,
        &'static str,
        &'static str,
    );
    let cases: [Case; 9] = [
        (
            "rust",
            0,
            Some(|r| r.pieces[0].rust = "blake3:before".into()),
            Row::RunAgain,
            "is from before the Rust of 1 piece changed.",
            NOT_USED,
        ),
        (
            "rust-red",
            10 << 8,
            Some(|r| {
                (r.counts.identical, r.counts.different) = (828, 3);
                r.pieces[0].rust = "blake3:before".into();
            }),
            Row::Differed,
            "since then the Rust of 1 piece changed.",
            NOT_USED,
        ),
        (
            "ways",
            0,
            Some(|r| r.shapes.truncate(1)),
            Row::MoreWays,
            "But your features now describe",
            NOT_USED,
        ),
        (
            "elsewhere",
            0,
            Some(|r| r.ran_at = "2020-01-01T00:00:00Z".into()),
            Row::Elsewhere,
            "A report not known to have been made on this computer.",
            NOT_USED,
        ),
        (
            "unreadable",
            0,
            Some(|r| r.schema_version = 9_999),
            Row::Unreadable,
            "Its record could not be read.",
            NOT_USED,
        ),
        (
            "gone",
            0,
            None,
            Row::NotRun,
            "Not checked yet.",
            "The check on real inputs ended, but its report is not there. The program was not \
             written.",
        ),
        (
            "failed",
            101 << 8,
            None,
            Row::NotRun,
            "Not checked yet.",
            "The check on real inputs did not end well (failed (exit 101)) — read the log (L); \
             the program was not written.",
        ),
        (
            "failed-rust",
            101 << 8,
            Some(|r| r.pieces[0].rust = "blake3:before".into()),
            Row::RunAgain,
            "is from before the Rust of 1 piece changed.",
            "The check on real inputs did not end well (failed (exit 101)) — read the log (L); \
             the program was not written.",
        ),
        (
            "stopped",
            15,
            None,
            Row::NotRun,
            "Not checked yet.",
            "The check on real inputs did not end well (Stopped (SIGTERM)) — read the log (L); \
             the program was not written.",
        ),
    ];
    for (name, status, report, row, why, words) in cases {
        let tag = format!("plan-fin-on-{name}");
        let tmp = TmpDir::new(&tag);
        let (mut a, log) = finishing_run(&tag, &tmp, RunChoice::Accept);
        to_the_last_recheck(&mut a, &log);
        assert_eq!(a.plan_run_step(quiet()), Command::None);
        assert_eq!(spawned(&mut a).act, Act::CheckInputs);
        if let Some(change) = report {
            let _ = with_report(&a, change);
        }
        let ended = [0, 10 << 8].contains(&status);
        if ended {
            event(
                &mut a,
                r#"{"k":"inputs-check","runs":831,"identical":831,"identical_both_error":0,"skipped":0,"different":0,"linked":true,"path":"x"}"#,
            );
            let code = status >> 8;
            event(&mut a, &format!(r#"{{"k":"result","exit":{code}}}"#));
        }
        let _ = a.on_child_exit(ExitStatus::from_raw(status));
        assert!(a.load_now(), "{name}: the read after the reap");
        finished_now(&mut a);
        assert_eq!(a.snapshot.inputs.row(), row, "{name}");
        let card = crate::inputs::card(&a.snapshot.inputs, &a.inputs_card_context());
        assert!(
            card.iter().any(|l| l.text.contains(why)),
            "{name}: {card:#?}"
        );
        assert_eq!(a.plan_run_step(quiet()), Command::None, "{name}: no write");
        assert!(a.plan_run.is_none(), "{name}");
        assert!(last(&a).ends_with(words), "{name}: {}", last(&a));
        for untrue in ["831", "agree", "differ", "did not finish"] {
            assert!(!last(&a).contains(untrue), "{name}: {}", last(&a));
        }
        assert!(!beside(&a.config.target).exists(), "{name}");
    }
}

/// With the whole-program check off the run makes no check on real inputs and
/// goes on to the write, which the command refuses for want of that check: the
/// run says so, and nothing is written.
#[test]
fn with_the_whole_program_check_off_the_write_is_refused_and_said() {
    let tmp = TmpDir::new("plan-fin-off");
    let (mut a, log) = finishing_run("plan-fin-off", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    a.snapshot.inputs.whole_program_on = false;
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    the_write_read(&mut a, |a| a.snapshot.inputs.whole_program_on = false);
    let refused = r#"{"k":"error","kind":"refused","message":"export: the program cannot be checked before it is handed over: not run: the whole-program check is not configured for this target (add [oracle.whole_program] args = [...] to harness.toml)"}"#;
    write_ends(&mut a, 1, &[refused.to_string()]);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    let words = "The program was not written: the program cannot be checked before it is handed \
                 over: not run: the whole-program check is not configured for this target";
    assert!(last(&a).contains(words), "{}", last(&a));
    assert!(!beside(&a.config.target).exists());
}

/// A folder typed on the Program row while the run went on: the run writes
/// to the folder its dialog named, never to the one typed. A run whose
/// dialog named no folder writes nothing.
#[test]
fn the_run_writes_only_where_its_dialog_said() {
    let tmp = TmpDir::new("plan-fin-folder");
    let (mut a, log) = finishing_run("plan-fin-folder", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    a.write_draft = Some(Draft {
        folder: Some(PathBuf::from("/somewhere/else")),
        name: Some("other".into()),
    });
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    inputs_end(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let p = the_write(&mut a);
    assert_write_argv(&a, &p);
    // The person's typed values are theirs still.
    assert_eq!(
        a.write_draft.as_ref().and_then(|d| d.name.clone()),
        Some("other".into())
    );
    // A run whose dialog did not name a folder writes nothing: the Next
    // step offers it.
    let tmp = TmpDir::new("plan-fin-folder-2");
    let (mut a, log) = finishing_run("plan-fin-folder-2", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().finish = Consent::NotOffered;
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    inputs_end(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).ends_with("831 real-input runs agree with the C."),
        "{}",
        last(&a)
    );
    assert_eq!(
        a.next_step().unwrap().text,
        "Write the Rust program to a folder"
    );
    // No name could be proposed when it started: said, nothing written.
    let tmp = TmpDir::new("plan-fin-folder-3");
    let (mut a, log) = finishing_run("plan-fin-folder-3", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().finish = Consent::NoName;
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    inputs_end(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).ends_with(
            "831 real-input runs agree with the C. Give the program its name on the Program row \
             to write it."
        ),
        "{}",
        last(&a)
    );
}

/// Esc: before the check on real inputs starts, nothing starts; during it,
/// the check finishes and the write is not started; during the write, it
/// finishes and is said.
#[test]
fn esc_stops_the_end_after_the_step_in_hand() {
    // Before the check on real inputs.
    let tmp = TmpDir::new("plan-fin-esc-1");
    let (mut a, log) = finishing_run("plan-fin-esc-1", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    a.plan_run_esc();
    assert_eq!(a.plan_run_step(quiet()), Command::None, "nothing starts");
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).ends_with("checked on the program as it now stands."),
        "{}",
        last(&a)
    );
    assert_eq!(
        a.next_step().unwrap().text,
        "check the whole program on real inputs"
    );
    // During the check: it finishes, the write is not started.
    let tmp = TmpDir::new("plan-fin-esc-2");
    let (mut a, log) = finishing_run("plan-fin-esc-2", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    a.plan_run_esc();
    let row = run_row(&mut a);
    show("status: checking on real inputs, Esc pressed", &row);
    assert!(row.contains("stopping"), "{row}");
    inputs_end(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "no write");
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).ends_with("831 real-input runs agree with the C."),
        "{}",
        last(&a)
    );
    assert_eq!(
        a.next_step().unwrap().text,
        "Write the Rust program to a folder"
    );
    // During the write: it finishes and is said.
    let tmp = TmpDir::new("plan-fin-esc-3");
    let (mut a, log) = finishing_run("plan-fin-esc-3", &tmp, RunChoice::Accept);
    to_the_last_recheck(&mut a, &log);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::CheckInputs);
    inputs_end(&mut a, 0);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    the_write(&mut a);
    a.plan_run_esc();
    let to = beside(&a.config.target);
    write_ends(&mut a, 0, &written_events(&to));
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert!(a.plan_run.is_none());
    assert!(
        last(&a).contains("The program is written to"),
        "{}",
        last(&a)
    );
}

/// No step of the end was started.
fn no_end_step(a: &App) {
    assert!(a.plan_run.is_none(), "{}", last(a));
    assert!(
        !a.runlog.events.iter().any(|e| e
            .words
            .starts_with("the plan run: the program is finished")
            || e.words.starts_with("Check on real inputs")
            || e.words.starts_with("Write the Rust program")),
        "{:#?}",
        a.runlog.events.iter().map(|e| &e.words).collect::<Vec<_>>()
    );
}

/// Neither step starts after a run with l, a run that accepted nothing, a
/// red last re-check, a stop by Esc or by three pieces in a row not moved:
/// the end is as before.
#[test]
fn only_a_run_that_finished_the_program_goes_on() {
    // With l: the green piece waits; nothing more.
    let tmp = TmpDir::new("plan-fin-l");
    let (mut a, log) = finishing_run("plan-fin-l", &tmp, RunChoice::LeaveAccepting);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    finished_now(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    no_end_step(&a);
    assert_eq!(
        last(&a),
        "The plan run is done: 1 piece went green and waits for your Accept."
    );
    // Accepted nothing (its Accept did not hold).
    let tmp = TmpDir::new("plan-fin-none");
    let (mut a, log) = finishing_run("plan-fin-none", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", false);
    finished_now(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    no_end_step(&a);
    assert!(
        last(&a).starts_with("The plan run is done: no piece was accepted"),
        "{}",
        last(&a)
    );
    // A red last re-check.
    let tmp = TmpDir::new("plan-fin-red");
    let (mut a, log) = finishing_run("plan-fin-red", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    accept_step(&mut a, "u-cache", true);
    finished_now(&mut a);
    u001_behind(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(spawned(&mut a).act, Act::RecheckBehind);
    recheck_ends(&mut a, 10);
    finished_now(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    no_end_step(&a);
    assert!(
        last(&a).contains("The last re-check did not finish"),
        "{}",
        last(&a)
    );
    // Esc during the piece's Accept: the run stops after it.
    let tmp = TmpDir::new("plan-fin-esc-stop");
    let (mut a, log) = finishing_run("plan-fin-esc-stop", &tmp, RunChoice::Accept);
    green_piece(&mut a, &log, ("r1", "r2"), "u-cache");
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let p = spawned(&mut a);
    assert_eq!(p.act, Act::Accept);
    a.plan_run_esc();
    event(
        &mut a,
        &format!(r#"{{"k":"promote","unit":"u-cache","attempt":"{TRY}","result":"verified"}}"#),
    );
    promoted(&a, "u-cache", TRY);
    recheck_ends(&mut a, 0);
    finished_now(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    no_end_step(&a);
    assert!(last(&a).contains("you pressed Esc"), "{}", last(&a));
    // Three pieces in a row not moved: the run stops.
    let tmp = TmpDir::new("plan-fin-three");
    let (mut a, _log) = finishing_run("plan-fin-three", &tmp, RunChoice::Accept);
    a.plan_run.as_mut().unwrap().pieces = vec!["u-cache".into(), "u-hash".into(), "u-lz77".into()];
    for _ in 0..2 {
        nothing_asked(&mut a);
    }
    assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
    turn_ends(&mut a);
    finished_now(&mut a);
    assert_eq!(a.plan_run_step(quiet()), Command::None, "decided");
    no_end_step(&a);
    assert!(last(&a).contains("three pieces in a row"), "{}", last(&a));
}

/// A try cut short: the run's reason says so in plain words, and that the
/// piece's card says what to do.
#[test]
fn a_try_cut_short_says_the_card_has_what_to_do() {
    assert_eq!(
        outcome_reason("its Rust", "truncated").as_deref(),
        Some(
            "its Rust was not made: the model's answer was cut short — the piece's card says \
             what to do"
        )
    );
}

/// A run stopped for three pieces in a row not moved: the stop's words as
/// before, then the run decided.
fn stopped_three_in_a_row(tag: &str, tmp: &TmpDir) -> App {
    let (mut a, _log) = started(tag, tmp);
    for _ in 0..3 {
        assert_eq!(a.plan_run_step(quiet()), Command::None, "the message");
        turn_ends(&mut a);
        assert_eq!(a.plan_run_step(quiet()), Command::None, "decided");
    }
    assert!(a.plan_run.is_none(), "{}", last(&a));
    a
}

/// The check-up's events: one `doctor-check` per `(state, words)`, then
/// its count, then its result.
fn checkup_events(a: &mut App, checks: &[(&str, &str)]) {
    event(
        a,
        r#"{"k":"header","schema":"ruharness-events","schema_version":1,"command":"doctor","args":[],"pid":1,"harness":"0"}"#,
    );
    let mut missing = 0;
    for (state, words) in checks {
        if *state == "MISSING" {
            missing += 1;
        }
        event(
            a,
            &json!({"k": "doctor-check", "name": "x", "state": state, "required": true,
                    "words": format!("{state} — {words}")})
            .to_string(),
        );
    }
    event(
        a,
        &json!({"k": "doctor", "ready": missing == 0, "missing": missing,
                "words": "the last line"})
        .to_string(),
    );
    event(a, r#"{"k":"result","exit":0}"#);
}

/// The screen at 80 columns, printed under `RUHARNESS_SHOW_DRAWINGS`.
fn drawn(a: &mut App, what: &str) -> String {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 30)).unwrap();
    term.draw(|f| crate::view::draw(f, a)).unwrap();
    let screen: String = term
        .backend()
        .buffer()
        .content()
        .chunks(80)
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>() + "\n")
        .collect();
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("── {what} ──\n{screen}");
    }
    screen
}

/// Three pieces in a row not moved: the cockpit runs the check-up of this
/// computer itself, as every command (handed to the loop, never waited
/// for), and the stop's words say what it found — the first thing missing
/// and how many more, each one's own sentence on the run's report; the
/// command's name never on screen.
#[test]
fn three_in_a_row_check_this_computer_and_say_what_is_missing() {
    let tmp = TmpDir::new("plan-checkup-missing");
    let mut a = stopped_three_in_a_row("plan-checkup-missing", &tmp);
    let before = last(&a);
    assert!(before.contains(SETUP_DOUBT), "{before}");
    // Its command, handed to the loop once nothing runs: no project.
    let p = match a.checkup_step() {
        Command::Spawn(p) => p,
        other => panic!("the check-up spawns: {other:?}"),
    };
    assert_eq!(p.act, Act::CheckUp);
    assert_eq!(
        crate::app::tests::strs(&p.argv),
        [crate::app::tests::HARNESS, "--json", "doctor"]
    );
    a.on_spawned(&p);
    assert_eq!(a.checkup_step(), Command::None, "one at a time");
    let running = drawn(&mut a, "three in a row: the check-up running");
    assert!(!running.contains("doctor"), "{running}");
    checkup_events(
        &mut a,
        &[
            ("ok", "the C compiler: Apple clang 17"),
            (
                "MISSING",
                "Rust: cargo not found; install Rust from https://rustup.rs",
            ),
            ("MISSING", "C and Rust together: not checked: it needs Rust"),
            ("note", "the safety box: not available on this system"),
        ],
    );
    let _ = a.on_child_exit(ExitStatus::from_raw(1 << 8));
    assert!(a.checkup.is_none());
    let line = last(&a);
    assert_eq!(
        line,
        "The plan run stopped at u-lz77: three pieces in a row could not be moved, u-cache, \
         u-hash and u-lz77 — the check of this computer found a problem with Rust, and 1 more — \
         the run's report says how to fix them; then Space on the tool row starts a new run over \
         what is left. No piece went green; 3 were not moved (u-cache, u-hash, u-lz77) — each \
         card says why."
    );
    assert!(a.last_stopped && !a.last_bad);
    // The record and its report: the words, and each missing thing.
    let rec = a.plan_report.clone().unwrap();
    let ended = rec.ended.clone().unwrap();
    assert_eq!(ended.words, line);
    assert_eq!(
        ended.end,
        [
            "Missing on this computer: Rust: cargo not found; install Rust from \
             https://rustup.rs",
            "Missing on this computer: C and Rust together: not checked: it needs Rust",
        ]
    );
    let saved = crate::app::plan_report::read(&a.config.target, None);
    assert_eq!(saved.and_then(|r| r.ended).map(|e| e.words), Some(line));
    assert!(logged(
        &a,
        "the check of this computer: 2 things missing — Rust: cargo not found; install Rust \
         from https://rustup.rs; C and Rust together: not checked: it needs Rust"
    ));
    // On screen: never the command's name.
    a.mode = Mode::Normal;
    let screen = drawn(&mut a, "three in a row, something missing: the screen");
    assert!(!screen.contains("doctor"), "{screen}");
    a.open_plan_report();
    let report = drawn(
        &mut a,
        "three in a row, something missing: the run's report",
    );
    assert!(!report.contains("doctor"), "{report}");
    assert!(report.contains("Missing on this computer"), "{report}");
}

/// Nothing missing: the stop says this computer has what a migration
/// needs, then the advice as before.
#[test]
fn three_in_a_row_on_a_ready_computer_say_so() {
    let tmp = TmpDir::new("plan-checkup-ready");
    let mut a = stopped_three_in_a_row("plan-checkup-ready", &tmp);
    let Command::Spawn(p) = a.checkup_step() else {
        panic!("the check-up spawns")
    };
    a.on_spawned(&p);
    checkup_events(
        &mut a,
        &[
            ("ok", "the C compiler: Apple clang 17"),
            ("ok", "Rust: cargo 1.90"),
        ],
    );
    let _ = a.on_child_exit(ExitStatus::from_raw(0));
    assert_eq!(
        last(&a),
        "The plan run stopped at u-lz77: three pieces in a row could not be moved, u-cache, \
         u-hash and u-lz77 — this computer has what a migration needs — open them and read why; \
         then Space on the tool row starts a new run over what is left. No piece went green; 3 \
         were not moved (u-cache, u-hash, u-lz77) — each card says why."
    );
    assert!(a.plan_report.clone().unwrap().ended.unwrap().end.is_empty());
    a.mode = Mode::Normal;
    drawn(&mut a, "three in a row, nothing missing: the screen");
}

/// A check-up that cannot be read (it ended another way, or its events do
/// not add up) or cannot run (no harness to run): the words stay.
#[test]
fn a_check_up_that_cannot_be_read_leaves_the_words() {
    let tmp = TmpDir::new("plan-checkup-unread");
    let mut a = stopped_three_in_a_row("plan-checkup-unread", &tmp);
    let before = last(&a);
    let Command::Spawn(p) = a.checkup_step() else {
        panic!("the check-up spawns")
    };
    a.on_spawned(&p);
    // It stopped before its count.
    event(
        &mut a,
        &json!({"k": "doctor-check", "name": "rust", "state": "MISSING", "required": true,
                "words": "MISSING — Rust: cargo not found"})
        .to_string(),
    );
    let _ = a.on_child_exit(ExitStatus::from_raw(2 << 8));
    assert_eq!(last(&a), before);
    assert_eq!(a.plan_report.clone().unwrap().ended.unwrap().words, before);
    // No harness to run it with: nothing runs, the words stay.
    let tmp = TmpDir::new("plan-checkup-none");
    let mut a = stopped_three_in_a_row("plan-checkup-none", &tmp);
    let before = last(&a);
    a.config.harness = None;
    assert_eq!(a.checkup_step(), Command::None);
    assert!(a.checkup.is_none());
    assert_eq!(last(&a), before);
}

mod waits;
