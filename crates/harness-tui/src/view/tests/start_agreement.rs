//! What the start screen says of Space and what Space does agree.
//!
//! What Space would do, or what refuses it, is read in one place
//! ([`crate::app::start_view::moment`]): by it the line is grey or not, an early
//! Space is promised something or told the refusal. What Space does is the key's
//! own. Two readings of the same thing can come apart, so one test presses Space
//! on the screens it lists, under each of [`STATES`] that can be made there, and
//! looks after the loop's next step:
//!
//! - refused, Space has begun nothing, and has words;
//! - not refused, something is begun and still on after that step, a command or
//!   a read is asked for, a box is open, or the detail view is up and says no
//!   refusal.
//!
//! It does not hold that what Space does is the very thing the line names, nor
//! that what refuses it has to: where a state that refuses others lets Space
//! act, `start_moment.rs` says so.
//!
//! The keys are read through the loop's own step, without the shared helper
//! that waits the second out.

use super::as_it_builds::bare_guess;
use super::inputs_said::{changed, ASKS_AGAIN};
use super::project::with_chat;
use super::project_groups::groups_map;
use super::rust_program::all_in_rust;
use super::space::{each_fixture, each_project_screen};
use super::start_moment::{
    agreeing, every_screen, frame, held_elsewhere, lock, nothing_started, on, question_open, space,
    to_check, two_libraries,
};
use super::start_screen::{up, written};
use super::ways_out::differs_with_nothing_to_compare;
use super::*;
use crate::app::start_view::moment::{Refusal, MOMENT};
use crate::menu::Hold;
use crate::project::tests::{map_text, write_map};
use crate::testutil::TmpDir;

/// A state that can refuse Space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Nothing does.
    Free,
    /// Each thing that keeps every writing act from starting; a command here is
    /// the first of them.
    Held(Hold),
    /// A piece has a question open.
    Question,
    /// The chat is off; its helper program is missing.
    ChatOff,
    HelperMissing,
}

/// The states, each with the screens it cannot be made on.
const STATES: [State; 8] = [
    State::Free,
    // On every screen.
    State::Held(Hold::Command),
    State::Held(Hold::NoHarness),
    State::Held(Hold::LockUnread),
    State::Held(Hold::Elsewhere),
    // Not where nothing is cut into pieces yet (a question is on a piece):
    // the first steps, "which program?", how the project is built, the one
    // thing that needs you there. An Accept is refused by a question only on a
    // program accepted before, and none of those is offered there.
    // Not on the fixtures of the last list either: their chat is not running,
    // and it is the chat that answers. The finished screen and the tool's have
    // theirs in the list before. How the program is run is asked with one open
    // too: Space opens the box all the same.
    State::Question,
    // On every screen. Where the chat has a trouble of its own, Space opens
    // that trouble's dialog while the chat is on, and says the way once it is
    // off.
    State::ChatOff,
    State::HelperMissing,
];

/// Put `state` on `app`; `false` where it cannot be made.
fn put(app: &mut App, state: State) -> bool {
    match state {
        State::Free => {}
        State::Held(Hold::Command) => app.running = true,
        State::Held(Hold::NoHarness) => app.config.harness = None,
        State::Held(held) => {
            let lock = lock(app);
            std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
            let _ = std::fs::remove_file(&lock);
            match held {
                Hold::LockUnread => std::fs::create_dir(&lock).unwrap(),
                _ => held_elsewhere(app, true),
            }
            app.refresh_holder();
        }
        State::Question => {
            if app.snapshot.units.is_empty() || !app.chat.alive() {
                return false;
            }
            question_open(app);
        }
        State::ChatOff => app.chat_on = false,
        State::HelperMissing => {
            app.chat_on = true;
            app.chat.bins = Err("harness-mcp not found beside harness-tui".into());
        }
    }
    true
}

/// What Space is refused by there, seen or not: every screen and every refusal
/// this test met, so that the list is known to hold both answers.
type Met = Vec<Option<Refusal>>;

/// Space on `app`'s start screen in each state, one after the other, the app put
/// back to what it was after each ([`one`]).
fn agrees(app: &mut App, what: &str, failures: &mut Vec<String>, met: &mut Met) {
    let (start, selection, focus) = (app.start.clone(), app.selection.clone(), app.focus);
    let (harness, chat_on) = (app.config.harness.clone(), app.chat_on);
    let (bins, running, turn) = (app.chat.bins.clone(), app.running, app.chat.turn);
    for state in STATES {
        if put(app, state) {
            if let Err(why) = one(app, met) {
                failures.push(format!("{what}, {state:?}: {why}"));
            }
        }
        let lock = lock(app);
        let _ = std::fs::remove_dir(&lock).or_else(|_| std::fs::remove_file(&lock));
        app.start = start.clone();
        app.select(selection.clone());
        app.focus = focus;
        app.config.harness = harness.clone();
        app.chat_on = chat_on;
        app.chat.bins = bins.clone();
        app.chat.turn = turn;
        app.running = running;
        app.asks.table.clear();
        app.mode = Mode::Normal;
        app.notice = None;
        app.plan_run = None;
        app.recheck_run = None;
        app.setup = None;
        app.load_request = None;
        app.features_draft = None;
        app.workloads_draft = None;
        app.config_draft = None;
        app.refresh_holder();
    }
}

