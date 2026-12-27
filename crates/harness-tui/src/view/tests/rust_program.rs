//! The finished program written to a folder of its own in the cockpit
//! (docs/SCHEMAS.md "`harness export`"): the Program row in each state, its
//! card, the act's dialog with its typed fields and its command, the status
//! line while it runs and as it ends, and the tool row's Next step and
//! finished line — every screen at 80 columns. Set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::*;
use crate::app::rust_program_acts::{Draft, Field};
use crate::files::{Origin, UnitState};
use crate::menu::Action;
use crate::rust_program::Row;
use crate::spawn::ChildMsg;
use harness_core::export::{self as ex, ExportRecord, Marker, MarkerCrate, RecordCrate};
use harness_core::ledger::Ledger;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

/// zopfli's piece holding `main`.
pub(crate) const MAIN: &str = "u-zopfli_bin";

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// Words no screen of this row may say: the command's, its files', its
/// internals'.
pub(crate) const NEVER: [&str; 6] = [
    "harness export",
    "export.json",
    "marker",
    "record",
    "workspace",
    ".ruharness",
];

/// `screen` says none of [`NEVER`].
fn plain_words(screen: &str) {
    for w in NEVER {
        assert!(!screen.contains(w), "{w}:\n{screen}");
    }
}

/// The folder a first write proposes for `root`: beside it, `-rust`.
pub(crate) fn beside(root: &Path) -> PathBuf {
    let mut name = root.file_name().unwrap().to_os_string();
    name.push("-rust");
    root.parent().unwrap().join(name)
}

/// The program's start accepted on disk, its crate in place (as the
/// real-inputs tests make a finished program).
pub(crate) fn accept_start(root: &Path) {
    let ledger = Ledger::new(root);
    let plan = ledger.plan_path();
    harness_core::plan::set_oracle_table_if_absent(
        &plan,
        MAIN,
        &harness_core::program::oracle_entries(MAIN, &["src/zopfli/zopfli_bin.c".to_string()]),
    )
    .unwrap();
    harness_core::plan::set_status(&plan, MAIN, harness_core::plan::UnitStatus::Verified).unwrap();
    let dir = ledger
        .unit_dir(MAIN)
        .join(harness_core::program::crate_name(MAIN));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/logic.rs"), "// the program's start\n").unwrap();
}

/// A record of a write of `root`'s program to `folder` as `name`, from
/// the crates as they are now; `older` crates recorded with another digest
/// (changed since), `gone` more pieces it knew that are no longer in Rust.
pub(crate) fn write_record(root: &Path, folder: &Path, name: &str, older: bool, gone: usize) {
    let ledger = Ledger::new(root);
    let now = ex::digests_now(&ledger).unwrap();
    let digest = |d: &str| {
        if older {
            "blake3:older".to_string()
        } else {
            d.to_string()
        }
    };
    let (start, pieces): (Vec<_>, Vec<_>) = now.iter().partition(|(u, _)| u == MAIN);
    let mut pieces: Vec<RecordCrate> = pieces
        .into_iter()
        .map(|(unit, d)| RecordCrate {
            unit: unit.clone(),
            digest: digest(d),
        })
        .collect();
    pieces.extend((0..gone).map(|i| RecordCrate {
        unit: format!("u-old{i}"),
        digest: "blake3:x".into(),
    }));
    let record = ExportRecord {
        schema: ex::RECORD_SCHEMA_NAME.into(),
        schema_version: ex::RECORD_SCHEMA_VERSION,
        to: folder.display().to_string(),
        name: name.into(),
        written_at: "2026-12-14T09:30:00Z".into(),
        program: RecordCrate {
            unit: MAIN.into(),
            digest: start[0].1.clone(),
        },
        pieces,
        files: 23,
    };
    std::fs::write(ex::record_path(&ledger), record.to_bytes().unwrap()).unwrap();
}

/// `folder` holding a written program `name`'s marker.
pub(crate) fn write_marker(folder: &Path, name: &str) {
    std::fs::create_dir_all(folder).unwrap();
    let marker = Marker {
        schema: ex::SCHEMA_NAME.into(),
        schema_version: ex::SCHEMA_VERSION,
        written_at: "2026-12-14T09:30:00Z".into(),
        tool: None,
        program: name.into(),
        program_crate: MarkerCrate {
            unit: MAIN.into(),
            crate_name: "u_zopfli_bin_rs".into(),
            digest: "blake3:x".into(),
        },
        pieces: Vec::new(),
        files: vec!["Cargo.toml".into()],
    };
    std::fs::write(folder.join(ex::MARKER_FILE), marker.to_bytes().unwrap()).unwrap();
}

/// Every piece in Rust as the tree has it (done, and verified in the plan),
/// the start among them.
pub(crate) fn all_in_rust(app: &mut App) {
    for (u, info) in app
        .snapshot
        .units
        .iter_mut()
        .zip(app.files.units.iter_mut())
    {
        u.report.status = "verified".into();
        u.unit.status = harness_core::plan::UnitStatus::Verified;
        info.state = UnitState::Migrated(Origin::Pipeline);
    }
    // Every feature checked on the program as it stands.
    app.features.recheck.clear();
    app.rows = crate::tree::rows(
        &app.snapshot,
        &app.files,
        &app.features,
        &app.walk,
        &app.expansion,
    );
}

