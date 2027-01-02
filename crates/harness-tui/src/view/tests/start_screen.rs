//! The start screen in the cockpit (DECISIONS 2026-12-18): each state on a
//! real fixture drawn through the cockpit's own `draw` at 80 by 24, the
//! model by itself (its counts, its plural, "To go" after two pieces, the
//! paused note), Space on "Before you start" leaving the same run as `y`
//! in "Run the plan?", a guard's refusal, `d` and `s`, a box opening over
//! it and closing back to it, a click on its action and none reaching a
//! hidden pane, its motion, and the settings file's two names. Set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::*;
use crate::app::asks::tests::{press, said, MODEL};
use crate::app::plan_run::{Consent, PlanRun, RunChoice, Spent};
use crate::app::start_view::{
    Counts, FRAME_EVERY, PIECES_TITLE, REST_AFTER, REST_FRAME, RUN_ACCEPTS, RUN_STOPS_ON,
};
use crate::app::{Focus, Hit};
use crate::files::UnitState;
use crate::frames::{BUSY_WAIT, IDLE_WAIT};
use crate::testutil::TmpDir;
use crate::tree::Selection;
use std::path::Path;

const ZOPFLI: &str = "targets/zopfli";

/// Print `screen` when asked to (reading the drawings by eye).
pub(super) fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// The screen at 80 by 24, printed when asked.
pub(super) fn screen(app: &mut App, what: &str) -> String {
    let s = text(&render(app, 80, 24));
    show(what, &s);
    s
}

/// `app` with the start screen up, motion off (the drawings steady), its
/// home the scratch folder's parent so paths read `~/…`.
pub(super) fn up(mut app: App) -> App {
    app.home = app.config.target.parent().map(Path::to_path_buf);
    app.start.motion = false;
    app.start_open(Instant::now());
    app
}

/// zopfli with its chat live (a sink) and idle.
pub(super) fn live_app(tag: &str, tmp: &TmpDir) -> App {
    let mut a = app_of(ZOPFLI, tag);
    a.chat_on = true;
    a.chat.test_live(&tmp.0, MODEL);
    a.chat.turn = false;
    a
}

/// [`live_app`] with the start screen up.
pub(super) fn live(tag: &str, tmp: &TmpDir) -> App {
    up(live_app(tag, tmp))
}

/// What `app`'s run will do, from its public fields: its pieces, where it
/// is, its choice, its stop, and what it may write (the folder beside the
/// project, by its name).
fn run_of(app: &App) -> (Vec<String>, usize, RunChoice, bool, String) {
    let run: &PlanRun = app.plan_run.as_ref().expect("a run");
    let finish = match &run.finish {
        Consent::Named { folder, name } => format!(
            "beside the project: {}, as {name}",
            *folder == super::rust_program::beside(&app.config.target)
        ),
        other => format!("{other:?}"),
    };
    (run.pieces.clone(), run.at, run.choice, run.esc, finish)
}

// The states, drawn.

/// e. A project not read yet: the begin screen; Space begins the chain
/// (the check-up first), the screen staying up.
#[test]
fn the_begin_screen() {
    let (_tmp, root) = super::project::project("start-begin");
    let mut app = up(super::project::cockpit(&root));
    let s = screen(&mut app, "begin");
    assert!(
        s.contains("your C program, moved to Rust piece by piece"),
        "{s}"
    );
    assert!(s.contains("Check this computer"), "{s}");
    assert!(s.contains("Read your C"), "{s}");
    assert!(s.contains("leave your C as it is:"), "{s}");
    assert!(!s.contains("change nothing"), "{s}");
    assert!(s.contains("▶  press Space to begin"), "{s}");
    assert!(!s.contains("Files"), "no pane: {s}");
    press(&mut app, KeyCode::Char(' '));
    assert!(app.start.up);
    assert!(app.start.chain.as_ref().is_some_and(|c| c.check));
    assert!(screen(&mut app, "begin, Space").contains("Esc  stop after this step"));
}

