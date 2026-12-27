//! While the project cannot be read, nothing that goes by it starts: not the
//! run of the plan, not the run of re-checks, not the next step of the
//! set-up; each says so with the way out, no record is written and the last
//! report is kept. A single act of the person's own stays (Scan first of
//! all, since it can repair a damaged facts file). Each after a real failed
//! read. Set `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::project::{cockpit, project};
use super::recheck_here::made_elsewhere;
use super::setup_chain::{accept_ended, accepted, ended, ID};
use super::start_screen::{live_app, screen, show, up};
use super::unread::{fails, lands, record, row_two, unread, words, Mistake, PANES};
use super::*;
use crate::app::asks::tests::{press, said};
use crate::app::plan_report::Outcome;
use crate::app::setup::Setup;
use crate::app::LoadWhy;
use crate::menu::Action;
use crate::testutil::TmpDir;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;

const REFUSED: &str = "Nothing was started: the project cannot be read. i says why, g reads again.";

/// The dialog open now, answered with `k`.
fn answer(app: &mut App, k: char) -> Command {
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    arm(app);
    press(app, KeyCode::Char(k))
}

/// The open menu's item that does `action`, chosen.
fn choose(app: &mut App, action: &Action) -> Command {
    let Mode::Menu(m) = &mut app.mode else {
        panic!("{:?}", app.mode)
    };
    m.focus = m.items.iter().position(|i| i.action == *action).unwrap();
    press(app, KeyCode::Enter)
}

fn offers(app: &App, action: &Action) -> bool {
    app.menu_items().iter().any(|i| i.action == *action)
}

/// The run of the plan: offered before; then on no menu and not on Space;
/// refused from a menu and from its dialog (both its answers) opened before
/// the read failed. No run, no record written, the last report kept, no
/// message to the chat's model. After a good read it is offered again.
#[test]
fn the_run_of_the_plan_does_not_start() {
    let tmp = TmpDir::new("unread-run");
    let mut app = live_app("unread-run", &tmp);
    app.focus = Focus::Files;
    app.select(Selection::Project);
    assert!(offers(&app, &Action::RunPlan));
    // The last run's record, on disk and in hand.
    let file = app
        .config
        .ledger()
        .build_dir()
        .join(harness_core::ledger::PLAN_RUN_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "the last run's record").unwrap();
    let kept = record(&[("u-cache", Outcome::Accepted, None)]);
    app.plan_report = Some(kept.clone());
    let nothing = |app: &App, what: &str| {
        assert!(app.plan_run.is_none(), "{what}");
        assert_eq!(app.mode, Mode::Normal, "{what}");
        assert_eq!(app.plan_report.as_ref(), Some(&kept), "{what}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "the last run's record",
            "{what}"
        );
        assert!(
            !app.runlog
                .events
                .iter()
                .any(|e| e.words.contains("the plan run started")),
            "{what}"
        );
    };
    for (what, k) in [("y", 'y'), ("l", 'l')] {
        press(&mut app, KeyCode::Char(' '));
        let mistake = Mistake::in_config(&app);
        fails(&mut app, LoadWhy::Tick);
        assert_eq!(answer(&mut app, k), Command::None);
        // True: the dialog's run was asked for after the read failed.
        let row = row_two(&mut app, 80);
        show("the run refused", &row);
        assert_eq!(row, REFUSED, "{what}");
        nothing(&app, what);
        app.notice = None;
        assert_eq!(row_two(&mut app, 80), PANES);
        mistake.mend();
        lands(&mut app);
    }
    // From a menu.
    press(&mut app, KeyCode::Enter);
    let mistake = Mistake::in_plan(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(choose(&mut app, &Action::RunPlan), Command::None);
    assert_eq!(said(&app), REFUSED);
    nothing(&app, "the menu");
    assert!(!offers(&app, &Action::RunPlan));
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::Reload);
    nothing(&app, "Space");
    // The person's own single acts are offered as before.
    assert!(offers(&app, &Action::Act(Act::Scan)));
    // The refusal goes with the read that lands.
    mistake.mend();
    lands(&mut app);
    assert_eq!(app.notice, None);
    assert!(offers(&app, &Action::RunPlan));
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(&app.mode, Mode::Dialog(c) if c.title == "Run the plan?"));
}

