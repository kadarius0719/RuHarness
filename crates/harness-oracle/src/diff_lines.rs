//! Where two outputs first differ, as lines a person or a model can read:
//! the line's number, a few lines before it (the same on both sides), and
//! the differing line from each side, each cut to a sane length with its
//! non-printing bytes escaped. Every "printed differently" refusal of the
//! judge says it after its byte position, which alone tells nobody what to
//! look for.

/// At most this many characters of one shown line, escapes counted as
/// written; a longer line is cut, and `…` marks each cut end.
pub(crate) const LINE_CHARS: usize = 120;

/// When a differing line is too long to show whole, its window starts this
/// many bytes before the first differing one (escaped, at most four
/// characters each: always inside [`LINE_CHARS`]).
pub(crate) const LEAD_BYTES: usize = 24;

/// At most this many lines before the differing one are shown with it.
pub(crate) const CONTEXT_LINES: usize = 2;

/// The names of the two outputs compared, in the words' order: `a` is
/// the reference, `b` what is held to it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sides<'a> {
    /// Says what `a` printed: `<a> printed "…"`.
    pub a: &'a str,
    /// Names `b` in the same sentence: `, <b> "…"`.
    pub b: &'a str,
}

/// The two sides of the judge's compares: the C, and the Rust held to it.
pub(crate) const C_AND_RUST: Sides<'static> = Sides {
    a: "the C side",
    b: "the Rust side",
};

/// The words for where `a` and `b` first differ, such as
/// `at line 3, after "x = 1" and "y = 2": the C side printed "z = 3", the
/// Rust side "z = 4"`; empty when they are the same. A side whose output
/// ends before that line printed `nothing (its output ends before it)`;
/// a line that differs from the other only in its line end is marked
/// `(no line end)`.
pub(crate) fn words(a: &[u8], b: &[u8], sides: Sides<'_>) -> String {
    if a == b {
        return String::new();
    }
    let at = crate::first_diff(a, b);
    let start = a[..at]
        .iter()
        .rposition(|&c| c == b'\n')
        .map_or(0, |i| i + 1);
    let number = a[..at].iter().filter(|&&c| c == b'\n').count() + 1;
    let column = at - start;
    let (line_a, line_b) = (line_at(a, start), line_at(b, start));
    let same_text = matches!((line_a, line_b), (Some(x), Some(y)) if x.text == y.text);
    let shown = |line: Option<Line<'_>>| match line {
        None => "nothing (its output ends before it)".to_string(),
        Some(line) => {
            let mark = if same_text && !line.ended {
                " (no line end)"
            } else {
                ""
            };
            format!("\"{}\"{mark}", window(line.text, column))
        }
    };
    let context: Vec<String> = context_lines(&a[..start])
        .into_iter()
        .map(|l| format!("\"{}\"", window(l, 0)))
        .collect();
    let after = match context.as_slice() {
        [] => String::new(),
        [one] => format!(", after {one}"),
        [rest @ .., last] => format!(", after {} and {last}", rest.join(", ")),
    };
    format!(
        "at line {number}{after}: {} printed {}, {} {}",
        sides.a,
        shown(line_a),
        sides.b,
        shown(line_b)
    )
}

/// One line of an output.
#[derive(Debug, Clone, Copy)]
struct Line<'a> {
    /// Its bytes, without its line end.
    text: &'a [u8],
    /// It has a line end (`\n`).
    ended: bool,
}

/// The line of `out` starting at `start`; `None` when `out` ends there.
fn line_at(out: &[u8], start: usize) -> Option<Line<'_>> {
    let rest = out.get(start..).filter(|r| !r.is_empty())?;
    Some(match rest.iter().position(|&c| c == b'\n') {
        Some(end) => Line {
            text: &rest[..end],
            ended: true,
        },
        None => Line {
            text: rest,
            ended: false,
        },
    })
}

/// The last [`CONTEXT_LINES`] lines of `before` (every line of it ended),
/// in order.
fn context_lines(before: &[u8]) -> Vec<&[u8]> {
    let Some(body) = before.strip_suffix(b"\n") else {
        return Vec::new();
    };
    let mut lines: Vec<&[u8]> = body.rsplit(|&c| c == b'\n').take(CONTEXT_LINES).collect();
    lines.reverse();
    lines
}

/// `line` escaped and cut to [`LINE_CHARS`]: whole when it fits, else
/// from [`LEAD_BYTES`] before byte `column` on (from its start for a column
/// that near it), `…` at each cut end.
fn window(line: &[u8], column: usize) -> String {
    window_with(line, column, escape)
}

