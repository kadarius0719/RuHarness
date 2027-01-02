//! A moment before Space acts on a start screen that has just changed by
//! itself: each of the changes a run, a check, a read or a command brings, and
//! the first screen when the cockpit starts. A Space pressed out of habit
//! starts nothing and is told so; one pressed a second later does what the
//! bottom line says. After a key of the person's own nothing waits.
//!
//! The keys here are read through the loop's own step at a time the test
//! gives, without the shared helper that waits for the others
//! ([`crate::app::tests::a_moment_later`]).

use super::inputs_said::{changed, ASKS_AGAIN};
use super::start_chat::{chat_idle, problem};
use super::start_recheck::readme_shape;
use super::start_screen::{live, up};
use super::unread::{lands, unread};
use super::*;
use crate::app::asks::tests::press;
use crate::app::recheck_run::RecheckRun;
use crate::app::start_view::chain::Failed;
use crate::app::start_view::moment::MOMENT;
use crate::app::Hit;
use crate::chat::Trouble;
use crate::files::UnitState;
use crate::frames::{BUSY_WAIT, IDLE_WAIT};
use crate::project::tests::{map_text, write_map};
use crate::testutil::TmpDir;
use crate::theme::{style, Role};

const TO_RUN: &str = "to go on with the run";

/// A frame at `t`, and the loop's look after it, no input waiting.
fn frame(app: &mut App, t: Instant) -> String {
    app.set_frame_clock(t);
    let screen = text(&render(app, 80, 24));
    app.arm(t, false);
    screen
}

/// A key read at `t`, as the loop reads it.
fn at(app: &mut App, code: KeyCode, t: Instant) -> Command {
    app.on_event(TermEvent::Key(KeyEvent::from(code)), t, Duration::ZERO)
}

fn space(app: &mut App, t: Instant) -> Command {
    at(app, KeyCode::Char(' '), t)
}

/// What Space did: nothing at all, or the start of something.
fn nothing_started(app: &App, did: &Command) -> bool {
    *did == Command::None
        && app.start.up
        && app.plan_run.is_none()
        && app.recheck_run.is_none()
        && !app.start_chain_on()
        && matches!(app.mode, Mode::Normal)
}

/// The screen has just changed by itself: a Space half a second after the
/// frame that shows it starts nothing and is told `again`, and the second then
/// runs from that Space; after it, Space does it.
fn waits_then_does(app: &mut App, again: &str) -> Command {
    let t = app.now + ms(10_000);
    let s = frame(app, t);
    let line = s.lines().find(|l| l.contains('▶'));
    let line = line.unwrap_or_else(|| panic!("no action:\n{s}")).trim();
    let line = line.to_string();
    assert!(app.start_waits(), "{line}");
    let did = space(app, t + ms(500));
    assert!(nothing_started(app, &did), "{line}: {did:?}");
    let s = frame(app, t + ms(510));
    let words = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let note = format!("One moment: the screen has just changed. Press Space again {again}");
    assert!(words.contains(&note), "{note}\n{s}");
    // The line's words are the same while it waits.
    assert!(s.contains(&line), "{line}\n{s}");
    // A second after the frame, half a second after that Space: not yet.
    frame(app, t + MOMENT + ms(20));
    assert!(app.start_waits(), "{line}");
    frame(app, t + ms(500) + MOMENT);
    assert!(!app.start_waits(), "{line}");
    space(app, t + ms(600) + MOMENT)
}

/// The same where Space starts the plan run.
fn waits_then_runs(app: &mut App) {
    waits_then_does(app, TO_RUN);
    assert!(app.plan_run.is_some(), "{:?}", app.start.note);
}

/// The start screen as the person has seen it for a while.
fn seen(app: &mut App) {
    crate::app::tests::a_moment_later(app);
}

/// When the cockpit starts, a Space typed for the shell starts nothing.
#[test]
fn the_first_screen_waits() {
    let tmp = TmpDir::new("moment-first");
    let mut app = live("moment-first", &tmp);
    // Before any frame at all.
    let t = app.now + ms(1);
    let did = space(&mut app, t);
    assert!(nothing_started(&app, &did));
    waits_then_runs(&mut app);
    // The screen before a plan, whose Space starts the first steps.
    let (_tmp, root) = super::project::project("moment-begin");
    let mut app = up(super::project::cockpit(&root));
    waits_then_does(&mut app, "to begin");
    assert!(app.start_chain_on());
}

