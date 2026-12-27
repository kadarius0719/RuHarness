//! The real-inputs check that ran the program one way only (a real
//! project: one way instead of 25, and the row read "all agree"): the row
//! says `one way`, its card says that all runs agreed, the one way, and —
//! when the person has stated no features — that this is why and what to
//! do; its Next line leads to the Features row's own step; the status line
//! after such a check says no more than the row. Several ways still read
//! `all agree`. Drawn at 80 columns; set `RUHARNESS_SHOW_DRAWINGS=1` to
//! print the drawings.

use crate::app::tests::{app_of, app_of_without_features, code, key};
use crate::app::{Act, App, Focus, Mode};
use crate::inputs::{OneWay, ONE_WAY_WORD};
use crate::spawn::ChildMsg;
use crate::tree::Selection;
use crate::view::tests::inputs::{day, one_way_features, with_report};
use crate::view::tests::{render, runs, text};
use harness_core::inputs_check::Shape;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// zopfli without the person's features, its check run one way (`-c`),
/// every run agreeing.
fn no_features(tag: &str) -> App {
    with_report(&app_of_without_features("targets/zopfli", tag), |_| {})
}

/// zopfli with features that run the program one way only, the report run
/// that way.
fn with_features_one_way(tag: &str) -> App {
    let app = app_of("targets/zopfli", tag);
    one_way_features(&app.config.target);
    with_report(&app, |_| {})
}

/// zopfli's own features file, as the repository holds it.
fn zopfli_features() -> Vec<u8> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../targets/zopfli/migration/features/features.toml");
    std::fs::read(path).unwrap()
}

/// zopfli, the report run two ways (no features on disk now, so nothing
/// says more ways are described).
fn two_ways(tag: &str) -> App {
    with_report(&app_of_without_features("targets/zopfli", tag), |r| {
        r.shapes.push(Shape {
            args: vec!["--zlib".into(), "-c".into(), "{input}".into()],
            stdout: "pipe".into(),
            stdin: None,
            files: Vec::new(),
            from: vec!["compress/zlib".into()],
            env: Default::default(),
            one_result: None,
            counts: None,
        });
        r.counts.runs = 1662;
        r.counts.identical = 1662;
    })
}

/// The screen at 80 columns with the tree on the Project row.
fn tree_at_80(app: &mut App) -> String {
    app.select(Selection::Project);
    text(&render(app, 80, 40))
}

/// The Inputs row's line of the tree.
fn row_line(screen: &str) -> String {
    screen
        .lines()
        .find(|l| l.contains("Inputs —"))
        .unwrap_or_else(|| panic!("no Inputs row:\n{screen}"))
        .to_string()
}

/// The screen at 80 columns with the Inputs row's View shown.
fn view_at_80(app: &mut App) -> String {
    app.select(Selection::Inputs);
    app.focus = Focus::View;
    text(&render(app, 80, 40))
}

/// The View pane's lines (right of the tree).
fn view_lines(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter_map(|l| l.split("││").nth(1))
        .map(|l| l.trim_end_matches('│').trim_end().to_string())
        .collect()
}

