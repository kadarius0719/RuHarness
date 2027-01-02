//! A moment before Space acts on a start screen that has just changed by
//! itself: each of the changes a run, a check, a read or a command brings, and
//! the first screen when the cockpit starts. A Space pressed out of habit
//! starts nothing and is told so; one pressed a second later does what the
//! bottom line says. After a key of the person's own nothing waits, nor where
//! Space is refused.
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
use crate::app::asks::tests::{ask, press};
use crate::app::asks::HandOff;
use crate::app::recheck_run::RecheckRun;
use crate::app::start_view::chain::Failed;
use crate::app::start_view::moment::{Refusal, MOMENT};
use crate::app::start_view::notes::NoteBy;
use crate::app::start_view::recheck::Rechecked;
use crate::app::Hit;
use crate::chat::Trouble;
use crate::files::UnitState;
use crate::frames::{BUSY_WAIT, IDLE_WAIT};
use crate::menu::Hold;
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

/// The writer lock's file of `app`'s project.
fn lock(app: &App) -> std::path::PathBuf {
    harness_core::ledger::Ledger::new(&app.config.target).lock_path()
}

/// The writer lock of `app`'s project held by a command in another terminal
/// (this test's own process), or free again.
fn held_elsewhere(app: &App, held: bool) {
    let holder = serde_json::json!({
        "pid": std::process::id(), "command": "scan", "started": "2026-12-27T00:00:00Z"
    });
    let line = match held {
        true => format!("{holder}\n"),
        false => String::new(),
    };
    std::fs::write(lock(app), line).unwrap();
}

/// A finished program, its check on real inputs to run again: written to its
/// folder (the finished screen), or not (the tool's).
fn to_check(tag: &str, is_written: bool) -> App {
    let (_, change) = ASKS_AGAIN[0];
    let base = match is_written {
        true => super::start_screen::written(tag),
        false => {
            let root = crate::testutil::scratch_target("targets/zopfli", tag);
            super::rust_program::accept_start(&root);
            crate::app::tests::app_of_path(&root)
        }
    };
    let mut app = changed(&base, change);
    super::rust_program::all_in_rust(&mut app);
    up(app)
}

