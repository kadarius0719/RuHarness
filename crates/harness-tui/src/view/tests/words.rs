//! One word per thing (docs/COCKPIT-WRAPPER-DESIGN.md §9.8, point 3): the
//! harness's own names never reach a person's screen. Every on-screen
//! string source the suite can render — each row's menu (its labels and
//! greyed reasons), its Next line and its card, on every fixture and state
//! the Space walk builds, the Project view's rows, and both Help pages — is
//! scanned for the words a newcomer cannot read.

use super::space::{each_fixture, each_project_screen, project_rows, rows_of};
use super::*;

/// The words that never reach the screen: the harness's own names for a
/// piece's Rust, the judge's record, a question for a model, the records
/// folder, a piece, a try changed with a note, and the judge's file.
pub(super) const BANNED: &[&str] = &[
    "crate",
    "verdict",
    "hand-off",
    "ledger",
    "unit",
    "steered",
    "oracle-latest",
];

/// The sentences allowed to hold one: the Help's line that maps the
/// screen's words to the commands' own (a person reading a command's
/// output outside the cockpit meets "unit" and "attempt" there).
pub(super) const EXEMPT: &[&str] = &[crate::view::HELP_WORDS];

/// The banned word `text` holds, if any: "unit" as a whole word only (a
/// path's `units/` folder is a name, not a word), the others anywhere.
pub(super) fn banned_word(text: &str) -> Option<&'static str> {
    if EXEMPT.iter().any(|e| text.contains(e)) {
        return None;
    }
    let lower = text.to_lowercase();
    BANNED.iter().copied().find(|w| {
        if *w == "unit" {
            lower.match_indices("unit").any(|(i, _)| {
                let before = lower[..i].chars().next_back();
                let after = lower[i + 4..].chars().next();
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                !word(before) && !word(after)
            })
        } else {
            lower.contains(w)
        }
    })
}

/// The harness's commands a sentence may name (fix 6 of the newcomer walk:
/// no command on screen where a cockpit act does the same thing).
const SUBCOMMANDS: &[&str] = &[
    "verify",
    "migrate",
    "override",
    "gen-driver",
    "perf",
    "scan",
    "plan",
    "promote",
    "state",
    "features",
    "project",
    "drop-try",
    "detect",
    "bench",
];

/// The sentences allowed to name a command, each because no act in the
/// cockpit does what it does: recording Rust changed outside the cockpit
/// (`harness override`); the model steps while the chat is off (the
/// command line is then the only way); adopting the project's own build
/// configuration and asking a model about the map with the chat off; a
/// Re-check of code the cockpit did not record (run in a terminal); a new
/// try for a piece already in Rust; the Help's routes for model work.
pub(super) const COMMAND_EXEMPT: &[&str] = &[
    "harness override",
    "(the chat is off)",
    "the chat is off — run harness",
    "make one first: run harness gen-driver",
    "(or harness project map --adopt)",
    "No advice yet — run harness project ask",
    "in a terminal",
    "a new try of the piece is needed first: run harness migrate",
    "harness migrate <piece>: a fresh translation",
];

/// The command `text` names, as `harness <subcommand>`, outside the
/// exempt sentences.
pub(super) fn embedded_command(text: &str) -> Option<String> {
    if COMMAND_EXEMPT.iter().any(|e| text.contains(e)) {
        return None;
    }
    text.match_indices("harness ").find_map(|(i, _)| {
        let before = text[..i].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '-') {
            return None;
        }
        let word = text[i + 8..].split_whitespace().next()?;
        let word = word.trim_end_matches([',', '.', ';', ')', '`']);
        SUBCOMMANDS
            .contains(&word)
            .then(|| format!("harness {word}"))
    })
}