/// c. A plan, the chat ready: "Before you start", Space starts the run;
/// `i` lists every piece.
#[test]
fn before_you_start() {
    let tmp = TmpDir::new("start-before");
    let mut app = live("start-before", &tmp);
    let s = screen(&mut app, "before you start");
    // zopfli has one piece in Rust already: the heading says go on.
    assert!(s.contains("Go on"), "{s}");
    assert!(s.contains("1 in Rust · 10 to go"), "{s}");
    assert!(s.contains("Your C"), "{s}");
    assert!(s.contains("Moves"), "{s}");
    assert!(s.contains("then the one that holds main, last"), "{s}");
    assert!(s.contains("Who writes"), "{s}");
    // No tick and no "signed in": nothing has checked the sign-in yet.
    assert!(
        s.contains("Who writes    Claude Code, with its own sign-in\n"),
        "{s}"
    );
    assert!(
        s.contains("its sign-in is checked when the chat starts"),
        "{s}"
    );
    assert!(!s.contains("signed in"), "{s}");
    // The scratch folder's long name cuts the line's end here.
    assert!(
        s.contains("Written to    ~/harness-tui-start-before-"),
        "{s}"
    );
    assert!(s.contains("-rust (its own"), "{s}");
    assert!(
        s.contains("not measured yet: the first pieces will tell"),
        "{s}"
    );
    assert!(s.contains("▶  press Space to go on with the run\n"), "{s}");
    // What a run does to the pieces, and what stops it, where Space starts it.
    assert!(
        s.contains(&format!(
            "The run       {RUN_ACCEPTS}\n{:22}{RUN_STOPS_ON}\n",
            ""
        )),
        "{s}"
    );
    // The repairs are the project's settings, read and not assumed.
    let words = |app: &mut App, what: &str| {
        let s = screen(app, what);
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    (app.driver_repairs, app.migrate_turns) = (3, 4);
    let s = words(&mut app, "before you start, the usual repairs");
    assert!(
        s.contains(
            "A model writes the Rust, and test programs where needed: one try each, and up to 3 \
             repairs."
        ),
        "{s}"
    );
    (app.driver_repairs, app.migrate_turns) = (2, 6);
    let s = words(&mut app, "before you start, other repairs");
    assert!(
        s.contains(
            "A model writes the Rust, and test programs where needed. One try each, and up to 2 \
             repairs for a test program, 5 for the Rust."
        ),
        "{s}"
    );
    // One is "1 repair", and none is none.
    for (driver, turns, want) in [
        (1, 2, "One try each, and up to 1 repair."),
        (
            1,
            1,
            "One try each, and up to 1 repair for a test program, none for the Rust.",
        ),
        (
            0,
            2,
            "One try each, and no repairs for a test program, 1 for the Rust.",
        ),
        (0, 1, "One try each, and no repairs."),
    ] {
        (app.driver_repairs, app.migrate_turns) = (driver, turns);
        let s = words(&mut app, "before you start, one repair or none");
        assert!(
            s.to_lowercase().contains(&want.to_lowercase()),
            "{want}: {s}"
        );
    }
    // None in Rust: "Before you start", Space starts.
    for info in &mut app.files.units {
        if info.state.in_rust() {
            info.state = UnitState::NoTestProgram;
        }
    }
    let s = screen(&mut app, "before you start, none in Rust");
    assert!(s.contains("Before you start"), "{s}");
    assert!(s.contains("in the plan's order"), "{s}");
    assert!(s.contains("▶  press Space to start the run\n"), "{s}");
    // `i`: every piece and what a run would do with it.
    press(&mut app, KeyCode::Char('i'));
    let Mode::Explain { title, lines, .. } = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(title, PIECES_TITLE);
    assert_eq!(lines.len(), app.snapshot.units.len() + 1, "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("a run makes its Rust, last: it holds the program's start")),
        "{lines:?}"
    );
    let s = screen(&mut app, "before you start, i");
    assert!(s.contains("The pieces"), "{s}");
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal) && app.start.up);
}