/// The zopfli copy finished: its start accepted on disk, the real inputs
/// checked since and every run the same, every piece in Rust; `setup` may
/// write a record or a folder before the read. Its home is the scratch
/// folder's parent, so paths read `~/…`.
fn finished(tag: &str, setup: impl FnOnce(&Path)) -> App {
    let root = crate::testutil::scratch_target("targets/zopfli", tag);
    accept_start(&root);
    setup(&root);
    let app = crate::app::tests::app_of_path(&root);
    let mut app = super::inputs::with_report(&app, |_| {});
    all_in_rust(&mut app);
    app.home = root.parent().map(Path::to_path_buf);
    app
}

/// A finished program written to its proposed folder as `zopfli_bin`.
fn written(tag: &str) -> App {
    finished(tag, |root| {
        write_marker(&beside(root), "zopfli_bin");
        write_record(root, &beside(root), "zopfli_bin", false, 0);
    })
}

/// The tree's Program row at 80 columns, and the colour of its state words.
fn row(app: &mut App, words: &str) -> (String, Option<Color>) {
    app.select(Selection::Project);
    let buffer = render(app, 80, 40);
    let screen = text(&buffer);
    let line = screen
        .lines()
        .find(|l| l.contains("Program —"))
        .unwrap_or_else(|| panic!("no Program row:\n{screen}"))
        .to_string();
    let fg = (0..buffer.area.height).find_map(|y| {
        runs(&buffer, y)
            .into_iter()
            .find(|r| r.text.contains(words))
            .map(|r| r.fg)
    });
    (line, fg)
}

/// The screen at 80 columns with the Program row selected.
fn view_at_80(app: &mut App) -> String {
    app.select(Selection::RustProgram);
    app.focus = Focus::View;
    text(&render(app, 80, 30))
}

/// The View pane's words (right of the Files pane), joined with one space.
fn view_words(screen: &str) -> String {
    screen
        .lines()
        .filter_map(|l| l.split_once("││").map(|(_, v)| v.trim_end_matches('│')))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A screen's words joined with one space (a popup's across its rows).
pub(crate) fn words(screen: &str) -> String {
    screen
        .lines()
        .map(|l| l.trim_matches(|c: char| c == '│' || c == ' '))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The style's foreground.
fn fg(style: ratatui::style::Style) -> Option<Color> {
    Some(style.fg.unwrap_or(Color::Reset))
}

/// The row in its four states at 80 columns, each in its colour; a folder
/// that is gone reads "to write" again.
#[test]
fn the_row_says_its_state_in_its_colour() {
    // Not yet: zopfli as it is, one piece in Rust.
    let mut app = app_of("targets/zopfli", "prog-row-notyet");
    let (line, colour) = row(&mut app, "— not yet");
    show("row: not yet", &line);
    assert!(line.contains("Program — not yet"), "{line}");
    assert_eq!(colour, fg(label_role()));
    // To write: finished, never written.
    let mut app = finished("prog-row-towrite", |_| {});
    let (line, colour) = row(&mut app, "— to write");
    show("row: to write", &line);
    assert!(line.contains("Program — to write"), "{line}");
    assert_eq!(colour, fg(label_role()));
    // Written: the good colour.
    let mut app = written("prog-row-written");
    let (line, colour) = row(&mut app, "— written");
    show("row: written", &line);
    assert!(line.contains("Program — written"), "{line}");
    assert_eq!(colour, fg(good()));
    // Changed: the colour of the Inputs row's "run again".
    let mut app = finished("prog-row-changed", |root| {
        write_marker(&beside(root), "zopfli_bin");
        write_record(root, &beside(root), "zopfli_bin", true, 0);
    });
    let (line, colour) = row(&mut app, "— changed");
    show("row: changed", &line);
    assert!(line.contains("Program — changed"), "{line}");
    assert_eq!(colour, fg(attention()));
    // Gone: the record's folder is no longer there — to write.
    let mut app = finished("prog-row-gone", |root| {
        write_record(root, &beside(root), "zopfli_bin", false, 0);
    });
    assert_eq!(app.rust_program_row(), Row::ToWrite);
    let (line, _) = row(&mut app, "— to write");
    assert!(line.contains("Program — to write"), "{line}");
}

/// The row's state from the project: not finished (a piece to go, a
/// re-check due, attention), finished with no record, written, changed,
/// gone.
#[test]
fn the_rows_state_comes_from_the_project() {
    let app = app_of("targets/zopfli", "prog-state-notyet");
    assert_eq!(app.rust_program_row(), Row::NotYet);
    assert!(
        app.program_missing()
            .unwrap()
            .contains("to go, then the program's start"),
        "{:?}",
        app.program_missing()
    );
    let mut app = finished("prog-state-towrite", |_| {});
    assert_eq!(
        app.rust_program_row(),
        Row::ToWrite,
        "{:?}",
        app.program_missing()
    );
    // Only the start left: it is next.
    let m = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == MAIN)
        .unwrap();
    app.files.units[m].state = UnitState::LastReady;
    assert_eq!(app.rust_program_row(), Row::NotYet);
    assert_eq!(
        app.program_missing().as_deref(),
        Some("The program's start, u-zopfli_bin, is next.")
    );
    // A re-check due: not yet, the piece named.
    app.files.units[m].state = UnitState::Migrated(Origin::Pipeline);
    app.files.units[0].state = UnitState::RecheckDue(vec!["u-hash".into()]);
    assert_eq!(app.rust_program_row(), Row::NotYet);
    let id = app.snapshot.units[0].unit.id.clone();
    assert_eq!(
        app.program_missing(),
        Some(format!("{id} needs a re-check first."))
    );
    // Attention: not yet.
    app.files.units[0].state = UnitState::Failing;
    assert_eq!(
        app.program_missing(),
        Some(format!("{id} needs attention first."))
    );
    assert_eq!(
        written("prog-state-written").rust_program_row(),
        Row::Written
    );
    let changed = finished("prog-state-changed", |root| {
        write_marker(&beside(root), "zopfli_bin");
        write_record(root, &beside(root), "zopfli_bin", true, 0);
    });
    assert_eq!(changed.rust_program_row(), Row::Changed);
    assert_eq!(
        changed.snapshot.rust_program.changed().unwrap(),
        ["u001-katajainen".to_string()]
    );
    let gone = finished("prog-state-gone", |root| {
        write_record(root, &beside(root), "zopfli_bin", false, 0);
    });
    assert!(gone.snapshot.rust_program.gone().is_some());
    assert_eq!(gone.rust_program_row(), Row::ToWrite);
}

