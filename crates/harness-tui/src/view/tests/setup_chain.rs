//! The newcomer's flow from a map to a plan (the cold walks of
//! 2026-12-14): an Accept confirmed in the cockpit opens its tool and runs
//! the scan and the plan by itself; the counts agree; the plan's summary,
//! the tool's Next, the tree's notices and the project view's opening say
//! plain things. Every changed line drawn at 80 columns; set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::project::{cockpit, project};
use super::*;
use crate::app::setup::{Setup, ACCEPT_THEN};
use crate::app::tests::{strs, HARNESS};
use crate::app::{Act, Pending, SpaceStep};
use crate::menu::Action;
use crate::project::tests::{map_text, write_map};
use std::ffi::OsString;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;

pub(super) const ID: &str = "t-unlzg";

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// t-unlzg accepted, its whole-program check off (no `[oracle]` table).
pub(super) fn accepted(root: &Path) {
    write_map(root, &map_text("stated", false));
    for f in ["tools/unlzg.c", "src/mini.c"] {
        std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
        std::fs::write(root.join(f), "int x;\n").unwrap();
    }
    let dir = harness_core::config::tool_dir(root, ID);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("harness.toml"),
        "schema_version = 2\n[target]\nname = \"unlzg\"\nfiles = [\n\
         { path = \"tools/unlzg.c\", include_dirs = [] },\n\
         { path = \"src/mini.c\", include_dirs = [] },\n]\n\
         configuration = { name = \"make\", from = \"stated\", flags = [] }\n",
    )
    .unwrap(); // Made here: the tool's screen reads it.
    harness_core::adopt::testing::adopt(root);
}

/// The accept the person confirmed ran and ended with `code`.
pub(super) fn accept_ended(app: &mut App, root: &Path, code: i32, chat: bool) {
    let mut p = Pending {
        act: Act::ProjectAccept,
        argv: [HARNESS, "project", "accept", ID, "--target"]
            .iter()
            .map(OsString::from)
            .chain([root.as_os_str().to_owned()])
            .collect(),
        label: format!("Accept {ID}"),
        unit: Some(ID.into()),
        attempt: None,
        cleanup: None,
        expect_attempt: None,
        note: None,
        shown_digest: None,
        chat: None,
        stdin: None,
        accept: None,
    };
    if chat {
        p.chat = Some(Box::new(a_chat_tag()));
    }
    app.on_spawned(&p);
    app.on_child_exit(ExitStatus::from_raw(code << 8));
}

/// An Accept that the chat asked for.
pub(super) fn a_chat_tag() -> crate::app::asks::ChatTag {
    crate::app::asks::ChatTag {
        gen: 1,
        request_id: "r1".into(),
        tool: "harness_project_accept".into(),
        model: "m".into(),
        grant: false,
        answer: None,
        key: None,
        permitted: false,
        attempt: None,
        epoch: 0,
    }
}

/// A command the chain spawned ended with `code`.
pub(super) fn ended(app: &mut App, p: &Pending, code: i32) {
    app.on_spawned(p);
    app.on_child_exit(ExitStatus::from_raw(code << 8));
}

/// The chain after an Accept: the tool opened first, then its scan — no
/// dialog, the argv the menu's Scan runs — and a scan that fails stops it
/// there, nothing more spawned. Meanwhile the chain waits for the ledger's
/// read and for any dialog or menu the person opened.
#[test]
fn an_accept_opens_the_tool_and_scans_it_then_stops_on_a_failure() {
    let (_tmp, root) = project("chain-scan");
    accepted(&root);
    let mut app = cockpit(&root);
    accept_ended(&mut app, &root, 0, false);
    assert_eq!(app.setup, Some(Setup::Open(ID.into())));
    app.load_now();
    // A menu the person opened holds it.
    code(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Menu(_)), "{:?}", app.mode);
    assert_eq!(app.setup_step(), Command::None);
    app.mode = Mode::Normal;
    assert_eq!(app.setup_step(), Command::OpenTool(ID.into()));
    let read = crate::load::read_tool(&root, Some(ID)).unwrap();
    app.open_tool(ID.into(), read);
    assert_eq!(app.setup, Some(Setup::Scan));
    let Command::Spawn(scan) = app.setup_step() else {
        panic!("no scan: {:?}", app.notice)
    };
    assert_eq!(scan.act, Act::Scan);
    assert_eq!(
        strs(&scan.argv),
        [
            HARNESS.to_string(),
            "--json".into(),
            "scan".into(),
            format!("--target={}", root.display()),
            format!("--tool={ID}"),
        ]
    );
    assert_eq!(app.setup, Some(Setup::Plan));
    // The run log says who allowed it.
    app.on_spawned(&scan);
    let log = app.runlog.events.back().map(|e| e.words.clone()).unwrap();
    assert!(
        log.ends_with("(allowed by the Accept you confirmed)"),
        "{log}"
    );
    app.on_child_exit(ExitStatus::from_raw(1 << 8));
    assert_eq!(app.setup, None);
    app.load_now();
    assert_eq!(app.setup_step(), Command::None);
    let last = app.last.clone().unwrap_or_default();
    assert!(
        last.starts_with("Scan the project — ") && last.contains("exit 1"),
        "{last}"
    );
}