/// With the keyboard in the chat, the refusal's way out leaves it first.
#[test]
fn the_refusal_names_the_way_out_of_the_chat() {
    let tmp = TmpDir::new("unread-run-chat");
    let mut app = live_app("unread-run-chat", &tmp);
    app.focus = Focus::Files;
    app.select(Selection::Project);
    press(&mut app, KeyCode::Char(' '));
    let _m = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    app.focus = Focus::Chat;
    answer(&mut app, 'y');
    assert!(app.plan_run.is_none());
    assert_eq!(
        row_two(&mut app, 80),
        "Nothing was started: the project cannot be read. Tab to the list, then i or g."
    );
}

/// The run of re-checks: the same.
#[test]
fn the_run_of_re_checks_does_not_start() {
    let (mut app, ids) = made_elsewhere("unread-recheck", 3);
    app.select(Selection::Project);
    assert!(offers(&app, &Action::RecheckHere));
    key(&mut app, ' ');
    let _m = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(app.made_elsewhere_pieces(), ids, "as last read");
    assert_eq!(answer(&mut app, 'y'), Command::None);
    assert!(app.recheck_run.is_none());
    let s = text(&render(&mut app, 80, 24));
    show("the re-checks refused", &s);
    assert!(s.contains(REFUSED), "{s}");
    assert_eq!(app.recheck_run_step(Instant::now()), Command::None);
    assert!(!offers(&app, &Action::RecheckHere));
    assert_eq!(key(&mut app, ' '), Command::Reload);
    assert_eq!(app.mode, Mode::Normal);
    // The run's own first line in the log ("re-checking 3 pieces on this
    // computer, …") is not there.
    let log: Vec<&str> = app.runlog.events.iter().map(|e| e.words.as_str()).collect();
    assert!(
        !log.iter().any(|w| w.starts_with("re-checking ")),
        "{log:?}"
    );
    // From a menu opened before.
    let (mut app, _) = made_elsewhere("unread-recheck-menu", 3);
    app.select(Selection::Project);
    press(&mut app, KeyCode::Enter);
    let _m = Mistake::in_config(&app);
    fails(&mut app, LoadWhy::Tick);
    assert_eq!(choose(&mut app, &Action::RecheckHere), Command::None);
    assert_eq!(said(&app), REFUSED);
    assert_eq!(app.mode, Mode::Normal, "no dialog");
}

/// The set-up after an Accept confirmed in the cockpit, on the tool's
/// screen: its scan ran, the read after it failed. It ends there: the plan
/// is not started, now or after a good read; it says so with the way out.
#[test]
fn the_set_up_ends_on_the_tools_screen() {
    let (_tmp, root) = project("unread-setup");
    accepted(&root);
    let mut app = cockpit(&root);
    accept_ended(&mut app, &root, 0, false);
    app.load_now();
    let scan = opened(&mut app, &root);
    assert_eq!(app.setup, Some(Setup::Plan));
    let mistake = Mistake::in_config(&app);
    ended(&mut app, &scan, 0);
    assert!(!app.load_now());
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(app.setup, None);
    let row = row_two(&mut app, 80);
    show("the set-up's end", &row);
    assert_eq!(
        row,
        "The set-up stopped: the project cannot be read. i says why, g reads again."
    );
    mistake.mend();
    lands(&mut app);
    assert_eq!(app.setup_step(), Command::None);
}

/// The Accept's tool opened and its scan started, as the event loop does.
pub(super) fn opened(app: &mut App, root: &Path) -> crate::app::Pending {
    assert_eq!(app.setup_step(), Command::OpenTool(ID.into()));
    let read = crate::load::read_tool(root, Some(ID)).unwrap();
    app.open_tool(ID.into(), read);
    let Command::Spawn(scan) = app.setup_step() else {
        panic!("no scan: {:?}", app.notice)
    };
    assert_eq!(scan.act, Act::Scan);
    scan
}

/// The start screen's chain, begun with Space, up to the tool it opens.
pub(super) fn to_the_tool(tag: &str) -> (TmpDir, PathBuf, App) {
    let (tmp, root) = project(tag);
    accepted(&root);
    let mut app = up(cockpit(&root));
    app.start_chain_begin(false, None);
    assert_eq!(app.start_chain_step(), Command::None);
    assert_eq!(app.setup, Some(Setup::Open(ID.into())), "{:?}", app.notice);
    (tmp, root, app)
}

