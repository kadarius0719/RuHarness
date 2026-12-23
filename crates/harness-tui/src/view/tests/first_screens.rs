//! The first screens (passes 1 and 2 of the 2026-10-18 critique): Help's
//! short first page, the Next step on every view, the tree's three sections,
//! a piece that needs attention, and the scan's words.

use super::*;

/// The tool's Next step recommends the first piece in the plan's
/// execution order, not in the file's (docs/BEYOND-LEAVES-DESIGN.md
/// §5): with u-lz77 (which calls u-cache and u-hash) listed first, the
/// leaf u-cache is still the one to open.
#[test]
fn the_next_piece_is_the_first_in_execution_order() {
    let mut app = app_of("targets/zopfli", "next-order");
    let i = app
        .snapshot
        .units
        .iter()
        .position(|u| u.unit.id == "u-lz77")
        .unwrap();
    let unit = app.snapshot.units.remove(i);
    app.snapshot.units.insert(0, unit);
    let info = app.files.units.remove(i);
    app.files.units.insert(0, info);
    assert_eq!(app.snapshot.units[0].unit.id, "u-lz77");
    let next = app.next_step().expect("a Next step");
    assert!(next.text.starts_with("Open u-cache, "), "{}", next.text);
    let order: Vec<&str> = app
        .snapshot
        .execution_order()
        .into_iter()
        .map(|i| app.snapshot.units[i].unit.id.as_str())
        .collect();
    let at = |id: &str| order.iter().position(|o| *o == id).unwrap();
    assert!(
        at("u-cache") < at("u-lz77") && at("u-hash") < at("u-lz77"),
        "{order:?}"
    );
}

/// Pass 1 of the 2026-10-18 critique, then §9.8: Help opens on one
/// screen, the map; ↓ opens the rest, ↑ at its top goes back.
#[test]
fn help_opens_on_a_short_first_page() {
    let mut app = app("helppage");
    key(&mut app, '?');
    let screen = text(&render(&mut app, 120, 40));
    assert!(screen.contains("Where things are"), "{screen}");
    assert!(screen.contains("↓ more"), "{screen}");
    assert!(!screen.contains("Mouse:"), "the manual waits: {screen}");
    assert!(!screen.contains("a m e E r R x d v"), "{screen}");
    key(&mut app, 'j');
    let screen = text(&render(&mut app, 120, 60));
    assert!(screen.contains("Mouse: on"), "{screen}");
    assert!(screen.contains("a m e E r R x d v"), "{screen}");
    key(&mut app, 'k');
    let screen = text(&render(&mut app, 120, 40));
    assert!(
        screen.contains("Where things are"),
        "back on the first page: {screen}"
    );
}

/// Pass 1 of the 2026-10-18 critique: the project's View, a unit's View
/// and the needs-attention list each say what to do next; the menus
/// open on it; the root's counts are words; the details say what will
/// appear before anything ran.
#[test]
fn every_view_says_its_next_step() {
    // u-lib's plan status says pending while its verdict is green: it
    // needs attention (the words of each cause: files.rs's tests).
    let mut app = app("nextviews");
    let plan = app.config.target.join("migration/plan.toml");
    let text_of = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(
        &plan,
        text_of.replace("status = \"verified\"", "status = \"pending\""),
    )
    .unwrap();
    assert!(app.reload(true));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains(
            "Next: u-lib needs attention: its record and its last check disagree — Re-check \
                 with the judge — press Space"
        ),
        "{screen}"
    );
    assert!(
        screen.contains("· its one piece that can move is not in Rust yet · 1 needs attention "),
        "the title's counts in words: {screen}"
    );
    assert!(screen.contains("Needs attention:"), "{screen}");
    assert!(
        screen.contains("    its record and its last check disagree — Re-check with the judge"),
        "cause and action per item: {screen}"
    );
    // The project's menu: the jump to the unit first, with its reason.
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    assert_eq!(m.items[0].label, "Open piece u-lib");
    assert_eq!(
        m.reason.as_deref(),
        Some("u-lib needs attention: its record and its last check disagree")
    );
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains(
            "↳ recommended: u-lib needs attention: its record and its last check disagree"
        ),
        "{screen}"
    );
    // The unit's View: one state word, its Next step; its menu opens on
    // Re-check with the judge.
    app.mode = Mode::Normal;
    app.select(Selection::Unit("u-lib".into()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("Next: Its record and its last check disagree — Re-check with the judge"),
        "{screen}"
    );
    assert!(!screen.contains("· status"), "one state word: {screen}");
    app.open_menu();
    let Mode::Menu(m) = &app.mode else {
        panic!("a menu")
    };
    assert_eq!(m.items[0].label, "Re-check with the judge");
    assert_eq!(m.focus, 0);
    // The details before any command.
    app.mode = Mode::Details { scroll: 0 };
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains(NOTHING_RAN), "{screen}");
    assert!(!screen.contains("no command yet"), "{screen}");
}