/// What the Accept said stays on screen after the chain: `c` shows the
/// Accept's, the scan's and the plan's words in that order, each under its
/// own heading, opened at the Accept's; the session log keeps the
/// Accept's lines past the tool's opening. A chain stopped at a failure
/// opens the details on the failed step.
#[test]
fn the_accepts_words_stay_in_the_details_after_the_chain() {
    for scan_ok in [true, false] {
        let (_tmp, root) = project(&format!("chain-details-{scan_ok}"));
        accepted(&root);
        let mut app = cockpit(&root);
        let accept = Pending {
            act: Act::ProjectAccept,
            argv: [HARNESS, "project", "accept", ID]
                .iter()
                .map(OsString::from)
                .collect(),
            label: format!("Accept {ID}"),
            unit: Some(ID.into()),
            attempt: None,
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
            stdin: None,
            accept: None,
        };
        app.on_spawned(&accept);
        let trial_words = "project accept t-unlzg: run on the three sample files with no flags, \
                           the program printed nothing";
        app.on_child_msg(crate::spawn::ChildMsg::event(crate::events::parse_line(
            &format!(r#"{{"k":"message","text":"{trial_words}"}}"#),
        )));
        app.on_child_exit(ExitStatus::from_raw(0));
        app.load_now();
        let Command::OpenTool(id) = app.setup_step() else {
            panic!("no open")
        };
        let read = crate::load::read_tool(&root, Some(&id)).unwrap();
        app.open_tool(id, read);
        let Command::Spawn(scan) = app.setup_step() else {
            panic!("no scan: {:?}", app.notice)
        };
        app.on_spawned(&scan);
        app.on_child_msg(crate::spawn::ChildMsg::Stderr(
            "scan: the scan's own line".into(),
        ));
        app.on_child_exit(ExitStatus::from_raw(if scan_ok { 0 } else { 1 << 8 }));
        if scan_ok {
            // Ended as a real scan: the plan follows.
            app.setup = Some(Setup::Planning);
            let plan = Pending {
                act: Act::Plan,
                label: "Make the plan".into(),
                ..scan.clone()
            };
            app.on_spawned(&plan);
            app.on_child_msg(crate::spawn::ChildMsg::Stderr(
                "plan: the plan's own line".into(),
            ));
            app.on_child_exit(ExitStatus::from_raw(0));
        }
        assert_eq!(app.setup, None);
        // The session log keeps the Accept, past the tool's opening.
        let log: Vec<String> = app.runlog.events.iter().map(|e| e.words.clone()).collect();
        assert!(
            log.iter()
                .any(|w| w.starts_with(&format!("Accept {ID} — started"))),
            "{log:?}"
        );
        code(&mut app, KeyCode::Char('c'));
        // Short, so the box scrolls: where it opens shows.
        let screen = text(&render(&mut app, 80, if scan_ok { 40 } else { 24 }));
        show(
            &format!("the details after the chain (scan ok: {scan_ok}), at 80 columns"),
            &screen,
        );
        // A row of the details' box that reads `w` whole.
        let at = |w: &str| {
            screen
                .lines()
                .position(|l| l.trim_matches(|c: char| c == '│' || c == ' ') == w)
                .unwrap_or_else(|| panic!("{w}:\n{screen}"))
        };
        if scan_ok {
            assert!(screen.contains("Details: Accept t-unlzg · Scan the project · Make the plan"));
            let (a, t, s, p) = (
                at("Accept t-unlzg"),
                at("program printed nothing"),
                at("Scan the project"),
                at("Make the plan"),
            );
            assert!(a < t && t < s && s < p, "{screen}");
        } else {
            // Opened on the failed step: its heading and all its words in
            // sight (the box scrolled past the Accept's first lines).
            let top = screen
                .lines()
                .position(|l| l.contains("Details: Accept t-unlzg · Scan the project"))
                .unwrap_or_else(|| panic!("{screen}"));
            assert!(at("Scan the project") > top, "{screen}");
            assert!(!screen.contains("│Accept t-unlzg "), "{screen}");
            assert!(screen.contains("exit 1"), "{screen}");
        }
    }
}

/// A chat's accept is the chat's: nothing follows by itself. A failed
/// accept starts nothing either.
#[test]
fn only_an_accept_that_ended_well_from_the_cockpit_starts_it() {
    let (_tmp, root) = project("chain-chat");
    accepted(&root);
    let mut app = cockpit(&root);
    accept_ended(&mut app, &root, 0, true);
    assert_eq!(app.setup, None);
    accept_ended(&mut app, &root, 1, false);
    assert_eq!(app.setup, None);
}

/// The scan done (or not needed), the plan follows; the plan's exit ends
/// the chain. Each step runs only while it is the tool's Next.
#[test]
fn the_plan_follows_the_scan_and_ends_the_chain() {
    let mut app = crate::app::tests::app("chain-plan");
    std::fs::remove_file(app.config.target.join("migration/plan.toml")).unwrap();
    app.request_load(crate::app::LoadWhy::Key);
    app.load_now();
    assert_eq!(
        app.next_step().and_then(|a| a.action),
        Some(Action::Act(Act::Plan))
    );
    app.setup = Some(Setup::Scan);
    // Scanned already: the scan is skipped, never run, and the plan
    // follows at once.
    let Command::Spawn(plan) = app.setup_step() else {
        panic!("no plan: {:?}", app.notice)
    };
    assert_eq!(plan.act, Act::Plan);
    assert_eq!(
        strs(&plan.argv),
        [
            HARNESS.to_string(),
            "--json".into(),
            "plan".into(),
            format!("--target={}", app.config.target.display()),
        ]
    );
    assert_eq!(app.setup, Some(Setup::Planning));
    ended(&mut app, &plan, 0);
    assert_eq!(app.setup, None);
    assert_eq!(app.setup_step(), Command::None);
}

/// The accept's dialog says, in one plain line, what follows by itself;
/// drawn at 80 columns, its buttons whole on their row.
#[test]
fn the_accept_dialog_says_the_plan_follows() {
    let (_tmp, root) = project("chain-dialog");
    write_map(&root, &map_text("stated", false));
    let mut app = cockpit(&root);
    app.select(Selection::Program("t-lzg".into()));
    app.space();
    let Mode::Dialog(c) = &app.mode else {
        panic!("no dialog: {:?}", app.mode)
    };
    assert_eq!(c.title, "Accept t-lzg?");
    let screen = text(&render(&mut app, 80, 30));
    show("the accept's dialog at 80 columns", &screen);
    let flat: String = screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ");
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains(ACCEPT_THEN), "{screen}");
    assert!(screen.contains("[ Cancel  Esc ] [ Accept  y ]"), "{screen}");
}

