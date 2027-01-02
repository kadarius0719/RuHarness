//! The start screen drawn: the six states at 80 by 24 (and 100 by 32, 60
//! by 20), the title for several names, the cells for many pieces, the
//! motion's frames, and every size from 1 by 1 to 100 by 40. Set
//! `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use unicode_width::UnicodeWidthStr;

use super::*;
use crate::theme::{Palette, Theme};

mod samples;
mod titles_and_cells;

/// Print `screen` when asked to (reading the drawings by eye).
fn show(what: &str, screen: &str) {
    if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
        eprintln!("===== {what} =====\n{screen}");
    }
}

/// `start` drawn `w` by `h` in `palette`.
fn render_in(start: &Start, w: u16, h: u16, palette: Palette) -> Buffer {
    theme::set(palette);
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    draw(start, area, &mut buf);
    theme::set(Palette::of(Theme::Terminal));
    buf
}

/// `start` drawn `w` by `h` in the dark palette.
fn render(start: &Start, w: u16, h: u16) -> Buffer {
    render_in(start, w, h, Palette::of(Theme::Dark))
}

/// The buffer's rows, each trimmed at its end.
fn text(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buf.area.height {
        let mut line = String::new();
        for x in 0..buf.area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// The row that holds `needle`.
fn row_with<'a>(screen: &'a str, needle: &str) -> &'a str {
    screen
        .lines()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("{needle:?} in\n{screen}"))
}

/// The row's index that holds `needle`.
fn y_of(screen: &str, needle: &str) -> u16 {
    screen
        .lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("{needle:?} in\n{screen}")) as u16
}

/// The column of `needle` in its row (in cells).
fn x_of(screen: &str, needle: &str) -> u16 {
    let row = row_with(screen, needle);
    let at = row.find(needle).unwrap();
    row[..at].width() as u16
}

/// The style of the cell at `x`, `y`.
fn at(buf: &Buffer, x: u16, y: u16) -> (Color, Modifier) {
    let c = &buf[(x, y)];
    (c.fg, c.modifier)
}

/// Runs of one foreground on row `y`: (first column, colour, text).
fn runs(buf: &Buffer, y: u16) -> Vec<(u16, Color, String)> {
    let mut out: Vec<(u16, Color, String)> = Vec::new();
    for x in 0..buf.area.width {
        let c = &buf[(x, y)];
        match out.last_mut() {
            Some(r) if r.1 == c.fg => r.2.push_str(c.symbol()),
            _ => out.push((x, c.fg, c.symbol().to_string())),
        }
    }
    out
}

/// The marks a state colour may be on: the stations' dots and their rail,
/// the cells and the bar, and the marks before a fact's value.
const STATE_MARKS: [char; 7] = ['●', '✓', '✗', '⚠', '■', '▲', '█'];

/// The colour rules of the cockpit (docs/COCKPIT-WRAPPER-DESIGN.md §9),
/// as they apply to the start screen: nothing dims or blinks; every colour
/// is a role's, with no background; a state colour is only on a state's
/// mark (or the run that holds one: the rail between two done stations, a
/// fact's value after its `✓`); at most one run in the accent.
fn assert_colour_rules(name: &str, palette: Palette, buf: &Buffer) {
    let theme = palette.theme.name();
    let roles: Vec<Color> = Role::ALL.iter().filter_map(|r| palette.fg(*r)).collect();
    let screen = text(buf);
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let c = &buf[(x, y)];
            assert!(
                !c.modifier
                    .intersects(Modifier::DIM | Modifier::SLOW_BLINK | Modifier::RAPID_BLINK),
                "{name} ({theme}): dim or blinking at {x},{y}\n{screen}"
            );
            assert!(
                (c.fg == Color::Reset || roles.contains(&c.fg)) && c.bg == Color::Reset,
                "{name} ({theme}): a colour that is no role's at {x},{y}\n{screen}"
            );
        }
    }
    let states = [Role::Good, Role::Bad, Role::Attention].map(|r| palette.fg(r));
    let accent = palette.fg(Role::Accent);
    let mut accents = Vec::new();
    for y in 0..buf.area.height {
        for (x, fg, t) in runs(buf, y) {
            if t.trim().is_empty() {
                continue;
            }
            if states.contains(&Some(fg)) && fg != Color::Reset {
                assert!(
                    t.contains(STATE_MARKS),
                    "{name} ({theme}): row {y}: a state colour without a mark: {t:?}\n{screen}"
                );
            }
            if Some(fg) == accent {
                accents.push((x, y, t));
            }
        }
    }
    assert!(
        accents.len() <= 1,
        "{name} ({theme}): more than one accent: {accents:?}\n{screen}"
    );
}

