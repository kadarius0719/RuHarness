//! What the screens say of a run that is going when the project cannot be
//! read: that it waits, and why; on the standing line, on every row's Next
//! line, in the menus, on the start screen; and with the first good read
//! what they say at other times. What the run does is in
//! `app/plan_run/tests/waits.rs` and `app/recheck_run/tests.rs`. And what
//! else reads by itself, and the notes that quote a reason. Set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::recheck_here::made_elsewhere;
use super::setup_chain::ended;
use super::start_screen::{live_app, screen, show, up};
use super::unread::{fails, lands, row_two, unread, words, Mistake};
use super::*;
use crate::app::asks::tests::{press, said};
use crate::app::recheck_run::RecheckRun;
use crate::app::LoadWhy;
use crate::menu::Action;
use crate::testutil::TmpDir;

const PLAN_NEXT: &str = "Next: The plan run waits until the project can be read — Esc stops it";
const RECHECK_NEXT: &str = "Next: The re-check waits until the project can be read — Esc stops it";

/// A run of the plan on the tool's screen, its first message sent.
fn running(tag: &str, tmp: &TmpDir) -> App {
    let mut app = live_app(tag, tmp);
    app.focus = Focus::Files;
    app.select(Selection::Project);
    press(&mut app, KeyCode::Char(' '));
    arm(&mut app);
    press(&mut app, KeyCode::Char('y'));
    assert!(app.plan_run.is_some(), "{}", said(&app));
    let later = Instant::now() + Duration::from_secs(2);
    assert_eq!(app.plan_run_step(later), Command::None);
    app
}

/// Three pieces' re-check on the tool's screen.
fn rechecking(tag: &str) -> (App, Vec<String>) {
    let (mut app, ids) = made_elsewhere(tag, 3);
    let pieces = ids.iter().map(|i| (i.clone(), "d".into())).collect();
    app.recheck_run = Some(RecheckRun::new(pieces, Instant::now()));
    app.focus = Focus::Files;
    app.select(Selection::Project);
    (app, ids)
}

/// Every place of the tool's screen that says a run is on says, while the
/// project cannot be read, that it waits: true, since no command runs and
/// the run's step does nothing until a read succeeds; and Esc then ends it at
/// its next step. While a command of the run runs, they say what they say at
/// other times: that goes on.
#[test]
fn every_place_that_says_a_run_is_on_says_that_it_waits() {
    let tmp = TmpDir::new("unread-waits");
    for plan in [true, false] {
        let (mut app, next, who, line) = if plan {
            let app = running("unread-waits-plan", &tmp);
            let line = "The plan run waits until the project can be read · Esc stops it";
            (app, PLAN_NEXT, "The plan run waits.", line)
        } else {
            let (app, _) = rechecking("unread-waits-recheck");
            let line = "The re-check waits until the project can be read · Esc stops it";
            (app, RECHECK_NEXT, "The re-check waits.", line)
        };
        let own_line = |app: &App| match app.plan_run {
            Some(_) => app.plan_run_line().unwrap(),
            None => app.recheck_run_line_fit(200).unwrap(),
        };
        let before = own_line(&app);
        let mistake = unread(&mut app);
        assert_eq!(own_line(&app), line);
        for (width, want) in [
            (
                100,
                format!(
                    "Cannot read the project: shown as last read. i says why, g reads again. {who}"
                ),
            ),
            (
                80,
                format!("Cannot read the project. i says why, g reads again. {who}"),
            ),
            // Too narrow for both: the way to go on.
            (
                66,
                "Cannot read the project. i says why, g reads again.".into(),
            ),
        ] {
            assert_eq!(row_two(&mut app, width), want, "{width}");
        }
        // The Next line of the tool's row and of a piece's.
        for sel in [Selection::Project, Selection::Unit("u-hash".into())] {
            app.select(sel.clone());
            let s = text(&render(&mut app, 120, 40));
            show("the Next line", &s);
            assert!(words(&s).contains(next), "{sel:?}\n{s}");
            assert!(!s.contains("Read the project again — press"), "{s}");
        }
        // Space and the person's own acts are refused for it.
        app.select(Selection::Project);
        let refusal = next.strip_prefix("Next: The ").unwrap();
        press(&mut app, KeyCode::Char(' '));
        assert_eq!(said(&app), format!("the {refusal}"));
        let scan = Action::Act(Act::Scan);
        let items = app.menu_items();
        let it = items.iter().find(|i| i.action == scan).unwrap();
        assert_eq!(it.greyed.as_deref(), Some(said(&app).as_str()));
        // A command of the run runs: it goes on.
        app.notice = None;
        app.running = true;
        assert_eq!(own_line(&app), before);
        let row = app.unread_standing(120).unwrap();
        assert!(!row.contains("waits"), "{row}");
        app.running = false;
        // Read again: as before.
        mistake.mend();
        lands(&mut app);
        assert_eq!(own_line(&app), before);
        assert_eq!(app.unread_standing(120), None);
        let s = text(&render(&mut app, 120, 40));
        assert!(!s.contains("waits until the project"), "{s}");
    }
}

