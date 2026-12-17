//! The real-inputs check that ran the program one way only (a real
//! project: one way instead of 25, and the row read "all agree"): the row
//! says `one way`, its card says every file agreed, the one way, and —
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
use crate::view::tests::inputs::with_report;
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

/// zopfli with its features, the report run one way all the same.
fn with_features_one_way(tag: &str) -> App {
    with_report(&app_of("targets/zopfli", tag), |_| {})
}

/// zopfli, the report run two ways.
fn two_ways(tag: &str) -> App {
    with_report(&app_of("targets/zopfli", tag), |r| {
        r.shapes.push(Shape {
            args: vec!["--zlib".into(), "-c".into(), "{input}".into()],
            stdout: "pipe".into(),
            from: vec!["compress/zlib".into()],
            one_output: None,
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

/// No features stated: the row reads `one way`, the View says every file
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
    // Its first lines after the time of the check.
    let after = all.split("831 runs (831 inputs, 1 way). ").nth(1).unwrap();
    assert!(
        after.starts_with(
            "The Rust program and the C program agree on every file. But the program was run \
             one way only, with -c. That is because you have stated no features yet: each \
             feature that runs the program on a file adds a way, and every file is then run \
             each way. To add ways, state your features on the Features row: Space goes there."
        ),
        "{after}"
    );
    // The one way is said once, not listed again.
    assert!(!all.contains("Ways it was run:"), "{all}");
    assert!(!all.contains("agree on every one"), "{all}");
    // Colour: the agreement good, the one way the colour of a row that
    // wants a look.
    let good = colour_of(&mut app, "The Rust program and the C").unwrap();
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
        all.contains(
            "The Rust program and the C program agree on every file. But the program was run \
             one way only, with -c."
        ),
        "{all}"
    );
    assert!(!all.contains("stated no features"), "{all}");
    assert!(!all.contains("state your features"), "{all}");
    assert!(all.contains("Next: Open u-cache, "), "{all}");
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
    assert!(all.contains("1,662 runs (831 inputs, 2 ways)."), "{all}");
    assert!(
        all.contains("The Rust program and the C program agree on every one."),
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
/// check run several ways keeps its words. Drawn at 80 columns.
#[test]
fn the_finished_line_says_the_one_way() {
    let mut app = super::space::finished("oneway-finished");
    assert!(app.snapshot.inputs.one_way().is_some());
    let next = app.next_step().unwrap();
    assert!(next.is_done(), "{next:?}");
    assert!(
        next.text
            .ends_with("; 831 real-input runs agree with the C, run one way only"),
        "{next:?}"
    );
    app.select(Selection::Project);
    let screen = text(&render(&mut app, 80, 30));
    show(
        "the finished tool after a one-way check, 80 columns",
        &screen,
    );
    let all = joined(&view_lines(&screen));
    assert!(
        all.contains("831 real-input runs agree with the C, run one way only"),
        "{screen}"
    );
    let mut wide = super::space::finished("oneway-finished-two");
    wide = with_report(&wide, |r| {
        r.shapes.push(Shape {
            args: vec!["--zlib".into(), "-c".into(), "{input}".into()],
            stdout: "pipe".into(),
            from: vec!["compress/zlib".into()],
            one_output: None,
        });
    });
    super::space::only_u001(&mut wide);
    let next = wide.next_step().unwrap();
    assert!(
        next.text
            .ends_with("; 831 real-input runs agree with the C"),
        "{next:?}"
    );
}