/// The first steps end, and Space is now the run's.
#[test]
fn it_waits_when_the_first_steps_end() {
    let tmp = TmpDir::new("moment-chain");
    let mut app = live("moment-chain", &tmp);
    app.start_chain_begin(false, None);
    seen(&mut app);
    app.start.chain = None;
    waits_then_runs(&mut app);
}

/// The check of pieces made elsewhere is a Space like the others; it ends (the
/// same for one Esc stopped), and Space is now the run's.
#[test]
fn it_waits_when_a_recheck_ends_and_before_its_own_space() {
    let mut app = readme_shape("moment-recheck");
    waits_then_does(&mut app, "to check it");
    assert!(app.recheck_run.is_some(), "{:?}", app.start.note);

    let tmp = TmpDir::new("moment-rechecked");
    let mut app = live("moment-rechecked", &tmp);
    let pieces = vec![("u-cache".into(), "d".into())];
    app.recheck_run = Some(RecheckRun::new(pieces, Instant::now()));
    seen(&mut app);
    app.recheck_run = None;
    waits_then_runs(&mut app);
}

/// A run ends with pieces left, and Space would start the next.
#[test]
fn it_waits_when_a_run_ends_with_pieces_left() {
    let tmp = TmpDir::new("moment-run");
    let mut app = live("moment-run", &tmp);
    press(&mut app, KeyCode::Char(' '));
    assert!(app.plan_run.is_some());
    seen(&mut app);
    app.plan_run = None;
    waits_then_runs(&mut app);
}

/// The project cannot be read, and Space reads it; it can be again, and Space
/// is the run's.
#[test]
fn it_waits_when_the_project_can_be_read_again() {
    let tmp = TmpDir::new("moment-read");
    let mut app = live("moment-read", &tmp);
    seen(&mut app);
    let mistake = unread(&mut app);
    assert_eq!(
        waits_then_does(&mut app, "to read the project again"),
        Command::Reload
    );
    mistake.mend();
    lands(&mut app);
    waits_then_runs(&mut app);
}

/// A read finds pieces a run can take where there were none, and then others
/// than those the screen said.
#[test]
fn it_waits_when_a_read_finds_other_pieces() {
    let tmp = TmpDir::new("moment-pieces");
    let mut app = live("moment-pieces", &tmp);
    let read: Vec<UnitState> = app.files.units.iter().map(|u| u.state.clone()).collect();
    for u in &mut app.files.units {
        u.state = UnitState::Failing;
    }
    seen(&mut app);
    for (u, state) in app.files.units.iter_mut().zip(&read) {
        u.state = state.clone();
    }
    let t = app.now + ms(10_000);
    frame(&mut app, t);
    assert!(app.start_waits());
    seen(&mut app);
    let first = app
        .files
        .units
        .iter_mut()
        .find(|u| u.state == UnitState::NoTestProgram);
    first.expect("a piece to move").state = UnitState::Failing;
    waits_then_runs(&mut app);
}

/// A command ends, and the Space it had refused would start the run.
#[test]
fn it_waits_when_a_command_that_refused_it_ends() {
    let tmp = TmpDir::new("moment-command");
    let mut app = live("moment-command", &tmp);
    app.running = true;
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        app.start.note.as_deref(),
        Some("a command is running (one at a time)")
    );
    app.running = false;
    waits_then_runs(&mut app);
}

/// The person's own key changed what is on the screen: nothing waits, before
/// the next frame or after it.
#[test]
fn nothing_waits_after_the_persons_own_key() {
    let tmp = TmpDir::new("moment-own");
    let mut app = live("moment-own", &tmp);
    let mut t = app.now + ms(10_000);
    frame(&mut app, t);
    t += MOMENT;
    frame(&mut app, t);
    let mut next = |ms: u64| {
        t += Duration::from_millis(ms);
        t
    };
    // `s` back to it.
    at(&mut app, KeyCode::Char('d'), next(10));
    assert!(!app.start.up);
    frame(&mut app, next(10));
    at(&mut app, KeyCode::Char('s'), next(10));
    assert!(app.start.up);
    frame(&mut app, next(10));
    assert!(!app.start_waits());
    // Help over it, closed.
    at(&mut app, KeyCode::Char('?'), next(10));
    frame(&mut app, next(10));
    at(&mut app, KeyCode::Esc, next(10));
    assert!(matches!(app.mode, Mode::Normal));
    // Without a frame in between: as fast as keys come.
    space(&mut app, next(10));
    assert!(app.plan_run.is_some(), "{:?}", app.start.note);
}