/// The start screen while the plan's run waits: the piece in hand waits,
/// Esc stops the run, Space says so; nothing says that it is at work, and no
/// time is foretold. So too the pieces' re-check. After a good read, as
/// before.
#[test]
fn the_start_screen_says_that_the_run_waits() {
    let tmp = TmpDir::new("unread-waits-start");
    let mut app = up(running("unread-waits-start", &tmp));
    let before = screen(&mut app, "the run at work");
    assert!(before.contains("Esc  stop after this step"), "{before}");
    let mistake = unread(&mut app);
    let s = screen(&mut app, "the run waits");
    let w = words(&s);
    assert!(
        w.contains("Now u-cache waits until the project can be read"),
        "{s}"
    );
    assert!(s.contains("Esc  stop the run"), "{s}");
    assert!(
        !s.contains("after this step") && !s.contains("To go"),
        "{s}"
    );
    assert_eq!(
        app.start_model(Instant::now()).mood,
        crate::start::Mood::Still
    );
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::None);
    let s = screen(&mut app, "Space on it");
    assert!(
        words(&s)
            .contains("It waits until the project can be read: Esc stops it, d shows every step"),
        "{s}"
    );
    app.start.note = None;
    mistake.mend();
    lands(&mut app);
    assert_eq!(screen(&mut app, "read again"), before);
    // Esc while it waits and a read is on its way: it is stopping, and Esc is
    // no longer named. Then the read ends: the run's next step ends it, and
    // the screen says so with what was not known.
    let _mistake = unread(&mut app);
    app.loading = true;
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    let s = screen(&mut app, "stopping, a read on its way");
    let w = words(&s);
    assert!(
        w.contains("Now the run is stopping: a read of the project has to end first"),
        "{s}"
    );
    assert!(
        w.contains("It is stopping: a read of the project has to end first; d shows every step"),
        "{s}"
    );
    assert!(!w.contains("Esc") && !w.contains("waits"), "{s}");
    app.loading = false;
    let later = Instant::now() + Duration::from_secs(2);
    assert_eq!(app.plan_run_step(later), Command::None);
    assert!(app.plan_run.is_none());
    let s = screen(&mut app, "stopped while it waited");
    assert!(!words(&s).contains("press Space"), "{s}");

    let (app, ids) = rechecking("unread-waits-start-recheck");
    let mut app = up(app);
    let _mistake = unread(&mut app);
    let s = screen(&mut app, "the re-check waits");
    let now = format!(
        "Now piece 1 of 3: {} waits until the project can be read",
        ids[0]
    );
    assert!(words(&s).contains(&now), "{s}");
    assert!(s.contains("Esc  stop the re-check"), "{s}");
    app.loading = true;
    press(&mut app, KeyCode::Esc);
    let s = screen(&mut app, "the re-check is stopping");
    let w = words(&s);
    assert!(
        w.contains("Now the re-check is stopping: a read of the project has to end first"),
        "{s}"
    );
    assert!(!w.contains("Esc") && !w.contains("after this piece"), "{s}");
}

/// The run of the plan refused on the start screen itself: its dialog was
/// open when the read failed. The screen says that nothing was started, with
/// the way out there, which is Space. True: no run is on, and the dialog was
/// answered after the read failed.
#[test]
fn a_run_refused_on_the_start_screen_says_so_there() {
    let tmp = TmpDir::new("unread-start-refused");
    let mut app = live_app("unread-start-refused", &tmp);
    app.focus = Focus::Files;
    app.select(Selection::Project);
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.mode, Mode::Dialog(_)));
    let mut app = up(app);
    let mistake = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    arm(&mut app);
    press(&mut app, KeyCode::Char('y'));
    assert!(app.plan_run.is_none());
    let s = screen(&mut app, "refused on the start screen");
    assert!(
        words(&s).contains(
            "i says why, Space reads again. Nothing was started: the project cannot be read."
        ),
        "{s}"
    );
    mistake.mend();
    lands(&mut app);
    let s = screen(&mut app, "read again");
    assert!(!s.contains("Nothing was started"), "{s}");
}