/// Every sample in the dark and the light palette (and the terminal's and
/// mono), at 80 by 24, 100 by 32 and 60 by 20: the colour rules, every
/// row within the window, the keys on the last row; printed.
#[test]
fn every_sample_keeps_the_colour_rules_at_three_sizes() {
    for (name, start) in samples::all() {
        for (w, h) in [(80, 24), (100, 32), (60, 20)] {
            let buf = render(&start, w, h);
            let screen = text(&buf);
            show(&format!("{name}, {w}x{h}"), &screen);
            for line in screen.lines() {
                assert!(line.width() <= usize::from(w), "{name}: {line:?}");
            }
            let last = screen.lines().last().unwrap();
            let (k, d) = &start.keys[0];
            assert!(
                last.contains(&format!("{k}  {d}")),
                "{name} {w}x{h}: the keys on the last row\n{screen}"
            );
            for theme in [Theme::Dark, Theme::Light, Theme::Terminal, Theme::Mono] {
                let buf = render_in(&start, w, h, Palette::of(theme));
                assert_colour_rules(&format!("{name} {w}x{h}"), Palette::of(theme), &buf);
            }
        }
    }
}

/// a. The tool's own name in big letters, the crab still at the first
/// station, the two steps in their columns, the action and the keys.
#[test]
fn a_begin() {
    let start = samples::begin();
    let buf = render(&start, 80, 24);
    let screen = text(&buf);
    let (top, bottom) = big("RUHARNESS").unwrap();
    assert!(
        screen.contains(&top) && screen.contains(&bottom),
        "{screen}"
    );
    assert!(row_with(&screen, "your C program, moved to Rust piece by piece").len() < 80);
    // The crab stands over the first station's dot.
    let dot = x_of(&screen, "◉");
    assert_eq!(x_of(&screen, "(V)(o,,o)(V)") + 6, dot, "{screen}");
    assert_eq!(x_of(&screen, "C ◉━"), dot - 2);
    assert_eq!(x_of(&screen, "check"), dot);
    assert_eq!(x_of(&screen, "this computer"), dot);
    assert!(row_with(&screen, "○ Rust").ends_with("○ Rust"));
    assert!(screen.contains("Project       ~/code/cmark"), "{screen}");
    assert!(screen.contains("  1  Check this computer   a C compiler, cargo, a sandbox"));
    assert!(screen.contains("  2  Read your C           what it builds, cut into pieces"));
    let action = row_with(&screen, "▶  press Space to begin");
    assert_eq!(
        action.trim(),
        "▶  press Space to begin",
        "centred, on its own"
    );
    let y = y_of(&screen, "▶  press");
    let x = x_of(&screen, "▶  press");
    assert_eq!(buf[(x, y)].fg, Theme::Dark.fg(Role::Accent).unwrap());
    assert!(buf[(x, y)].modifier.contains(Modifier::BOLD));
    assert!(screen
        .lines()
        .last()
        .unwrap()
        .contains("d  every step, by hand"));
    // The here station bold, the ones ahead muted.
    let ty = y_of(&screen, "◉━");
    assert!(at(&buf, dot, ty).1.contains(Modifier::BOLD));
    let ahead = x_of(&screen, "○");
    assert_eq!(at(&buf, ahead, ty).0, Theme::Dark.fg(Role::Muted).unwrap());
}

/// b. The choice: the selected one reversed with `▸`, the others under
/// it in the same column.
#[test]
fn b_one_thing_to_decide() {
    let buf = render(&samples::decide(), 80, 24);
    let screen = text(&buf);
    let x = x_of(&screen, "▸ cmark         builds as it is");
    assert_eq!(x_of(&screen, "  cmark-fuzz    builds as it is"), x);
    assert_eq!(
        x_of(&screen, "  api_test      needs your project's settings"),
        x
    );
    let y = y_of(&screen, "▸ cmark");
    assert!(buf[(x, y)].modifier.contains(Modifier::REVERSED));
    assert!(
        screen.contains("read ✓") || screen.contains("check ✓"),
        "{screen}"
    );
    assert!(screen.contains("▶  press Space to take cmark"));
}

