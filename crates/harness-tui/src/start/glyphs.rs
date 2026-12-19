//! The big letters of the start screen's title: two rows tall, made of the
//! block characters `█ ▀ ▄` and spaces, one space between letters.

use unicode_width::UnicodeWidthStr;

/// The big glyph of `c` (top row, bottom row), both rows the same width;
/// lower case is drawn as upper case. `None`: the title has no glyph for
/// it, and the name is drawn as plain text instead.
pub fn glyph(c: char) -> Option<(&'static str, &'static str)> {
    Some(match c.to_ascii_uppercase() {
        'A' => ("▄▀█", "█▀█"),
        'B' => ("█▄▄", "█▄█"),
        'C' => ("█▀▀", "█▄▄"),
        'D' => ("█▀▄", "█▄▀"),
        'E' => ("█▀▀", "██▄"),
        'F' => ("█▀▀", "█▀ "),
        'G' => ("█▀▀", "█▄█"),
        'H' => ("█ █", "█▀█"),
        'I' => ("█", "█"),
        'J' => ("  █", "█▄█"),
        'K' => ("█▄▀", "█ █"),
        'L' => ("█  ", "█▄▄"),
        'M' => ("█▀▄▀█", "█ ▀ █"),
        'N' => ("█▄ █", "█ ▀█"),
        'O' => ("█▀█", "█▄█"),
        'P' => ("█▀█", "█▀▀"),
        'Q' => ("█▀█", "▀▀█"),
        'R' => ("█▀█", "█▀▄"),
        'S' => ("█▀", "▄█"),
        'T' => ("▀█▀", " █ "),
        'U' => ("█ █", "█▄█"),
        'V' => ("█ █", "▀▄▀"),
        'W' => ("█ █ █", "▀▄▀▄▀"),
        'X' => ("▀▄▀", "█ █"),
        'Y' => ("█▄█", " █ "),
        'Z' => ("▀█", "█▄"),
        // The digits: each told apart from every other (0 is drawn as O).
        '0' => ("█▀█", "█▄█"),
        '1' => ("▀█", " █"),
        '2' => ("▀▀█", "█▄▄"),
        '3' => ("▀▀█", "▄██"),
        '4' => ("█ █", "▀▀█"),
        '5' => ("█▀▀", "▄▄█"),
        '6' => ("█▀▀", "█▄█"),
        '7' => ("▀▀█", "  █"),
        '8' => ("█▀█", "███"),
        '9' => ("█▀█", "▀▀█"),
        '-' => ("▄▄", "  "),
        '_' => ("  ", "▄▄"),
        '.' => (" ", "▄"),
        _ => return None,
    })
}

/// `name` in big letters (top row, bottom row), or `None` when a character
/// has no glyph (or the name is empty).
pub fn big(name: &str) -> Option<(String, String)> {
    if name.is_empty() {
        return None;
    }
    let mut top = String::new();
    let mut bottom = String::new();
    for (i, c) in name.chars().enumerate() {
        let (t, b) = glyph(c)?;
        if i > 0 {
            top.push(' ');
            bottom.push(' ');
        }
        top.push_str(t);
        bottom.push_str(b);
    }
    debug_assert_eq!(top.width(), bottom.width());
    Some((top, bottom))
}
