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

const ID: &str = "t-unlzg";

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// t-unlzg accepted, its whole-program check off (no `[oracle]` table).
fn accepted(root: &Path) {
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
fn accept_ended(app: &mut App, root: &Path, code: i32, chat: bool) {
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
    };
    if chat {
        p.chat = Some(Box::new(crate::app::asks::ChatTag {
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
        }));
    }
    app.on_spawned(&p);
    app.on_child_exit(ExitStatus::from_raw(code << 8));
}

/// A command the chain spawned ended with `code`.
fn ended(app: &mut App, p: &Pending, code: i32) {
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
    // Scanned already: the scan is skipped, never run.
    assert_eq!(app.setup_step(), Command::None);
    assert_eq!(app.setup, Some(Setup::Plan));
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