/// Joined, single-spaced.
fn joined(lines: &[String]) -> String {
    lines
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The foreground of the run holding `words` on the screen's buffer.
fn colour_of(app: &mut App, words: &str) -> Option<Color> {
    app.select(Selection::Inputs);
    app.focus = Focus::View;
    let buffer = render(app, 80, 40);
    (0..buffer.area.height).find_map(|y| {
        runs(&buffer, y)
            .into_iter()
            .find(|r| r.text.contains(words))
            .map(|r| r.fg)
    })
}

/// The Inputs row's card (`i`) at 80 columns.
fn card_at_80(app: &mut App) -> String {
    app.select(Selection::Inputs);
    app.focus = crate::app::Focus::Files;
    key(app, 'i');
    let screen = text(&render(app, 80, 50));
    code(app, KeyCode::Esc);
    screen
}

/// The chat on and answering (as the Propose tests set it).
fn chat_on(app: &mut App) {
    crate::app::propose::tests::with_chat(app);
}

/// No features stated: the row reads `one way`, the View says that all runs
/// agreed, the one way, why and what to do, in its first lines; the Next
/// line leads to the Features row.
#[test]
fn one_way_for_want_of_features() {
    let mut app = no_features("oneway-nofeat");
    let read = &app.snapshot.inputs;
    assert_eq!(read.one_way(), Some(OneWay::NoFeatures));
    assert_eq!(read.word(), ONE_WAY_WORD);
    assert_eq!(read.label(), "Inputs — one way");
    assert!(read.label().chars().count() <= 19);
    assert_eq!(read.state_words(), "831 runs agree, run one way only");
    let screen = tree_at_80(&mut app);
    show("tree, one way for want of features", &screen);
    let line = row_line(&screen);
    assert!(line.contains("Inputs — one way"), "{line}");
    assert!(!line.contains("all agree"), "{line}");

    let screen = view_at_80(&mut app);
    show("View, one way for want of features", &screen);
    assert!(screen.contains(" Real inputs · one way "), "{screen}");
    let lines = view_lines(&screen);
    let all = joined(&lines);
    assert!(
        all.contains(
            "Next: Checked one way only — state your features to check more ways — press Space"
        ),
        "{all}"
    );
    let last = format!(
        "831 runs: 831 files, 3 of them the judge's own samples, in 1 form, all \
         agree ({}); the pieces' Rust is the same since. ",
        day(&app)
    );
    let after = all.split(&last).nth(1).unwrap_or_else(|| panic!("{all}"));
    assert!(
        after.starts_with(
            "But the program was run one way only, with -c. That is because you have stated no \
             features yet: a feature that runs the program on a file can add a way. To add ways, \
             state your features on the Features row: Space goes there."
        ),
        "{after}"
    );
    // The one way is said once, not listed again.
    assert!(!all.contains("Ways it was run:"), "{all}");
    // Colour: the agreement good, the one way the colour of a row that
    // wants a look.
    let good = colour_of(&mut app, "831 runs: 831 files").unwrap();
    let one = colour_of(&mut app, "But the program was run").unwrap();
    assert_ne!(good, Color::Reset);
    assert_ne!(one, Color::Reset);
    assert_ne!(one, good);
    for w in ["inputs check", "features.toml", "scenario", "shape"] {
        assert!(!all.contains(w), "{w}: {all}");
    }

    // The row's card (`i`): its Now line says the same.
    let screen = card_at_80(&mut app);
    show("card (i), one way for want of features", &screen);
    let words = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains("Now 831 runs agree, run one way only."),
        "{screen}"
    );
}

/// With the chat off, Space goes to the Features row and does its step:
/// Write your features file (its dialog).
#[test]
fn with_the_chat_off_space_writes_the_features_file() {
    let mut app = no_features("oneway-chatoff");
    let next = app.advice(&Selection::Inputs).unwrap();
    assert_eq!(next.at, Some(Selection::Features));
    app.select(Selection::Inputs);
    key(&mut app, ' ');
    assert_eq!(app.selection, Selection::Features);
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    let screen = text(&render(&mut app, 80, 40));
    show("Space, chat off: the Features row's step", &screen);
    assert!(screen.contains("features"), "{screen}");
}

/// With the chat on, Space goes to the Features row and does its step:
/// the choice, Propose features first.
#[test]
fn with_the_chat_on_space_offers_propose_features() {
    let mut app = no_features("oneway-chaton");
    chat_on(&mut app);
    app.select(Selection::Inputs);
    key(&mut app, ' ');
    assert_eq!(app.selection, Selection::Features);
    let Mode::Menu(m) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    let first = m
        .items
        .iter()
        .find(|i| i.greyed.is_none())
        .map(|i| i.label.clone());
    assert_eq!(first.as_deref(), Some("Propose features — ask in chat"));
    let screen = text(&render(&mut app, 80, 40));
    show("Space, chat on: the Features row's choice", &screen);
}

/// Features stated, and one way all the same: said, with no reason and no
/// way out of its own; the Next line is the tool's, as for all agree.
#[test]
fn one_way_as_set_up_says_only_that() {
    let mut app = with_features_one_way("oneway-chosen");
    assert_eq!(app.snapshot.inputs.one_way(), Some(OneWay::AsSetUp));
    let line = row_line(&tree_at_80(&mut app));
    assert!(line.contains("Inputs — one way"), "{line}");
    let screen = view_at_80(&mut app);
    show("View, one way as set up", &screen);
    let all = joined(&view_lines(&screen));
    assert!(
        all.contains(&format!(
            "in 1 form, all agree ({}); the pieces' Rust is the same since. But the program was \
             run one way only, with -c.",
            day(&app)
        )),
        "{all}"
    );
    assert!(!all.contains("stated no features"), "{all}");
    assert!(!all.contains("state your features"), "{all}");
    // The Next line is the tool's (its features were just changed, so
    // mapping them comes first), never the row's own.
    let tool = app.next_step().unwrap().text;
    assert!(all.contains(&format!("Next: {tool}")), "{all}");
    assert!(!all.contains("check the real inputs again"), "{all}");
    assert_eq!(
        colour_of(&mut app, "But the program was run"),
        Some(Color::Reset)
    );
}