/// c, the chat off: "Who writes" says so, with the way out, and there is
/// no action; Space does nothing.
#[test]
fn before_you_start_with_the_chat_off() {
    let mut app = up(app_of(ZOPFLI, "start-before-off"));
    app.chat_on = false;
    let s = screen(&mut app, "before you start, chat off");
    assert!(
        s.contains("Who writes") && s.contains("the chat is off"),
        "{s}"
    );
    assert!(!s.contains("▶"), "no action: {s}");
    assert!(!s.contains(RUN_ACCEPTS), "no run starts from here: {s}");
    // The way out wraps in the value column, whole: never cut before
    // the word the person needs.
    assert!(!s.contains("without…"), "{s}");
    let line = s.lines().find(|l| l.contains("Who writes")).unwrap();
    let col = line[..line.find('⚠').unwrap()].chars().count();
    let last = s.lines().find(|l| l.contains("--no-chat")).unwrap();
    assert_eq!(last.chars().position(|c| c != ' '), Some(col), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert!(app.plan_run.is_none() && app.start.up);
}

/// a. A run on: the running screen, its cells and rows.
#[test]
fn the_running_screen() {
    let tmp = TmpDir::new("start-running");
    let mut app = live("start-running", &tmp);
    press(&mut app, KeyCode::Char(' '));
    assert!(app.plan_run.is_some(), "{}", said(&app));
    assert!(app.start.up, "the screen stays up while the run goes on");
    let s = screen(&mut app, "running, its first piece");
    assert!(s.contains("Now"), "{s}");
    assert!(s.contains("stop after this step"), "{s}");
    assert!(s.contains("watch every step"), "{s}");
    assert!(!s.contains("▶"), "no action: {s}");
    assert!(!s.contains("To go"), "{s}");
    // Two pieces ended (one in Rust, one not moved): Last, So far, To go.
    let first = {
        let run = app.plan_run.as_mut().unwrap();
        let (a, b) = (run.pieces[0].clone(), run.pieces[1].clone());
        run.at = 2;
        run.accepted.push(a.clone());
        run.not_moved
            .push((b.clone(), "its try failed three times".into()));
        run.spent.push((
            a.clone(),
            Spent {
                secs: 600.0,
                usd: Some(1.5),
            },
        ));
        run.spent.push((
            b,
            Spent {
                secs: 1200.0,
                usd: Some(2.0),
            },
        ));
        a
    };
    let i = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == first)
        .unwrap();
    app.files.units[i].state = UnitState::Migrated(crate::files::Origin::Pipeline);
    let s = screen(&mut app, "running, two pieces ended");
    assert!(s.contains("Last"), "{s}");
    assert!(s.contains("was not moved"), "{s}");
    assert!(s.contains("So far"), "{s}");
    assert!(s.contains("To go") && s.contains("at this pace"), "{s}");
    // zopfli's piece in Rust before the run, and the one it accepted.
    assert!(s.contains("2 in Rust · 1 needs you · 8 to go"), "{s}");
}

/// What a running step says of itself answers no key: in a small window it goes
/// before the facts. What Esc did answers one, and stays.
#[test]
fn a_steps_own_note_goes_before_the_facts() {
    let tmp = TmpDir::new("start-note");
    let mut app = live("start-note", &tmp);
    press(&mut app, KeyCode::Char(' '));
    assert!(app.plan_run.is_some());
    let small = |app: &mut App, what: &str| {
        // The first height at which the note or the fact is gone.
        let note = app.start_model(app.now).note.expect(what);
        (4..=24)
            .rev()
            .map(|h| text(&render(app, 80, h)))
            .find(|s| !(s.contains(&note) && s.contains("Now  ")))
            .map(|s| (s.contains(&note), s.contains("Now  ")))
    };
    let id = app.plan_run.as_ref().unwrap().pieces[0].clone();
    let step = app.act_argv(Act::Verify, Some(&id), None, None).unwrap();
    app.on_spawned(&step);
    assert!(!app.start_model(app.now).said);
    assert_eq!(small(&mut app, "the step's"), Some((false, true)));
    press(&mut app, KeyCode::Esc);
    let model = app.start_model(app.now);
    assert_eq!(model.note.as_deref(), Some("stopping after this step"));
    assert!(model.said);
    assert_eq!(small(&mut app, "what Esc did"), Some((true, false)));
}

/// a, paused at the usage limit: the crab asleep, the pause line the note.
#[test]
fn the_running_screen_paused() {
    let tmp = TmpDir::new("start-paused");
    let mut app = live("start-paused", &tmp);
    press(&mut app, KeyCode::Char(' '));
    app.plan_run_pause_for_test("13:00");
    let model = app.start_model(Instant::now());
    assert_eq!(model.mood, crate::start::Mood::Asleep);
    // The fullest of the pause's sentences: it fits in two lines at 80.
    let note = model.note.clone().unwrap();
    assert!(
        note.starts_with("Paused: Claude Code's usage limit is reached"),
        "{note}"
    );
    assert!(note.contains("goes on at 13:00 · Esc ends it"), "{note}");
    let s = screen(&mut app, "running, paused");
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains(&note), "{s}");
}