/// c. Before the start: the name in big letters, 19 cells to go with
/// their words beside them, the facts in two columns, who writes with no
/// mark (nothing has checked its sign-in), the one not measured muted.
#[test]
fn c_before_you_start() {
    let buf = render(&samples::before(), 80, 24);
    let screen = text(&buf);
    let (top, bottom) = big("cmark").unwrap();
    assert!(screen.contains(&top) && screen.contains(&bottom));
    assert!(screen.contains(&format!(
        "{}   19 pieces, in the plan's order",
        "□".repeat(19)
    )));
    assert!(screen.contains("0 of 19"));
    let value = x_of(&screen, "41 files, cut into 19 pieces");
    for v in [
        "18 pieces, then the one that holds main, last",
        "Claude Code, with its own sign-in",
        "its sign-in is checked when the chat starts",
        "~/cmark-rust (its own folder; your C stays as it is)",
        "not measured yet: the first pieces will tell",
        "a piece that passes is accepted without asking you",
        "Esc stops it after the step in hand",
        "A model writes the Rust, and test programs where needed:",
        "one try each, and up to 3 repairs.",
    ] {
        assert_eq!(x_of(&screen, v), value, "{v}\n{screen}");
    }
    let y = y_of(&screen, "Claude Code, with");
    assert_ne!(buf[(value, y)].fg, Theme::Dark.fg(Role::Good).unwrap());
    let y = y_of(&screen, "not measured");
    assert_eq!(buf[(value, y)].fg, Theme::Dark.fg(Role::Muted).unwrap());
}

/// The running screen's crab: its centre over the point 37 % of the way
/// from the third station to the fourth.
fn crab_centre(screen: &str) -> u16 {
    let row = screen.lines().find(|l| l.contains(",,")).unwrap();
    let at = row.find('(').unwrap();
    row[..at].width() as u16 + 6
}

/// d. Running: the cells in their states with the words beside, the crab
/// between the third and fourth stations, the done rail good, the note.
#[test]
fn d_running() {
    let start = samples::running();
    let buf = render(&start, 80, 24);
    let screen = text(&buf);
    let cells = "■■■■■■▲■▣□□□□□□□□□□   7 in Rust · 1 needs you · 11 to go";
    assert!(screen.contains(cells), "{screen}");
    let third = x_of(&screen, "◉");
    assert_eq!(crab_centre(&screen), third + 5, "2.37: 5 of 14 columns on");
    assert!(screen.contains("check ✓") && screen.contains("read ✓"));
    assert!(screen.contains("7 of 19"));
    assert!(screen.contains("Now           u-inlines: its Rust (3 min)"));
    assert!(screen.contains("checking it against your C…"));
    // The rail between the two done stations is good; past them, muted.
    let ty = y_of(&screen, "◉");
    let first = x_of(&screen, "C ●") + 2;
    let good = Theme::Dark.fg(Role::Good).unwrap();
    assert_eq!(at(&buf, first, ty).0, good);
    assert_eq!(at(&buf, first + 1, ty).0, good);
    assert_eq!(
        at(&buf, third + 1, ty).0,
        Theme::Dark.fg(Role::Muted).unwrap()
    );
    // The piece in hand is the accent (there is no action).
    let (cx, cy) = (x_of(&screen, "▣"), y_of(&screen, "▣"));
    assert_eq!(at(&buf, cx, cy).0, Theme::Dark.fg(Role::Accent).unwrap());
    assert_eq!(at(&buf, cx - 1, cy).0, good);
    assert_eq!(
        at(&buf, cx - 2, cy).0,
        Theme::Dark.fg(Role::Attention).unwrap()
    );
}

/// e. Done: every station done, the crab glad at the last one, the facts
/// that are fine marked.
#[test]
fn e_done() {
    let buf = render(&samples::done(), 80, 24);
    let screen = text(&buf);
    assert!(screen.contains("is in Rust ✓"));
    assert!(screen.contains("(V)(^,,^)(V)"));
    let last = screen
        .lines()
        .find(|l| l.contains(" Rust") && l.contains('━'))
        .unwrap();
    assert_eq!(last.matches('●').count(), 5, "{screen}");
    assert_eq!(crab_centre(&screen), x_of(&screen, "written ✓"));
    assert!(screen.contains(&format!("{}   19 of 19 pieces in Rust", "■".repeat(19))));
    assert!(screen.contains("✓ 19 of 19, each checked against your C"));
    assert!(screen.contains("✓ 831 runs agree with the C"));
    assert!(screen.contains("moved ✓") && screen.contains("written ✓"));
    assert!(!screen.contains('▶'), "no action at the end");
}

