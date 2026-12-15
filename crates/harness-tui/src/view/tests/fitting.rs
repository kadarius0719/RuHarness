//! Nothing is cut in the middle of a word, and a name outlives its state
//! (the owner's rule, 2026-12-15, from the cold walks on cJSON, liblzg and
//! cmark): the lines and rows those walks found cut, drawn at 80, 100 and
//! 120 columns. Set `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::project::{cockpit, project};
use super::*;
use crate::project::tests::{map_text, write_map};
use std::path::Path;

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// `line` (its words, the frame's `│` and blanks trimmed) is `whole`, or a
/// start of it that ends after a whole word with `…`.
fn whole_or_cut_after_a_word(line: &str, whole: &str) {
    let line = line.trim_matches(|c: char| c == '│' || c == ' ');
    if line == whole {
        return;
    }
    let kept = line
        .strip_suffix('…')
        .unwrap_or_else(|| panic!("{line:?}: neither whole nor cut with … ({whole:?})"));
    assert!(
        whole.starts_with(kept),
        "{line:?} is not a start of {whole:?}"
    );
    let next = whole[kept.len()..].chars().next();
    assert!(
        matches!(next, Some(' ' | ',' | ':' | ';' | '·' | '—')),
        "{line:?} ends inside a word of {whole:?}"
    );
}

/// The left pane's part of a screen row.
fn left(row: &str) -> String {
    row.split('│').nth(1).unwrap_or_default().to_string()
}

/// A program row of the left pane keeps `mark id` whole and its state is
/// one of `states` (whole, short) or gone; nothing in it is cut.
fn row_keeps_its_name(screen: &str, mark_id: &str, states: &[&str]) {
    let row = screen
        .lines()
        .map(left)
        .find(|l| {
            l.trim_start()
                .trim_start_matches(['▸', '▾'])
                .trim_start()
                .starts_with(mark_id)
        })
        .unwrap_or_else(|| panic!("no row {mark_id:?}:\n{screen}"));
    assert!(!row.contains('…'), "{row:?}\n{screen}");
    let state = row
        .trim()
        .trim_start_matches(['▸', '▾'])
        .trim_start()
        .strip_prefix(mark_id)
        .unwrap_or_default()
        .trim();
    assert!(
        state.is_empty() || states.contains(&state),
        "{mark_id}: {state:?} is not one of {states:?}\n{screen}"
    );
}

/// Tool `id` accepted, its whole-program check on with no flags.
fn accepted(root: &Path, id: &str, file: &str) {
    std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
    std::fs::write(root.join(file), "int main(void) { return 0; }\n").unwrap();
    let dir = harness_core::config::tool_dir(root, id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("harness.toml"),
        format!(
            "schema_version = 2\n[target]\nname = \"run\"\nfiles = [\n\
             {{ path = \"{file}\", include_dirs = [] }},\n]\n\
             configuration = {{ name = \"make\", from = \"stated\", flags = [] }}\n\
             [oracle.whole_program]\nargs = []\n"
        ),
    )
    .unwrap();
}

/// The Project view right after an accept: the step line, the program
/// rows and the status line at 80, 100 and 120 columns.
#[test]
fn the_project_views_lines_and_rows_fit_without_a_cut_word() {
    let (_tmp, root) = project("fit-lines");
    write_map(
        &root,
        &map_text("stated", false).replace("\"t-lzg\"", "\"t-benchmark\""),
    );
    accepted(&root, "t-unlzg", "tools/unlzg.c");
    let mut app = cockpit(&root);
    app.select(Selection::Program("t-unlzg".into()));
    app.last = Some(
        "Accept t-unlzg — done (1 s): its whole-program check is on, the program run with its \
         input file alone; c for details"
            .into(),
    );
    let step = "Map, Configure and Accept program ✓ · then: scan, plan, and each piece";
    let long = "Map ✓ · Configure ✓ · Accept program ✓ · then: scan, plan, and each piece";
    for w in [80u16, 100, 120] {
        let screen = text(&render(&mut app, w, 24));
        show(
            &format!("the Project view after an accept, {w} columns"),
            &screen,
        );
        let rows: Vec<&str> = screen.lines().collect();
        // The step line: whole, its tail dropped, or cut after a word.
        let view = rows[1].rsplit('│').nth(1).unwrap_or_default().trim_end();
        if view != "Map, Configure and Accept program ✓" && view != long {
            whole_or_cut_after_a_word(view, step);
        }
        assert!(
            !view.ends_with("pi") && !view.ends_with("pla"),
            "{w}: {view}"
        );
        // The rows: each id whole, its state whole, short, or gone.
        row_keeps_its_name(&screen, "✓ t-unlzg", &["not scanned yet", "not scanned"]);
        row_keeps_its_name(&screen, "✓ t-benchmark", &["links"]);
        // The status line keeps its outcome and its way to the details.
        let status = rows
            .iter()
            .find(|l| l.contains("Ready. Last: Accept t-unlzg — done (1 s)"))
            .unwrap_or_else(|| panic!("{w}: no status line\n{screen}"));
        let lead = status.trim().trim_end_matches("[Details c]").trim_end();
        assert!(lead.ends_with("; c for details"), "{w}: {status}");
        let said = lead.trim_end_matches("; c for details");
        whole_or_cut_after_a_word(
            said,
            "Ready. Last: Accept t-unlzg — done (1 s): its whole-program check is on, the \
             program run with its input file alone",
        );
    }
    // A held program's row: the id whole, its state short.
    let (_tmp2, root2) = project("fit-held");
    write_map(
        &root2,
        &map_text("stated", false).replace("\"t-unlzg\"", "\"t-benchmark\""),
    );
    let mut held2 = cockpit(&root2);
    held2.select(Selection::Program("t-benchmark".into()));
    for w in [80u16, 100, 120] {
        let screen = text(&render(&mut held2, w, 24));
        show(&format!("a held program's row, {w} columns"), &screen);
        row_keeps_its_name(&screen, "⚠ t-benchmark", &["needs a decision", "decide"]);
    }
    let screen = text(&render(&mut held2, 80, 24));
    assert!(
        screen
            .lines()
            .map(left)
            .any(|l| l.split_whitespace().collect::<Vec<_>>().join(" ") == "⚠ t-benchmark decide"),
        "{screen}"
    );
}

