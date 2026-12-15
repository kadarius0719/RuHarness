//! The popups read like the panes (docs/COCKPIT-WRAPPER-DESIGN.md §9.8, as
//! built (e)): the map on both screens in the dark, light and mono themes —
//! each group's heading in the section style, Space and Enter in the
//! accent, a row's name in the label role and its words plain, each mark
//! exactly as the tree draws it; the map's layout at 80×24 and at the narrow
//! width; a card, the checks, a choice menu with a recommended and a greyed
//! item, a dialog; and the Next line's ending where the chat has the keys.
//! As built (f): the checks in groups with the selected one's record under
//! it, the card's label column, `?` in an empty chat, the one-row Speed
//! line.

use super::*;
use crate::next::{SPACE_SUFFIX, SPACE_SUFFIX_CHAT, SPACE_SUFFIX_SEND};
use crate::theme::{Palette, Theme};
use ratatui::buffer::Buffer;
use ratatui::style::Color;

/// Where `needle` starts on screen, searched from row `from` down: its
/// first cell's column and row.
fn find_from(buffer: &Buffer, from: u16, needle: &str) -> Option<(u16, u16)> {
    for y in from..buffer.area.height {
        let mut row = String::new();
        let mut at = Vec::new();
        for x in 0..buffer.area.width {
            at.push((row.len(), x));
            row.push_str(buffer[(x, y)].symbol());
        }
        if let Some(i) = row.find(needle) {
            let x = at
                .iter()
                .rev()
                .find(|(b, _)| *b <= i)
                .map_or(0, |(_, x)| *x);
            return Some((x, y));
        }
    }
    None
}

fn find(buffer: &Buffer, needle: &str) -> (u16, u16) {
    find_from(buffer, 0, needle)
        .unwrap_or_else(|| panic!("{needle:?} not on screen\n{}", text(buffer)))
}

/// A cell's look: its colour and its modifiers (the panel's background
/// aside).
fn look(buffer: &Buffer, at: (u16, u16)) -> (Color, Modifier) {
    let c = &buffer[at];
    (c.fg, c.modifier)
}

/// A role's look in `palette`, as a cell drawn in it shows.
fn role(palette: Palette, r: Role) -> (Color, Modifier) {
    let s = palette.style(r);
    (s.fg.unwrap_or(Color::Reset), s.add_modifier)
}

/// A style's look.
fn of(s: Style) -> (Color, Modifier) {
    (s.fg.unwrap_or(Color::Reset), s.add_modifier)
}

const THEMES: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::Mono];

/// The map open at 80×24 in `theme`.
fn map_in(app: &mut App, theme: Theme) -> Buffer {
    app.palette = Palette::of(theme);
    app.mode = Mode::Help { scroll: 0 };
    render(app, 80, 24)
}

/// The checks every map passes, on either screen: the group headings in the
/// section style (bold); Space, Enter and every other key in the accent;
/// `name` (a row's) in the label role, its words plain; each of `marks` as
/// the tree draws it ([`glyph_style`], the tree's own); in mono, no colour
/// anywhere and the headings bold.
fn map_styles(buffer: &Buffer, palette: Palette, headings: &[&str], name: &str, marks: &[&str]) {
    let theme = palette.theme.name();
    let top = find(buffer, "Where things are").1;
    for h in headings {
        let at = find_from(buffer, top, &format!("│{h}")).map(|(x, y)| (x + 1, y));
        let at = at.unwrap_or_else(|| panic!("{h}\n{}", text(buffer)));
        assert_eq!(
            look(buffer, at),
            role(palette, Role::Section),
            "{theme}: {h}"
        );
        assert!(buffer[at].modifier.contains(Modifier::BOLD), "{theme}: {h}");
    }
    for k in ["Space", "Enter"] {
        let at = find_from(buffer, top, &format!("  {k}  ")).unwrap();
        let at = (at.0 + 2, at.1);
        assert_eq!(
            look(buffer, at),
            role(palette, Role::Accent),
            "{theme}: {k}"
        );
    }
    for (k, _) in MAP_KEYS {
        let at = find_from(buffer, top, &format!("{k}  ")).unwrap();
        assert_eq!(
            look(buffer, at),
            role(palette, Role::Accent),
            "{theme}: {k}"
        );
    }
    let at = find_from(buffer, top, &format!("  {name}  ")).unwrap();
    let at = (at.0 + 2, at.1);
    assert_eq!(
        look(buffer, at),
        role(palette, Role::Label),
        "{theme}: {name}"
    );
    // Its words, after the padding: plain.
    let mut x = at.0 + name.chars().count() as u16;
    while buffer[(x, at.1)].symbol() == " " {
        x += 1;
    }
    assert_eq!(
        look(buffer, (x, at.1)),
        (Color::Reset, Modifier::empty()),
        "{theme}: {name}'s words"
    );
    let legend = find_from(buffer, top, "│Marks").unwrap().1 + 1;
    for m in marks {
        let (g, w) = m.split_once(' ').unwrap();
        let at = (legend..buffer.area.height)
            .find_map(|y| {
                let (x, _) = find_from(buffer, y, &format!("{g} "))?;
                let (_, y2) = find_from(buffer, y, &format!("{g} "))?;
                (y2 == y).then_some((x, y))
            })
            .unwrap_or_else(|| panic!("{m}\n{}", text(buffer)));
        // The tree's own style for that mark, in this palette.
        assert_eq!(look(buffer, at), of(glyph_style(g)), "{theme}: {m}");
        let row: String = (0..buffer.area.width)
            .map(|x| buffer[(x, at.1)].symbol().to_string())
            .collect();
        assert!(row.contains(w), "{m}: {row}");
    }
    if palette.theme == Theme::Mono {
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                let c = &buffer[(x, y)];
                assert_eq!(
                    (c.fg, c.bg),
                    (Color::Reset, Color::Reset),
                    "mono: a colour at {x},{y}"
                );
            }
        }
    }
}