/// After the chain, a program whose whole-program check stayed off: the
/// tool's Next says how it is run (Space opens its dialog from the tool's
/// row), until that dialog is opened once; the program's card on the
/// project view says the check is off for as long as it is.
#[test]
fn the_run_is_offered_after_the_chain_and_the_card_says_the_check_is_off() {
    let (_tmp, root) = project("chain-run");
    accepted(&root);
    let mut app = cockpit(&root);
    app.select(Selection::Program(ID.into()));
    let screen = text(&render(&mut app, 80, 24));
    show(
        "an accepted program with its check off, at 80 columns",
        &screen,
    );
    assert!(
        screen.contains("│Its whole-program check is off: \"Say how t-unlzg is   │"),
        "{screen}"
    );
    assert!(
        screen.contains("│run\" in its Enter menu turns it on."),
        "{screen}"
    );
    accept_ended(&mut app, &root, 0, false);
    assert_eq!(app.ask_run.as_deref(), Some(ID));
    app.load_now();
    let read = crate::load::read_tool(&root, Some(ID)).unwrap();
    app.open_tool(ID.into(), read);
    app.setup = None;
    let a = app.run_ask_advice().expect("the run offered");
    assert_eq!(
        a.text,
        "Say how t-unlzg is run — its whole-program check is off until you do"
    );
    assert_eq!(a.action, Some(Action::RunWith(ID.into())));
    app.select(Selection::Project);
    let SpaceStep::Item(it) = app.space_step(&a) else {
        panic!("Space would not open it")
    };
    assert_eq!(it.action, Action::RunWith(ID.into()));
    app.choose(&it);
    assert!(matches!(app.mode, Mode::Typed(_)), "{:?}", app.mode);
    // While it is open the line behind it still names it; left, it moves on.
    assert!(app.run_ask_advice().is_some());
    code(&mut app, KeyCode::Esc);
    assert_eq!(app.ask_run, None);
    assert!(app.run_ask_advice().is_none());
}

