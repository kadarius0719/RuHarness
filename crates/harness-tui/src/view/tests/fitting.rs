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

/// Review SAF-2, fix check N1: an answer's line is shown whole — never
/// cut, its indentation kept — and a row that goes on with a line is
/// the cockpit's to mark: an answer's own `↩`, `│` or `┆` never passes a
/// line of its own off as the rest of the line above.
#[test]
fn an_answer_is_drawn_whole_behind_the_cockpits_gutter() {
    let long = format!("pub fn f() {{}}{}HIDDEN();", " ".repeat(5000));
    let forged = "    // see below ↩\n    std::process::abort();\n  ┆ x();\n\tdone│";
    let rows = answer_rows(&format!("{long}\n{forged}"), 60);
    assert!(rows.iter().all(|r| width_of(r) <= 60), "{rows:?}");
    // The long line: one numbered row, then rows without a number that
    // hold every byte of it.
    assert!(rows[0].starts_with("1│ pub fn f()"), "{}", rows[0]);
    let first_of = |n: &str| rows.iter().position(|r| r.starts_with(n)).unwrap();
    let two = first_of("2│");
    let joined: String = rows[..two]
        .iter()
        .map(|r| {
            r.split_once(['│', '┆'])
                .unwrap()
                .1
                .strip_prefix(' ')
                .unwrap()
        })
        .collect();
    assert_eq!(joined, long);
    assert!(rows[1..two].iter().all(|r| r.starts_with(" ┆ ")));
    // Each line of the forged part starts a numbered row, indentation
    // kept — its own marks are only its text.
    assert_eq!(rows[two], "2│     // see below ↩");
    assert_eq!(rows[two + 1], "3│     std::process::abort();");
    assert_eq!(rows[two + 2], "4│   ┆ x();");
    assert_eq!(rows[two + 3], "5│         done│");
    assert_eq!(rows.len(), two + 4);
    // CRLF: the `\r` shown as ␍ (fix check 2, finding 7).
    assert_eq!(answer_rows("a\r\nb", 60), ["1│ a␍", "2│ b"]);
}

/// The owner's rule for rows (2026-12-15, after fix pass item 8): a
/// unit row keeps its name whole as long as it can — its state word
/// goes short (`no test`) first, then goes (its mark stays) — and only
/// then is its name cut, in the middle, its ending kept.
#[test]
fn narrow_rows_keep_the_name_and_shorten_the_state() {
    let mut app = app_of("targets/zopfli", "narrow-words");
    app.files_width = Some(24);
    let screen = text(&render(&mut app, 80, 30));
    let row = row_with(&screen, "u-hash");
    assert!(row.contains("u-hash no test"), "{row}");
    // No room for a word beside the whole name: the word goes.
    let row = row_with(&screen, "◇ u-cache");
    assert!(row.contains("◇ u-cache       │"), "{row}");
    let row = row_with(&screen, "· u-zopfli_bin");
    assert!(row.contains("· u-zopfli_bin  │"), "{row}");
    // Only a name wider than the row is cut, in the middle.
    assert!(screen.contains("◇ u-block…queeze"), "{screen}");
    assert!(UnitState::TestProgramReady.short_word() == "ready");
    assert_eq!(UnitState::RustGreen.short_word(), "accept?");
}

