//! The re-check of every piece made elsewhere: its order, that a failure
//! does not stop it, its end line, Esc and a stopped command.

use super::*;
use crate::app::tests::app_of;

/// zopfli's verified piece (green, checked here) and the plan's order.
fn zopfli(tag: &str) -> (App, String, Vec<String>) {
    let app = app_of("targets/zopfli", tag);
    let order: Vec<String> = app
        .snapshot
        .execution_order()
        .into_iter()
        .map(|i| app.snapshot.units[i].unit.id.clone())
        .collect();
    let green = app
        .snapshot
        .units
        .iter()
        .find(|u| u.report.verdict.green == Some(true))
        .expect("a green piece")
        .unit
        .id
        .clone();
    (app, green, order)
}

fn run_of(ids: &[&str]) -> RecheckRun {
    RecheckRun::new(
        ids.iter()
            .map(|i| (i.to_string(), "d".to_string()))
            .collect(),
        Instant::now(),
    )
}

/// The pieces are the ones checked elsewhere, in the plan's order — not
/// the order their states were set in.
#[test]
fn the_queue_follows_the_plans_order() {
    let (mut app, _, order) = zopfli("recheck-run-order");
    for id in order.iter().rev().take(3) {
        let i = app
            .snapshot
            .units
            .iter()
            .position(|u| &u.unit.id == id)
            .unwrap();
        app.files.units[i].state = UnitState::Attention(Cause::MadeElsewhere { unit: id.clone() });
    }
    let want: Vec<String> = order.iter().rev().take(3).rev().cloned().collect();
    assert_eq!(app.made_elsewhere_pieces(), want);
    assert_eq!(app.recheck_here_offered(), 3);
}

/// A piece that cannot be re-checked (or fails) is said, and the run goes
/// on to the next: the pieces are independent. The end line names it.
#[test]
fn a_failure_does_not_stop_the_others() {
    let (mut app, green, _) = zopfli("recheck-run-failure");
    // The green piece's command "ran" (handed to the loop, ended, read).
    let mut run = run_of(&[&green, "u-nowhere", "u-gone"]);
    run.started = true;
    app.recheck_run = Some(run);
    let now = Instant::now();
    // The first is decided green; the next two cannot start (no such
    // piece): each is failed, and the run reaches its end.
    assert_eq!(app.recheck_run_step(now), Command::None);
    assert!(app.recheck_run.is_none(), "it ended");
    let line = app.last.clone().unwrap();
    assert_eq!(
        line,
        "1 of 3 checked ✓ — u-nowhere and u-gone failed: open them to see why"
    );
    assert!(app.last_bad && !app.last_good);
}

/// A re-check that ended with no verdict leaves the last one, green as it
/// is, on record: that is no pass here. One that did not finish is not said to
/// have ended so for the note an earlier check left.
#[test]
fn a_recheck_with_no_verdict_is_no_pass() {
    let (mut app, green, _) = zopfli("recheck-run-no-verdict");
    let u = (app.snapshot.units.iter_mut())
        .find(|u| u.unit.id == green)
        .unwrap();
    u.report.verdict.stale = vec![harness_core::status::NOT_JUDGED.into()];
    u.report.not_judged = Some(harness_core::not_judged::Recheck {
        unit: green.clone(),
        when: "2026-12-22T10:00:00Z".into(),
        switches: None,
        pieces: vec![],
        why: "seen".into(),
        verdict: String::new(),
        cut_off: None,
    });
    let i = (app.snapshot.units.iter())
        .position(|u| u.unit.id == green)
        .unwrap();
    app.files.units[i].state = crate::files::unit_state(&app.snapshot.units[i]);
    let mut ends = |before: Option<harness_core::not_judged::Recheck>| {
        let mut run = run_of(&[&green]);
        run.started = true;
        run.note_before = before;
        app.recheck_run = Some(run);
        assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
        assert!(!app.last_good);
        (app.last.clone().unwrap(), app.last_bad)
    };
    let not_judged = format!("0 of 1 checked ✓ — {green} could not be judged: open it to see why");
    assert_eq!(ends(None), (not_judged.clone(), false));
    let mut note = harness_core::not_judged::Recheck {
        unit: green.clone(),
        when: "2026-12-22T10:00:00Z".into(),
        switches: None,
        pieces: vec![],
        why: "seen".into(),
        verdict: String::new(),
        cut_off: None,
    };
    // The very note an earlier check left: this one said nothing at all.
    assert_eq!(
        ends(Some(note.clone())),
        (
            format!("0 of 1 checked ✓ — {green} failed: open it to see why"),
            true
        )
    );
    // One of its own, though an earlier check had ended so too.
    note.when = "2026-12-22T09:00:00Z".into();
    assert_eq!(ends(Some(note)), (not_judged, false));
}