/// The card in each state at 80 columns: its words, its paths with `~`,
/// cut in the middle when long; never an internal word.
#[test]
fn the_card_in_each_state() {
    // Not yet.
    let mut app = app_of("targets/zopfli", "prog-card-notyet");
    let screen = view_at_80(&mut app);
    show("card: not yet", &screen);
    let all = view_words(&screen);
    assert!(
        all.contains(
            "The finished program can be written to a folder of its own once every piece is in \
             Rust."
        ),
        "{all}"
    );
    assert!(
        all.contains("pieces to go, then the program's start."),
        "{all}"
    );
    assert!(screen.contains("The Rust program · not yet"), "{screen}");
    plain_words(&screen);
    // To write: the proposals.
    let mut app = finished("prog-card-towrite", |_| {});
    let screen = view_at_80(&mut app);
    show("card: to write", &screen);
    let all = view_words(&screen);
    assert!(
        all.contains(
            "Every piece is in Rust. The program can be written to a folder of its own, outside \
             this project; it builds there with cargo alone, no C compiler."
        ),
        "{all}"
    );
    let shown = format!(
        "~/{}",
        beside(&app.config.target)
            .file_name()
            .unwrap()
            .to_string_lossy()
    );
    assert!(
        all.contains(&format!("It would go to {shown} as zopfli_bin.")),
        "{all}"
    );
    assert!(
        all.contains("Next: Write the Rust program to a folder — press Space"),
        "{all}"
    );
    plain_words(&screen);
    // To write, after the folder it went to is gone.
    let mut app = finished("prog-card-gone", |root| {
        write_record(
            root,
            &root.parent().unwrap().join("moved-away"),
            "zopfli_bin",
            false,
            0,
        );
    });
    let screen = view_at_80(&mut app);
    show("card: to write, the earlier folder gone", &screen);
    let all = view_words(&screen);
    assert!(
        all.contains(
            "It was written to ~/moved-away on 2026-12-14; that folder is no longer there."
        ),
        "{all}"
    );
    plain_words(&screen);
    // Written.
    let mut app = written("prog-card-written");
    let screen = view_at_80(&mut app);
    show("card: written", &screen);
    let all = view_words(&screen);
    let folder = beside(&app.config.target);
    let name = folder.file_name().unwrap().to_string_lossy();
    assert!(
        all.contains(&format!(
            "Written to ~/{name} on 2026-12-14, as zopfli_bin."
        )),
        "{all}"
    );
    assert!(
        all.contains("Build it there: cargo build --release"),
        "{all}"
    );
    assert!(all.contains("Its README says what was checked."), "{all}");
    plain_words(&screen);
    // Changed: seven pieces, five named.
    let mut app = finished("prog-card-changed", |root| {
        write_marker(&beside(root), "zopfli_bin");
        write_record(root, &beside(root), "zopfli_bin", true, 6);
    });
    let screen = view_at_80(&mut app);
    show("card: changed", &screen);
    let all = view_words(&screen);
    assert!(
        all.contains(
            "since then 7 pieces changed (u001-katajainen, u-old0, u-old1, u-old2, u-old3 and 2 \
             more). Write it again to bring the folder up to date."
        ),
        "{all}"
    );
    assert!(
        all.contains("Next: Write the Rust program again — 7 pieces changed since it was written"),
        "{all}"
    );
    plain_words(&screen);
    // A long path outside the home folder: cut in the middle to one row.
    let mut app = finished("prog-card-long", |_| {});
    app.home = None;
    let screen = view_at_80(&mut app);
    show("card: to write, a long path", &screen);
    assert!(screen.contains('…'), "{screen}");
    let rows_with_path = screen.lines().filter(|l| l.contains("rust")).count();
    assert!(rows_with_path <= 2, "{screen}");
}

