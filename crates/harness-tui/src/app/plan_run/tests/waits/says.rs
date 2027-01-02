//! What every place says of the chat, of the run and of what runs, in every
//! state the three can be in together.

use super::*;
use crate::app::recheck_run::RecheckRun;
use crate::app::start_view::RUN_STOPS_ON;
use crate::app::Hit;
use ratatui::{buffer::Buffer, layout::Rect};
use std::collections::BTreeSet;

/// What runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtWork {
    Nothing,
    /// A command the chat asked for.
    TheChats,
    /// A command of the run's own.
    TheRuns,
}

/// Where the chat is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chat {
    NoTurn,
    Thinking,
    /// A request of its is here and not answered.
    Asked,
    /// Its answer is being judged.
    Judged,
    ReplyEnded,
    Stopping,
}

/// One state.
struct Cell {
    runs: AtWork,
    chat: Chat,
    how: &'static str,
    /// Up to there, every read good.
    to: fn(&mut App, &Path),
    /// Then the read ends (or fails), and this comes.
    comes: fn(&mut App, &Path),
    /// The piece's question is the chat's to answer.
    question: bool,
    /// Its request is the person's to answer.
    persons: bool,
    /// And its answer to the piece's question is here beside that.
    beside: bool,
    /// Its answer is judged, and its reply has ended or is stopping.
    judged: bool,
    /// The command that runs is another piece's.
    anothers: bool,
    /// The run waits for the usage limit's reset.
    paused: bool,
    /// Its request is the person's to answer when every read is good: the run
    /// it was for is over.
    persons_read: bool,
    /// The piece's Rust is kept until the judge can judge it: it has no
    /// question open.
    kept: bool,
    /// The person stopped the run, and a read is on its way.
    stops: bool,
    /// What it asked for waits for a quiet moment and not for the project: no
    /// run is on. Its command is started, or refused, by the project as it is
    /// then ([`App::chat_step`]).
    quiet: bool,
}

impl Cell {
    /// The app in this state, with every read good or the project unread.
    fn reached(&self, tag: &str, tmp: &TmpDir, reads: bool) -> (App, Option<Mistake>) {
        let (mut a, log) = finishing_run(tag, tmp, RunChoice::Accept);
        (self.to)(&mut a, &log);
        let mistake = (!reads).then(|| {
            let m = Mistake::in_config(&a);
            fails(&mut a, LoadWhy::Tick);
            m
        });
        (self.comes)(&mut a, &log);
        (a, mistake)
    }
}

const CELL: Cell = Cell {
    runs: AtWork::Nothing,
    chat: Chat::NoTurn,
    how: "",
    to: |_, _| {},
    comes: |_, _| {},
    question: false,
    persons: false,
    beside: false,
    judged: false,
    anothers: false,
    paused: false,
    persons_read: false,
    kept: false,
    stops: false,
    quiet: false,
};

fn judged_now(a: &mut App, log: &Path) {
    at_the_answer(a, log);
    answers(a, log);
    let Command::Spawn(p) = a.chat_step(quiet()) else {
        panic!("its answer is judged: {}", said(a))
    };
    a.on_spawned(&p);
}

/// The chat begins a turn by itself, as the runtime may say it does.
fn turns(a: &mut App) {
    a.chat.turn = true;
    a.chat.reply_started = Some(Instant::now());
}

/// The run is the pieces' re-check in place of the plan's.
fn re_check(a: &mut App) {
    a.plan_run = None;
    a.recheck_run = Some(RecheckRun::new(
        vec![
            ("u001-katajainen".into(), "d".into()),
            ("u-hash".into(), "d".into()),
        ],
        Instant::now(),
    ));
}

fn re_checks(a: &mut App, log: &Path) {
    at_the_answer(a, log);
    let p = a
        .act_argv(Act::Verify, Some("u001-katajainen"), None, None)
        .unwrap();
    re_check(a);
    a.on_spawned(&p);
}

/// The person's Esc, and the run's next step.
fn esc(a: &mut App) {
    match a.plan_run.is_some() {
        true => a.plan_run_esc(),
        false => a.recheck_run_esc(),
    }
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    assert_eq!(a.recheck_run_step(quiet()), Command::None);
}

/// No run is on: the person asked for what the chat does.
fn no_run(a: &mut App) {
    a.plan_run = None;
}

/// The person's Esc while the step in hand goes on.
fn esc_at_work(a: &mut App) {
    esc(a);
    assert!(a.running && (a.plan_run.is_some() || a.recheck_run.is_some()));
}

/// The usage limit is reached while the piece's Accept is still to be made: the
/// run is paused, and the Accept runs.
fn accepting_paused(a: &mut App, log: &Path) {
    accept_next_paused(a, log);
    assert_eq!(spawned(a).act, Act::Accept);
}

/// The same, the Accept not begun.
fn accept_next_paused(a: &mut App, log: &Path) {
    at_wall(a, None);
    message(a);
    test_program_step(a, log, "r1", "u-cache", "green");
    rust_step(a, log, "r2", "u-cache", "green");
    limit_reached(a);
    assert_eq!(a.plan_run_step(quiet()), Command::None);
    let run = a.plan_run.as_ref().unwrap();
    assert!(run.pause.is_some() && run.accepting.is_some());
}

/// The same with a read on its way: a run that waits for the project ends only
/// once that has landed. With every read good it ends as at other times: now,
/// with nothing of the piece in hand.
fn esc_while_reading(a: &mut App) {
    a.loading = true;
    esc(a);
    assert!(a.unread().is_none() || a.run_stops());
}

/// The judge could say nothing of the chat's Rust for u-cache: it is kept.
fn at_the_kept(a: &mut App, log: &Path) {
    at_the_rust(a, log);
    rust_try(a, "u-cache", TRY, "in-progress");
    crate::view::tests::support::keep_answer(a, "u-cache", TRY, "seen before its Rust");
    reaped(a, 1);
    assert!(a.asks.outcome.is_empty(), "the chat heard it");
}

/// The usage limit is reached, its reset two hours away.
fn limit_reached(a: &mut App) {
    turn_ends_at_limit(a, Some(WALL + 2 * 3600), None);
}

/// The chat's request `rid` goes with its reply, as the chat module drops it.
fn reply_ends_with(a: &mut App, rid: &str) {
    a.chat.held.remove(rid);
    let gen = a.chat.gen;
    let request_id = rid.into();
    a.on_chat_event(ChatEvent::Withdrawn { gen, request_id }, Instant::now());
    turn_ends_in(a, "the turn failed: API Error: overloaded", false);
}

/// The person stops the chat: a run of the plan ends with it, a re-check of
/// the pieces goes on.
fn stops(a: &mut App) {
    a.chat_stop();
    assert!(a.chat.stopping() && a.plan_run.is_none());
}