/// The plan's summary under the panes: one plain sentence, no command and
/// no file of ours, git or not.
#[test]
fn the_plans_summary_is_one_plain_sentence() {
    use crate::app::plan_notice_words as words;
    assert_eq!(
        words(2, 2),
        "The plan has 2 pieces now — c shows what changed"
    );
    assert_eq!(
        words(1, 1),
        "The plan has 1 piece now — c shows what changed"
    );
    assert_eq!(
        words(1, 4),
        "The plan changed 1 of its 4 pieces — c shows what changed"
    );
    assert_eq!(words(0, 4), "The plan did not change");
}

/// The project view opens where the work is: on the accepted tool, the
/// most advanced of several, its group opened if it sits in one; the step
/// line and the Next line agree on every row.
#[test]
fn the_project_view_opens_on_the_accepted_tool_and_its_lines_agree() {
    let (_tmp, root) = project("open-on-tool");
    accepted(&root);
    let mut app = cockpit(&root);
    assert_eq!(app.selection, Selection::Program(ID.into()));
    let screen = text(&render(&mut app, 80, 24));
    show(
        "the project view opened on its tool, at 80 columns",
        &screen,
    );
    for sel in super::space::project_rows(&app) {
        app.select(sel.clone());
        let next = app.pane_next(&sel).unwrap();
        let stage = next.action.as_ref().and_then(|a| app.action_stage(a));
        let current = app.journey().current().map(|(i, _)| i);
        match stage {
            Some(s) if s <= 3 => assert_eq!(current, Some(s), "{sel:?}: {}", next.text),
            // Opening a tool: the three stages are done.
            _ if next.action == Some(Action::OpenTool(ID.into())) => {
                assert_eq!(current, None, "{sel:?}: {}", next.text)
            }
            _ => {}
        }
    }
}

/// A hidden folder the walk skipped (`.github`) is no notice in the tool's
/// tree; the walk's own record keeps it.
#[test]
fn hidden_folders_are_not_news_in_the_tree() {
    let (_tmp, root) = project("hidden-folders");
    accepted(&root);
    std::fs::create_dir_all(root.join(".github")).unwrap();
    std::fs::write(root.join(".github/x.c"), "int x;\n").unwrap();
    let mut app = cockpit(&root);
    let read = crate::load::read_tool(&root, Some(ID)).unwrap();
    app.open_tool(ID.into(), read);
    assert!(
        app.walk
            .skipped_folders
            .iter()
            .any(|(p, _)| p.ends_with(".github")),
        "{:?}",
        app.walk.skipped_folders
    );
    let notes: Vec<&String> = app
        .rows
        .iter()
        .filter_map(|r| match &r.kind {
            crate::tree::RowKind::Note(n) => Some(n),
            _ => None,
        })
        .collect();
    assert!(
        !notes.iter().any(|n| n.starts_with("skipped folder")),
        "{notes:?}"
    );
}