/// Every screen with an action, by what Space does on it: an early Space is
/// answered in words that say what the next one does, as the bottom line says
/// it; where that line is the cockpit's Next step, by that name.
#[test]
fn every_screen_answers_an_early_space_in_words() {
    use super::project::{cockpit, guessed_map, header_map, project};
    use super::start_chain::stated;
    let tmp = TmpDir::new("moment-every");
    let on = |tag: &str, map: &dyn Fn(&std::path::Path)| {
        let (tmp, root) = project(tag);
        map(&root);
        (tmp, up(cockpit(&root)))
    };
    let units = |tag: &str, change: &dyn Fn(&mut UnitState)| {
        let mut app = live(tag, &tmp);
        for u in &mut app.files.units {
            change(&mut u.state);
        }
        app
    };
    let (_a, begin) = on("every-begin", &|_| {});
    let (_b, mut log) = on("every-log", &|_| {});
    log.start_chain_begin(true, None);
    log.start.chain.as_mut().unwrap().failed = Some(Failed {
        at: "reading your C",
        station: 1,
        words: "it failed".into(),
    });
    let (_c, go_on) = on("every-go-on", &|root| stated(root, false));
    let (_d, take) = on("every-take", &|root| stated(root, true));
    let (_e, say) = on("every-say", &guessed_map);
    let (_f, see) = on("every-see", &|root| write_map(root, &header_map("", "")));
    let mut fix = chat_idle("every-fix");
    fix.chat.problem = problem(Trouble::NotSignedIn);
    let mut read = live("every-read", &tmp);
    let _mistake = unread(&mut read);
    // Finished, and written or not: the check on real inputs is to run again.
    let base = super::start_screen::written("every-end");
    let (_, change) = ASKS_AGAIN[0];
    let mut end = changed(&base, change);
    super::rust_program::all_in_rust(&mut end);
    let root = crate::testutil::scratch_target("targets/zopfli", "every-tool");
    super::rust_program::accept_start(&root);
    let mut tool = changed(&crate::app::tests::app_of_path(&root), change);
    super::rust_program::all_in_rust(&mut tool);
    let first = |s: &mut UnitState| {
        if s.in_rust() {
            *s = UnitState::NoTestProgram;
        }
    };
    let screens = [
        ("Begin", begin),
        ("Log", log),
        ("GoOn", go_on),
        ("Take", take),
        ("Say", say),
        ("See", see),
        ("Fix", fix),
        ("Read", read),
        ("Next", up(end)),
        ("Next", up(tool)),
        ("Start", units("every-start", &first)),
        ("GoOnWithRun", live("every-run", &tmp)),
        ("Open", units("every-open", &|s| *s = UnitState::Failing)),
        ("Check", readme_shape("every-check")),
    ];
    let mut seen = Vec::new();
    for (does, mut app) in screens {
        assert_eq!(app.start_does().as_deref(), Some(does));
        let action = app.start_model(app.now).action.expect(does);
        let again = match does {
            "Read" => "to read the project again",
            "Next" => "for the next step",
            _ => action.strip_prefix("press Space ").expect(does),
        };
        waits_then_does(&mut app, again);
        seen.push((does, action));
    }
    // The finished screen's line is the other way round, and the tool's has
    // no words after Space.
    assert!(seen[8].1.starts_with("Next: ") && seen[8].1.ends_with("— press Space"));
    assert_eq!(seen[9].1, "press Space");
}