fn cells() -> Vec<Cell> {
    use AtWork::*;
    vec![
        // Nothing runs. "Its answer is being judged" is not reached: that is a
        // command of the chat's.
        Cell {
            how: "before the piece's message",
            ..CELL
        },
        Cell {
            how: "the chat's process ended by itself",
            to: |a, _| message(a),
            comes: |a, _| {
                a.chat.turn = false;
                dies_by_itself(a);
            },
            ..CELL
        },
        Cell {
            how: "paused at the usage limit",
            paused: true,
            to: |a, _| {
                at_wall(a, None);
                message(a);
                turn_ends_at_limit(a, Some(WALL + 2 * 3600), None);
                a.plan_run_step(quiet());
                assert!(a.plan_run_paused_now());
            },
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "paused at the usage limit, the question open",
            paused: true,
            to: |a, log| {
                at_wall(a, None);
                at_the_answer(a, log);
                turn_ends_at_limit(a, Some(WALL + 2 * 3600), None);
                a.plan_run_step(quiet());
                assert!(a.plan_run_paused_now());
            },
            ..CELL
        },
        Cell {
            chat: Chat::Thinking,
            how: "on the piece's message",
            to: |a, _| message(a),
            ..CELL
        },
        Cell {
            chat: Chat::Thinking,
            how: "on the question",
            to: at_the_answer,
            question: true,
            ..CELL
        },
        Cell {
            chat: Chat::Thinking,
            how: "on the question, a re-check run between two pieces",
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
            },
            question: true,
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it asks",
            to: |a, _| message(a),
            comes: |a, _| ask(a, "r1", "harness_gen_driver", "u-cache"),
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it asked before the read, and the run holds it",
            to: |a, _| {
                message(a);
                ask(a, "r1", "harness_gen_driver", "u-cache");
            },
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answers",
            to: at_the_answer,
            comes: answers,
            question: true,
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answered before the read",
            to: |a, log| {
                at_the_answer(a, log);
                answers(a, log);
            },
            question: true,
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answers, a re-check run between two pieces",
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
            },
            comes: answers,
            question: true,
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it asks the person, a re-check run between two pieces",
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
                ask(a, "x1", "harness_gen_driver", "u-hash");
                assert!(a.asks.shown().is_some());
            },
            persons: true,
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it asks the person and answers, a re-check run between two pieces",
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
                ask(a, "x1", "harness_gen_driver", "u-hash");
                assert!(a.asks.shown().is_some());
            },
            comes: answers,
            // The person has something to answer, so its question counts as
            // theirs too until they did ([`App::chat_answering`]).
            persons: true,
            beside: true,
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "on the piece's message",
            to: |a, _| message(a),
            comes: |a, _| turn_ends(a),
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "the question open",
            to: at_the_answer,
            comes: |a, _| turn_ends(a),
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "its answer withdrawn, the question open",
            to: at_the_answer,
            comes: |a, log| {
                answers(a, log);
                reply_ends_with(a, "r3");
            },
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "the piece's Accept is next",
            to: at_the_accept,
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "the piece's Accept is next, the usage limit reached",
            to: accept_next_paused,
            ..CELL
        },
        Cell {
            chat: Chat::Stopping,
            how: "on the question",
            to: at_the_answer,
            comes: |a, _| stops(a),
            ..CELL
        },
        Cell {
            chat: Chat::Stopping,
            how: "its answer here",
            to: at_the_answer,
            comes: |a, log| {
                answers(a, log);
                stops(a);
            },
            ..CELL
        },
        // A piece in hand whose Rust is kept.
        Cell {
            chat: Chat::Thinking,
            how: "the piece's Rust kept",
            kept: true,
            to: at_the_kept,
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "the piece's Rust kept",
            kept: true,
            to: at_the_kept,
            comes: |a, _| turn_ends(a),
            ..CELL
        },
        // The run stopped by Esc, no read on its way: no run is on, and what
        // the chat asked for since the project could not be read is kept.
        Cell {
            chat: Chat::Asked,
            how: "it asks, and the plan's run is stopped",
            persons_read: true,
            to: |a, _| message(a),
            comes: |a, _| {
                ask(a, "r1", "harness_gen_driver", "u-cache");
                esc(a);
                assert!(a.plan_run.is_none());
            },
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answers, and the plan's run is stopped",
            question: true,
            to: at_the_answer,
            // With every read good the run ends only after that answer.
            comes: |a, log| {
                answers(a, log);
                esc(a);
                assert_eq!(a.plan_run.is_none(), a.unread().is_some());
            },
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it asks, and the re-check is stopped",
            persons_read: true,
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
            },
            comes: |a, _| {
                ask(a, "x1", "harness_gen_driver", "u-hash");
                esc(a);
                assert!(a.recheck_run.is_none());
            },
            // What it asks is not the piece's answer, which it still owes.
            question: true,
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answers, and the re-check is stopped",
            question: true,
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
            },
            comes: |a, log| {
                answers(a, log);
                esc(a);
                assert!(a.recheck_run.is_none());
            },
            ..CELL
        },
        // The run stopping: Esc, and the read on its way has not ended.
        Cell {
            chat: Chat::Thinking,
            how: "on the piece's message, the run stopping",
            stops: true,
            to: |a, _| message(a),
            comes: |a, _| esc_while_reading(a),
            ..CELL
        },
        Cell {
            chat: Chat::Thinking,
            how: "on the question, the run stopping",
            question: true,
            stops: true,
            to: at_the_answer,
            comes: |a, _| esc_while_reading(a),
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answered before the read, the run stopping",
            question: true,
            stops: true,
            to: |a, log| {
                at_the_answer(a, log);
                answers(a, log);
            },
            comes: |a, _| esc_while_reading(a),
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answers, the run stopping",
            question: true,
            stops: true,
            to: at_the_answer,
            comes: |a, log| {
                answers(a, log);
                esc_while_reading(a);
            },
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "the question open, the run stopping",
            stops: true,
            to: at_the_answer,
            comes: |a, _| {
                turn_ends(a);
                esc_while_reading(a);
            },
            ..CELL
        },
        Cell {
            chat: Chat::ReplyEnded,
            how: "the piece's Rust kept, the run stopping",
            kept: true,
            stops: true,
            to: at_the_kept,
            comes: |a, _| {
                turn_ends(a);
                esc_while_reading(a);
            },
            ..CELL
        },
        Cell {
            chat: Chat::Thinking,
            how: "on the question, the re-check stopping",
            question: true,
            stops: true,
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
            },
            comes: |a, _| esc_while_reading(a),
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "it answers, the re-check stopping",
            question: true,
            stops: true,
            to: |a, log| {
                at_the_answer(a, log);
                re_check(a);
            },
            comes: |a, log| {
                answers(a, log);
                esc_while_reading(a);
            },
            ..CELL
        },
        // A request on its line while the run of the plan is on: the person
        // held the chat's answer by a click.
        Cell {
            chat: Chat::Asked,
            how: "its answer held by the person, the plan's run on",
            question: true,
            persons: true,
            to: |a, log| {
                at_the_answer(a, log);
                answers(a, log);
                a.chat_hold(Instant::now());
                assert!(a.asks.shown().is_some() && a.plan_run.is_some());
            },
            ..CELL
        },
        // The run stopping at work: Esc, every read good. (With the project
        // unread and no read on its way it ends there.)
        Cell {
            chat: Chat::Thinking,
            how: "on the question, then Esc",
            question: true,
            to: at_the_answer,
            comes: |a, _| {
                esc(a);
                assert_eq!(a.plan_run.is_none(), a.unread().is_some());
            },
            ..CELL
        },
        // No run is on.
        Cell {
            chat: Chat::Thinking,
            how: "on the question, no run on",
            question: true,
            to: |a, log| {
                at_the_answer(a, log);
                no_run(a);
            },
            ..CELL
        },
        Cell {
            chat: Chat::Asked,
            how: "its answer waits for a quiet moment, no run on",
            question: true,
            quiet: true,
            to: |a, log| {
                at_the_answer(a, log);
                no_run(a);
                answers(a, log);
                assert!(a.asks.waiting.is_some());
            },
            ..CELL
        },
        // A command of the chat's runs. "No turn" is not reached but by a
        // reply that ended: it was asked for in one. Nor is "thinking": the
        // chat waits for the command it asked for.
        Cell {
            runs: TheChats,
            chat: Chat::Asked,
            how: "its test program",
            to: at_the_test_program,
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Asked,
            how: "its Rust",
            to: at_the_rust,
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Asked,
            how: "its Rust, and it asks for more",
            to: at_the_rust,
            comes: |a, _| ask(a, "x1", "harness_gen_driver", "u-hash"),
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Judged,
            how: "",
            to: judged_now,
            question: true,
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Judged,
            how: "and it asks for more",
            to: judged_now,
            comes: |a, _| ask(a, "x1", "harness_gen_driver", "u-hash"),
            question: true,
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::ReplyEnded,
            how: "its Rust",
            to: at_the_rust,
            comes: |a, _| reply_ends_with(a, "r2"),
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::ReplyEnded,
            how: "its answer judged",
            judged: true,
            to: judged_now,
            comes: |a, _| reply_ends_with(a, "r3"),
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Stopping,
            how: "its Rust",
            to: at_the_rust,
            comes: |a, _| stops(a),
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Stopping,
            how: "its answer judged",
            judged: true,
            to: judged_now,
            comes: |a, _| stops(a),
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::ReplyEnded,
            how: "its Rust, the usage limit reached",
            to: |a, log| {
                at_wall(a, None);
                at_the_rust(a, log);
            },
            comes: |a, _| {
                a.chat.held.remove("r2");
                limit_reached(a);
                assert!(a.plan_run.as_ref().unwrap().limit.is_some());
            },
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Asked,
            how: "its Rust, then Esc",
            to: at_the_rust,
            comes: |a, _| esc_at_work(a),
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Asked,
            how: "its Rust, no run on",
            to: |a, log| {
                at_the_rust(a, log);
                no_run(a);
            },
            ..CELL
        },
        Cell {
            runs: TheChats,
            chat: Chat::Judged,
            how: "no run on",
            question: true,
            to: |a, log| {
                judged_now(a, log);
                no_run(a);
            },
            ..CELL
        },
        // A command of the run's own runs. "Its answer is being judged" is not
        // reached: one command runs at a time.
        Cell {
            runs: TheRuns,
            chat: Chat::ReplyEnded,
            how: "the piece's Accept",
            to: accepting,
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::ReplyEnded,
            how: "the piece's Accept, the usage limit reached",
            to: accepting_paused,
            ..CELL
        },
        // There Esc ends the run at once, and the Accept goes on.
        Cell {
            runs: TheRuns,
            chat: Chat::ReplyEnded,
            how: "the piece's Accept, the usage limit reached, then Esc",
            to: accepting_paused,
            comes: |a, _| {
                a.plan_run_esc();
                assert!(a.plan_run.is_none() && a.running);
            },
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::ReplyEnded,
            how: "the piece's Accept, then Esc",
            to: accepting,
            comes: |a, _| esc_at_work(a),
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Thinking,
            how: "a piece's re-check, on the question of another, then Esc",
            to: re_checks,
            anothers: true,
            comes: |a, _| esc_at_work(a),
            question: true,
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Thinking,
            how: "a piece's re-check that the person cancelled, on the question of another",
            to: re_checks,
            anothers: true,
            comes: |a, _| {
                a.recheck_run_cancel(false);
                assert!(a.recheck_run.is_some());
            },
            question: true,
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::ReplyEnded,
            how: "the last re-check",
            to: rechecking,
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::NoTurn,
            how: "the last re-check, a new chat not yet begun",
            to: |a, log| {
                rechecking(a, log);
                a.chat.new_chat(Instant::now());
            },
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Thinking,
            how: "the piece's Accept, a turn of the chat's own",
            to: accepting,
            comes: |a, _| turns(a),
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Asked,
            how: "the piece's Accept, and the chat asks",
            to: accepting,
            comes: |a, _| {
                turns(a);
                ask(a, "x1", "harness_gen_driver", "u-hash");
            },
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Stopping,
            how: "the piece's Accept",
            to: accepting,
            comes: |a, _| {
                turns(a);
                stops(a);
            },
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Thinking,
            how: "a piece's re-check, on the question of another",
            to: re_checks,
            anothers: true,
            question: true,
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Asked,
            how: "a piece's re-check, and it answers",
            to: re_checks,
            anothers: true,
            comes: answers,
            question: true,
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::ReplyEnded,
            how: "a piece's re-check, the question of another open",
            to: re_checks,
            anothers: true,
            comes: |a, _| turn_ends(a),
            ..CELL
        },
        Cell {
            runs: TheRuns,
            chat: Chat::Stopping,
            how: "a piece's re-check, on the question of another",
            to: re_checks,
            anothers: true,
            comes: |a, _| stops(a),
            ..CELL
        },
    ]
}