/// The dialog at 80 columns: with the proposals; over an earlier write
/// (its third line); with no name (Enter writes nothing, the name field
/// opens); with a name cargo refuses typed (said under the field, not
/// kept).
#[test]
fn the_dialog_in_its_four_forms() {
    // The proposals.
    let mut app = finished("prog-dialog", |_| {});
    app.select(Selection::RustProgram);
    app.focus = Focus::View;
    key(&mut app, ' ');
    let screen = text(&render(&mut app, 80, 30));
    show("dialog: the proposals", &screen);
    assert!(
        screen.contains("Write the Rust program to a folder?"),
        "{screen}"
    );
    let all = words(&screen);
    let shown = format!(
        "~/{}",
        beside(&app.config.target)
            .file_name()
            .unwrap()
            .to_string_lossy()
    );
    assert!(all.contains(&format!("To {shown} as zopfli_bin.")), "{all}");
    assert!(
        all.contains(
            "It is built and compared with the C program first; nothing in your project changes."
        ),
        "{all}"
    );
    assert!(!all.contains("are replaced"), "{all}");
    for button in [
        "[ Cancel  Esc ]",
        "[ Write it  y ]",
        "[ Change folder  f ]",
        "[ Change name  r ]",
    ] {
        assert!(screen.contains(button), "{button}\n{screen}");
    }
    // Over an earlier write: its files replaced.
    let mut app = written("prog-dialog-again");
    app.select(Selection::RustProgram);
    let item = app
        .menu_items()
        .into_iter()
        .find(|i| i.action == Action::Act(Act::WriteProgram))
        .unwrap();
    app.choose(&item);
    let screen = text(&render(&mut app, 80, 30));
    show("dialog: over an earlier write", &screen);
    let all = words(&screen);
    assert!(
        all.contains("The files written there last time are replaced."),
        "{all}"
    );
    // No name.
    let mut app = finished("prog-dialog-noname", |_| {});
    app.write_draft = Some(Draft {
        folder: Some(beside(&app.config.target)),
        name: None,
    });
    app.select(Selection::RustProgram);
    key(&mut app, ' ');
    let screen = text(&render(&mut app, 80, 30));
    show("dialog: no name", &screen);
    let all = words(&screen);
    let shown = format!(
        "~/{}",
        beside(&app.config.target)
            .file_name()
            .unwrap()
            .to_string_lossy()
    );
    assert!(
        all.contains(&format!(
            "To {shown}. Give the program its name first: press r."
        )),
        "{all}"
    );
    crate::app::tests::arm(&mut app);
    let command = key(&mut app, 'y');
    assert_eq!(command, crate::app::Command::None, "nothing runs");
    assert!(
        matches!(
            app.mode,
            Mode::ProgramField {
                field: Field::Name,
                ..
            }
        ),
        "{:?}",
        app.mode
    );
    // A name cargo refuses, typed.
    for c in "test".chars() {
        key(&mut app, c);
    }
    code(&mut app, KeyCode::Enter);
    let screen = text(&render(&mut app, 80, 30));
    show("field: a refused name", &screen);
    let all = words(&screen);
    assert!(all.contains("Name: test▏"), "{all}");
    assert!(
        all.contains(
            "Not kept: the program's name \"test\" is a name Rust or cargo keeps for itself."
        ),
        "{all}"
    );
    assert!(all.contains("Enter keeps · Esc cancels the edit"), "{all}");
    assert_eq!(
        app.write_draft.as_ref().and_then(|d| d.name.clone()),
        None,
        "not kept"
    );
    plain_words(&screen);
}