/// Several ways: the row and the card as they were.
#[test]
fn several_ways_still_read_all_agree() {
    let mut app = two_ways("oneway-two");
    assert_eq!(app.snapshot.inputs.one_way(), None);
    let line = row_line(&tree_at_80(&mut app));
    assert!(line.contains("Inputs — all agree"), "{line}");
    let screen = view_at_80(&mut app);
    show("View, two ways", &screen);
    let all = joined(&view_lines(&screen));
    assert!(
        all.contains(&format!(
            "1,662 runs: 831 files, 3 of them the judge's own samples, in 2 forms, \
             all agree ({}); the pieces' Rust is the same since.",
            day(&app)
        )),
        "{all}"
    );
    assert!(all.contains("Ways it was run: -c --zlib -c"), "{all}");
    assert!(!all.contains("one way only"), "{all}");
    // One way, but more left out past the most a check runs: not one way.
    let app = with_report(&app_of("targets/zopfli", "oneway-leftout"), |r| {
        r.shapes_left_out = 3
    });
    assert_eq!(app.snapshot.inputs.one_way(), None);
    assert_eq!(app.snapshot.inputs.word(), "all agree");
}

/// The status line after a check that ran one way says so, never more
/// than the row; after one that ran two ways, as before.
#[test]
fn the_status_line_says_no_more_than_the_row() {
    for (app, want) in [
        (
            no_features("oneway-status"),
            "Check on real inputs — 831 runs agree, run one way only",
        ),
        (
            two_ways("oneway-status-two"),
            "Check on real inputs — 831 runs agree (",
        ),
    ] {
        let mut app = app;
        let pending = app.act_argv(Act::CheckInputs, None, None, None).unwrap();
        app.on_spawned(&pending);
        app.on_child_msg(ChildMsg::event(crate::events::parse_line(
            r#"{"k":"inputs-check","runs":831,"identical":831,"identical_both_error":0,"skipped":0,"different":0,"linked":true,"path":"x"}"#,
        )));
        app.on_child_exit(ExitStatus::from_raw(0));
        app.load_now();
        let last = app.last.clone().unwrap_or_default();
        assert!(last.starts_with(want), "{last}");
        let screen = text(&render(&mut app, 80, 30));
        show("status line after the check", &screen);
        // Read once more (`g`): said once.
        app.reload(true);
        let again = app.last.clone().unwrap_or_default();
        assert_eq!(
            again.matches("one way").count(),
            last.matches("one way").count()
        );
    }
}

/// The finished tool's line after a check that ran the program one way
/// only says so, as the row does (a fact, never more than the row); a
/// check run several ways keeps its words. The line drawn at 80 columns
/// (the View's 54).
#[test]
fn the_finished_line_says_the_one_way() {
    let app = no_features("oneway-finished");
    assert!(app.snapshot.inputs.one_way().is_some());
    let words = app.inputs_done_words().unwrap();
    assert_eq!(
        words,
        "831 real-input runs agree with the C, run one way only"
    );
    let line = crate::app::finished_line(crate::app::ALL_IN_RUST_WORDS, Some(&words), None);
    let next = crate::next::Advice {
        text: line,
        ..Default::default()
    };
    let rows: Vec<String> = crate::view::next_rows(&app, &next, 54)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    show(
        "the finished line after a one-way check, 80 columns",
        &rows.join("\n"),
    );
    assert!(
        rows.join(" ")
            .contains("831 real-input runs agree with the C, run one way only"),
        "{rows:#?}"
    );
    // Run several ways: as before.
    let wide = two_ways("oneway-finished-two");
    assert_eq!(
        wide.inputs_done_words().unwrap(),
        "1,662 real-input runs agree with the C"
    );
}