/// Pass 2 of the 2026-10-18 critique, the tree: Units, Features and
/// Speed come before the source folder, which starts folded once the
/// project has units — so a 30-row terminal shows all three headings,
/// at 80 columns and wider.
#[test]
fn thirty_rows_show_the_three_section_headings() {
    for width in [80, 150] {
        let mut app = app_of("targets/zopfli", &format!("heads{width}"));
        let buffer = render(&mut app, width, 30);
        let screen = text(&buffer);
        let tree: Vec<&str> = screen
            .lines()
            .map(|l| l.split("││").next().unwrap_or(l))
            .collect();
        let row = |needle: &str| {
            tree.iter()
                .position(|l| l.contains(needle))
                .unwrap_or_else(|| panic!("{needle} is not on screen at {width}×30:\n{screen}"))
        };
        let (units, features, speed, src) = (
            row("▾ Pieces (11)"),
            row("Features (7)"),
            row("Speed"),
            row("▸ src/"),
        );
        assert!(
            units < features && features < speed && speed < src,
            "{screen}"
        );
        // The units' rows, and the folder summing up their marks.
        assert!(screen.contains("◇ u-c"), "{screen}");
        // (At 80 columns a long count gives way to the name, as on
        // every row.)
        if width == 150 {
            // The pieces in it that can move, as the title counts.
            assert!(tree[src].contains("✓1/10"), "{screen}");
        }
        assert!(
            !screen.contains("cache.c"),
            "the folder is folded: {screen}"
        );
        if width == 80 {
            golden("first-80x30.txt", &app, &buffer);
        }
    }
    // A short terminal folds the features group first, never a heading.
    let mut app = app_of("targets/zopfli", "heads20");
    let screen = text(&render(&mut app, 80, 24));
    for needle in ["Pieces (11)", "▸ Features (7)", "Speed", "▸ src/"] {
        assert!(screen.contains(needle), "{needle}:\n{screen}");
    }
    // A jump to a file opens its folder; the needs-attention list jumps
    // to the unit's row (its one place).
    let mut app = app_of("targets/zopfli", "headsjump");
    app.select(Selection::File("src/zopfli/cache.c".into()));
    render(&mut app, 80, 30);
    assert!(app.cursor().is_some(), "the file's row is shown");
    assert!(app.expansion.is_open(&Selection::Dir("src".into())));
}