/// The map on a tool's screen, in three themes.
#[test]
fn the_tools_map_reads_like_the_panes() {
    let mut app = app("popup-map-tool");
    for theme in THEMES {
        let buffer = map_in(&mut app, theme);
        theme::set(app.palette);
        map_styles(
            &buffer,
            app.palette,
            &["Keys", "Rows", "Marks"],
            "Pieces",
            &TOOL_MARKS[..PIECE_MARKS],
        );
    }
    theme::set(Palette::default());
}

/// The map on the Project view, in three themes; its `⚠ needs a decision`
/// row with its mark as the list draws it.
#[test]
fn the_project_views_map_reads_like_the_panes() {
    let (_tmp, root) = super::project::project("popup-map-project");
    let mut app = super::project::cockpit(&root);
    super::project::guessed_map(&root);
    app.reload_project();
    for theme in THEMES {
        let buffer = map_in(&mut app, theme);
        theme::set(app.palette);
        map_styles(
            &buffer,
            app.palette,
            &["Keys", "What the list shows", "Marks"],
            "Programs",
            PROJECT_MARKS,
        );
        let at = find(&buffer, "⚠ needs a decision  two");
        assert_eq!(look(&buffer, at), of(glyph_style("⚠")), "{}", theme.name());
        assert_eq!(
            look(&buffer, (at.0 + 2, at.1)),
            role(app.palette, Role::Label)
        );
    }
    theme::set(Palette::default());
}