/// Features stated after a check that ran the program one way: once the
/// features on disk describe more ways than the check ran, the row reads
/// `more ways` in the colour of a row that wants a look (never failing),
/// its card and the Next line say the fact, then the step, and Space opens
/// the check's own dialog. Run every way they describe, it reads all agree
/// again. Drawn at 80 columns.
#[test]
fn features_stated_after_a_one_way_check_ask_for_the_check_again() {
    let app = no_features("oneway-then-features");
    assert_eq!(app.snapshot.inputs.one_way(), Some(OneWay::NoFeatures));
    // The person states their features: zopfli's own file.
    let ledger = harness_core::ledger::Ledger::new(&app.config.target);
    let path = harness_core::features::features_path(&ledger);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, zopfli_features()).unwrap();
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    let read = &app.snapshot.inputs;
    assert_eq!(read.row(), crate::inputs::Row::MoreWays);
    assert_eq!(read.one_way(), None);
    let n = read.more_ways.unwrap();
    assert!(n > 1, "{n}");
    let next = format!(
        "checked one way; your features now describe {n} ways — check the real inputs again"
    );
    let screen = tree_at_80(&mut app);
    show("tree, features stated after a one-way check", &screen);
    assert!(row_line(&screen).contains("Inputs — more ways"), "{screen}");
    // Its state's words in the colour of a row that wants a look (the
    // row not selected, so drawn in its own colours).
    let buffer = render(&mut app, 80, 40);
    let colour = (0..buffer.area.height).find_map(|y| {
        runs(&buffer, y)
            .into_iter()
            .find(|r| r.text.contains("more ways"))
            .map(|r| r.fg)
    });
    let attention = crate::theme::style(crate::theme::Role::Attention).fg;
    assert_eq!(colour, Some(attention.unwrap_or(Color::Reset)));
    assert_ne!(
        colour,
        crate::theme::style(crate::theme::Role::Bad).fg,
        "never the failing colour"
    );
    let screen = view_at_80(&mut app);
    show("View, features stated after a one-way check", &screen);
    let all = joined(&view_lines(&screen));
    assert!(
        all.contains(&format!("Next: C{} — press Space", &next[1..])),
        "{all}"
    );
    assert!(
        all.contains(&format!(
            "But your features now describe {n} ways, and that check ran the program one way: \
             check the real inputs again to run those too."
        )),
        "{all}"
    );
    // The card (`i`) says the state in its own words.
    let screen = card_at_80(&mut app);
    show("card (i), features stated after a one-way check", &screen);
    let words = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains(&format!(
            "Now checked one way; your features now describe {n} ways."
        )),
        "{screen}"
    );
    // The Next line is the row's; Space runs the check (its dialog).
    let advice = app.inputs_advice();
    assert_eq!(advice.text, next);
    assert_eq!(
        advice.action,
        Some(crate::menu::Action::Act(Act::CheckInputs))
    );
    app.select(Selection::Inputs);
    app.focus = Focus::Files;
    key(&mut app, ' ');
    assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.mode);
    code(&mut app, KeyCode::Esc);
    // Checked every way they describe: all agree again.
    let app = with_report(&app, |_| {});
    assert_eq!(app.snapshot.inputs.row(), crate::inputs::Row::Agree);
    assert_eq!(app.snapshot.inputs.more_ways, None);
}

/// A way that gives the file on standard input is a way of its own: the list
/// of ways names each, and features that change only that ask for the check
/// again.
#[test]
fn a_way_on_standard_input_is_a_way_of_its_own() {
    let state = |app: &App, stdins: &[&str]| {
        let mut text = String::from(
            "schema_version = 1\n[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n",
        );
        for stdin in stdins {
            text.push_str(&format!(
                "[[scenario]]\nfeature = \"gzip\"\nid = \"{stdin}\"\nargs = [\"-c\"]\n\
                 input = \"sample:text\"\nstdin = \"{stdin}\"\n"
            ));
        }
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        std::fs::write(harness_core::features::features_path(&ledger), text).unwrap();
        crate::app::tests::app_of_path(&app.config.target)
    };
    let app = state(&app_of("targets/zopfli", "inputs-stdin"), &["file", "pipe"]);
    let mut app = with_report(&app, |_| {});
    assert_eq!(app.snapshot.inputs.row(), crate::inputs::Row::Agree);
    let screen = view_at_80(&mut app);
    show("ways on standard input", &screen);
    let words = joined(&view_lines(&screen));
    assert!(
        words.contains(
            "Ways it was run: -c -c (standard input from a file) -c (standard input from a pipe)"
        ),
        "{screen}"
    );
    // Run with the file alone; the features then say a pipe instead.
    let app = with_report(&state(&app, &["file"]), |_| {});
    assert_eq!(app.snapshot.inputs.more_ways, None);
    let app = state(&app, &["pipe"]);
    assert_eq!(app.snapshot.inputs.row(), crate::inputs::Row::MoreWays);
    assert_eq!(app.snapshot.inputs.more_ways, Some(2));
}

