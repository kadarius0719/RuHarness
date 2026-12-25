//! Build both programs for your own tests, from the cockpit (docs/
//! SCHEMAS.md "`harness build --to`", docs/topics/own-tests.md): the item
//! beside Check on real inputs, greyed when it is, its dialog (with an
//! earlier build in the folder too), its card, its typed folder, its
//! command, the status line as it ends well and as it is refused — every
//! screen at 80 columns. Set `RUHARNESS_SHOW_DRAWINGS=1` to print them.

use super::*;
use crate::both_programs as bp;
use crate::menu::Action;
use crate::spawn::ChildMsg;
use harness_core::build_to as bt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// Words no screen of this act may say: the command's, its files', its
/// internals'.
const NEVER: [&str; 6] = [
    "harness build",
    "build --to",
    "marker",
    ".ruharness",
    "record",
    "--json",
];

/// `screen` says none of [`NEVER`].
fn plain_words(screen: &str) {
    for w in NEVER {
        assert!(!screen.contains(w), "{w}:\n{screen}");
    }
}

/// A screen's words joined with one space (a popup's across its rows).
fn words(screen: &str) -> String {
    screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The two status rows' words, joined with one space, without their
/// buttons.
fn status_words(screen: &str) -> String {
    let lines: Vec<&str> = screen.lines().collect();
    let n = lines.len();
    words(&lines[n.saturating_sub(3)..n.saturating_sub(1)].join("\n")).replace(" [Details c]", "")
}

/// The zopfli copy: its whole-program check on, one piece in Rust.
fn zopfli(tag: &str) -> App {
    app_of("targets/zopfli", tag)
}

/// The folder a build proposes for `root`: beside it, `-programs`.
fn beside(root: &Path) -> PathBuf {
    let root = root.canonicalize().unwrap();
    let mut name = root.file_name().unwrap().to_os_string();
    name.push("-programs");
    root.parent().unwrap().join(name)
}

/// The menu open on `sel` with the item focused.
fn menu_on_item(app: &mut App, sel: Selection) {
    app.select(sel);
    app.open_menu();
    if let Mode::Menu(m) = &mut app.mode {
        m.focus = m
            .items
            .iter()
            .position(|i| i.action == Action::Act(Act::BuildPrograms))
            .expect("the item is listed");
    }
}

/// The item's place: on the Inputs row's menu right after Check on real
/// inputs, and on the tool row's where that check is; its one line under
/// the menu when focused.
#[test]
fn the_item_beside_the_real_inputs_check() {
    let mut app = zopfli("bp-menu");
    for sel in [Selection::Inputs, Selection::Project] {
        app.select(sel.clone());
        let labels: Vec<String> = app.menu_items().into_iter().map(|i| i.label).collect();
        let at = labels
            .iter()
            .position(|l| l == "Check on real inputs")
            .unwrap_or_else(|| panic!("{sel:?}: {labels:?}"));
        assert_eq!(labels[at + 1], bp::ITEM, "{sel:?}: {labels:?}");
    }
    menu_on_item(&mut app, Selection::Inputs);
    let screen = text(&render(&mut app, 80, 30));
    show("menu: the Inputs row, the item focused", &screen);
    assert!(screen.contains(bp::ITEM), "{screen}");
    assert!(screen.contains(bp::ABOUT), "{screen}");
    plain_words(&screen);
    // Not one of the steps: no Next line points at it.
    for sel in [Selection::Inputs, Selection::Project] {
        let next = app.advice(&sel);
        assert_ne!(
            next.and_then(|n| n.action),
            Some(Action::Act(Act::BuildPrograms))
        );
    }
}

/// Greyed exactly when Check on real inputs is, in its words: here the
/// whole-program check is off; and while another command runs.
#[test]
fn greyed_when_the_check_is() {
    let mut app = app("bp-greyed");
    app.select(Selection::Inputs);
    let items = app.menu_items();
    let of = |act: Act| {
        items
            .iter()
            .find(|i| i.action == Action::Act(act))
            .and_then(|i| i.greyed.clone())
    };
    let why = of(Act::BuildPrograms).expect("greyed");
    assert_eq!(Some(why.clone()), of(Act::CheckInputs));
    assert!(why.contains("how to turn it on"), "{why}");
    menu_on_item(&mut app, Selection::Inputs);
    let screen = text(&render(&mut app, 80, 30));
    show("menu: the item greyed", &screen);
    assert!(
        words(&screen).contains("Not now: the whole-program check is off"),
        "{screen}"
    );
    plain_words(&screen);
    // No piece in Rust: the same words as the check's.
    let mut app = zopfli("bp-greyed-none");
    app.snapshot.inputs.in_rust = 0;
    app.select(Selection::Inputs);
    let items = app.menu_items();
    let of = |act: Act| {
        items
            .iter()
            .find(|i| i.action == Action::Act(act))
            .and_then(|i| i.greyed.clone())
    };
    assert_eq!(of(Act::BuildPrograms), of(Act::CheckInputs));
    assert!(of(Act::BuildPrograms)
        .unwrap_or_default()
        .starts_with("no piece is in Rust yet"));
    // Another command running.
    let mut app = zopfli("bp-greyed-busy");
    app.running = true;
    app.select(Selection::Inputs);
    let items = app.menu_items();
    let of = |act: Act| {
        items
            .iter()
            .find(|i| i.action == Action::Act(act))
            .and_then(|i| i.greyed.clone())
    };
    assert!(of(Act::BuildPrograms).is_some());
    assert_eq!(of(Act::BuildPrograms), of(Act::CheckInputs));
}

/// The dialog: its title, its three lines, its buttons; the folder it
/// proposes, said with `~`; the command whole.
#[test]
fn the_dialog_and_its_command() {
    let mut app = zopfli("bp-dialog");
    let root = app.config.target.clone();
    app.home = root.canonicalize().unwrap().parent().map(Path::to_path_buf);
    menu_on_item(&mut app, Selection::Inputs);
    code(&mut app, KeyCode::Enter);
    let argv = crate::app::tests::dialog_argv(&app);
    let folder = beside(&root).display().to_string();
    assert_eq!(
        &argv[1..5],
        ["--json", "build", "--to", folder.as_str()],
        "{argv:?}"
    );
    assert!(argv[5].starts_with("--target="), "{argv:?}");
    assert_eq!(argv.len(), 6, "{argv:?}");
    let screen = text(&render(&mut app, 80, 30));
    show("dialog: the proposal", &screen);
    assert!(screen.contains(bp::DIALOG_TITLE), "{screen}");
    let all = words(&screen);
    assert!(
        all.contains(
            "The program all in C and the program as it stands (1 of 11 pieces in Rust), each \
             built into a folder of yours, with every Rust piece as a library. Nothing is run; \
             nothing in your project changes."
        ),
        "{all}"
    );
    let shown = format!("~/{}", beside(&root).file_name().unwrap().to_string_lossy());
    assert!(all.contains(&format!("To {shown}.")), "{all}");
    assert!(!all.contains("replaced"), "{all}");
    assert!(all.contains(bp::THEN_TESTS), "{all}");
    for button in ["[ Cancel  Esc ]", "[ Build  y ]", "[ Change folder  f ]"] {
        assert!(screen.contains(button), "{button}\n{screen}");
    }
    assert!(!screen.contains("Change name"), "{screen}");
    plain_words(&screen);
}

/// A piece no test program can check and one set aside stay C outside the
/// count, as `state status` counts: the dialog names them.
#[test]
fn the_dialog_counts_the_pieces_as_the_status_does() {
    let mut app = zopfli("bp-dialog-count");
    let m = app.snapshot.units.len();
    app.snapshot.units[m - 1].report.no_test_possible = true;
    app.snapshot.units[m - 2].unit.status = harness_core::plan::UnitStatus::Blocked;
    menu_on_item(&mut app, Selection::Inputs);
    code(&mut app, KeyCode::Enter);
    let all = words(&text(&render(&mut app, 80, 30)));
    assert!(
        all.contains("(1 of 9 pieces in Rust; 2 more stay C), each built into"),
        "{all}"
    );
}

/// A folder holding an earlier build: its files replaced, said.
#[test]
fn the_dialog_over_an_earlier_build() {
    let mut app = zopfli("bp-dialog-again");
    let root = app.config.target.clone();
    app.home = root.canonicalize().unwrap().parent().map(Path::to_path_buf);
    let folder = beside(&root);
    std::fs::create_dir_all(&folder).unwrap();
    let marker = bt::Marker {
        schema: bt::SCHEMA_NAME.into(),
        schema_version: bt::SCHEMA_VERSION,
        written_at: "2026-12-15T10:00:00Z".into(),
        tool: None,
        program: "zopfli".into(),
        link_order: vec!["libu001_katajainen_rs.a".into()],
        files: bt::files("zopfli", &["libu001_katajainen_rs.a".into()]),
    };
    std::fs::write(folder.join(bt::MARKER_FILE), marker.to_bytes().unwrap()).unwrap();
    menu_on_item(&mut app, Selection::Inputs);
    code(&mut app, KeyCode::Enter);
    let screen = text(&render(&mut app, 80, 30));
    show("dialog: over an earlier build", &screen);
    let all = words(&screen);
    assert!(
        all.contains("programs. The files built there last time are replaced."),
        "{all}"
    );
    plain_words(&screen);
    let _ = std::fs::remove_dir_all(&folder);
}

/// `i` in the dialog: the card's labelled rows; Esc back to the dialog.
#[test]
fn the_card() {
    let mut app = zopfli("bp-card");
    menu_on_item(&mut app, Selection::Inputs);
    code(&mut app, KeyCode::Enter);
    key(&mut app, 'i');
    let screen = text(&render(&mut app, 80, 40));
    show("card", &screen);
    let all = words(&screen);
    let name = app.snapshot.program_name.clone();
    assert!(all.contains(bp::CARD_LEAD), "{all}");
    for row in [
        "What it is for: your project's own tests can see what the judge cannot: how long a run \
         takes beside the C, and memory freed the way real callers free it."
            .to_string(),
        "How to use it: run your test command once with the first program and once with the \
         second. What passes with the first should pass with the second, and about as fast."
            .to_string(),
        "For a library: link your tests against the Rust pieces' libraries in place of those \
         pieces' C files, in the order the details list after it ends."
            .to_string(),
        format!(
            "What it writes: c/{name} (all C), as-it-stands/{name} (your accepted Rust, the rest \
             C) and as-it-stands/lib/ in that folder; nothing in your project."
        ),
        "What it does not do: run your tests. That part is yours.".to_string(),
    ] {
        // Drawn in two columns: the label without its colon, its words
        // beside it.
        let drawn = row.replacen(':', "", 1);
        assert!(all.contains(&drawn), "{drawn}\n{all}");
        let label = row.split_once(':').unwrap().0;
        assert!(
            app.build_card_lines()
                .iter()
                .any(|l| l.starts_with(&format!("{label}:"))),
            "{label}"
        );
    }
    plain_words(&screen);
    code(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    // The same card from the menu's `i` on the item.
    code(&mut app, KeyCode::Esc);
    menu_on_item(&mut app, Selection::Inputs);
    key(&mut app, 'i');
    let Mode::Explain { title, lines, .. } = &app.mode else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(title, bp::DIALOG_TITLE);
    assert_eq!(lines[0], bp::CARD_LEAD);
    assert!(lines[1].starts_with("What it is for:"), "{lines:?}");
}

/// The typed folder: `f` opens it (once the dialog is ready), `~/` is the
/// home folder, Enter keeps it and the dialog comes back with its new
/// command; a closed dialog forgets it.
#[test]
fn the_typed_folder() {
    let mut app = zopfli("bp-field");
    let root = app.config.target.clone();
    let home = PathBuf::from("/Users/someone");
    app.home = Some(home.clone());
    menu_on_item(&mut app, Selection::Inputs);
    code(&mut app, KeyCode::Enter);
    crate::app::tests::arm(&mut app);
    key(&mut app, 'f');
    let Mode::ProgramField { input, .. } = app.mode.clone() else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(input, beside(&root).display().to_string());
    for _ in 0..input.chars().count() {
        code(&mut app, KeyCode::Backspace);
    }
    for c in "~/my-tests".chars() {
        key(&mut app, c);
    }
    let screen = text(&render(&mut app, 80, 30));
    show("field: the folder", &screen);
    assert!(screen.contains(bp::DIALOG_TITLE), "{screen}");
    assert!(words(&screen).contains("Folder: ~/my-tests▏"), "{screen}");
    code(&mut app, KeyCode::Enter);
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(
        argv[4],
        home.join("my-tests").display().to_string(),
        "{argv:?}"
    );
    let screen = text(&render(&mut app, 80, 30));
    assert!(words(&screen).contains("To ~/my-tests."), "{screen}");
    // Esc cancels an edit: the folder as it was.
    crate::app::tests::arm(&mut app);
    key(&mut app, 'f');
    key(&mut app, 'x');
    code(&mut app, KeyCode::Esc);
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(argv[4], home.join("my-tests").display().to_string());
    // Closed, it forgets: the proposal again.
    code(&mut app, KeyCode::Esc);
    assert_eq!(app.build_folder, None);
    assert_eq!(
        app.notice.as_ref().map(|n| n.text.as_str()),
        Some("Build both programs: not run")
    );
    menu_on_item(&mut app, Selection::Inputs);
    code(&mut app, KeyCode::Enter);
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(argv[4], beside(&root).display().to_string(), "{argv:?}");
    // The write's own field is untouched by all this.
    assert_eq!(app.write_draft, None);
}

/// The ending: "Both programs are in <folder> ✓" in the good colour, the
/// words going on over the second row where they do not fit the first;
/// the details hold the command's lines.
#[test]
fn the_ending_after_a_build() {
    let home = std::env::var("HOME").unwrap_or_default();
    let dir = format!("{home}/zopfli-programs");
    let mut app = zopfli("bp-done");
    let pending = app.act_argv(Act::BuildPrograms, None, None, None).unwrap();
    app.on_spawned(&pending);
    app.on_child_msg(ChildMsg::event(crate::events::parse_line(
        r#"{"k":"message","text":"build: building the C program…"}"#,
    )));
    let screen = text(&render(&mut app, 80, 30));
    let line = screen
        .lines()
        .find(|l| l.contains("Build both programs:"))
        .unwrap_or_else(|| panic!("{screen}"));
    show("status: building", line);
    assert!(
        line.contains("Build both programs: building the C program…"),
        "{line}"
    );
    plain_words(&screen);
    for text in [
        format!("build: the C program: {dir}/c/zopfli"),
        format!("build: the program as it stands (1 of 11 pieces in Rust): {dir}/as-it-stands/zopfli"),
        format!("build: the Rust pieces as libraries, in the order to link them: {dir}/as-it-stands/lib/ (1 file)"),
        "     1. libu001_katajainen_rs.a  (u001-katajainen)".to_string(),
        format!("build: {}", bt::WHAT_NEXT),
    ] {
        let line = serde_json::json!({"k": "message", "text": text}).to_string();
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(&line)));
    }
    let event = serde_json::json!({
        "k": "build", "dir": dir, "name": "zopfli", "c": format!("{dir}/c/zopfli"),
        "as_it_stands": format!("{dir}/as-it-stands/zopfli"), "pieces": 11,
        "in_rust": ["u001-katajainen"], "fell_back": [], "start_in_rust": false,
        "libraries": [{"unit": "u001-katajainen", "file": "libu001_katajainen_rs.a"}],
        "made_elsewhere": [], "behind": [], "files": [], "replaced": 0
    })
    .to_string();
    app.on_child_msg(ChildMsg::event(crate::events::parse_line(&event)));
    app.on_child_msg(ChildMsg::event(crate::events::parse_line(
        r#"{"k":"result","exit":0}"#,
    )));
    app.on_child_exit(ExitStatus::from_raw(0));
    let last = app.last.clone().unwrap_or_default();
    assert!(
        last.starts_with("Build both programs — Both programs are in ~/zopfli-programs ✓"),
        "{last}"
    );
    assert!(app.last_good);
    assert!(!app.last_bad);
    let buffer = render(&mut app, 80, 30);
    let screen = text(&buffer);
    show("status: the end of a build", &screen);
    // Too long for the first row with its button: it goes on in the second.
    assert!(
        status_words(&screen).starts_with(
            "Ready. Last: Build both programs — Both programs are in ~/zopfli-programs ✓"
        ),
        "{screen}"
    );
    let colour = |want: &str| {
        (0..buffer.area.height).find_map(|y| {
            runs(&buffer, y)
                .into_iter()
                .find(|r| r.text.contains(want))
                .map(|r| r.fg)
        })
    };
    let good = Some(good().fg.unwrap_or(Color::Reset));
    assert_eq!(colour("Build both programs —"), good);
    assert_eq!(colour("✓"), good);
    plain_words(&screen);
    // The details: the command's lines, as a write's are.
    code(&mut app, KeyCode::Char('c'));
    let screen = text(&render(&mut app, 80, 50));
    show("details after a build", &screen);
    let all = words(&screen);
    assert!(all.contains("build: the C program:"), "{all}");
    assert!(
        all.contains("1. libu001_katajainen_rs.a (u001-katajainen)"),
        "{all}"
    );
}

