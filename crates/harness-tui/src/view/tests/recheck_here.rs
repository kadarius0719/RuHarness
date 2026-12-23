//! A project brought from another computer (the owner's cold walk on a cmark
//! copy, 2026-12-15): every finished piece's last check was made elsewhere,
//! and the judge must check each again here. One action re-checks them
//! all: the tool row's Next line and menu, one dialog, the running line,
//! one end line; a piece waiting for it says so on its step line. Drawn at
//! 80 columns; set `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::*;
use crate::app::recheck_run::{self, Outcome, RecheckRun};
use crate::files::{Cause, UnitState};
use crate::menu::Action;

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// zopfli with its first `n` pieces (in the plan's order) checked on
/// another computer; the tree's rows rebuilt. Their ids, in that order.
pub(super) fn made_elsewhere(tag: &str, n: usize) -> (App, Vec<String>) {
    let mut app = crate::app::tests::app_of("targets/zopfli", tag);
    let order = app.snapshot.execution_order();
    let mut ids = Vec::new();
    for i in order.iter().take(n) {
        let id = app.snapshot.units[*i].unit.id.clone();
        app.files.units[*i].state = UnitState::Attention(Cause::MadeElsewhere { unit: id.clone() });
        ids.push(id);
    }
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
    (app, ids)
}

/// The words of the screen's rows, joined with one space.
fn words(screen: &str) -> String {
    screen.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The View pane's words (right of the Files pane), joined with one space.
fn view_words(screen: &str) -> String {
    screen
        .lines()
        .filter_map(|l| l.split_once("││").map(|(_, v)| v.trim_end_matches('│')))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Two or more: the tool row's Next line and its menu offer the one
/// action; the journey's step says what the pieces wait for. One alone
/// keeps a line that names it.
#[test]
fn the_tool_row_offers_one_recheck_of_every_piece_made_elsewhere() {
    let (mut app, ids) = made_elsewhere("recheck-here-next", 3);
    app.select(Selection::Project);
    assert_eq!(app.made_elsewhere_pieces(), ids, "the plan's order");
    let next = app.next_step().expect("a Next step");
    assert_eq!(next.text, "Re-check all 3 pieces on this computer");
    assert_eq!(next.action, Some(Action::RecheckHere));
    assert!(app
        .menu_items()
        .iter()
        .any(|i| i.label == "Re-check all 3 pieces on this computer" && i.greyed.is_none()));
    let screen = text(&render(&mut app, 80, 24));
    show("the tool row at 80×24", &screen);
    let w = view_words(&screen);
    assert!(
        w.contains("Next: Re-check all 3 pieces on this computer — press Space"),
        "{screen}"
    );
    // A piece waiting for its re-check: its own step says so, not Accept.
    app.select(Selection::Unit(ids[0].clone()));
    let screen = text(&render(&mut app, 80, 24));
    show("a piece checked elsewhere at 80×24", &screen);
    assert!(
        view_words(&screen).contains("Step 8 of 8: Re-check on this computer"),
        "{screen}"
    );
    assert!(!screen.contains("Accept Rust"), "{screen}");
    // One piece alone: its line names it.
    let (app, ids) = made_elsewhere("recheck-here-one", 1);
    assert_eq!(app.recheck_here_offered(), 0);
    let next = app.next_step().expect("a Next step");
    assert!(
        next.text
            .starts_with(&format!("{} needs attention", ids[0])),
        "{}",
        next.text
    );
    assert!(!app
        .menu_items()
        .iter()
        .any(|i| i.action == Action::RecheckHere));
}

/// The tool's "Needs attention" list says once what several pieces checked
/// elsewhere wait for, naming them briefly (the checker's walk of
/// 2026-12-15: the same line under each of 18 pieces); one alone keeps
/// its own line.
#[test]
fn the_needs_attention_list_says_it_once_for_several_pieces() {
    let (mut app, ids) = made_elsewhere("recheck-here-list", 7);
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 80, 40));
    show("the needs-attention list of 7 pieces at 80×40", &screen);
    let w = view_words(&screen);
    assert!(
        w.contains("Needs attention: ⚠ 7 pieces were last checked elsewhere, not here"),
        "{screen}"
    );
    // Five named (each one of the seven), then how many more.
    let named = w
        .split_once("elsewhere, not here ")
        .and_then(|(_, rest)| {
            rest.split_once(" and 2 more — Re-check all 7 pieces on this computer")
        })
        .map(|(names, _)| names.to_string())
        .unwrap_or_else(|| panic!("{screen}"));
    let names: Vec<&str> = named.split(", ").collect();
    assert_eq!(names.len(), 5, "{named}");
    assert!(
        names.iter().all(|n| ids.iter().any(|i| i == n)),
        "{named} {ids:?}"
    );
    assert!(
        !w.contains("its last check was not made in this folder on this computer"),
        "{screen}"
    );
    // While they are re-checked, the list says so.
    let pieces = ids.iter().map(|i| (i.clone(), String::new())).collect();
    app.recheck_run = Some(RecheckRun::new(pieces, std::time::Instant::now()));
    let screen = text(&render(&mut app, 80, 40));
    show(
        "the needs-attention list during the re-check at 80×40",
        &screen,
    );
    assert!(
        view_words(&screen).contains("and 2 more — being re-checked on this computer now"),
        "{screen}"
    );
    // One alone: its own line.
    let (mut app, ids) = made_elsewhere("recheck-here-list-one", 1);
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 80, 40));
    let w = view_words(&screen);
    assert!(w.contains(&format!("⚠ {}", ids[0])), "{screen}");
    assert!(
        w.contains(
            "its last check was not made in this folder on this computer — Re-check with the judge"
        ),
        "{screen}"
    );
}