/// What is drawn in `r`.
fn under(b: &Buffer, r: Rect) -> String {
    (r.x..r.x + r.width).map(|x| b[(x, r.y)].symbol()).collect()
}

/// The keys that a window of `width` columns names with the keyboard in
/// `focus`: the bottom row's Esc, that whole row, and the chat pane's buttons.
struct Keys {
    esc: Option<String>,
    row: String,
    buttons: Vec<String>,
}

fn keys_say(a: &mut App, focus: Focus, width: u16) -> Keys {
    a.mode = Mode::Normal;
    a.focus = focus;
    let b = crate::view::tests::render(a, width, 50);
    let esc = (a.hits.iter()).find(|(_, h)| matches!(h, Hit::Hint("Esc")));
    let buttons = (a.hits.iter()).filter(|(_, h)| matches!(h, Hit::Chat(_)));
    Keys {
        esc: esc.map(|(r, _)| under(&b, *r).trim().into()),
        row: under(&b, Rect::new(0, 49, width, 1)),
        buttons: buttons.map(|(r, _)| under(&b, *r)).collect(),
    }
}

/// What the help's first page names for Esc, on a window of `width` columns.
fn help_says(a: &App, width: u16) -> Option<String> {
    let page = crate::view::help_map_page(a, usize::from(width), 50);
    let mut spans = page.iter().flat_map(|l| &l.spans);
    spans.find(|s| s.content.trim() == "Esc")?;
    // The padding to the words, then the words.
    Some(spans.nth(1).expect("its words").content.trim().into())
}

/// What every place says now, each with its name.
fn places_say(a: &mut App) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = Vec::new();
    let now = Instant::now();
    a.set_frame_clock(now);
    a.expire_notice(now);
    a.sync_chat_answering();
    a.notice = None;
    a.chat_column = true;
    a.focus = Focus::Files;
    let piece = Selection::Unit("u-cache".into());
    let mut rows = vec![Selection::Project, piece.clone()];
    for t in a.snapshot.unit("u-cache").iter().flat_map(|u| &u.attempts) {
        rows.push(Selection::Attempt("u-cache".into(), t.record.id.clone()));
    }
    for sel in rows {
        a.mode = Mode::Normal;
        a.select(sel.clone());
        let screen = screen_of(a, 220, 50);
        for line in screen.lines() {
            if let Some((_, title)) = line.split_once(" Chat — ") {
                all.push(("the chat's title".into(), title.into()));
            }
        }
        let bottom: Vec<&str> = screen.lines().rev().take(4).collect();
        all.push((format!("{sel:?}: under the panes"), bottom.join("\n")));
        if let Some(advice) = a.advice(&sel) {
            let why = advice.reason.unwrap_or_default();
            all.push((format!("{sel:?}: Next"), format!("{} {why}", advice.text)));
        }
        let card = crate::explain::explain(a, &sel).card.join("\n");
        all.push((format!("{sel:?}: card"), card));
        for it in a.menu_items() {
            if let Some(why) = it.greyed {
                all.push((format!("{sel:?}: greyed {}", it.label), why));
            }
        }
        // The panes, without the chat's: it keeps what was said before.
        let panes: Vec<String> = (screen.lines())
            .map(|l| l.chars().take(150).collect())
            .collect();
        all.push((format!("{sel:?}: panes"), panes.join("\n")));
    }
    let mut say = |name: &str, words: Option<String>| {
        if let Some(words) = words {
            all.push((name.into(), words));
        }
    };
    say("the chat's clocks", crate::view::chat_heartbeat(a));
    say("the live row", crate::view::log_now_row(a).map(|(_, w)| w));
    say(
        "the Continue's line",
        a.chat_waits_why(now).map(str::to_string),
    );
    say("the standing line", a.unread_standing(200));
    say("the plan run's line", a.plan_run_line());
    say("the re-check's line", a.recheck_run_line_fit(200));
    say(
        "the piece's word",
        a.chat_word("u-cache").map(str::to_string),
    );
    say("a hand edit", a.hand_edit_target().err());
    say("the question's guard", a.question_open_refusal());
    say("what the chat is told", Some(a.about()));
    for (name, p) in [
        ("quit", Purpose::Quit),
        ("a new chat", Purpose::NewChat),
        ("leaving", Purpose::Switch(Action::BackToProject)),
    ] {
        a.open_dialog(p);
        let Mode::Dialog(c) = &a.mode else {
            panic!("{name}: {:?}", a.mode)
        };
        let words = format!("{} {}", c.title, c.body.join(" "));
        all.push((format!("the dialog, {name}"), words));
        a.mode = Mode::Normal;
    }
    a.start.up = true;
    let s = a.start_model(now);
    let rows: Vec<String> = s.rows.iter().map(|r| format!("{r:?}")).collect();
    all.push(("the start screen".into(), rows.join("\n")));
    let note = format!("{:?} {:?}", s.note, s.action);
    all.push(("the start screen's note".into(), note));
    all.push(("the start screen's keys".into(), format!("{:?}", s.keys)));
    a.start.asked = true;
    let note = a.start_model(now).note.unwrap_or_default();
    all.push(("the start screen's note, after Space".into(), note));
    a.start.asked = false;
    a.start.up = false;
    for (whose, focus) in [("the panes", Focus::Files), ("the chat", Focus::Chat)] {
        let k = keys_say(a, focus, 220);
        let place = format!("the bottom row, the keyboard in {whose}");
        all.push((place, k.row));
        let place = format!("the chat's buttons, the keyboard in {whose}");
        all.push((place, k.buttons.join(" ")));
    }
    a.focus = Focus::Files;
    all
}

/// Said only while a request of the chat's is kept for the project.
const HELD: &[&str] = &[
    "waiting for the project",
    "The chat waits until",
    "waits for the project?",
    "read it again, or stop the chat",
    "read the project again, or stop the chat",
    "then turn 1",
];

/// Said of u-cache, whose question or whose turn in the run waits for it.
const PIECE_WAITS: &[&str] = &[
    "u-cache waits until the project can be read",
    "u-cache waits for the project",
    "(waits for the project)",
    "question waits until",
    "question goes on once",
    "question that waits for",
    "(it waits until the project",
];

/// Said of u-cache between the person's stop of the run and its end.
const PIECE_STOPS: &[&str] = &[
    "u-cache the run is stopping",
    "(the run is stopping)",
    "question waits while",
    "question that waits while",
    "nothing to do yet",
];

/// Said between the person's stop of a run and its end.
const RUN_STOPS_SAYS: &[&str] = &[
    "run is stopping.",
    "re-check is stopping.",
    "stopping: a read",
    "stopping — a read",
    "stopping · a read",
];

/// The same while a step of it is in hand.
const RUN_STOPS_AT_WORK: &[&str] = &["stopping after"];

/// Said while Esc stops a run after the step in hand: not before a read is
/// good, not in a pause at the usage limit, and not once it was pressed.
const ESC_STOPS_AFTER: &[&str] = &["Esc stops after", "Esc stops it after", "stop after this"];

/// Said from the usage limit until the run goes on: Esc ends it at once, also
/// while the piece's Accept still runs.
const ESC_ENDS: &[&str] = &["Esc ends it", "is paused at your usage limit"];

/// Said while the chat's reply is on and nobody stopped it, and no run of the
/// plan is on: Ctrl-C there would end that too.
const CTRL_C_STOPS: &[&str] = &["Ctrl-C in the chat"];

/// Said nowhere. While a run is on Esc stops that, in the chat too; with none
/// on it declines a request or holds an answer first, and stops no reply while
/// a command of the chat's runs. From the View it goes to the list.
const NOT_OF_ESC: &[&str] = &[
    "Esc in the chat stops it",
    "with Esc in the chat pane",
    "comes back here.",
];

/// Said when the limit's reset is what is waited for.
const RESET: &[&str] = &["usage limit's reset", "usage limit to reset", "Paused:"];

/// Said while the chat works on its question.
const ANSWERS: &[&str] = &["is answering", "answering turn", "to answer turn"];

/// Said while a command runs.
const COMMAND: &[&str] = &[
    "running —",
    "running a command",
    "command is running",
    "while a command runs",
    "Running the judge",
    "Starting…",
];

/// Said of u-cache's try while the command that runs is that piece's.
const TRY_RUNS: &[&str] = &["Try a-0123 · running"];

/// Said while the chat waits to hear how a command of its ended.
const TOLD: &[&str] = &["is told"];

/// Said while a run stands still for the project.
const RUN_WAITS_SAYS: &[&str] = &["plan run waits", "re-check waits", "run waits until"];

/// Said when the question is the person's.
const YOURS: &[&str] = &["for your answer", "answer it first"];

/// Said when nobody here is at the question.
const ELSEWHERE: &[&str] = &["still be running elsewhere", "still runs elsewhere"];

/// Said while u-cache's own answer is judged, and the chat owes nothing of it.
const JUDGED: &[&str] = &["being judged"];