/// A note of the start screen that quotes a reason never outlives it: the
/// person read again and it failed for the settings file; those are put right
/// and the plan is damaged, and a read the cockpit makes by itself fails for
/// that. The note goes, and the screen gives the reason that is so. The
/// set-up's note quotes none, so it stays true.
#[test]
fn a_note_that_quotes_a_reason_goes_with_it() {
    let tmp = TmpDir::new("unread-note-reason");
    let mut app = up(live_app("unread-note-reason", &tmp));
    let config = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Key);
    let still = "Read again, and it still cannot be read: parse error in harness.toml: line ";
    let w = words(&screen(&mut app, "read again, the settings"));
    assert!(w.contains(still), "{w}");
    // The same reason again, by itself: still so.
    fails(&mut app, LoadWhy::Tick);
    assert!(words(&screen(&mut app, "the same reason")).contains(still));
    config.mend();
    let plan = Mistake::in_plan(&app);
    fails(&mut app, LoadWhy::Tick);
    let w = words(&screen(&mut app, "another reason"));
    assert!(!w.contains("harness.toml") && !w.contains("still"), "{w}");
    assert!(
        w.contains("parse error in migration/plan.toml: line "),
        "{w}"
    );
    plan.mend();

    // The set-up stopped for one reason; the cockpit's own read fails for
    // another.
    let (_tmp, root, mut app) = super::unread_starts::to_the_tool("unread-note-setup");
    let scan = super::unread_starts::opened(&mut app, &root);
    let config = Mistake::in_config(&app);
    ended(&mut app, &scan, 0);
    assert!(!app.load_now());
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(app.start_chain_step(), Command::None);
    config.mend();
    let plan = app.config.ledger().plan_path();
    std::fs::create_dir_all(plan.parent().unwrap()).unwrap();
    std::fs::write(&plan, "[[unit]\n").unwrap();
    fails(&mut app, LoadWhy::Tick);
    let w = words(&screen(&mut app, "the set-up stopped, another reason"));
    assert!(
        w.contains("The set-up stopped: the project could not be read."),
        "{w}"
    );
    assert!(!w.contains("harness.toml"), "{w}");
}

/// While the chat holds a try's answer the cockpit reads by itself too, with
/// no command and no run on, so a failure passes without a key; it did not
/// when nothing was held.
#[test]
fn it_reads_by_itself_while_the_chat_holds_a_trys_answer() {
    let tmp = TmpDir::new("unread-holds");
    let mut app = live_app("unread-holds", &tmp);
    let mistake = unread(&mut app);
    app.tick();
    assert_eq!(app.load_request, None, "nothing is held");
    let gen = app.chat.gen;
    app.asks.table.insert(
        "a-0123456789ab".into(),
        crate::app::asks::HandOff {
            key: "0123abcd".into(),
            gen,
            act: "Migrate u-hash".into(),
            turn: Some(1),
            unit: "u-hash".into(),
        },
    );
    app.tick();
    assert_eq!(app.load_request, Some(LoadWhy::Tick));
    assert!(!app.load_now());
    mistake.mend();
    app.tick();
    assert!(app.load_now());
    assert_eq!(app.unread_standing(80), None);
}

/// The chat's proposal on the features and the speed views: Enter opens the
/// row's menu while the project cannot be read, whose first item is to read
/// again, so the line says "Enter, then …" and the menu has that item.
#[test]
fn a_proposals_line_says_what_enter_opens_first() {
    for (sel, workloads, noun, proposal) in [
        (
            Selection::Features,
            false,
            "features",
            "schema_version = 1\n\n[[feature]]\nid = \"help\"\nname = \"Show the \
             help\"\n\n[[scenario]]\nfeature = \"help\"\nid = \"flag\"\nargs = [\"-h\"]\n",
        ),
        (
            Selection::Speed,
            true,
            "workloads",
            "schema_version = 1\n\n[[workload]]\nid = \"big\"\nargs = [\"-c\", \
             \"{input}\"]\ninput = \"src/zopfli/deflate.c\"\n",
        ),
    ] {
        let tag = format!("unread-proposed-{noun}");
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", &tag);
        app.select(sel);
        propose(&app, workloads, proposal);
        let rest = format!("Write your {noun} file — opens it in your editor to change and save");
        let s = text(&render(&mut app, 160, 40));
        assert!(s.contains(&format!("Enter: {rest}")), "{s}");
        let _mistake = unread(&mut app);
        let s = text(&render(&mut app, 160, 40));
        show("the proposal, unread", &s);
        assert!(s.contains(&format!("Enter, then {rest}")), "{s}");
        assert!(!s.contains("Enter: "), "{s}");
        press(&mut app, KeyCode::Enter);
        let Mode::Menu(m) = &app.mode else {
            panic!("no menu: {:?}", app.mode)
        };
        assert_eq!(m.items[m.focus].label, "Re-read the project");
        let write = format!("Write your {noun} file");
        assert!(
            m.items.iter().any(|i| i.label.starts_with(&write)),
            "{:?}",
            m.items
        );
    }
}
