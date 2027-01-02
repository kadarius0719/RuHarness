//! The map behind `?` and the menu's line (docs/COCKPIT-WRAPPER-DESIGN.md
//! §9.8, points 2 and 4): the map on a tool's screen and on the Project
//! view, at 80×24 and at the narrow width; the line under a menu for a
//! normal item, a greyed one and a picker's; every act and every item with
//! a line.

use super::*;
use crate::menu::{about, Action};

/// The screen's text with `?` open at `w`×`h`.
fn map_screen(app: &mut App, w: u16, h: u16) -> String {
    app.mode = Mode::Help { scroll: 0 };
    text(&render(app, w, h))
}

/// The map on a tool's screen: one screen at 80×24, every kind of row with
/// the tool's own names, the four marks and the keys; `↓` the long page,
/// which keeps the theme and `files_width`.
#[test]
fn the_map_on_a_tools_screen() {
    let mut app = app("map-tool");
    let screen = map_screen(&mut app, 80, 24);
    for want in [
        "Where things are",
        "The left pane lists your project; the middle pane shows the row you are on.",
        "Space  does the next step (a menu when the step is a choice)",
        "The judge: the harness's own checks that the Rust behaves like the C.",
        "Enter  shows everything you can do with the row you are on",
        "Keys",
        "Rows",
        "Marks   ↓ more: all marks",
        "  Pieces ",
        "the parts of its C; each moves to Rust by itself",
        "    u-lib ",
        "a piece: its test program, its Rust, its speed",
        "      Rust",
        "the Rust it uses now, beside the C it replaces",
        "one try at its Rust: accept, compare or go back to it",
        "Features",
        "Speed",
        "folders and files",
        "✓ done",
        "✓? accept it",
        "◐ tried",
        "↑↓   move   Tab  other pane   i  what is this row   L  what happened",
        "Esc  back   ?    this map     q  quit",
        "↓ more",
    ] {
        assert!(screen.contains(want), "{want}\n{screen}");
    }
    // The tool's own name on its row's line, and the whole map in sight.
    let tool = node_name(&app, &Selection::Project);
    assert!(screen.contains(&tool), "{tool}\n{screen}");
    assert!(
        screen.contains("⊘ set aside"),
        "the last line in sight:\n{screen}"
    );
    assert!(!screen.contains("↓ more below"), "one screen:\n{screen}");
    let rows = help_map_page(&app, 76, 20);
    assert!(
        rows.len() <= 20,
        "{} rows at 80×24 (the judge's line and two lines of marks, fixes 21 and 22; \
         the three groups' headings, as built (e))",
        rows.len()
    );
    // ↓: the long page, with the theme and files_width.
    key(&mut app, 'j');
    let screen = text(&render(&mut app, 120, 40));
    assert!(screen.contains("files_width = 40"), "{screen}");
    assert!(screen.contains("theme: "), "{screen}");
}

/// The map at 54 columns: every line whole, each kind's words under its
/// name, nothing cut.
#[test]
fn the_map_reads_at_the_narrow_width() {
    let app = app("map-narrow");
    let rows: Vec<String> = help_map_page(&app, 50, 60)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    for r in &rows {
        assert!(width_of(r) <= 50, "{r:?}\n{rows:#?}");
    }
    let flat = rows.join("\n");
    assert!(flat.contains("  Pieces\n    the parts of its C;"), "{flat}");
    for m in &TOOL_MARKS[..PIECE_MARKS] {
        let (g, w) = m.split_once(' ').unwrap();
        assert!(
            rows.iter().any(|r| r.contains(g) && r.contains(w)),
            "{m}\n{flat}"
        );
    }
    let mut app = app;
    let screen = map_screen(&mut app, 54, 60);
    assert!(screen.contains("Where things are"), "{screen}");
    assert!(
        screen.contains("a piece: its test program, its Rust,"),
        "{screen}"
    );
}

/// The map on the Project view: its rows with the map's names, its marks;
/// the states and what mapping does move to the long page.
#[test]
fn the_map_on_the_project_view() {
    let (_tmp, root) = super::project::project("map-project");
    let mut app = super::project::cockpit(&root);
    super::project::guessed_map(&root);
    app.reload_project();
    let screen = map_screen(&mut app, 80, 24);
    for want in [
        "Where things are",
        "The left pane lists what your project builds; the right pane shows the row",
        "Map the project     finds the programs your project builds",
        "Programs",
        "Libraries",
        "⚠ needs a decision",
        "✓ links  ⚠ needs a decision  ✗ did not compile  · not a tool",
        "q  quit",
        "What the list shows",
        "Marks",
    ] {
        assert!(screen.contains(want), "{want}\n{screen}");
    }
    assert!(!screen.contains("What the states mean"), "{screen}");
    let narrow: Vec<String> = help_map_page(&app, 50, 60)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert!(narrow.iter().all(|r| width_of(r) <= 50), "{narrow:#?}");
    key(&mut app, 'j');
    let screen = text(&render(&mut app, 120, 40));
    assert!(screen.contains("What the states mean"), "{screen}");
}

