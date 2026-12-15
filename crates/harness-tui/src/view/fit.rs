//! Fitting words into the room a row has (the owner's rule, 2026-12-15):
//! nothing is cut in the middle of a word. A line that does not fit is
//! given in a shorter form that does ([`first_fitting`]; the journey line's
//! own, `crate::journey::Journey::spans`),
//! else cut at a word boundary with `…` after its last whole word
//! ([`word_cut`]); only a single word wider than the row is cut inside it.
//! A list row's name outlives its state ([`name_and_state`]): the state is
//! shortened to its short form first ([`short_state`]), then dropped (its
//! mark stays), and only then is the name shortened.

use super::{clip, display, middle, width_of};
use ratatui::style::Style;
use ratatui::text::Span;

/// What a cut line never ends on before its `…`: the space it was cut at,
/// and the separators that only lead into the words left out.
const TRAIL: &[char] = &[' ', ',', ';', ':', '·', '—', '–', '(', '/', '='];

/// Where already-filtered `text` is cut so that it and a `…` fit `width`:
/// after its last whole word that fits (the separators before the cut
/// trimmed), or inside its first word when no whole word fits. `None` when
/// it fits whole — or when only its trailing blanks do not (they are cut,
/// with no `…`: nothing was left out).
pub(super) fn word_cut(text: &str, width: usize) -> Option<Cut> {
    if width_of(text) <= width {
        return None;
    }
    if width_of(text.trim_end()) <= width {
        return Some(Cut {
            at: clip(text, width).len(),
            mark: false,
        });
    }
    let room = width.saturating_sub(1);
    let fit = clip(text, room).len();
    let head = &text[..fit];
    let boundary = if text[fit..].starts_with(' ') {
        Some(fit)
    } else {
        head.rfind(' ')
    };
    let at = boundary
        .map(|i| head[..i].trim_end_matches(TRAIL).len())
        .filter(|&i| i > 0)
        .unwrap_or(fit);
    // A bracket left open goes with the words it held: `Features…`, never
    // `Features (none…`.
    let mut at = match unclosed(&text[..at]) {
        Some(open) => Some(text[..open].trim_end_matches(TRAIL).len())
            .filter(|&i| i > 0)
            .unwrap_or(at),
        None => at,
    };
    // A small word that only leads into what was left out goes with it:
    // `check is on…`, not `check is on, the…`.
    while let Some(space) = text[..at].rfind(' ') {
        if !LEADS_ON.contains(&&text[space + 1..at]) {
            break;
        }
        let before = text[..space].trim_end_matches(TRAIL).len();
        if before == 0 {
            break;
        }
        at = before;
    }
    Some(Cut { at, mark: true })
}

/// Words that lead into the next one: a cut line does not end on them.
const LEADS_ON: &[&str] = &[
    "a", "an", "and", "as", "at", "by", "for", "from", "into", "its", "of", "or", "the", "then",
    "to", "with",
];

/// Where the last `(` of `text` that is not closed in it starts.
fn unclosed(text: &str) -> Option<usize> {
    let mut open: Vec<usize> = Vec::new();
    for (i, c) in text.char_indices() {
        match c {
            '(' => open.push(i),
            ')' => {
                open.pop();
            }
            _ => {}
        }
    }
    open.pop()
}

/// A cut: the bytes kept, and whether a `…` follows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cut {
    /// The bytes of the text kept.
    pub at: usize,
    /// Something was left out: a `…` follows.
    pub mark: bool,
}

/// `raw` filtered and fitted to `width` by [`word_cut`].
pub(super) fn words(raw: &str, width: usize) -> String {
    let text = display::line(raw);
    if width == 0 {
        return String::new();
    }
    match word_cut(&text, width) {
        None => text,
        Some(Cut { at, mark: false }) => text[..at].to_string(),
        Some(Cut { at, mark: true }) => format!("{}…", &text[..at]),
    }
}