/// Pass 2, a unit's View: its state and Next step, then what it is in
/// words — its functions and their sizes, its files, its Rust, which
/// features run it, its attempts — and only then its code, under a
/// folded heading that → or Enter opens.
#[test]
fn a_unit_that_needs_attention_has_one_state_and_the_tree_words_are_glossed() {
    // A verdict that came with the folder: adopted after it was made.
    harness_core::adopt::testing::adoption_file();
    let tmp = crate::testutil::TmpDir::new("one-state");
    let target = tmp.0.join("case");
    crate::testutil::copy(
        &crate::testutil::repo().join(crate::testutil::READ_SCALEFACTORS),
        &target,
    );
    std::thread::sleep(std::time::Duration::from_millis(20));
    harness_core::adopt::adopt(&target).unwrap();
    let target = target.canonicalize().unwrap();
    let mut app = crate::app::tests::app_of_path(&target);
    let id = app.snapshot.units[0].unit.id.clone();
    app.select(Selection::Unit(id.clone()));
    let screen = text(&render(&mut app, 160, 40));
    // One state, with its cause, first.
    assert!(
        screen.contains(&format!(
            "⚠ {id} needs attention: its last check was not made in this folder on this computer"
        )),
        "{screen}"
    );
    // The judge's words under it, as its last verdict — never beside
    // it as a second state.
    assert!(
        screen.contains("The judge's last check: green, but not made in this folder on this computer · its Rust "),
        "{screen}"
    );
    assert!(!screen.contains("· verdict green"), "{screen}");
    // One casing for the attempts' outcomes.
    assert!(!screen.contains("GREEN,"), "{screen}");
    // The tool's count says what is true (fix 5 of the newcomer walk):
    // in Rust, not checked here — not "none in Rust" beside "needs
    // attention".
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("1 in Rust — none checked on this computer yet"),
        "{screen}"
    );
    assert!(!screen.contains("1 needs attention"), "{screen}");
    assert_eq!(crate::explain::not_checked_here(&app), 1);
    app.select(Selection::Unit(id.clone()));
    // The crate and an attempt say what their tree words mean.
    app.select(Selection::Crate(id.clone()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains("This is the piece's Rust in use now"),
        "{screen}"
    );
    let attempt = app.snapshot.units[0].attempts[0].record.clone();
    app.select(Selection::Attempt(id.clone(), attempt.id.clone()));
    let screen = text(&render(&mut app, 160, 40));
    assert!(
        screen.contains(&format!(
            "A try is one go at this piece's Rust; {}: {}.",
            attempt.outcome,
            outcome_gloss(&attempt.outcome)
        )),
        "{screen}"
    );
    assert_eq!(outcome_gloss("truncated"), crate::app::CUT_SHORT_WORDS);
}

/// New files are listed with their own words; what to do is said once,
/// under the list (finding 15 of the newcomer's ten minutes).
#[test]
fn the_scan_is_named_once_under_the_new_files() {
    let mut app = crate::app::tests::app("scan-once");
    for n in 0..3 {
        std::fs::write(
            app.config.target.join(format!("test_case/src/new{n}.c")),
            "int f(void) { return 0; }\n",
        )
        .unwrap();
    }
    assert!(app.reload(true));
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 160, 40));
    assert!(screen.contains("New (not scanned yet):"), "{screen}");
    // Once in the Next step, once under the list — never per file.
    assert_eq!(screen.matches("Scan the project").count(), 2, "{screen}");
    assert!(
        screen.contains("Scan the project to read them."),
        "{screen}"
    );
}

/// One scanned file is said in the singular.
#[test]
fn one_file_scanned_is_said_in_the_singular() {
    use crate::testutil::{file_list_tool, LZG_TOOL};
    let dir = file_list_tool("view-one-file");
    let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
    let mut app = App::new(
        crate::app::Config {
            target: dir.0.clone(),
            tool: Some(LZG_TOOL.into()),
            harness: Some(PathBuf::from(crate::app::tests::HARNESS)),
            allow_unsandboxed: false,
            layout: LayoutMode::Auto,
            providers: vec!["external".into()],
        },
        read,
    );
    app.snapshot.facts_state = Some(crate::model::FactsState {
        files: 1,
        stale: 0,
        stale_paths: Vec::new(),
    });
    let mut links = Vec::new();
    let said: String = summary(&app, 120, &mut links)
        .iter()
        .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
        .collect();
    assert!(said.contains("1 file scanned"), "{said}");
    assert!(!said.contains("1 files"), "{said}");
}
