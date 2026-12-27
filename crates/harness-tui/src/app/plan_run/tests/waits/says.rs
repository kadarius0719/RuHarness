//! What every place says of the chat, of the run and of what runs, in every
//! state the three can be in together.

use super::*;
use crate::app::recheck_run::RecheckRun;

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
    if a.snapshot
        .unit("u-cache")
        .is_some_and(|u| u.attempts.iter().any(|t| t.record.id == TRY))
    {
        rows.push(Selection::Attempt("u-cache".into(), TRY.into()));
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
    a.start.up = false;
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

/// Every state of three things: what runs, where the chat is, and whether the
/// project can be read (every read good is the control). In each, what every
/// place says is so, and no two places disagree.
///
/// Why each is so: the chat waits for the project exactly while a request of
/// its is kept until a read is good, and a command it asked for is what it
/// waits for while that runs; a run stands still for the project only while no
/// command runs; a person's Stop ends the plan's run and leaves the question
/// to them.
#[test]
fn no_two_places_disagree_on_the_chat_and_the_run() {
    let mut wrong: Vec<String> = Vec::new();
    for cell in cells() {
        let mut at_other_times: Vec<(String, String)> = Vec::new();
        for reads in [true, false] {
            let what = format!(
                "{:?}, {:?} {}, reads {reads}",
                cell.runs, cell.chat, cell.how
            );
            let tmp = TmpDir::new("plan-says");
            let (mut a, log) = finishing_run("plan-says", &tmp, RunChoice::Accept);
            (cell.to)(&mut a, &log);
            let _mistake = (!reads).then(|| {
                let m = Mistake::in_config(&a);
                fails(&mut a, LoadWhy::Tick);
                m
            });
            (cell.comes)(&mut a, &log);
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
            let kept = cell.chat == Chat::Asked && (cell.beside || !cell.persons);
            let held = kept && !reads && cell.runs != AtWork::TheChats;
            let stands = !reads && run_on && !command;
            let answers = cell.question && !held;
            // A paused run waits for the reset too: a read alone lets nothing
            // of the piece go on.
            let piece_waits = !reads && !answers && (held || (stands && !cell.paused));
            // With a good read the run takes or declines what it asks for in a
            // moment, and the title says so of the turn until then.
            let thinks = cell.chat == Chat::Thinking || (cell.chat == Chat::Asked && reads);
            if a.chat_held() != held {
                wrong.push(format!("{what}\n  held is {}", !held));
            }
            // What is said, and whether it may be.
            let only: [(&[&str], bool); 8] = [
                (HELD, held),
                (PIECE_WAITS, piece_waits),
                (ANSWERS, answers),
                (COMMAND, command),
                (RUN_WAITS_SAYS, stands),
                (UNREAD, !reads),
                (&["thinking"], thinks),
                (&["stopping"], cell.chat == Chat::Stopping),
            ];
            // Its answer is judged by the command that runs, and the chat is
            // not at it any more: the reply that gave it ended, or was stopped.
            let judged = cell.judged;
            // Its answer is here: it is not told anything first.
            let answered = cell.chat == Chat::Asked && cell.question;
            // Another piece's re-check is not at work on its try.
            let on_it = command && !cell.anothers;
            // The question is somebody else's than the person's.
            let elses = answers || (cell.question && held) || judged;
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
                    if let Some(line) = says(words, of) {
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
            if cell.persons {
                must("the chat's title", "waiting for you");
                must("the chat's clocks", "waits for you");
            } else if held {
                must("the chat's title", "waiting for the project");
            }
            if cell.chat == Chat::Stopping && cell.runs != AtWork::TheChats {
                must("the chat's title", "stopping…");
            }
            if cell.paused && !reads {
                must("the start screen", "usage limit's reset, and until");
                must("the live row", "usage limit's reset, and until");
            }
            if held && cell.question {
                must("the piece's word", "waits for the project");
                must("the dialog, a new chat", "waits for the project?");
            }
            if cell.runs == AtWork::TheChats {
                must("the chat's title", "running a command for the chat");
            }
            if command {
                must("the live row", "running —");
            }
            if stands {
                must("the standing line", " waits.");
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
}