/// Styled pieces of one line, filtered, fitted to `width` by [`word_cut`]
/// over the whole line: the `…` takes the style of the piece it ends.
pub(super) fn spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    let pieces: Vec<(String, Style)> = spans
        .into_iter()
        .map(|s| (display::line(&s.content), s.style))
        .collect();
    let whole: String = pieces.iter().map(|(t, _)| t.as_str()).collect();
    let cut = if width == 0 {
        Some(Cut { at: 0, mark: false })
    } else {
        word_cut(&whole, width)
    };
    let Some(cut) = cut else {
        return pieces
            .into_iter()
            .map(|(t, style)| Span::styled(t, style))
            .collect();
    };
    let mut left = cut.at;
    let mut out = Vec::new();
    let mut last = Style::default();
    for (text, style) in pieces {
        if left == 0 {
            break;
        }
        let take = text.len().min(left);
        left -= take;
        last = style;
        out.push(Span::styled(text[..take].to_string(), style));
    }
    if cut.mark {
        out.push(Span::styled("…", last));
    }
    out
}

/// The first of `forms` (longest first) whose filtered text fits `width`;
/// else the last, cut by [`word_cut`].
pub(super) fn first_fitting(forms: &[String], width: usize) -> String {
    forms
        .iter()
        .map(|f| display::line(f))
        .find(|f| width_of(f) <= width)
        .unwrap_or_else(|| words(forms.last().map_or("", String::as_str), width))
}

/// A list row's name and its state in `room` columns, and the blank
/// columns between them. The name stays whole for as long as it can: the
/// state is given in the first of its `forms` (longest first) that fits
/// beside the whole name; when none does it is dropped — the row's mark
/// still says it — unless `keep` (a row with no mark, whose word is its
/// only sign: its shortest form stays). Only then is the name shortened,
/// by `cut` (to the columns it is given).
pub(super) fn name_and_state(
    name: &str,
    forms: &[String],
    room: usize,
    keep: bool,
    cut: impl Fn(usize) -> String,
) -> (String, usize, String) {
    let name = display::line(name);
    let name_w = width_of(&name);
    let mut shown: Vec<String> = Vec::new();
    for f in forms.iter().map(|f| display::line(f)) {
        if !f.is_empty() && !shown.contains(&f) {
            shown.push(f);
        }
    }
    for f in &shown {
        let w = width_of(f);
        if name_w + 1 + w <= room {
            return (name, room - name_w - w, f.clone());
        }
    }
    match shown.last() {
        Some(last) if keep => {
            let w = width_of(last);
            if w + 2 <= room {
                let name = cut(room - w - 1);
                let pad = room.saturating_sub(width_of(&name) + w);
                (name, pad, last.clone())
            } else {
                (String::new(), 0, words(last, room))
            }
        }
        _ if name_w <= room => (name, 0, String::new()),
        _ => (cut(room), 0, String::new()),
    }
}

/// A name cut to `width`, in the middle, its ending kept: a single word, a
/// file or an id inside it (`u-check…sum`: its two ends tell it apart); a
/// phrase between whole words (`Compress… gzip`), else after its last
/// whole word (`Features…`).
pub(super) fn name_cut(name: &str, width: usize) -> String {
    let text = display::line(name);
    if width_of(&text) <= width {
        return text;
    }
    if !text.contains(' ') {
        return middle(&text, width);
    }
    let parts: Vec<&str> = text.split(' ').collect();
    let n = parts.len();
    let mut best: Option<String> = None;
    for i in 1..n {
        let head = parts[..i].join(" ");
        let head = head.trim_end_matches(TRAIL);
        if head.is_empty() || unclosed(head).is_some() {
            continue;
        }
        for j in (i + 1)..n {
            let tail = parts[j..].join(" ");
            if tail.is_empty() || tail.matches(')').count() > tail.matches('(').count() {
                continue;
            }
            let candidate = format!("{head}… {tail}");
            let w = width_of(&candidate);
            if w <= width && best.as_ref().is_none_or(|b| width_of(b) < w) {
                best = Some(candidate);
            }
        }
    }
    best.unwrap_or_else(|| words(&text, width))
}

