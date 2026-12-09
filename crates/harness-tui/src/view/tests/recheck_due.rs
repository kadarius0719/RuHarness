//! A piece in Rust and accepted whose check is out of date only because a
//! piece it is checked with changed (2026-12-09, after a real plan run
//! showed the pieces it had just accepted as `⚠ needs attention`): calm on
//! the tree, in the counts, on the card, in the Next lines and the legend.

use super::*;
use crate::files::UnitState;
use crate::menu::Action;

/// zopfli's first two pieces due a re-check, the next three done, the rest
/// as the fixture has them (no Rust yet); the tree's rows rebuilt.
fn two_due(tag: &str) -> (App, [String; 2]) {
    let mut app = app_of("targets/zopfli", tag);
    let order = app.snapshot.execution_order();
    let ids: Vec<String> = order
        .iter()
        .map(|i| app.snapshot.units[*i].unit.id.clone())
        .collect();
    for (n, i) in order.iter().enumerate().take(5) {
        app.files.units[*i].state = match n {
            0 => UnitState::RecheckDue(vec![ids[3].clone()]),
            1 => UnitState::RecheckDue(vec![ids[3].clone(), ids[4].clone()]),
            _ => UnitState::Migrated(Origin::Pipeline),
        };
    }
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
    (app, [ids[0].clone(), ids[1].clone()])
}

/// The state's words everywhere, and the tool row's counts and Next step:
/// in Rust, never needing attention, the Re-check that already exists.
#[test]
fn a_piece_due_a_recheck_is_counted_in_rust_and_said_calmly() {
    let (mut app, [first, second]) = two_due("recheck-due-words");
    // Counted in Rust in the tool row's counts, never in ⚠.
    let (glyph, counts) = row_label(&app, &Selection::Project);
    assert_eq!(glyph, "");
    assert!(counts.starts_with("✓5/"), "{counts}");
    assert!(!counts.contains('⚠'), "{counts}");
    // Said apart in words on the tool row's View title.
    let words = project_count_words(&app);
    assert!(words.contains("2 to re-check"), "{words}");
    assert!(!words.contains("attention"), "{words}");
    // The tree row: the done mark and its word.
    let (glyph, word) = row_label(&app, &Selection::Unit(first.clone()));
    assert_eq!((glyph, word.as_str()), ("✓", "done · re-check due"));
    // The tool row's Next step: the facts, then a Re-check (zopfli has a
    // features file: the one Re-check of every piece behind when it takes
    // them, else the first piece's own).
    let next = app.next_step().expect("a Next step");
    assert!(
        next.text
            .starts_with("2 pieces are in Rust with a check that is out of date — Re-check "),
        "{}",
        next.text
    );
    assert!(
        matches!(
            next.action,
            Some(Action::Act(Act::RecheckBehind)) | Some(Action::OpenUnit(_))
        ),
        "{:?}",
        next.action
    );
    if let Some(Action::OpenUnit(id)) = &next.action {
        assert_eq!(id, &first);
    }
    // The legend behind `?`: one entry, in the long page.
    let legend: Vec<&(&str, &str)> = HELP_LEGEND
        .iter()
        .filter(|(_, w)| w.starts_with("done · re-check due"))
        .collect();
    assert_eq!(
        legend,
        [&(
            "✓",
            "done · re-check due — in Rust and accepted; a piece it is checked with has changed \
             since its last check. Re-check brings it up to date; a plan run does it by itself \
             at its end."
        )]
    );
    app.mode = Mode::Help { scroll: 0 };
    key(&mut app, 'j');
    let help = text(&render(&mut app, 120, 200));
    assert!(
        help.contains("✓   done · re-check due — in Rust and accepted"),
        "{help}"
    );
    app.mode = Mode::Normal;
    // The second piece names both pieces it is checked with.
    app.select(Selection::Unit(second.clone()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains(&format!(
            "✓ {second} done · re-check due — pieces it is checked with"
        )),
        "{screen}"
    );
    assert!(!screen.contains("needs attention"), "{screen}");
}

/// The drawing at 80×24: two pieces due a re-check among done and pending
/// ones, the first selected and its card open — printed, to be read.
#[test]
fn a_piece_due_a_recheck_drawn_at_80_columns() {
    let (mut app, [first, _]) = two_due("recheck-due-draw");
    app.select(Selection::Unit(first.clone()));
    let tree = text(&render(&mut app, 80, 24));
    println!("{tree}");
    assert!(tree.contains("done · re-check due"), "{tree}");
    assert!(!tree.contains("needs attention"), "{tree}");
    key(&mut app, 'i');
    let card = text(&render(&mut app, 80, 24));
    println!("{card}");
    assert!(card.contains("Now  in Rust and accepted."), "{card}");
    assert!(card.contains("Re-check brings it up to"), "{card}");
    assert!(!card.contains("needs attention"), "{card}");
}
