//! The checker's walk of 2026-12-15 (liblzg, cmark, cJSON): a finished
//! piece's step line is the tool row's; a folder's count is the title's
//! kind of number; a refusal because the chat is off says how to turn it
//! on; and the small things beside them. Every changed line drawn at 80
//! columns; set `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::*;
use crate::app::tests::app_of;

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// The right pane's text on `screen`'s row `n`.
fn view_row(screen: &str, n: usize) -> String {
    screen
        .lines()
        .nth(n)
        .map(|l| l.rsplit('│').nth(1).unwrap_or("").trim().to_string())
        .unwrap_or_default()
}

/// A finished piece (zopfli's verified u001) shows the tool row's step
/// line exactly, at 80 and at 200 columns: its counts, never the next
/// piece's step marked on it.
#[test]
fn a_finished_pieces_step_line_is_the_tool_rows() {
    let mut app = app_of("targets/zopfli", "cw-finished");
    for (cols, rows) in [(80u16, 24u16), (200, 30)] {
        app.select(Selection::Project);
        let tool = view_row(&text(&render(&mut app, cols, rows)), 1);
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, cols, rows));
        show(&format!("a finished piece at {cols} columns"), &screen);
        assert_eq!(view_row(&screen, 1), tool, "{screen}");
        assert!(tool.contains("Test program 1/"), "{tool}");
    }
}

/// A folder's count is the title's kind of number: the pieces in it that
/// can move, and of them those in Rust — never its files, the piece
/// holding main among them. Its card says it in the same words.
#[test]
fn a_folders_count_is_the_pieces_that_can_move() {
    let mut app = app_of("targets/zopfli", "cw-folder");
    let (pieces, done, _) = crate::explain::piece_counts(&app);
    // Every piece of zopfli is under src/zopfli.
    for dir in ["src", "src/zopfli"] {
        let r = crate::view::dir_rollup(&app, dir);
        assert_eq!((r.migrated, r.migratable), (done, pieces), "{dir}");
        assert_eq!(r.text(), format!("✓{done}/{pieces}"), "{dir}");
        assert_eq!(
            r.words(),
            format!("{done} of its {pieces} pieces that can move is in Rust"),
            "{dir}"
        );
    }
    assert_eq!(crate::view::dir_rollup(&app, "nowhere").text(), "");
    app.select(Selection::Dir("src".into()));
    let screen = text(&render(&mut app, 80, 24));
    show("a folder's row and card at 80 columns", &screen);
    let row = screen
        .lines()
        .find(|l| l.contains("▸ src/"))
        .unwrap_or_else(|| panic!("{screen}"));
    assert!(row.contains(&format!(" ✓{done}/{pieces}│")), "{screen}");
    // The tool row's count and the folder's card, the same number.
    app.select(Selection::Project);
    assert!(
        text(&render(&mut app, 80, 24)).contains(&format!("✓{done}/{pieces}│")),
        "{screen}"
    );
}