/// The same on the start screen, begun there: the chain ends, nothing more
/// starts, and the screen says why; Space reads again.
#[test]
fn the_set_up_ends_on_the_start_screen() {
    let (_tmp, root, mut app) = to_the_tool("unread-chain");
    let scan = opened(&mut app, &root);
    let mistake = Mistake::in_config(&app);
    ended(&mut app, &scan, 0);
    assert!(!app.load_now());
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(app.start_chain_step(), Command::None);
    assert_eq!(
        (app.setup.clone(), app.start.chain.is_some()),
        (None, false)
    );
    let s = screen(&mut app, "the chain's end");
    let w = words(&s);
    assert!(
        w.contains(
            "Cannot read the project: shown as last read. i says why, Space reads again. The \
             set-up stopped: the project could not be read."
        ),
        "{s}"
    );
    assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::Reload);
    mistake.mend();
    lands(&mut app);
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(app.start_chain_step(), Command::None);
    assert!(app.start.up);
    let s = screen(&mut app, "read again");
    assert!(
        !s.contains("annot be read") && !s.contains("stopped"),
        "{s}"
    );
}

/// The set-up's last step, the plan, ended well and the read after it
/// failed: no step was left, so nothing says that the set-up stopped; the
/// standing line and the reason's line say all there is.
#[test]
fn a_set_up_that_had_no_step_left_did_not_stop() {
    let app = crate::app::tests::app("unread-chain-done");
    std::fs::remove_file(app.config.ledger().plan_path()).unwrap();
    let mut app = up(app);
    lands(&mut app);
    app.start_chain_begin(false, None);
    app.setup = Some(Setup::Scan);
    // Scanned already: the plan is the one step.
    let Command::Spawn(plan) = app.setup_step() else {
        panic!("no plan: {:?}", app.notice)
    };
    assert_eq!(plan.act, Act::Plan);
    let mistake = Mistake::in_config(&app);
    ended(&mut app, &plan, 0);
    assert!(!app.load_now());
    assert_eq!(app.setup_step(), Command::None);
    assert!(app.start.chain.is_some());
    assert_eq!(app.start_chain_step(), Command::None);
    assert!(app.start.chain.is_none());
    let s = screen(&mut app, "the plan ended well, unread");
    assert!(!s.contains("stopped"), "{s}");
    assert!(!said(&app).contains("stopped"), "{}", said(&app));
    let w = words(&s);
    assert!(
        w.contains("Space reads again. parse error in harness.toml: line "),
        "{s}"
    );
    mistake.mend();
    lands(&mut app);
    assert_eq!(app.start_chain_step(), Command::None);
}

/// Esc stopped the set-up, and the read after its step failed: the screen
/// says that Esc stopped it, since it did, and names Space only for reading
/// again. Esc while the scan ran; and Esc between the scan's end and its
/// read, when the note said that Space goes on from here until the read
/// failed. Nothing more starts, now or after a good read.
#[test]
fn what_esc_stopped_the_screen_says_esc_stopped() {
    for running in [true, false] {
        let (_tmp, root, mut app) = to_the_tool(&format!("unread-esc-{running}"));
        let scan = opened(&mut app, &root);
        app.on_spawned(&scan);
        if running {
            press(&mut app, KeyCode::Esc);
            assert!(app.start.chain.as_ref().is_some_and(|c| c.stop));
        }
        let mistake = Mistake::in_config(&app);
        app.on_child_exit(ExitStatus::from_raw(0));
        if !running {
            press(&mut app, KeyCode::Esc);
            let note = app.start.note.clone().unwrap();
            assert!(note.ends_with("Space goes on from here"), "{note}");
        }
        assert!(!app.load_now());
        assert_eq!(app.setup_step(), Command::None);
        assert_eq!(app.start_chain_step(), Command::None);
        assert_eq!(
            (app.setup.clone(), app.start.chain.is_some()),
            (None, false)
        );
        assert!(!said(&app).contains("The set-up stopped"), "{}", said(&app));
        let s = screen(&mut app, "Esc, then a read that failed");
        let w = words(&s);
        assert!(
            w.contains(
                "i says why, Space reads again. Esc stopped the set-up after the step in hand"
            ),
            "{s}"
        );
        assert_eq!(w.matches("Space").count(), 1, "{s}");
        assert_eq!(press(&mut app, KeyCode::Char(' ')), Command::Reload);
        mistake.mend();
        lands(&mut app);
        assert_eq!(app.setup_step(), Command::None);
        assert_eq!(app.start_chain_step(), Command::None);
        assert!(!screen(&mut app, "read again").contains("Esc stopped"));
    }
}