/// While a command runs on the project view, its Next line says so (the
/// map the build dialog started read "Edit the build configuration" for a
/// second); its step shows once it ends.
#[test]
fn while_the_map_runs_the_next_line_says_so() {
    let (_tmp, root) = project("running-next");
    write_map(&root, &map_text("stated", false));
    let mut app = cockpit(&root);
    let p = Pending {
        act: Act::ProjectMap,
        argv: vec![OsString::from(HARNESS), "project".into(), "map".into()],
        label: "Map the project".into(),
        unit: None,
        attempt: None,
        cleanup: None,
        expect_attempt: None,
        note: None,
        shown_digest: None,
        chat: None,
        stdin: None,
        accept: None,
    };
    app.on_spawned(&p);
    let screen = text(&render(&mut app, 80, 24));
    show(
        "the project view while the map runs, at 80 columns",
        &screen,
    );
    assert!(
        screen.contains("│Next: Wait — Map the project is running"),
        "{screen}"
    );
    assert!(!screen.contains("press Space"), "{screen}");
}

/// The compressor of [`crate::testutil::file_list_tool`], scanned and
/// planned, on a mapped project, its whole-program check on with flags
/// that compare nothing (`--bogus`): its tool's screen open.
fn bogus_tool(tag: &str) -> (crate::testutil::TmpDir, std::path::PathBuf, App) {
    let p = crate::testutil::file_list_tool(tag);
    let root = p.0.clone();
    write_map(&root, &map_text("stated", false));
    let config = harness_core::config::tool_dir(&root, "t-lzg").join("harness.toml");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[oracle.whole_program]\nargs = [\"--bogus\"]\n");
    std::fs::write(&config, text).unwrap();
    let mut app = cockpit(&root);
    let read = crate::load::read_tool(&root, Some("t-lzg")).unwrap();
    app.open_tool("t-lzg".into(), read);
    (p, root, app)
}