/// The zopfli copy finished and written to its own folder.
pub(super) fn written(tag: &str) -> App {
    use super::rust_program::{accept_start, all_in_rust, beside, write_marker, write_record};
    let root = crate::testutil::scratch_target(ZOPFLI, tag);
    accept_start(&root);
    write_marker(&beside(&root), "zopfli_bin");
    write_record(&root, &beside(&root), "zopfli_bin", false, 0);
    let app = crate::app::tests::app_of_path(&root);
    let mut app = super::inputs::with_report(&app, |_| {});
    all_in_rust(&mut app);
    up(app)
}

/// b. Finished and written: the end, the crab glad, no action.
#[test]
fn the_end() {
    let mut app = written("start-end");
    let s = screen(&mut app, "the end");
    assert!(s.contains("is in Rust ✓"), "{s}");
    assert!(s.contains("Done"), "{s}");
    assert!(s.contains("each checked against your C"), "{s}");
    assert!(s.contains("Real inputs"), "{s}");
    assert!(
        s.contains("Written to    ~/harness-tui-start-end-") && s.contains("-rust: build it there"),
        "{s}"
    );
    assert!(
        s.contains("Not proved    anything your test programs and real inputs never ran"),
        "{s}"
    );
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("nor whether the C itself is right; no person has reviewed the Rust"),
        "{s}"
    );
    assert!(!s.contains("▶"), "nothing to do: {s}");
    assert_eq!(
        app.start_model(Instant::now()).mood,
        crate::start::Mood::Glad
    );
}

/// d. Pieces left and a run would take none: Needs you; Space opens the
/// first.
#[test]
fn needs_you() {
    let mut app = up(app_of(ZOPFLI, "start-needs"));
    for info in &mut app.files.units {
        info.state = UnitState::Failing;
    }
    let s = screen(&mut app, "needs you");
    assert!(s.contains("Needs you"), "{s}");
    assert!(s.contains("the judge said no at its last check"), "{s}");
    assert!(!s.contains("--retry") && !s.contains("harness "), "{s}");
    let first = app
        .start_model(Instant::now())
        .action
        .unwrap()
        .strip_prefix("press Space to open ")
        .unwrap()
        .to_string();
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.start.up);
    assert_eq!(app.selection, Selection::Unit(first));
}

// The model by itself.

/// The counts' line: a part that is zero left out, the plural.
#[test]
fn the_counts_line() {
    let c = |done, needs, to_go, stay| {
        Counts {
            done,
            needs,
            to_go,
            stay,
        }
        .line()
    };
    assert_eq!(c(7, 1, 11, 0), "7 in Rust · 1 needs you · 11 to go");
    assert_eq!(c(7, 3, 11, 0), "7 in Rust · 3 need you · 11 to go");
    assert_eq!(c(0, 0, 19, 0), "19 to go");
    assert_eq!(c(18, 0, 0, 1), "18 in Rust · 1 stays C");
    assert_eq!(c(2, 0, 0, 2), "2 in Rust · 2 stay C");
}

/// The model's facts as `label: value`.
fn facts(app: &App) -> Vec<String> {
    app.start_model(Instant::now())
        .rows
        .iter()
        .filter_map(|r| match r {
            crate::start::Row::Fact { label, value, .. } => Some(format!("{label}: {value}")),
            _ => None,
        })
        .collect()
}

/// "To go" only once two pieces have ended: the mean of their times by
/// the pieces left.
#[test]
fn to_go_only_after_two_pieces() {
    let tmp = TmpDir::new("start-to-go");
    let mut app = live("start-to-go", &tmp);
    press(&mut app, KeyCode::Char(' '));
    {
        let run = app.plan_run.as_mut().unwrap();
        let a = run.pieces[0].clone();
        run.at = 1;
        run.spent.push((
            a,
            Spent {
                secs: 600.0,
                usd: None,
            },
        ));
    }
    let one = facts(&app);
    assert!(!one.iter().any(|r| r.starts_with("To go")), "{one:?}");
    let n = {
        let run = app.plan_run.as_mut().unwrap();
        let b = run.pieces[1].clone();
        run.at = 2;
        run.spent.push((
            b,
            Spent {
                secs: 1800.0,
                usd: None,
            },
        ));
        run.pieces.len()
    };
    let two = facts(&app);
    // 20 min a piece, by the pieces left.
    let want = format!(
        "To go: about {} at this pace",
        App::plan_run_time_words(1200.0 * (n - 2) as f64)
    );
    assert!(two.contains(&want), "{two:?} / {want}");
}