/// The command, whole: a first write (the proposals), and one after an
/// earlier write (its folder and name); greyed with what is missing while
/// the program is not finished.
#[test]
fn the_acts_command_and_when_it_is_greyed() {
    let mut app = finished("prog-argv", |_| {});
    app.select(Selection::RustProgram);
    key(&mut app, ' ');
    let argv = crate::app::tests::dialog_argv(&app);
    let folder = beside(&app.config.target).display().to_string();
    assert_eq!(
        &argv[1..7],
        [
            "--json",
            "export",
            "--to",
            folder.as_str(),
            "--name",
            "zopfli_bin"
        ],
        "{argv:?}"
    );
    assert!(argv[7].starts_with("--target="), "{argv:?}");
    assert_eq!(argv.len(), 8, "{argv:?}");
    // After an earlier write to another folder, under another name.
    let other = std::env::temp_dir().join(format!("prog-argv-other-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&other);
    let mut app = finished("prog-argv-again", |root| {
        write_marker(&other, "mytool");
        write_record(root, &other, "mytool", false, 0);
    });
    app.select(Selection::RustProgram);
    // Written and up to date: Space says the finish line, and runs
    // nothing; writing it again is the row's menu item.
    key(&mut app, ' ');
    assert!(matches!(app.mode, crate::app::Mode::Normal));
    assert_eq!(
        app.notice.as_ref().map(|n| n.text.clone()),
        Some(app.tool_done())
    );
    assert!(app.tool_done().starts_with(crate::next::FINISHED_LEAD));
    let item = app
        .menu_items()
        .into_iter()
        .find(|i| i.action == Action::Act(Act::WriteProgram))
        .unwrap();
    app.choose(&item);
    let argv = crate::app::tests::dialog_argv(&app);
    let other_s = other.display().to_string();
    assert_eq!(
        &argv[2..7],
        ["export", "--to", other_s.as_str(), "--name", "mytool"],
        "{argv:?}"
    );
    let _ = std::fs::remove_dir_all(&other);
    // Not finished: greyed, with what is missing.
    let mut app = app_of("targets/zopfli", "prog-argv-notyet");
    app.select(Selection::RustProgram);
    let item = app
        .menu_items()
        .into_iter()
        .find(|i| i.action == Action::Act(Act::WriteProgram))
        .unwrap();
    let why = item.greyed.clone().unwrap_or_default();
    show("menu: the greyed reason", &why);
    assert!(
        why.starts_with("the program is not finished — ") && why.contains("pieces to go"),
        "{why}"
    );
    app.open_menu();
    let screen = text(&render(&mut app, 80, 30));
    show("menu: the act greyed", &screen);
    assert!(
        screen.contains("Write the Rust program to a folder"),
        "{screen}"
    );
    assert!(
        words(&screen).contains("Not now: the program is not finished"),
        "{screen}"
    );
}

/// The typed fields: `f` and `r` open them (once the dialog is ready);
/// Backspace and characters edit; Esc cancels the edit; Enter keeps; a
/// folder with `~/` is under the home folder, a relative one beside the
/// project; each keep brings the dialog back with its new command.
#[test]
fn the_typed_fields() {
    let mut app = finished("prog-field", |_| {});
    let root = app.config.target.clone();
    let parent = root.parent().unwrap().to_path_buf();
    let home = PathBuf::from("/Users/someone");
    app.home = Some(home.clone());
    app.select(Selection::RustProgram);
    key(&mut app, ' ');
    // Before ready, `f` is dropped like any letter.
    key(&mut app, 'f');
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    crate::app::tests::arm(&mut app);
    key(&mut app, 'f');
    let Mode::ProgramField { field, input, .. } = app.mode.clone() else {
        panic!("{:?}", app.mode)
    };
    assert_eq!(field, Field::Folder);
    assert_eq!(input, beside(&root).display().to_string());
    let screen = text(&render(&mut app, 80, 30));
    show("field: the folder", &screen);
    // Clear it, type `~/out`, keep it.
    for _ in 0..input.chars().count() {
        code(&mut app, KeyCode::Backspace);
    }
    for c in "~/out".chars() {
        key(&mut app, c);
    }
    code(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(argv[4], home.join("out").display().to_string(), "{argv:?}");
    // A relative folder: beside the project.
    crate::app::tests::arm(&mut app);
    key(&mut app, 'f');
    for _ in 0.."~/out".len() {
        code(&mut app, KeyCode::Backspace);
    }
    for c in "elsewhere".chars() {
        key(&mut app, c);
    }
    code(&mut app, KeyCode::Enter);
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(
        argv[4],
        parent.join("elsewhere").display().to_string(),
        "{argv:?}"
    );
    // Esc cancels the edit: the dialog as it was.
    crate::app::tests::arm(&mut app);
    key(&mut app, 'f');
    key(&mut app, 'x');
    code(&mut app, KeyCode::Esc);
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(
        argv[4],
        parent.join("elsewhere").display().to_string(),
        "{argv:?}"
    );
    // The name: a good one kept.
    crate::app::tests::arm(&mut app);
    key(&mut app, 'r');
    for _ in 0.."zopfli_bin".len() {
        code(&mut app, KeyCode::Backspace);
    }
    for c in "zopfli".chars() {
        key(&mut app, c);
    }
    let screen = text(&render(&mut app, 80, 30));
    show("field: the name", &screen);
    code(&mut app, KeyCode::Enter);
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(&argv[5..7], ["--name", "zopfli"], "{argv:?}");
    // A closed dialog forgets what was typed: the defaults again.
    code(&mut app, KeyCode::Esc);
    assert_eq!(app.write_draft, None);
    key(&mut app, ' ');
    let argv = crate::app::tests::dialog_argv(&app);
    assert_eq!(argv[4], beside(&root).display().to_string(), "{argv:?}");
}

/// While it runs: its own progress lines, short; its endings — written (the
/// good colour), a sample that differs (the failing colour, a result, never
/// a failed command), and a refusal in the command's own sentence.
#[test]
fn the_status_line_while_it_runs_and_as_it_ends() {
    let home = std::env::var("HOME").unwrap_or_default();
    let dir = format!("{home}/zopfli-rust");
    for (exit, events, ending) in [
        (
            0,
            vec![
                r#"{"k":"export-check","name":"whole-program:text","passed":true,"detail":"same"}"#
                    .to_string(),
                format!(
                    r#"{{"k":"export","dir":"{dir}","name":"zopfli_bin","pieces":1,"files":["Cargo.toml"],"replaced":0}}"#
                ),
            ],
            "Last: Write the Rust program — written to ~/zopfli-rust",
        ),
        (
            10,
            vec![
                r#"{"k":"export-check","name":"whole-program:text","passed":false,"detail":"stdout differs"}"#
                    .to_string(),
                r#"{"k":"export-failed","words":"the exported program does not behave like the C program on the judge's samples, so nothing was written"}"#
                    .to_string(),
            ],
            "Last: Write the Rust program — not written: it differs from the C on a sample",
        ),
        (
            1,
            vec![
                r#"{"k":"error","kind":"refused","message":"export: re-check first: u-hash is behind"}"#
                    .to_string(),
            ],
            "Last: Write the Rust program — Refused: re-check first: u-hash is behind",
        ),
    ] {
        let mut app = finished(&format!("prog-status-{exit}"), |_| {});
        let pending = app.act_argv(Act::WriteProgram, None, None, None).unwrap();
        app.on_spawned(&pending);
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(
            r#"{"k":"message","text":"export: building the exported folder with cargo…"}"#,
        )));
        let screen = text(&render(&mut app, 80, 30));
        let line = screen
            .lines()
            .find(|l| l.contains("Write the Rust program:"))
            .unwrap_or_else(|| panic!("{screen}"));
        show("status: building", line);
        assert!(line.contains("Write the Rust program: building it…"), "{line}");
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(
            r#"{"k":"message","text":"export: comparing it with the C program on the judge's three samples…"}"#,
        )));
        let screen = text(&render(&mut app, 80, 30));
        let line = screen
            .lines()
            .find(|l| l.contains("Write the Rust program:"))
            .unwrap_or_else(|| panic!("{screen}"));
        show("status: comparing", line);
        assert!(
            line.contains("Write the Rust program: comparing with the C…"),
            "{line}"
        );
        plain_words(&screen);
        for e in &events {
            app.on_child_msg(ChildMsg::event(crate::events::parse_line(e)));
        }
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(&format!(
            r#"{{"k":"result","exit":{exit}}}"#
        ))));
        app.on_child_exit(ExitStatus::from_raw(exit << 8));
        let last = app.last.clone().unwrap_or_default();
        assert!(
            format!("Last: {last}").starts_with(ending),
            "{exit}: {last}"
        );
        assert!(!last.contains("failed"), "{last}");
        assert_eq!(app.last_bad, exit == 10);
        assert_eq!(app.last_good, exit == 0);
        let buffer = render(&mut app, 80, 30);
        let screen = text(&buffer);
        show(&format!("status: the end, exit {exit}"), &screen);
        let colour = (0..buffer.area.height).find_map(|y| {
            runs(&buffer, y)
                .into_iter()
                .find(|r| r.text.contains("Write the Rust program —"))
                .map(|r| r.fg)
        });
        let want = match exit {
            0 => good(),
            10 => bad(),
            _ => status(),
        };
        assert_eq!(colour, Some(want.fg.unwrap_or(Color::Reset)), "{exit}");
        let details = app.run.as_ref().and_then(|r| r.exit.clone()).unwrap();
        if exit == 10 {
            assert!(details.contains("a result, not a failure"), "{details}");
        }
    }
}