/// A tool's screen: the View's title keeps the project, the tool and a
/// count; the tree's header keeps the tool's name; the file rows keep
/// their names, the state short or gone — at 80, 100 and 120 columns.
#[test]
fn the_tools_title_header_and_file_rows_fit() {
    let mut app = app_of("targets/zopfli", "fit-tool");
    app.config.tool = Some("t-src-main".into());
    app.select(Selection::Project);
    let name = display::line(&node_name(&app, &Selection::Project));
    for w in [80u16, 100, 120] {
        let screen = text(&render(&mut app, w, 30));
        show(&format!("a tool's screen, {w} columns"), &screen);
        let top = screen.lines().next().unwrap_or_default();
        let title = top
            .split('┌')
            .nth(2)
            .unwrap_or_default()
            .trim_end_matches('┐')
            .trim_matches('─')
            .trim();
        let forms = view_title_forms(&app);
        let whole: Vec<String> = forms.iter().map(|f| f.trim().to_string()).collect();
        assert!(
            whole.contains(&title.to_string()) || {
                whole_or_cut_after_a_word(title, &name);
                true
            },
            "{w}: {title:?} not one of {whole:?}"
        );
        // The count, never a sentence cut in a word.
        assert!(
            !title.ends_with(" y") && !title.ends_with(" non"),
            "{w}: {title}"
        );
    }
    let forms = view_title_forms(&app);
    assert_eq!(forms.len(), 3, "{forms:?}");
    assert!(forms[1].ends_with(" · 1/10 in Rust "), "{forms:?}");
    // The tree's header row: the tool's name whole, the counts short or
    // gone, never the name cut to keep them.
    let row = app
        .rows
        .iter()
        .find(|r| matches!(&r.kind, RowKind::Node(Selection::Project)))
        .cloned()
        .unwrap();
    app.config.target = PathBuf::from("/p/cmark");
    for (width, want) in [
        (40, "▾ cmark · tool t-src-main          ✓1/10"),
        (31, "▾ cmark · tool t-src-main ✓1/10"),
        (30, "▾ cmark · tool t-src-main"),
        (22, "▾ cmark · t-src-main"),
        (14, "▾ t-src-main"),
    ] {
        let line: String = tree_row(&app, &row, width)
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(line.trim_end(), want, "{width}");
    }
    // The file rows: `cJSON.c no test program` at 80 columns, as zopfli's.
    let forms = ["no test program".to_string(), "no test".to_string()];
    for (room, want) in [
        (24, ("cJSON.c", "no test program")),
        (18, ("cJSON.c", "no test")),
        (12, ("cJSON.c", "")),
        (5, ("cJ….c", "")),
    ] {
        let (name, _, state) = fit::name_and_state("cJSON.c", &forms, room, false, |w| {
            fit::name_cut("cJSON.c", w)
        });
        assert_eq!((name.as_str(), state.as_str()), want, "{room}");
    }
    app.select(Selection::File("src/zopfli/blocksplitter.c".into()));
    for w in [80u16, 100, 120] {
        let screen = text(&render(&mut app, w, 40));
        show(&format!("a tool's file rows, {w} columns"), &screen);
        row_keeps_its_name(&screen, "◇ cache.c", &["no test program", "no test"]);
        // A name wider than its row: cut in the middle, its ending kept.
        if w == 80 {
            assert!(screen.contains("◇ blocks…ter.c│"), "{screen}");
        }
    }
}