/// Said only while the project cannot be read.
const UNREAD: &[&str] = &[
    "until the project",
    "once the project",
    "for the project",
    "annot read the project",
];

/// The line of `words` that says one of `of`.
fn says<'a>(words: &'a str, of: &[&str]) -> Option<&'a str> {
    words.lines().find(|line| {
        // That a run of the plan is on, not that a command runs; and the
        // Project view, not the project.
        let line = line.replace("plan is running", "plan is on");
        let line = line.replace("for the project view", "for that view");
        of.iter().any(|w| line.contains(w))
    })
}

/// `words` without its times, which run on between two readings.
fn timeless(words: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for w in words.split_whitespace() {
        out.push(if w.trim_start_matches('(').parse::<u32>().is_ok() {
            "N"
        } else {
            w
        });
    }
    out.join(" ")
}

/// The places that say nothing of the project's being unread by themselves:
/// while a command runs, and nothing is kept, each says what it says at other
/// times.
const AS_EVER: [&str; 12] = [
    "the chat's title",
    "the chat's clocks",
    "the live row",
    "the Continue's line",
    "the plan run's line",
    "the re-check's line",
    "the piece's word",
    "a hand edit",
    "the question's guard",
    "the dialog, quit",
    "the dialog, a new chat",
    "the dialog, leaving",
];