/// The line under a menu: a normal item says what it does; a greyed one
/// its reason; a picker's item its own.
#[test]
fn a_menus_line_says_what_the_item_does() {
    let mut app = app("menu-line");
    app.select(Selection::Unit("u-lib".into()));
    app.open_menu();
    let Mode::Menu(m) = &mut app.mode else {
        panic!("{:?}", app.mode)
    };
    let at = m
        .items
        .iter()
        .position(|i| i.label == "Re-check with the judge" && i.greyed.is_none())
        .expect("Re-check offered");
    m.focus = at;
    let screen = text(&render(&mut app, 120, 40));
    assert!(screen.contains(Act::Verify.about()), "{screen}");
    // A greyed item: its reason.
    app.running = true;
    app.open_menu();
    let Mode::Menu(m) = &mut app.mode else {
        panic!()
    };
    let at = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
    m.focus = at;
    let it = m.items[at].clone();
    // What it does, then why it cannot run now (fix 18 of the newcomer
    // walk).
    let line = menu_line(&it).unwrap();
    let about = it.about.trim_end_matches('.');
    assert_eq!(
        line,
        format!("{about}. Not now: {}", it.greyed.clone().unwrap())
    );
    app.running = false;
    // A picker's item: the budget's.
    let mut app = crate::app::tests::app("menu-line-picker");
    app.open_budget_picker();
    let Mode::Menu(m) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    let shown = m.items[m.focus].clone();
    assert!(matches!(shown.action, Action::Budget(_)), "{shown:?}");
    let screen = text(&render(&mut app, 120, 40));
    assert!(screen.contains(&shown.about), "{screen}");
}

/// Every act, every kind of item and every item of every menu the Space
/// walk reaches has a line: at most 76 characters, no command names.
#[test]
fn no_act_or_item_lacks_a_line() {
    let ok = |line: &str, what: &str| {
        assert!(!line.is_empty(), "{what}: no line");
        assert!(
            line.chars().count() <= 76,
            "{what}: {} characters: {line}",
            line.chars().count()
        );
        for cmd in ["harness ", "--", "perf ", "verify", "promote", "migrate "] {
            assert!(
                !line.to_lowercase().contains(cmd),
                "{what}: {cmd:?} in {line}"
            );
        }
        assert_eq!(super::words::banned_word(line), None, "{what}: {line}");
    };
    for act in Act::ALL {
        ok(act.about(), &format!("{act:?}"));
    }
    let side = crate::speed::SideKey::AsItStands;
    for (action, label) in [
        (Action::Open, "Open"),
        (Action::Fold, "Fold"),
        (Action::Fold, "Unfold"),
        (Action::Reread, "Re-read the project"),
        (Action::OpenUnit("u".into()), "Open piece u"),
        (Action::ChooseAttempt("u".into()), "Choose a try to accept…"),
        (
            Action::ChooseAttempt("u".into()),
            "Accept its try a-1 (opens it first)",
        ),
        (
            Action::ChooseAttempt("u".into()),
            "Go back to a-1 (opens it first)",
        ),
        (Action::ShowChecks, "Show the checks"),
        (Action::Compare, "Compare with the accepted try"),
        (Action::HandEdit, "Hand edit"),
        (Action::Modify, "Modify with a note"),
        (Action::ContinueKept, "Continue my kept hand edit (u)"),
        (Action::DiscardKept, "Discard my kept hand edit"),
        (Action::Cancel, "Cancel the running command"),
        (Action::Migrate, "Migrate — ask in chat"),
        (Action::GenDriver, "Make the test program — ask in chat"),
        (Action::AskChat, "Ask a question — ask in chat"),
        (
            Action::AskInChat { build: true },
            "Ask for a proposal — ask in chat",
        ),
        (
            Action::AskInChat { build: false },
            "Ask for advice — ask in chat",
        ),
        (Action::CheckChat, "Check the chat's connection…"),
        (Action::EditFeatures, "Write your features file (in nano)"),
        (Action::EditFeatures, "Continue my features draft"),
        (Action::DiscardFeaturesDraft, "Discard my features draft"),
        (Action::EditWorkloads, "Write your workloads file (in nano)"),
        (Action::EditWorkloads, "Continue my workloads draft"),
        (Action::DiscardWorkloadsDraft, "Discard my workloads draft"),
        (
            Action::CompareOutputs(side, "w".into()),
            "Compare the outputs (w)",
        ),
        (Action::Project(crate::project::Act::Map), "Map the project"),
        (Action::Project(crate::project::Act::Ask), "Ask"),
        (Action::Project(crate::project::Act::Accept), "Accept"),
        (
            Action::AcceptProgram {
                id: "t".into(),
                run_name: false,
            },
            "Accept this program",
        ),
        (
            Action::AcceptProgram {
                id: "t".into(),
                run_name: true,
            },
            "Accept it under a run name of your own…",
        ),
        (
            Action::Keep(Box::new(crate::app::accept::tests::a_row("src/a.c"))),
            "1  src/a.c",
        ),
        (Action::OpenTool("t".into()), "Open tool t"),
        (Action::BackToProject, "Back to the project view"),
        (
            Action::WriteBuildConfig,
            "Write the build configuration (in nano)",
        ),
        (Action::WriteBuildConfig, "Say how the project is built…"),
        (Action::RunWith("t".into()), "Say how t is run…"),
        (
            Action::WriteBuildConfig,
            "Continue my build configuration draft",
        ),
        (
            Action::DiscardBuildConfigDraft,
            "Discard my build configuration draft",
        ),
        (Action::Adopt, "Adopt this folder…"),
        (Action::Explain, "What is this?"),
        (
            Action::Propose { workloads: false },
            "Propose features — ask in chat",
        ),
        (
            Action::Propose { workloads: true },
            "Propose a workload — ask in chat",
        ),
        (
            Action::EditFromProposal { workloads: false },
            "Edit from the chat's proposal…",
        ),
        (
            Action::FixFile { workloads: false },
            "Fix the features file — ask in chat",
        ),
        (Action::BudgetPicker, "Set the speed budget…"),
        (Action::Budget(Some(10)), "10 %"),
        (Action::Budget(None), "No budget"),
        (Action::ExplainBudget, "What is this?"),
        (Action::MakeFaster, "Make it faster — ask in chat"),
        (Action::Act(Act::Accept), "Accept a-1"),
        (
            Action::Act(Act::Accept),
            "Accept a-1 in place of the Rust in use",
        ),
        (Action::Act(Act::Accept), "Go back to a-1"),
        (Action::Act(Act::Measure), "Measure this piece's speed"),
    ] {
        ok(&about(&action, label), label);
    }
    // Every item of every menu the walk reaches.
    let mut seen = 0;
    super::space::each_fixture("line-walk", |app, label| {
        for sel in super::space::rows_of(app) {
            app.select(sel.clone());
            for it in app.menu_items() {
                seen += 1;
                ok(&it.about, &format!("{label} {sel:?} {}", it.label));
            }
        }
    });
    super::space::each_project_screen("line-walk", |app, label| {
        for sel in super::space::project_rows(app) {
            app.select(sel.clone());
            for it in app.project_menu_items() {
                seen += 1;
                ok(&it.about, &format!("{label} {sel:?} {}", it.label));
            }
        }
    });
    assert!(seen > 1000, "{seen} items");
}