/// What comes later than the key waits all the same: the first steps, stopped
/// by Esc, are over only once the command in hand has ended; also when the
/// person left this screen and came back to it meanwhile.
#[test]
fn what_comes_after_the_key_still_waits() {
    let (_tmp, root) = super::project::project("moment-stopped");
    let mut app = up(super::project::cockpit(&root));
    seen(&mut app);
    let t = app.now + ms(10_000);
    frame(&mut app, t);
    space(&mut app, t + ms(10));
    let Command::Spawn(check) = pass(&mut app, t + ms(20)) else {
        panic!("no check-up: {:?}", app.start.note)
    };
    app.on_spawned(&check);
    at(&mut app, KeyCode::Esc, t + ms(900));
    pass(&mut app, t + ms(910));
    at(&mut app, KeyCode::Char('d'), t + ms(1000));
    pass(&mut app, t + ms(1010));
    assert!(!app.start.up);
    at(&mut app, KeyCode::Char('s'), t + ms(1100));
    pass(&mut app, t + ms(1110));
    assert!(app.start.up && app.start_chain_on());
    app.on_child_exit(std::os::unix::process::ExitStatusExt::from_raw(0));
    pass(&mut app, t + ms(5000));
    assert_eq!(app.start_does().as_deref(), Some("Begin"));
    assert!(app.start_waits());
}

/// A click that is refused at once leaves what it says: nothing waits, as
/// after the key.
#[test]
fn nothing_waits_after_a_space_or_a_click_that_is_refused_at_once() {
    for click in [false, true] {
        let (_tmp, root) = super::project::project("moment-refused");
        let mut app = up(super::project::cockpit(&root));
        app.config.harness = None;
        seen(&mut app);
        let t = app.now + ms(10_000);
        frame(&mut app, t);
        if click {
            let to = spot(&app, &Hit::Next);
            event(&mut app, LEFT, to, t + ms(10));
            event(&mut app, UP, to, t + ms(20));
        } else {
            space(&mut app, t + ms(20));
        }
        pass(&mut app, t + ms(30));
        assert_eq!(app.start_does().as_deref(), Some("Log"), "click {click}");
        assert!(!app.start_waits(), "click {click}");
    }
}

/// The rest of the loop's pass after a key, and the next frame.
fn pass(app: &mut App, t: Instant) -> Command {
    // As the loop: no step while a command runs.
    let command = match app.running {
        true => Command::None,
        false => app.start_chain_step(),
    };
    frame(app, t);
    command
}

/// A box that Space opened, closed by the person's Esc: the set-up ends with
/// it, in the same pass, and the screen is the one they left. Nothing waits.
#[test]
fn nothing_waits_after_esc_closed_the_box_space_opened() {
    // How the project is built: one typed line.
    let (_tmp, built) = super::project::project("moment-built");
    super::project::guessed_map(&built);
    // Two programs, the second with questions: its Accept's own box.
    let (_tmp2, which) = super::project::project("moment-which");
    write_map(&which, &map_text("stated", false));
    for root in [&built, &which] {
        let mut app = up(super::project::cockpit(root));
        let mut t = app.now + ms(10_000);
        frame(&mut app, t);
        t += MOMENT;
        frame(&mut app, t);
        if root == &which {
            at(&mut app, KeyCode::Down, t + ms(10));
            pass(&mut app, t + ms(20));
        }
        let before = app.start_model(t).action;
        assert!(!app.start_waits(), "{before:?}");
        space(&mut app, t + ms(100));
        assert!(!matches!(app.mode, Mode::Normal), "{before:?}: no box");
        assert_eq!(pass(&mut app, t + ms(110)), Command::None);
        at(&mut app, KeyCode::Esc, t + ms(900));
        assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
        pass(&mut app, t + ms(910));
        assert!(!app.start_chain_on());
        assert_eq!(app.start_model(t).action, before);
        assert!(!app.start_waits(), "{before:?}");
        space(&mut app, t + ms(1000));
        assert!(
            !matches!(app.mode, Mode::Normal),
            "{before:?}: no box again"
        );
    }
}

/// A click on the bottom line is a Space.
#[test]
fn a_click_on_the_line_waits_too() {
    let tmp = TmpDir::new("moment-click");
    let mut app = live("moment-click", &tmp);
    let t = app.now + ms(10_000);
    frame(&mut app, t);
    let click = |app: &mut App, t: Instant| {
        let at = spot(app, &Hit::Next);
        event(app, LEFT, at, t);
        event(app, UP, at, t + ms(20))
    };
    let did = click(&mut app, t + ms(500));
    assert!(nothing_started(&app, &did));
    let s = frame(&mut app, t + ms(530));
    assert!(
        s.contains("One moment: the screen has just changed."),
        "{s}"
    );
    frame(&mut app, t + ms(520) + MOMENT);
    assert!(!app.start_waits());
    click(&mut app, t + ms(600) + MOMENT);
    assert!(app.plan_run.is_some(), "{:?}", app.start.note);
}