/// What the loop does next by itself, in its order, while nothing runs: a step
/// of the set-up, of the first steps, of a run, of the check of the pieces.
fn loop_step(app: &mut App) -> Command {
    if app.running {
        return Command::None;
    }
    let steps: [fn(&mut App) -> Command; 4] = [
        App::setup_step,
        App::start_chain_step,
        |app| app.plan_run_step(Instant::now()),
        |app| app.recheck_run_step(Instant::now()),
    ];
    for step in steps {
        let command = step(app);
        if command != Command::None {
            return command;
        }
    }
    Command::None
}

/// Something came of a Space: see the head of this file.
fn something_began(app: &App, did: &Command) -> bool {
    let begun = app.plan_run.is_some()
        || app.recheck_run.is_some()
        || app.setup.is_some()
        || app.start_chain_on();
    let detail_view = !app.start.up && app.notice.is_none();
    *did != Command::None || begun || detail_view || !matches!(app.mode, Mode::Normal)
}

/// One Space: what the screen says of it, and whether that is what it does.
fn one(app: &mut App, met: &mut Met) -> Result<(), String> {
    let t = app.now + ms(10_000);
    frame(app, t);
    let refusal = app.start_refusal();
    met.push(refusal);
    let Some(refusal) = refusal else {
        let does = app.start_does();
        frame(app, t + MOMENT);
        if app.start_waits() {
            return Err("the second is not over".into());
        }
        app.notice = None;
        let mut did = space(app, t + MOMENT + ms(10));
        if did == Command::None {
            did = loop_step(app);
        }
        if !something_began(app, &did) {
            let note = &app.start.note;
            let said = app.notice.as_ref().map(|n| &n.text);
            return Err(format!(
                "{does:?} is offered, and nothing comes of it: {note:?}, {said:?}"
            ));
        }
        return Ok(());
    };
    if app.start_waits() {
        return Err(format!("{refusal:?}: refused, and the line waits"));
    }
    let did = space(app, t + ms(10));
    if !nothing_started(app, &did) {
        return Err(format!(
            "{refusal:?}: refused, and Space begins something: {did:?}, {:?}, steps {}",
            app.mode,
            app.start_chain_on()
        ));
    }
    let note = app.start_model(t + ms(20)).note.unwrap_or_default();
    if note.is_empty() || note.contains("One moment") {
        return Err(format!("{refusal:?}: refused, and told: {note:?}"));
    }
    Ok(())
}

/// A step Space cannot take is said on the tool's start screen as the detail
/// view says it, its first letter a capital.
#[test]
fn a_step_space_cannot_take_is_said_as_the_detail_view_says_it() {
    let mut app = differs_with_nothing_to_compare("agree-told");
    all_in_rust(&mut app);
    let mut app = up(app);
    let t = app.now + ms(10_000);
    frame(&mut app, t);
    assert_eq!(app.start_refusal(), Some(Refusal::NoStep));
    let did = space(&mut app, t + ms(10));
    assert!(nothing_started(&app, &did), "{did:?}");
    assert_eq!(
        app.start.note.as_deref(),
        Some(
            "With its Rust the program behaves differently on a workload — change its Rust \
             as said below"
        )
    );
    let said = app.start.note.clone();
    app.start_close();
    app.select(Selection::Project);
    app.space();
    assert_eq!(app.notice.as_ref().map(|n| n.text.clone()), said);
}

