//! A piece in Rust and accepted whose check is out of date only because a
//! piece it is checked with changed (2026-12-09, after a real plan run
//! showed the pieces it had just accepted as `⚠ needs attention`): calm on
//! the tree, in the counts, on the card, in the Next lines and the legend.

use super::*;
use crate::files::UnitState;
use crate::menu::Action;

/// zopfli's first two pieces due a re-check, the next three done, the rest
/// as the fixture has them (no Rust yet); the tree's rows rebuilt. In a
/// copy without the person's features (as the person's real project is):
/// the two due pieces are in Rust and accepted, their verdicts green and
/// out of date only because a piece they are checked with changed — so
/// each is behind by the core's own rule, with no features at all.
pub(super) fn two_due(tag: &str) -> (App, [String; 2]) {
    let mut app = crate::app::tests::app_of_without_features("targets/zopfli", tag);
    assert!(matches!(
        app.snapshot.features,
        harness_core::features::FeatureSnapshot::None
    ));
    let ledger = app.snapshot.ledger();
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
        if n < 2 {
            let u = &mut app.snapshot.units[*i];
            u.unit.status = harness_core::plan::UnitStatus::Verified;
            let oracle = u.unit.oracle.get_or_insert_with(Default::default);
            let name = oracle
                .entry("rust_crate")
                .or_insert_with(|| format!("due{n}_rs").into())
                .as_str()
                .unwrap()
                .to_string();
            std::fs::create_dir_all(ledger.unit_dir(&u.unit.id).join(name)).unwrap();
            let r = &mut u.report;
            r.status = "verified".into();
            r.verdict.state = harness_core::status::VerdictState::Present;
            r.verdict.green = Some(true);
            r.verdict.stale = vec!["dependencies".into()];
            r.features = None;
        }
    }
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
    assert_eq!(app.behind_pieces(), [ids[0].clone(), ids[1].clone()]);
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
    // The tool row's Next step: the facts, then the one Re-check of every
    // piece behind — in a project without features too.
    let next = app.next_step().expect("a Next step");
    assert_eq!(
        next.text,
        "2 pieces are in Rust with a check that is out of date — Re-check the 2 pieces not yet \
         checked"
    );
    assert_eq!(next.action, Some(Action::Act(Act::RecheckBehind)));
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
    // The tool row: its Next step is the one Re-check of both.
    app.mode = Mode::Normal;
    app.select(Selection::Project);
    let tool = text(&render(&mut app, 80, 24));
    println!("{tool}");
    let words = tool.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains("Re-check the 2 pieces not yet checked"),
        "{tool}"
    );
    assert!(!words.contains(&format!("Re-check {first}")), "{tool}");
}

/// Space on the tool row, with pieces due and no plan run offered: the one
/// Re-check of them all, its dialog the whole `verify --behind`; the menu
/// has it too. With a plan run offered, the Next is the run's own words —
/// its end re-checks them — and the menu still has the Re-check.
#[test]
fn space_on_the_tool_row_rechecks_every_due_piece_at_once() {
    let (mut app, _) = two_due("recheck-due-space");
    app.select(Selection::Project);
    assert_eq!(app.plan_run_offered(), 0);
    assert_eq!(key(&mut app, ' '), Command::None);
    let Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(c.title, "Re-check the 2 pieces not yet checked?");
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(argv[2..4], ["verify", "--behind"], "{argv:?}");
    code(&mut app, KeyCode::Esc);
    app.mode = Mode::Normal;
    let label = "Re-check the 2 pieces not yet checked";
    assert!(app.menu_items().iter().any(|i| i.label == label));
    // The chat on: a run is offered, and it comes first.
    super::project::with_chat(&mut app);
    let n = app.plan_run_offered();
    assert!(n > 0);
    let next = app.next_step().expect("a Next step");
    assert_eq!(next.text, crate::app::plan_run::next_words(n));
    assert_eq!(next.action, Some(Action::RunPlan));
    assert!(app.menu_items().iter().any(|i| i.label == label));
}