/// Space on the tool row: one dialog that says what it does and what it
/// costs, in words; its command behind `c`.
#[test]
fn the_one_action_asks_once_in_words() {
    let (mut app, ids) = made_elsewhere("recheck-here-dialog", 3);
    app.select(Selection::Project);
    assert_eq!(key(&mut app, ' '), Command::None);
    let Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(c.title, "Re-check all 3 pieces on this computer?");
    assert_eq!(c.purpose, crate::app::Purpose::RecheckHere(ids.clone()));
    let screen = text(&render(&mut app, 80, 30));
    show("the dialog at 80×30", &screen);
    let w = words(&screen);
    for said in [
        "These 3 pieces were last checked elsewhere, not in this folder on this",
        "No model is used.",
        "does not stop the others",
        "Esc stops after the piece in hand.",
        "Writes: each piece's check and its status in the plan; changes no code.",
        "c show command",
    ] {
        assert!(w.contains(said), "{said}: {screen}");
    }
    assert!(!screen.contains("Command:"), "{screen}");
    key(&mut app, 'c');
    let screen = text(&render(&mut app, 80, 30));
    show("the dialog with its command at 80×30", &screen);
    let w = words(&screen);
    assert!(w.contains("Command:"), "{screen}");
    assert!(w.contains(&format!("verify {}", ids[0])), "{screen}");
    assert!(w.contains("once for each piece"), "{screen}");
    // Not run: said.
    code(&mut app, KeyCode::Esc);
    assert!(app.recheck_run.is_none());
}

/// The running line: which piece, how many done, how to stop; the Next
/// line says the same, and the person's own acts wait.
#[test]
fn the_running_line_says_which_piece_and_how_far() {
    let (mut app, ids) = made_elsewhere("recheck-here-running", 3);
    let pieces = ids.iter().map(|id| (id.clone(), "d".to_string())).collect();
    let mut run = RecheckRun::new(pieces, Instant::now());
    run.at = 1;
    run.done.push((ids[0].clone(), Outcome::Passed));
    app.recheck_run = Some(run);
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 80, 24));
    show("running, at 80×24", &screen);
    assert!(
        screen.contains(&format!(
            " Re-checking: piece 2 of 3 — {} · 1 ✓ · 0 failed · Esc stops",
            ids[1]
        )),
        "{screen}"
    );
    assert_eq!(
        app.next_step().map(|a| a.text),
        Some("The pieces are being re-checked — Esc stops after the piece in hand".into())
    );
    assert!(!app.space_does(&app.next_step().unwrap()));
    // Esc: stops after the piece in hand.
    code(&mut app, KeyCode::Esc);
    assert!(app.recheck_run.as_ref().is_some_and(|r| r.esc));
    let screen = text(&render(&mut app, 80, 24));
    assert!(screen.contains("· stopping"), "{screen}");
    let _ = recheck_run::RECHECK_RUNNING;
}