/// An app whose Space does something, what comes by itself and refuses it, the
/// same gone again, and the words Space then gets.
type Refused = (App, fn(&mut App), fn(&mut App), &'static str);

/// One of `refusal`. A new way to refuse Space has to be given its case here.
fn refused_by(refusal: Refusal, tag: &str, tmp: &TmpDir) -> Refused {
    match refusal {
        Refusal::AtWork => (
            live(tag, tmp),
            |app| {
                let pieces = vec![("u-cache".into(), "d".into())];
                app.recheck_run = Some(RecheckRun::new(pieces, app.now));
            },
            |app| app.recheck_run = None,
            "It is at work",
        ),
        Refusal::Chat => (
            live(tag, tmp),
            |app| app.chat_on = false,
            |app| app.chat_on = true,
            "The chat is off",
        ),
        // The check on real inputs, made elsewhere or clean here.
        Refusal::NoStep => (
            to_check(tag, true),
            |app| app.snapshot.inputs = agreeing(app),
            |app| {
                let (_, change) = ASKS_AGAIN[0];
                app.snapshot.inputs = changed(app, change).snapshot.inputs;
            },
            "Nothing is left to do",
        ),
        Refusal::Held(Hold::Command) => (
            live(tag, tmp),
            |app| app.running = true,
            |app| app.running = false,
            "a command is running (one at a time)",
        ),
        Refusal::Held(Hold::NoHarness) => (
            live(tag, tmp),
            |app| app.config.harness = None,
            |app| app.config.harness = Some("/bin/sh".into()),
            "no `harness` binary found",
        ),
        Refusal::Held(Hold::LockUnread) => {
            let app = live(tag, tmp);
            let _ = std::fs::remove_file(lock(&app));
            (
                app,
                |app| {
                    std::fs::create_dir(lock(app)).unwrap();
                    app.refresh_holder();
                },
                |app| {
                    std::fs::remove_dir(lock(app)).unwrap();
                    app.tick();
                },
                "the writer lock could not be read",
            )
        }
        Refusal::Held(Hold::Elsewhere) => (
            live(tag, tmp),
            |app| {
                held_elsewhere(app, true);
                app.refresh_holder();
            },
            |app| {
                held_elsewhere(app, false);
                app.tick();
            },
            "wait for it to finish",
        ),
        Refusal::Question => (
            live(tag, tmp),
            |app| {
                let unit = app.snapshot.units[0].unit.id.clone();
                let asked = HandOff {
                    key: "0badf00d".into(),
                    gen: app.chat.gen,
                    act: format!("Migrate {unit}"),
                    turn: Some(1),
                    unit,
                };
                app.asks.table.insert("a-0000000000c1".into(), asked);
                app.chat.turn = true;
            },
            |app| {
                app.asks.table.clear();
                app.chat.turn = false;
            },
            "has a question open",
        ),
        // Everything checked; the folder to write to can be proposed or not.
        Refusal::Item => {
            let mut app = to_check(tag, false);
            app.snapshot.inputs = agreeing(&app);
            (
                app,
                |app| app.snapshot.rust_program.proposed_folder = None,
                |app| app.snapshot.rust_program.proposed_folder = Some("/w/zopfli-rust".into()),
                "no folder can be proposed",
            )
        }
    }
}

/// The record of a clean check on real inputs made here.
fn agreeing(app: &App) -> crate::inputs::InputsRead {
    super::inputs::with_report(app, |_| {}).snapshot.inputs
}

/// The second belongs to an act, never to a refusal. Each way Space is refused
/// on the start screen: when it comes by itself nothing waits, and Space gets
/// the refusal's own words; when it goes and an act is there again, by itself,
/// the second begins.
#[test]
fn no_refusal_waits_and_each_gives_its_words() {
    let tmp = TmpDir::new("moment-refusals");
    for (n, refusal) in Refusal::all().enumerate() {
        let (mut app, comes, goes, words) = refused_by(refusal, &format!("refusal-{n}"), &tmp);
        let mut t = app.now + ms(10_000);
        frame(&mut app, t);
        t += MOMENT;
        frame(&mut app, t);
        let does = app.start_does();
        assert!(
            does.is_some() && !app.start_waits(),
            "{refusal:?}: {does:?}"
        );
        for again in [true, false] {
            comes(&mut app);
            t += ms(10);
            frame(&mut app, t);
            assert_eq!(app.start_refusal(), Some(refusal));
            assert!(!app.start_waits(), "{refusal:?}");
            if again {
                goes(&mut app);
                t += ms(10);
                frame(&mut app, t);
                assert_eq!(app.start_does(), does, "{refusal:?} gone");
                assert!(app.start_waits(), "{refusal:?} gone");
            }
        }
        let did = space(&mut app, t + ms(100));
        assert_eq!(did, Command::None, "{refusal:?}");
        // From the tool's screen it is said in the detail view.
        let said = match app.start.up {
            true => app.start_model(t).note,
            false => app.notice.as_ref().map(|n| n.text.clone()),
        };
        let said = said.unwrap_or_default();
        assert!(said.contains(words), "{refusal:?}: {said}");
        let s = frame(&mut app, t + ms(110));
        assert!(!s.contains("One moment"), "{refusal:?}:\n{s}");
    }
}

/// An app in which `by` has something to say under the action once the function
/// was called, and whether that can come while an early Space's answer stands.
/// A new one that wants the row has to be given its case here.
fn said_by(by: NoteBy, tag: &str, tmp: &TmpDir) -> (App, fn(&mut App), bool) {
    fn ended(app: &mut App, unread: bool) {
        app.start.recheck = Some(Rechecked {
            line: Some("1 piece checked on this computer".into()),
            unread,
            ..Rechecked::default()
        });
    }
    fn fails(app: &mut App) {
        unread(app);
    }
    // The run's step in hand: a check of its first piece.
    fn works(app: &mut App) {
        let id = app.plan_run.as_ref().unwrap().pieces[0].clone();
        let step = app.act_argv(Act::Verify, Some(&id), None, None).unwrap();
        app.on_spawned(&step);
    }
    let mut app = live(tag, tmp);
    let runs = |mut app: App| {
        let t = app.now + ms(10_000);
        frame(&mut app, t);
        frame(&mut app, t + MOMENT);
        space(&mut app, t + MOMENT + ms(10));
        assert!(app.plan_run.is_some(), "{:?}", app.start.note);
        app
    };
    match by {
        NoteBy::Chat => (
            app,
            |app| {
                let unit = serde_json::json!({"unit": "u-hash"});
                ask(app, "r1", "harness_gen_driver", unit);
            },
            true,
        ),
        NoteBy::Pause => (runs(app), |app| app.plan_run_pause_for_test("13:00"), false),
        NoteBy::Stopping => (
            runs(app),
            |app| {
                works(app);
                let t = app.now + ms(10);
                at(app, KeyCode::Esc, t);
            },
            false,
        ),
        NoteBy::Step => (runs(app), works, false),
        NoteBy::Told => (
            app,
            |app| app.start.note = Some("the set-up was stopped".into()),
            true,
        ),
        NoteBy::Going => (
            runs(app),
            |app| {
                let t = app.now + ms(10);
                space(app, t);
            },
            false,
        ),
        NoteBy::EndedUnread => {
            ended(&mut app, true);
            (app, fails, false)
        }
        NoteBy::Unread => (app, fails, false),
        NoteBy::Ended => (app, |app| ended(app, false), true),
    }
}

/// The words of a screen, one space between them.
fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What an early Space is told cannot be hidden. Each thing that is said under
/// the action: the answer is what the row shows, whether the other was there
/// before the Space or came after it; with the next key it is the other's again.
/// On a screen of something at work Space has no act, so no answer can be there;
/// the drawing would show it first all the same.
#[test]
fn nothing_hides_what_an_early_space_is_told() {
    const ANSWER: &str = "One moment: the screen has just changed. Press Space again";
    let tmp = TmpDir::new("moment-notes");
    for (n, by) in NoteBy::all().enumerate() {
        for after in [false, true] {
            let tag = format!("note-{n}-{after}");
            let (mut app, says, can_come_after) = said_by(by, &tag, &tmp);
            if after && !can_come_after {
                continue;
            }
            let t = app.now + ms(10_000);
            if !after {
                says(&mut app);
                let t = t.max(app.now);
                frame(&mut app, t);
                assert_eq!(app.start_note_by(t), Some(by));
            }
            let t = t.max(app.now) + ms(10);
            let words = app.start_model(t).note;
            if app.start_does().is_none() {
                // At work: the drawing alone.
                let mut model = app.start_model(t);
                assert_eq!(model.answer, None, "{by:?}");
                model.answer = Some(ANSWER.into());
                let mut buf = Buffer::empty(Rect::new(0, 0, 80, 24));
                crate::start::draw(&model, buf.area, &mut buf);
                let s = flat(&text(&buf));
                let words = words.expect("its words");
                assert!(s.contains(ANSWER) && !s.contains(&words), "{by:?}: {s}");
                continue;
            }
            frame(&mut app, t);
            assert!(app.start_waits(), "{by:?}");
            let did = space(&mut app, t + ms(100));
            assert!(nothing_started(&app, &did), "{by:?}: {did:?}");
            // The key took away what the last one was told.
            if after || by == NoteBy::Told {
                says(&mut app);
            }
            let s = frame(&mut app, t + ms(110));
            assert_eq!(app.start_note_by(t), Some(by), "after {after}");
            let words = flat(&app.start_model(t).note.expect("its words"));
            let under = s.lines().skip_while(|l| !l.contains('▶')).nth(1);
            let under = under.unwrap_or_default().trim().to_string();
            assert!(under.starts_with(ANSWER), "{by:?}: {under}\n{s}");
            assert!(!flat(&s).contains(&words), "{by:?}:\n{s}");
            at(&mut app, KeyCode::Char('x'), t + ms(200));
            if by == NoteBy::Told {
                says(&mut app);
            }
            let s = frame(&mut app, t + ms(210));
            assert!(!s.contains("One moment"), "{by:?}:\n{s}");
            assert!(flat(&s).contains(&words), "{by:?}: {words}\n{s}");
        }
    }
}

/// On the finished screen and the tool's, Space opens a dialog and the person's
/// `y` starts a command: nothing waits by it, Space says that the command runs,
/// and once it is over the second begins.
#[test]
fn nothing_waits_after_the_persons_y_started_a_command() {
    for is_written in [true, false] {
        let mut app = to_check(&format!("moment-y-{is_written}"), is_written);
        let mut t = app.now + ms(10_000);
        frame(&mut app, t);
        t += MOMENT;
        frame(&mut app, t);
        space(&mut app, t + ms(10));
        assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.notice);
        frame(&mut app, t + ms(20));
        frame(&mut app, t + ms(1020));
        t += ms(1100);
        let Command::Spawn(p) = at(&mut app, KeyCode::Char('y'), t) else {
            panic!("no command: {:?}", app.notice)
        };
        // As the loop: marked as running once the key was handled.
        app.on_spawned(&p);
        frame(&mut app, t + ms(10));
        assert!(app.start.up && !app.start_waits(), "written {is_written}");
        assert_eq!(
            app.start_refusal(),
            Some(Refusal::Held(Hold::Command)),
            "written {is_written}"
        );
        app.on_child_exit(std::os::unix::process::ExitStatusExt::from_raw(0));
        frame(&mut app, t + ms(5000));
        assert_eq!(app.start_does().as_deref(), Some("Next"));
        assert!(app.start_waits(), "written {is_written}");
    }
}