/// The rows of `lines`, as text.
fn texts(lines: &[Line<'static>]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect()
}

/// The map's layout: one screen at 80×24 with its three headings; every
/// line inside the narrow width; every key inside the Keys group, and
/// nothing in the accent outside it.
#[test]
fn the_maps_groups_fit_and_hold_their_keys() {
    let mut tool = app("popup-map-layout");
    let (_tmp, root) = super::project::project("popup-map-layout-p");
    let mut project = super::project::cockpit(&root);
    super::project::guessed_map(&root);
    project.reload_project();
    for (app, rows_heading) in [(&mut tool, "Rows"), (&mut project, "What the list shows")] {
        app.mode = Mode::Help { scroll: 0 };
        let screen = text(&render(app, 80, 24));
        assert!(!screen.contains("↓ more below"), "one screen:\n{screen}");
        for h in ["│Keys", &format!("│{rows_heading}"), "│Marks"] {
            assert!(screen.contains(h), "{h}\n{screen}");
        }
        assert!(screen.contains("↓ more · any other key closes"), "{screen}");
        for width in [50, 76] {
            let lines = help_map_page(app, width, 20);
            let rows = texts(&lines);
            for r in &rows {
                assert!(width_of(r) <= width, "{width}: {r:?}\n{rows:#?}");
            }
            // Each key's group: the heading above it.
            let mut group = String::new();
            let mut keys = Vec::new();
            for l in &lines {
                let first = l.spans.first();
                if first.is_some_and(|s| s.style == section_role() && !s.content.starts_with(' ')) {
                    group = first.unwrap().content.to_string();
                }
                for s in &l.spans {
                    if s.style == accent() {
                        assert_eq!(group, "Keys", "{width}: {:?} outside Keys", s.content);
                        keys.push(s.content.trim().to_string());
                    }
                }
            }
            let mut want: Vec<String> = MAP_SPACE_ENTER.iter().map(|(k, _)| (*k).into()).collect();
            want.extend(MAP_KEYS.iter().map(|(k, _)| (*k).to_string()));
            assert_eq!(keys, want, "{width}");
        }
    }
}

/// A card (the Rust's, `i`): its first line plain; a blank row; its
/// labelled lines, each label in the label role, without its colon, in a
/// column of its own, its words plain from the card's one column (as built
/// (f) of §9.8); a blank row; the Next line as the pane draws it — `Next:`
/// in the accent, the sentence bold, `— press Space` not bold.
#[test]
fn a_card_has_one_shape() {
    let mut app = app("popup-card");
    app.select(Selection::Crate("u-lib".into()));
    key(&mut app, 'i');
    for theme in THEMES {
        app.palette = Palette::of(theme);
        let buffer = render(&mut app, 120, 34);
        let p = app.palette;
        let first = find(&buffer, "The Rust of u-lib:");
        assert_eq!(look(&buffer, first), (Color::Reset, Modifier::empty()));
        let blank = |y: u16| {
            let row: String = (first.0..first.0 + 60)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect();
            row.trim().is_empty()
        };
        let came = find(&buffer, "Where it came from ");
        assert!(blank(came.1 - 1), "{}", text(&buffer));
        assert_eq!(came.0, first.0, "{}", text(&buffer));
        assert_eq!(
            look(&buffer, came),
            role(p, Role::Label),
            "{}",
            theme.name()
        );
        assert!(find_from(&buffer, came.1, "Where it came from:").is_none());
        // The words' column: the widest label and two spaces; every
        // labelled line's words start there.
        let col = first.0 + "Where it came from".len() as u16 + 2;
        assert_eq!(buffer[(col, came.1)].symbol(), "w", "{}", text(&buffer));
        assert_eq!(
            look(&buffer, (col, came.1)),
            (Color::Reset, Modifier::empty())
        );
        let now = find_from(&buffer, came.1, "Now ").unwrap();
        assert_eq!(now.0, first.0);
        assert_eq!(look(&buffer, now), role(p, Role::Label));
        assert_eq!(buffer[(col, now.1)].symbol(), "i", "{}", text(&buffer));
        let why = find_from(&buffer, came.1, "Why the C stays").unwrap();
        // A wrapped text goes on under its own column.
        assert_eq!(buffer[(col - 1, why.1 + 1)].symbol(), " ");
        assert_ne!(buffer[(col, why.1 + 1)].symbol(), " ", "{}", text(&buffer));
        let next = find_from(&buffer, now.1, "Next:").unwrap();
        assert!(blank(next.1 - 1), "{}", text(&buffer));
        assert_eq!(look(&buffer, next), role(p, Role::Accent));
        assert_eq!(look(&buffer, (next.0 + 6, next.1)), role(p, Role::Heading));
        // This finished tool's line is an end, with no Space step; where
        // a line has one, its "press Space" is never bold.
        if let Some(space) = find_from(&buffer, next.1, "press Space") {
            assert!(!buffer[space].modifier.contains(Modifier::BOLD));
        }
    }
    theme::set(Palette::default());
    // Narrow (under 60 columns of card): `Label: text` inline, as before.
    let lines = crate::explain::explain(&app, &Selection::Crate("u-lib".into())).card;
    let rows = texts(&popup::card_rows(&app, &lines, 50));
    assert!(
        rows.iter()
            .any(|r| r.starts_with("Where it came from: written by")),
        "{rows:#?}"
    );
    let rows = texts(&popup::card_rows(&app, &lines, 100));
    assert!(
        rows.iter()
            .any(|r| r.starts_with("Where it came from  written by")),
        "{rows:#?}"
    );
    // The piece's card: the line that took a label (the person's look on
    // 2026-12-03).
    let lines = crate::explain::explain(&app, &Selection::Unit("u-lib".into())).card;
    let rows = texts(&popup::card_rows(&app, &lines, 100));
    assert!(
        rows.iter()
            .any(|r| r.starts_with("The C             stays as it is; the judge builds both")),
        "{rows:#?}"
    );
}

/// The checks (`v`): the groups under their bold headings; each mark in
/// its state colour, the name bold, its words plain in the words' column;
/// the title's day in the label role.
#[test]
fn the_checks_read_like_the_pane() {
    let mut app = app("popup-checks");
    app.select(Selection::Unit("u-lib".into()));
    key(&mut app, 'v');
    assert!(matches!(app.mode, Mode::Verdict { .. }), "{:?}", app.mode);
    for theme in THEMES {
        app.palette = Palette::of(theme);
        let buffer = render(&mut app, 120, 40);
        let p = app.palette;
        let title = find(&buffer, "The checks · ");
        let day = (title.0 + "The checks · ".chars().count() as u16, title.1);
        assert_eq!(look(&buffer, title), role(p, Role::Section));
        assert!(
            buffer[day].symbol().chars().all(|c| c.is_ascii_digit()),
            "{}",
            text(&buffer)
        );
        assert_eq!(look(&buffer, day), role(p, Role::Label), "{}", theme.name());
        let heading = find(&buffer, "The judge's checks");
        assert_eq!(look(&buffer, heading), role(p, Role::Section));
        // The checks: two columns in from the heading.
        let x = heading.0 + 2;
        let rows: Vec<u16> = (heading.1 + 1..buffer.area.height)
            .filter(|y| ["✓", "✗", "–"].contains(&buffer[(x, *y)].symbol()))
            .collect();
        assert!(rows.len() >= 2, "{}", text(&buffer));
        // The second check: not selected, so not reversed.
        let y = rows[1];
        let mark = buffer[(x, y)].symbol().to_string();
        let state = match mark.as_str() {
            "✓" => Role::Good,
            "✗" => Role::Bad,
            _ => Role::Attention,
        };
        assert_eq!(look(&buffer, (x, y)), role(p, state), "{}", theme.name());
        assert_eq!(look(&buffer, (x + 2, y)), role(p, Role::Heading));
        // Its words, on its row, plain.
        let words = (x + 3..buffer.area.width - 2)
            .skip_while(|c| buffer[(*c, y)].symbol() != " ")
            .find(|c| buffer[(*c, y)].symbol() != " ")
            .unwrap();
        assert_eq!(
            look(&buffer, (words, y)).0,
            Color::Reset,
            "{}",
            text(&buffer)
        );
    }
    theme::set(Palette::default());
}

/// The row of `screen` holding `needle`.
fn row_of<'a>(screen: &'a str, needle: &str) -> &'a str {
    screen
        .lines()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no row with {needle:?} in\n{screen}"))
}

