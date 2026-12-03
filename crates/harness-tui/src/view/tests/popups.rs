//! The popups read like the panes (docs/COCKPIT-WRAPPER-DESIGN.md §9.8, as
//! built (e)): the map on both screens in the dark, light and mono themes —
//! each group's heading in the section style, Space and Enter in the
//! accent, a row's name in the label role and its words plain, each mark
//! exactly as the tree draws it; the map's layout at 80×24 and at the narrow
//! width; a card, the checks, a choice menu with a recommended and a greyed
//! item, a dialog; and the Next line's ending where the chat has the keys.

use super::*;
use crate::next::{SPACE_SUFFIX, SPACE_SUFFIX_CHAT};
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
/// labelled lines, each label in the label role and its words plain; a
/// blank row; the Next line as the pane draws it — `Next:` in the accent,
/// the sentence bold, `— press Space` not bold.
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
        let came = find(&buffer, "Where it came from:");
        assert!(blank(came.1 - 1), "{}", text(&buffer));
        assert_eq!(
            look(&buffer, came),
            role(p, Role::Label),
            "{}",
            theme.name()
        );
        let words = (came.0 + "Where it came from: ".len() as u16, came.1);
        assert_eq!(look(&buffer, words), (Color::Reset, Modifier::empty()));
        let now = find_from(&buffer, came.1, "Now:").unwrap();
        assert_eq!(look(&buffer, now), role(p, Role::Label));
        let next = find_from(&buffer, now.1, "Next:").unwrap();
        assert!(blank(next.1 - 1), "{}", text(&buffer));
        assert_eq!(look(&buffer, next), role(p, Role::Accent));
        assert_eq!(look(&buffer, (next.0 + 6, next.1)), role(p, Role::Heading));
        let space = find_from(&buffer, next.1, "press Space").unwrap();
        assert!(!buffer[space].modifier.contains(Modifier::BOLD));
    }
    theme::set(Palette::default());
}

/// The checks (`v`): each mark in its state colour, the name bold, what it
/// proves plain and indented under it; the title's day in the label role.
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
        // The second check: not selected, so not reversed.
        let rows: Vec<u16> = (title.1 + 1..buffer.area.height)
            .filter(|y| {
                let x = title.0 - 2;
                buffer[(x + 1, *y)].symbol() == "✓" || buffer[(x + 1, *y)].symbol() == "✗"
            })
            .collect();
        assert!(rows.len() >= 2, "{}", text(&buffer));
        let (x, y) = (title.0 - 1, rows[1]);
        let mark = buffer[(x, y)].symbol().to_string();
        let state = if mark == "✓" { Role::Good } else { Role::Bad };
        assert_eq!(look(&buffer, (x, y)), role(p, state), "{}", theme.name());
        assert_eq!(look(&buffer, (x + 2, y)), role(p, Role::Heading));
        // Under the first check, what it proves: plain, indented.
        let under = (x + 4, rows[0] + 1);
        assert_ne!(buffer[under].symbol(), " ", "{}", text(&buffer));
        assert_eq!(look(&buffer, under).0, Color::Reset, "{}", text(&buffer));
    }
    theme::set(Palette::default());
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

/// A dialog: `Writes:` in the label role, its words plain; the command in
/// the label role; its state line in its colour.
#[test]
fn a_dialogs_labels_read_like_the_panes() {
    let mut app = app("popup-dialog");
    app.select(Selection::Unit("u-lib".into()));
    let p = app
        .act_argv(Act::Verify, Some("u-lib"), None, None)
        .unwrap();
    app.ask(p);
    arm(&mut app);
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