/// A command in another terminal that nothing here has read of yet: no Space is
/// promised anything it then refuses, and the first frame begins no second.
#[test]
fn a_command_in_another_terminal_is_seen_at_the_space() {
    let tmp = TmpDir::new("moment-elsewhere");
    let mut app = live("moment-elsewhere", &tmp);
    held_elsewhere(&app, true);
    assert!(app.holder.is_none());
    let t = app.now + ms(10_000);
    frame(&mut app, t);
    assert!(!app.start_waits(), "the first frame");
    held_elsewhere(&app, false);
    app.tick();
    frame(&mut app, t + ms(2000));
    frame(&mut app, t + ms(2000) + MOMENT);
    assert!(app.start_does().is_some() && !app.start_waits());
    // It comes, and then goes: unseen both times until the key.
    held_elsewhere(&app, true);
    space(&mut app, t + ms(4000));
    let note = app.start_model(t).note.unwrap_or_default();
    assert!(note.contains("wait for it to finish"), "{note}");
    frame(&mut app, t + ms(4010));
    held_elsewhere(&app, false);
    let did = space(&mut app, t + ms(5000));
    assert!(nothing_started(&app, &did), "{did:?}");
    let s = frame(&mut app, t + ms(5010));
    assert!(s.contains("One moment"), "{s}");
    assert!(app.start_waits());
    frame(&mut app, t + ms(5010) + MOMENT);
    space(&mut app, t + ms(6100));
    assert!(app.plan_run.is_some(), "{:?}", app.start.note);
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
    let end = to_check("every-end", true);
    let tool = to_check("every-tool", false);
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
        ("Next", end),
        ("Next", tool),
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
        let answer = app.start_model(app.now).answer;
        answer.is_some_and(|n| n.starts_with("One moment"))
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
    // Nor does it come back when Space does that again.
    frame(&mut app, t + ms(400));
    app.running = false;
    frame(&mut app, t + ms(410));
    assert!(app.start_waits() && !early(&app));
    // A click anywhere takes it away too.
    space(&mut app, t + ms(500));
    assert!(early(&app));
    event(&mut app, LEFT, (0, 0), t + ms(600));
    assert!(!early(&app));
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