/// The checks of zopfli's u001 (8 of the judge's, 8 scenarios; on the
/// platform its map was made on, 6 of them run the piece): three groups,
/// the whole-program runs told apart by their samples, the scenarios'
/// sentence once, no per-row "does not run", the selected check's detail
/// under its row (the person's look on 2026-12-03).
#[test]
fn the_checks_come_in_groups() {
    let mut app = app_of("targets/zopfli", "popup-checks-groups");
    app.select(Selection::Unit("u001-katajainen".into()));
    key(&mut app, 'v');
    let screen = text(&render(&mut app, 160, 70));
    let mapped = harness_core::features::platform() == "macos-aarch64";
    let mut headings = vec!["│The judge's checks"];
    if mapped {
        headings.extend([
            "│Your scenarios that run this piece (6)",
            "│Your other scenarios (2)",
        ]);
        let once = "Their features do not run this piece's functions; each still has to pass.";
        assert_eq!(screen.matches(once).count(), 1, "{screen}");
    } else {
        headings.push("│Your scenarios (8)");
        assert!(
            screen.contains("Which of these run this piece is not shown:"),
            "{screen}"
        );
    }
    let mut at = 0;
    for h in headings {
        let i = screen[at..]
            .find(h)
            .unwrap_or_else(|| panic!("{h}\n{screen}"));
        at += i;
    }
    assert!(!screen.contains("its feature does not run"), "{screen}");
    let proves = "Your scenario prints and ends the same with this Rust as with the C.";
    assert_eq!(screen.matches(proves).count(), 1, "{screen}");
    // The three whole-program runs, each its sample; the sentence once.
    assert!(
        row_of(&screen, "on sample_text.txt:").contains("The whole program, with this Rust"),
        "{screen}"
    );
    for sample in ["sample_rand.bin", "sample_empty"] {
        let row = row_of(&screen, &format!("on {sample}"));
        assert!(row.contains("whole program"), "{row}");
        assert!(!row.contains("The whole program"), "{row}");
    }
    // A scenario: its id without the word, its feature and command line.
    let row = row_of(&screen, "gzip/text");
    assert!(!row.contains("scenario gzip"), "{row}");
    assert!(row.contains("Compress to gzip: "), "{row}");
    // The selected (first) check's detail right under its row.
    let lines: Vec<&str> = screen.lines().collect();
    let i = lines
        .iter()
        .position(|l| l.contains("✓ same exports"))
        .unwrap();
    assert!(
        lines[i + 1].contains("in the judge's record (symbol-set): 1 exported symbol(s)"),
        "{screen}"
    );
    assert_eq!(screen.matches("in the judge's record (").count(), 1);
}