/// A state word's shorter form for a narrow row, when it has one: `needs a
/// decision` → `decide`, `not scanned yet` → `not scanned`, a count in
/// words (`18/19 in Rust`) → the count, a row of counts (`⚠19 ✓0/19`) →
/// its last (how far it moved).
pub(super) fn short_state(word: &str) -> Option<String> {
    let short = match word {
        "needs a decision" => "decide",
        "not scanned yet" => "not scanned",
        "fuzzer, not a tool" | "fuzzer driver, not a tool" => "fuzzer",
        "to re-check here" => "re-check",
        "changed since scan" => "changed",
        "no exported functions" => "no exports",
        "not in the plan" => "not planned",
        "no test program" => "no test",
        _ => {
            if let Some(count) = word.strip_suffix(" in Rust") {
                return (!count.contains(' ')).then(|| count.to_string());
            }
            // A row of counts: each a mark and a number (an aside in
            // brackets, `(+1 ✓?)`, left out).
            let (word, aside) = match word.find(" (") {
                Some(at) if word.ends_with(')') => (&word[..at], true),
                _ => (word, false),
            };
            let tokens: Vec<&str> = word.split(' ').collect();
            let counts = (tokens.len() > 1 || aside)
                && tokens
                    .iter()
                    .all(|t| !t.is_empty() && !t.chars().any(char::is_alphabetic) && t.len() <= 12);
            return counts.then(|| tokens[tokens.len() - 1].to_string());
        }
    };
    Some(short.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line too long for its row ends after a whole word, with `…`, the
    /// separator before the cut dropped; one that fits is whole; a single
    /// word wider than the row is cut inside it (nothing else can show).
    #[test]
    fn a_line_is_cut_after_a_whole_word() {
        let status = "Ready. Last: Accept t-lzg — done (2 s): its whole-program check is on, \
                      the program run with its input file alone";
        assert_eq!(words(status, 200), status);
        let cut = words(status, 60);
        assert_eq!(
            cut,
            "Ready. Last: Accept t-lzg — done (2 s): its whole-program…"
        );
        assert!(width_of(&cut) <= 60);
        // The separator before a cut goes with the words left out.
        assert_eq!(words("done (1 s): its check", 13), "done (1 s)…");
        assert_eq!(words("one, two, three", 10), "one, two…");
        // A small word that leads into the words left out goes with them.
        assert_eq!(
            words("the check is on, the program run with its input", 24),
            "the check is on…"
        );
        assert_eq!(words("alpha · beta gamma", 12), "alpha…");
        // One long word: cut inside it, as nothing else could show.
        assert_eq!(words("/a/very/long/path/of/one/word", 10), "/a/very/l…");
        // A bracket left open goes with the words it held.
        assert_eq!(words("Features (none yet)", 16), "Features…");
        assert_eq!(
            words("Rust  read (src/ffi.rs:12) and more words", 30),
            "Rust  read (src/ffi.rs:12)…"
        );
        // Trailing blanks that do not fit are no cut: no mark.
        assert_eq!(words("fits   ", 4), "fits");
        assert_eq!(words("anything", 0), "");
        // Never a cut mid-word when a whole word fits.
        for width in 8..status.len() {
            let got = words(status, width);
            assert!(width_of(&got) <= width, "{width}: {got}");
            let kept = got.trim_end_matches('…');
            assert!(
                status.starts_with(kept),
                "{width}: {got} is not the line's start"
            );
            let next = status[kept.len()..].chars().next();
            assert!(
                got == status || matches!(next, Some(' ' | ',' | ':' | '·' | '—' | '(')),
                "{width}: {got} ends inside a word"
            );
        }
    }

    /// The pieces of a styled line are cut by the whole line's words; the
    /// `…` takes the style of the piece it ends.
    #[test]
    fn styled_pieces_are_cut_by_the_whole_lines_words() {
        let bold = Style::default().add_modifier(ratatui::style::Modifier::BOLD);
        let line = vec![
            Span::raw("Map, Configure and Accept program "),
            Span::styled("✓", bold),
            Span::raw(" · then: scan, plan, and each piece"),
        ];
        let got: String = spans(line.clone(), 60)
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(
            got,
            "Map, Configure and Accept program ✓ · then: scan, plan…"
        );
        let cut = spans(line.clone(), 36);
        let words: String = cut.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(words, "Map, Configure and Accept program ✓…");
        assert_eq!(cut.last().map(|s| s.style), Some(bold));
        let whole = spans(line, 80);
        assert_eq!(whole.len(), 3);
    }

    /// The first form that fits, else the last cut after a word.
    #[test]
    fn the_first_form_that_fits_is_given() {
        let forms = [
            "cjson · tool t-test · its one piece that can move is not in Rust yet".to_string(),
            "cjson · tool t-test · 0/1 in Rust".to_string(),
            "cjson · tool t-test".to_string(),
        ];
        assert_eq!(first_fitting(&forms, 80), forms[0]);
        assert_eq!(first_fitting(&forms, 40), forms[1]);
        assert_eq!(first_fitting(&forms, 25), forms[2]);
        assert_eq!(first_fitting(&forms, 15), "cjson · tool…");
    }

    fn row(name: &str, forms: &[&str], room: usize, keep: bool) -> (String, usize, String) {
        let forms: Vec<String> = forms.iter().map(|f| f.to_string()).collect();
        name_and_state(name, &forms, room, keep, |w| name_cut(name, w))
    }

    /// A row keeps its name whole: its state goes short first, then goes
    /// (its mark says it), and only then is the name cut, in the middle.
    #[test]
    fn a_rows_name_outlives_its_state() {
        // Room for both.
        assert_eq!(
            row("cJSON.c", &["no test program", "no test"], 24, false),
            ("cJSON.c".into(), 2, "no test program".into())
        );
        // The short form beside the whole name.
        assert_eq!(
            row("cJSON.c", &["no test program", "no test"], 18, false),
            ("cJSON.c".into(), 4, "no test".into())
        );
        // No form fits: the state goes, the name stays whole.
        assert_eq!(
            row("cJSON.c", &["no test program", "no test"], 12, false),
            ("cJSON.c".into(), 0, String::new())
        );
        // Only then the name is cut, in the middle, its ending kept.
        assert_eq!(
            row("t-benchmark", &["needs a decision", "decide"], 9, false),
            ("t-be…mark".into(), 0, String::new())
        );
        // A row with no mark keeps its shortest word; its name gives way.
        assert_eq!(
            row("u-checksum", &["re-check due", "recheck"], 15, true),
            ("u-c…sum".into(), 1, "recheck".into())
        );
        // A phrase is cut in the middle between whole words, its ending
        // kept; else after a whole word.
        assert_eq!(
            row("◂ Back to the project view", &[], 20, false),
            ("◂ Back… project view".into(), 0, String::new())
        );
        assert_eq!(name_cut("Compress to gzip", 14), "Compress… gzip");
        assert_eq!(name_cut("Compress to zlib", 14), "Compress… zlib");
        assert_eq!(name_cut("Features (none yet)", 16), "Features…");
        assert_eq!(name_cut("Features (none yet)", 19), "Features (none yet)");
    }

    #[test]
    fn states_have_short_forms() {
        assert_eq!(short_state("needs a decision").as_deref(), Some("decide"));
        assert_eq!(
            short_state("not scanned yet").as_deref(),
            Some("not scanned")
        );
        assert_eq!(short_state("18/19 in Rust").as_deref(), Some("18/19"));
        assert_eq!(short_state("⚠19 ✓0/19").as_deref(), Some("✓0/19"));
        assert_eq!(short_state("✗1 ⚠1 ✓2/14 (+1 ✓?)").as_deref(), Some("✓2/14"));
        assert_eq!(short_state("✓0/13 (+1 ✓?)").as_deref(), Some("✓0/13"));
        assert_eq!(short_state("✓18/19").as_deref(), None);
        assert_eq!(short_state("links"), None);
        assert_eq!(short_state("did not link"), None);
    }
}