/// f. Needs you: the move station in the attention colour, the cell that
/// needs the person, the reason marked.
#[test]
fn f_needs_you() {
    let buf = render(&samples::needs_you(), 80, 24);
    let screen = text(&buf);
    assert!(screen.contains(&format!(
        "{}▲□   17 in Rust · 1 needs you · 1 waits",
        "■".repeat(17)
    )));
    assert!(screen.contains("⚠ the model answered that it cannot translate it"));
    assert!(screen.contains("▶  press Space to open u-html"));
    let ty = screen.lines().position(|l| l.contains("C ●")).unwrap() as u16;
    let row = screen.lines().nth(usize::from(ty)).unwrap();
    let third = row
        .match_indices('●')
        .nth(2)
        .map(|(i, _)| row[..i].width())
        .unwrap() as u16;
    assert_eq!(
        at(&buf, third, ty).0,
        Theme::Dark.fg(Role::Attention).unwrap()
    );
}

/// The paused crab sleeps; the long note wraps under the cells, centred,
/// within the window.
#[test]
fn a_paused_crab_sleeps() {
    let start = samples::paused();
    for w in [80, 100, 60] {
        let screen = text(&render(&start, w, 24));
        if w >= FULL_WIDTH {
            assert!(screen.contains("(V)(-,,-)(V)"), "{screen}");
        }
        let words: String = screen
            .lines()
            .skip_while(|l| !l.contains("Paused:"))
            .take_while(|l| !l.trim().is_empty())
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            words.ends_with("13:00 · Esc ends it"),
            "{w}: {words:?}\n{screen}"
        );
    }
    show("d. Paused, 80x24", &text(&render(&start, 80, 24)));
}

/// The title's marks (its non-blank columns) on row `y`: (bold, not bold).
fn bold_columns(buf: &Buffer, y: u16) -> (Vec<u16>, Vec<u16>) {
    let row = text(buf).lines().nth(usize::from(y)).unwrap().to_string();
    let first = (row.width() - row.trim_start().width()) as u16;
    let last = row.width() as u16;
    (first..last)
        .filter(|x| buf[(*x, y)].symbol() != " ")
        .partition(|x| buf[(*x, y)].modifier.contains(Modifier::BOLD))
}