// Space as `y`, a refusal, the keys.

/// Space on "Before you start" leaves the run `y` in "Run the plan?"
/// leaves: the same pieces, choice and consent to write.
#[test]
fn space_starts_the_run_as_y_does() {
    let tmp = TmpDir::new("start-as-y");
    let mut by_y = live_app("start-as-y-1", &tmp);
    by_y.focus = Focus::Files;
    by_y.select(Selection::Project);
    press(&mut by_y, KeyCode::Char(' '));
    assert!(matches!(&by_y.mode, Mode::Dialog(_)), "{:?}", by_y.mode);
    arm(&mut by_y);
    press(&mut by_y, KeyCode::Char('y'));
    let tmp2 = TmpDir::new("start-as-y-2");
    let mut by_space = live("start-as-y-2", &tmp2);
    press(&mut by_space, KeyCode::Char(' '));
    assert!(by_y.plan_run.is_some(), "y started it: {}", said(&by_y));
    assert!(by_space.plan_run.is_some(), "Space: {}", said(&by_space));
    assert_eq!(run_of(&by_y), run_of(&by_space));
    let (_, _, choice, _, finish) = run_of(&by_space);
    assert_eq!(choice, RunChoice::Accept);
    assert_eq!(finish, "beside the project: true, as zopfli_bin");
    assert!(matches!(by_space.mode, Mode::Normal));
}

/// A guard that refuses: its words are the note and nothing starts; the
/// next key clears it.
#[test]
fn a_guards_refusal_is_the_note() {
    let tmp = TmpDir::new("start-guard");
    let mut app = live("start-guard", &tmp);
    // A command running: the run's guard refuses it.
    app.running = true;
    press(&mut app, KeyCode::Char(' '));
    assert!(app.plan_run.is_none());
    let note = app.start.note.clone().expect("a refusal");
    assert_eq!(note, "a command is running (one at a time)");
    let s = screen(&mut app, "before you start, refused");
    assert!(s.contains(&note), "{s}");
    assert!(app.start.up && matches!(app.mode, Mode::Normal));
    press(&mut app, KeyCode::Char('x'));
    assert!(app.start.note.is_none());
}

/// `d` shows every step, `s` brings the screen back; help says so; every
/// other key does nothing.
#[test]
fn d_and_s() {
    let mut app = up(app_of(ZOPFLI, "start-d-s"));
    let sel = app.selection.clone();
    for c in ['a', 'm', 'x', 'g', 'c', 'e', 'r'] {
        assert_eq!(key(&mut app, c), Command::None, "{c}");
        assert!(app.start.up && matches!(app.mode, Mode::Normal), "{c}");
    }
    assert_eq!(app.selection, sel);
    key(&mut app, 'd');
    assert!(!app.start.up);
    assert!(screen(&mut app, "d").contains("Files"));
    key(&mut app, 's');
    assert!(app.start.up);
    // Help's key list says so, further down.
    key(&mut app, '?');
    let found = (0..120).any(|_| {
        code(&mut app, KeyCode::Down);
        text(&render(&mut app, 120, 40)).contains("the start screen: the whole journey")
    });
    assert!(found, "{}", text(&render(&mut app, 120, 40)));
}

/// Help and the log open over the start screen and close back to it.
#[test]
fn a_box_opens_over_it_and_closes_back() {
    let mut app = up(app_of(ZOPFLI, "start-boxes"));
    key(&mut app, '?');
    assert!(matches!(app.mode, Mode::Help { .. }));
    let s = screen(&mut app, "help over it");
    assert!(!s.contains("Files"), "{s}");
    code(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal) && app.start.up);
    key(&mut app, 'L');
    assert!(matches!(app.mode, Mode::Log { .. }));
    screen(&mut app, "the log over it");
    code(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal) && app.start.up);
}