/// The one agreement test: one screen for each thing Space does, its variants
/// listed below, the suite's own fixtures, and each of [`STATES`]. Not the
/// screens of something at work: they have no action, and what Space says there
/// is walked in `start_moment.rs`.
#[test]
fn what_is_said_of_space_is_what_space_does() {
    let tmp = TmpDir::new("agree");
    let (mut failures, mut met) = (Vec::new(), Vec::new());
    // A chat that runs, so that a question of its can be open.
    let live = |mut app: App| {
        app.chat_on = true;
        app.chat.test_live(&tmp.0, crate::app::asks::tests::MODEL);
        app.chat.turn = false;
        app
    };

    // One screen for each thing Space does ("Take" is "which program?" with one
    // that the first steps take; "Next" is the finished screen and the tool's).
    let (screens, _kept) = every_screen("agree", &tmp);
    for (does, app) in screens {
        let mut app = match does {
            "Next" | "Check" | "SayRun" => live(app),
            _ => app,
        };
        agrees(&mut app, does, &mut failures, &mut met);
    }

    // "Which program?", the others: a program of a folded group, which opens
    // the Accept box; one with a file to choose first; libraries only.
    let write = |map: String| move |root: &std::path::Path| write_map(root, &map);
    let (_a, mut boxed) = on("agree-box", &write(groups_map("stated", false)));
    let (_b, mut file) = on("agree-file", &write(map_text("stated", false)));
    file.start.choice = 1;
    let (_c, mut libraries) = two_libraries("agree-libraries");
    // One that waits until somebody says how the project is built, beside one
    // that builds as it is.
    let (_e, mut needs) = on("agree-needs", &|root| bare_guess(root, true, true));
    assert_eq!(needs.start_does().as_deref(), Some("Take"));
    needs.start.choice = 1;
    assert_eq!(needs.start_refusal(), Some(Refusal::Needs));
    let what = "which program, the build not said";
    agrees(&mut needs, what, &mut failures, &mut met);
    for (what, app) in [
        ("which program, a box", &mut boxed),
        ("which program, a file to choose", &mut file),
        ("which program, libraries", &mut libraries),
    ] {
        assert_eq!(app.start_does().as_deref(), Some("Take"), "{what}");
        agrees(app, what, &mut failures, &mut met);
    }

    // The first steps of a tool not scanned yet, and of a map that cannot be
    // read; a tool scanned and without a piece.
    let bare = |tag: &str, scanned: bool| {
        let mut app = crate::app::tests::app_of("targets/zopfli", tag);
        app.snapshot.units.clear();
        app.files.units.clear();
        if !scanned {
            app.snapshot.facts_state = None;
        }
        app.rebuild_rows();
        up(app)
    };
    let (_d, mut map) = on("agree-map", &write("not a map".into()));
    for (what, does, app) in [
        ("not scanned", Some("Begin"), &mut bare("agree-scan", false)),
        ("the map unread", Some("GoOn"), &mut map),
        ("no pieces", None, &mut bare("agree-none", true)),
    ] {
        if does.is_some() {
            assert_eq!(app.start_does().as_deref(), does, "{what}");
        }
        agrees(app, what, &mut failures, &mut met);
    }

    // The finished screen and the tool's, by each Next step of the check on
    // real inputs; nothing left; the finished screen with another row selected;
    // and the tool's whose program has no folder to be written to.
    for is_written in [true, false] {
        let base = match is_written {
            true => written("agree-written"),
            false => to_check("agree-not-written", false),
        };
        let results = ASKS_AGAIN
            .into_iter()
            .chain([("differs", Some(super::inputs::differ as fn(&mut _)))])
            .chain([("agrees", Some((|_| {}) as fn(&mut _)))]);
        for (result, change) in results {
            let mut app = changed(&base, change);
            all_in_rust(&mut app);
            let mut app = live(up(app));
            let what = format!("written {is_written}, {result}");
            agrees(&mut app, &what, &mut failures, &mut met);
            let first = app.snapshot.units[0].unit.id.clone();
            app.select(Selection::Unit(first));
            let what = format!("{what}, a piece selected");
            agrees(&mut app, &what, &mut failures, &mut met);
        }
    }
    let mut app = live(to_check("agree-no-folder", false));
    app.snapshot.inputs = agreeing(&app);
    app.snapshot.rust_program.proposed_folder = None;
    agrees(&mut app, "no folder", &mut failures, &mut met);
    let mut app = differs_with_nothing_to_compare("agree-differs");
    all_in_rust(&mut app);
    let what = "a difference, nothing to compare";
    agrees(&mut live(up(app)), what, &mut failures, &mut met);

    // The Next steps of the suite's fixtures: each state of a piece, each speed
    // and features journey, each map. The chat is on in some and off in others.
    let mut walk = |app: &mut App, what: &str| {
        for chat in [false, true] {
            app.home = app.config.target.parent().map(std::path::Path::to_path_buf);
            app.start.motion = false;
            app.start_open(Instant::now());
            if chat {
                with_chat(app);
            }
            let what = format!("{what}, chat {chat}");
            agrees(app, &what, &mut failures, &mut met);
            app.start_close();
        }
    };
    each_fixture("agree", &mut walk);
    each_project_screen("agree", &mut walk);

    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // Each refusal was met, and acts too.
    for refusal in Refusal::all().filter(|r| *r != Refusal::AtWork) {
        assert!(met.contains(&Some(refusal)), "{refusal:?} was not met");
    }
    assert!(met.contains(&None));
}