/// The states of [`cells`], each with every read good (the control) and with
/// the project unread: what runs (nothing, a command of the chat's, one of the
/// run's own) with where the chat is, in every pair that a run on can be in;
/// and beside those, each in the states named there and not in every pair, the
/// usage limit reached (the run paused, or a command still running), a piece
/// whose Rust is kept, a run stopped by Esc with a request of the chat's kept,
/// a run stopping with a read on its way or at work, and no run on. In each,
/// what every place of [`places_say`] says is so, and no two places disagree;
/// with a run on the bottom row's Esc, wide and at 80 columns, is the run's, and
/// none once it is stopping; and where a line names Ctrl-C in the chat, that key
/// stops the reply.
///
/// Why each is so: the chat waits for the project exactly while a request of
/// its is kept until a read is good, and a command it asked for is what it
/// waits for while that runs; a run stands still for the project only while no
/// command runs; a person's Stop ends the plan's run and leaves the question
/// to them; Esc ends a run that stands still only once the read on its way has
/// landed, and until then what becomes of the piece in hand is not known; a
/// piece whose Rust is kept waits for the judge, and has no question open.
#[test]
fn no_two_places_disagree_on_the_chat_and_the_run() {
    let mut wrong: Vec<String> = Vec::new();
    let mut chats_help: BTreeSet<Option<String>> = BTreeSet::new();
    for cell in cells() {
        let mut at_other_times: Vec<(String, String)> = Vec::new();
        for reads in [true, false] {
            let what = format!(
                "{:?}, {:?} {}, reads {reads}",
                cell.runs, cell.chat, cell.how
            );
            let tmp = TmpDir::new("plan-says");
            let (mut a, _mistake) = cell.reached("plan-says", &tmp, reads);
            assert_eq!(a.running, cell.runs != AtWork::Nothing, "{what}");
            let all = places_say(&mut a);
            if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
                eprintln!("===== {what}");
                for (place, words) in &all {
                    eprintln!("  [{place}] {words}");
                }
            }
            let run_on = a.plan_run.is_some() || a.recheck_run.is_some();
            let command = cell.runs != AtWork::Nothing;
            // What it asks the person is not kept for the project; an answer
            // beside it is.
            let persons = cell.persons || (reads && cell.persons_read);
            let kept = cell.chat == Chat::Asked && (cell.beside || !persons);
            let held = kept && !reads && !cell.quiet && cell.runs != AtWork::TheChats;
            let stands = !reads && run_on && !command;
            let answers = cell.question && !held && !persons;
            // The person stopped the run, which stands still until the read on
            // its way has landed. With every read good it ends after the step
            // in hand, and says that.
            let stops = stands && cell.stops;
            let ends = a.plan_run.as_ref().is_some_and(|r| r.esc)
                || a.recheck_run.as_ref().is_some_and(|r| r.stopping());
            // A paused run waits for the reset too: a read alone lets nothing
            // of the piece go on.
            // A kept piece waits for no answer; one whose run is stopping has
            // words of its own until it has. A re-check has no question of
            // the piece in hand: the kept answer goes on whether it stops or
            // not.
            let of_it = !reads && !answers && (held || (stands && !cell.paused && !cell.kept));
            let piece_stops = of_it && stops && a.plan_run.is_some();
            let piece_waits = of_it && !piece_stops;
            // With a good read the run takes or declines what it asks for in a
            // moment, and the title says so of the turn until then.
            let thinks = cell.chat == Chat::Thinking || (cell.chat == Chat::Asked && reads);
            if a.chat_held() != held {
                wrong.push(format!("{what}\n  held is {}", !held));
            }
            // What is said, and whether it may be.
            let limit = (a.plan_run.as_ref()).is_some_and(|r| r.pause.is_some());
            let at_work = run_on && !ends && !stands && !limit;
            let reply = a.chat.turn && !a.chat.stopping() && a.plan_run.is_none();
            let only: [(&[&str], bool); 16] = [
                (HELD, held),
                (PIECE_WAITS, piece_waits),
                (ANSWERS, answers),
                (COMMAND, command),
                (RUN_WAITS_SAYS, stands && !stops),
                (PIECE_STOPS, piece_stops),
                (RUN_STOPS_SAYS, stops),
                (RUN_STOPS_AT_WORK, ends && !stands),
                (ESC_STOPS_AFTER, at_work),
                (ESC_ENDS, limit),
                (CTRL_C_STOPS, reply),
                (NOT_OF_ESC, false),
                (RESET, cell.paused),
                (UNREAD, !reads),
                (&["thinking"], thinks),
                (&["stopping"], cell.chat == Chat::Stopping || ends),
            ];
            // Its answer is judged by the command that runs, and the chat is
            // not at it any more: the reply that gave it ended, or was stopped.
            let judged = cell.judged;
            // Its answer is here: it is not told anything first.
            let answered = cell.chat == Chat::Asked && cell.question;
            // Another piece's re-check is not at work on its try.
            let on_it = command && !cell.anothers;
            // The question is somebody else's than the person's.
            let elses = answers || (cell.question && held) || judged || piece_stops;
            for (place, words) in &all {
                let more = [
                    (YOURS, !elses),
                    (ELSEWHERE, !elses),
                    (JUDGED, judged),
                    (TRY_RUNS, on_it),
                    (TOLD, !answered),
                ];
                let checks = only.iter().copied().chain(more);
                for (of, _) in checks.filter(|(_, may)| !may) {
                    // Known, and left as it is: with no run on the start
                    // screen counts a try that the chat is at among what needs
                    // the person, whether the project can be read or not. Of
                    // that screen's lines this one is left out, and no other.
                    let but = of == YOURS && place == "the start screen" && !run_on;
                    // Under its row "The run", with no run on: what Esc does
                    // in the run Space there starts, not what it does now. Of
                    // that screen's lines this one is left out, and no other.
                    let to_come = of == ESC_STOPS_AFTER && place == "the start screen" && !run_on;
                    let to_come_says = format!("More({RUN_STOPS_ON:?})");
                    let kept: Vec<&str> = (words.lines())
                        .filter(|l| !(but && l.contains(r#"label: "Needs you first""#)))
                        .filter(|l| !(to_come && *l == to_come_says))
                        .collect();
                    if let Some(line) = says(&kept.join("\n"), of) {
                        wrong.push(format!("{what}\n  [{place}] {line}"));
                    }
                }
            }
            let of = |place: &str| -> Vec<&str> {
                (all.iter().filter(|(p, _)| p == place))
                    .map(|(_, w)| w.as_str())
                    .collect()
            };
            // And what must be said.
            let mut must = |place: &str, words: &str| {
                let said = of(place);
                if said.is_empty() || !said.iter().all(|w| w.contains(words)) {
                    wrong.push(format!("{what}\n  [{place}] {said:?}\n  not {words:?}"));
                }
            };
            if judged {
                must("the piece's word", "being judged");
                must("the question's guard", "wait for that to finish");
            }
            if persons {
                must("the chat's title", "waiting for you");
                // The clocks are those of the piece's question, where it is
                // the chat's to answer.
                if a.chat_pause.is_some() {
                    must("the chat's clocks", "waits for you");
                }
            } else if held {
                must("the chat's title", "waiting for the project");
            }
            if cell.chat == Chat::Stopping && cell.runs != AtWork::TheChats {
                must("the chat's title", "stopping…");
            }
            if cell.paused && !reads {
                must("the start screen", "usage limit's reset, and until");
                must("the live row", "usage limit to reset, and until");
            }
            if piece_stops {
                must("the piece's word", "the run is stopping");
                // Said of an open question; none is before the piece's first
                // command.
                if a.question_open_refusal().is_some() {
                    must("the question's guard", "wait for the run to stop");
                }
            }
            if cell.kept {
                // Its row, whatever the run does: the try's own word.
                let row = "Rust kept, not judged yet";
                must("Unit(\"u-cache\"): panes", row);
                // It is the run that waits, not a question of the piece.
                if stands && !stops {
                    let now = "the run waits until the project can be read";
                    must("the start screen", now);
                }
            }
            if held && cell.question {
                if !piece_stops {
                    must("the piece's word", "waits for the project");
                }
                must("the dialog, a new chat", "waits for the project?");
            }
            if cell.runs == AtWork::TheChats {
                must("the chat's title", "running a command for the chat");
            }
            if command {
                must("the live row", "running —");
            }
            if stops {
                must("the standing line", " is stopping.");
                must("the start screen", "is stopping: a read of the project");
            } else if stands {
                must("the standing line", " waits.");
            }
            // What stands in the tool's Next step stands also on greyed items
            // and in what Space says in the panes.
            if ends && !stands {
                must("Project: Next", "is stopping after");
                must("the start screen's note", "stopping after");
                must("the start screen's note, after Space", "stopping after");
            }
            if limit && !stands {
                must("Project: Next", "paused at your usage limit — Esc ends it");
            }
            if reads && a.chat_answering("u-cache") {
                let next = match a.plan_run {
                    Some(_) => "nothing to do",
                    None => "nothing to do; Ctrl-C in the chat stops it",
                };
                must("Unit(\"u-cache\"): Next", next);
            }
            if run_on && !ends {
                must("the start screen's keys", r#"("Esc", "stop"#);
            }
            if stops && cell.chat != Chat::Thinking {
                must("the live row", "stopping: a read of the project");
            }
            if run_on {
                if ends && of("the start screen's keys")[0].contains("Esc") {
                    wrong.push(format!("{what}\n  the start screen names Esc"));
                }
                // While a run is on Esc is its key, wherever the keyboard is;
                // pressed again it changes nothing.
                let want = match (ends, a.plan_run.is_some()) {
                    (true, _) => None,
                    (false, true) => Some("Esc stop the run"),
                    (false, false) => Some("Esc stop the re-check"),
                };
                for (focus, width) in [Focus::Files, Focus::View, Focus::Chat]
                    .into_iter()
                    .flat_map(|f| [(f, 220), (f, 80)])
                {
                    let k = keys_say(&mut a, focus, width);
                    let named = k.row.contains("Esc") || k.buttons.concat().contains("Esc");
                    if k.esc.as_deref() != want || (want.is_none() && named) {
                        let (row, esc) = (k.row, k.esc);
                        wrong.push(format!(
                            "{what}\n  [{focus:?}, {width} columns] {esc:?}, not {want:?}: {row}"
                        ));
                    }
                    if let Some(b) = k.buttons.iter().find(|b| b.contains("Esc")) {
                        wrong.push(format!("{what}\n  [{focus:?}, {width} columns] {b}"));
                    }
                }
            }
            // The help's first page names for Esc what the bottom row of the
            // panes does; opened from the start screen with no run on, nothing.
            for (width, start) in [(148, false), (78, false), (148, true)] {
                let row = keys_say(&mut a, Focus::Files, 220).esc;
                let want = row.filter(|_| run_on || !start);
                a.start.up = start;
                let help = help_says(&a, width).map(|w| format!("Esc {w}"));
                a.start.up = false;
                if help != want {
                    wrong.push(format!(
                        "{what}\n  the help, {width} columns, start {start}: {help:?}, not {want:?}"
                    ));
                }
            }
            // Opened with the keyboard in the chat it names what the chat's
            // bottom row does.
            for width in [148, 78] {
                let row = keys_say(&mut a, Focus::Chat, 220).esc;
                let help = help_says(&a, width).map(|w| format!("Esc {w}"));
                if help != row {
                    wrong.push(format!(
                        "{what}\n  the help from the chat, {width} columns: {help:?}, not {row:?}"
                    ));
                }
                chats_help.insert(help);
            }
            // A line names it: it does that.
            if all.iter().any(|(_, w)| w.contains(CTRL_C_STOPS[0])) {
                a.mode = Mode::Normal;
                a.focus = Focus::Chat;
                a.on_key(
                    KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                    quiet(),
                );
                if !a.chat.stopping() {
                    wrong.push(format!("{what}\n  Ctrl-C in the chat stops no reply"));
                }
            }
            if reads {
                at_other_times = all;
            } else if command && !held {
                for place in AS_EVER {
                    let said = |all: &[(String, String)]| -> Vec<String> {
                        (all.iter().filter(|(p, _)| p == place))
                            .map(|(_, w)| timeless(w))
                            .collect()
                    };
                    let (now, then) = (said(&all), said(&at_other_times));
                    if now != then {
                        wrong.push(format!("{what}\n  [{place}] {now:?}\n  not {then:?}"));
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // Each of them was there to name.
    let does = [
        "decline",
        "hold",
        "stop",
        "stop the re-check",
        "stop the run",
    ];
    let mut want: BTreeSet<Option<String>> = BTreeSet::from([None]);
    want.extend(does.map(|d| Some(format!("Esc {d}"))));
    assert_eq!(chats_help, want);
}

/// The chat's line that its model is silent offers Stop and a new chat. In every
/// state of [`cells`] in which it is written, with every read good and with the
/// project unread: it says that either ends the plan run exactly while one is
/// on, and each of the two does; a re-check goes on beside both.
#[test]
fn a_silent_chats_line_says_what_its_two_keys_end() {
    const LINE: &str = "Stop (Ctrl-C in the chat) or New chat (Ctrl-N)";
    let later = Instant::now() + Duration::from_secs(3600);
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (cell, reads) in (cells().iter()).flat_map(|c| [(c, true), (c, false)]) {
        for stop in [true, false] {
            let what = format!(
                "{:?}, {:?} {}, reads {reads}, stop {stop}",
                cell.runs, cell.chat, cell.how
            );
            let tmp = TmpDir::new("silent-says");
            let (mut a, _mistake) = cell.reached("silent-says", &tmp, reads);
            a.chat_pump(later);
            let said = transcript(&mut a);
            if !said.contains(LINE) {
                break;
            }
            let ends = "New chat (Ctrl-N); either ends the plan run too";
            assert_eq!(said.contains(ends), a.plan_run.is_some(), "{what}\n{said}");
            seen.insert(match (&a.plan_run, &a.recheck_run) {
                (Some(_), _) => "the plan's run",
                (None, Some(_)) => "a re-check",
                (None, None) => "no run",
            });
            let re_check = a.recheck_run.is_some();
            if stop {
                a.chat_stop();
                assert!(a.chat.stopping(), "{what}");
            } else {
                a.chat_ask_new();
                let Mode::Dialog(c) = std::mem::replace(&mut a.mode, Mode::Normal) else {
                    panic!("{what}: {:?}", a.mode)
                };
                let gen = a.chat.gen;
                a.close_dialog(*c, Choice::NewChat);
                assert!(a.chat.gen != gen || !a.chat.alive(), "{what}");
            }
            assert!(a.plan_run.is_none(), "{what}");
            assert_eq!(a.recheck_run.is_some(), re_check, "{what}");
        }
    }
    let all = ["a re-check", "no run", "the plan's run"];
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), all);
}

/// In every state of [`cells`], each with every read good and with the project
/// unread, and with the keyboard in the list and in the chat: Esc does what the
/// bottom row says it does, and where that row says nothing of it, it changes
/// nothing. A button names Esc only where Esc does what the button does.
#[test]
fn esc_does_what_the_bottom_row_says() {
    let mut wrong: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for cell in cells() {
        for (reads, focus) in [true, false]
            .into_iter()
            .flat_map(|r| [(r, Focus::Files), (r, Focus::Chat)])
        {
            let tmp = TmpDir::new("esc-says");
            let (mut a, _mistake) = cell.reached("esc-says", &tmp, reads);
            a.chat_column = true;
            // Something to go back to.
            a.select(Selection::Project);
            a.jump(Selection::Unit("u-cache".into()));
            let keys = keys_say(&mut a, focus, 220);
            // The run (its Esc pressed), the re-check, the requests on their
            // line, an answer that waits, the reply stopping, the row.
            let now = |a: &App| {
                (
                    a.plan_run.as_ref().map(|r| r.esc),
                    a.recheck_run.as_ref().map(|r| r.stopping()),
                    a.asks.requests.len(),
                    a.asks.waiting.is_some(),
                    a.chat.stopping(),
                    a.selection == Selection::Project,
                )
            };
            let before = now(&a);
            a.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), quiet());
            let after = now(&a);
            let (_, _, asked, waited, stopping, _) = before;
            let mut then = before;
            let hint = keys.esc.as_deref();
            let so = match hint {
                // Over, or at its next step; what the run held of the chat's
                // is then the person's.
                Some("Esc stop the run") => {
                    before.0 == Some(false) && after.0 != before.0 && after.4 == stopping
                }
                Some("Esc stop the re-check") => {
                    then.1 = after.1;
                    before.1 == Some(false) && after.1 != before.1 && after == then
                }
                Some("Esc decline") => {
                    then.2 = asked.saturating_sub(1);
                    asked > 0 && after == then
                }
                Some("Esc hold") => {
                    then.2 = asked + 1;
                    then.3 = false;
                    waited && after == then
                }
                Some("Esc stop") => !stopping && after.4,
                Some("Esc back") => {
                    then.5 = true;
                    after == then
                }
                None => after == before,
                Some(_) => false,
            };
            // One of a button's two labels, drawn whole and no wider than it
            // is clicked.
            let button = |there: bool, with_esc: &str, without: &str, key: &str| {
                let drawn = |label: &str| keys.buttons.iter().any(|b| b == label);
                let esc = there && hint == Some(key);
                drawn(with_esc) == esc && drawn(without) == (there && !esc)
            };
            let buttons = button(asked > 0, "[Decline Esc]", "[Decline]", "Esc decline")
                && button(waited && asked == 0, "[Hold Esc]", "[Hold]", "Esc hold");
            seen.insert(format!("{focus:?} {hint:?}"));
            if !so || !buttons {
                wrong.push(format!(
                    "{:?}, {:?} {}, reads {reads}, {focus:?}: {hint:?} {:?}\n  {before:?}\n  \
                     {after:?}",
                    cell.runs, cell.chat, cell.how, keys.buttons
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // Each of them was there to press.
    let all = [
        r#"Chat None"#,
        r#"Chat Some("Esc decline")"#,
        r#"Chat Some("Esc hold")"#,
        r#"Chat Some("Esc stop the re-check")"#,
        r#"Chat Some("Esc stop the run")"#,
        r#"Chat Some("Esc stop")"#,
        r#"Files None"#,
        r#"Files Some("Esc back")"#,
        r#"Files Some("Esc stop the re-check")"#,
        r#"Files Some("Esc stop the run")"#,
    ];
    assert_eq!(seen.iter().map(String::as_str).collect::<Vec<_>>(), all);
}

/// The line that says a Continue waits names Esc only with no run on.
#[test]
fn a_waiting_continue_names_esc_only_with_no_run_on() {
    for run in [true, false] {
        let tmp = TmpDir::new("continue-says");
        let (mut a, log) = finishing_run("continue-says", &tmp, RunChoice::Accept);
        at_the_answer(&mut a, &log);
        if !run {
            no_run(&mut a);
        }
        answers(&mut a, &log);
        let t = transcript(&mut a);
        assert!(t.contains("waits for a quiet moment"), "{t}");
        assert_eq!(t.contains("a quiet moment; Esc holds it"), !run, "{t}");
    }
}

/// A request on its line while a run is on, as the reference page says it:
/// Enter and then Cancel declines it, `[Decline]` does, and so does Esc in the
/// chat once the run is over. No command runs here and the project is read.
#[test]
fn a_request_is_declined_beside_a_run() {
    for (name, plan) in [("the plan's run", true), ("a re-check", false)] {
        for way in ["Enter, Cancel", "[Decline]", "Esc, Esc"] {
            let tmp = TmpDir::new("decline-beside");
            let (mut a, log) = finishing_run("decline-beside", &tmp, RunChoice::Accept);
            at_the_answer(&mut a, &log);
            if plan {
                answers(&mut a, &log);
                a.chat_hold(Instant::now());
            } else {
                re_check(&mut a);
                ask(&mut a, "x1", "harness_gen_driver", "u-hash");
            }
            assert!(a.asks.shown().is_some() && a.run_on());
            a.chat_column = true;
            a.focus = Focus::Chat;
            let at = quiet();
            let key = |a: &mut App, code: KeyCode| {
                a.on_key(KeyEvent::new(code, KeyModifiers::NONE), at);
            };
            match way {
                "Enter, Cancel" => {
                    key(&mut a, KeyCode::Enter);
                    assert!(matches!(a.mode, Mode::Dialog(_)), "{name}: {}", said(&a));
                    key(&mut a, KeyCode::Esc);
                }
                "[Decline]" => {
                    let b = crate::view::tests::render(&mut a, 220, 50);
                    let hit = (a.hits.iter()).find(|(_, h)| matches!(h, Hit::Chat("decline")));
                    let r = hit.expect("the button").0;
                    assert_eq!(under(&b, r), "[Decline]");
                    a.press_chat("decline", at);
                }
                _ => {
                    key(&mut a, KeyCode::Esc);
                    assert!(a.run_ends() && a.asks.shown().is_some(), "{name}");
                    a.plan_run_stop(Stop::Esc);
                    a.recheck_run = None;
                    key(&mut a, KeyCode::Esc);
                }
            }
            assert!(a.asks.shown().is_none(), "{name}, {way}");
            assert!(transcript(&mut a).contains("✗ declined"), "{name}, {way}");
            assert_eq!(a.run_on(), way != "Esc, Esc", "{name}, {way}");
        }
    }
}

/// The places that keep a line on the screen from one frame to the next, and
/// open over everything else.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kept {
    /// The piece's menu, its first act chosen, whose reason is then said under
    /// the menu too.
    Menu,
    /// The tool's menu, which recommends its first act by the tool's Next step.
    ToolsMenu,
    PiecesCard,
    ToolsCard,
    RunsReport,
    Dialog(&'static str),
}

/// What such a place says; empty once it is closed.
fn kept_says(a: &App) -> String {
    match &a.mode {
        Mode::Normal => String::new(),
        Mode::Menu(m) => {
            let greyed = m.items.iter().filter_map(|i| i.greyed.clone());
            (m.reason.clone().into_iter())
                .chain(greyed)
                .chain(m.footer.clone())
                .collect::<Vec<_>>()
                .join("\n")
        }
        Mode::Explain { lines, .. } => lines.join("\n"),
        Mode::Dialog(c) => format!("{} {}", c.title, c.body.join(" ")),
        m => panic!("{m:?}"),
    }
}

/// Open it while the chat answers u-cache's question.
fn opens(a: &mut App, place: Kept) {
    a.mode = Mode::Normal;
    a.select(match place {
        Kept::ToolsCard | Kept::ToolsMenu => Selection::Project,
        _ => Selection::Unit("u-cache".into()),
    });
    match place {
        Kept::Menu | Kept::ToolsMenu => {
            let _ = a.open_menu();
            let Mode::Menu(m) = &mut a.mode else {
                panic!("no menu")
            };
            let is = |i: &crate::menu::Item| {
                (i.greyed.as_deref()).is_some_and(|g| g.contains("the chat is answering"))
            };
            match m.items.iter().position(is) {
                Some(at) => {
                    m.focus = at;
                    press(a, KeyCode::Enter);
                }
                // While its answer is judged, a command runs: the tool's acts
                // name that.
                None => assert!(a.running && place == Kept::ToolsMenu),
            }
        }
        Kept::PiecesCard | Kept::ToolsCard => a.open_explain(None),
        Kept::RunsReport => {
            // Its last run left the piece where it was.
            let rec = a.plan_report.as_mut().expect("the run's record");
            rec.pieces[0].outcome = crate::app::plan_report::Outcome::NotMoved;
            rec.pieces[0].reason = Some("the chat ended its reply".into());
            a.open_plan_report();
        }
        Kept::Dialog(which) => a.open_dialog(match which {
            "quit" => Purpose::Quit,
            "a new chat" => Purpose::NewChat,
            _ => Purpose::Switch(Action::BackToProject),
        }),
    }
    a.sync_chat_answering();
}

/// A line that stands on the screen follows what the chat does. While the chat
/// answers a piece's question and no run is on, each place that keeps a line
/// (the notice, the start screen's note, and each [`Kept`]) is made to say so,
/// and to name Ctrl-C in the chat where it does; then that passes, in each of
/// the ways it can; and in the next frame no line on the screen says it still.
/// With every read good, and with the project unread. Where nothing has passed,
/// each line stays.
#[test]
fn no_kept_line_says_that_the_chat_answers_once_it_does_not() {
    const ANSWERING: &str = "he chat is answering";
    type Passes = fn(&mut App, &Path);
    let passes: [(&str, Passes); 9] = [
        ("nothing", |_, _| {}),
        ("the reply ended", |a, _| turn_ends(a)),
        ("a Stop is on its way", |a, _| stops(a)),
        ("the chat ended by itself", |a, _| dies_by_itself(a)),
        ("a new chat", |a, _| a.chat_new_chat()),
        ("it asks the person", |a, _| {
            ask(a, "x1", "harness_gen_driver", "u-hash");
            assert!(a.asks.shown().is_some(), "{}", transcript(a));
        }),
        ("its answer is judged, its reply over", |a, _| {
            reply_ends_with(a, "r3");
            assert!(a.answer_judged("u-cache"));
        }),
        ("a run of the plan is on", |_, _| {}),
        ("a re-check is on", |a, _| re_check(a)),
    ];
    let places = [
        Kept::Menu,
        Kept::ToolsMenu,
        Kept::PiecesCard,
        Kept::ToolsCard,
        Kept::RunsReport,
        Kept::Dialog("quit"),
        Kept::Dialog("a new chat"),
        Kept::Dialog("leaving"),
    ];
    // What the notice says: Space on the piece, on the tool, a greyed act.
    let notices = ["Space on the piece", "Space on the tool", "a greyed act"];
    let mut wrong: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (n, (passing, pass)) in passes.iter().enumerate() {
        for ((k, place), reads) in (places.iter().enumerate()).flat_map(|p| [(p, true), (p, false)])
        {
            // While the project is unread and no run is on, no judging starts,
            // and what the chat asks for is refused at once.
            if !reads && (passing.contains("judged") || passing.contains("asks")) {
                continue;
            }
            let tmp = TmpDir::new("kept-line");
            // With no features nothing comes before the chat in the tool's
            // Next step.
            let (mut a, log) = started_without_features("kept-line", &tmp, RunChoice::Accept);
            match passing.contains("judged") {
                true => judged_now(&mut a, &log),
                false => at_the_answer(&mut a, &log),
            }
            let run = a.plan_run.take();
            let _mistake = (!reads).then(|| {
                let m = Mistake::in_config(&a);
                fails(&mut a, LoadWhy::Tick);
                m
            });
            let notice = notices[(n + k) % notices.len()];
            let what = format!("{passing}, {place:?}, {notice}, reads {reads}");
            a.focus = Focus::Files;
            a.sync_chat_answering();
            assert!(a.chat_answering("u-cache"), "{what}");
            // The start screen's note: Space there, which starts no run.
            a.start.up = true;
            press(&mut a, KeyCode::Char(' '));
            let note = a.start.note.clone().unwrap_or_default();
            a.start.up = false;
            opens(&mut a, *place);
            // The note goes with a key there.
            a.start.note = Some(note.clone());
            let open = kept_says(&a);
            let mode = std::mem::replace(&mut a.mode, Mode::Normal);
            // The notice, on its row.
            a.select(match notice {
                "Space on the tool" => Selection::Project,
                _ => Selection::Unit("u-cache".into()),
            });
            if notice == "a greyed act" {
                let it = (a.menu_items().into_iter())
                    .find(|i| i.greyed.as_deref().is_some_and(|g| g.contains(ANSWERING)));
                let _ = a.choose(&it.expect("a greyed act"));
            } else {
                press(&mut a, KeyCode::Char(' '));
            }
            let words = said(&a);
            a.mode = mode;
            if *place == Kept::ToolsMenu {
                a.select(Selection::Project);
                let recommended = open.starts_with("the chat is answering u-cache's question");
                assert_eq!(recommended, reads, "{what}");
            } else if *place != Kept::ToolsCard {
                a.select(Selection::Unit("u-cache".into()));
            }
            for (whose, text) in [
                (format!("{place:?}"), &open),
                (notice.to_string(), &words),
                ("the start screen's note".to_string(), &note),
            ] {
                if text.contains(ANSWERING) {
                    seen.insert(format!("{whose}, reads {reads}"));
                }
                if text.contains(CTRL_C_STOPS[0]) {
                    seen.insert(format!("{whose}, reads {reads}, Ctrl-C"));
                }
            }
            pass(&mut a, &log);
            if passing.contains("run of the plan") {
                a.plan_run = run;
            }
            // The next frame.
            let now = Instant::now();
            a.expire_notice(now);
            let over = !a.chat_answering("u-cache");
            assert_eq!(
                over,
                !passing.ends_with("nothing") && !passing.ends_with("is on"),
                "{what}"
            );
            // The first act is recommended as in a menu opened now. A chat that
            // ended by itself opens its own dialog in the menu's place.
            let reason = |a: &App| match &a.mode {
                Mode::Menu(m) => Some(m.reason.clone()),
                _ => None,
            };
            if let (Kept::ToolsMenu, Some(kept)) = (place, reason(&a)) {
                let menu = std::mem::replace(&mut a.mode, Mode::Normal);
                let _ = a.open_menu();
                let fresh = reason(&a).unwrap();
                a.mode = menu;
                // What is still so stays, also where a menu opened now would
                // recommend nothing: a run is on.
                if over || !passing.ends_with("is on") {
                    assert_eq!(kept, fresh, "{what}");
                }
                if *passing == "the reply ended" && reads {
                    assert_eq!(fresh.as_deref(), Some("u-cache waits for your answer"));
                    seen.insert("ToolsMenu, recommended again".to_string());
                }
            }
            let ctrl_c = !over && a.plan_run.is_none();
            // The report is drawn again, not closed.
            if *place == Kept::RunsReport {
                assert!(kept_says(&a).contains("What needs you"), "{what}");
            }
            let mut lines = vec![
                ("open", open, kept_says(&a)),
                ("notice", words, said(&a)),
                ("note", note, a.start.note.clone().unwrap_or_default()),
            ];
            lines.push(("screen", String::new(), screen_of(&mut a, 220, 50)));
            for (whose, was, now) in lines {
                let named = now.contains(CTRL_C_STOPS[0]) || now.contains("Ctrl-C there");
                if (over && now.contains(ANSWERING)) || (named && !ctrl_c) {
                    wrong.push(format!("{what}\n  [{whose}] {now}"));
                }
                if *passing == "nothing" && !was.is_empty() && was != now {
                    wrong.push(format!("{what}\n  [{whose}] {now}\n  was {was}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    // Each of them had such a line to lose, and all but the dialogs named the
    // key. While the project is unread the Next step is to read it again, and
    // the start screen starts nothing: neither says it then.
    let both = [
        "Menu",
        "ToolsMenu",
        "PiecesCard",
        "ToolsCard",
        "a greyed act",
    ];
    let read = [
        "RunsReport",
        "Space on the piece",
        "Space on the tool",
        "the start screen's note",
    ];
    let mut want = BTreeSet::new();
    for whose in both {
        want.insert(format!("{whose}, reads false"));
        want.insert(format!("{whose}, reads false, Ctrl-C"));
    }
    for whose in both.into_iter().chain(read) {
        want.insert(format!("{whose}, reads true"));
        want.insert(format!("{whose}, reads true, Ctrl-C"));
    }
    for which in ["quit", "a new chat", "leaving"] {
        want.insert(format!("Dialog({which:?}), reads false"));
        want.insert(format!("Dialog({which:?}), reads true"));
    }
    want.insert("ToolsMenu, recommended again".to_string());
    assert_eq!(seen, want);
}

/// The card of the piece and the card of the tool say each that the question
/// goes on once the project can be read, and not once it does not wait any
/// more: here the chat's reply ended with the answer that was kept.
#[test]
fn no_card_says_that_a_question_goes_on_once_it_does_not() {
    for (sel, says) in [
        (Selection::Unit("u-cache".into()), "Its question goes on"),
        (Selection::Project, "u-cache's question goes on"),
    ] {
        let tmp = TmpDir::new("kept-goes-on");
        let (mut a, log) = started_without_features("kept-goes-on", &tmp, RunChoice::Accept);
        at_the_answer(&mut a, &log);
        let _mistake = Mistake::in_config(&a);
        fails(&mut a, LoadWhy::Tick);
        answers(&mut a, &log);
        esc(&mut a);
        assert!(a.plan_run.is_none() && a.piece_waits_for_project("u-cache"));
        a.focus = Focus::Files;
        a.select(sel);
        a.sync_chat_answering();
        a.open_explain(None);
        a.expire_notice(Instant::now());
        assert!(kept_says(&a).contains(says), "{}", kept_says(&a));
        reply_ends_with(&mut a, "r3");
        a.expire_notice(Instant::now());
        let now = kept_says(&a);
        assert!(now.contains("Step as last read: "), "{now}");
        assert!(!now.contains("goes on once"), "{now}");
    }
}

/// An act that an open menu holds back for the chat, and offers no longer once
/// the chat is done: its reason says to open the menu again, and names no run,
/// for none was on.
#[test]
fn an_act_gone_from_an_open_menu_says_so() {
    let tmp = TmpDir::new("kept-gone");
    let (mut a, log) = started_without_features("kept-gone", &tmp, RunChoice::Accept);
    at_the_answer(&mut a, &log);
    no_run(&mut a);
    a.focus = Focus::Files;
    a.select(Selection::Unit("u-cache".into()));
    let _ = a.open_menu();
    let drop = |a: &App| {
        let Mode::Menu(m) = &a.mode else {
            panic!("no menu")
        };
        let is = |i: &&crate::menu::Item| i.action == Action::Act(Act::DropTry);
        m.items.iter().find(is).expect("the act").greyed.clone()
    };
    a.expire_notice(Instant::now());
    assert!(drop(&a).is_some_and(|why| why.contains("the chat is answering")));
    // Its try is over, and so is the reply.
    let u = a.snapshot.units.iter().position(|u| u.unit.id == "u-cache");
    a.snapshot.units[u.unwrap()].waiting.clear();
    turn_ends(&mut a);
    a.expire_notice(Instant::now());
    let why = drop(&a);
    assert_eq!(
        why.as_deref(),
        Some("this has changed — open the menu again")
    );
}

/// A piece with two tries that wait has a row for each in its menu, of one act:
/// once the reply ends each is that of its own try, and Enter on the second asks
/// about the second. A row that is of no try any more, or that nothing tells from
/// another, says to open the menu again.
#[test]
fn each_row_of_a_menu_stays_that_of_its_own_try() {
    const AGAIN: &str = "this has changed — open the menu again";
    for (name, second) in [
        ("two", "a-fedcba987654"),
        ("one is over", "a-fedcba987654"),
        ("alike", "a-0123ffffffff"),
    ] {
        let tmp = TmpDir::new("kept-two-tries");
        let (mut a, log) = started_without_features("kept-two-tries", &tmp, RunChoice::Accept);
        at_the_answer(&mut a, &log);
        no_run(&mut a);
        let u = (a.snapshot.units.iter()).position(|u| u.unit.id == "u-cache");
        let u = u.unwrap();
        let mut other = a.snapshot.units[u].waiting[0].clone();
        other.record.id = second.into();
        a.snapshot.units[u].waiting.push(other);
        a.focus = Focus::Files;
        a.select(Selection::Unit("u-cache".into()));
        let _ = a.open_menu();
        let drops = |a: &App| -> Vec<(usize, crate::menu::Item)> {
            let Mode::Menu(m) = &a.mode else {
                panic!("{name}: {:?}", a.mode)
            };
            let is = |(_, i): &(usize, &crate::menu::Item)| i.action == Action::Act(Act::DropTry);
            let rows = m.items.iter().enumerate().filter(is);
            rows.map(|(n, i)| (n, i.clone())).collect()
        };
        let before = drops(&a);
        assert_eq!(before.len(), 2, "{name}");
        assert!(before.iter().all(|(_, i)| i.greyed.is_some()), "{name}");
        if name == "one is over" {
            a.snapshot.units[u].waiting.remove(0);
        }
        turn_ends(&mut a);
        a.expire_notice(Instant::now());
        let after = drops(&a);
        if name != "two" {
            for (_, i) in after {
                assert_eq!(i.greyed.as_deref(), Some(AGAIN), "{name}: {}", i.label);
            }
            continue;
        }
        let tries = |rows: &[(usize, crate::menu::Item)]| -> Vec<(String, String)> {
            let of = |i: &crate::menu::Item| i.pending.as_ref().unwrap().attempt.clone().unwrap();
            rows.iter().map(|(_, i)| (i.label.clone(), of(i))).collect()
        };
        let label = |id: &str| format!("Drop the waiting try ({id}, its Rust)");
        let want = [
            (label("a-0123"), TRY.to_string()),
            (label("a-fedc"), second.to_string()),
        ];
        assert_eq!(tries(&after), want);
        let Mode::Menu(m) = &mut a.mode else {
            unreachable!()
        };
        m.focus = after[1].0;
        press(&mut a, KeyCode::Enter);
        let Mode::Dialog(c) = &a.mode else {
            panic!("{:?} {}", a.mode, said(&a))
        };
        assert!(matches!(&c.purpose, Purpose::Act(p) if p.attempt.as_deref() == Some(second)));
    }
}

/// A run that ends selects its piece. A menu open on another piece holds no act
/// of that one then: each row that said the run is on says to open it again.
#[test]
fn an_open_menu_takes_no_act_of_another_piece() {
    let tmp = TmpDir::new("kept-other-piece");
    let (mut a, _log) = started_without_features("kept-other-piece", &tmp, RunChoice::Accept);
    message(&mut a);
    a.plan_run.as_mut().unwrap().esc = true;
    assert_eq!(a.plan_running(), PLAN_ENDS);
    a.focus = Focus::Files;
    a.select(Selection::Unit("u-hash".into()));
    let _ = a.open_menu();
    a.expire_notice(Instant::now());
    let says = |a: &App, why: &str| -> BTreeSet<String> {
        let Mode::Menu(m) = &a.mode else {
            panic!("{:?}", a.mode)
        };
        let rows = m.items.iter().filter(|i| i.greyed.as_deref() == Some(why));
        rows.map(|i| i.label.clone()).collect()
    };
    let before = says(&a, PLAN_ENDS);
    a.plan_run_stop(Stop::Esc);
    assert_eq!(a.selection, Selection::Unit("u-cache".into()));
    // Its own menu has rows of the same words.
    let own: BTreeSet<String> = a.menu_items().into_iter().map(|i| i.label).collect();
    assert!(before.intersection(&own).count() > 0, "{before:?} {own:?}");
    a.expire_notice(Instant::now());
    assert_eq!(says(&a, "the run is over — open the menu again"), before);
}

/// The first act of the tool's menu was recommended for the question that the
/// chat answered. Once that is over and the tool's Next step is another act, it
/// is recommended no longer, and does not take that act's reason.
#[test]
fn an_act_that_is_no_longer_the_next_step_is_not_recommended() {
    let tmp = TmpDir::new("kept-next-step");
    let (mut a, log) = started_without_features("kept-next-step", &tmp, RunChoice::Accept);
    at_the_answer(&mut a, &log);
    no_run(&mut a);
    a.focus = Focus::Files;
    a.select(Selection::Project);
    let _ = a.open_menu();
    let first = |a: &App| match &a.mode {
        Mode::Menu(m) => (m.items[0].action.clone(), m.reason.clone()),
        m => panic!("{m:?}"),
    };
    let open = Action::OpenUnit("u-cache".into());
    let why = "the chat is answering u-cache's question".to_string();
    assert_eq!(first(&a), (open.clone(), Some(why)));
    let v = (a.snapshot.units.iter()).position(|u| u.unit.id == "u-hash");
    a.files.units[v.unwrap()].state = crate::files::UnitState::Failing;
    turn_ends(&mut a);
    a.expire_notice(Instant::now());
    assert_eq!(first(&a), (open, None));
    let _ = a.open_menu();
    let (act, reason) = first(&a);
    assert_eq!(act, Action::OpenUnit("u-hash".into()));
    assert!(reason.is_some());
}

/// The words of a command that paused for the chat's answer, on the status row
/// once that chat is gone: what became of the command, and not that the chat
/// answers. In each way the wait ends without the command going on. While the
/// wait is on, the row says what the chat does, also once its reply ended or it
/// did itself; and the words of another command stay as they are.
#[test]
fn a_command_that_did_not_go_on_is_not_said_to_be_paused() {
    const PAUSED: &str = "Paused: the chat answers turn 1 (";
    const OVER: &str = "Paused at turn 1 and did not go on (";
    type Ends = fn(&mut App);
    let ends: [(&str, Ends); 7] = [
        ("a new chat, no run on", |a| {
            no_run(a);
            a.chat_new_chat();
        }),
        ("a new chat beside a re-check", |a| {
            re_check(a);
            a.chat_new_chat();
        }),
        ("the run stops its chat", |a| {
            let next = "u-hash".to_string();
            a.plan_run.as_mut().unwrap().pieces.push(next);
            a.on_chat_event(ChatEvent::Foreign { gen: a.chat.gen }, Instant::now());
            let _ = a.plan_run_step(quiet());
        }),
        ("the run goes on to its next piece", |a| {
            let next = "u-hash".to_string();
            a.plan_run.as_mut().unwrap().pieces.push(next);
            turn_ends(a);
            for _ in 0..4 {
                let _ = a.plan_run_step(quiet());
            }
        }),
        ("the usage limit", |a| {
            limit_reached(a);
            let _ = a.plan_run_step(quiet());
            assert!(a.plan_run_paused_now());
        }),
        ("a Stop", |a| {
            no_run(a);
            stops(a);
        }),
        ("the chat ended by itself", |a| {
            no_run(a);
            dies_by_itself(a);
        }),
    ];
    for (name, end) in ends {
        let tmp = TmpDir::new("last-paused");
        let (mut a, log) = finishing_run("last-paused", &tmp, RunChoice::Accept);
        at_wall(&mut a, None);
        at_the_answer(&mut a, &log);
        assert!(last(&a).contains(PAUSED), "{name}: {}", last(&a));
        assert!(a.chat_pause.is_some(), "{name}");
        end(&mut a);
        a.mode = Mode::Normal;
        a.expire_notice(Instant::now());
        let waits = matches!(name, "a Stop" | "the chat ended by itself");
        assert_eq!(a.chat_pause.is_some(), waits, "{name}");
        let screen = screen_of(&mut a, 220, 50);
        assert!(!screen.contains(PAUSED), "{name}:\n{screen}");
        if waits {
            assert!(last(&a).contains(PAUSED), "{name}: hidden: {}", last(&a));
            // A new chat then says it too.
            a.chat_new_chat();
        }
        assert!(last(&a).contains(OVER), "{name}: {}", last(&a));
    }
    // Another command's words.
    let tmp = TmpDir::new("last-paused-other");
    let (mut a, log) = finishing_run("last-paused-other", &tmp, RunChoice::Accept);
    at_the_answer(&mut a, &log);
    no_run(&mut a);
    a.last = Some("Re-check u001-katajainen — GREEN (3 s)".into());
    a.chat_new_chat();
    assert_eq!(last(&a), "Re-check u001-katajainen — GREEN (3 s)");
}

/// A person's note to the model may hold any words, the cockpit's own too: the
/// dialog that shows it, and that dialog's card, stay as they are, and it can be
/// confirmed.
#[test]
fn a_persons_note_is_not_read_as_what_the_chat_does() {
    let tmp = TmpDir::new("kept-note");
    let (mut a, _log) = started_without_features("kept-note", &tmp, RunChoice::Accept);
    no_run(&mut a);
    let note = "the chat is answering; the plan run is stopping after this step";
    let p = a
        .act_argv(
            Act::Modify,
            Some("u001-katajainen"),
            Some("a-d6b377fb9257"),
            Some(note),
        )
        .expect("it can be changed");
    a.open_dialog(Purpose::Act(p));
    assert!(kept_says(&a).contains(note), "{}", kept_says(&a));
    arm(&mut a);
    let same = |a: &mut App| {
        let before = a.mode.clone();
        for _ in 0..3 {
            a.expire_notice(Instant::now());
            assert_eq!(a.mode, before);
        }
    };
    same(&mut a);
    let dialog = a.mode.clone();
    press(&mut a, KeyCode::Char('i'));
    assert!(matches!(a.mode, Mode::Explain { .. }) && kept_says(&a).contains(note));
    same(&mut a);
    a.mode = dialog;
    let Command::Spawn(p) = press(&mut a, KeyCode::Char('y')) else {
        panic!("{:?} {}", a.mode, said(&a))
    };
    assert_eq!(p.act, Act::Modify);
}

/// The card of a dialog on the chat goes with what it says, and the dialog under
/// it says what is so in that same frame.
#[test]
fn a_dialog_under_its_card_is_asked_again_with_it() {
    for purpose in [
        Purpose::Quit,
        Purpose::NewChat,
        Purpose::Switch(Action::BackToProject),
    ] {
        let tmp = TmpDir::new("kept-under");
        let (mut a, log) = started_without_features("kept-under", &tmp, RunChoice::Accept);
        at_the_answer(&mut a, &log);
        no_run(&mut a);
        a.open_dialog(purpose);
        press(&mut a, KeyCode::Char('i'));
        a.expire_notice(Instant::now());
        assert!(matches!(a.mode, Mode::Explain { .. }));
        assert!(kept_says(&a).contains("The chat is answering"));
        turn_ends(&mut a);
        a.expire_notice(Instant::now());
        assert!(matches!(a.mode, Mode::Dialog(_)), "{:?}", a.mode);
        assert!(!kept_says(&a).contains("is answering"), "{}", kept_says(&a));
    }
}