/// [`window`], each byte written by `escape`.
fn window_with(line: &[u8], column: usize, escape: fn(&[u8]) -> String) -> String {
    let whole = escape(line);
    if whole.chars().count() <= LINE_CHARS {
        return whole;
    }
    let from = column.saturating_sub(LEAD_BYTES).min(line.len());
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
/// escaped as in the lines above. It stands alone, never between quotes, so
/// `"` and `\` stay as the C has them.
pub fn source_line_shown(line: &[u8], column: usize) -> String {
    let line = line.trim_ascii_end();
    let text = line.trim_ascii_start();
    window_with(text, column.saturating_sub(line.len() - text.len()), bare)
}

/// `bytes` as printable ASCII: a byte from space to `~` as it is (`"` and
/// `\` escaped with `\`), tab and carriage return as `\t` and `\r`, every
/// other byte as `\xNN`.
fn escape(bytes: &[u8]) -> String {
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

/// [`escape`], with `"` and `\` as they are.
fn bare(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            b'"' | b'\\' => char::from(b).to_string(),
            _ => escape(&[b]),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn w(a: &str, b: &str) -> String {
        words(a.as_bytes(), b.as_bytes(), C_AND_RUST)
    }

    #[test]
    fn the_same_outputs_have_no_words() {
        assert_eq!(w("a\nb\n", "a\nb\n"), "");
    }

    #[test]
    fn the_differing_line_comes_with_its_number_and_the_lines_before_it() {
        assert_eq!(
            w(
                "one\ntwo\nthree\nsize 16\nend\n",
                "one\ntwo\nthree\nsize 80\nend\n"
            ),
            "at line 4, after \"two\" and \"three\": the C side printed \"size 16\", the Rust \
             side \"size 80\""
        );
        assert_eq!(
            w("x\ny 1\n", "x\ny 2\n"),
            "at line 2, after \"x\": the C side printed \"y 1\", the Rust side \"y 2\""
        );
        assert_eq!(
            w("a 1\n", "a 2\n"),
            "at line 1: the C side printed \"a 1\", the Rust side \"a 2\""
        );
        // The sides are the caller's.
        let sides = Sides {
            a: "the C plainly",
            b: "under the memory checker",
        };
        assert_eq!(
            words(b"n 1\n", b"n 2\n", sides),
            "at line 1: the C plainly printed \"n 1\", under the memory checker \"n 2\""
        );
    }

    #[test]
    fn a_side_that_ended_or_lacks_a_line_end_says_so() {
        assert_eq!(
            w("a\nb\n", "a\n"),
            "at line 2, after \"a\": the C side printed \"b\", the Rust side nothing (its \
             output ends before it)"
        );
        assert_eq!(
            w("", "x\n"),
            "at line 1: the C side printed nothing (its output ends before it), the Rust side \
             \"x\""
        );
        assert_eq!(
            w("a\nb\n", "a\nb"),
            "at line 2, after \"a\": the C side printed \"b\", the Rust side \"b\" (no line end)"
        );
        // A line cut short is shown as it is, without the mark.
        assert_eq!(
            w("ab", "abc\n"),
            "at line 1: the C side printed \"ab\", the Rust side \"abc\""
        );
    }

    #[test]
    fn non_printing_bytes_are_escaped() {
        assert_eq!(
            words(
                b"q\"\\\t\r\x00\xff 1\n",
                b"q\"\\\t\r\x00\xff 2\n",
                C_AND_RUST
            ),
            "at line 1: the C side printed \"q\\\"\\\\\\t\\r\\x00\\xff 1\", the Rust side \
             \"q\\\"\\\\\\t\\r\\x00\\xff 2\""
        );
    }

    #[test]
    fn a_long_line_is_cut_around_its_first_difference() {
        let head = "h".repeat(300);
        let tail = "t".repeat(300);
        let a = format!("{head}A{tail}\n");
        let b = format!("{head}B{tail}\n");
        let words = w(&a, &b);
        let shown = |c: char| {
            format!(
                "\"…{}{c}{}…\"",
                "h".repeat(LEAD_BYTES),
                "t".repeat(LINE_CHARS - 2 - LEAD_BYTES - 1)
            )
        };
        assert_eq!(
            words,
            format!(
                "at line 1: the C side printed {}, the Rust side {}",
                shown('A'),
                shown('B')
            )
        );
        // Each shown line is at most LINE_CHARS characters.
        assert_eq!(shown('A').chars().count(), LINE_CHARS + 2);
        // Near its start, a long line is shown from it.
        let a = format!("A{tail}\n");
        let b = format!("B{tail}\n");
        assert!(w(&a, &b).contains(&format!("\"A{}…\"", "t".repeat(LINE_CHARS - 2))));
        // A long context line is cut from its start.
        let a = format!("{tail}\nx 1\n");
        let b = format!("{tail}\nx 2\n");
        assert!(
            w(&a, &b).starts_with(&format!("at line 2, after \"{}…\":", "t".repeat(119))),
            "{}",
            w(&a, &b)
        );
    }

    #[test]
    fn escapes_never_push_a_line_past_the_cap() {
        let line = vec![0u8; 400];
        let mut other = line.clone();
        other[200] = 1;
        let mut a = line;
        a.push(b'\n');
        other.push(b'\n');
        let words = words(&a, &other, C_AND_RUST);
        let first = words.split('"').nth(1).unwrap_or_default();
        assert!(first.chars().count() <= LINE_CHARS, "{first}");
        // The differing byte is inside the window.
        let second = words.split('"').nth(3).unwrap_or_default();
        assert!(second.contains("\\x01"), "{second}");
    }
}