/// A way with a file beside the input is one of its own, too. Once that file
/// holds something else the check is to be run again, and the words say what
/// changed: no piece's Rust did.
#[test]
fn a_file_beside_the_inputs_makes_a_way_and_makes_it_old() {
    let base = app_of("targets/zopfli", "inputs-files");
    let root = base.config.target.clone();
    let ledger = harness_core::ledger::Ledger::new(&root);
    std::fs::create_dir_all(root.join("tests")).unwrap();
    let dict = root.join("tests/small.dict");
    std::fs::write(&dict, "one").unwrap();
    let text = "schema_version = 1\n[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n\
                [[scenario]]\nfeature = \"gzip\"\nid = \"dict\"\nargs = [\"-c\", \"{input}\"]\n\
                input = \"sample:text\"\n";
    let state = |files: &str| {
        let path = harness_core::features::features_path(&ledger);
        std::fs::write(path, format!("{text}{files}")).unwrap();
        crate::app::tests::app_of_path(&root)
    };
    let with = "files = [\"tests/small.dict\"]\n";
    // Checked without: the features then describe a way more.
    let app = with_report(&state(""), |_| {});
    assert_eq!(app.snapshot.inputs.more_ways, None);
    let app = state(with);
    assert_eq!(app.snapshot.inputs.row(), crate::inputs::Row::MoreWays);
    // Checked with it.
    let mut app = with_report(&app, |_| {});
    assert_eq!(app.snapshot.inputs.row(), crate::inputs::Row::Agree);
    let words = joined(&view_lines(&view_at_80(&mut app)));
    assert!(
        words.contains("Ways it was run: -c -c (with tests/small.dict in its folder)"),
        "{words}"
    );
    std::fs::write(&dict, "two").unwrap();
    let mut app = state(with);
    assert_eq!(app.snapshot.inputs.row(), crate::inputs::Row::RunAgain);
    assert_eq!(
        app.snapshot.inputs.state_words(),
        format!(
            "its last result ({}) is from before 1 file to stand beside the inputs changed",
            day(&app)
        )
    );
    let words = joined(&view_lines(&view_at_80(&mut app)));
    assert!(
        words.contains("is from before 1 file to stand beside the inputs changed. Check the"),
        "{words}"
    );
    assert!(!words.contains("Rust changed"), "{words}");
}

/// A way whose file is missing is listed apart from those that were run, and
/// counted as none of them.
#[test]
fn a_way_whose_file_is_missing_is_not_shown_as_run() {
    let base = app_of("targets/zopfli", "inputs-file-gone");
    let root = base.config.target.clone();
    let ledger = harness_core::ledger::Ledger::new(&root);
    let state = |ids: &[&str]| {
        let mut text = String::from(
            "schema_version = 1\n[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n",
        );
        for id in ids {
            text.push_str(&format!(
                "[[scenario]]\nfeature = \"gzip\"\nid = \"{id}\"\nargs = [\"-c\", \"{{input}}\"]\n\
                 input = \"sample:text\"\nfiles = [\"tests/{id}.dict\"]\n"
            ));
        }
        std::fs::write(harness_core::features::features_path(&ledger), text).unwrap();
        crate::app::tests::app_of_path(&root)
    };
    let skipped = |r: &mut harness_core::inputs_check::Report| {
        r.counts.runs = 1662;
        r.counts.identical = 831;
        r.counts.skipped.insert("file-unusable".into(), 831);
    };
    // The one way that was run is all there was.
    let mut app = with_report(&state(&["gone"]), skipped);
    assert_eq!(
        app.snapshot.inputs.one_way(),
        Some(crate::inputs::OneWay::AsSetUp)
    );
    let words = joined(&view_lines(&view_at_80(&mut app)));
    for said in [
        "1,662 runs: 831 files, 3 of them the judge's own samples, in 2 forms, 1 of \
         them not run, 831 agree, 831 could not be compared (",
        "But the program was run one way only, with -c.",
        "831 skipped: a file to stand beside the input could not be used.",
    ] {
        assert!(words.contains(said), "{said}\n{words}");
    }
    // Two were run, and one more is listed for what it is.
    let mut app = with_report(&state(&["gone"]), |r| {
        skipped(r);
        r.shapes.push(Shape {
            args: vec!["-c".into(), "-v".into(), "{input}".into()],
            files: Vec::new(),
            ..r.shapes[0].clone()
        });
    });
    let words = joined(&view_lines(&view_at_80(&mut app)));
    assert!(
        words.contains(
            "Ways it was run: -c -c -v Not run, for a file beside the input that could not be \
             used: -c (with tests/gone.dict in its folder)"
        ),
        "{words}"
    );
    // The features describe a way more: what was run is counted the same.
    let app = state(&["gone", "more"]);
    assert_eq!(
        app.snapshot.inputs.more_ways_words().as_deref(),
        Some("checked 2 ways; your features now describe 3 ways")
    );
}