/// The motion: the title lights up from left to right with no colour
/// (frame 0 all muted, bold creeping in from the left, whole from
/// [`SHINE_FRAMES`] on); the claws close on odd frames; the action and
/// the piece in hand bold on even frames only; with no motion every frame
/// draws as a resting one.
#[test]
fn the_frames_of_the_running_screen() {
    let start = samples::running();
    let frame = |f: u32, motion: bool| {
        render(
            &Start {
                frame: f,
                motion,
                ..start.clone()
            },
            80,
            24,
        )
    };
    let accent = Theme::Dark.fg(Role::Accent).unwrap();
    let muted = Theme::Dark.fg(Role::Muted).unwrap();
    let rest = frame(SHINE_FRAMES, true);
    let title = y_of(&text(&rest), "█▀▀");
    let (f0, f1, f6) = (frame(0, true), frame(1, true), frame(6, true));
    for (n, b) in [(0, &f0), (1, &f1), (6, &f6), (SHINE_FRAMES, &rest)] {
        show(&format!("d. Running, frame {n}"), &text(b));
        assert_colour_rules(&format!("frame {n}"), Palette::of(Theme::Dark), b);
        let row = |b: &Buffer| text(b).lines().nth(usize::from(title)).map(str::to_string);
        assert_eq!(row(b), row(&rest), "the same letters at every frame");
    }
    for y in [title, title + 1] {
        let (lit, dark) = bold_columns(&f0, y);
        assert!(lit.is_empty() && !dark.is_empty(), "frame 0: all muted");
        assert!(dark.iter().all(|x| f0[(*x, y)].fg == muted));
        let (lit1, _) = bold_columns(&f1, y);
        let (lit6, dark6) = bold_columns(&f6, y);
        assert!(lit1.len() < lit6.len() && !dark6.is_empty());
        assert!(lit6.iter().max() < dark6.iter().min(), "lit on the left");
        let (lit, dark) = bold_columns(&rest, y);
        assert!(dark.is_empty() && !lit.is_empty(), "lit whole at rest");
        assert!(lit.iter().all(|x| rest[(*x, y)].fg == Color::Reset));
        assert_eq!(bold_columns(&frame(40, true), y), (lit, dark));
    }
    assert!(text(&f1).contains("(v)(o,,o)(v)"));
    assert!(text(&rest).contains("(V)(o,,o)(V)"));
    let screen = text(&rest);
    let (cx, cy) = (x_of(&screen, "▣"), y_of(&screen, "▣"));
    assert!(at(&rest, cx, cy).1.contains(Modifier::BOLD));
    assert!(!at(&f1, cx, cy).1.contains(Modifier::BOLD));
    assert_eq!(at(&f1, cx, cy).0, accent);
    for f in 0..40 {
        assert_eq!(
            frame(f, false),
            rest,
            "frame {f} without motion: resting, lit"
        );
    }
    // The action pulses the same way.
    let a = samples::begin();
    let screen = text(&render(&a, 80, 24));
    let (x, y) = (x_of(&screen, "▶"), y_of(&screen, "▶"));
    let odd = render(
        &Start {
            frame: 13,
            ..a.clone()
        },
        80,
        24,
    );
    assert!(!odd[(x, y)].modifier.contains(Modifier::BOLD));
    assert_eq!(odd[(x, y)].fg, accent);
}

/// Sample c's title at frames 0, 6 and 12: which columns are bold.
#[test]
fn the_title_lights_up_from_left_to_right() {
    let c = samples::before();
    let rest = render(&c, 80, 24);
    let title = y_of(&text(&rest), "█▀▀");
    let mut out = String::new();
    for f in [0, 6, SHINE_FRAMES] {
        let buf = render(
            &Start {
                frame: f,
                ..c.clone()
            },
            80,
            24,
        );
        for y in [title, title + 1] {
            let (lit, dark) = bold_columns(&buf, y);
            let span = |v: &[u16]| match (v.first(), v.last()) {
                (Some(a), Some(b)) => format!("{a}-{b}"),
                _ => "none".to_string(),
            };
            out.push_str(&format!(
                "frame {f}, row {}: bold {}, muted {}\n",
                y - title + 1,
                span(&lit),
                span(&dark)
            ));
        }
    }
    show("c. the title lighting up (columns of its marks)", &out);
    assert!(out.contains("frame 0, row 1: bold none"), "{out}");
    assert!(
        out.contains("frame 12, row 1: bold 29-49, muted none"),
        "{out}"
    );
    assert!(
        out.contains("frame 6, row 1: bold 29-37, muted 39-49"),
        "{out}"
    );
}

/// With an action on screen, the piece in hand gives up the accent: one
/// accent on the screen.
#[test]
fn one_accent_when_there_is_an_action_and_a_piece_in_hand() {
    let start = Start {
        action: Some("press Space to go on".into()),
        ..samples::running()
    };
    let buf = render(&start, 80, 24);
    let screen = text(&buf);
    let (cx, cy) = (x_of(&screen, "▣"), y_of(&screen, "▣"));
    assert_eq!(at(&buf, cx, cy).0, Color::Reset);
    assert!(at(&buf, cx, cy).1.contains(Modifier::BOLD));
    assert_colour_rules("action and hand", Palette::of(Theme::Dark), &buf);
}

/// Narrower than 64 or shorter than 22: the compact form, with no big
/// letters and no crab; the station in words.
#[test]
fn the_compact_form() {
    let buf = render(&samples::running(), 60, 20);
    let screen = text(&buf);
    assert!(screen.contains("cmark to Rust"));
    assert!(screen.contains("Step 3 of 5: move, 7 of 19"));
    assert!(!screen.contains('█') && !screen.contains(",,"));
    assert!(screen.contains("■■■■■■▲■▣□"), "{screen}");
    let begin = text(&render(&samples::begin(), 60, 20));
    assert!(
        begin.contains("Step 1 of 5: check this computer"),
        "{begin}"
    );
    let end = text(&render(&samples::done(), 60, 20));
    assert!(end.contains("All 5 steps done"), "{end}");
    // Full height but too narrow, full width but too short.
    assert!(!text(&render(&samples::running(), 63, 30)).contains(",,"));
    assert!(!text(&render(&samples::running(), 100, 21)).contains(",,"));
    assert!(text(&render(&samples::running(), 64, 22)).contains(",,"));
}