/// Any other note of the start screen that names Space goes with the first
/// read that fails, and the reason's line takes its place: here "press Space
/// again", said when the pieces changed under the run's dialog. One that
/// does not name it stays.
#[test]
fn a_note_that_names_space_goes_when_the_read_fails() {
    let tmp = TmpDir::new("unread-note");
    let mut app = up(live_app("unread-note", &tmp));
    for (note, stays) in [
        (
            "Run the plan: the pieces changed since the dialog opened — press Space again",
            false,
        ),
        ("the chat has a draft — send or clear it first", true),
    ] {
        app.start.note = Some(note.into());
        let mistake = Mistake::in_config(&app);
        fails(&mut app, LoadWhy::Tick);
        let w = words(&screen(&mut app, "a note, then unread"));
        assert_eq!(w.contains(note), stays, "{w}");
        assert_eq!(w.contains("parse error in harness.toml: line "), !stays);
        assert!(!w.contains("press Space"), "{w}");
        mistake.mend();
        lands(&mut app);
    }
}

/// The begin chain on a tool not scanned yet: the check-up of this computer
/// ended well, the read after it failed, and the scan was still to come. The
/// chain itself ends there and says that the set-up stopped, as it did.
#[test]
fn the_chain_ends_before_its_scan_and_says_so() {
    let (_tmp, root, mut app) = to_the_tool("unread-chain-scan");
    let read = crate::load::read_tool(&root, Some(ID)).unwrap();
    app.setup = None;
    app.open_tool(ID.into(), read);
    assert!(app.snapshot.units.is_empty() && !app.in_project_view());
    app.start_chain_begin(true, None);
    let Command::Spawn(check) = app.start_chain_step() else {
        panic!("no check-up: {:?}", app.start.note)
    };
    assert_eq!(check.act, Act::CheckUp);
    let _m = Mistake::in_config(&app);
    ended(&mut app, &check, 0);
    app.request_load(LoadWhy::Reaped);
    assert!(!app.load_now());
    assert_eq!(app.setup, None);
    assert_eq!(app.setup_step(), Command::None);
    assert!(app.start.chain.is_some());
    assert_eq!(app.start_chain_step(), Command::None);
    assert!(app.start.chain.is_none());
    let w = words(&screen(&mut app, "the chain, before its scan"));
    assert!(
        w.contains("The set-up stopped: the project could not be read."),
        "{w}"
    );
}

/// The set-up ends while the person types into a box: no key is named, since
/// leaving the box would lose the words, and the sentence ends at its stop.
#[test]
fn the_set_ups_end_while_typing_names_no_way_out() {
    let (_tmp, root, mut app) = to_the_tool("unread-typing");
    let scan = opened(&mut app, &root);
    app.start_close();
    app.start.chain = None;
    app.mode = Mode::Note {
        input: "try".into(),
        unit: "u-hash".into(),
        attempt: "a-0123456789ab".into(),
    };
    let _m = Mistake::in_config(&app);
    ended(&mut app, &scan, 0);
    assert!(!app.load_now());
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(
        said(&app),
        "The set-up stopped: the project cannot be read."
    );
}

/// A step of the set-up failed and so did the read after it: what stopped
/// the set-up is the step, and that is what is said, on the start screen and
/// on the tool's (its last command's line); the project's line beside it.
/// Nothing more starts.
#[test]
fn a_failed_step_is_what_stopped_the_set_up() {
    for start in [true, false] {
        let (_tmp, root, mut app) = to_the_tool(&format!("unread-step-fails-{start}"));
        let scan = opened(&mut app, &root);
        if !start {
            app.start_close();
            app.start.chain = None;
        }
        let _m = Mistake::in_config(&app);
        ended(&mut app, &scan, 1);
        assert!(!app.load_now());
        assert_eq!(app.setup_step(), Command::None);
        assert_eq!(app.start_chain_step(), Command::None);
        assert_eq!(app.setup, None);
        assert!(!said(&app).contains("The set-up stopped"), "{}", said(&app));
        let s = if start {
            screen(&mut app, "the scan failed, unread")
        } else {
            app.notice = None;
            text(&render(&mut app, 100, 24))
        };
        show("a failed step", &s);
        let w = words(&s);
        // The scan's own ending, as the cockpit says any refused scan's.
        assert!(w.contains("Scan the project — Refused: exit 1"), "{s}");
        assert!(w.contains("Cannot read the project"), "{s}");
        assert_eq!(w.contains("It stopped at: "), start, "{s}");
        assert!(!w.contains("The set-up stopped"), "{s}");
    }
}

