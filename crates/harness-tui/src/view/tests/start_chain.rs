//! The start screen before a plan, and beside one (part 2 of the start
//! screen, 2026-12-18): Space on a project not read yet runs the check-up,
//! the map and the one program's Accept by itself, then the set-up chain
//! opens the tool and scans it; Esc stops it after the step in hand, a
//! failed step stops it with the way to the log; several programs are a
//! choice; how the project is built is the one-line dialog over the screen,
//! the chain going on after it; anything else is "One thing needs you",
//! Space showing its row; a tool's state no plan screen names shows its
//! Next step, Space doing what it does on the tool's row. Each on a real
//! fixture, through the real draw at 80 by 24, the steps through real
//! child exits as `setup_chain.rs` drives them. Set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::as_it_builds::bare_guess;
use super::project::{cockpit, guessed_map, header_map, project};
use super::start_screen::{screen, up};
use super::*;
use crate::app::asks::tests::press;
use crate::app::setup::Setup;
use crate::app::tests::{strs, HARNESS};
use crate::app::{Act, Pending};
use crate::files::UnitState;
use crate::project::tests::{map_text, write_map};
use crate::tree::Selection;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::time::Duration;

/// A command the chain (or the dialog) spawned started, then ended with
/// `code`; the log's last words of its start.
fn ended(app: &mut App, p: &Pending, code: i32) -> String {
    app.on_spawned(p);
    let said = app
        .runlog
        .events
        .back()
        .map(|e| e.words.clone())
        .unwrap_or_default();
    app.on_child_exit(ExitStatus::from_raw(code << 8));
    said
}

/// The chain's next step: a command, with nothing opened for it.
fn step(app: &mut App) -> Pending {
    let cmd = app.start_chain_step();
    assert!(matches!(app.mode, Mode::Normal), "a dialog: {:?}", app.mode);
    match cmd {
        Command::Spawn(p) => p,
        Command::Accept(a) => a.into_pending(),
        other => panic!("nothing spawned: {other:?} {:?}", app.notice),
    }
}

/// A key once a dialog's quiet time is over.
fn later(app: &mut App, code: KeyCode) -> Command {
    app.on_key(
        KeyEvent::from(code),
        Instant::now() + crate::dialog::ARM_QUIET + Duration::from_millis(500),
    )
}

/// The map once the build is said: stated, t-lzg links, t-unlzg's two
/// questions answered when `two` (both link), else t-unlzg gone.
pub(super) fn stated(root: &Path, two: bool) {
    let mut v: serde_json::Value = serde_json::from_str(&map_text("stated", false)).unwrap();
    v["programs_not_compiled"] = serde_json::json!([]);
    if two {
        v["closures"][1]["questions"] = serde_json::json!([]);
        v["closures"][1]["duplicates"] = serde_json::json!([]);
        v["closures"][1]["linked"] = serde_json::json!("ok");
    } else {
        let keep = |list: &mut serde_json::Value, key: &str| {
            let kept: Vec<serde_json::Value> = list
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e[key] != "t-unlzg")
                .cloned()
                .collect();
            *list = serde_json::Value::Array(kept);
        };
        keep(&mut v["programs"], "id");
        keep(&mut v["closures"], "program");
    }
    write_map(root, &serde_json::to_string_pretty(&v).unwrap());
}

/// What `harness project accept t-lzg` leaves: its tool's folder.
fn lzg_accepted(root: &Path) {
    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::write(root.join("tools/lzg.c"), "int main(void) { return 0; }\n").unwrap();
    let dir = harness_core::config::tool_dir(root, "t-lzg");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("harness.toml"),
        "schema_version = 2\n[target]\nname = \"lzg\"\nfiles = [\n\
         { path = \"tools/lzg.c\", include_dirs = [] },\n]\n\
         configuration = { name = \"guessed\", from = \"stated\", flags = [] }\n",
    )
    .unwrap();
    harness_core::adopt::testing::adopt(root);
}