/// A rendered line's text.
fn line_text(l: &Line<'_>) -> String {
    l.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// What a person reads on the row `sel` of `app`: its Next line, its
/// menu's labels and greyed reasons, its card and its hint.
pub(super) fn row_words(app: &mut App, sel: &Selection) -> Vec<String> {
    app.mode = Mode::Normal;
    app.focus = Focus::Files;
    app.select(sel.clone());
    let mut words = Vec::new();
    if let Some(next) = app.pane_next(sel) {
        words.push(next.text.clone());
    }
    let items = if app.in_project_view() || *sel == Selection::ProjectHome {
        app.project_menu_items()
    } else {
        app.menu_items()
    };
    for it in items {
        words.push(it.label.clone());
        words.push(it.about.clone());
        words.extend(it.greyed.clone());
    }
    let e = crate::explain::explain(app, sel);
    words.push(e.title);
    words.push(e.hint);
    words.extend(e.shorter);
    words.extend(e.card);
    words
}

/// Every row of every fixture, every Project view row, both Help pages:
/// no banned word outside the exempt sentences.
#[test]
fn no_screen_says_the_harnesss_own_names() {
    let mut failures = std::collections::BTreeSet::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut check = |label: &str, sel: &str, text: &str| {
        seen.insert(text.to_string());
        if let Some(w) = banned_word(text) {
            failures.insert(format!("{label} {sel}: {w:?} in {text:?}"));
        }
        if let Some(c) = embedded_command(text) {
            failures.insert(format!("{label} {sel}: the command {c:?} in {text:?}"));
        }
    };
    let mut rows = 0;
    each_fixture("words-walk", |app, label| {
        for l in help_map_page(app, 76, 20) {
            check(label, "the map", &line_text(&l));
        }
        for sel in rows_of(app) {
            rows += 1;
            for text in row_words(app, &sel) {
                check(label, &format!("{sel:?}"), &text);
            }
        }
    });
    each_project_screen("words-walk", |app, label| {
        for l in help_map_page(app, 76, 20) {
            check(label, "the map", &line_text(&l));
        }
        for sel in project_rows(app) {
            rows += 1;
            for text in row_words(app, &sel) {
                check(label, &format!("{sel:?}"), &text);
            }
        }
    });
    assert!(rows > 500, "the walk reads every row: {rows}");
    // The long page, on both screens, with and without the chat (the map,
    // the first page, is read on every fixture above).
    for chat in [None, Some(None), Some(Some("it is off"))] {
        for project in [false, true] {
            for l in help_rows(200, true, chat, "theme: dark", project).0 {
                check("help", "more", &line_text(&l));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}",
        failures.into_iter().collect::<Vec<_>>().join("\n")
    );
    // It read what it claims to: the acts on every kind of row, the cards
    // and the Help.
    for want in [
        "Re-check with the judge",
        "Hand edit",
        "Accept its speed as it is",
        "Map the features",
        "Map the project",
        "Set the speed budget…",
        "Keys",
        "What the list shows",
        "What the states mean",
    ] {
        assert!(seen.contains(want), "never read: {want}");
    }
}

/// The scan itself: each banned word is found, "unit" only whole, and the
/// exempt sentence passes.
#[test]
fn the_scan_finds_each_word() {
    for w in BANNED {
        assert_eq!(banned_word(&format!("a {w} here")), Some(*w), "{w}");
    }
    assert_eq!(banned_word("Hand edit its Crate"), Some("crate"));
    assert_eq!(banned_word("kept in migration/units/u-lib/"), None);
    assert_eq!(banned_word("u-unity"), None);
    assert_eq!(banned_word(crate::view::HELP_WORDS), None);
    // The command scan: a command found, its exempt sentences and a name
    // that only looks like one passing.
    assert_eq!(
        embedded_command("Re-check it (or run harness verify u-lib --tool t)").as_deref(),
        Some("harness verify")
    );
    assert_eq!(
        embedded_command("`harness state status` explains").as_deref(),
        Some("harness state")
    );
    assert_eq!(embedded_command("record it (harness override)"), None);
    assert_eq!(embedded_command("the harness's own checks"), None);
    assert_eq!(embedded_command("harness-mcp in a separate session"), None);
}