/// What was said of an early Space goes with the next key, and once Space
/// would do something else.
#[test]
fn the_words_go_with_the_next_key_and_with_what_they_named() {
    let tmp = TmpDir::new("moment-words");
    let mut app = live("moment-words", &tmp);
    let early = |app: &App| {
        let note = app.start_model(app.now).note;
        note.is_some_and(|n| n.starts_with("One moment"))
    };
    let t = app.now + ms(10_000);
    frame(&mut app, t);
    space(&mut app, t + ms(100));
    assert!(early(&app));
    at(&mut app, KeyCode::Char('x'), t + ms(200));
    assert!(!early(&app));
    space(&mut app, t + ms(300));
    assert!(early(&app));
    app.running = true;
    assert!(!early(&app), "what it named is not what Space does now");
}

/// While it waits the line has the muted colour of a dialog's button that
/// waits, and the same words; the loop looks often enough to end the wait on
/// time, and draws again when it ends. A guard's refusal that comes or goes is
/// drawn too.
#[test]
fn the_line_is_muted_while_it_waits_and_drawn_again_after() {
    assert_eq!(MOMENT, Duration::from_secs(1));
    // Nothing else here keeps the loop's looks close: no chat, no motion.
    let (_tmp, root) = super::project::project("moment-line");
    let mut app = up(super::project::cockpit(&root));
    let line = |app: &mut App, t: Instant| {
        app.set_frame_clock(t);
        let buf = render(app, 80, 24);
        let (x, y) = spot(app, &Hit::Next);
        let words: String = (0..80).map(|x| buf[(x, y)].symbol()).collect();
        (words, buf[(x, y)].style())
    };
    let t = app.now + ms(10_000);
    let (words, waiting) = line(&mut app, t);
    assert!(app.dialog_waiting());
    assert_eq!(app.input_wait(false), BUSY_WAIT);
    let face = app.face(t);
    app.arm(t + MOMENT, false);
    assert!(!app.dialog_waiting());
    assert_eq!(app.input_wait(false), IDLE_WAIT);
    assert_ne!(app.face(t), face);
    let (then, ready) = line(&mut app, t + MOMENT);
    assert_eq!(words, then);
    let muted = ratatui::buffer::Cell::default()
        .set_style(style(Role::Muted))
        .style();
    assert_eq!(waiting, muted);
    assert_ne!(ready, muted);
    let face = app.face(t);
    app.running = true;
    let refused = app.face(t);
    app.running = false;
    assert_ne!(refused, face);
}

/// Input still in the queue when the second is over may have been typed
/// before: the wait goes on, as a dialog's does.
#[test]
fn input_that_waits_to_be_read_holds_it() {
    let tmp = TmpDir::new("moment-queue");
    let mut app = live("moment-queue", &tmp);
    let t = app.now + ms(10_000);
    frame(&mut app, t);
    app.arm(t + MOMENT * 3, true);
    assert!(app.start_waits());
    app.arm(t + MOMENT * 3, false);
    assert!(!app.start_waits());
}
/// The answer to a Space is on the screen however full it is: rows of the
/// body go first. For one that came too early, and for one a guard refused.
#[test]
fn what_a_space_is_told_is_seen_in_a_full_window() {
    let tmp = TmpDir::new("moment-full");
    let mut app = live("moment-full", &tmp);
    // A piece that needs the person: 80 by 24 is then full to the last row.
    for u in &mut app.files.units {
        if u.state == UnitState::NoTestProgram {
            u.state = UnitState::Failing;
            break;
        }
    }
    let t = app.now + ms(10_000);
    let s = frame(&mut app, t);
    assert!(s.contains("Needs you first"), "{s}");
    assert!(s.contains("up to 3 repairs"), "{s}");
    space(&mut app, t + ms(100));
    let s = frame(&mut app, t + ms(110));
    assert!(!s.contains("up to 3 repairs"), "there was room left: {s}");
    assert!(
        s.contains("One moment: the screen has just changed."),
        "{s}"
    );
    app.running = true;
    press(&mut app, KeyCode::Char(' '));
    let t = app.now + ms(10);
    let s = frame(&mut app, t);
    assert!(s.contains("a command is running (one at a time)"), "{s}");
}