/// The accept again of t-lzg with `--run-with=--bogus` the run dialog
/// spawned: its trial printed nothing on the samples; it ended well.
fn bogus_accept_ended(app: &mut App, root: &Path) {
    let p = Pending {
        act: Act::ProjectAccept,
        argv: [HARNESS, "project", "accept", "t-lzg", "--target"]
            .iter()
            .map(OsString::from)
            .chain([root.as_os_str().to_owned(), "--run-with=--bogus".into()])
            .collect(),
        label: "Accept t-lzg".into(),
        unit: Some("t-lzg".into()),
        attempt: None,
        cleanup: None,
        expect_attempt: None,
        note: None,
        shown_digest: None,
        chat: None,
        stdin: None,
        accept: None,
    };
    app.on_spawned(&p);
    let run = |s: &str| format!(r#"{{"sample":"{s}","ended":"well","stdout_bytes":0}}"#);
    let trial = format!(
        r#"{{"k":"whole-program-trial","id":"t-lzg","flags":["--bogus"],"by":"person","tried":true,"runs":[{},{},{}],"on":true,"changed":true}}"#,
        run("empty"),
        run("text"),
        run("binary")
    );
    for line in [
        r#"{"k":"header","schema":"ruharness-events","schema_version":1}"#.to_string(),
        trial,
        r#"{"k":"message","text":"project accept t-lzg: run with --bogus, it printed nothing"}"#
            .into(),
        r#"{"k":"result","exit":0}"#.into(),
    ] {
        app.on_child_msg(crate::spawn::ChildMsg::event(crate::events::parse_line(
            &line,
        )));
    }
    app.on_child_exit(ExitStatus::from_raw(0));
}

/// The checker's walk of 2026-12-15 on liblzg: on the tool's screen, flags
/// typed in the run dialog that give the check nothing to compare. The
/// Next line names the run's dialog as soon as the accept's end is read —
/// no key needed, the details open or not — and Space opens it; the tool
/// row's menu keeps both the dialog and the piece to open; the line behind
/// the open dialog still names it, and Esc moves it on.
#[test]
fn flags_that_compare_nothing_keep_the_run_step_and_space_opens_it() {
    let (_p, root, mut app) = bogus_tool("chain-bogus");
    let before = app.next_step().unwrap();
    app.select(Selection::Project);
    let menu_before: Vec<String> = app.menu_items().into_iter().map(|i| i.label).collect();
    bogus_accept_ended(&mut app, &root);
    assert_eq!(app.setup, Some(Setup::Scan));
    assert_eq!(app.ask_run.as_deref(), Some("t-lzg"));
    app.load_now();
    // The person pressed c to read what the accept said: the chain's
    // steps not needed pass all the same, nothing spawned.
    code(&mut app, KeyCode::Char('c'));
    assert!(matches!(app.mode, Mode::Details { .. }), "{:?}", app.mode);
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(app.setup, None);
    let want = "Say how t-lzg is run — its whole-program check compares nothing yet";
    let next = app.next_step().unwrap();
    assert_eq!(next.text, want);
    assert_eq!(next.action, Some(Action::RunWith("t-lzg".into())));
    code(&mut app, KeyCode::Esc);
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 80, 24));
    show("the tool's screen after --bogus, at 80 columns", &screen);
    assert!(screen.contains("Next: Say how t-lzg is run"), "{screen}");
    // The tool row's menu: the dialog first, recommended, and the piece
    // the line names next still there.
    code(&mut app, KeyCode::Enter);
    let Mode::Menu(m) = &app.mode else {
        panic!("no menu: {:?}", app.mode)
    };
    let labels: Vec<String> = m.items.iter().map(|i| i.label.clone()).collect();
    assert_eq!(labels[0], "Say how t-lzg is run…", "{labels:?}");
    // Nothing the menu held before the accept went.
    for l in &menu_before {
        assert!(labels.contains(l), "{l} went: {labels:?}");
    }
    assert_eq!(
        m.reason.as_deref(),
        Some("Say how t-lzg is run"),
        "{labels:?}"
    );
    let screen = text(&render(&mut app, 80, 30));
    show("the tool row's menu after --bogus, at 80 columns", &screen);
    code(&mut app, KeyCode::Esc);
    // Space runs the line's own item: the dialog opens, the line behind it
    // unchanged.
    let a = app.pane_next(&Selection::Project).unwrap();
    let SpaceStep::Item(it) = app.space_step(&a) else {
        panic!("Space would not open it")
    };
    assert_eq!(it.action, Action::RunWith("t-lzg".into()));
    app.space();
    let Mode::Typed(t) = &app.mode else {
        panic!("no dialog: {:?} {:?}", app.mode, app.notice)
    };
    assert_eq!(t.input, "--bogus");
    assert_eq!(app.next_step().unwrap().text, want);
    // Left with nothing changed: the line moves on, as it was before the
    // accept; the menu keeps the dialog.
    code(&mut app, KeyCode::Esc);
    assert_eq!(app.next_step().unwrap().text, before.text);
    assert!(
        app.menu_items()
            .iter()
            .any(|i| i.label == "Say how t-lzg is run…"),
        "{:?}",
        app.menu_items()
    );
}

/// The same accept, then back on the Project view: its Next line names the
/// run's dialog, and Space opens it there.
#[test]
fn on_the_project_view_space_opens_the_run_dialog_too() {
    let (_p, root, mut app) = bogus_tool("chain-bogus-pv");
    bogus_accept_ended(&mut app, &root);
    app.load_now();
    assert_eq!(app.setup_step(), Command::None);
    app.show_project();
    let next = app.pane_next(&app.selection.clone()).unwrap();
    assert_eq!(next.text, "Say how t-lzg is run");
    assert_eq!(next.action, Some(Action::RunWith("t-lzg".into())));
    let screen = text(&render(&mut app, 80, 24));
    show("the project view after --bogus, at 80 columns", &screen);
    app.space();
    let Mode::Typed(t) = &app.mode else {
        panic!("no dialog: {:?} {:?}", app.mode, app.notice)
    };
    assert_eq!(t.input, "--bogus");
}

/// The tool row's menu offers the run's dialog for a program the map made
/// whatever its check, beside the piece the Next line opens.
#[test]
fn the_tool_rows_menu_always_offers_the_run_dialog() {
    let (_p, _root, mut app) = bogus_tool("chain-menu");
    app.select(Selection::Project);
    let items = app.menu_items();
    let run = items
        .iter()
        .find(|i| i.action == Action::RunWith("t-lzg".into()))
        .unwrap_or_else(|| panic!("no run item: {items:?}"));
    assert_eq!(run.label, "Say how t-lzg is run…");
    assert_eq!(run.greyed, None);
}
