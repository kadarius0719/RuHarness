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

// While the project cannot be read: the run waits.

/// A run over `ids`, the digest of `app`'s own first piece as the dialog that
/// starts a run takes it: its re-check can start.
fn run_from(app: &App, ids: &[&str]) -> RecheckRun {
    let mut run = run_of(ids);
    let u = app.snapshot.unit(ids[0]).unwrap();
    let dir = u.crate_dir.clone().unwrap();
    run.pieces[0].1 = harness_core::program::crate_digest_of(&u.unit, &dir).unwrap();
    run
}

/// The piece in hand is being re-checked, and the next cannot start (there is
/// no such piece), so the run's end is reached without another command.
fn in_hand(tag: &str) -> (App, String) {
    let (mut app, green, _) = zopfli(tag);
    app.recheck_run = Some(run_from(&app, &[&green, "u-nowhere"]));
    let Command::Spawn(p) = app.recheck_run_step(Instant::now()) else {
        panic!("its re-check starts: {:?}", app.notice)
    };
    app.on_spawned(&p);
    (app, green)
}

/// It ends with `code`; the read after it fails, or not.
fn ends(app: &mut App, code: i32, reads: bool) {
    use std::os::unix::process::ExitStatusExt;
    let _ = app.on_child_exit(std::process::ExitStatus::from_raw(code << 8));
    assert_eq!(app.load_now(), reads);
}

/// What the read after a re-check that ended with `code` finds of `id`: red
/// after exit 10; after exit 1 no verdict. (The copy's files hold the green
/// one of before.)
fn found(app: &mut App, id: &str, code: i32) {
    let of = |u: &&mut crate::model::UnitView| u.unit.id == id;
    let u = app.snapshot.units.iter_mut().find(of).unwrap();
    match code {
        0 => {}
        10 => u.report.verdict.green = Some(false),
        _ => u.report.verdict.green = None,
    }
}

/// How the run ended: its line (but for the time it took), and the log's rows
/// of it.
fn ended(app: &App) -> (String, Vec<String>) {
    assert!(app.recheck_run.is_none());
    let rows = (app.runlog.events.iter())
        .filter(|e| e.k == runlog::Kind::Cockpit)
        .map(|e| e.words.clone())
        .collect();
    (app.last.clone().unwrap(), rows)
}

/// The run waits before its first piece, and after a piece's command whose
/// read failed, for as long as no read succeeds: nothing starts, nothing is
/// decided. Then it goes on as if every read had succeeded. A command that
/// ended with neither its yes nor its no says besides that the project could
/// not be read then.
#[test]
fn it_waits_while_the_project_cannot_be_read() {
    use crate::view::tests::unread::{fails, lands, Mistake};
    let (mut app, green, _) = zopfli("recheck-run-unread-first");
    app.recheck_run = Some(run_from(&app, &[&green]));
    let mistake = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert!(app.recheck_run.as_ref().is_some_and(|r| !r.started));
    app.tick();
    assert_eq!(app.load_request, Some(LoadWhy::Tick), "it reads by itself");
    assert!(!app.load_now());
    mistake.mend();
    lands(&mut app);
    assert!(matches!(
        app.recheck_run_step(Instant::now()),
        Command::Spawn(_)
    ));

    for code in [0, 10, 1] {
        let (mut good, id) = in_hand(&format!("recheck-run-read-{code}"));
        ends(&mut good, code, true);
        found(&mut good, &id, code);
        assert_eq!(good.recheck_run_step(Instant::now()), Command::None);

        let (mut app, id) = in_hand(&format!("recheck-run-unread-{code}"));
        let mistake = Mistake::in_config(&app);
        ends(&mut app, code, false);
        let rows = app.runlog.events.len();
        for _ in 0..3 {
            assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
            let run = app.recheck_run.as_ref().expect("it waits");
            assert!(run.done.is_empty() && run.piece() == Some(id.as_str()));
            assert_eq!(app.runlog.events.len(), rows, "{code}");
            app.tick();
            assert!(!app.load_now(), "{code}");
        }
        mistake.mend();
        lands(&mut app);
        found(&mut app, &id, code);
        assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
        let (line, mut rows) = ended(&app);
        let (want, want_rows) = ended(&good);
        assert_eq!(line, want, "{code}");
        let adds = "; the project could not be read when it ended";
        let added = rows.iter().filter(|r| r.contains(adds)).count();
        assert_eq!(added, usize::from(code == 1), "{code}: {rows:#?}");
        for r in &mut rows {
            *r = r.replace(adds, "");
        }
        assert_eq!(rows, want_rows, "{code}");
    }
}