/// The person's look on 2026-12-04, at their 248×97: the checks' box is as
/// tall as its rows (its last row a check's, not blank), its top where the
/// tall box's was, no wider than 140 columns; and the page behind it is in
/// the backdrop, as behind every other box.
#[test]
fn the_checks_box_fits_its_rows_and_greys_the_page() {
    let mut app = app_of("targets/zopfli", "popup-checks-size");
    app.select(Selection::Unit("u001-katajainen".into()));
    app.palette = Palette::of(Theme::Dark);
    key(&mut app, 'v');
    let buffer = render(&mut app, 248, 97);
    let (left, top) = find(&buffer, "┌ The checks");
    let (_, bottom) = find(&buffer, "↑↓ check · Esc");
    let right = (left..buffer.area.width)
        .find(|x| buffer[(*x, top)].symbol() == "┐")
        .expect("the box's corner");
    assert!(right - left < 140, "{} columns", right - left + 1);
    assert_eq!(top, 10, "the top of a box of 80 % of 97 rows");
    let last: String = (left + 1..right)
        .map(|x| buffer[(x, bottom - 1)].symbol())
        .collect();
    assert!(
        !last.trim().is_empty(),
        "an empty last row\n{}",
        text(&buffer)
    );
    // The page behind: the left pane's title, no longer bright.
    let files = find(&buffer, "Files");
    assert!(files.1 < top, "{files:?}");
    assert_eq!(look(&buffer, files), role(app.palette, Role::Backdrop));
    theme::set(Palette::default());
}

/// A tool's own row in the map (`project · tool name`, often past 22
/// columns) keeps its words beside it in a wide map, as every other row.
#[test]
fn the_maps_own_row_keeps_its_words_beside_it_when_wide() {
    let rows = [
        (
            "zopfli-map · tool t-zopfli".to_string(),
            "the program you move to Rust",
        ),
        ("Pieces".to_string(), "the parts of its C"),
    ];
    for (width, beside) in [(148, true), (78, false)] {
        let col = popup::kinds_column(rows.iter().map(|(n, _)| n.as_str()), width);
        let lines = texts(&popup::kind_line(&rows[0].0, rows[0].1, 2, col, width));
        assert_eq!(lines[0].contains(rows[0].1), beside, "{width}: {lines:?}");
    }
}

/// A red record: the failures first in each group, the overlay opening on
/// the first; a failed scenario whose feature does not run the piece warns
/// on its row; ↑↓ keep the selected check and its detail in view at 80×24;
/// PgDn and PgUp still scroll.
#[test]
fn the_checks_put_failures_first_and_follow_the_selection() {
    let app = app_of("targets/zopfli", "popup-checks-red");
    let path = app
        .config
        .target
        .join("migration/units/u001-katajainen/oracle-latest.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let failing = [
        "whole-program:sample_rand.bin",
        "feature:quick/text",
        "feature:help/flag",
    ];
    for c in v["checks"].as_array_mut().unwrap() {
        if failing.contains(&c["name"].as_str().unwrap()) {
            c["passed"] = false.into();
            c["detail"] = "outputs differ at byte 11".into();
        }
    }
    v["green"] = false.into();
    std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let mut app = crate::app::tests::app_of_path(&app.config.target);
    app.select(Selection::Unit("u001-katajainen".into()));
    key(&mut app, 'v');
    assert!(
        matches!(app.mode, Mode::Verdict { selected: 0, .. }),
        "{:?}",
        app.mode
    );
    let screen = text(&render(&mut app, 160, 70));
    let lines: Vec<&str> = screen.lines().collect();
    let judge = lines
        .iter()
        .position(|l| l.contains("│The judge's checks"))
        .unwrap();
    assert!(lines[judge + 1].contains("✗ whole program"), "{screen}");
    assert!(
        lines[judge + 2].contains("in the judge's record (whole-program:sample_rand.bin):"),
        "{screen}"
    );
    if harness_core::features::platform() == "macos-aarch64" {
        let other = lines
            .iter()
            .position(|l| l.contains("│Your other scenarios (2)"))
            .unwrap();
        let failed = lines[other..]
            .iter()
            .position(|l| l.contains("✗ help/flag"))
            .unwrap();
        // The heading's sentence, then the failure first.
        assert_eq!(failed, 2, "{screen}");
        assert!(
            lines[other + failed + 1].contains("yet it failed: the map may be incomplete"),
            "{screen}"
        );
        let run = lines
            .iter()
            .position(|l| l.contains("│Your scenarios that run this piece"))
            .unwrap();
        assert!(lines[run + 2].contains("✗ quick/text"), "{screen}");
    }
    // At 80×24, every check in turn: its row and its detail on screen.
    for step in 0..16 {
        let screen = text(&render(&mut app, 80, 24));
        let lines: Vec<&str> = screen.lines().collect();
        let detail = lines
            .iter()
            .position(|l| l.contains("in the judge's record ("))
            .unwrap_or_else(|| panic!("step {step}: no detail\n{screen}"));
        // Its check's row above it: the mark's, or its words' rows under
        // that.
        let marked = lines[..detail]
            .iter()
            .rev()
            .take(4)
            .any(|row| ["✓ ", "✗ ", "– "].iter().any(|m| row.contains(m)));
        assert!(marked, "step {step}: the row above the detail\n{screen}");
        assert!(screen.contains("↑↓ check · Esc"), "{screen}");
        code(&mut app, KeyCode::Down);
    }
    let Mode::Verdict { scroll, .. } = app.mode else {
        panic!("{:?}", app.mode)
    };
    assert!(scroll > 0);
    code(&mut app, KeyCode::PageUp);
    render(&mut app, 80, 24);
    assert!(
        matches!(app.mode, Mode::Verdict { scroll: s, .. } if s < scroll),
        "{:?}",
        app.mode
    );
    code(&mut app, KeyCode::PageDown);
    render(&mut app, 80, 24);
    assert!(
        matches!(app.mode, Mode::Verdict { scroll: s, .. } if s == scroll),
        "{:?}",
        app.mode
    );
}