/// The chain's tool cannot be opened: its settings file was saved with a
/// mistake before its first read. The chain ends, nothing is scanned, the
/// start screen says which file; put right, Space goes on from here.
#[test]
fn a_tool_that_cannot_be_opened_ends_the_set_up() {
    let (_tmp, root, mut app) = to_the_tool("unread-open");
    let config = harness_core::config::tool_dir(&root, ID).join("harness.toml");
    let good = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("{good}\n[oracle\n")).unwrap();
    assert_eq!(app.setup_step(), Command::OpenTool(ID.into()));
    let why = crate::load::read_tool(&root, Some(ID)).err().unwrap();
    app.tool_not_opened(ID, &why);
    assert!(app.in_project_view());
    assert_eq!(
        (app.setup.clone(), app.start.chain.is_some()),
        (None, false)
    );
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(app.start_chain_step(), Command::None);
    let s = screen(&mut app, "not opened");
    let w = words(&s);
    assert!(
        w.contains(
            "The set-up stopped: t-unlzg cannot be opened: parse error in \
             migration/tools/t-unlzg/harness.toml: line"
        ),
        "{s}"
    );
    assert!(
        w.contains("Put that right, then Space goes on from here."),
        "{s}"
    );
    std::fs::write(&config, good).unwrap();
    press(&mut app, KeyCode::Char(' '));
    assert!(app.start.chain.is_some(), "{:?}", app.start.note);
    app.start_chain_step();
    assert_eq!(app.setup, Some(Setup::Open(ID.into())));
}

/// A run already going when the read fails is not ended by it: the plan
/// run and the run of re-checks both stand still, their steps start nothing,
/// the plan run's record and the diary are as they were, and row two says
/// that the run waits (`unread_waits.rs`; every step of the plan run is in
/// `app/plan_run/tests/waits.rs`).
#[test]
fn a_run_already_going_is_not_ended_by_the_read_that_failed() {
    let tmp = TmpDir::new("unread-in-flight");
    let mut app = live_app("unread-in-flight", &tmp);
    app.focus = Focus::Files;
    app.select(Selection::Project);
    press(&mut app, KeyCode::Char(' '));
    answer(&mut app, 'y');
    assert!(app.plan_run.is_some(), "{}", said(&app));
    let _m = unread(&mut app);
    let file = app
        .config
        .ledger()
        .build_dir()
        .join(harness_core::ledger::PLAN_RUN_FILE);
    let before = (
        std::fs::read_to_string(&file).unwrap(),
        app.runlog.events.len(),
    );
    let later = Instant::now() + Duration::from_secs(2);
    assert_eq!(app.plan_run_step(later), Command::None);
    assert!(app.plan_run.is_some());
    let after = (
        std::fs::read_to_string(&file).unwrap(),
        app.runlog.events.len(),
    );
    assert_eq!(after, before);
    assert_eq!(
        row_two(&mut app, 80),
        "Cannot read the project. i says why, g reads again. The plan run waits."
    );
    // The run of re-checks: its first piece is not started.
    let (mut app, ids) = made_elsewhere("unread-in-flight-recheck", 3);
    let pieces = ids.iter().map(|i| (i.clone(), "d".into())).collect();
    app.recheck_run = Some(crate::app::recheck_run::RecheckRun::new(
        pieces,
        Instant::now(),
    ));
    let mistake = unread(&mut app);
    let before = app.runlog.events.len();
    assert_eq!(app.recheck_run_step(later), Command::None);
    assert!(app.recheck_run.as_ref().is_some_and(|r| r.done.is_empty()));
    assert_eq!(app.runlog.events.len(), before);
    assert_eq!(
        row_two(&mut app, 80),
        "Cannot read the project. i says why, g reads again. The re-check waits."
    );
    mistake.mend();
    lands(&mut app);
    assert!(row_two(&mut app, 80).starts_with("Re-checking: piece 1 of 3"));
}