/// The whole begin chain, step by step through the child exits: Space
/// begins it; the check-up, the map and t-lzg's Accept start with no
/// dialog, each said in the log as allowed by that Space; while each runs
/// the screen says which; after the Accept the set-up chain opens the tool
/// (the screen and its chain going with it) and scans it.
#[test]
fn the_chain_runs_each_step_with_no_dialog() {
    let (_tmp, root) = project("start-chain");
    let mut app = up(cockpit(&root));
    let s = screen(&mut app, "begin");
    assert!(s.contains("leave your C as it is:"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    // 1. The check-up of this computer: no project needed.
    let check = step(&mut app);
    assert_eq!(check.act, Act::CheckUp);
    assert_eq!(strs(&check.argv), [HARNESS, "--json", "doctor"]);
    app.on_spawned(&check);
    let log = app.runlog.events.back().unwrap().words.clone();
    assert!(
        log.ends_with("(allowed by Space on the start screen)"),
        "{log}"
    );
    let s = screen(&mut app, "the chain: checking this computer");
    assert!(s.contains("Esc  stop after this step"), "{s}");
    assert!(s.contains("Now"), "{s}");
    assert!(!s.contains("▶"), "{s}");
    app.on_child_exit(ExitStatus::from_raw(0));
    // 2. The map, as the project view's Map runs it.
    let map = step(&mut app);
    assert_eq!(map.act, Act::ProjectMap);
    assert_eq!(
        strs(&map.argv),
        [
            HARNESS,
            "project",
            "map",
            "--target",
            root.to_str().unwrap()
        ]
    );
    app.on_spawned(&map);
    let s = screen(&mut app, "the chain: reading your C");
    assert!(s.contains("check ✓"), "{s}");
    bare_guess(&root, false, true);
    app.on_child_exit(ExitStatus::from_raw(0));
    // 3. The one program that builds as it is: its Accept.
    let accept = step(&mut app);
    assert_eq!(accept.act, Act::ProjectAccept);
    assert_eq!(
        strs(&accept.argv),
        [
            HARNESS,
            "project",
            "accept",
            "t-lzg",
            "--target",
            root.to_str().unwrap()
        ]
    );
    lzg_accepted(&root);
    let said = ended(&mut app, &accept, 0);
    assert!(
        said.ends_with("(allowed by Space on the start screen)"),
        "{said}"
    );
    // 4. The set-up chain takes over: the tool opened, the screen going
    // with it.
    assert_eq!(app.setup, Some(Setup::Open("t-lzg".into())));
    assert_eq!(app.start_chain_step(), Command::None);
    assert!(app.start_chain_on());
    app.load_now();
    assert_eq!(app.setup_step(), Command::OpenTool("t-lzg".into()));
    let read = crate::load::read_tool(&root, Some("t-lzg")).unwrap();
    app.open_tool("t-lzg".into(), read);
    assert!(app.start.up && app.start_chain_on());
    screen(&mut app, "the chain: the tool opened");
    let Command::Spawn(scan) = app.setup_step() else {
        panic!("no scan: {:?}", app.notice)
    };
    assert_eq!(scan.act, Act::Scan);
    let said = ended(&mut app, &scan, 0);
    assert!(
        said.ends_with("(allowed by Space on the start screen)"),
        "{said}"
    );
    assert!(matches!(app.mode, Mode::Normal));
}

/// Esc while a step runs: the screen says it stops after it; `d` leaves
/// the screen without stopping anything; once the step ends nothing more
/// starts, and the screen says where it stopped.
#[test]
fn esc_stops_it_after_the_step_in_hand() {
    let (_tmp, root) = project("start-chain-esc");
    let mut app = up(cockpit(&root));
    press(&mut app, KeyCode::Char(' '));
    let check = step(&mut app);
    app.on_spawned(&check);
    // d: the detail view, the chain still on.
    press(&mut app, KeyCode::Char('d'));
    assert!(!app.start.up && app.start_chain_on());
    press(&mut app, KeyCode::Char('s'));
    assert!(app.start.up);
    press(&mut app, KeyCode::Esc);
    assert!(app.start.chain.as_ref().is_some_and(|c| c.stop));
    let s = screen(&mut app, "the chain, Esc pressed");
    assert!(s.contains("stopping after this step"), "{s}");
    // Pressed again it changes nothing: its key is gone, the others stay.
    assert!(
        !s.contains("Esc") && s.contains("d  watch every step"),
        "{s}"
    );
    app.on_child_exit(ExitStatus::from_raw(0));
    assert_eq!(app.start_chain_step(), Command::None);
    assert!(app.start.chain.is_none());
    let s = screen(&mut app, "the chain stopped by Esc");
    assert!(s.contains("Stopped after the step in hand"), "{s}");
    assert!(s.contains("press Space to begin"), "{s}");
    // Nothing more started.
    assert_eq!(app.start_chain_step(), Command::None);
    assert!(!app.running);
}

/// A map that fails stops the chain: the screen says where, in the
/// cockpit's own last line; Space opens the log.
#[test]
fn a_failing_map_stops_it_with_the_way_to_the_log() {
    let (_tmp, root) = project("start-chain-fail");
    let mut app = up(cockpit(&root));
    press(&mut app, KeyCode::Char(' '));
    let check = step(&mut app);
    ended(&mut app, &check, 0);
    let map = step(&mut app);
    ended(&mut app, &map, 1);
    assert_eq!(app.start_chain_step(), Command::None);
    let last = app.last.clone().expect("a last line");
    let last = last.strip_suffix("; c for details").unwrap_or(&last);
    assert!(
        last.starts_with("Map the project — failed (exit 1)"),
        "{last}"
    );
    let s = screen(&mut app, "stopped at a failed map");
    assert!(s.contains("It stopped at: reading your C"), "{s}");
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let last_flat = last.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains(&last_flat), "{last}\n{s}");
    assert!(!s.contains("c for details"), "not this screen's key: {s}");
    assert!(s.contains("▶  press Space to see what happened"), "{s}");
    assert_eq!(
        app.start_model(Instant::now()).stations[1].state,
        crate::start::StationState::Trouble
    );
    // Nothing more starts.
    assert_eq!(app.start_chain_step(), Command::None);
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.mode, Mode::Log { .. }), "{:?}", app.mode);
    // Opened again, the screen is the state's.
    app.mode = Mode::Normal;
    app.start_open(Instant::now());
    assert!(app.start.chain.is_none());
}