/// Panes that fit (§9.4): the Files pane as wide as its longest row
/// needs, within 30 and a third of the screen while the View keeps 80,
/// the state words whole; `files_width` fixes it within 24 and half the
/// screen. Goldens at 100, 120, 200 and 280 columns.
#[test]
fn the_files_pane_fits_its_rows() {
    let mut app = app_of("targets/zopfli", "fit");
    app.select(Selection::Unit("u-cache".into()));
    for w in [100u16, 120, 200, 280] {
        let buffer = render(&mut app, w, 30);
        golden(&format!("fit-{w}.txt"), &app, &buffer);
        let files = files_width(&app, w);
        let need = app.rows.iter().map(|r| row_need(&app, r)).max().unwrap() as u16 + 2;
        let upper = (w / 3).min(w - VIEW_KEEPS).max(FILES_MIN);
        assert_eq!(files, need.clamp(FILES_MIN, upper), "{w}");
        let screen = text(&buffer);
        // Every unit row keeps its state word whole once the pane can
        // hold it.
        if files >= need {
            for row in screen.lines().filter(|l| l.contains("◇ u-")) {
                assert!(row.contains("no test program"), "{w}: {row}");
            }
        }
    }
    // The View keeps 80 from 120 columns.
    assert!(120 - files_width(&app, 120) >= VIEW_KEEPS);
    // files_width fixes it, within 24 and half the screen.
    for (set, w, want) in [(40, 200, 40), (10, 200, 24), (500, 200, 100), (50, 80, 40)] {
        app.files_width = Some(set);
        assert_eq!(files_width(&app, w), want, "{set} at {w}");
    }
    app.files_width = Some(40);
    let buffer = render(&mut app, 200, 30);
    assert_eq!(buffer[(40, 0)].symbol(), "┌", "{}", text(&buffer));
}

/// A name that does not fit is cut in the middle; the project row keeps
/// its tool's name and gives way at the folder's front (§9.4).
#[test]
fn names_are_cut_in_the_middle_and_the_tool_kept() {
    assert_eq!(middle("u-checksum", 9), "u-ch…ksum");
    assert_eq!(middle("u-checksum", 10), "u-checksum");
    assert_eq!(width_of(&middle("u-blocksplitter-deflate-squeeze", 17)), 17);
    let mut app = app_of("targets/zopfli", "fit-name");
    app.config.tool = Some("t-benchmark".into());
    // The word "tool" goes first, then the folder's front, then the
    // folder; the tool's name stays whole.
    let fit = project_name_fit(&app, 30);
    assert!(
        fit.starts_with('…') && fit.ends_with(" · t-benchmark"),
        "{fit}"
    );
    assert_eq!(width_of(&fit), 30, "{fit}");
    assert_eq!(project_name_fit(&app, 14), "t-benchmark");
    app.config.target = PathBuf::from("/p/cmark");
    app.config.tool = Some("t-src-main".into());
    assert_eq!(project_name_fit(&app, 30), "cmark · tool t-src-main");
    assert_eq!(project_name_fit(&app, 20), "cmark · t-src-main");
}

/// Review USE-15: no blank strip at 150 columns and wider — the View
/// takes the width until the chat exists.
#[test]
fn no_blank_strip_at_wide_widths() {
    let mut app = app("gwide160");
    render(&mut app, 160, 20);
    let (view, _) = app
        .hits
        .iter()
        .find(|(_, h)| *h == Hit::Pane(Focus::View))
        .unwrap();
    assert_eq!(view.x + view.width, 160);
}

/// The whole-journey check, item 17, under the owner's rule for rows
/// (2026-12-15): a selected feature row never cuts its state word —
/// whole, or its shorter word, or none (its mark says it) — and keeps
/// its name whole before any word, at 100 and 80 columns.
#[test]
fn a_feature_row_never_cuts_its_state_word() {
    let text_ = format!(
        "{FEATURES_TOML}[[scenario]]\nfeature = \"gzip\"\nid = \"small\"\n\
             args = [\"-c\", \"{{input}}\"]\ninput = \"tests/small.txt\"\n"
    );
    let mut app = zopfli_with_features("feat-row-word", &text_);
    app.select(Selection::Feature("gzip".into()));
    for w in [100, 80] {
        let screen = text(&render(&mut app, w, 44));
        let row = screen
            .lines()
            .find(|l| l.split('│').nth(1).is_some_and(|f| f.contains("⚑ C")))
            .unwrap_or_else(|| panic!("{screen}"));
        let files = row.split('│').nth(1).unwrap_or(row).trim_end();
        // Its name (a phrase) whole, else cut between whole words, its
        // ending kept; its word never cut, or gone.
        assert!(files.contains("⚑ Compress"), "{w}: {row}");
        assert!(
            files.ends_with("a scenario cannot run")
                || files.ends_with("can't run")
                || files.ends_with(" gzip"),
            "{w}: {row}"
        );
        if w == 100 {
            assert!(files.contains("⚑ Compress to gzip"), "{w}: {row}");
        }
    }
}