/// `?` in the chat (the person's look on 2026-12-03): on an empty line it
/// opens the map and types nothing; after words it is a question mark.
#[test]
fn a_question_mark_in_an_empty_chat_opens_the_map() {
    let mut app = app("popup-chat-question");
    super::project::with_chat(&mut app);
    app.chat_column = true;
    app.focus = Focus::Chat;
    render(&mut app, 160, 40);
    key(&mut app, '?');
    assert!(matches!(app.mode, Mode::Help { .. }), "{:?}", app.mode);
    assert_eq!(app.chat.input.text, "");
    app.mode = Mode::Normal;
    for c in "why".chars() {
        key(&mut app, c);
    }
    key(&mut app, '?');
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    assert_eq!(app.chat.input.text, "why?");
    // F1 still opens it.
    code(&mut app, KeyCode::F(1));
    assert!(matches!(app.mode, Mode::Help { .. }), "{:?}", app.mode);
}

/// The piece's Speed line (the person's look on 2026-12-03): one row when
/// it fits; else two, the second under the words after `Speed: `.
#[test]
fn the_speed_line_is_one_row_when_it_fits() {
    let (a, b) = (
        "Speed: slower 13 % on hc9-big".to_string(),
        "(11–14 %) · 2 of 2 workloads".to_string(),
    );
    let one = texts(&speed_header_rows(a.clone(), b.clone(), 80));
    assert_eq!(
        one,
        ["Speed: slower 13 % on hc9-big (11–14 %) · 2 of 2 workloads"]
    );
    let two = texts(&speed_header_rows(a, b, 40));
    assert_eq!(
        two,
        [
            "Speed: slower 13 % on hc9-big",
            "       (11–14 %) · 2 of 2 workloads"
        ]
    );
    // On the piece's pane.
    let mut app = super::make_faster::slower("popup-speed-line");
    app.select(Selection::Unit("u001-katajainen".into()));
    let screen = text(&render(&mut app, 200, 50));
    let row = row_of(&screen, "Speed: slower");
    assert!(row.contains("workload"), "{screen}");
}