/// When rows run out the empty lines go first, then the note; the action
/// and the keys stay.
#[test]
fn short_windows_drop_the_gaps_then_the_note() {
    let start = Start {
        action: Some("press Space to go on".into()),
        ..samples::paused()
    };
    let rows = |h: u16| text(&render(&start, 60, h));
    let tall = rows(20);
    assert!(tall.contains("Paused:"));
    // 11 rows: the title, the step, the cells, four facts, the action,
    // the note (two lines), the keys; the gaps gone.
    let short = rows(11);
    assert!(!short.lines().any(str::is_empty), "{short}");
    assert!(
        short.contains("Paused:") && short.contains("So far"),
        "{short}"
    );
    let shorter = rows(9);
    assert!(!shorter.contains("Paused:"), "the note went\n{shorter}");
    assert!(shorter.contains("To go") && shorter.contains("▶  press Space"));
    assert!(shorter.lines().last().unwrap().contains("Esc  stop"));
    // Shorter still: the body's last rows go, the action stays.
    let shortest = rows(8);
    assert!(
        !shortest.contains("To go") && shortest.contains("▶  press Space"),
        "{shortest}"
    );
}

/// A sentence on two lines that has room for one only goes whole: its first
/// half would say something else.
#[test]
fn a_sentence_is_never_left_half_said() {
    let start = samples::before();
    let mut whole = 0;
    let mut gone = 0;
    for h in 8..30 {
        let screen = text(&render(&start, 80, h));
        let first = screen.contains("A model writes the Rust, and test programs");
        assert_eq!(
            first,
            screen.contains("up to 3 repairs."),
            "80x{h}:\n{screen}"
        );
        match first {
            true => whole += 1,
            false => gone += 1,
        }
    }
    assert!(whole > 0 && gone > 0, "{whole} whole, {gone} gone");
    // At the usual size there is room for all of it.
    assert!(text(&render(&start, 80, 24)).contains("up to 3 repairs."));
}

/// Where the run will write is kept longer than the other facts, and whole: in
/// a window with less and less room the rows go in this order.
#[test]
fn where_it_is_written_outlasts_the_other_facts() {
    let marks = [
        ("the repairs", "up to 3 repairs."),
        ("Time, cost", "Time, cost"),
        ("the sign-in", "its sign-in is checked"),
        ("Who writes", "Who writes"),
        ("Esc", "Esc stops it after"),
        ("The run", "The run"),
        ("Moves", "Moves"),
        ("Your C", "Your C"),
        ("the heading", "Before you start"),
        ("Written to", "Written to"),
        ("the pieces' line", "19 pieces, in the plan's order"),
    ];
    for w in [80, 64] {
        let mut left: Vec<&str> = marks.iter().map(|(name, _)| *name).collect();
        let mut gone = Vec::new();
        for h in (4..=24).rev() {
            let screen = text(&render(&samples::before(), w, h));
            let said = screen.split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!(
                screen.contains("~/cmark-rust"),
                said.contains("(its own folder; your C stays as it is)"),
                "{w}x{h}:\n{screen}"
            );
            for (name, words) in marks {
                if !said.contains(words) && left.contains(&name) {
                    left.retain(|n| *n != name);
                    gone.push(name);
                }
            }
            show(&format!("before, {w}x{h}"), &screen);
        }
        let order: Vec<&str> = marks.iter().map(|(name, _)| *name).collect();
        assert_eq!(gone, order[..gone.len()], "{w} wide");
        assert!(gone.contains(&"Written to"), "{w} wide: {gone:?}");
    }
}

