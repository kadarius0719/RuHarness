//! How is this project built?: the build step's small dialog of one typed
//! line, in place of the editor on a file (the cJSON run, 2026-12-14). The
//! Next step and every place that offered the build configuration open it;
//! Enter maps under the flags typed, `e` on the empty line opens the
//! editor, Esc leaves; a refused flag is said in the dialog, the line
//! kept. Each state drawn at 80 columns. Set `RUHARNESS_SHOW_DRAWINGS=1`
//! to print the drawings.

use super::project::{cockpit, guessed_map, project};
use super::*;
use crate::app::tests::{strs, HARNESS};
use crate::app::typed_ask::{Asked, BUILD_STEP, BUILD_TITLE};
use crate::menu::Action;
use std::path::Path;
use std::time::{Duration, Instant};

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// Words no drawing of the dialog may hold: a command, a file of ours.
const NEVER: [&str; 6] = [
    "harness project",
    "config.toml",
    "migration/",
    "--flags",
    "project map",
    ".json",
];

fn plain_words(screen: &str) {
    for w in NEVER {
        assert!(!screen.contains(w), "{w}:\n{screen}");
    }
}

/// A key pressed once the dialog's quiet time is over.
fn later(app: &mut App, code: KeyCode) -> Command {
    app.on_key(
        KeyEvent::from(code),
        Instant::now() + crate::dialog::ARM_QUIET + Duration::from_millis(10),
    )
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        later(app, KeyCode::Char(c));
    }
}

/// The dialog open now.
fn dialog(app: &App) -> &crate::app::typed_ask::Typed {
    match &app.mode {
        Mode::Typed(t) => t,
        other => panic!("no typed dialog: {other:?} (notice {:?})", app.notice),
    }
}