/// A refused write says it in the screen's words, never "export" (the
/// checker's walk of 2026-12-15) on the status line; the details (`c`)
/// stay the command's transcript.
#[test]
fn a_refused_write_never_says_export() {
    let mut app = finished("prog-refused-words", |_| {});
    let pending = app.act_argv(Act::WriteProgram, None, None, None).unwrap();
    app.on_spawned(&pending);
    // The command's own sentence, its folder under the home folder.
    let home = std::env::var("HOME").unwrap_or_default();
    let error = serde_json::json!({
        "k": "error", "kind": "refused",
        "message": format!(
            "export: {home}/zopfli-rust is not empty and holds no earlier export: export to an \
             empty folder, or to a new one"
        )
    })
    .to_string();
    for e in [error.as_str(), r#"{"k":"result","exit":1}"#] {
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(e)));
    }
    app.on_child_exit(ExitStatus::from_raw(1 << 8));
    let screen = text(&render(&mut app, 80, 30));
    show("a refused write at 80 columns", &screen);
    let last = app.last.clone().unwrap_or_default();
    assert!(
        last.contains("Refused: ~/zopfli-rust is not empty and holds no earlier write: write it to an empty folder"),
        "{last}"
    );
    // At 80 columns the sentence goes on over the second status row, whole
    // to its way out (it was cut after "is" before, 2026-12-15).
    let lines: Vec<&str> = screen.lines().collect();
    let rows =
        words(&lines[lines.len() - 3..lines.len() - 1].join("\n")).replace(" [Details c]", "");
    assert_eq!(
        rows,
        "Last: Write the Rust program — Refused: ~/zopfli-rust is not empty and holds no earlier \
         write: write it to an empty folder, or to a new one",
        "{screen}"
    );
    assert!(!words(&screen).contains("export"), "{screen}");
    app.on_key(
        KeyEvent::from(KeyCode::Char('c')),
        std::time::Instant::now(),
    );
    let screen = text(&render(&mut app, 80, 30));
    show("its details at 80 columns", &screen);
    // The details are the command's own transcript: its command line and
    // what it printed keep the command's word.
    assert!(words(&screen).contains("--json export --to"), "{screen}");
}

/// A red ending with no sample that differs: the build failed.
#[test]
fn a_build_that_fails_says_so() {
    let mut app = finished("prog-status-build", |_| {});
    let pending = app.act_argv(Act::WriteProgram, None, None, None).unwrap();
    app.on_spawned(&pending);
    app.on_child_msg(ChildMsg::event(crate::events::parse_line(
        r#"{"k":"export-failed","words":"the exported folder does not build with cargo, so nothing was written: x"}"#,
    )));
    app.on_child_exit(ExitStatus::from_raw(10 << 8));
    let last = app.last.clone().unwrap_or_default();
    assert!(
        last.starts_with("Write the Rust program — not written: it does not build with cargo"),
        "{last}"
    );
    assert!(app.last_bad);
}

