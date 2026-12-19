//! The start screen when pieces came with the folder checked on another
//! computer (the owner's walk of the README's first run, 2026-12-18): their
//! check here comes first, on a screen of its own; Space runs the step-by-
//! step view's one re-check of them all, through its item and its dialog
//! closed as `y` would; while it runs the screen walks the pieces; when it
//! ends the screen is what is true then, its end line the note, and a
//! piece that failed leads "Needs you". Space never does nothing silently.
//! On the zopfli fixture, its piece in Rust marked as checked elsewhere as
//! the crate's other re-check tests do. Drawn at 80 by 24; set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::start_screen::{screen, up};
use super::*;
use crate::app::asks::tests::press;
use crate::app::recheck_run::{Outcome, RecheckRun};
use crate::files::{Cause, Origin, UnitState};
use crate::tree::Selection;

/// zopfli's piece in Rust, the one the README's first run shows.
const IN_RUST: &str = "u001-katajainen";

/// `ids` marked as checked on another computer; the tree's rows rebuilt.
fn elsewhere(app: &mut App, ids: &[String]) {
    for id in ids {
        let i = app
            .snapshot
            .units
            .iter()
            .position(|u| &u.unit.id == id)
            .unwrap();
        app.files.units[i].state = UnitState::Attention(Cause::MadeElsewhere { unit: id.clone() });
    }
    rows(app);
}

fn rows(app: &mut App) {
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
}

/// zopfli, chat off, its piece in Rust checked elsewhere, the screen up.
fn readme_shape(tag: &str) -> App {
    let mut app = app_of("targets/zopfli", tag);
    elsewhere(&mut app, &[IN_RUST.to_string()]);
    up(app)
}

/// What the judge's check of `id` here left, as the ledger read again
/// shows it: green and checked here, or red.
fn checked(app: &mut App, id: &str, green: bool) {
    let i = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == id)
        .unwrap();
    app.snapshot.units[i].report.verdict.green = Some(green);
    app.files.units[i].state = if green {
        UnitState::Migrated(Origin::Pipeline)
    } else {
        UnitState::Failing
    };
    rows(app);
}

/// The words of a screen, one space between them.
fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The README's first run: one piece checked elsewhere, others to move.
/// Its check here is the screen, not "Before you start"; the action says
/// it; nothing names a command.
#[test]
fn one_piece_checked_elsewhere_and_others_to_move() {
    let mut app = readme_shape("start-recheck-one");
    let s = screen(&mut app, "one piece checked on another computer");
    assert!(
        s.contains("One thing first: check 1 piece on this computer"),
        "{s}"
    );
    assert!(s.contains(IN_RUST), "named: {s}");
    let w = flat(&s);
    assert!(
        w.contains("came with this folder; its last check was made on another computer"),
        "{s}"
    );
    assert!(
        w.contains("compares it with your C here; no model is asked"),
        "{s}"
    );
    assert!(s.contains("▶  press Space to check it"), "{s}");
    assert!(s.contains("1 to check on this computer · 10 to go"), "{s}");
    assert!(
        !s.contains("Before you start") && !s.contains("Needs you"),
        "{s}"
    );
    for never in ["verify", "harness", "--", "Re-check with the judge"] {
        assert!(!s.contains(never), "{never}: {s}");
    }
}

/// A finished copy: every piece checked elsewhere, none to move: the same
/// screen, the pieces counted (more than four are not named one by one).
#[test]
fn every_piece_checked_elsewhere_and_none_to_move() {
    let mut app = app_of("targets/zopfli", "start-recheck-all");
    let ids: Vec<String> = app
        .snapshot
        .units
        .iter()
        .map(|u| u.unit.id.clone())
        .collect();
    elsewhere(&mut app, &ids);
    let mut app = up(app);
    let s = screen(&mut app, "every piece checked on another computer");
    let n = ids.len();
    assert!(
        s.contains(&format!(
            "One thing first: check {n} pieces on this computer"
        )),
        "{s}"
    );
    assert!(s.contains(&format!("Pieces        ⚠ {n} pieces")), "{s}");
    assert!(
        flat(&s).contains("their last check was made on another computer"),
        "{s}"
    );
    assert!(s.contains("▶  press Space to check them"), "{s}");
    assert!(!s.contains("Needs you"), "{s}");
}