/// A click on the action does what Space does; a click where a pane
/// would be reaches nothing.
#[test]
fn a_click_on_the_action_and_none_on_a_hidden_pane() {
    let (_tmp, root) = super::project::project("start-click");
    let mut app = up(super::project::cockpit(&root));
    render(&mut app, 80, 24);
    assert_eq!(app.hits.len(), 1, "{:?}", app.hits);
    assert!(drawn(&app, &Hit::Next));
    let sel = app.selection.clone();
    let t = Instant::now();
    for (i, at) in [(2, 2), (40, 12), (70, 20), (1, 23)]
        .into_iter()
        .enumerate()
    {
        if app.hits.iter().any(|(r, _)| r.contains(at.into())) {
            continue;
        }
        click(&mut app, at, t + ms(600 * i as u64));
        assert!(app.start.up, "{at:?}");
        assert!(matches!(app.mode, Mode::Normal), "{at:?}: {:?}", app.mode);
        assert_eq!(app.selection, sel, "{at:?}");
    }
    click_on(&mut app, &Hit::Next, t + ms(5000));
    assert!(app.start.chain.is_some(), "the action begins the chain");
}

// The motion.

/// The frame counts every 150 ms from the opening; it rests after a
/// minute without a key (no run on); with motion off it is never counted
/// and nothing redraws for it.
#[test]
fn the_frames_the_rest_and_motion_off() {
    // An action shown (the begin screen's): something moves once the
    // title has lit; no chat, so nothing else keeps the wait short.
    let (_tmp, root) = super::project::project("start-frames");
    let mut app = super::project::cockpit(&root);
    let t0 = Instant::now();
    app.now = t0;
    app.start_open(t0);
    assert_eq!(app.start_frame(t0), 0);
    assert_eq!(app.start_frame(t0 + FRAME_EVERY * 3 + ms(10)), 3);
    // Moving: the pacer sees each frame; the input wait is short.
    render(&mut app, 80, 24);
    let t1 = t0 + FRAME_EVERY;
    assert!(app.start_moving(t1));
    assert_ne!(app.face(t1), app.face(t1 + FRAME_EVERY));
    app.frame_now = Some(t1);
    assert_eq!(app.input_wait(false), BUSY_WAIT);
    // The first second, in which Space waits, over.
    crate::app::tests::a_moment_later(&mut app);
    // A minute without a key: resting at a lit frame, nothing to redraw.
    let rest = t0 + REST_AFTER + ms(1);
    assert_eq!(app.start_frame(rest), REST_FRAME);
    assert_eq!(REST_FRAME % 2, 0, "a lit frame");
    assert!(!app.start_moving(rest));
    assert_eq!(app.face(rest), app.face(rest + FRAME_EVERY * 5));
    app.frame_now = Some(rest);
    assert_eq!(app.input_wait(false), IDLE_WAIT);
    // A key wakes it.
    app.now = rest;
    assert!(app.start_moving(rest + FRAME_EVERY));
    // Motion off: frame 0 always, nothing redraws for it.
    app.start.motion = false;
    app.now = t0;
    assert_eq!(app.start_frame(t1 + FRAME_EVERY * 7), 0);
    assert_eq!(app.start_face(t1).0, None);
    assert_eq!(app.face(t1), app.face(t1 + FRAME_EVERY * 7));
    app.frame_now = Some(t1);
    assert_eq!(app.input_wait(false), IDLE_WAIT);
}

/// An `App` made by the tests opens on every step.
#[test]
fn an_app_opens_on_every_step() {
    let app = app_of(ZOPFLI, "start-default");
    assert!(!app.start.up && app.start.motion);
}

// The settings file.

/// `open` and `motion` read, and refused when misspelt.
#[test]
fn the_settings_files_two_names() {
    use crate::theme::parse_settings;
    let s = parse_settings("open = \"steps\"\nmotion = false\n", "settings.toml");
    assert_eq!((s.open_steps, s.motion), (Some(true), Some(false)));
    assert!(s.refused.is_empty(), "{:?}", s.refused);
    let s = parse_settings("open = \"start\"\nmotion = true\n", "settings.toml");
    assert_eq!((s.open_steps, s.motion), (Some(false), Some(true)));
    let s = parse_settings("open = \"stpes\"\nmotion = \"no\"\n", "settings.toml");
    assert_eq!((s.open_steps, s.motion), (None, None));
    assert_eq!(s.refused.len(), 2, "{:?}", s.refused);
    assert!(
        s.refused
            .iter()
            .any(|r| r.contains("\"start\" or \"steps\"")),
        "{:?}",
        s.refused
    );
    assert!(
        s.refused.iter().any(|r| r.contains("not true or false")),
        "{:?}",
        s.refused
    );
    let s = parse_settings("motoin = false\n", "settings.toml");
    assert!(s.motion.is_none());
    assert!(
        s.refused[0].contains("only [theme], [colors], files_width, open and motion are"),
        "{:?}",
        s.refused
    );
}