/// The tool row's Next step: right after the real inputs, write it (Space
/// opens the dialog); written again after a change; never before a
/// re-check, never for a program that is not finished; a real-inputs
/// difference keeps its own step first.
#[test]
fn the_tool_rows_next_step() {
    let mut app = finished("prog-next", |_| {});
    let next = app.next_step().unwrap();
    show("next: to write", &next.line());
    assert_eq!(next.text, "Write the Rust program to a folder");
    assert_eq!(next.action, Some(Action::Act(Act::WriteProgram)));
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 80, 30));
    show("next: to write, on the tool row", &screen);
    assert!(
        view_words(&screen).contains("Next: Write the Rust program to a folder — press Space"),
        "{screen}"
    );
    key(&mut app, ' ');
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    // Changed since.
    let mut app = finished("prog-next-changed", |root| {
        write_marker(&beside(root), "zopfli_bin");
        write_record(root, &beside(root), "zopfli_bin", true, 1);
    });
    let next = app.next_step().unwrap();
    show("next: changed", &next.line());
    assert_eq!(
        next.text,
        "Write the Rust program again — 2 pieces changed since it was written"
    );
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 80, 30));
    show("next: changed, on the tool row", &screen);
    // A re-check comes first.
    app.files.units[0].state = UnitState::RecheckDue(vec!["u-hash".into()]);
    assert_eq!(app.rust_program_row(), Row::NotYet);
    let next = app.next_step();
    assert!(
        !next
            .as_ref()
            .is_some_and(|n| n.text.contains("Write the Rust program")),
        "{next:?}"
    );
    // Not finished: never.
    let app = app_of("targets/zopfli", "prog-next-notyet");
    let next = app.next_step();
    assert!(
        !next
            .as_ref()
            .is_some_and(|n| n.text.contains("Write the Rust program")),
        "{next:?}"
    );
    // A real-inputs difference keeps its step first.
    let base = finished("prog-next-differ", |_| {});
    let mut app = super::inputs::with_report(&base, |r| {
        r.counts.identical = 830;
        r.counts.different = 1;
    });
    all_in_rust(&mut app);
    let next = app.next_step().unwrap();
    assert!(next.text.contains("on real inputs"), "{next:?}");
}

/// The finished line once written and up to date, and its shorter forms
/// in the View's Next line: whole where two rows hold it; at 80 columns
/// (a View 54 wide) without "the program builds with cargo alone"; a long
/// folder cut in the middle.
#[test]
fn the_finished_line() {
    let app = written("prog-done");
    let words = app.rust_program_done_words().unwrap();
    let name = beside(&app.config.target)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(words, format!("written to ~/{name}"));
    // Written and up to date: the finish line, an end, on the tool row
    // and the Program row alike (the cold walk of 2026-12-15).
    let finish = format!("Done ✓ — your program is in Rust, in ~/{name}");
    assert_eq!(app.tool_done(), finish);
    let tool = app.next_step().unwrap();
    assert_eq!(tool.text, finish);
    assert!(tool.action.is_none() && !app.space_does(&tool), "{tool:?}");
    let row = app.rust_program_advice();
    assert_eq!(row.text, finish);
    assert!(row.action.is_none() && !app.space_does(&row), "{row:?}");
    // Its long folder cut in the middle, to two rows at 80 columns.
    let long = crate::next::Advice {
        text: "Done ✓ — your program is in Rust, in ~/code/projects/markdown/parsers/cmark/\
               build/out/cmark-rust"
            .into(),
        ..Default::default()
    };
    let rows: Vec<String> = next_rows(&app, &long, 54)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    show("finish line at 80 columns, a long folder", &rows.join("\n"));
    assert_eq!(rows.len(), 2, "{rows:#?}");
    assert!(rows.join(" ").contains('…'), "{rows:#?}");
    // The line with a typical folder.
    let line = crate::app::finished_line(
        crate::app::ALL_IN_RUST_WORDS,
        Some("831 real-input runs agree with the C"),
        Some("written to ~/cmark-rust"),
    );
    assert_eq!(
        line,
        "Done — every piece is in Rust; the program builds with cargo alone; 831 real-input runs \
         agree with the C; written to ~/cmark-rust"
    );
    let drawn = |text: &str, width: usize| -> Vec<String> {
        let next = crate::next::Advice {
            text: text.to_string(),
            ..Default::default()
        };
        next_rows(&app, &next, width)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect()
    };
    // A wide View: whole, on two rows.
    let wide = drawn(&line, 80);
    show("finished line, a View 80 wide", &wide.join("\n"));
    assert_eq!(wide.len(), 2, "{wide:#?}");
    assert!(wide.join(" ").contains("cargo alone"), "{wide:#?}");
    // At 80 columns: the cargo words dropped.
    let narrow = drawn(&line, 54);
    show("finished line at 80 columns", &narrow.join("\n"));
    assert_eq!(narrow.len(), 2, "{narrow:#?}");
    assert_eq!(
        narrow.join(" "),
        "Next: Done — every piece is in Rust; 831 real-input runs agree with the C; written to \
         ~/cmark-rust"
    );
    // A long folder: cut in the middle.
    let long = line.replace(
        "~/cmark-rust",
        "~/code/projects/markdown/parsers/cmark-rust",
    );
    let cut = drawn(&long, 54);
    show(
        "finished line at 80 columns, a long folder",
        &cut.join("\n"),
    );
    assert_eq!(cut.len(), 2, "{cut:#?}");
    let all = cut.join(" ");
    assert!(all.contains('…') && all.ends_with("mark-rust"), "{all}");
    assert!(!all.contains("cargo alone"), "{all}");
    // The rule itself, on a width.
    let fits = |w: usize| move |l: &str| l.chars().count() <= w;
    assert_eq!(crate::app::finished_line_in(&line, fits(200)), line);
    assert_eq!(
        crate::app::finished_line_in(&line, fits(100)),
        "Done — every piece is in Rust; 831 real-input runs agree with the C; written to \
         ~/cmark-rust"
    );
}