/// A value too long for the window wraps in its own column, never into
/// the label's; past two lines it is cut at a word with `…`. A `More`
/// line does the same.
#[test]
fn a_long_value_wraps_in_its_column_then_is_cut_at_a_word() {
    let screen = text(&render(&samples::before(), 64, 24));
    show("before, 64x24", &screen);
    let value = x_of(&screen, "~/cmark-rust");
    let lines: Vec<&str> = screen
        .lines()
        .skip_while(|l| !l.contains("~/cmark-rust"))
        .take(2)
        .collect();
    assert!(!lines[0].ends_with('…'), "{lines:?}");
    let second = lines[1];
    assert_eq!(
        second.width() - second.trim_start().width(),
        usize::from(value)
    );
    assert!(second.trim_end().ends_with("is)"), "{second:?}");
    // Three lines' worth: two, the second cut at a word.
    let long = Start {
        rows: vec![
            Row::Fact {
                label: "Who writes".into(),
                value: "one two three four five six seven eight nine ten ".repeat(4),
                state: State::Attention,
            },
            Row::More("alpha beta gamma delta epsilon zeta eta theta ".repeat(4)),
            Row::Fact {
                label: "Next".into(),
                value: "after".into(),
                state: State::Plain,
            },
        ],
        ..samples::before()
    };
    let screen = text(&render(&long, 64, 30));
    show("long values, 64x30", &screen);
    let at = screen
        .lines()
        .position(|l| l.contains("Who writes"))
        .unwrap();
    let rows: Vec<&str> = screen.lines().skip(at).take(5).collect();
    let mark = x_of(&screen, "⚠ one");
    assert_eq!(x_of(&screen, "⚠ one"), mark);
    assert!(
        !rows[0].ends_with('…') && rows[1].ends_with('…'),
        "{rows:?}"
    );
    assert!(!rows[1].ends_with(" …"));
    assert_eq!(
        rows[1].width() - rows[1].trim_start().width(),
        usize::from(mark) + 2
    );
    assert!(rows[2].trim_start().starts_with("alpha") && rows[3].ends_with('…'));
    assert!(rows[4].trim_start().starts_with("Next"), "{rows:?}");
    for r in &rows {
        assert!(r.width() <= 64, "{r:?}");
    }
}

/// A folder wider than the value column breaks after a `/`, its end kept
/// on the second line in the column; one with no `/` breaks where the
/// column ends.
#[test]
fn a_long_folder_keeps_its_end() {
    let folder =
        "/private/var/folders/ll/cdf3f4_53wn80_30vz126pm00000gn/T/harness-tui-tool-reread-87905";
    let long = Start {
        rows: vec![
            Row::Fact {
                label: "Project".into(),
                value: folder.into(),
                state: State::Plain,
            },
            Row::Fact {
                label: "Written to".into(),
                value: "x".repeat(70),
                state: State::Plain,
            },
        ],
        ..samples::begin()
    };
    let screen = text(&render(&long, 80, 24));
    show("a long folder, 80x24", &screen);
    let at = screen.lines().position(|l| l.contains("Project")).unwrap();
    let rows: Vec<&str> = screen.lines().skip(at).take(4).collect();
    let value = x_of(&screen, "/private");
    assert!(rows[0].trim_end().ends_with('/'), "{rows:?}");
    assert_eq!(
        rows[1].width() - rows[1].trim_start().width(),
        usize::from(value)
    );
    let joined = format!("{}{}", rows[0].trim(), rows[1].trim());
    assert!(joined.ends_with(folder), "{rows:?}");
    assert!(!screen.contains('…'), "{screen}");
    assert!(rows[3].trim_start().starts_with('x'), "{rows:?}");
}

/// Every sample at every size from 1 by 1 to 100 by 40, drawn into an
/// area inside a larger buffer: no panic, nothing outside the area.
#[test]
fn every_size_draws_inside_its_area() {
    for (name, start) in samples::all() {
        for f in [0, 1] {
            let start = Start {
                frame: f,
                ..start.clone()
            };
            for w in 1..=100u16 {
                for h in 1..=40u16 {
                    let outer = Rect::new(0, 0, w + 4, h + 4);
                    let mut buf = Buffer::filled(outer, ratatui::buffer::Cell::new("#"));
                    let area = Rect::new(2, 2, w, h);
                    draw(&start, area, &mut buf);
                    for y in 0..outer.height {
                        for x in 0..outer.width {
                            if !area.contains((x, y).into()) {
                                assert_eq!(buf[(x, y)].symbol(), "#", "{name} {w}x{h} at {x},{y}");
                            }
                        }
                    }
                }
            }
        }
    }
}