/// A choice Space opened: its opening line a section heading, the
/// recommended item and its `↳ recommended:` in the accent, the reason in
/// the label role, a greyed item in the disabled style; under the menu a
/// greyed item's `Not now: …` in the attention colour.
#[test]
fn a_choice_menu_reads_like_the_panes() {
    let mut app = super::make_faster::slower("popup-choice");
    super::project::with_chat(&mut app);
    app.select(Selection::Speed);
    render(&mut app, 120, 40);
    key(&mut app, ' ');
    let Mode::Menu(m) = &app.mode else {
        panic!("{:?}", app.mode)
    };
    let opening = m.note[0].clone();
    assert!(opening.ends_with("choose one:"), "{opening}");
    for theme in THEMES {
        app.palette = Palette::of(theme);
        let buffer = render(&mut app, 120, 40);
        let p = app.palette;
        let at = find(&buffer, &opening);
        assert_eq!(
            look(&buffer, at),
            role(p, Role::Section),
            "{}",
            theme.name()
        );
        let rec = find(&buffer, "↳ recommended:");
        assert_eq!(
            look(&buffer, rec),
            role(p, Role::Accent),
            "{}",
            theme.name()
        );
        let why = (rec.0 + "↳ recommended:".chars().count() as u16 + 1, rec.1);
        assert_eq!(look(&buffer, why), role(p, Role::Label));
    }
    // A greyed item, focused: the disabled style; its Not now in the
    // attention colour under the menu.
    let mut app = crate::app::tests::app("popup-greyed");
    let lib = app.config.target.join(LIB_C);
    let c = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{c}\n")).unwrap();
    assert!(app.reload(true));
    app.open_menu();
    let Mode::Menu(m) = &mut app.mode else {
        panic!()
    };
    let greyed = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
    let label = m.items[greyed].label.clone();
    let other = m.items.iter().position(|i| i.greyed.is_none()).unwrap();
    m.focus = greyed;
    for theme in THEMES {
        app.palette = Palette::of(theme);
        let buffer = render(&mut app, 160, 30);
        let p = app.palette;
        let not_now = find(&buffer, "Not now:");
        assert_eq!(
            look(&buffer, not_now),
            role(p, Role::Attention),
            "{}",
            theme.name()
        );
        // Focus another item: the greyed one in the disabled style.
        let Mode::Menu(m) = &mut app.mode else {
            panic!()
        };
        m.focus = other;
        let buffer = render(&mut app, 160, 30);
        let at = find(&buffer, &format!("│  {label}"));
        let at = (at.0 + 3, at.1);
        assert_eq!(
            look(&buffer, at),
            role(p, Role::Disabled),
            "{}",
            theme.name()
        );
        let Mode::Menu(m) = &mut app.mode else {
            panic!()
        };
        m.focus = greyed;
    }
    theme::set(Palette::default());
}

/// A dialog: `Writes:` in the label role, its words plain; the command
/// (shown on `c`) in the label role; its state line in its colour.
#[test]
fn a_dialogs_labels_read_like_the_panes() {
    let mut app = app("popup-dialog");
    app.select(Selection::Unit("u-lib".into()));
    let p = app
        .act_argv(Act::Verify, Some("u-lib"), None, None)
        .unwrap();
    app.ask(p);
    arm(&mut app);
    key(&mut app, 'c');
    for theme in THEMES {
        app.palette = Palette::of(theme);
        let buffer = render(&mut app, 120, 30);
        let p = app.palette;
        let writes = find(&buffer, "Writes:");
        assert_eq!(
            look(&buffer, writes),
            role(p, Role::Label),
            "{}",
            theme.name()
        );
        let words = (writes.0 + "Writes: ".len() as u16, writes.1);
        assert_eq!(look(&buffer, words), (Color::Reset, Modifier::empty()));
        let command = find(&buffer, "Command:");
        assert_eq!(look(&buffer, command), role(p, Role::Label));
        let ready = find(&buffer, "ready:");
        assert_eq!(look(&buffer, ready), role(p, Role::Good));
    }
    theme::set(Palette::default());
}

/// Item 7: the Next line's ending names the key from where the keyboard
/// is — ` — press Space` in the Files and View panes, ` — Tab to the list,
/// then Space` in the chat, where Space types; the hint bar names `Space
/// next step` only where it does that; Space in the chat types a space and
/// does nothing else.
#[test]
fn the_next_line_tells_the_truth_about_space() {
    let mut app = super::make_faster::slower("popup-space-chat");
    super::project::with_chat(&mut app);
    app.chat_column = true;
    app.select(Selection::Speed);
    for (focus, ending) in [
        (Focus::Files, SPACE_SUFFIX),
        (Focus::View, SPACE_SUFFIX),
        (Focus::Chat, SPACE_SUFFIX_CHAT),
    ] {
        app.focus = focus;
        let screen = text(&render(&mut app, 220, 40));
        // The View's column: between the Files pane and the chat's.
        let flat = screen
            .lines()
            .filter_map(|l| l.split("││").nth(1))
            .map(|l| l.trim_matches(['│', ' ']))
            .collect::<Vec<_>>()
            .join(" ");
        assert!(flat.contains(ending.trim_start()), "{focus:?}:\n{screen}");
        let other = if ending == SPACE_SUFFIX {
            SPACE_SUFFIX_CHAT
        } else {
            SPACE_SUFFIX
        };
        assert!(!flat.contains(other.trim_start()), "{focus:?}:\n{screen}");
        let bar = screen.lines().last().unwrap();
        assert_eq!(
            bar.contains("Space next step"),
            focus != Focus::Chat,
            "{focus:?}: {bar}"
        );
    }
    // Space in the chat, with that line on screen: a space typed, nothing
    // else — the same row, no menu, no dialog, no notice.
    app.focus = Focus::Chat;
    let before = app.selection.clone();
    app.notice = None;
    key(&mut app, 'x');
    key(&mut app, ' ');
    assert_eq!(app.chat.input.text, "x ");
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
    assert_eq!(app.selection, before);
    assert_eq!(app.focus, Focus::Chat);
    assert!(app.notice.is_none(), "{:?}", app.notice);
    // The card says the same as the pane it was opened from.
    app.chat.input.take();
    app.focus = Focus::Files;
    let card = crate::explain::explain(&app, &Selection::Speed).card;
    assert!(card.last().unwrap().ends_with(SPACE_SUFFIX), "{card:#?}");
}

