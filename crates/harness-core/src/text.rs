//! Which characters of target- or compiler-derived text never reach a
//! terminal as themselves: shown as `?` by the cockpit's display filter, the
//! CLI's human lines, and the features map's reasons (written and read).

/// A control character (C0, DEL, C1), a bidirectional formatting character
/// (Trojan Source: it would reorder the rest of the line) or an invisible
/// format character (Unicode's Default_Ignorable set: two names that differ
/// would look alike).
pub fn unsafe_to_show(c: char) -> bool {
    c.is_control() || is_bidi_control(c) || is_invisible_format(c)
}

/// `s` as it may be shown: every [`unsafe_to_show`] character as `?`.
pub fn safe_line(s: &str) -> String {
    s.chars()
        .map(|c| if unsafe_to_show(c) { '?' } else { c })
        .collect()
}

/// `json` with every character [`unsafe_to_show`] names written as a
/// `\uXXXX` escape (a pair of them past U+FFFF). serde_json escapes only
/// U+0000–U+001F, `"` and `\`; DEL, the C1 controls, the bidi characters
/// and the invisible format characters would otherwise reach a terminal
/// that shows the stream raw (`tail -f`, a `--json` consumer's log).
/// Outside strings JSON holds only ASCII punctuation, digits and letters,
/// so every such character is inside a string, where the escape means the
/// same character.
pub fn json_safe(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if unsafe_to_show(c) {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Bidirectional formatting characters.
fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// Invisible format characters (a soft hyphen, zero-width spaces and
/// joiners, word joiners, line and paragraph separators, the byte-order
/// mark, the tag block): Default_Ignorable_Code_Point, less the controls
/// and bidi characters filtered above.
fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200D}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// At most this many characters of one shown line, escapes counted as
/// written; a longer line is cut, and `…` marks each cut end.
pub const LINE_CHARS: usize = 120;

/// When a line is too long to show whole, its window starts this many bytes
/// before the one it is shown for (escaped, at most four
/// characters each: always inside [`LINE_CHARS`]).
pub const LINE_LEAD_BYTES: usize = 24;

/// `line` with each byte written by `escape`, cut to [`LINE_CHARS`]: whole
/// when it fits, else from [`LINE_LEAD_BYTES`] before byte `column` on, `…` at
/// each cut end.
pub fn line_window(line: &[u8], column: usize, escape: fn(&[u8]) -> String) -> String {
    let whole = escape(line);
    if whole.chars().count() <= LINE_CHARS {
        return whole;
    }
    let from = column.saturating_sub(LINE_LEAD_BYTES).min(line.len());
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    let mut used = out.chars().count();
    for (i, &byte) in line[from..].iter().enumerate() {
        let piece = escape(&[byte]);
        // Room is kept for the closing `…` while more bytes follow.
        let more = from + i + 1 < line.len();
        if used + piece.len() + usize::from(more) > LINE_CHARS {
            out.push('…');
            return out;
        }
        used += piece.len();
        out.push_str(&piece);
    }
    out
}

/// One line of a person's own C as a terminal shows it: the spaces around it
/// left out, at most 120 characters, a longer one cut around byte
/// `column` with `…` at each cut end, and every byte that does not print
/// escaped as [`escape_bytes`] has it. It stands alone, never between quotes, so
/// `"` and `\` stay as the C has them.
pub fn source_line_shown(line: &[u8], column: usize) -> String {
    let line = line.trim_ascii_end();
    let text = line.trim_ascii_start();
    line_window(text, column.saturating_sub(line.len() - text.len()), bare)
}

/// `bytes` as printable ASCII: a byte from space to `~` as it is (`"` and
/// `\` escaped with `\`), tab and carriage return as `\t` and `\r`, every
/// other byte as `\xNN`.
pub fn escape_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            b' '..=b'~' => out.push(char::from(b)),
            _ => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out
}

/// [`escape_bytes`], with `"` and `\` as they are.
fn bare(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            b'"' | b'\\' => char::from(b).to_string(),
            _ => escape_bytes(&[b]),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_bidi_and_invisible_characters_are_unsafe() {
        for c in [
            '\u{1b}', '\n', '\u{7f}', '\u{9b}', '\u{202E}', '\u{2066}', '\u{200B}', '\u{FEFF}',
        ] {
            assert!(unsafe_to_show(c), "{c:?}");
        }
        for c in ['a', 'é', '日', ' ', '\u{a0}', '€'] {
            assert!(!unsafe_to_show(c), "{c:?}");
        }
    }

    #[test]
    fn json_is_escaped_past_what_serde_does() {
        let json = serde_json::to_string(&"a\u{7f}b\u{9b}c\u{202E}d\u{E0001}e é").unwrap();
        let safe = json_safe(&json);
        assert_eq!(safe, r#""a\u007fb\u009bc\u202ed\udb40\udc01e é""#);
        assert_eq!(
            serde_json::from_str::<String>(&safe).unwrap(),
            "a\u{7f}b\u{9b}c\u{202E}d\u{E0001}e é"
        );
        assert_eq!(json_safe(r#"{"k":"plain"}"#), r#"{"k":"plain"}"#);
    }

    /// A line of C stands alone: its quotes and backslashes as written, its
    /// indent left out, its odd bytes escaped, a long one cut around the
    /// changed text.
    #[test]
    fn a_line_of_the_persons_c_is_shown_as_written() {
        assert_eq!(
            source_line_shown(b"\t  if (c == '\\n') puts(\"x\\ty\");  \r", 6),
            "if (c == '\\n') puts(\"x\\ty\");"
        );
        assert_eq!(
            source_line_shown("a\tb\x1b[2J \u{202e}".as_bytes(), 0),
            "a\\tb\\x1b[2J \\xe2\\x80\\xae"
        );
        assert_eq!(source_line_shown(b"   ", 9), "");
        let long = format!("    {}HERE{}", "a".repeat(200), "b".repeat(200));
        let shown = source_line_shown(long.as_bytes(), 204);
        assert_eq!(shown.chars().count(), LINE_CHARS);
        assert!(
            shown.starts_with("…aaa") && shown.contains("HERE") && shown.ends_with("b…"),
            "{shown}"
        );
    }
}