/// The run on: the crab walks at "move", which piece of how many, the last
/// one's outcome, Esc stops after the piece in hand; Space says it is at
/// work.
#[test]
fn the_recheck_running() {
    let mut app = app_of("targets/zopfli", "start-recheck-running");
    let ids: Vec<String> = app
        .snapshot
        .execution_order()
        .into_iter()
        .take(4)
        .map(|i| app.snapshot.units[i].unit.id.clone())
        .collect();
    elsewhere(&mut app, &ids);
    let mut run = RecheckRun::new(
        ids.iter().map(|id| (id.clone(), "d".to_string())).collect(),
        Instant::now(),
    );
    run.at = 1;
    run.done.push((ids[0].clone(), Outcome::Passed));
    app.recheck_run = Some(run);
    checked(&mut app, &ids[0], true);
    let mut app = up(app);
    let s = screen(&mut app, "the re-check running");
    assert!(
        s.contains(&format!("Now           piece 2 of 4: {}", ids[1])),
        "{s}"
    );
    assert!(
        s.contains(&format!(
            "Last          ✓ {} is checked on this computer",
            ids[0]
        )),
        "{s}"
    );
    assert!(s.contains("Esc  stop after this piece"), "{s}");
    assert!(s.contains("3 to check on this computer"), "{s}");
    let model = app.start_model(Instant::now());
    assert_eq!(model.mood, crate::start::Mood::Walking);
    assert!(model.cells.contains(&crate::start::Cell::InHand));
    press(&mut app, KeyCode::Char(' '));
    assert!(
        app.start
            .note
            .as_deref()
            .is_some_and(|n| n.contains("Esc stops it")),
        "{:?}",
        app.start.note
    );
    press(&mut app, KeyCode::Esc);
    assert!(app.recheck_run.as_ref().is_some_and(|r| r.esc));
    let s = screen(&mut app, "the re-check running, Esc pressed");
    assert!(s.contains("stopping after this piece"), "{s}");
}

/// Space runs the one re-check through its item and dialog, as `y` does
/// (no question on screen); it checks green, and the screen goes on by
/// itself to "Go on" with the end line as its note. With the chat off,
/// Space there says why nothing starts and the way out.
#[test]
fn ended_green_it_goes_on_and_space_with_the_chat_off_says_why() {
    let mut app = readme_shape("start-recheck-green");
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::None);
    assert!(
        matches!(app.mode, Mode::Normal),
        "no dialog: {:?}",
        app.mode
    );
    assert!(app.recheck_run.is_some(), "{:?}", app.start.note);
    // The loop's step: the piece's own Re-check, no dialog.
    let Command::Spawn(p) = app.recheck_run_step(Instant::now()) else {
        panic!("no re-check: {:?}", app.notice)
    };
    assert_eq!(p.act, crate::app::Act::Verify);
    assert_eq!(p.unit.as_deref(), Some(IN_RUST));
    let s = screen(&mut app, "the re-check of one piece running");
    assert!(s.contains(&format!("piece 1 of 1: {IN_RUST}")), "{s}");
    // It ended green, the ledger read again.
    checked(&mut app, IN_RUST, true);
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert!(app.recheck_run.is_none());
    let s = screen(&mut app, "after the re-check, green");
    assert!(s.contains("Go on"), "{s}");
    assert!(
        s.contains("1 piece checked ✓ on this computer ("),
        "the end line: {s}"
    );
    assert!(!s.contains("Needs you first"), "{s}");
    // The chat off: no run; Space says so, with the way out.
    assert!(!s.contains("▶"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    let s = screen(&mut app, "after the re-check, Space with the chat off");
    let w = flat(&s);
    assert!(
        w.contains("The chat is off — to use it, quit (q) and start the cockpit again"),
        "{s}"
    );
    assert!(w.contains("or press d to go step by step"), "{s}");
    assert!(app.start.up && app.plan_run.is_none());
}

/// A piece that fails its check here: "Needs you" with that piece first
/// and why, the end line the note; Space opens that piece.
#[test]
fn ended_with_a_piece_failing() {
    let mut app = readme_shape("start-recheck-red");
    press(&mut app, KeyCode::Char(' '));
    let Command::Spawn(_) = app.recheck_run_step(Instant::now()) else {
        panic!("no re-check: {:?}", app.notice)
    };
    checked(&mut app, IN_RUST, false);
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    let s = screen(&mut app, "after the re-check, a piece failed");
    assert!(s.contains("Needs you"), "{s}");
    let first = s
        .lines()
        .skip_while(|l| !l.contains("Needs you"))
        .nth(1)
        .unwrap();
    assert!(first.contains(IN_RUST), "first: {s}");
    assert!(
        flat(&s).contains("the judge said no when it checked it on this computer"),
        "{s}"
    );
    assert!(
        s.contains(&format!("{IN_RUST} failed")),
        "the end line: {s}"
    );
    assert!(s.contains(&format!("press Space to open {IN_RUST}")), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.start.up);
    assert_eq!(app.selection, Selection::Unit(IN_RUST.into()));
}