/// The dialog's box at 80 columns: its rows, from its title to its keys,
/// cut to its frame.
fn drawn(app: &mut App) -> String {
    let screen = text(&render(app, 80, 24));
    let lines: Vec<Vec<char>> = screen.lines().map(|l| l.chars().collect()).collect();
    let top = lines
        .iter()
        .position(|l| l.iter().collect::<String>().contains(BUILD_TITLE))
        .unwrap_or_else(|| panic!("no title:\n{screen}"));
    let left = lines[top].iter().position(|c| *c == '┌').unwrap();
    let right = lines[top].iter().rposition(|c| *c == '┐').unwrap();
    let bottom = lines[top..]
        .iter()
        .position(|l| l.get(left) == Some(&'└'))
        .unwrap_or_else(|| panic!("no bottom:\n{screen}"))
        + top;
    lines[top..=bottom]
        .iter()
        .map(|l| l[left..=right].iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A guessed map whose every likely program links, as cJSON's did.
fn guessed_all_link(root: &Path) {
    guessed_map(root);
    let path = root.join("migration/map/project-map.json");
    let text = std::fs::read_to_string(&path).unwrap();
    // t-unlzg's held sets settled: both likely programs link.
    let text = text.replace(
        "\"questions\": [\"d1\", \"d2\"]",
        "\"questions\": [], \"linked\": \"ok\"",
    );
    std::fs::write(&path, text).unwrap();
}

/// The Next step names the step in plain words and Space opens the
/// dialog: its title, what it asks, what the map found (every likely
/// program links with no settings), the empty line and its keys — whole at
/// 80 columns, no command or file named.
#[test]
fn the_build_step_is_a_dialog_of_one_line() {
    let (_tmp, root) = project("bd-open");
    guessed_all_link(&root);
    let mut app = cockpit(&root);
    let screen = text(&render(&mut app, 80, 24));
    assert!(
        screen.contains("Next: Say how the project is built — press Space"),
        "{screen}"
    );
    plain_words(&screen.replace("liblzg", ""));
    assert_eq!(app.build_config_label(), BUILD_STEP);
    key(&mut app, ' ');
    assert_eq!(dialog(&app).asked, Asked::Build);
    let box80 = drawn(&mut app);
    show("the build dialog, empty, at 80 columns", &box80);
    plain_words(&box80);
    let words = box80
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ");
    for want in [
        "If your build passes settings to the compiler, such as -DNAME or -Iinclude, type them",
        "With no settings, the map found both its likely programs link.",
        "Flags: ▏",
        "Enter maps the project with no settings. For a build that needs more, press e to write it in your editor.",
        "Enter map · e editor (line empty) · Esc not now",
    ] {
        assert!(words.contains(want), "{want}:\n{box80}");
    }
    // Every row inside the frame: nothing cut at the right edge.
    for l in box80.lines() {
        assert!(l.chars().count() <= 80, "{l}");
    }
}

/// Typed flags: drawn on the line; Enter maps with exactly those words
/// after `--flags`, through the cockpit's own gates, no dialog more.
#[test]
fn enter_maps_with_the_flags_typed() {
    let (_tmp, root) = project("bd-flags");
    guessed_map(&root);
    std::fs::create_dir_all(root.join("src/include")).unwrap();
    let mut app = cockpit(&root);
    key(&mut app, ' ');
    // An Enter typed ahead of the dialog is not taken.
    assert_eq!(code(&mut app, KeyCode::Enter), Command::None);
    assert!(matches!(app.mode, Mode::Typed(_)));
    typed(&mut app, "-DNDEBUG  -Isrc/include");
    let box80 = drawn(&mut app);
    show("the build dialog, with flags typed, at 80 columns", &box80);
    plain_words(&box80);
    assert!(box80.contains("Flags: -DNDEBUG  -Isrc/include▏"), "{box80}");
    let Command::Spawn(p) = later(&mut app, KeyCode::Enter) else {
        panic!("no spawn: {:?} {:?}", app.mode, app.notice)
    };
    assert_eq!(p.act, crate::app::Act::ProjectMap);
    assert_eq!(
        strs(&p.argv),
        [
            HARNESS,
            "project",
            "map",
            "--target",
            root.to_str().unwrap(),
            "--flags",
            "-DNDEBUG -Isrc/include",
        ]
    );
}

/// The empty line is "nothing special": `--flags ""`.
#[test]
fn an_empty_line_maps_with_no_flags() {
    let (_tmp, root) = project("bd-empty");
    guessed_map(&root);
    let mut app = cockpit(&root);
    key(&mut app, ' ');
    let Command::Spawn(p) = later(&mut app, KeyCode::Enter) else {
        panic!("no spawn: {:?}", app.mode)
    };
    let argv = strs(&p.argv);
    assert_eq!(argv[argv.len() - 2..], ["--flags", ""]);
}

/// A flag the rules refuse: said in the dialog, naming the word, the line
/// kept as typed to correct; a key typed clears the refusal.
#[test]
fn a_refused_flag_is_said_in_the_dialog_and_the_line_kept() {
    let (_tmp, root) = project("bd-refused");
    guessed_map(&root);
    let mut app = cockpit(&root);
    key(&mut app, ' ');
    typed(&mut app, "-DOK -Wall -I");
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    let t = dialog(&app);
    assert_eq!(t.input, "-DOK -Wall -I");
    let why = t.problem.clone().expect("a refusal");
    assert!(why.contains("`-I` has no path joined to it"), "{why}");
    assert!(why.contains("`-Wall`"), "{why}");
    let box80 = drawn(&mut app);
    show("the build dialog, after a refusal, at 80 columns", &box80);
    plain_words(&box80);
    assert!(box80.contains("Not run: "), "{box80}");
    assert!(box80.contains("Flags: -DOK -Wall -I▏"), "{box80}");
    later(&mut app, KeyCode::Backspace);
    assert_eq!(dialog(&app).problem, None);
}

/// Esc leaves, nothing run. `e` on the empty line opens the editor's
/// dialog (the file filled in with the map's example); typed into a line
/// it is a letter.
#[test]
fn e_opens_the_editor_only_on_the_empty_line_and_esc_leaves() {
    let (_tmp, root) = project("bd-keys");
    guessed_map(&root);
    let mut app = cockpit(&root);
    key(&mut app, ' ');
    assert_eq!(later(&mut app, KeyCode::Esc), Command::None);
    assert!(matches!(app.mode, Mode::Normal));
    assert!(!app.running);
    key(&mut app, ' ');
    typed(&mut app, "-De");
    assert_eq!(dialog(&app).input, "-De");
    for _ in 0..3 {
        later(&mut app, KeyCode::Backspace);
    }
    later(&mut app, KeyCode::Char('e'));
    let Mode::Dialog(c) = &app.mode else {
        panic!("no editor dialog: {:?}", app.mode)
    };
    assert_eq!(c.purpose, crate::app::Purpose::OpenEditor);
}

/// Once a statement is written the step is the editor on it, as before
/// (the dialog only writes a new one), with its old words; every place
/// that offered the build configuration leads to the dialog until then.
#[test]
fn a_written_statement_is_edited_in_the_editor() {
    let (_tmp, root) = project("bd-exists");
    guessed_map(&root);
    let mut app = cockpit(&root);
    // Before: the program row's menu item and the card's way out.
    app.select(Selection::Program("t-lzg".into()));
    code(&mut app, KeyCode::Enter);
    let Mode::Menu(m) = &app.mode else {
        panic!("no menu: {:?}", app.mode)
    };
    let first = &m.items[0];
    assert_eq!(first.label, format!("{BUILD_STEP}…"));
    assert_eq!(first.action, Action::WriteBuildConfig);
    assert!(!first.about.contains("editor"), "{}", first.about);
    code(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Typed(_)), "{:?}", app.mode);
    app.mode = Mode::Normal;
    std::fs::write(
        root.join("migration/map/config.toml"),
        "[[configuration]]\nname = \"make\"\nfrom = \"make\"\nflags = []\n",
    )
    .unwrap();
    assert_eq!(app.build_config_label(), "Edit the build configuration");
    assert_eq!(
        app.build_step(),
        "Edit the build configuration, then Map the project again"
    );
    app.choose(&crate::menu::item("x", Action::WriteBuildConfig, None));
    let Mode::Dialog(c) = &app.mode else {
        panic!("no editor dialog: {:?}", app.mode)
    };
    assert_eq!(c.purpose, crate::app::Purpose::OpenEditor);
}

/// A statement of the dialog's own shape (one configuration, the map's own
/// name and source, only its flags the person's): the step opens the
/// dialog again, its line holding those flags, and Enter maps with the
/// line as it is then (the statement replaced). Any other statement keeps
/// the editor.
#[test]
fn a_statement_the_dialog_wrote_reopens_it_with_its_flags() {
    let (_tmp, root) = project("bd-reopen");
    guessed_map(&root);
    std::fs::create_dir_all(root.join("src/include")).unwrap();
    let from = harness_oracle::projectmap::config::example_from(
        &harness_oracle::projectmap::build_files(&root),
    );
    std::fs::write(
        root.join("migration/map/config.toml"),
        harness_oracle::projectmap::config::statement(
            from,
            &["-DOLD".to_string(), "-Isrc/include".to_string()],
        ),
    )
    .unwrap();
    let mut app = cockpit(&root);
    assert_eq!(app.build_config_label(), BUILD_STEP);
    app.choose(&crate::menu::item("x", Action::WriteBuildConfig, None));
    assert_eq!(dialog(&app).input, "-DOLD -Isrc/include");
    let box80 = drawn(&mut app);
    show("the build dialog reopened, at 80 columns", &box80);
    plain_words(&box80);
    assert!(box80.contains("Flags: -DOLD -Isrc/include▏"), "{box80}");
    for _ in 0.." -Isrc/include".len() {
        later(&mut app, KeyCode::Backspace);
    }
    let Command::Spawn(p) = later(&mut app, KeyCode::Enter) else {
        panic!("no spawn: {:?} {:?}", app.mode, app.notice)
    };
    let argv = strs(&p.argv);
    assert_eq!(argv[argv.len() - 2..], ["--flags", "-DOLD"]);
    // A statement that says more (a header of the system's): the editor.
    std::fs::write(
        root.join("migration/map/config.toml"),
        format!(
            "{}system_headers = [\"unistd.h\"]\n",
            harness_oracle::projectmap::config::statement(from, &[])
        ),
    )
    .unwrap();
    assert_eq!(app.build_config_label(), "Edit the build configuration");
}

/// A folder the project does not hold is refused in the dialog, named.
#[test]
fn a_folder_that_is_not_there_is_refused_by_name() {
    let (_tmp, root) = project("bd-nowhere");
    guessed_map(&root);
    let mut app = cockpit(&root);
    key(&mut app, ' ');
    typed(&mut app, "-Inowhere");
    assert_eq!(later(&mut app, KeyCode::Enter), Command::None);
    assert_eq!(
        dialog(&app).problem.as_deref(),
        Some(
            "the flag `-Inowhere` names the folder nowhere, which is not in the project; name \
             a folder that is there"
        )
    );
    let box80 = drawn(&mut app);
    show(
        "the build dialog, a folder not there, at 80 columns",
        &box80,
    );
    plain_words(&box80);
}
