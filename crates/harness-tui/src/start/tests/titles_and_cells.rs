//! The start screen's big letters (every glyph, the title for several
//! names) and its cells for many pieces (rows of 60, one bar, the bar's
//! shares). Set `RUHARNESS_SHOW_DRAWINGS=1` to print the drawings.

use super::*;

/// Every big glyph: two rows of the same width, of the block characters
/// and spaces only; the digits told apart from one another.
#[test]
fn every_glyph_has_two_rows_of_equal_width() {
    let chars = ('A'..='Z').chain('0'..='9').chain(['-', '_', '.']);
    for c in chars {
        let (top, bottom) = glyph(c).unwrap_or_else(|| panic!("{c}"));
        assert_eq!(top.width(), bottom.width(), "{c}: {top:?} / {bottom:?}");
        assert!(top.width() > 0);
        for ch in top.chars().chain(bottom.chars()) {
            assert!(matches!(ch, '█' | '▀' | '▄' | ' '), "{c}: {ch:?}");
        }
        assert_eq!(glyph(c.to_ascii_lowercase()), glyph(c));
    }
    let digits: Vec<_> = ('0'..='9').map(|d| glyph(d).unwrap()).collect();
    for (i, a) in digits.iter().enumerate() {
        for b in &digits[i + 1..] {
            assert_ne!(a, b);
        }
    }
    assert_eq!(glyph('+'), None);
    assert_eq!(glyph(' '), None);
}

/// The title for several names: in big letters when every character has
/// a glyph and the name fits, else one bold line.
#[test]
fn the_titles() {
    let names = [
        None,
        Some("lz4"),
        Some("libxml2"),
        Some("zopfli"),
        Some("cJSON"),
        Some("a-very-long-program-name-that-cannot-fit"),
        Some("c++lib"),
    ];
    for name in names {
        let start = Start {
            name: name.map(str::to_string),
            ..samples::before()
        };
        let buf = render(&start, 80, 24);
        let screen = text(&buf);
        let shown = name.unwrap_or("RuHarness");
        let title: String = screen
            .lines()
            .skip_while(|l| l.is_empty())
            .take_while(|l| !l.contains("to Rust"))
            .collect::<Vec<_>>()
            .join("\n");
        show(&format!("the title for {shown}"), &title);
        match big(shown).filter(|(t, _)| t.width() <= 80) {
            Some((top, bottom)) => {
                assert_eq!(title, format!("{}\n{}", top_line(&top), top_line(&bottom)));
            }
            None => {
                assert_eq!(title.trim(), shown, "{screen}");
                let y = y_of(&screen, shown);
                let x = x_of(&screen, shown);
                assert!(buf[(x, y)].modifier.contains(Modifier::BOLD));
            }
        }
    }
    assert!(
        big("a-very-long-program-name-that-cannot-fit")
            .unwrap()
            .0
            .width()
            > 80
    );
    assert!(big("c++lib").is_none());
}

/// A title row as drawn: centred in 80 columns, trimmed at its end.
fn top_line(row: &str) -> String {
    let x = (80 - row.width()) / 2;
    format!("{}{row}", " ".repeat(x)).trim_end().to_string()
}

/// 150 pieces: rows of 60, the words under them; 3,000: one bar 60 wide,
/// each part in proportion, the one needing the person never at zero.
#[test]
fn the_cells_for_many_pieces() {
    let buf = render(&samples::many(150), 80, 24);
    let screen = text(&buf);
    let rows: Vec<&str> = screen
        .lines()
        .filter(|l| l.contains(['■', '□']) && !l.contains("Rust ·"))
        .collect();
    let cells_of = |l: &str| l.trim().chars().count();
    assert_eq!(
        rows.iter().map(|l| cells_of(l)).collect::<Vec<_>>(),
        [60, 60, 30]
    );
    assert!(row_with(&screen, "in Rust · ")
        .trim_start()
        .starts_with(|c: char| c.is_ascii_digit()));
    show(
        "150 pieces",
        &screen
            .lines()
            .filter(|l| l.contains(['■', '□']) || l.contains("in Rust ·"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let start = samples::many(3000);
    let buf = render(&start, 80, 24);
    let screen = text(&buf);
    let bar = screen.lines().find(|l| l.contains('░')).unwrap();
    assert_eq!(bar.trim().chars().count(), 60, "{screen}");
    let y = y_of(&screen, "░");
    let x0 = (bar.width() - bar.trim_start().width()) as u16;
    let colours: Vec<Color> = (x0..x0 + 60).map(|x| buf[(x, y)].fg).collect();
    let n = |c: Color| colours.iter().filter(|x| **x == c).count();
    let (good, attention) = (
        Theme::Dark.fg(Role::Good).unwrap(),
        Theme::Dark.fg(Role::Attention).unwrap(),
    );
    let done = start.cells.iter().filter(|c| **c == Cell::Done).count();
    assert_eq!(n(good), (done * 60 + 1500) / 3000, "in proportion");
    assert!(n(attention) >= 1);
    show(
        "3,000 pieces",
        &screen
            .lines()
            .filter(|l| l.contains('░') || l.contains("in Rust ·"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

/// The bar's shares: in proportion, summing to the width, a part that
/// exists never at zero.
#[test]
fn the_bar_shares_its_columns() {
    assert_eq!(shares([1, 1, 2998], 60), [1, 1, 58]);
    assert_eq!(shares([30, 0, 30], 60), [30, 0, 30]);
    assert_eq!(shares([1, 0, 0], 60), [60, 0, 0]);
    assert_eq!(shares([0, 0, 0], 60), [0, 0, 0]);
    assert_eq!(shares([2, 1, 2], 5), [2, 1, 2]);
    for (a, b, c) in [(1, 2, 3), (999, 1, 0), (7, 7, 7), (1, 0, 59_999)] {
        let s = shares([a, b, c], 60);
        assert_eq!(s.iter().sum::<usize>(), 60);
        for (count, share) in [a, b, c].iter().zip(s) {
            assert_eq!(*count > 0, share > 0, "{a} {b} {c}: {s:?}");
        }
    }
}