/// Every piece in Rust and checked: the tool row leads only to the finish
/// — the real-inputs check when one is to run, then the write — never to
/// the features file or speed, which keep their own rows (the cold walk of
/// 2026-12-15). Written and up to date: the finish line, an end, on the
/// tool row and the Program row; Space says it. Changed since: Space
/// writes it again.
#[test]
fn the_finish_comes_before_features_and_speed() {
    let no_features = |root: &Path| {
        std::fs::remove_dir_all(root.join("migration/features")).unwrap();
    };
    // The real inputs not run yet; no features file; speed not set up.
    let root = crate::testutil::scratch_target_without_features("targets/zopfli", "prog-order");
    accept_start(&root);
    let mut app = crate::app::tests::app_of_path(&root);
    all_in_rust(&mut app);
    app.speed.group = crate::speed::Group::NoFile;
    let next = app.next_step().unwrap();
    assert_eq!(next.text, crate::inputs::CHECK_NEXT);
    assert_eq!(next.action, Some(Action::Act(Act::CheckInputs)));
    // The real inputs agree: the write.
    let mut app = finished("prog-order-write", no_features);
    app.speed.group = crate::speed::Group::NoFile;
    let next = app.next_step().unwrap();
    assert_eq!(next.text, "Write the Rust program to a folder");
    assert_eq!(next.action, Some(Action::Act(Act::WriteProgram)));
    // Written, nothing newer: the finish line, with no "press Space".
    let mut app = finished("prog-order-done", |root| {
        no_features(root);
        write_marker(&beside(root), "zopfli_bin");
        write_record(root, &beside(root), "zopfli_bin", false, 0);
    });
    app.speed.group = crate::speed::Group::NoFile;
    let name = beside(&app.config.target)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let finish = format!("Done ✓ — your program is in Rust, in ~/{name}");
    let next = app.next_step().unwrap();
    assert_eq!(next.text, finish);
    assert_eq!(next.action, None);
    for sel in [Selection::Project, Selection::RustProgram] {
        app.select(sel.clone());
        let screen = text(&render(&mut app, 80, 30));
        show(
            &format!("the finish line on {sel:?}, at 80 columns"),
            &screen,
        );
        let all = view_words(&screen);
        assert!(all.contains(&format!("Next: {finish}")), "{screen}");
        assert!(!all.contains("press Space"), "{screen}");
        assert!(!all.contains("All 8 steps done ✓ Next: Write"), "{screen}");
        key(&mut app, ' ');
        assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
        assert_eq!(
            app.notice.as_ref().map(|n| n.text.as_str()),
            Some(finish.as_str())
        );
        app.notice = None;
    }
    // The Program row's menu still writes it again, and recommends nothing.
    app.select(Selection::RustProgram);
    app.open_menu();
    let screen = text(&render(&mut app, 80, 30));
    show(
        "the Program row's menu once written, at 80 columns",
        &screen,
    );
    assert!(
        screen.contains("Write the Rust program to a folder"),
        "{screen}"
    );
    assert!(!screen.contains("recommended"), "{screen}");
    app.mode = Mode::Normal;
    // Changed since: written again, Space opening the dialog.
    let mut app = finished("prog-order-changed", |root| {
        write_marker(&beside(root), "zopfli_bin");
        write_record(root, &beside(root), "zopfli_bin", true, 0);
    });
    let next = app.next_step().unwrap();
    assert_eq!(
        next.text,
        "Write the Rust program again — 1 piece changed since it was written"
    );
    app.select(Selection::Project);
    key(&mut app, ' ');
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
}

/// A copy of a project brings the original's record of its write: written
/// before this computer adopted the copy, it is not this project's write,
/// and the cockpit reads no write from it (so the card names no folder of
/// the original's); written again here, after the adoption, it is (the
/// cold walk of 2026-12-15).
#[test]
fn a_write_recorded_before_the_adoption_is_not_this_projects() {
    harness_core::adopt::testing::adoption_file();
    let root = std::env::temp_dir().join(format!(
        "harness-tui-prog-elsewhere-{:010}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    crate::testutil::copy(&crate::testutil::repo().join("targets/zopfli"), &root);
    let root = root.canonicalize().unwrap();
    accept_start(&root);
    let original = root.with_file_name("cjson-original-rust");
    write_record(&root, &original, "cjson-demo", false, 0);
    // The person adopts the copy after the record was written.
    std::thread::sleep(std::time::Duration::from_millis(20));
    harness_core::adopt::adopt(&root).unwrap();
    let ctx = harness_core::config::TargetContext::open(&root, None).unwrap();
    assert!(
        ex::record_state(&ctx).is_some(),
        "the copied record is there"
    );
    assert!(crate::rust_program::written_elsewhere(&ctx));
    assert!(crate::rust_program::read(&ctx).written.is_none());
    let app = crate::app::tests::app_of_path(&root);
    let card = crate::explain::explain(&app, &Selection::RustProgram).card;
    let all = card.join(" ");
    assert!(!all.contains("cjson-original-rust"), "{card:#?}");
    assert!(!all.contains("cjson-demo"), "{card:#?}");
    // Written here, after the adoption: this project's write.
    std::thread::sleep(std::time::Duration::from_millis(20));
    write_record(&root, &original, "cjson-demo", false, 0);
    let record = ex::record_path(&harness_core::ledger::Ledger::of(&ctx));
    harness_core::adopt::made_here(&root, &record).unwrap();
    assert!(!crate::rust_program::written_elsewhere(&ctx));
    assert!(crate::rust_program::read(&ctx).written.is_some());
    let _ = std::fs::remove_dir_all(&root);
}