/// Stopped while it waits: by Esc, or by quitting. The piece in hand is said
/// by its command's own word (exit 0 it passed, exit 10 it was red), else
/// that what came of it was not known, and it is in no count then; that the
/// project could not be read, and why. Space re-checks nothing then, and is
/// not named.
#[test]
fn stopped_while_it_waits_it_says_what_the_command_said() {
    use crate::view::tests::unread::Mistake;
    for (code, says, known) in [
        (
            0,
            "after 1 of 2 pieces: 1 checked ✓, 1 not re-checked yet. ",
            true,
        ),
        (
            10,
            "after 1 of 2 pieces: 0 checked ✓, 1 not re-checked yet — PIECE failed: open it to \
             see why. ",
            true,
        ),
        (
            1,
            "after 0 of 2 pieces: 0 checked ✓, 1 not re-checked yet. ",
            false,
        ),
    ] {
        for quit in [false, true] {
            let what = format!("exit {code}, quit: {quit}");
            let (mut app, id) = in_hand(&format!("recheck-run-stop-{code}-{quit}"));
            let _mistake = Mistake::in_config(&app);
            ends(&mut app, code, false);
            if quit {
                app.recheck_run_cancel(true);
            } else {
                app.recheck_run_esc();
                assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
            }
            assert!(app.recheck_run.is_none(), "{what}");
            let why = app.unread_line().unwrap();
            let how = if quit { "you quit" } else { "you pressed Esc" };
            let unknown = match known {
                true => String::new(),
                false => format!("; what came of {id} was not known"),
            };
            assert_eq!(
                app.last.as_deref().unwrap(),
                format!(
                    "Re-check stopped ({how}) {}The project could not be read then \
                     ({why}){unknown}.",
                    says.replace("PIECE", &id)
                ),
                "{what}"
            );
        }
    }
    // The last piece passed, and Esc: every piece is done, and it says so.
    let (mut app, green, _) = zopfli("recheck-run-stop-last");
    app.recheck_run = Some(run_from(&app, &[&green]));
    let Command::Spawn(p) = app.recheck_run_step(Instant::now()) else {
        panic!("its re-check starts")
    };
    app.on_spawned(&p);
    let _mistake = Mistake::in_config(&app);
    ends(&mut app, 0, false);
    app.recheck_run_esc();
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    let line = app.last.clone().unwrap();
    assert!(
        line.starts_with("1 piece checked ✓ on this computer (")
            && line.contains("). The project could not be read then (parse error in "),
        "{line}"
    );
}

/// Esc while it waits, with a read of the project on its way and another
/// always asked for before it lands: it stops once the read on its way has
/// failed. Until then it says that it is stopping, no longer that Esc stops
/// it, and no read more is asked for it.
#[test]
fn esc_stops_it_once_the_read_on_its_way_has_failed() {
    use crate::view::tests::unread::Mistake;
    let (mut app, _) = in_hand("recheck-run-slow");
    let _mistake = Mistake::in_config(&app);
    ends(&mut app, 0, false);
    let why = app.unread().unwrap().to_string();
    app.tick();
    assert_eq!(app.load_request.take(), Some(LoadWhy::Tick));
    app.loading = true;
    app.tick();
    assert_eq!(app.load_request, None, "reads do not pile up");
    app.recheck_run_esc();
    for _ in 0..3 {
        app.tick();
        assert_eq!(app.load_request, None, "none more after Esc");
        assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
        assert!(app.recheck_run.is_some(), "the read has not ended");
    }
    assert_eq!(
        app.notice.as_ref().unwrap().text,
        "the re-check is stopping — a read of the project has to end first"
    );
    assert_eq!(
        app.recheck_run_line_fit(200).unwrap(),
        "The re-check is stopping · a read of the project has to end first"
    );
    let row = app.unread_standing(120).unwrap();
    assert!(row.ends_with("The re-check is stopping."), "{row}");
    app.request_load(LoadWhy::Key);
    assert!(!app.on_loaded(Err(why), LoadWhy::Tick));
    assert!(app.load_request.is_some() && app.loading);
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert!(app.recheck_run.is_none());
    let line = app.last.clone().unwrap();
    assert!(
        line.starts_with(
            "Re-check stopped (you pressed Esc) after 1 of 2 pieces: 1 checked ✓, 1 not \
             re-checked yet. The project could not be read then ("
        ),
        "{line}"
    );
}

/// A piece's re-check that could not be started holds no exit status: the one
/// kept is of the piece before it. The piece is said not re-checked, with why,
/// and is never taken for checked, also when the run is stopped while the
/// project cannot be read.
#[test]
fn a_re_check_that_could_not_start_takes_no_exit_status_of_another() {
    use crate::view::tests::unread::{fails, Mistake};
    let (mut app, piece, _) = zopfli("recheck-run-no-spawn");
    let mut run = run_from(&app, &[&piece, &piece, "u-nowhere"]);
    // The one piece with a crate, twice: its first re-check is a yes.
    run.pieces[1].1 = run.pieces[0].1.clone();
    app.recheck_run = Some(run);
    let Command::Spawn(p) = app.recheck_run_step(Instant::now()) else {
        panic!("the first starts: {:?}", app.notice)
    };
    app.on_spawned(&p);
    ends(&mut app, 0, true);
    let Command::Spawn(p) = app.recheck_run_step(Instant::now()) else {
        panic!("the second starts: {:?}", app.notice)
    };
    assert_eq!(p.unit.as_deref(), Some(piece.as_str()));
    app.on_spawn_failed(p, "no such file");
    let _mistake = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Key);
    app.recheck_run_esc();
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    let (line, rows) = ended(&app);
    assert!(
        line.starts_with(&format!(
            "Re-check stopped (you pressed Esc) after 2 of 3 pieces: 1 checked ✓, 1 not \
             re-checked yet — {piece} failed: open it to see why. The project could not be \
             read then ("
        )),
        "{line}"
    );
    let row = format!("{piece} was not re-checked: it could not start: no such file");
    assert!(rows.contains(&row), "{rows:#?}");
}