/// Several programs: "which program?", each with where its `main` is, how
/// many C files it has and its state in plain words (a long path cut in
/// its middle, never the id or the state); the arrows move the choice and
/// the action names it; Space takes it and its Accept starts with no
/// dialog.
#[test]
fn several_programs_are_a_choice() {
    let (_tmp, root) = project("start-which");
    stated(&root, true);
    // t-lzg's main in src/tools with 6 files; t-unlzg's deep in folders.
    let file = root.join("migration/map/project-map.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let long = "src/contrib/tools/decompress/command-line/unlzg.c";
    v["programs"][0]["path"] = serde_json::json!("src/tools/lzg.c");
    v["programs"][1]["path"] = serde_json::json!(long);
    v["closures"][0]["files"] = serde_json::json!([
        "src/tools/lzg.c",
        "src/encode.c",
        "src/decode.c",
        "src/checksum.c",
        "src/version.c",
        "src/internal.c"
    ]);
    v["closures"][1]["files"] = serde_json::json!([long, "src/decode.c", "src/checksum.c"]);
    write_map(&root, &serde_json::to_string_pretty(&v).unwrap());
    let mut app = up(cockpit(&root));
    let s = screen(&mut app, "which program");
    assert!(s.contains("One thing to decide: which program?"), "{s}");
    assert!(s.contains("▸ t-lzg    src/tools/lzg.c · 6 files"), "{s}");
    assert!(s.contains("builds"), "{s}");
    assert!(!s.contains("links"), "the map's word: {s}");
    let row = s.lines().find(|l| l.contains("t-unlzg")).unwrap();
    assert!(
        row.contains("…") && row.contains("unlzg.c · 3 files"),
        "{s}"
    );
    assert!(row.trim_end().ends_with("builds"), "{s}");
    assert!(row.chars().count() <= 80, "{s}");
    assert!(!s.contains(long), "cut in its middle: {s}");
    assert!(
        s.contains("↑↓ to choose · the others can follow later, from every step (d)"),
        "{s}"
    );
    assert!(s.contains("press Space to take t-lzg"), "{s}");
    press(&mut app, KeyCode::Down);
    let s = screen(&mut app, "which program, ↓");
    assert!(s.contains("press Space to take t-unlzg"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.selection, Selection::Program("t-unlzg".into()));
    let accept = step(&mut app);
    assert_eq!(accept.act, Act::ProjectAccept);
    assert_eq!(
        strs(&accept.argv)[..4],
        [HARNESS, "project", "accept", "t-unlzg"]
    );
}

/// How the project is built must be said: Space opens the one-line dialog
/// over the start screen; its Enter maps; the chain goes on after it, to
/// the program's Accept.
#[test]
fn the_build_dialog_opens_over_it_and_the_chain_goes_on() {
    let (_tmp, root) = project("start-built");
    guessed_map(&root);
    let mut app = up(cockpit(&root));
    let s = screen(&mut app, "how it is built");
    assert!(
        s.contains("press Space to say how your project is built"),
        "{s}"
    );
    press(&mut app, KeyCode::Char(' '));
    assert!(matches!(app.mode, Mode::Typed(_)), "{:?}", app.mode);
    assert!(app.start.up);
    let s = screen(&mut app, "the build dialog over the start screen");
    assert!(s.contains(crate::app::typed_ask::BUILD_TITLE), "{s}");
    assert!(
        s.contains("press Space to say how your project is built"),
        "under it: {s}"
    );
    // Nothing starts while the dialog is open.
    assert_eq!(app.start_chain_step(), Command::None);
    let Command::Spawn(map) = later(&mut app, KeyCode::Enter) else {
        panic!("no map: {:?}", app.mode)
    };
    assert_eq!(map.act, Act::ProjectMap);
    assert!(strs(&map.argv).contains(&"--flags".to_string()));
    app.on_spawned(&map);
    screen(&mut app, "the chain, the map after the dialog");
    stated(&root, false);
    app.on_child_exit(ExitStatus::from_raw(0));
    let accept = step(&mut app);
    assert_eq!(accept.act, Act::ProjectAccept);
    assert_eq!(
        strs(&accept.argv)[..4],
        [HARNESS, "project", "accept", "t-lzg"]
    );
}

/// Anything else the Next step asks: "One thing needs you", its own
/// words; Space shows the detail view on its row.
#[test]
fn one_thing_needs_you_leads_to_its_row() {
    let (_tmp, root) = project("start-one");
    write_map(&root, &header_map("", ""));
    let mut app = cockpit(&root);
    app.select(Selection::Program("l-cmark".into()));
    let mut app = up(app);
    let s = screen(&mut app, "one thing needs you");
    assert!(s.contains("One thing needs you"), "{s}");
    assert!(s.contains("Add cmark_export.h"), "{s}");
    // `i` is the detail view's key, not this screen's.
    assert!(!s.contains("i says how"), "{s}");
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("its own build makes them, then Map the project again"),
        "{s}"
    );
    assert!(s.contains("press Space to see it"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.start.up);
    assert_eq!(app.selection, Selection::NotCompiled("src/main.c".into()));
    assert_eq!(app.focus, crate::app::Focus::Files);
    // Nothing ran.
    assert!(!app.running && app.start.chain.is_none());
}

/// Every piece in Rust, the real inputs checked, not written: the tool's
/// screen, never the begin's — write here, its Next in its words, Space
/// doing what Space does on the tool's row (its dialog over the screen).
#[test]
fn finished_but_not_written() {
    use super::rust_program::{accept_start, all_in_rust};
    let root = crate::testutil::scratch_target("targets/zopfli", "start-unwritten");
    accept_start(&root);
    let app = crate::app::tests::app_of_path(&root);
    let mut app = super::inputs::with_report(&app, |_| {});
    all_in_rust(&mut app);
    let mut app = up(app);
    let next = app.next_step().expect("a Next step");
    let s = screen(&mut app, "finished, not written");
    assert!(!s.contains("Check this computer"), "not the begin: {s}");
    assert!(s.contains("Next"), "{s}");
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = next.line();
    let words = words.strip_prefix("Next: ").unwrap();
    assert!(flat.contains(words), "{words}\n{s}");
    assert!(s.contains("moved ✓") || s.contains("move ✓"), "{s}");
    assert!(s.contains("▶  press Space"), "{s}");
    // Space as on the tool's row.
    let mut beside = app_of_path_like(&root);
    beside.select(Selection::Project);
    beside.space();
    let want = format!("{:?}", std::mem::discriminant(&beside.mode));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(format!("{:?}", std::mem::discriminant(&app.mode)), want);
    assert!(!matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    assert!(app.start.up, "its dialog opens over the screen");
    screen(&mut app, "finished, not written, Space");
}

/// The same tool read again, as the detail view has it.
fn app_of_path_like(root: &Path) -> App {
    let app = crate::app::tests::app_of_path(root);
    let mut app = super::inputs::with_report(&app, |_| {});
    super::rust_program::all_in_rust(&mut app);
    app
}

/// Pieces due a re-check, every other piece in Rust: the tool's screen,
/// its Next the Re-check; Space opens its dialog over the screen.
#[test]
fn pieces_due_a_recheck() {
    let (mut app, _) = super::recheck_due::two_due("start-recheck");
    for info in &mut app.files.units {
        if !matches!(info.state, UnitState::RecheckDue(_)) {
            info.state = UnitState::Migrated(crate::files::Origin::Pipeline);
        }
    }
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
    let mut app = up(app);
    let s = screen(&mut app, "pieces due a re-check");
    assert!(!s.contains("Check this computer"), "not the begin: {s}");
    assert!(!s.contains("Done"), "not the end: {s}");
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("Re-check the 2 pieces not yet checked"),
        "{s}"
    );
    assert!(s.contains("▶  press Space"), "{s}");
    press(&mut app, KeyCode::Char(' '));
    let Mode::Dialog(c) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(c.title, "Re-check the 2 pieces not yet checked?");
    assert!(app.start.up);
    screen(&mut app, "pieces due a re-check, Space");
}