/// Fix 21 of the newcomer walk: the map's legend names every mark a
/// tool's tree can draw — every piece state, every feature state, every
/// file state, a try's marks — each with a word or two, in three rows of
/// aligned columns on a 160-column screen.
#[test]
fn the_maps_legend_names_every_mark_the_tree_draws() {
    use crate::featmap::FeatureState as F;
    use crate::files::{Busy, Cause, Origin, UnitState as U};
    let units = [
        U::Blocked,
        U::Busy(Busy::Writing),
        U::Attention(Cause::StaleVerdict),
        U::Failing,
        U::Migrated(Origin::Pipeline),
        U::OriginUnknown,
        U::Waiting,
        U::ChatAnswering,
        U::MovesLast,
        U::NoTestPossible,
        U::RustGreen,
        U::RustTried,
        U::TestProgramReady,
        U::TestProgramStale,
        U::NoTestProgram,
    ];
    let features = [
        F::Failing,
        F::ScenarioCannotRun,
        F::NeedsRecheck,
        F::NotMapped,
        F::MapOutOfDate,
        F::MapIncomplete,
        F::ReachesNoUnit,
        F::AllMigrated,
        F::HoldsSoFar { rust: 1, of: 2 },
        F::AllC,
        F::SeeUnits,
    ];
    let mut glyphs: Vec<&str> = units.iter().map(U::glyph).collect();
    glyphs.extend(features.iter().map(F::glyph));
    // A file's own states, and a try's marks (✓ green, ◐ waiting, ✗).
    glyphs.extend(["?", "!", "+", "·", "–", "○", crate::files::NOT_IN_TOOL]);
    glyphs.extend(["✓", "◐", "✗"]);
    let legend: Vec<&str> = TOOL_MARKS
        .iter()
        .map(|m| m.split(' ').next().unwrap_or_default())
        .collect();
    for g in glyphs {
        assert!(legend.contains(&g), "{g} is not in the map's legend");
    }
    // Each with a word or two.
    for m in TOOL_MARKS {
        let words = m.split(' ').count() - 1;
        assert!((1..=3).contains(&words), "{m}");
    }
    // The map as wide as a 160-column screen draws it: the rows under
    // its Marks heading, three in aligned columns (two, packed, before as
    // built (e)); each mark on one of them with its words.
    let app = app("map-legend");
    let rows: Vec<String> = help_map_page(&app, usize::from(MAP_WIDE) - 2, 60)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    let at = rows.iter().position(|r| r == "Marks").unwrap();
    let legend = &rows[at + 1..];
    assert!(legend.len() <= 3, "{rows:#?}");
    for m in TOOL_MARKS {
        let (g, w) = m.split_once(' ').unwrap();
        let cut = |r: &String| {
            r.split(&format!("{g} "))
                .skip(1)
                .any(|after| after.trim_start().starts_with(w))
        };
        assert!(legend.iter().any(cut), "{m}\n{legend:#?}");
    }
}