/// The end line's words: all, one failed, several failed, Esc, a stopped
/// command.
#[test]
fn the_end_line_sums_up_in_one_line() {
    let now = Instant::now();
    let mut run = run_of(&["u-a", "u-b", "u-c"]);
    for id in ["u-a", "u-b", "u-c"] {
        run.done.push((id.into(), Outcome::Passed));
    }
    run.at = 3;
    let line = run.end_line(now);
    assert!(
        line.starts_with("3 pieces checked ✓ on this computer ("),
        "{line}"
    );
    run.done[1].1 = Outcome::Failed("its check was red".into());
    assert_eq!(
        run.end_line(now),
        "2 of 3 checked ✓ — u-b failed: open it to see why"
    );
    // One that ended with no verdict did not fail, and did not pass.
    run.done[2].1 = Outcome::NotJudged;
    assert_eq!(
        run.end_line(now),
        "1 of 3 checked ✓ — u-b failed: open it to see why — u-c could not be judged: open it to \
         see why"
    );
    // Stopped after the second piece: how far it got, and the way on.
    let mut run = run_of(&["u-a", "u-b", "u-c"]);
    run.done.push(("u-a".into(), Outcome::Passed));
    run.done.push(("u-b".into(), Outcome::Failed("red".into())));
    run.at = 2;
    run.esc = true;
    assert_eq!(
        run.end_line(now),
        "Re-check stopped (you pressed Esc) after 2 of 3 pieces: 1 checked ✓, 1 not re-checked \
         yet — u-b failed: open it to see why; Space re-checks the rest"
    );
}

/// Esc stops after the piece in hand: that piece is decided, the next is
/// not started.
#[test]
fn esc_stops_after_the_piece_in_hand() {
    let (mut app, green, _) = zopfli("recheck-run-esc");
    let mut run = run_of(&[&green, "u-next"]);
    run.started = true;
    run.esc = true;
    app.recheck_run = Some(run);
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert!(app.recheck_run.is_none());
    assert_eq!(
        app.last.as_deref(),
        Some(
            "Re-check stopped (you pressed Esc) after 1 of 2 pieces: 1 checked ✓, 1 not \
             re-checked yet; Space re-checks the rest"
        )
    );
    assert!(app.last_stopped);
}

/// The running command stopped by the person: the piece in hand is not
/// counted, the run ends; quitting ends it at once.
#[test]
fn a_stopped_command_ends_the_run() {
    let (mut app, green, _) = zopfli("recheck-run-cancel");
    let mut run = run_of(&[&green, "u-next"]);
    run.started = true;
    app.recheck_run = Some(run);
    app.recheck_run_cancel(false);
    assert!(app.recheck_run.is_some(), "it ends at its next step");
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert_eq!(
        app.last.as_deref(),
        Some(
            "Re-check stopped (you stopped the running command) after 0 of 2 pieces: 0 checked \
             ✓, 2 not re-checked yet; Space re-checks the rest"
        )
    );
    app.recheck_run = Some(run_of(&["u-a"]));
    app.recheck_run_cancel(true);
    assert!(app.recheck_run.is_none());
}

/// While it runs, a step never starts a second command over a running one
/// or an unread ledger.
#[test]
fn it_waits_for_the_command_and_the_read() {
    let (mut app, green, _) = zopfli("recheck-run-wait");
    app.recheck_run = Some(run_of(&[&green]));
    app.running = true;
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert!(app.recheck_run.as_ref().is_some_and(|r| r.done.is_empty()));
    app.running = false;
    app.loading = true;
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert!(app.recheck_run.as_ref().is_some_and(|r| r.done.is_empty()));
}