/// A piece behind that waits for the person's yes is not in the one
/// Re-check: the offer counts the others and says what it passes over, its
/// own Re-check is greyed with the reason, which its view says too; with
/// only such pieces left, nothing offers a Re-check that would check none.
#[test]
fn a_piece_that_waits_for_a_yes_is_passed_over() {
    let (mut app, [first, second]) = two_due("recheck-due-waits");
    let at = |app: &App, id: &str| {
        (app.snapshot.units.iter())
            .position(|u| u.unit.id == id)
            .unwrap()
    };
    let why = "it was not checked, and its Rust stays in use: you have not allowed it";
    let i = at(&app, &first);
    app.snapshot.units[i].stops_a_check = Some(why.into());
    assert_eq!(app.behind_pieces().join(" "), second);
    assert_eq!(app.behind_not_checkable().join(" "), first);

    app.select(Selection::Project);
    let next = app.next_step().expect("a Next step");
    assert_eq!(next.action, Some(Action::Act(Act::RecheckBehind)));
    key(&mut app, ' ');
    let Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(c.title, "Re-check the 1 piece not yet checked?");
    let passes = format!("Passes over {first}: its card says what it waits for.");
    assert!(c.body.contains(&passes), "{:?}", c.body);
    code(&mut app, KeyCode::Esc);
    app.mode = Mode::Normal;

    app.select(Selection::Unit(first.clone()));
    let recheck = Action::Act(Act::Verify);
    let greyed = (app.menu_items().into_iter())
        .find(|i| i.action == recheck)
        .and_then(|i| i.greyed);
    assert_eq!(greyed.as_deref(), Some(why));
    let screen = text(&render(&mut app, 200, 40));
    assert!(screen.contains(why), "{screen}");
    let advice = app.unit_advice(i).expect("advice");
    assert!(
        advice.text.contains("it waits for you before the next one"),
        "{}",
        advice.text
    );
    assert_eq!(advice.action, None);

    let j = at(&app, &second);
    app.snapshot.units[j].stops_a_check = Some(why.into());
    app.select(Selection::Project);
    let label = "Re-check the";
    assert!(!app.menu_items().iter().any(|i| i.label.starts_with(label)));
    let next = app.next_step().expect("a Next step");
    assert_ne!(next.action, Some(Action::Act(Act::RecheckBehind)));
}

/// Why a last check is out of date is said in the words every command uses,
/// whatever the reason: never the record's own name for it.
#[test]
fn every_reason_a_check_is_out_of_date_is_said_in_words() {
    let id = "u001-katajainen";
    let mut app =
        crate::app::tests::app_of_without_features("targets/zopfli", "recheck-due-reasons");
    app.select(Selection::Unit(id.into()));
    let at = (app.snapshot.units.iter())
        .position(|u| u.unit.id == id)
        .unwrap();
    for reason in [
        "driver",
        "driver-missing",
        "rust-crate",
        "exports",
        "configuration",
        "dependencies",
        harness_core::status::ONE_RUN,
    ] {
        app.snapshot.units[at].report.verdict.stale = vec![reason.into()];
        let screen = text(&render(&mut app, 240, 40));
        let words = harness_core::status::stale_words(reason);
        assert!(!words.contains(reason), "{reason}: {words}");
        assert!(
            screen.contains(&format!("green, but out of date ({words}) — re-check")),
            "{reason}: {screen}"
        );
    }
}

/// A piece in Rust whose newest check ended with no verdict: never "done",
/// never current; what was seen is on its card, and Space checks it again.
#[test]
fn a_piece_whose_newest_check_ended_with_no_verdict_is_never_done() {
    let (mut app, [first, _]) = two_due("recheck-no-verdict");
    let at = (app.snapshot.units.iter())
        .position(|u| u.unit.id == first)
        .unwrap();
    let report = &mut app.snapshot.units[at].report;
    report.verdict.stale = vec![harness_core::status::NOT_JUDGED.into()];
    report.not_judged = Some(harness_core::not_judged::Recheck {
        unit: first.clone(),
        when: "2026-12-22T10:00:00Z".into(),
        switches: None,
        pieces: vec!["u-room".into()],
        why: "With the memory checker on it fails already:\n  in work_sum".into(),
        verdict: String::new(),
        cut_off: None,
    });
    let state = crate::files::unit_state(&app.snapshot.units[at]);
    assert!(!state.in_rust() && state.word() == "needs attention");
    app.files.units[at].state = state;
    let sel = Selection::Unit(first.clone());
    let next = app.advice(&sel).unwrap();
    assert_eq!(next.action, Some(Action::Act(Act::Verify)));
    assert_eq!(
        next.text,
        "look at the Rust of u-room first, then Re-check it"
    );
    app.select(sel);
    let screen = text(&render(&mut app, 240, 40));
    assert!(
        screen.contains("its newest check ended with no verdict on it"),
        "{screen}"
    );
    let card = crate::explain::explain(&app, &app.selection)
        .card
        .join("\n");
    assert!(card.contains("in work_sum"), "{card}");
    assert!(app.behind_pieces().contains(&first));

    // Ended so twice since a run of the C was cut off: the card names the
    // measure that settles it.
    let report = &mut app.snapshot.units[at].report;
    report.not_judged.as_mut().unwrap().cut_off = Some(harness_core::not_judged::CutOff {
        again: true,
        ..Default::default()
    });
    let card = crate::explain::explain(&app, &app.selection)
        .card
        .join("\n");
    assert!(
        card.contains(&format!(
            "What to do, in a terminal: `harness gen-driver {first} --measure-again"
        )),
        "{card}"
    );
    // In a cockpit opened on a tool, the command is the tool's.
    app.config.tool = Some("t-cli".into());
    let card = crate::explain::explain(&app, &app.selection)
        .card
        .join("\n");
    assert!(
        card.contains(&format!(
            "`harness gen-driver {first} --measure-again --tool t-cli`"
        )),
        "{card}"
    );
}