/// A refusal is said whole on the status rows, its way out at its end, in
/// the screen's words (never the command's name), the folder with `~`.
#[test]
fn a_refusal_reads_whole() {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut app = zopfli("bp-refused");
    let pending = app.act_argv(Act::BuildPrograms, None, None, None).unwrap();
    app.on_spawned(&pending);
    let error = serde_json::json!({
        "k": "error", "kind": "refused",
        "message": format!(
            "build: {home}/zopfli-programs is not empty and holds no earlier harness build: \
             write them to an empty folder, or to a new one"
        )
    })
    .to_string();
    for e in [error.as_str(), r#"{"k":"result","exit":1}"#] {
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(e)));
    }
    app.on_child_exit(ExitStatus::from_raw(1 << 8));
    let screen = text(&render(&mut app, 80, 30));
    show("a refused build at 80 columns", &screen);
    // Whole over the two rows: "Ready." and the time give way to it.
    assert_eq!(
        status_words(&screen),
        "Last: Build both programs — Refused: ~/zopfli-programs is not empty and holds no \
         earlier build: write them to an empty folder, or to a new one",
        "{screen}"
    );
    let rows: Vec<&str> = screen.lines().rev().take(3).collect();
    assert!(!rows.iter().any(|r| r.contains('…')), "{screen}");
    plain_words(&screen);
    assert!(!app.last_good && !app.last_bad);
    // A folder deep in the disk: cut in the middle, as the dialog cuts it,
    // so the sentence's words and its way out stay whole.
    let mut app = zopfli("bp-refused-deep");
    let pending = app.act_argv(Act::BuildPrograms, None, None, None).unwrap();
    app.on_spawned(&pending);
    let error = serde_json::json!({
        "k": "error", "kind": "refused",
        "message": "build: /Volumes/Work/projects/clients/zopfli-tests/zopfli-programs is not \
                    empty and holds no earlier harness build: write them to an empty folder, or \
                    to a new one"
    })
    .to_string();
    for e in [error.as_str(), r#"{"k":"result","exit":1}"#] {
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(e)));
    }
    app.on_child_exit(ExitStatus::from_raw(1 << 8));
    let screen = text(&render(&mut app, 80, 30));
    show("a refused build, a deep folder, at 80 columns", &screen);
    let said = status_words(&screen);
    assert!(
        said.starts_with("Last: Build both programs — Refused: /Volumes…"),
        "{screen}"
    );
    assert!(
        said.ends_with(
            "programs is not empty and holds no earlier build: write them to an empty folder, \
             or to a new one"
        ),
        "{screen}"
    );
}