/// Once the Next line's own step has typed its request into the chat, the
/// line ends ` — press Enter to send it`: Enter is the key, not a trip back
/// to the list (cmark's loading, 2026-12-08). The person may add words to
/// the request; on another row, or with the request cleared or replaced by
/// a draft of their own, the line names the list again.
#[test]
fn the_next_line_says_enter_once_its_request_is_typed() {
    let mut app = crate::app::tests::app_of("targets/zopfli", "popup-space-enter");
    super::project::with_chat(&mut app);
    app.chat_column = true;
    let piece = Selection::Unit("u-cache".into());
    app.select(piece.clone());
    app.focus = Focus::Files;
    let step = app.advice(&piece).expect("a Next step");
    assert_eq!(
        step.action,
        Some(crate::menu::Action::GenDriver),
        "{}",
        step.text
    );
    // The View's column: between the Files pane and the chat's.
    let view = |app: &mut App| {
        text(&render(app, 220, 40))
            .lines()
            .filter_map(|l| l.split("││").nth(1))
            .map(|l| l.trim_matches(['│', ' ']))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let send = SPACE_SUFFIX_SEND.trim_start();
    let list = SPACE_SUFFIX_CHAT.trim_start();
    let _ = app.space();
    assert_eq!(app.focus, Focus::Chat, "{:?}", app.mode);
    assert_eq!(app.chat.input.text, "Make the test program for u-cache");
    let flat = view(&mut app);
    assert!(flat.contains(send) && !flat.contains(list), "{flat}");
    // Words added to the request: Enter still sends it.
    key(&mut app, '!');
    assert!(view(&mut app).contains(send));
    // Another row: the request in the input is not that row's step.
    app.select(Selection::Units);
    app.focus = Focus::Chat;
    assert!(!view(&mut app).contains(send));
    app.select(piece);
    app.focus = Focus::Chat;
    assert!(view(&mut app).contains(send));
    // Cleared, then a draft of the person's own: the list again.
    app.chat.input.take();
    let flat = view(&mut app);
    assert!(flat.contains(list) && !flat.contains(send), "{flat}");
    key(&mut app, 'x');
    let flat = view(&mut app);
    assert!(flat.contains(list) && !flat.contains(send), "{flat}");
}

/// The map's styles on both screens in the dark, light and mono themes,
/// kept as dumps (`tests/golden/styles/map-*.txt`) so a change of colour on
/// the map is a reviewed diff, as the other screens'.
#[test]
fn the_maps_styles_are_kept() {
    let mut tool = app("popup-map-dump");
    let (_tmp, root) = super::project::project("popup-map-dump-p");
    let mut project = super::project::cockpit(&root);
    super::project::guessed_map(&root);
    project.reload_project();
    for (screen, app) in [("map-tool", &mut tool), ("map-project", &mut project)] {
        for theme in THEMES {
            let buffer = map_in(app, theme);
            let name = format!("styles/{screen}-{}.txt", theme.name());
            let got = styled(&buffer).replace(&app.config.target.display().to_string(), "<target>");
            let got = mask_scratch(&got);
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/golden")
                .join(&name);
            if std::env::var("RUHARNESS_UPDATE_TUI_GOLDENS").as_deref() == Ok("1") {
                std::fs::write(&path, &got).unwrap();
                continue;
            }
            let want = std::fs::read_to_string(&path).unwrap_or_else(|_| {
                panic!("missing {name}: render it with RUHARNESS_UPDATE_TUI_GOLDENS=1")
            });
            assert!(
                want == got,
                "{name} differs (RUHARNESS_UPDATE_TUI_GOLDENS=1 to re-render and review):\n{got}"
            );
        }
    }
    theme::set(Palette::default());
}
