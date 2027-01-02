//! Drawing (docs/COCKPIT-WRAPPER-DESIGN.md §1, §3, §5, §6): the Files tree,
//! the View of the selection, the two activity rows, the hint bar and the
//! overlays (menu, dialog, details, help, verdict, diff). Every piece of
//! target-, model- or harness-derived text goes through the display filter
//! ([`crate::display`]) before it reaches the terminal; widths are measured
//! per grapheme exactly as ratatui draws them; only visible rows are built;
//! the view never reads the ledger itself. Each clickable region is recorded
//! in [`App::hits`] as it is drawn (the mouse of Build B uses them).

use crate::app::{
    attempt_tags, provenance_words, shell_line, short_id, App, CodeLine, Confirm, Focus, Hit,
    LayoutMode, Menu, Mode, PairView, Tone,
};
use crate::display::{self, Sanitizer};
use crate::featmap;
use crate::files::{self, FileState, UnitState};
use crate::highlight::{Class, Pieces};
use crate::menu::MODEL_SEPARATOR;
use crate::model::UnitView;
use crate::narrate::{check_words, elapsed_words, not_run_why};
use crate::speed;
use crate::theme::{self, Role};
use crate::tree::{Row, RowKind, Selection};
use ratatui::buffer::CellWidth;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

/// Below this many columns one pane shows at a time (Files or View).
pub const SINGLE_PANE_BELOW: u16 = 80;
/// The Files / Project pane is as wide as its longest row needs, at least
/// this, at most a third of the screen (docs/COCKPIT-WRAPPER-DESIGN.md §9.4).
pub const FILES_MIN: u16 = 30;
/// Its least width where the screen leaves the View no more, and the least
/// a `files_width` in cockpit.toml may set.
pub const FILES_FLOOR: u16 = 24;
/// The C and the Rust sit side by side when the View is at least this wide.
pub const SPLIT_VIEW_MIN: u16 = 78;
/// The dialog's width (narrower terminals get what they have).
pub const DIALOG_COLUMNS: u16 = 76;

mod chat_pane;
/// Words fitted to a row: never cut mid-word; a name outlives its state.
mod fit;
/// The popups read like the panes (§9.8, as built (e)).
mod popup;
pub(crate) mod project_pane;
pub use chat_pane::{state_word, CHAT_COLUMN_FROM, CHAT_COLUMN_MAX, VIEW_KEEPS};

// The roles (crate::theme): every style the view draws is one of these.

/// Secondary text, still readable (never dim).
fn muted() -> Style {
    theme::style(Role::Muted)
}

/// A heading: bold, no colour.
fn bold() -> Style {
    theme::style(Role::Heading)
}

/// The one accent: the Next step's label, the recommended menu item.
fn accent() -> Style {
    theme::style(Role::Accent)
}

/// A pane title or an in-pane section heading.
fn section_role() -> Style {
    theme::style(Role::Section)
}

/// The bottom status line, and a running command's progress.
fn status() -> Style {
    theme::style(Role::Status)
}

/// The "Last: …" words: the status line's, or a state that wants the person
/// when the last command paused on a hand-off or a Re-check of the pieces
/// behind stopped at one; the failing colour when a real-inputs check found
/// a run that differs, or a write of the Rust program did not match (a
/// result, said as a state); the good colour when that write wrote its
/// folder.
fn last_style(app: &App) -> Style {
    if app.last_bad {
        bad()
    } else if app.last_good {
        good()
    } else if app.last_waiting || app.last_stopped {
        attention()
    } else {
        status()
    }
}

/// An informational line: neither a state nor the next step.
fn notice() -> Style {
    theme::style(Role::Notice)
}

/// A secondary label beside or under what it describes.
fn label_role() -> Style {
    theme::style(Role::Label)
}

/// A good state, beside its mark or word.
fn good() -> Style {
    theme::style(Role::Good)
}

/// A failed state, beside its mark or word.
fn bad() -> Style {
    theme::style(Role::Bad)
}

/// A state that wants a look, beside its mark or word.
fn attention() -> Style {
    theme::style(Role::Attention)
}

/// The selected row.
fn selected_row() -> Style {
    theme::style(Role::Selected)
}

/// A greyed menu item (its reason beside it, muted).
fn disabled() -> Style {
    theme::style(Role::Disabled)
}

/// An unfocused pane's frame.
fn border() -> Style {
    theme::style(Role::Border)
}

fn tone(t: Tone) -> Style {
    match t {
        Tone::Plain => Style::default(),
        Tone::Good => good(),
        Tone::Bad => bad(),
        Tone::Warn => attention(),
        Tone::Dim => muted(),
    }
}

/// Code is plain text: keywords bold, comments muted. Colour is kept for
/// states (theme rules: colour never decorates).
fn class_style(class: Class) -> Style {
    match class {
        Class::Keyword => bold(),
        Class::Comment => muted().add_modifier(Modifier::ITALIC),
        Class::Plain
        | Class::Name
        | Class::Attribute
        | Class::Constant
        | Class::Function
        | Class::Punctuation
        | Class::String
        | Class::Type => Style::default(),
    }
}

/// A state glyph's colour (a glyph AND a word are always shown: colour is
/// never the only signal).
fn glyph_style(glyph: &str) -> Style {
    match glyph {
        "✗" | "?" => bad(),
        "⚠" | "!" | "◐" | "⚑" | "↻" => attention(),
        "✓" | "◉" | "✓?" => good(),
        // A piece being written: plain, nothing is wrong.
        "…" => Style::default(),
        _ => muted(),
    }
}

/// A "Next: …" line (the Project view's "Next: …") wrapped to
/// `width`: its label in the accent, the rest bold.
fn next_step(line: &str, width: usize) -> Vec<Line<'static>> {
    let mut lines = wrapped(line, width, bold());
    if let Some(first) = lines.first_mut() {
        if let [span] = first.spans.as_slice() {
            for label in ["Next step:", "Next:"] {
                if let Some(rest) = span.content.strip_prefix(label) {
                    let rest = rest.to_string();
                    *first = Line::from(vec![
                        Span::styled(label, accent()),
                        Span::styled(rest, bold()),
                    ]);
                    break;
                }
            }
        }
    }
    lines
}

/// The Next line of `next` wrapped to `width`: `Next:` in the accent, the
/// sentence bold, and — when Space does its step — ` — press Space` in the
/// hint's own style, never bold (docs/COCKPIT-WRAPPER-DESIGN.md §9.8).
/// The ending names the key that does it from where the keyboard is: in the
/// chat Space types, so it reads ` — Tab to the list, then Space` there.
pub(crate) fn next_rows(app: &App, next: &crate::next::Advice, width: usize) -> Vec<Line<'static>> {
    // The finished line kept to two rows (an 80-column screen): first
    // without "the program builds with cargo alone", then with its folder
    // cut in the middle.
    let shorter;
    let next = if next.text.starts_with(crate::app::ALL_IN_RUST_WORDS)
        || next.text.starts_with(crate::next::FINISHED_LEAD)
    {
        let suffix = if app.space_does(next) {
            app.space_suffix()
        } else {
            ""
        };
        let fits = |l: &str| word_wrap(&format!("Next: {l}{suffix}"), width).len() <= 2;
        shorter = crate::next::Advice {
            text: crate::app::finished_line_in(&next.text, fits),
            ..next.clone()
        };
        &shorter
    } else {
        next
    };
    let line = next.line();
    if !app.space_does(next) {
        return next_step(&line, width);
    }
    next_line_rows(&line, app.space_suffix(), width)
}

/// A Next line `line` and its Space ending `suffix`, wrapped to `width`:
/// `Next:` in the accent, the sentence bold, the ending in the hint's own
/// style, never bold.
fn next_line_rows(line: &str, suffix: &str, width: usize) -> Vec<Line<'static>> {
    let rows = word_wrap(&format!("{line}{suffix}"), width);
    // The suffix's words end the last rows: each row split where they begin.
    let mut rest = suffix.trim_start().to_string();
    let mut split = vec![None; rows.len()];
    for (i, row) in rows.iter().enumerate().rev() {
        if rest.is_empty() {
            break;
        }
        if let Some(head) = row.strip_suffix(rest.as_str()) {
            split[i] = Some(head.len());
            rest.clear();
        } else if rest.ends_with(row.as_str()) {
            split[i] = Some(0);
            rest.truncate(rest.len() - row.len());
            rest = rest.trim_end().to_string();
        } else {
            break;
        }
    }
    rows.into_iter()
        .zip(split)
        .enumerate()
        .map(|(i, (row, at))| {
            let at = at.unwrap_or(row.len());
            let (head, tail) = row.split_at(at);
            let mut spans = Vec::new();
            match head.strip_prefix("Next:").filter(|_| i == 0) {
                Some(rest) => {
                    spans.push(Span::styled("Next:", accent()));
                    spans.push(Span::styled(rest.to_string(), bold()));
                }
                None if !head.is_empty() => spans.push(Span::styled(head.to_string(), bold())),
                None => {}
            }
            if !tail.is_empty() {
                spans.push(Span::styled(tail.to_string(), label_role()));
            }
            Line::from(spans)
        })
        .collect()
}

/// A "Heading: …" line wrapped to `width`: its words up to the first `:` in
/// the section role, the rest plain.
fn headed(line: &str, width: usize) -> Vec<Line<'static>> {
    let mut lines = wrapped(line, width, Style::default());
    if let Some(first) = lines.first_mut() {
        if let [span] = first.spans.as_slice() {
            if let Some(at) = span.content.find(':') {
                let (head, rest) = span.content.split_at(at + 1);
                *first = Line::from(vec![
                    Span::styled(head.to_string(), bold()),
                    Span::raw(rest.to_string()),
                ]);
            }
        }
    }
    lines
}

/// Every grapheme of already-filtered `text` with the cells ratatui draws
/// it in, so a padded column is exactly as wide on screen as measured here;
/// `f` returns `false` to stop.
fn graphemes(text: &str, mut f: impl FnMut(&str, usize) -> bool) {
    let span = Span::raw(text);
    for g in span.styled_graphemes(Style::default()) {
        if !f(g.symbol, usize::from(g.symbol.cell_width())) {
            break;
        }
    }
}

/// `raw` through the display filter, cut to `width` display columns.
fn safe(raw: &str, width: usize) -> String {
    clip(&display::line(raw), width)
}

/// Already-filtered text cut to `width` display columns.
fn clip(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut col = 0;
    graphemes(text, |g, w| {
        if col + w > width {
            return false;
        }
        out.push_str(g);
        col += w;
        true
    });
    out
}

/// `raw` filtered and fitted to `width`: whole, else cut after its last
/// whole word that fits, ending in `…` ([`fit::word_cut`]: never mid-word).
fn ellipsis(raw: &str, width: usize) -> String {
    fit::words(raw, width)
}

fn width_of(text: &str) -> usize {
    let mut n = 0;
    graphemes(text, |_, w| {
        n += w;
        true
    });
    n
}

/// Already-filtered `text` cut into rows of at most `width` cells.
fn hard_wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut rows = vec![String::new()];
    let mut col = 0;
    graphemes(text, |g, w| {
        if col > 0 && col + w > width {
            rows.push(String::new());
            col = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push_str(g);
        }
        col += w;
        true
    });
    rows
}

/// `raw` filtered, then word-wrapped to `width` (long words hard-wrapped).
fn word_wrap(raw: &str, width: usize) -> Vec<String> {
    let text = display::line(raw);
    let width = width.max(1);
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        let candidate = if row.is_empty() {
            word.to_string()
        } else {
            format!("{row} {word}")
        };
        if width_of(&candidate) <= width {
            row = candidate;
            continue;
        }
        if !row.is_empty() {
            rows.push(std::mem::take(&mut row));
        }
        if width_of(word) > width {
            let mut parts = hard_wrap(word, width);
            row = parts.pop().unwrap_or_default();
            rows.extend(parts);
        } else {
            row = word.to_string();
        }
    }
    rows.push(row);
    rows
}

/// Raw text → filtered, word-wrapped rows of `width`, all in `style`.
fn wrapped(raw: &str, width: usize, style: Style) -> Vec<Line<'static>> {
    word_wrap(raw, width)
        .into_iter()
        .map(|row| Line::from(Span::styled(row, style)))
        .collect()
}

/// A dialog's height for `rows` rows of words on a screen `screen` rows
/// high: its rows and the two pinned at the bottom, within the screen —
/// rows beyond a u16 (a long answer) never wrap the count (fix check 2,
/// finding 7).
fn dialog_height(rows: usize, screen: u16) -> u16 {
    u16::try_from(rows)
        .unwrap_or(u16::MAX)
        .saturating_add(4)
        .min(screen.saturating_sub(2))
        .max(6)
}

/// A chat answer's rows in a dialog `width` columns wide (§3.2): every
/// line whole — filtered, hard-wrapped, its indentation kept — behind a
/// gutter only the cockpit writes: a line's first row carries its number,
/// the rows that go on with it none. No answer can pass a line of its own
/// off as the rest of the line above (review SAF-2; fix check N1).
pub(crate) fn answer_rows(text: &str, width: usize) -> Vec<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let digits = lines.len().to_string().len();
    let body = width.saturating_sub(digits + 2).max(1);
    let mut rows = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        // A CRLF line's `\r` shown as ␍, not as the filter's `?` (fix
        // check 2, finding 7): the harness files it as it is.
        let (line, cr) = match line.strip_suffix('\r') {
            Some(l) => (l, "␍"),
            None => (*line, ""),
        };
        let line = format!("{}{cr}", Sanitizer::default().push(line));
        for (j, row) in hard_wrap(&line, body).into_iter().enumerate() {
            rows.push(if j == 0 {
                format!("{:>digits$}│ {row}", i + 1)
            } else {
                format!("{:>digits$}┆ {row}", "")
            });
        }
    }
    rows
}

/// Highlighted raw pieces of one line → spans at most `width` columns wide,
/// the first `skip` columns scrolled away (horizontal scroll). A line cut at
/// the right ends with a dim `›`. Returns the spans and the columns used.
fn fit(pieces: &Pieces, width: usize, skip: usize) -> (Vec<Span<'static>>, usize) {
    let mut san = Sanitizer::default();
    let mut budget = display::MAX_LINE_BYTES;
    let mut col = 0; // columns of the line seen so far
    let mut used = 0; // columns drawn
    let mut spans = Vec::new();
    let mut cut = false;
    'pieces: for (class, raw) in pieces {
        if budget == 0 {
            break;
        }
        let mut end = raw.len().min(budget);
        while !raw.is_char_boundary(end) {
            end -= 1;
        }
        budget -= end;
        let text = san.push(&raw[..end]);
        let mut piece = String::new();
        let mut stop = false;
        graphemes(&text, |g, w| {
            if col < skip {
                // A wide grapheme straddling the edge shows as spaces.
                if col + w > skip {
                    piece.push_str(&" ".repeat(col + w - skip));
                    used += col + w - skip;
                }
                col += w;
                return true;
            }
            if used + w > width {
                stop = true;
                return false;
            }
            piece.push_str(g);
            used += w;
            col += w;
            true
        });
        if !piece.is_empty() {
            spans.push(Span::styled(piece, class_style(*class)));
        }
        if stop {
            cut = true;
            break 'pieces;
        }
    }
    if cut && width > 0 {
        // Make room for the cut mark.
        while used + 1 > width {
            let Some(last) = spans.pop() else { break };
            let text = last.content.to_string();
            let keep = clip(&text, width_of(&text).saturating_sub(used + 1 - width));
            used = used - width_of(&text) + width_of(&keep);
            if !keep.is_empty() {
                spans.push(Span::styled(keep, last.style));
            }
        }
        spans.push(Span::styled("›", muted()));
        used += 1;
    }
    (spans, used)
}

/// The spans of one cell of a side: gutter + code, a link, a note, or the
/// filler of the shorter side. Always exactly `width` columns.
fn cell(line: Option<&CodeLine>, gutter: usize, width: usize, skip: usize) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let used = match line {
        None => {
            spans.push(Span::styled(clip("~", width), muted()));
            width.min(1)
        }
        Some(CodeLine::Code { number, pieces }) => {
            let g = clip(
                &format!("{number:>w$} ", w = gutter.saturating_sub(1)),
                width,
            );
            let gw = width_of(&g);
            spans.push(Span::styled(g, muted()));
            let (code, cw) = fit(pieces, width.saturating_sub(gw), skip);
            spans.extend(code);
            gw + cw
        }
        Some(CodeLine::Link(text)) => {
            let t = safe(text, width);
            let w = width_of(&t);
            spans.push(Span::styled(
                t,
                Style::default().add_modifier(Modifier::UNDERLINED),
            ));
            w
        }
        Some(CodeLine::Note(text)) => {
            let t = safe(text, width);
            let w = width_of(&t);
            spans.push(Span::styled(t, muted().add_modifier(Modifier::ITALIC)));
            w
        }
    };
    if used < width {
        spans.push(Span::raw(" ".repeat(width - used)));
    }
    spans
}

fn gutter_of(lines: &[CodeLine]) -> usize {
    lines
        .iter()
        .filter_map(|l| match l {
            CodeLine::Code { number, .. } => Some(*number),
            _ => None,
        })
        .max()
        .map_or(0, |n| n.to_string().len() + 1)
}

/// How a pair is laid out: C beside Rust, C above Rust, or the C alone (a
/// unit with no Rust yet: no `~` column beside it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sides {
    /// Side by side.
    Wide,
    /// C first, then Rust.
    Stacked,
    /// The C alone.
    COnly,
}

impl Sides {
    fn of(wide: bool) -> Sides {
        if wide {
            Sides::Wide
        } else {
            Sides::Stacked
        }
    }
}

/// Rows one pair takes: a heading, the body, a rule (wide, or the C
/// alone); two headings, both sides, a rule (stacked).
fn pair_height(p: &PairView, sides: Sides) -> usize {
    match sides {
        Sides::Wide => 2 + p.c.len().max(p.rust.len()),
        Sides::Stacked => 3 + p.c.len() + p.rust.len(),
        Sides::COnly => 2 + p.c.len(),
    }
}

/// Row `r` (0-based, `< pair_height`) of one pair.
fn pair_row(
    p: &PairView,
    (gc, gr): (usize, usize),
    r: usize,
    width: usize,
    sides: Sides,
    skip: usize,
) -> Line<'static> {
    let last = pair_height(p, sides) - 1;
    if r == last {
        return Line::from(Span::styled("─".repeat(width), muted()));
    }
    if sides == Sides::COnly {
        if r == 0 {
            return Line::from(Span::styled(
                ellipsis(&format!("C  {}", p.c_title), width),
                bold(),
            ));
        }
        return Line::from(cell(p.c.get(r - 1), gc, width, skip));
    }
    if sides == Sides::Wide {
        let left = (width.saturating_sub(3)) / 2;
        let right = width.saturating_sub(3 + left);
        if r == 0 {
            let lt = ellipsis(&format!("C  {}", p.c_title), left);
            let lw = width_of(&lt);
            return Line::from(vec![
                Span::styled(lt, bold()),
                Span::raw(" ".repeat(left.saturating_sub(lw))),
                Span::styled(" ⇄ ", muted()),
                Span::styled(ellipsis(&format!("Rust  {}", p.rust_title), right), bold()),
            ]);
        }
        let i = r - 1;
        let mut spans = cell(p.c.get(i), gc, left, skip);
        spans.push(Span::styled(" │ ", muted()));
        spans.extend(cell(p.rust.get(i), gr, right, skip));
        return Line::from(spans);
    }
    let heading = |lead: &'static str, text: &str| {
        Line::from(vec![
            Span::styled(lead, muted()),
            Span::styled(ellipsis(text, width.saturating_sub(5)), bold()),
        ])
    };
    let c_end = 1 + p.c.len();
    if r == 0 {
        heading("C    ", &p.c_title)
    } else if r < c_end {
        Line::from(cell(p.c.get(r - 1), gc, width, skip))
    } else if r == c_end {
        heading("Rust ", &p.rust_title)
    } else {
        Line::from(cell(p.rust.get(r - c_end - 1), gr, width, skip))
    }
}

/// The pairs' rows `[from, from + height)`, built only for those rows, plus
/// the first row of each pair and the total row count.
pub fn pair_window(
    pairs: &[PairView],
    width: usize,
    sides: Sides,
    from: usize,
    height: usize,
    skip: usize,
) -> (Vec<Line<'static>>, Vec<usize>, usize) {
    if pairs.is_empty() {
        let rows = if from == 0 && height > 0 {
            vec![Line::from(Span::styled("no function pairs", muted()))]
        } else {
            Vec::new()
        };
        return (rows, Vec::new(), 1);
    }
    let mut starts = Vec::with_capacity(pairs.len());
    let mut total = 0;
    for p in pairs {
        starts.push(total);
        total += pair_height(p, sides);
    }
    let end = from.saturating_add(height).min(total);
    let mut rows = Vec::with_capacity(end.saturating_sub(from));
    let mut i = starts.partition_point(|s| *s <= from).saturating_sub(1);
    let mut row = from;
    let mut gutters = None;
    while row < end && i < pairs.len() {
        let local = row - starts[i];
        if local < pair_height(&pairs[i], sides) {
            let g =
                *gutters.get_or_insert_with(|| (gutter_of(&pairs[i].c), gutter_of(&pairs[i].rust)));
            rows.push(pair_row(&pairs[i], g, local, width, sides, skip));
            row += 1;
        } else {
            i += 1;
            gutters = None;
        }
    }
    (rows, starts, total)
}

/// The first index of a `rows`-long window over `len` items that keeps
/// `sel` in view, moving as little as possible from `offset`.
fn follow(len: usize, rows: usize, sel: usize, offset: usize) -> usize {
    if len <= rows || rows == 0 {
        return 0;
    }
    let offset = offset.min(len - rows);
    if sel < offset {
        sel
    } else if sel >= offset + rows {
        sel + 1 - rows
    } else {
        offset
    }
}

// ----- the Files pane ---------------------------------------------------------

/// A symbol's name without the scanner's `<file>::` prefix of a static.
pub fn short_symbol(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// A node's name in the tree.
fn node_name(app: &App, sel: &Selection) -> String {
    match sel {
        // The tool open, beside the project: in a project of several tools
        // the screen says whose ledger it shows.
        Selection::Project => {
            let folder = app
                .config
                .target
                .file_name()
                .map_or_else(|| "project".into(), |n| n.to_string_lossy().into_owned());
            match &app.config.tool {
                Some(id) => format!("{folder} · tool {id}"),
                None => folder,
            }
        }
        Selection::Dir(d) => format!("{}/", d.rsplit('/').next().unwrap_or(d)),
        Selection::File(p) => p.rsplit('/').next().unwrap_or(p).to_string(),
        Selection::Function(_, name) => format!("{}()", short_symbol(name)),
        Selection::Units => format!("Pieces ({})", app.snapshot.piece_count()),
        Selection::Unit(id) => id.clone(),
        Selection::Crate(_) => "Rust".into(),
        Selection::Attempt(_, id) => short_id(id),
        Selection::Features => match &app.features.group {
            featmap::Group::NoFile => "Features (none yet)".into(),
            featmap::Group::Invalid(_) => "Features (error)".into(),
            featmap::Group::Valid => format!("Features ({})", app.features.features.len()),
        },
        Selection::Feature(id) => feature_row_name(app, id),
        Selection::Speed => app.speed.label(),
        Selection::Inputs => app.snapshot.inputs.label(),
        Selection::RustProgram => app.rust_program_label(),
        Selection::MapProject
        | Selection::Program(_)
        | Selection::Tool(_)
        | Selection::NotCompiled(_)
        | Selection::ProjectHome
        | Selection::ProjectGroup(_) => project_pane::node_name(app, sel),
    }
}

/// A feature's name in the tree: the person's words, filtered; when two
/// cut names would read the same, the id replaces the tail (§8.3).
fn feature_row_name(app: &App, id: &str) -> String {
    let name_of = |f: &featmap::FeatureView| display::line(&f.name);
    let Some(f) = app.features.feature(id) else {
        return id.to_string();
    };
    let name = name_of(f);
    let cut: String = name.chars().take(FEATURE_NAME_ROOM).collect();
    let collides = app.features.features.iter().any(|g| {
        g.id != f.id
            && name_of(g)
                .chars()
                .take(FEATURE_NAME_ROOM)
                .collect::<String>()
                == cut
    });
    if collides && name.chars().count() > FEATURE_NAME_ROOM.saturating_sub(id.len() + 2) {
        let keep = FEATURE_NAME_ROOM.saturating_sub(id.len() + 2);
        format!("{} ·{id}", name.chars().take(keep).collect::<String>())
    } else {
        name
    }
}

/// The room a feature's name has in the tree at 80 columns (§8.3).
const FEATURE_NAME_ROOM: usize = 14;

/// The tool row's compact counts: the tree's rollup, its share in Rust
/// counted in pieces that can move once there is a plan — the count every
/// sentence about moving uses (the whole-journey check, item 4).
fn project_counts(app: &App) -> String {
    let mut r = app.files.rollup("");
    if !app.snapshot.units.is_empty() {
        // A piece verified with no recorded origin is in Rust: counted
        // among the done, never a second time.
        let (pieces, done, _) = crate::explain::piece_counts(app);
        r.migrated = done;
        r.migratable = pieces;
        r.origin_unknown = 0;
    }
    r.text()
}

/// The "Needs attention" list's one line for `n` pieces whose last check
/// was made elsewhere.
pub(crate) fn made_elsewhere_words(n: usize) -> String {
    format!("{n} pieces were last checked elsewhere, not here")
}

/// A folder's rollup: its files' states, and, once there is a plan, its
/// share in Rust counted as the title counts it — the pieces in the folder
/// that can move, and of them those in Rust (the checker's walk of
/// 2026-12-15: `src/ ✓0/4` stood beside the title's `0/3 in Rust`, the
/// folder counting files, the piece holding main among them).
pub(crate) fn dir_rollup(app: &App, dir: &str) -> files::Rollup {
    let mut r = app.files.rollup(dir);
    if !app.snapshot.units.is_empty() {
        let here = app.files.pieces_in(dir);
        let (pieces, done, _) = crate::explain::piece_counts_of(app, |i| here.contains(&i));
        r.migrated = done;
        r.migratable = pieces;
        r.origin_unknown = 0;
        r.in_pieces = true;
    }
    r
}

/// The tool row's counts in words, for the View's title: the same counts,
/// the share in Rust said as [`crate::explain::moved_words`] once there is
/// a plan.
fn project_count_words(app: &App) -> String {
    let mut r = app.files.rollup("");
    if app.snapshot.units.is_empty() {
        return r.words();
    }
    r.migratable = 0;
    r.origin_unknown = 0;
    // A piece in Rust whose check was made elsewhere is said by
    // the moved words (fix 5 of the newcomer walk): not a second time as
    // needing attention.
    let elsewhere: usize = (0..app.files.units.len())
        .filter(|i| crate::explain::in_rust_not_checked_here(app, *i))
        .map(|i| {
            app.files
                .files
                .iter()
                .filter(|f| f.state == FileState::Owned(i))
                .count()
        })
        .sum();
    r.attention = r.attention.saturating_sub(elsewhere);
    // The pieces due a re-check, counted in pieces as the moved words are.
    r.recheck = app
        .files
        .units
        .iter()
        .filter(|i| matches!(i.state, UnitState::RecheckDue(_)))
        .count();
    let rest = r.words();
    // How far it is, first: a narrow title cuts the end.
    let moved = crate::explain::moved_words_of(app);
    if rest.is_empty() {
        moved
    } else {
        format!("{moved} · {rest}")
    }
}

/// A row's glyph and state word (a rollup for the project and directories).
fn row_label(app: &App, sel: &Selection) -> (&'static str, String) {
    match sel {
        Selection::Project => ("", project_counts(app)),
        Selection::Dir(d) => ("", dir_rollup(app, d).text()),
        Selection::Units | Selection::Features | Selection::Speed => app.node_label(sel),
        Selection::Attempt(u, a) => {
            let (_, word) = app.node_label(sel);
            let unit = app.snapshot.unit(u);
            let glyph = match unit
                .and_then(|x| x.attempt(a))
                .map(|x| x.record.outcome.as_str())
            {
                Some("green") => "✓",
                Some("in-progress") if unit.is_some_and(|u| u.left(a).is_some()) => "–",
                Some("in-progress") => "◐",
                Some(_) => "✗",
                None => "",
            };
            (glyph, word)
        }
        _ => app.node_label(sel),
    }
}

fn tree_row(app: &App, row: &Row, width: usize) -> Line<'static> {
    let indent = "  ".repeat(row.depth);
    let sel = match &row.kind {
        RowKind::Note(text) => {
            return Line::from(Span::styled(
                ellipsis(&format!("{indent}  {text}"), width),
                notice(),
            ));
        }
        RowKind::Heading(text) => {
            return Line::from(Span::styled(
                ellipsis(&format!("{indent}{text}"), width),
                section_role(),
            ));
        }
        // A file holding a `main` that did not compile: a program's row,
        // its mark and its state at the right.
        RowKind::Failed(sel) => {
            let path = match sel {
                Selection::NotCompiled(p) => display::line(p),
                _ => String::new(),
            };
            let path = path.as_str();
            let lead = indent.clone();
            let word = "did not compile";
            let room = width.saturating_sub(width_of(&lead) + 2);
            // The path beside the word; else its file name, which is the
            // row's name by the rule of every row ([`fit::name_and_state`]):
            // whole before the word, the word dropped (its mark stays)
            // before the name is cut, in the middle.
            let (name, pad, word_text) = if width_of(path) + 1 + word.len() <= room {
                let pad = room - width_of(path) - word.len();
                (path.to_string(), pad, word.to_string())
            } else {
                let file = path.rsplit('/').next().unwrap_or(path);
                fit::name_and_state(file, &[word.to_string()], room, false, |w| middle(file, w))
            };
            let mut spans = vec![
                Span::raw(lead),
                Span::styled("✗ ", glyph_style("✗")),
                Span::raw(name),
            ];
            if !word_text.is_empty() {
                spans.push(Span::raw(" ".repeat(pad)));
                spans.push(Span::styled(word_text, muted()));
            }
            return Line::from(spans);
        }
        RowKind::Node(sel) => sel,
    };
    // The Project view's rows do not fold, but for its groups: no marker
    // column, the group's own mark.
    let marker = if app.in_project_view() && !row.expandable {
        ""
    } else if !row.expandable {
        "  "
    } else if row.open {
        "▾ "
    } else {
        "▸ "
    };
    let (glyph, word) = row_label(app, sel);
    let internal = matches!(sel, Selection::Function(..)) && word == "internal";
    let lead = format!("{indent}{marker}");
    let glyph_text = if glyph.is_empty() {
        String::new()
    } else {
        format!("{glyph} ")
    };
    let name = node_name(app, sel);
    let head = width_of(&lead) + width_of(&glyph_text);
    let room = width.saturating_sub(head);
    // The owner's rule for every list (2026-12-15, [`fit::name_and_state`]):
    // the name stays whole for as long as it can; the state word goes to its
    // short form first (`no test`, `decide`, `not scanned`), then goes — its
    // mark says it, and the View's title says it in words — and only then
    // is the name cut: in the middle (`u-check…sum`), a phrase after a
    // word; the project row keeps its tool's name whole (§9.4). A state
    // with no mark keeps its shortest word: it is its only sign (review
    // USE-6).
    let cut = |room: usize| match sel {
        Selection::Project => project_name_fit(app, room),
        // The row back has a short form of its own before it is cut (the
        // checker's walk of 2026-12-15: "◂ Back… project view").
        Selection::ProjectHome => fit::name_cut(project_pane::BACK_SHORT, room),
        _ => fit::name_cut(&name, room),
    };
    let short = match sel {
        Selection::Feature(id) => app
            .features
            .feature(id)
            .map(|f| f.state.short_word().to_string()),
        Selection::Unit(_) | Selection::File(_) => {
            let info = match sel {
                Selection::File(p) => match app.files.file(p).map(|f| &f.state) {
                    Some(FileState::Owned(u)) => app.files.units.get(*u),
                    _ => None,
                },
                _ => app.owning_unit(sel).and_then(|u| app.files.units.get(u)),
            };
            info.map(files::UnitInfo::short_word)
        }
        _ => None,
    };
    let forms: Vec<String> = if internal || word.is_empty() {
        Vec::new()
    } else {
        [Some(word.clone()), short, fit::short_state(&word)]
            .into_iter()
            .flatten()
            .collect()
    };
    let keep = glyph.is_empty() && matches!(sel, Selection::Unit(_) | Selection::File(_));
    let (mut name_text, pad, word_text) = fit::name_and_state(&name, &forms, room, keep, cut);
    // A file-list target's tree greys the project's other files, and a
    // folder holding only those.
    let not_in_tool = |f: &files::FileInfo| f.state == FileState::NotInTool;
    let greyed = match sel {
        Selection::File(p) => app.files.file(p).is_some_and(not_in_tool),
        Selection::Dir(d) => {
            let prefix = format!("{d}/");
            let mut under = app
                .files
                .files
                .iter()
                .filter(|f| f.path.starts_with(&prefix))
                .peekable();
            under.peek().is_some() && under.all(not_in_tool)
        }
        _ => false,
    };
    let mut name_style = if internal || greyed {
        muted()
    } else {
        Style::default()
    };
    // The tree's groups head their sections (`Units (n)`, `Features (n)`,
    // `Speed`) in the section role; one with a state mark before it (the
    // project's row) is bold, its mark carrying the colour. A group with
    // nothing in it yet is a row, not a heading: plain, its state words in
    // the label role (`Features (none yet)`, `Speed — not set up`); the
    // Project view's action rows are plain (§9.7).
    let empty_group = match sel {
        Selection::Features if matches!(app.features.group, featmap::Group::NoFile) => {
            Some("Features")
        }
        Selection::Speed if matches!(app.speed.group, speed::Group::NoFile) => Some("Speed"),
        _ => None,
    };
    let mut state_tail = None;
    let mut tail_style = label_role();
    if let Some(head) = empty_group {
        if let Some(rest) = name_text.strip_prefix(head) {
            state_tail = Some(rest.to_string());
            name_text = head.to_string();
        }
    } else if matches!(sel, Selection::Inputs) {
        // `Inputs` heads its row; its state's words say the state, in the
        // colour other rows give it (good, failing, out of date).
        if let Some(rest) = name_text.strip_prefix(crate::inputs::ROW_NAME) {
            state_tail = Some(rest.to_string());
            name_text = crate::inputs::ROW_NAME.to_string();
        }
        name_style = section_role();
        tail_style = inputs_row_style(app.snapshot.inputs.row());
    } else if matches!(sel, Selection::RustProgram) {
        // `Program` heads its row as `Inputs` does; its state's words in
        // the colour that says the state (written good, changed out of
        // date).
        if let Some(rest) = name_text.strip_prefix(crate::rust_program::ROW_NAME) {
            state_tail = Some(rest.to_string());
            name_text = crate::rust_program::ROW_NAME.to_string();
        }
        name_style = section_role();
        tail_style = rust_program_row_style(app.rust_program_row());
    } else if matches!(
        sel,
        Selection::Units | Selection::Features | Selection::Speed | Selection::ProjectGroup(_)
    ) && glyph.is_empty()
    {
        name_style = section_role();
    } else if matches!(sel, Selection::Project) {
        name_style = name_style.add_modifier(Modifier::BOLD);
    }
    let mut spans = vec![
        Span::styled(lead, label_role()),
        Span::styled(glyph_text, glyph_style(glyph)),
        Span::styled(name_text, name_style),
    ];
    if let Some(tail) = state_tail {
        spans.push(Span::styled(tail, tail_style));
    }
    if !word_text.is_empty() {
        spans.push(Span::raw(" ".repeat(pad)));
        spans.push(Span::styled(word_text, muted()));
    }
    Line::from(spans)
}

/// The colour of the Inputs row's state words: good when the runs of a
/// report that is up to date and made here agreed, each accepted piece's
/// Rust in the program; failing when one differed (or the program did not
/// link); out of date (the colour of a row that wants a look) for every
/// other report; else the label's.
fn inputs_row_style(row: crate::inputs::Row) -> Style {
    use crate::inputs::Row;
    match row {
        Row::Agree => good(),
        Row::Differ | Row::NoLink => bad(),
        Row::PieceInC
        | Row::Perhaps
        | Row::NoneCompared
        | Row::NoRun
        | Row::RunAgain
        | Row::Differed
        | Row::Elsewhere
        | Row::Unreadable
        | Row::MoreWays => attention(),
        Row::NotRun | Row::NotYet(_) => label_role(),
    }
}

/// The colour of the Program row's state words: good once written and up
/// to date, the colour of a row that wants a look (the Inputs row's "run
/// again") when a piece changed since; else the label's.
fn rust_program_row_style(row: crate::rust_program::Row) -> Style {
    use crate::rust_program::Row;
    match row {
        Row::Written => good(),
        Row::Changed => attention(),
        Row::NotYet | Row::ToWrite => label_role(),
    }
}

/// The columns a tree row needs to show whole: its indent and fold mark,
/// its mark, its name, two spaces and its state word or counts (a note
/// wraps, and is not counted).
fn row_need(app: &App, row: &Row) -> usize {
    let indent = 2 * row.depth;
    match &row.kind {
        RowKind::Note(_) => 0,
        RowKind::Heading(text) => indent + width_of(&display::line(text)),
        RowKind::Failed(sel) => {
            let path = match sel {
                Selection::NotCompiled(p) => display::line(p),
                _ => String::new(),
            };
            indent + 2 + width_of(&path) + 2 + 15
        }
        RowKind::Node(sel) => {
            let marker = if app.in_project_view() && !row.expandable {
                0
            } else {
                2
            };
            let (glyph, word) = row_label(app, sel);
            let glyph_w = if glyph.is_empty() {
                0
            } else {
                width_of(glyph) + 1
            };
            let word_w = if word.is_empty() {
                0
            } else {
                2 + width_of(&display::line(&word))
            };
            indent + marker + glyph_w + width_of(&display::line(&node_name(app, sel))) + word_w
        }
    }
}

/// The columns the widest tree row needs ([`row_need`] over every row).
pub fn rows_need(app: &App) -> usize {
    app.rows.iter().map(|r| row_need(app, r)).max().unwrap_or(0)
}

/// The widest row's need, kept on the app for the frames that follow
/// while nothing a row says changes (`App::labels_steady`, set by the event
/// loop for a frame due only to a clock on screen): every other frame
/// measures the rows again, as before the cache. The fill does not
/// measure when the pane's width is fixed in cockpit.toml.
fn cache_rows_need(app: &mut App) {
    let key = (app.rows_gen, app.in_project_view());
    let kept = app
        .rows_need
        .filter(|&(gen, project, _)| app.labels_steady && (gen, project) == key);
    app.rows_need = match kept {
        Some(k) => Some(k),
        None if app.files_width.is_none() => Some((key.0, key.1, rows_need(app))),
        None => None,
    };
    app.labels_steady = false;
}

/// The Files / Project pane's width on a screen `screen` columns wide
/// (§9.4): `files_width` from cockpit.toml when set (within
/// [`FILES_FLOOR`] and half the screen); else as wide as its longest row
/// needs, within [`FILES_MIN`] and a third of the screen, growing only while
/// the View keeps its 80 columns ([`FILES_FLOOR`] under 100 columns).
pub fn files_width(app: &App, screen: u16) -> u16 {
    if let Some(n) = app.files_width {
        return n.clamp(FILES_FLOOR, (screen / 2).max(FILES_FLOOR));
    }
    let need = match app.rows_need {
        Some((gen, project, need)) if gen == app.rows_gen && project == app.in_project_view() => {
            need
        }
        _ => rows_need(app),
    };
    let need = u16::try_from(need).unwrap_or(u16::MAX).saturating_add(2);
    // It grows to a third of the screen while the View keeps its 80; it
    // never shrinks under 30 from 100 columns (24 under them).
    let lower = if screen >= 100 {
        FILES_MIN
    } else {
        FILES_FLOOR
    };
    let upper = (screen / 3)
        .min(screen.saturating_sub(VIEW_KEEPS))
        .max(lower);
    need.clamp(lower, upper)
}

/// `text` cut in the middle to `width` columns (`u-check…sum`): a name's
/// two ends tell it apart (§9.4).
fn middle(raw: &str, width: usize) -> String {
    let text = display::line(raw);
    if width_of(&text) <= width {
        return text;
    }
    if width < 3 {
        return ellipsis(&text, width);
    }
    let keep = width - 1;
    let tail_w = keep / 2;
    let head_w = keep - tail_w;
    let chars: Vec<char> = text.chars().collect();
    let mut head = String::new();
    for c in &chars {
        if width_of(&format!("{head}{c}")) > head_w {
            break;
        }
        head.push(*c);
    }
    let mut tail: Vec<char> = Vec::new();
    for c in chars.iter().rev() {
        let t: String = std::iter::once(*c)
            .chain(tail.iter().rev().copied())
            .collect();
        if width_of(&t) > tail_w {
            break;
        }
        tail.insert(0, *c);
    }
    let tail: String = tail.into_iter().collect();
    format!("{head}…{tail}")
}

/// The project row's name cut to `width`: the tool's name is kept whole
/// (§9.4) — the word "tool" goes first (`cmark · t-src-main`), then the
/// folder gives way from its front (`…zg-map · t-benchmark`), then the
/// folder goes; only a tool's name wider than the row is cut, in the
/// middle.
fn project_name_fit(app: &App, width: usize) -> String {
    let name = display::line(&node_name(app, &Selection::Project));
    if width_of(&name) <= width {
        return name;
    }
    match name.split_once(" · tool ") {
        Some((folder, tool)) => {
            let shorter = format!("{folder} · {tool}");
            if width_of(&shorter) <= width {
                return shorter;
            }
            let tail = format!(" · {tool}");
            let room = width.saturating_sub(width_of(&tail));
            if room < 4 {
                return middle(tool, width);
            }
            let chars: Vec<char> = folder.chars().collect();
            let mut kept: Vec<char> = Vec::new();
            for c in chars.iter().rev() {
                let t: String = std::iter::once(*c)
                    .chain(kept.iter().rev().copied())
                    .collect();
                if width_of(&t) + 1 > room {
                    break;
                }
                kept.insert(0, *c);
            }
            format!("…{}{tail}", kept.into_iter().collect::<String>())
        }
        None => middle(&name, width),
    }
}

/// A pane's frame: the focused pane's in the section colour, bold, in every
/// theme (bold alone did not show where the frame is the terminal's own
/// colour); the others in the border role.
pub(crate) fn focused_border() -> Style {
    section_role().add_modifier(Modifier::BOLD)
}

fn pane_block(title: String, focused: bool) -> Block<'static> {
    let mut block = Block::default().borders(Borders::ALL);
    if focused {
        block = block
            .border_style(focused_border())
            .title(Span::styled(title, section_role().patch(selected_row())));
    } else {
        block = block
            .border_style(border())
            .title(Span::styled(title, section_role()));
    }
    block
}

/// The designed themes draw each pane's top border row as a title band and
/// put one blank column between the panes (docs/COCKPIT-WRAPPER-DESIGN.md
/// §9.7); the terminal and mono themes keep the plain frame.
pub(crate) fn bands() -> bool {
    matches!(
        theme::current().theme,
        theme::Theme::Dark | theme::Theme::Light
    )
}

/// The title band (§9.7), over a pane's frame just drawn in `area`: its top
/// row filled across the pane's width — the panel colour under the title
/// (bold, the section role) when the pane is not focused; the section colour
/// with the title reversed when it is. Only in the designed themes; what
/// sits on the border afterwards (the tab strip, the chat's buttons) is
/// drawn over it as chips ([`band_chip`]).
pub(crate) fn title_band(frame: &mut Frame, area: Rect, focused: bool) {
    if !bands() || area.height == 0 {
        return;
    }
    let fill = if focused {
        section_role().patch(selected_row())
    } else {
        match theme::style(Role::Panel).bg {
            Some(bg) => Style::default().bg(bg),
            None => return,
        }
    };
    let buf = frame.buffer_mut();
    let row = Rect::new(area.x, area.y, area.width, 1).intersection(buf.area);
    for x in row.left()..row.right() {
        let cell = &mut buf[(x, row.y)];
        if matches!(cell.symbol(), "─" | "┌" | "┐") {
            cell.reset();
            cell.set_symbol(" ");
        }
        cell.set_style(fill);
    }
}

/// A control on a pane's top border, drawn over a title band (§9.7): its
/// cells cleared of the band and set on the panel, so a label reads the same
/// on the focused band as off it. Outside the designed themes, `style` as
/// it is.
pub(crate) fn band_chip(frame: &mut Frame, rect: Rect, style: Style) -> Style {
    if !bands() {
        return style;
    }
    let buf = frame.buffer_mut();
    let rect = rect.intersection(buf.area);
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            buf[(x, y)].reset();
        }
    }
    match theme::style(Role::Panel).bg {
        Some(bg) => style.bg(bg),
        None => style,
    }
}

fn draw_files(frame: &mut Frame, app: &mut App, area: Rect) {
    let focused =
        app.focus == Focus::Files && matches!(app.mode, Mode::Normal | Mode::Details { .. });
    let title = if app.in_project_view() {
        " Project ".to_string()
    } else if app.loading {
        " Files · reading… ".to_string()
    } else {
        " Files ".to_string()
    };
    let block = pane_block(title, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    title_band(frame, area, focused);
    app.hits.push((area, Hit::Pane(Focus::Files)));
    let height = inner.height as usize;
    // The tree's default folds follow its height (a group folded where its
    // rows would push the other headings off).
    // The Project view's headings wrap to the tree's width.
    if app.layout.tree_page != height
        || (app.in_project_view() && app.layout.tree_width != inner.width as usize)
    {
        app.layout.tree_page = height;
        app.layout.tree_width = inner.width as usize;
        app.rebuild_rows();
    }
    let cursor = app.cursor().unwrap_or(0);
    // The wheel lets the selected row scroll away until the next key in the
    // panes with the focus in the tree, or a click on a row (§R6); otherwise
    // the tree keeps it in view.
    app.tree_offset = if app.tree_follow {
        follow(app.rows.len(), height, cursor, app.tree_offset)
    } else {
        app.tree_offset.min(app.rows.len().saturating_sub(height))
    };
    let width = inner.width as usize;
    let mut lines = Vec::new();
    for (i, row) in app
        .rows
        .iter()
        .enumerate()
        .skip(app.tree_offset)
        .take(height)
    {
        let selected = i == cursor && row.selection() == Some(&app.selection);
        let mut line = tree_row(app, row, width);
        // The selection shows whichever pane has the focus: reversed, and
        // bold while this pane has it.
        if selected {
            line = line.style(if focused {
                selected_row().add_modifier(Modifier::BOLD)
            } else {
                selected_row()
            });
        }
        lines.push(line);
        if let Some(sel) = row.selection() {
            let y = inner.y + (i - app.tree_offset) as u16;
            app.hits
                .push((Rect::new(inner.x, y, inner.width, 1), Hit::Row(sel.clone())));
            // The ▸/▾ marker folds or opens the row (review USE-B-1).
            let x = 2 * row.depth;
            if row.expandable && x + 2 <= width {
                app.hits.push((
                    Rect::new(inner.x + x as u16, y, 2, 1),
                    Hit::Fold(sel.clone()),
                ));
            }
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

// ----- the View ------------------------------------------------------------------

/// The View's title: the node and its state (the selected row's word).
fn view_title(app: &App) -> String {
    if app.in_project_view() {
        return project_pane::title(app);
    }
    let sel = &app.selection;
    if *sel == Selection::Inputs {
        return format!(" Real inputs · {} ", app.snapshot.inputs.word());
    }
    if *sel == Selection::RustProgram {
        return format!(
            " {} · {} ",
            crate::rust_program::TITLE,
            app.rust_program_row().word()
        );
    }
    let name = match sel {
        Selection::File(p) | Selection::Dir(p) => p.clone(),
        Selection::Function(p, n) => format!("{}() in {p}", short_symbol(n)),
        Selection::Crate(u) => format!("{u}'s Rust"),
        Selection::Attempt(u, a) => format!("try {} of {u}", short_id(a)),
        _ => node_name(app, sel),
    };
    // The tree's compact counts ("⚠1 ✓0/13"), said in words here.
    let word = match sel {
        Selection::Project => project_count_words(app),
        Selection::Dir(d) => dir_rollup(app, d).words(),
        _ => row_label(app, sel).1,
    };
    let mut title = if word.is_empty() {
        name
    } else {
        format!("{name} · {word}")
    };
    if let Some(u) = app.unit_view() {
        if matches!(sel, Selection::File(_) | Selection::Function(..)) {
            title = format!("{title} ({})", u.unit.id);
        }
    }
    format!(" {} ", display::line(&title))
}

/// The View's title in its forms, longest first ([`fit::first_fitting`]
/// gives the first that fits): the tool's whole screen keeps the project,
/// the tool and a count — `cjson · tool t-test · 0/1 in Rust` — and drops
/// the sentence, then keeps only its name.
fn view_title_forms(app: &App) -> Vec<String> {
    let whole = view_title(app);
    if app.in_project_view() || app.selection != Selection::Project {
        return vec![whole];
    }
    let name = display::line(&node_name(app, &Selection::Project));
    let mut forms = vec![whole];
    if !app.snapshot.units.is_empty() {
        let (pieces, done, _) = crate::explain::piece_counts(app);
        let in_rust = done + crate::explain::not_checked_here(app);
        if pieces > 0 {
            forms.push(format!(" {name} · {in_rust}/{pieces} in Rust "));
        }
    }
    forms.push(format!(" {name} "));
    forms
}

fn unit_state<'a>(app: &'a App, unit: &UnitView) -> Option<&'a UnitState> {
    unit_info(app, unit).map(|i| &i.state)
}

fn unit_info<'a>(app: &'a App, unit: &UnitView) -> Option<&'a files::UnitInfo> {
    app.snapshot
        .units
        .iter()
        .position(|u| u.unit.id == unit.unit.id)
        .and_then(|i| app.files.units.get(i))
}

/// The lines above a unit's pairs: its state (and cause), its crate's
/// origin, an attempt's record.
fn unit_header(app: &App, unit: &UnitView, width: usize) -> Vec<Line<'static>> {
    let mut lines = unit_lead(app, unit, width);
    lines.extend(unit_record(app, unit, width));
    lines
}

/// A unit's state line (and who is writing it) and its Next step.
fn unit_lead(app: &App, unit: &UnitView, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let state = unit_state(app, unit);
    if let Some(info) = unit_info(app, unit) {
        let (s, (glyph, word)) = (&info.state, info.label());
        let mut spans = vec![
            Span::styled(
                if glyph.is_empty() {
                    String::new()
                } else {
                    format!("{glyph} ")
                },
                glyph_style(glyph),
            ),
            Span::styled(format!("{} ", unit.unit.id), bold()),
            // A piece being written says what is happening, in full here.
            Span::raw(match s {
                UnitState::Busy(b) => b.lead(),
                _ => word,
            }),
        ];
        // One state per unit: needing attention leads, with its cause; the
        // judge's own words sit under it (the newcomer's ten minutes,
        // finding 7).
        if let UnitState::Attention(cause) = &s {
            spans.push(Span::raw(format!(": {}", cause.lead())));
        } else if info.not_measured {
            spans.push(Span::raw(format!(": {}", files::NOT_MEASURED)));
        }
        // A re-check due says which piece it is checked with changed,
        // plainly: nothing is wrong.
        if let UnitState::RecheckDue(changed) = &s {
            spans.push(Span::raw(format!(
                " — {}",
                crate::files::callee_changed(changed)
            )));
        }
        // A callee linked as its Rust whose own check is out of date (the
        // live proof's first gap): said beside the state.
        if let Some(more) =
            crate::files::stale_callees_words(&crate::files::unsure_callees(&unit.stale_callees, s))
        {
            spans.push(Span::styled(format!(" · {more}"), attention()));
        }
        // Wrapped, not cut: the cause is the point of the line.
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        if width_of(&text) <= width {
            lines.push(Line::from(spans));
        } else {
            let style = if info.not_measured || matches!(s, UnitState::Attention(_)) {
                attention()
            } else {
                Style::default()
            };
            lines.extend(wrapped(&text, width, style));
        }
    }
    // The piece holding main: that it moves last and what is in its way,
    // or that it is the last piece, under its state.
    let run_off = app.open_tool_run_off();
    let start = state.map_or_else(Vec::new, |s| {
        crate::files::program_start_lines(unit, s, run_off.as_deref(), app.unread().is_none())
    });
    if !start.is_empty() {
        for why in &start {
            lines.extend(wrapped(why, width, Style::default()));
        }
    } else if let Some(why) =
        (unit.cannot_move.as_ref()).filter(|_| !harness_core::allowed::in_rust(&unit.unit))
    {
        // Its C uses what the rules cannot grant: the refusal's own words.
        // Not of a piece in Rust, whose line under This piece says what
        // stands.
        lines.extend(wrapped(why, width, Style::default()));
    } else if let Some(why) =
        (unit.stops_a_check.as_ref()).filter(|_| app.behind_not_checkable().contains(&unit.unit.id))
    {
        // In Rust, its check out of date, and a Re-check would not check
        // it: what it waits for, and the command.
        lines.extend(wrapped(why, width, Style::default()));
    } else if state == Some(&UnitState::NoTestPossible) {
        // No test program can check it: why it stays C, under its state.
        lines.extend(wrapped(
            "It stays in C: asked for its test program, the model answered that none can check \
             this piece — nothing else is affected",
            width,
            Style::default(),
        ));
    }
    // The Next step: the unit's (or the attempt's) one action, the cause
    // first when it needs attention.
    if let Some(next) = app.pane_next(&app.selection) {
        lines.extend(next_rows(app, &next, width));
    }
    lines
}

/// An attempt's record, or the unit crate's origin and verdict; which
/// features run it; its speed.
fn unit_record(app: &App, unit: &UnitView, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    match app.shown_attempt() {
        Some(a) => {
            let r = &a.record;
            // In words a person follows (fix pass, item 10).
            let chat = (r.outcome == "in-progress" && app.asks.table.contains_key(&r.id))
                .then(|| app.chat_word(&unit.unit.id))
                .flatten();
            let left = unit.left(&r.id);
            let outcome = match r.outcome.as_str() {
                // The command that runs is this piece's: its try is what it
                // works on. Another piece's leaves this one as it is.
                "in-progress"
                    if app.running
                        && (app.run.as_ref()).is_some_and(|run| {
                            run.pending.unit.as_ref() == Some(&unit.unit.id)
                        }) =>
                {
                    "running".to_string()
                }
                "in-progress" if chat.is_some() => chat.unwrap_or_default().to_string(),
                "in-progress"
                    if (unit.waiting.iter())
                        .any(|w| w.record.id == r.id && w.not_judged.is_some()) =>
                {
                    "kept, not judged yet".to_string()
                }
                "in-progress" if left.is_some() => left.unwrap_or_default().to_string(),
                "in-progress" if !unit.goes_on(a) && !unit.of_todays_c(a) => {
                    "not judged, and its C changed since".to_string()
                }
                "in-progress" if !unit.goes_on(a) => {
                    "left as it is: another try went on after it".to_string()
                }
                "in-progress" => "waiting for your answer".to_string(),
                other => other.to_string(),
            };
            let mut text = format!("Try {} · {outcome} · model {}", short_id(&r.id), r.model);
            let tags = attempt_tags(unit, a);
            if !tags.is_empty() {
                text.push_str(&format!(" · {}", tags.join(" ")));
            }
            lines.extend(wrapped(&text, width, Style::default()));
            // The tree's words under a unit, said here once (finding 17).
            lines.extend(wrapped(
                &format!(
                    "A try is one go at this piece's Rust; {}: {}.",
                    r.outcome,
                    match chat {
                        Some(crate::files::WAITS_FOR_PROJECT_WORD) =>
                            "it stopped at a question that waits for the project",
                        Some(crate::files::RUN_STOPS_WORD) =>
                            "it stopped at a question that waits while the run is stopping",
                        Some(_) => "it stopped at a question the chat is answering",
                        None => outcome_gloss(&r.outcome),
                    }
                ),
                width,
                notice(),
            ));
            // A speed try (docs/SPEED-BUDGET-DESIGN.md §4): what became of
            // it, the model's reason when it would not write one, and the
            // note the harness wrote.
            if unit.failed_speed_try().is_some_and(|f| f.record.id == r.id) {
                lines.extend(wrapped(
                    crate::app::faster::FASTER_FAILED,
                    width,
                    Style::default(),
                ));
            }
            if let Some(reason) = &a.blocked_reason {
                lines.extend(wrapped(
                    &format!("The model's reason: {reason}"),
                    width,
                    Style::default(),
                ));
            }
            if let Some(note) = &r.steer_note {
                let label = if harness_core::attempts::speed_note_by(r) {
                    "Its note, written from the Speed measurement"
                } else {
                    "Its note"
                };
                lines.extend(wrapped(&format!("{label}: {note}"), width, label_role()));
            }
            if let Some(note) = &r.note {
                lines.extend(wrapped(
                    &format!("Hand-edit note: {note}"),
                    width,
                    label_role(),
                ));
            }
            if !r.turns.is_empty() {
                // In the screen's words (2026-12-02, §9.8): how many times
                // the model answered, and how many of those were repairs.
                let repairs = r.turns.iter().filter(|t| t.kind == "repair").count();
                let text = match repairs {
                    0 => format!("Answers from the model: {}", r.turns.len()),
                    k => format!(
                        "Answers from the model: {} ({k} of them repairs)",
                        r.turns.len()
                    ),
                };
                lines.extend(wrapped(&text, width, label_role()));
            }
        }
        None => {
            let verdict = match (
                &unit.report.verdict.green,
                unit.report.verdict.stale.is_empty(),
            ) {
                // Made elsewhere (an adopted folder): not "up to
                // date" beside "needs attention" (fix 6 of the newcomer
                // walk).
                (Some(true), true) if unit.report.made_elsewhere => {
                    "green, but not made in this folder on this computer".to_string()
                }
                (Some(true), true) => "green, up to date".to_string(),
                (Some(false), true) if unit.report.made_elsewhere => {
                    "red, and not made in this folder on this computer".to_string()
                }
                (Some(false), true) => "red".to_string(),
                (Some(g), false) if unit.report.verdict.stale.iter().any(|s| s == "source") => {
                    format!(
                        "{}, but the C changed since — re-check",
                        if *g { "green" } else { "red" }
                    )
                }
                (Some(g), false) => format!(
                    "{}, but out of date ({}) — re-check",
                    if *g { "green" } else { "red" },
                    unit.report.stale_in_words()
                ),
                (None, _) => "none yet".to_string(),
            };
            // A unit that needs attention has one state, said above: the
            // judge's words sit under it as its last verdict, never beside
            // it as a second state.
            let attention = matches!(unit_state(app, unit), Some(UnitState::Attention(_)));
            let mut origin = match (&unit.crate_dir, attention) {
                (Some(_), true) => format!(
                    "The judge's last check: {verdict} · its Rust {}",
                    provenance_words(unit)
                ),
                (Some(_), false) if verdict == "none yet" => {
                    format!("Its Rust: {} · not checked yet", provenance_words(unit))
                }
                (Some(_), false) => format!(
                    "Its Rust: {} · the judge says {verdict}",
                    provenance_words(unit)
                ),
                (None, true) if verdict != "none yet" => {
                    format!("No Rust yet · the judge's last check: {verdict}")
                }
                // A green try waits for the person's Accept: its Rust exists,
                // it is not the unit's yet (the whole-journey check, item 5).
                (None, _) => match crate::next::acceptable(unit) {
                    Some(a) => format!("Its Rust: not accepted yet — try {} is green", short_id(a)),
                    None => "No Rust yet".to_string(),
                },
            };
            if let Some(marker) = coverage_marker(app, unit) {
                origin.push_str(&format!(" · {marker}"));
            }
            lines.extend(wrapped(&origin, width, label_role()));
            if matches!(app.selection, Selection::Crate(_)) {
                lines.extend(wrapped(
                    "This is the piece's Rust in use now: what an Accept (or a hand edit) put \
                     there, built in place of its C.",
                    width,
                    notice(),
                ));
            }
        }
    }
    if let Some(line) = unit_features_line(app, &unit.unit.id) {
        lines.extend(wrapped(&line, width, Style::default()));
    }
    // The piece's speed and its acceptance are its Rust in use's: on
    // another try they read as that try's (fix 20 of the newcomer walk).
    let other_try = app.shown_attempt().is_some_and(|a| {
        !attempt_tags(unit, a)
            .iter()
            .any(|t| t == crate::app::IN_USE)
    });
    if other_try {
        return lines;
    }
    // What its passed checks do not say: one line of short forms (the card,
    // `i`, has the long ones). Not a state, so no colour.
    if let Some(line) = worth_knowing_line(unit) {
        lines.extend(wrapped(&line, width, Style::default()));
    }
    if let Some(words) = harness_core::writer_notes::short_words(&unit.writers_said) {
        let line = format!("Worth knowing: {words} (press i to read)");
        lines.extend(wrapped(&line, width, Style::default()));
    }
    if let Some((first, second)) = app.speed.unit_header(&unit.unit.id) {
        lines.extend(speed_header_rows(first, second, width));
    }
    // Its speed against the budget, and what to do about it: once a choice
    // is made, only the line that says so (docs/SPEED-BUDGET-DESIGN.md, "As
    // built: after the first live run").
    use harness_core::perf::budget::{self, Standing};
    let standing = app.speed.standing(&unit.unit.id);
    // A faster (or changed) try waiting for its Accept.
    let waiting = app.shown_attempt().is_none() && unit.changed_try().is_some();
    // Its rows out of date: the Next line says what to do, nothing else.
    let stale = app
        .speed
        .unit(&unit.unit.id)
        .is_some_and(|u| u.rows.iter().any(|r| !r.out_of_date.is_empty()));
    let accepted = standing.is_some_and(|s| s.standing == Standing::Accepted);
    if let Some(s) = standing.filter(|s| s.standing == Standing::Accepted || !(waiting || stale)) {
        let percent = app.speed.assessment.as_ref().and_then(|a| a.percent);
        let words = budget::standing_words(s, percent, true);
        let (text, style) = match s.standing {
            Standing::Accepted => (format!("Its speed: {words}"), label_role()),
            Standing::Raised => (
                format!("Its speed: {words} — not accepted"),
                Style::default(),
            ),
            _ => (format!("Its speed: {words}"), attention()),
        };
        lines.extend(wrapped(&text, width, style));
    }
    // The last round to make it faster: a try waiting for Accept, or one
    // that did not keep the behaviour (the Rust in use is fine).
    if app.shown_attempt().is_none() {
        if let Some(a) = unit.changed_try() {
            lines.extend(wrapped(
                &format!(
                    "{} try {} passed every check — it waits for your Accept",
                    if harness_core::attempts::speed_note_by(&a.record) {
                        "Its faster"
                    } else {
                        "Its changed"
                    },
                    short_id(&a.record.id)
                ),
                width,
                Style::default(),
            ));
        } else if let Some(f) = unit.failed_speed_try() {
            lines.extend(wrapped(
                &format!(
                    "Its faster try {}: {}",
                    short_id(&f.record.id),
                    crate::app::faster::FASTER_FAILED
                ),
                width,
                Style::default(),
            ));
            if let Some(reason) = &f.blocked_reason {
                lines.extend(wrapped(
                    &format!("The model's reason: {reason}"),
                    width,
                    Style::default(),
                ));
            }
        }
    }
    let mut advice = app.speed.advice(unit, !app.config.providers.is_empty());
    // A slower piece's way to change it is said only while it is raised and
    // nothing waits: accepted, a try waiting, its rows out of date or not
    // raised at all (within the budget), nothing asks to change it.
    let raised = standing.is_some_and(|s| s.standing.raised());
    if advice.differences.is_empty() && (accepted || waiting || stale || !raised) {
        advice.next = None;
        advice.change = None;
    }
    for d in &advice.differences {
        lines.extend(wrapped(d, width, bad()));
    }
    // A difference's lead-in to how to change the Rust (the unit's Next
    // step above points here): no "Next:" of its own beside "Next step:".
    if let Some(next) = &advice.next {
        lines.extend(wrapped(next, width, bold()));
    }
    if let Some(change) = &advice.change {
        lines.extend(wrapped(change, width, Style::default()));
    }
    lines
}

/// A piece's line of what its passed checks do not say, when its Rust in
/// use has something ([`harness_core::worth_knowing`]): `Worth knowing:
/// keeps some memory until the program ends; keeps some state per thread`.
pub(crate) fn worth_knowing_line(unit: &UnitView) -> Option<String> {
    (!unit.worth_knowing.is_empty()).then(|| {
        format!(
            "Worth knowing: {}",
            harness_core::worth_knowing::short_words(&unit.worth_knowing)
        )
    })
}

/// The heading a unit's code sits under in its View.
/// An attempt's outcome word, in plain words (the tree shows the word).
fn outcome_gloss(outcome: &str) -> &'static str {
    match outcome {
        "green" => "it passed every check",
        "red" => "it failed a check",
        "truncated" => crate::app::CUT_SHORT_WORDS,
        "format" => "the model's answer was not in the shape asked for",
        "blocked" => "the model said it could not write it",
        "in-progress" => "it stopped to wait for your answer",
        "budget" => "it ran out of its budget",
        "thrash" => "it stopped repeating the same fix",
        _ => "how it ended",
    }
}

/// While Files has the keys: how to reach it (→ in the tree stays the
/// tree's own move — it opens the unit's row — so the heading says the way
/// that works from there; the newcomer's ten minutes, finding 3).
pub const CODE_FOLDED: &str = "▸ C source (Tab to the View, then Enter)";

/// The same heading while the View has the keys: Enter (or →) opens it.
pub const CODE_FOLDED_IN_VIEW: &str = "▸ C source (Enter to open)";

/// A unit's View, in words first (pass 2 of the 2026-10-18 critique; its
/// groups 2026-11-21): its state and Next step, then titled groups, a blank
/// line between them and their rows indented under the heading. *This
/// piece*: how many exported functions in which files, what the build left
/// out or names differently, the helpers it carries from headers. *Where it
/// stands*: its Rust and verdict, which features run it, its speed, its
/// tries in one line. *Checks* once it has a verdict. *Functions (n)*: the
/// names in columns with their lines of C; *Shared variables (n)* for the
/// exported variables other files use; *Helpers (n)* for each header
/// whose helpers it translates. The code comes after, under
/// [`CODE_FOLDED`].
fn unit_summary(app: &App, unit: &UnitView, width: usize) -> Vec<Line<'static>> {
    let mut lines = unit_lead(app, unit, width);
    let inner = width.saturating_sub(2);
    let heading = |title: String, rest: Option<String>| {
        let mut spans = vec![Span::styled(title, section_role())];
        if let Some(rest) = rest {
            spans.push(Span::styled(format!("  {rest}"), label_role()));
        }
        Line::from(clipped(spans, width))
    };
    // The exported functions, by name, each with its size in lines of C
    // when the pairs are read.
    let functions: Vec<(String, usize)> = if app.pairs.is_empty() {
        unit.unit
            .symbols
            .iter()
            .map(|s| (short_symbol(s).to_string(), 0))
            .collect()
    } else {
        app.pairs
            .iter()
            .map(|p| {
                let code =
                    p.c.iter()
                        .filter(|l| matches!(l, CodeLine::Code { .. }))
                        .count();
                (short_symbol(&p.symbol).to_string(), code)
            })
            .collect()
    };
    let sized = !app.pairs.is_empty() && functions.iter().any(|(_, n)| *n > 0);
    let helpers = app
        .snapshot
        .facts
        .as_ref()
        .map(|facts| facts.header_helpers(&unit.unit.files))
        .unwrap_or_default();

    // This piece: what it is.
    lines.push(Line::from(""));
    lines.push(heading("This piece".into(), None));
    let mut piece = Vec::new();
    let n = functions.len();
    let files = &unit.unit.files;
    // The exported variables the piece's files define and other files use
    // by name (the plan's `variables`): its Rust must share them too.
    let variables = &unit.unit.variables;
    let shared = match variables.len() {
        0 => String::new(),
        1 => " and 1 shared variable".to_string(),
        k => format!(" and {k} shared variables"),
    };
    piece.extend(wrapped(
        &format!(
            "{n} exported function{}{shared} in {} file{} — {}",
            plural_s(n),
            files.len(),
            plural_s(files.len()),
            files.join(", ")
        ),
        inner,
        Style::default(),
    ));
    // What the build said against the scan: functions this build does not
    // compile, left out of the piece, or a build that renames its functions,
    // so nothing could be left out. Each only when there is something to say.
    let not_built = &unit.unit.not_built;
    if !not_built.is_empty() {
        let names: Vec<&str> = not_built.iter().map(|s| short_symbol(s)).collect();
        piece.extend(headed(
            &format!(
                "Left out: {} function{} in the source that this build does not compile — {}",
                not_built.len(),
                plural_s(not_built.len()),
                names.join(", ")
            ),
            inner,
        ));
    }
    let build_only = &unit.unit.build_only;
    if !build_only.is_empty() {
        piece.extend(wrapped(
            &format!(
                "The build names its functions differently from the source ({} name{} the scan does not know) — nothing was left out",
                build_only.len(),
                plural_s(build_only.len())
            ),
            inner,
            Style::default(),
        ));
    }
    // A rename the plan step made certain (`link_names`): the build puts a
    // prefix in front of the functions' names, which the Rust exports.
    let link_names = &unit.unit.link_names;
    if let Some((source, built)) = link_names.iter().next() {
        let which = match harness_core::plan::link_prefix(link_names) {
            Some(prefix) if link_names.len() == unit.unit.symbols.len() => {
                format!("{prefix} in front of each")
            }
            Some(prefix) => format!("{prefix} in front of {} of them", link_names.len()),
            None => format!("{} of them", link_names.len()),
        };
        piece.extend(wrapped(
            &format!("Built under other names: {which} ({source} is {built})"),
            inner,
            Style::default(),
        ));
    }
    // Helpers written `static` in headers it includes: private copies the
    // piece's Rust carries its own translation of
    // (docs/HEADER-FUNCTIONS-DESIGN.md §5). Their names are under Helpers.
    for (header, names) in &helpers {
        piece.extend(wrapped(
            &format!(
                "Uses {} helper function{} written in {header}, translated as part of this piece",
                names.len(),
                plural_s(names.len())
            ),
            inner,
            Style::default(),
        ));
    }
    // Its C opens files, so its Rust may (DECISIONS 2026-11-28) — unless it
    // stays C, which the line under its state says.
    let stays_c = unit.cannot_move.is_some() && !harness_core::allowed::in_rust(&unit.unit);
    if unit.file_grant && !stays_c {
        piece.extend(wrapped(
            "Reads and writes files — its Rust may too, as its C does",
            inner,
            Style::default(),
        ));
    }
    // What the person allowed it, and what the checks see of that
    // (`harness allow`); one still to allow is the line under its state,
    // unless it is in Rust already.
    if !stays_c {
        for line in &unit.report.permissions {
            let mut words = line.clone();
            if let Some(first) = words.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            piece.extend(wrapped(&words, inner, Style::default()));
        }
    }
    lines.extend(indented(piece));

    // Where it stands: its Rust, its features, its speed, its tries.
    lines.push(Line::from(""));
    lines.push(heading("Where it stands".into(), None));
    let mut stands = unit_record(app, unit, inner);
    // Where the numbers of its big constant tables came from: the harness
    // copied them, value for value; no model wrote them.
    if let Some(line) = unit.tables.and_then(tables_line) {
        stands.extend(wrapped(&line, inner, Style::default()));
    }
    stands.extend(headed(&attempts_line(unit), inner));
    // The last plan run's reason for not moving it, until it has accepted
    // Rust (docs/RUN-THE-PLAN-DESIGN.md, "Going on").
    let accepted = matches!(
        unit.unit.status,
        harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
    );
    if let Some(line) = app
        .plan_run_not_moved_line(&unit.unit.id)
        .filter(|_| !accepted)
    {
        stands.extend(wrapped(&line, inner, Style::default()));
    }
    // It was in hand when that run was stopped while the project could not
    // be read: said until it can be.
    if let Some(line) = app.plan_run_not_known_line(&unit.unit.id) {
        stands.extend(wrapped(line, inner, Style::default()));
    }
    // What checks a file piece: a test program made since 2026-11-29 makes
    // and reads files in a folder of its own; an older one ran where no file
    // could be opened, so the program's own runs, the features, are that
    // piece's real check. Without a test program there is nothing to say.
    if unit.file_grant && !stays_c && unit.driver != crate::model::DriverState::None {
        stands.extend(wrapped(
            if unit.test_program_files {
                TEST_PROGRAM_FILES
            } else {
                TEST_PROGRAM_NO_FILES
            },
            inner,
            Style::default(),
        ));
    }
    lines.extend(indented(stands));

    if app.shown_verdict().is_some() {
        lines.push(Line::from(""));
        lines.extend(checks_lines(app, width, 2));
    }

    if !functions.is_empty() {
        lines.push(Line::from(""));
        lines.push(heading(
            format!("Functions ({n})"),
            sized.then(|| "lines of C".to_string()),
        ));
        let cells: Vec<(&str, Option<usize>)> = functions
            .iter()
            .map(|(name, code)| (name.as_str(), sized.then_some(*code)))
            .collect();
        lines.extend(columns(&cells, width));
    }

    // The shared variables, by name, as the functions are listed: each is
    // a variable other files of the program use, which its Rust defines.
    if !variables.is_empty() {
        lines.push(Line::from(""));
        lines.push(heading(
            format!("Shared variables ({})", variables.len()),
            Some(
                if variables.len() == 1 {
                    "a variable other files use"
                } else {
                    "variables other files use"
                }
                .to_string(),
            ),
        ));
        let cells: Vec<(&str, Option<usize>)> =
            variables.iter().map(|s| (s.as_str(), None)).collect();
        lines.extend(columns(&cells, width));
    }

    for (header, names) in &helpers {
        lines.push(Line::from(""));
        lines.push(heading(
            format!("Helpers ({})", names.len()),
            Some(format!("written in {header}")),
        ));
        let cells: Vec<(&str, Option<usize>)> =
            names.iter().map(|s| (short_symbol(s), None)).collect();
        lines.extend(columns(&cells, width));
    }
    lines.push(Line::from(""));
    lines
}

/// `lines` behind a two-space indent: the rows of a group under its
/// heading (each was made two columns narrower than the pane).
fn indented(lines: Vec<Line<'static>>) -> Vec<Line<'static>> {
    lines
        .into_iter()
        .map(|line| {
            let mut spans = vec![Span::raw("  ")];
            spans.extend(line.spans);
            Line::from(spans).style(line.style)
        })
        .collect()
}

/// Names in aligned columns read down each column (as `ls` lays them out),
/// indented two under their heading in a pane `width` columns wide. A cell
/// is the name (through the display filter), then — when `cells` carry a
/// count — one space and the count right-aligned in the label role (a count
/// of 0 leaves its place empty). Every cell is as wide as the widest; three
/// spaces between columns; as many columns as fit, at least one. A cell
/// wider than the pane is clipped, never wrapped. No cells, no rows.
fn columns(cells: &[(&str, Option<usize>)], width: usize) -> Vec<Line<'static>> {
    const GAP: usize = 3;
    if cells.is_empty() {
        return Vec::new();
    }
    let room = width.saturating_sub(2);
    let names: Vec<String> = cells.iter().map(|(n, _)| display::line(n)).collect();
    let counts: Vec<Option<String>> = cells
        .iter()
        .map(|(_, c)| c.map(|c| if c == 0 { String::new() } else { c.to_string() }))
        .collect();
    let counted = counts.iter().any(Option::is_some);
    let name_w = names.iter().map(|n| width_of(n)).max().unwrap_or(0);
    let count_w = counts
        .iter()
        .flatten()
        .map(|c| width_of(c))
        .max()
        .unwrap_or(0);
    let cell_w = if counted {
        name_w + 1 + count_w
    } else {
        name_w
    };
    let fit = ((room + GAP) / (cell_w + GAP)).max(1);
    let rows = cells.len().div_ceil(fit);
    let cols = cells.len().div_ceil(rows);
    let mut out = Vec::new();
    for r in 0..rows {
        let mut spans: Vec<Span<'static>> = Vec::new();
        for c in 0..cols {
            let i = c * rows + r;
            if i >= cells.len() {
                continue;
            }
            if c > 0 {
                spans.push(Span::raw(" ".repeat(GAP)));
            }
            let name = &names[i];
            let last = (c + 1) * rows + r >= cells.len();
            match &counts[i] {
                // A last column's empty count leaves no padding behind.
                Some(count) if counted && !(last && count.is_empty()) => {
                    let pad = name_w - width_of(name) + 1 + count_w - width_of(count);
                    spans.push(Span::raw(format!("{name}{}", " ".repeat(pad))));
                    spans.push(Span::styled(count.clone(), label_role()));
                }
                _ if last => spans.push(Span::raw(name.clone())),
                _ => {
                    let pad = cell_w - width_of(name);
                    spans.push(Span::raw(format!("{name}{}", " ".repeat(pad))));
                }
            }
        }
        // Clipped to the room left of the indent, never wrapped.
        let mut used = 0;
        let mut line = vec![Span::raw("  ")];
        for span in spans {
            let text = clip(&span.content, room.saturating_sub(used));
            used += width_of(&text);
            line.push(Span::styled(text, span.style));
        }
        out.push(Line::from(line));
    }
    out
}

/// A unit's attempts in one line: how many, and how they came out. (The
/// ledger keeps no order of time between attempts, so this tallies them;
/// unit's row in the tree, opened, lists each.)
fn attempts_line(unit: &UnitView) -> String {
    let n = unit.attempts.len();
    if n == 0 {
        return "Tries: none yet".into();
    }
    let count = |pick: &dyn Fn(&crate::model::AttemptView) -> bool| {
        unit.attempts.iter().filter(|a| pick(a)).count()
    };
    let is_green = |a: &crate::model::AttemptView| a.record.outcome == "green";
    // A green try judged for C, or a plan, that has changed since is not
    // one Accept can take: it is counted apart, in its tag's words (the
    // tree's row for it carries the same tag), so "1 green" beside "No
    // Rust yet" never reads as a contradiction.
    let green = count(&|a| is_green(a) && a.bound);
    let old_plan = count(&|a| is_green(a) && a.older_plan);
    let old_c = count(&|a| is_green(a) && !a.bound && !a.older_plan);
    let left = count(&|a| unit.left(&a.record.id).is_some());
    let running = count(&|a| a.record.outcome == "in-progress") - left;
    let red = n - green - old_plan - old_c - running - left;
    let mut parts = Vec::new();
    if green > 0 {
        parts.push(format!("{green} green"));
    }
    if old_plan > 0 {
        parts.push(format!("{old_plan} green of an older plan"));
    }
    if old_c > 0 {
        parts.push(format!("{old_c} green of older C"));
    }
    if red > 0 {
        parts.push(format!("{red} red"));
    }
    if running > 0 {
        parts.push(format!("{running} unfinished"));
    }
    if left > 0 {
        parts.push(format!("{left} that nothing waits for"));
    }
    format!(
        "Tries: {n} — {} (listed under its row in the tree)",
        parts.join(", ")
    )
}

/// Which of the person's features ran a function (§8.4), from a current map.
fn function_features_line(app: &App, file: &str, name: &str) -> Option<String> {
    let model = &app.features;
    // Only from a current, complete map: "none" is a negative claim (the
    // unit line says "not known" otherwise; review C5).
    if model.group != featmap::Group::Valid || model.features.is_empty() || !model.complete {
        return None;
    }
    let pair = (file.to_string(), name.to_string());
    if model.unwatched.contains(&pair) {
        return Some(match model.unwatched_why.get(&pair) {
            Some(why) => format!("Not watched by the map: {why}."),
            None => "Not watched by the map (the probe could not put a note in it).".into(),
        });
    }
    Some(match model.by_function.get(&pair) {
        Some(ids) => format!(
            "Run by: {}",
            ids.iter()
                .filter_map(|id| model.feature(id).map(|f| display::line(&f.name)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        None => "Run by none of your features.".into(),
    })
}

/// How the unit's verdict covers today's features, in words (§3): a marker
/// beside the verdict, never its state.
fn coverage_marker(app: &App, unit: &UnitView) -> Option<String> {
    use harness_core::features::Coverage;
    let Some(Coverage::Behind(reasons)) = &unit.report.features else {
        return None;
    };
    let red = unit.verdict.as_ref().is_some_and(|v| !v.green);
    let invalid_now = matches!(app.features.group, featmap::Group::Invalid(_));
    let mut words: Vec<String> = Vec::new();
    for reason in reasons {
        words.push(match reason.as_str() {
            "not-yet" if red => "not checked — the check stopped before them".into(),
            "not-yet" => "not checked on this piece yet — Re-check it".into(),
            "changed" => "not checked since you changed them — Re-check it".into(),
            "invalid" if invalid_now => {
                "not checked — features.toml has an error (fix it first)".into()
            }
            "invalid" => "not checked — features.toml had an error then (Re-check it)".into(),
            // The facts do not describe the C as it is (review O2): a scan
            // comes first, or the Re-check records the same.
            "program"
                if app
                    .snapshot
                    .features_now
                    .as_ref()
                    .is_some_and(|n| n.program == harness_core::features::STALE_PROGRAM) =>
            {
                "not known — the C changed since the scan: Scan the project, then Re-check it"
                    .into()
            }
            "program" => "checked before other C changed — Re-check it".into(),
            "skipped" => {
                // Not-in-program skips are the unit's place, not a scenario
                // to fix: said apart (review C14).
                let reasons: Vec<harness_core::features::SkipReason> = unit
                    .verdict
                    .as_ref()
                    .map(|v| {
                        v.inputs
                            .features_skipped
                            .iter()
                            .filter_map(|e| harness_core::features::parse_skip(e))
                            .map(|(_, _, r)| r)
                            .collect()
                    })
                    .unwrap_or_default();
                let outside = reasons
                    .iter()
                    .filter(|r| **r == harness_core::features::SkipReason::NotInProgram)
                    .count();
                let n = reasons.len() - outside;
                match (n, outside) {
                    (0, 0) => continue,
                    (0, _) => "not part of the program — nothing to do".into(),
                    (n, _) => format!("{n} scenario{} could not run — see Features", plural_s(n)),
                }
            }
            _ => continue,
        });
    }
    (!words.is_empty()).then(|| format!("your features: {}", words.join("; ")))
}

/// Which features run a unit's functions (§8.4) — only from a current,
/// complete map; failures first.
pub(crate) fn unit_features_line(app: &App, unit_id: &str) -> Option<String> {
    let model = &app.features;
    if model.group != featmap::Group::Valid || model.features.is_empty() {
        return None;
    }
    let uf = model.by_unit.get(unit_id)?;
    if uf.outside {
        return Some(
            "Not part of the program your features run — its checks leave them out.".into(),
        );
    }
    if model.no_single_main {
        return Some("Features need a program with one main() — the scan shows none.".into());
    }
    // Only scenarios that cannot run keep a current map from being
    // complete: what the others ran is said, never what none runs (the
    // whole-journey check, item 2).
    const FIX: &str = "fix the scenario that cannot run (Features)";
    let partial = !model.complete && model.complete_but_cannot_run;
    if !model.complete && !partial {
        return Some("Which features run it: not known — map the features.".into());
    }
    if partial && uf.running.is_empty() {
        return Some(format!(
            "None of the scenarios that ran reached it; one that cannot run might — {FIX}."
        ));
    }
    if uf.running.is_empty() {
        return Some(if uf.unwatched == 0 {
            "None of your features runs this piece's functions, so their checks pass whatever \
             its Rust does."
                .into()
        } else {
            format!(
                "None of your features ran its watched functions; {} of its functions could not \
                 be watched, so this is not proof.",
                uf.unwatched
            )
        });
    }
    let result_of = |fid: &str| {
        model
            .feature(fid)
            .and_then(|f| f.units.iter().find(|r| r.unit == unit_id))
            .map(|r| r.result.clone())
    };
    let names = |pick: &dyn Fn(&featmap::UnitResult) -> bool| -> Vec<String> {
        uf.running
            .iter()
            .filter(|(fid, _)| result_of(fid).as_ref().is_some_and(pick))
            .filter_map(|(fid, _)| model.feature(fid).map(|f| display::line(&f.name)))
            .collect()
    };
    let failed = names(&|r| matches!(r, featmap::UnitResult::Failed(_)));
    // A unit that is still C is not "not re-checked" (review C8).
    let has_rust = app.snapshot.units.iter().any(|u| {
        u.unit.id == unit_id
            && matches!(
                u.unit.status,
                harness_core::plan::UnitStatus::Verified | harness_core::plan::UnitStatus::Merged
            )
    });
    let pending = if has_rust {
        names(&|r| {
            matches!(
                r,
                featmap::UnitResult::NotChecked | featmap::UnitResult::Absent
            )
        })
    } else {
        Vec::new()
    };
    let n = uf.running.len();
    let mut text = format!(
        "{n} of your features run{} it",
        if n == 1 { "s" } else { "" }
    );
    if !failed.is_empty() {
        text.push_str(&format!(
            " · {} failed: {}",
            failed.len(),
            failed.join(", ")
        ));
    } else if !pending.is_empty() {
        text.push_str(&format!(" · {} not re-checked", pending.len()));
    } else if names(&|r| *r == featmap::UnitResult::Passed).len() == n {
        text.push_str(" · all passed");
    } else if !has_rust {
        text.push_str(" · still C");
    }
    if partial {
        text.push_str(&format!(" — {FIX}"));
    } else {
        text.push_str(" — see Features");
    }
    Some(text)
}

/// The spans filtered and fitted, as one line, to `width`: cut after the
/// line's last whole word that fits, with `…` ([`fit::spans`]).
fn clipped(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    fit::spans(spans, width)
}

/// How a check came out, for the checks strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ran {
    Failed,
    NotRun,
    Passed,
}

/// The checks strip in `rows` rows: FAILED checks first, in words, so a cut
/// strip never hides a failure, and `+N` for whatever did not fit.
fn checks_lines(app: &App, width: usize, rows: usize) -> Vec<Line<'static>> {
    let Some(v) = app.shown_verdict() else {
        return vec![Line::from(clipped(
            vec![
                Span::styled("Checks", section_role()),
                Span::styled("  none yet for what is shown", label_role()),
            ],
            width,
        ))];
    };
    let rows = rows.max(1);
    let mut chips: Vec<(String, Style)> = vec![(
        if v.green {
            "Checks ".into()
        } else {
            "Checks RED ".into()
        },
        if v.green {
            section_role()
        } else {
            bad().add_modifier(Modifier::BOLD)
        },
    )];
    // Failed first, then any check that did not run (never a pass: the
    // CLI's rule, `narrate::not_run_why`), then the passes; checks with the
    // same words (the whole-program samples) collapse into one chip with a
    // count.
    let not_run = |c: &harness_core::verdict::Check| {
        not_run_why(&c.name, c.passed, &c.detail, None).is_some()
    };
    let mut grouped: Vec<(Ran, String, usize)> = Vec::new();
    let feature_prefix = harness_core::features::CHECK_PREFIX;
    let feature_passes = v
        .checks
        .iter()
        .filter(|c| c.passed && c.name.starts_with(feature_prefix))
        .count();
    let passes = |c: &&harness_core::verdict::Check| {
        c.passed && !not_run(c) && !c.name.starts_with(feature_prefix)
    };
    for check in v
        .checks
        .iter()
        .filter(|c| !c.passed)
        .chain(v.checks.iter().filter(|c| not_run(c)))
        .chain(v.checks.iter().filter(passes))
    {
        let ran = if !check.passed {
            Ran::Failed
        } else if not_run(check) {
            Ran::NotRun
        } else {
            Ran::Passed
        };
        let words = check_words(&check.name);
        match grouped
            .iter_mut()
            .find(|(r, w, _)| *r == ran && *w == words)
        {
            Some((_, _, n)) => *n += 1,
            None => grouped.push((ran, words, 1)),
        }
    }
    if feature_passes > 0 {
        let reach = features_reach_words(app, v);
        grouped.push((
            Ran::Passed,
            format!("scenarios ×{feature_passes}{reach}"),
            1,
        ));
    }
    for (ran, words, n) in grouped {
        let count = if n > 1 {
            format!(" ×{n}")
        } else {
            String::new()
        };
        let (text, style) = match ran {
            Ran::Passed => (format!(" ✓ {words}{count} "), good()),
            Ran::NotRun => (format!(" – {words}{count} not run "), attention()),
            Ran::Failed => (format!(" ✗ {words}{count} "), bad()),
        };
        chips.push((display::line(&text), style));
    }
    let total = chips.len();
    let mut lines: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut used = 0;
    let mut placed = 0;
    for (i, (text, style)) in chips.iter().enumerate() {
        let w = width_of(text);
        let hidden_after = total - i - 1;
        let marker = if hidden_after > 0 { 6 } else { 0 };
        let last_row = lines.len() == rows;
        if used + w > width || (last_row && used + w + marker > width && hidden_after > 0) {
            if last_row {
                break;
            }
            lines.push(vec![Span::raw("       ")]);
            used = 7;
        }
        if let Some(line) = lines.last_mut() {
            line.push(Span::styled(clip(text, width), *style));
        }
        used += w;
        placed += 1;
    }
    if placed < total {
        if let Some(line) = lines.last_mut() {
            line.push(Span::styled(format!("+{}", total - placed), label_role()));
        }
    }
    lines.into_iter().map(Line::from).collect()
}

/// The piece's Speed line, its two parts (`Speed: slower 13 % on hc9-big`
/// and `(11–14 %) · 2 of 2 workloads`, the second in the label role) on one
/// row, a space between, when that fits `width` (the person's look on
/// 2026-12-03: two rows on a wide pane read as a stray line break);
/// otherwise two rows, the second under the words after `Speed: `.
fn speed_header_rows(first: String, second: String, width: usize) -> Vec<Line<'static>> {
    // A second part without its interval (`2 of 2 workloads`) after a
    // ` · `, so the workload's name does not run into the count.
    let gap = if second.starts_with('(') { " " } else { " · " };
    if width_of(&first) + width_of(gap) + width_of(&second) <= width {
        return vec![Line::from(vec![
            Span::raw(first),
            Span::raw(gap),
            Span::styled(second, label_role()),
        ])];
    }
    let indent = " ".repeat("Speed: ".len());
    vec![
        Line::from(clipped(vec![Span::raw(first)], width)),
        Line::from(clipped(
            vec![Span::raw(indent), Span::styled(second, label_role())],
            width,
        )),
    ]
}

/// The overlay's words for a scenario check: its feature's name and the
/// command line it runs (`Compress a file: lz4cli -c sample_text.txt`).
fn feature_command(app: &App, name: &str) -> Option<String> {
    let rest = name.strip_prefix(harness_core::features::CHECK_PREFIX)?;
    let (fid, sid) = rest.split_once('/')?;
    let f = app.features.feature(fid)?;
    let s = f.scenarios.iter().find(|s| s.id == sid)?;
    Some(format!(
        "{}: {}{}",
        display::line(&f.name),
        s.run.command(&app.snapshot.program_name),
        harness_core::beside::aside([harness_core::beside::words(&s.run.files, display::line)])
    ))
}

/// The groups of the checks overlay (§9.8, as built (f)): the judge's
/// checks, then the scenarios — split by whether their feature runs the
/// piece when the map can say so, else one group and why not — each in
/// display order (failed, then not run, then passed; the record's order
/// within each), as indices into the record's checks.
pub(crate) struct CheckGroups {
    /// The judge's own checks.
    pub judge: Vec<usize>,
    /// The scenarios whose feature runs the piece (all of them when
    /// `unsplit` says why they are not told apart).
    pub running: Vec<usize>,
    /// The scenarios whose feature does not run the piece.
    pub other: Vec<usize>,
    /// Why the scenarios are not split (`map out of date`), when not.
    pub unsplit: Option<&'static str>,
}

impl CheckGroups {
    /// The display order: every check once, as the overlay lists them.
    pub(crate) fn order(&self) -> Vec<usize> {
        let mut all = self.judge.clone();
        all.extend(&self.running);
        all.extend(&self.other);
        all
    }
}

/// Failed first, then not run, then passed: a check's rank in its group.
fn check_rank(c: &harness_core::verdict::Check) -> u8 {
    match (not_run_why(&c.name, c.passed, &c.detail, None), c.passed) {
        (Some(_), _) => 1,
        (None, false) => 0,
        (None, true) => 2,
    }
}

/// The checks overlay's groups for `v` (see [`CheckGroups`]).
pub(crate) fn check_groups(app: &App, v: &harness_core::Verdict) -> CheckGroups {
    let prefix = harness_core::features::CHECK_PREFIX;
    let model = &app.features;
    let earlier = app
        .snapshot
        .features_now
        .as_ref()
        .is_some_and(|now| v.inputs.features != now.features);
    let unsplit = if earlier {
        Some("from an earlier features file")
    } else {
        match &model.map {
            featmap::MapStatus::None | featmap::MapStatus::Unreadable(_) => Some("not mapped yet"),
            featmap::MapStatus::OutOfDate(_) => Some("map out of date"),
            featmap::MapStatus::Current if !model.complete => Some("map incomplete"),
            featmap::MapStatus::Current => None,
        }
    };
    let runs = |name: &str| {
        let fid = name
            .strip_prefix(prefix)
            .and_then(|r| r.split('/').next())
            .unwrap_or("");
        model
            .by_unit
            .get(&v.unit)
            .is_some_and(|uf| uf.running.iter().any(|(id, _)| id == fid))
    };
    let mut g = CheckGroups {
        judge: Vec::new(),
        running: Vec::new(),
        other: Vec::new(),
        unsplit,
    };
    for (i, c) in v.checks.iter().enumerate() {
        if !c.name.starts_with(prefix) {
            g.judge.push(i);
        } else if unsplit.is_some() || runs(&c.name) {
            g.running.push(i);
        } else {
            g.other.push(i);
        }
    }
    for list in [&mut g.judge, &mut g.running, &mut g.other] {
        // A stable sort: the record's order within each rank.
        list.sort_by_key(|i| check_rank(&v.checks[*i]));
    }
    g
}

/// Under the checks' `Your other scenarios`, said once for all of them.
const SCENARIOS_ELSEWHERE: &str =
    "Their features do not run this piece's functions; each still has to pass.";

/// The selected check's detail, under its row: `in the judge's record
/// (<its name there>):` in the label role, then the record's own lines as
/// they are (its words are the record's — the label says so), plain when
/// the check passed, in the attention colour when it failed; a one-line
/// detail on the label's row when it fits.
fn check_detail(c: &harness_core::verdict::Check, width: usize) -> Vec<Line<'static>> {
    let label = format!("in the judge's record ({}):", c.name);
    let style = if c.passed {
        Style::default()
    } else {
        attention()
    };
    let lines: Vec<&str> = c.detail.lines().collect();
    let room = width.saturating_sub(4);
    if let [one] = lines[..] {
        if width_of(&label) + 1 + width_of(one) <= room {
            return popup::led(
                &format!("    {label} {one}"),
                &label,
                label_role(),
                style,
                width,
                4,
            );
        }
    }
    let mut rows = popup::led(
        &format!("    {label}"),
        &label,
        label_role(),
        label_role(),
        width,
        4,
    );
    for raw in lines {
        rows.extend(popup::led(
            &format!("    {raw}"),
            "",
            style,
            style,
            width,
            4,
        ));
    }
    rows
}

/// The position, in display order, the checks overlay opens on: the first
/// failed check of a red record, else the first.
pub(crate) fn first_check_shown(app: &App, v: &harness_core::Verdict) -> usize {
    check_groups(app, v)
        .order()
        .iter()
        .position(|i| check_rank(&v.checks[*i]) == 0)
        .unwrap_or(0)
}

/// "(4 run this unit)" for a unit's passing feature checks, from a current
/// map; what the map cannot say, said (§8.4).
fn features_reach_words(app: &App, v: &harness_core::Verdict) -> String {
    let model = &app.features;
    if app
        .snapshot
        .features_now
        .as_ref()
        .is_some_and(|now| v.inputs.features != now.features)
    {
        return " (from an earlier features file)".into();
    }
    match &model.map {
        featmap::MapStatus::None | featmap::MapStatus::Unreadable(_) => " (not mapped yet)".into(),
        featmap::MapStatus::OutOfDate(_) => " (map out of date)".into(),
        featmap::MapStatus::Current if !model.complete => " (map incomplete)".into(),
        featmap::MapStatus::Current => {
            let Some(uf) = model.by_unit.get(&v.unit) else {
                return String::new();
            };
            let running: std::collections::BTreeSet<&str> =
                uf.running.iter().map(|(f, _)| f.as_str()).collect();
            let n = v
                .checks
                .iter()
                .filter(|c| c.passed)
                .filter_map(|c| c.name.strip_prefix(harness_core::features::CHECK_PREFIX))
                .filter(|rest| rest.split('/').next().is_some_and(|f| running.contains(f)))
                .count();
            format!(" ({n} run this piece)")
        }
    }
}

/// A View's "Next: …" line and a blank line after it, when the node has
/// one (pass 1 of the 2026-10-18 critique).
/// The chat's proposal, under the Next line of the Features (Speed) view
/// while one waits, so the person reads the draft before the editor opens:
/// `The chat's proposal (3 features, 8 scenarios) — <its file>`, one line
/// per scenario (`bench/default: <the chat's comment, else its
/// arguments>`), then what Enter does. A proposal that does not read says
/// so, and how to get another. Nothing when there is none.
fn proposal_block(
    app: &App,
    kind: crate::app::features_edit::DraftKind,
    width: usize,
) -> Vec<Line<'static>> {
    let Some(preview) = app.proposal_preview(kind) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    let p = match preview {
        Ok(p) => p,
        Err(why) => {
            lines.extend(wrapped(
                &format!(
                    "⚠ The chat's proposal does not read: {} — ask the chat to propose again",
                    display::line(&why)
                ),
                width,
                attention(),
            ));
            lines.push(Line::from(""));
            return lines;
        }
    };
    // The path whole when the heading fits, else its last three parts (as
    // the status line shortens it).
    // Still too long: its end kept, the file's name in sight.
    let head = format!("The chat's proposal ({}) — ", p.counts);
    let room = width.saturating_sub(width_of(&head));
    let path = if width_of(&p.path) <= room {
        p.path.clone()
    } else {
        let short = short_path(&p.path);
        let chars: Vec<char> = short.chars().collect();
        let mut keep = chars.len();
        while keep > 0
            && width_of(&chars[chars.len() - keep..].iter().collect::<String>()) + 1 > room
        {
            keep -= 1;
        }
        if width_of(&short) <= room || keep == 0 {
            short
        } else {
            format!(
                "…{}",
                chars[chars.len() - keep..].iter().collect::<String>()
            )
        }
    };
    lines.push(Line::from(clipped(
        vec![Span::styled(head, bold()), Span::styled(path, label_role())],
        width,
    )));
    for (id, does) in &p.rows {
        lines.push(Line::from(clipped(
            vec![Span::raw(format!("  {id}: ")), Span::raw(does.clone())],
            width,
        )));
    }
    let noun = kind.noun();
    let enter = if app.has_own_file(kind) {
        format!(
            "Enter, then Edit from the chat's proposal… — opens it in your editor against your \
             {noun} file"
        )
    } else if app.unread().is_some() {
        // Enter opens the row's menu then: its first item is to read again.
        format!("Enter, then Write your {noun} file — opens it in your editor to change and save")
    } else {
        format!("Enter: Write your {noun} file — opens it in your editor to change and save")
    };
    lines.extend(wrapped(&enter, width, Style::default()));
    lines.push(Line::from(""));
    lines
}

fn next_lines(app: &App, sel: &Selection, width: usize) -> Vec<Line<'static>> {
    let Some(next) = app.pane_next(sel) else {
        return Vec::new();
    };
    let mut lines = next_rows(app, &next, width);
    lines.push(Line::from(""));
    lines
}

/// What a feature's mark means, in words, for its View (the tree shows the
/// mark alone).
fn feature_mark_words(state: &featmap::FeatureState) -> String {
    use featmap::FeatureState as S;
    match state {
        S::Failing => "✗ failing: a piece's check of it failed".into(),
        S::ScenarioCannotRun => "⚑ a scenario cannot run as written".into(),
        S::NeedsRecheck => "↻ needs a re-check: a piece with Rust was not checked on it".into(),
        S::NotMapped => "⋯ not mapped yet: which pieces it runs is not known".into(),
        S::MapOutOfDate => "≃ the map is out of date".into(),
        S::MapIncomplete => "◔ the map is incomplete for it".into(),
        S::ReachesNoUnit => "∅ it reaches no piece".into(),
        S::AllMigrated => "✓ all its pieces are in Rust, each checked alone".into(),
        S::HoldsSoFar { rust, of } => format!(
            "◉ runs Rust now: {rust} of its {of} piece{} {} in Rust, and each passed this \
             feature's checks",
            plural_s(*of),
            if *rust == 1 { "is" } else { "are" }
        ),
        S::AllC => "◌ still all C: none of the pieces it runs is in Rust yet".into(),
        S::SeeUnits => "· its pieces differ: see them below".into(),
    }
}

/// The project summary (§3): the Next step first, as a fact; the facts; the
/// units by state; the lock holder; the last command; the files that need
/// action, each a link.
fn summary(app: &App, width: usize, links: &mut Vec<(usize, Selection)>) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    if let Some(next) = app.pane_next(&Selection::Project) {
        lines.extend(next_rows(app, &next, width));
        lines.push(Line::from(""));
    }
    // A mapped tool's "project changed" notice (docs/PROJECT-MAP-DESIGN.md
    // §3.7): a notice, never staleness.
    if let Some(n) = &app.snapshot.project_notice {
        lines.extend(wrapped(&format!("Project: {n}"), width, notice()));
        lines.push(Line::from(""));
    }
    match &app.snapshot.facts_state {
        None => lines.extend(wrapped("Nothing is scanned yet.", width, notice())),
        Some(s) => {
            let count = |st: FileState| app.files.files.iter().filter(|f| f.state == st).count();
            let mut text = format!(
                "{} file{} scanned",
                s.files,
                if s.files == 1 { "" } else { "s" }
            );
            // The core's rule, as the Next line counts: a recorded file
            // whose includes now land elsewhere is changed too.
            let since = app
                .snapshot
                .since_scan()
                .unwrap_or(crate::model::SinceScan {
                    changed: s.stale,
                    new: 0,
                });
            for (n, what) in [
                // The stale paths hold the missing files too (ENG-6).
                (
                    since.changed.saturating_sub(count(FileState::Missing)),
                    "changed",
                ),
                (since.new, "new"),
                (count(FileState::Missing), "missing"),
            ] {
                if n > 0 {
                    text.push_str(&format!(" · {n} {what}"));
                }
            }
            lines.extend(wrapped(&text, width, Style::default()));
        }
    }
    if !app.snapshot.units.is_empty() {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for (u, info) in app.snapshot.units.iter().zip(&app.files.units) {
            if !u.is_piece() {
                continue;
            }
            let (glyph, word) = info.label();
            let key = format!("{glyph} {word}").trim().to_string();
            match counts.iter_mut().find(|(k, _)| *k == key) {
                Some((_, n)) => *n += 1,
                None => counts.push((key, 1)),
            }
        }
        let text = counts
            .iter()
            .map(|(k, n)| format!("{n} {k}"))
            .collect::<Vec<_>>()
            .join(" · ");
        lines.extend(headed(
            &format!("Pieces ({}): {text}", app.snapshot.piece_count()),
            width,
        ));
    }
    let start = lines.len();
    lines.extend(summary_features(app, width, links, start));
    let start = lines.len();
    lines.extend(summary_speed(app, width, links, start));
    // (The read model's own note — "no plan — run `harness plan`" — is the
    // CLI's wording; the Next step above says it the cockpit's way.)
    // A piece being written already says so in the Next line, in words.
    let piece_busy = app
        .files
        .units
        .iter()
        .any(|i| matches!(i.state, UnitState::Busy(_)));
    if let Some(h) = app.holder.as_ref().filter(|_| !piece_busy) {
        lines.extend(wrapped(
            &format!("Busy: {}", files::Busy::running_words(&h.command)),
            width,
            attention(),
        ));
    }
    // No in-pane "Last:" line: the status line holds it (fix pass, item 14).
    // A failing unit, or one that needs attention: one item per unit, a
    // jump to its row in the Units list (its one place in the tree).
    type UnitPick = fn(&files::UnitInfo) -> bool;
    let unit_groups: [(&str, UnitPick); 2] = [
        ("Failing", |i| matches!(i.state, UnitState::Failing)),
        ("Needs attention", |i| {
            i.not_measured || matches!(i.state, UnitState::Attention(_))
        }),
    ];
    for (title, pick) in unit_groups {
        let picked: Vec<(&UnitView, &files::UnitInfo)> = app
            .snapshot
            .units
            .iter()
            .zip(&app.files.units)
            .filter(|(_, info)| pick(info))
            .collect();
        if picked.is_empty() {
            continue;
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(format!("{title}:"), bold())));
        // Two or more pieces whose last check was made elsewhere
        // wait for the same thing: said once, the pieces named briefly (the
        // checker's walk of 2026-12-15 read the same line under each of
        // cmark's 18 pieces). One piece keeps its own line.
        let elsewhere = |i: &files::UnitInfo| {
            matches!(
                i.state,
                UnitState::Attention(files::Cause::MadeElsewhere { .. })
            )
        };
        let ids: Vec<String> = picked
            .iter()
            .filter(|(_, s)| elsewhere(s))
            .map(|(u, _)| u.unit.id.clone())
            .collect();
        let picked: Vec<(&UnitView, &files::UnitInfo)> = if ids.len() >= 2 {
            let glyph = picked
                .iter()
                .find(|(_, s)| elsewhere(s))
                .map_or("⚠", |(_, i)| i.label().0);
            lines.push(Line::from(clipped(
                vec![
                    Span::raw("  "),
                    Span::styled(format!("{glyph} "), glyph_style(glyph)),
                    Span::raw(made_elsewhere_words(ids.len())),
                ],
                width,
            )));
            let what = if app.recheck_run.is_some() && app.run_stops() {
                "their re-check on this computer is stopping".to_string()
            } else if app.recheck_run.is_some() && app.run_stands() {
                "their re-check on this computer waits until the project can be read".to_string()
            } else if app.recheck_run.is_some() {
                "being re-checked on this computer now".to_string()
            } else {
                crate::app::recheck_run::recheck_here_words(ids.len())
            };
            let named = format!("{} — {what}", crate::rust_program::changed_ids(&ids));
            for row in word_wrap(&named, width.saturating_sub(4).max(8)) {
                lines.push(Line::from(format!("    {row}")));
            }
            picked.into_iter().filter(|(_, s)| !elsewhere(s)).collect()
        } else {
            picked
        };
        for (unit, info) in picked {
            let (glyph, _) = info.label();
            // Each item says why and what to do, not its state again.
            let word = match &info.state {
                _ if info.not_measured => files::NOT_MEASURED_SHORT.into(),
                UnitState::Attention(cause) => cause.short().to_string(),
                _ => "its last check was red — open it, Show the checks".into(),
            };
            links.push((lines.len(), Selection::Unit(unit.unit.id.clone())));
            lines.push(Line::from(clipped(
                vec![
                    Span::raw("  "),
                    Span::styled(format!("{glyph} "), glyph_style(glyph)),
                    Span::raw(unit.unit.id.clone()),
                    Span::styled(format!(" · {}", unit.unit.files.join(", ")), label_role()),
                ],
                width,
            )));
            // Under the name, indented (wrapping drops leading spaces).
            for row in word_wrap(&word, width.saturating_sub(4).max(8)) {
                lines.push(Line::from(format!("    {row}")));
            }
        }
    }
    type Pick = fn(&files::FileInfo) -> bool;
    let groups: [(&str, Pick); 2] = [
        ("Changed since the scan", |f| {
            matches!(f.state, FileState::Changed | FileState::Missing)
        }),
        ("New (not scanned yet)", |f| f.state == FileState::New),
    ];
    for (title, pick) in groups {
        let picked: Vec<&files::FileInfo> = app.files.files.iter().filter(|f| pick(f)).collect();
        if picked.is_empty() {
            continue;
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(format!("{title}:"), bold())));
        let changed = picked.iter().any(|f| f.state != FileState::New);
        for f in picked {
            let (glyph, _) = files::file_label(&app.files, &f.state);
            // Each file's own word; what to do is said once, under the list
            // (finding 15 of the newcomer's ten minutes).
            let word = match &f.state {
                FileState::Missing => " — missing",
                FileState::Changed => " — changed",
                _ => "",
            };
            links.push((lines.len(), Selection::File(f.path.clone())));
            lines.push(Line::from(clipped(
                vec![
                    Span::raw("  "),
                    Span::styled(format!("{glyph} "), glyph_style(glyph)),
                    Span::raw(f.path.clone()),
                    Span::styled(word.to_string(), label_role()),
                ],
                width,
            )));
        }
        lines.extend(wrapped(
            if changed {
                "Scan the project again to read them."
            } else {
                "Scan the project to read them."
            },
            width,
            Style::default(),
        ));
    }
    lines
}

/// The project summary's features line (§8.4), a link to the group.
fn summary_features(
    app: &App,
    width: usize,
    links: &mut Vec<(usize, Selection)>,
    start: usize,
) -> Vec<Line<'static>> {
    let model = &app.features;
    let text = match &model.group {
        // A library (no single main()): features do not apply; say nothing.
        featmap::Group::NoFile if model.no_single_main => return Vec::new(),
        featmap::Group::NoFile => "Features: none yet — see Features".to_string(),
        featmap::Group::Invalid(_) => "Features: features.toml has an error — see Features".into(),
        featmap::Group::Valid => {
            let mut counts: Vec<(&'static str, usize)> = Vec::new();
            // The counts only: what was run and how each unit is checked
            // are the Features View's to say (pass 1 of the 2026-10-18
            // critique: no dense parenthetical here).
            for f in &model.features {
                let key = summary_key(&f.state);
                match counts.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((key, 1)),
                }
            }
            let mut text = format!(
                "Features: {} — {}",
                model.features.len(),
                counts
                    .iter()
                    .map(|(k, n)| summary_count(k, *n))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let behind = model.recheck.len();
            if behind > 0 {
                text.push_str(&format!(
                    " · {behind} piece{} not re-checked",
                    plural_s(behind)
                ));
            }
            text
        }
    };
    let mut lines = vec![Line::from("")];
    links.push((start + lines.len(), Selection::Features));
    lines.extend(headed(&text, width));
    lines
}

/// The project summary's Speed line (docs/PERF-DESIGN.md §3.11), a link to
/// the group; nothing without a workloads file.
fn summary_speed(
    app: &App,
    width: usize,
    links: &mut Vec<(usize, Selection)>,
    start: usize,
) -> Vec<Line<'static>> {
    let Some(text) = app.speed.summary_line() else {
        return Vec::new();
    };
    links.push((start, Selection::Speed));
    let mut lines = wrapped(&text, width, Style::default());
    for (fact, _) in app.speed.program_differences() {
        links.push((start + lines.len(), Selection::Speed));
        lines.extend(wrapped(&format!("Speed: {fact} — see Speed"), width, bad()));
    }
    lines
}

/// How a row's sentence names its side.
fn speed_side_label(side: &speed::SideKey) -> String {
    match side {
        speed::SideKey::C => "the C".into(),
        speed::SideKey::AsItStands => "the program as it stands".into(),
        speed::SideKey::Unit(id) => id.clone(),
    }
}

/// A row's numbers and its answer with `tail` after them, in `room`
/// columns: the memory goes first, then `against …` (the C's time it was
/// compared with), then the CPU time; `None` when even the answer alone
/// does not fit with it (with `short`, its short form is tried last).
fn speed_line_with(
    w: &harness_core::perf::words::RowWords,
    tail: &str,
    room: usize,
    short: bool,
) -> Option<String> {
    let mut answers = vec![w.wide.as_str()];
    if short {
        answers.push(w.short.as_str());
    }
    for (i, answer) in answers.into_iter().enumerate() {
        let most = if i == 0 { w.numbers.len() } else { 0 };
        for keep in (0..=most).rev() {
            use harness_core::perf::words::{join_numbers, with_answer};
            let line = format!(
                "{}{tail}",
                with_answer(&join_numbers(&w.numbers[..keep]), answer)
            );
            if width_of(&line) <= room {
                return Some(line);
            }
        }
    }
    None
}

/// A row's words with its reading against the budget after them (`tail`,
/// each part in its own style: `· over your budget`, `· accepted`), in
/// `room` columns: the memory goes first, then the CPU time, then the wide
/// answer for the short one — the reading stays to the last.
fn speed_with_tail(
    w: &harness_core::perf::words::RowWords,
    tail: &[(String, Style)],
    room: usize,
    style: Style,
) -> Vec<Span<'static>> {
    let joined: String = tail.iter().map(|(t, _)| t.as_str()).collect();
    // Then the short answer without its interval (`slower 6.2 %`); last,
    // the reading alone.
    let head = match speed_line_with(w, &joined, room, true) {
        Some(line) => line[..line.len() - joined.len()].to_string(),
        None => speed::split_interval(&w.short).0.trim_end().to_string(),
    };
    if width_of(&head) + width_of(&joined) > room {
        return tail
            .iter()
            .enumerate()
            .map(|(i, (t, s))| {
                let t = if i == 0 {
                    t.trim_start_matches(" · ")
                } else {
                    t
                };
                Span::styled(t.to_string(), *s)
            })
            .collect();
    }
    let mut spans = vec![Span::styled(head, style)];
    spans.extend(tail.iter().map(|(t, s)| Span::styled(t.clone(), *s)));
    spans
}

/// The words a row of `side` on `workload` ends with: the program's
/// reading against the budget when the row is the one it rests on
/// (`· over your budget` in the attention colour, unless only accepted
/// pieces cost it; `· within your budget`; `· not sure`; nothing when not
/// judged), and `· accepted` on a piece whose acceptance counts.
fn budget_tail(
    model: &speed::SpeedModel,
    side: &speed::SideKey,
    row: &speed::SpeedRow,
) -> Vec<(String, Style)> {
    let mut tail = Vec::new();
    if !row.out_of_date.is_empty() {
        return tail;
    }
    if let Some(r) = model.reading_of(side, &row.workload) {
        if let Some(short) = r.reading.short() {
            let style = if r.reading == harness_core::perf::budget::Reading::Over
                && !r.over_by_accepted()
            {
                attention()
            } else {
                Style::default()
            };
            tail.push((format!(" · {short}"), style));
        }
    }
    if let speed::SideKey::Unit(id) = side {
        let counts = model.standing(id).is_some_and(|s| {
            matches!(
                s.standing,
                harness_core::perf::budget::Standing::Accepted
                    | harness_core::perf::budget::Standing::SlowerThanAccepted
            )
        });
        if counts {
            tail.push((" · accepted".into(), label_role()));
        }
    }
    tail
}

/// One row of the Speed View: the workload, a measured row's own numbers
/// and its answer (the short form alone, dimmed with "out of date: …",
/// when stale), and its last-try or found-before line. During a
/// measurement started here (`mark`): a row it has not reached yet ends
/// "· earlier", dimmed; the row it is on says "measuring" with its
/// progress in place of its answer; a row it replaced ends with what it
/// was, when that compares.
fn speed_row_lines(
    row: &speed::SpeedRow,
    mark: &speed::RowMark,
    column: usize,
    width: usize,
    tail: &[(String, Style)],
) -> Vec<Line<'static>> {
    let name = ellipsis(
        &display::line(&row.workload),
        column.saturating_sub(2).max(4),
    );
    let pad = column.saturating_sub(width_of(&name));
    let lead = format!("  {name}{}", " ".repeat(pad));
    let room = width.saturating_sub(width_of(&lead));
    let mut spans = vec![Span::raw(lead)];
    match mark {
        speed::RowMark::Earlier => {
            // From before: "earlier" is kept as long as the answer fits
            // with it.
            let text = speed_line_with(&row.words, " · earlier", room, true)
                .unwrap_or_else(|| row.words.line(room));
            spans.push(Span::styled(text, muted()));
        }
        speed::RowMark::Measuring(progress) => {
            let text = match progress {
                Some(p) => format!("measuring — {}", display::line(p)),
                None => "measuring".to_string(),
            };
            spans.push(Span::styled(text, notice()));
        }
        speed::RowMark::Was(was) if row.out_of_date.is_empty() => {
            let was = format!(" · was {was}");
            let reading: String = tail.iter().map(|(t, _)| t.as_str()).collect();
            match speed_line_with(&row.words, &format!("{was}{reading}"), room, false) {
                Some(line) => {
                    let head = line[..line.len() - was.len() - reading.len()].to_string();
                    spans.push(Span::raw(head));
                    spans.push(Span::styled(was, label_role()));
                    spans.extend(tail.iter().map(|(t, s)| Span::styled(t.clone(), *s)));
                }
                // The memory, the CPU time, then the `was` part go: never
                // the answer, and the reading after it the last.
                None => spans.extend(speed_with_tail(&row.words, tail, room, Style::default())),
            }
        }
        _ if row.out_of_date.is_empty() && !tail.is_empty() => {
            spans.extend(speed_with_tail(&row.words, tail, room, Style::default()));
        }
        _ if row.out_of_date.is_empty() => {
            // A measured row's own numbers, then its answer, as wide as the
            // pane allows (memory goes first, then the CPU time); uncoloured,
            // so "about as fast"'s small difference never reads as a finding.
            // The C's row measured on a busy computer needs attention: its
            // line ends with the mark, in the attention colour.
            let style = if row.words.busy.is_some() {
                attention()
            } else {
                Style::default()
            };
            spans.push(Span::styled(row.words.line(room), style));
        }
        _ => {
            spans.push(Span::styled(row.words.short.clone(), muted()));
            spans.push(Span::styled(
                format!(" · out of date: {}", row.out_of_date.join(", ")),
                label_role(),
            ));
        }
    }
    let mut lines = vec![Line::from(clipped(spans, width))];
    // Under its row, wrapped whole at a shallow indent: never cut mid-word
    // beside a wide workload column.
    for d in &row.words.details {
        if d.starts_with("last try:") || d.starts_with("a difference found before") {
            for part in word_wrap(d, width.saturating_sub(4)) {
                lines.push(Line::from(Span::styled(
                    format!("    {part}"),
                    label_role(),
                )));
            }
        }
    }
    lines
}

/// The Speed View's sections as they are laid out: each row a link, its
/// sentence kept for the focused row.
struct SpeedSection<'l, 'r> {
    lines: &'l mut Vec<Line<'static>>,
    links: &'l mut Vec<(usize, Selection)>,
    sentences: Vec<Option<(speed::SideKey, &'r speed::SpeedRow)>>,
    column: usize,
    width: usize,
    /// The model the rows are from.
    model: &'r speed::SpeedModel,
    /// The last measurement started here, if any.
    rerun: Option<&'r speed::Rerun>,
    /// The row it is on now, while it runs.
    now: Option<&'r speed::InProgress>,
    /// The focused link, when the View has the keys.
    focused: Option<usize>,
    /// The focused row's sentence was laid out under it.
    shown: bool,
}

impl<'r> SpeedSection<'_, 'r> {
    fn push(
        &mut self,
        heading: Line<'static>,
        heading_link: Option<Selection>,
        side: speed::SideKey,
        rows: &'r [speed::SpeedRow],
    ) {
        if let Some(sel) = heading_link {
            self.links.push((self.lines.len(), sel));
            self.sentences.push(None);
        }
        self.lines.push(heading);
        for row in rows {
            let link = match &side {
                speed::SideKey::Unit(id) => Selection::Unit(id.clone()),
                _ => Selection::Speed,
            };
            self.links.push((self.lines.len(), link));
            self.sentences.push(Some((side.clone(), row)));
            let mark = self.rerun.map_or(speed::RowMark::None, |r| {
                r.mark(self.model, &side, row, self.now)
            });
            // A row being measured, or not reached yet, is from before: its
            // reading too.
            let tail = match mark {
                speed::RowMark::None | speed::RowMark::Was(_) => {
                    budget_tail(self.model, &side, row)
                }
                _ => Vec::new(),
            };
            // Its numbers in the budget's rounding when a reading follows
            // them, so the two never seem to disagree.
            let shown = if tail.is_empty() {
                None
            } else {
                budget_rounded(self.model, &side, row)
            };
            self.lines.extend(speed_row_lines(
                shown.as_ref().unwrap_or(row),
                &mark,
                self.column,
                self.width,
                &tail,
            ));
            // The focused row's full words, right under it (fix 17 of the
            // newcomer walk: said at the end of the View, they fell below
            // the pane's last row and nothing seemed to appear).
            if self.focused == Some(self.links.len() - 1) {
                self.shown = true;
                self.lines
                    .extend(speed_sentence_lines(self.model, &side, row, self.width));
            }
        }
    }
}

/// A Speed row's full sentence and details, shown under the row while it
/// is focused: its headline, its details, the program's reading against
/// the budget there, the piece's standing, where it was measured.
fn speed_sentence_lines(
    model: &speed::SpeedModel,
    side: &speed::SideKey,
    row: &speed::SpeedRow,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let inner = width.saturating_sub(4);
    let mut push = |text: &str, style: Style| {
        for part in word_wrap(text, inner) {
            lines.push(Line::from(Span::styled(format!("    {part}"), style)));
        }
    };
    push(
        &format!(
            "{} on {} — {}",
            speed_side_label(side),
            display::line(&row.workload),
            row.words.headline
        ),
        Style::default(),
    );
    for d in &row.words.details {
        let style = if row.words.busy.as_ref() == Some(d) {
            attention()
        } else {
            label_role()
        };
        push(d, style);
    }
    // The program's reading against the budget on this row, and the
    // piece's own standing, in harness-core's words.
    if let (Some(r), Some(p)) = (
        model.reading_of(side, &row.workload),
        model.assessment.as_ref().and_then(|a| a.percent),
    ) {
        let style =
            if r.reading == harness_core::perf::budget::Reading::Over && !r.over_by_accepted() {
                attention()
            } else {
                Style::default()
            };
        push(
            &format!(
                "The program on {}",
                harness_core::perf::budget::reading_words(r, p)
            ),
            style,
        );
    }
    if let speed::SideKey::Unit(id) = side {
        if let Some(s) = model.standing(id) {
            let percent = model.assessment.as_ref().and_then(|a| a.percent);
            push(
                &format!(
                    "{id}: {}",
                    harness_core::perf::budget::standing_words(s, percent, false)
                ),
                Style::default(),
            );
        }
    }
    push(&row.measured_on, label_role());
    if !row.out_of_date.is_empty() {
        push(
            &format!("out of date: {}", row.out_of_date.join(", ")),
            attention(),
        );
    }
    lines
}

/// `row` with its "slower" answer in the budget's rounding
/// ([`harness_core::perf::budget::slower_row_words`]) when a budget is set
/// and the program's reading against it is said at the row's end: `slower
/// 11 % (10.04–11 %) · over your budget`, never `(10–11 %)` against a
/// budget of 10 %. `None` (the row's own words) on every other row.
fn budget_rounded(
    model: &speed::SpeedModel,
    side: &speed::SideKey,
    row: &speed::SpeedRow,
) -> Option<speed::SpeedRow> {
    use harness_core::perf::{budget, words::SHORT_WIDTH};
    if !row.out_of_date.is_empty() || row.words.answer != "slower" {
        return None;
    }
    let percent = model.assessment.as_ref()?.percent?;
    model.reading_of(side, &row.workload)?.reading.short()?;
    let (x, low, high) = row.words.shift?;
    let answer = budget::slower_row_words(x, low, high, percent as f64);
    // A row on several cores keeps its mark in place of the interval, as
    // its own short form does.
    let answer = if speed::is_parallel(&row.words) {
        let head = speed::split_interval(&answer).0.to_string();
        let marked = format!("{head} · parallel");
        if width_of(&marked) <= SHORT_WIDTH {
            marked
        } else {
            head
        }
    } else {
        answer
    };
    let mut shown = row.clone();
    shown.words.short = answer.clone();
    shown.words.wide = answer;
    Some(shown)
}

/// The Speed View (docs/PERF-DESIGN.md §3.11): the header the rows record,
/// the C alone, the program as it stands, each unit worst first; the
/// focused row's full sentence below.
/// The Inputs row's View, headed "Real inputs" (docs/topics/judge.md
/// "Many real inputs"): its Next line, what the check is, then what it
/// found — every word the report's or the read's.
fn inputs_view(app: &App, width: usize) -> Vec<Line<'static>> {
    use crate::inputs::Tone as T;
    let mut lines = next_lines(app, &Selection::Inputs, width);
    lines.extend(wrapped(crate::inputs::INTRO, width, Style::default()));
    lines.push(Line::from(""));
    let cx = app.inputs_card_context();
    for l in crate::inputs::card(&app.snapshot.inputs, &cx) {
        let style = match l.tone {
            T::Plain => Style::default(),
            T::Good => good(),
            T::Bad => bad(),
            T::Attention => attention(),
            T::Label => label_role(),
        };
        // The report's words came from tools and files: filtered; a list's
        // item keeps its indent on every row it wraps to.
        let text = display::line(&l.text);
        let body = text.trim_start_matches(' ');
        let indent = " ".repeat(text.len() - body.len());
        for row in word_wrap(body, width.saturating_sub(indent.len()).max(1)) {
            lines.push(Line::from(Span::styled(format!("{indent}{row}"), style)));
        }
    }
    lines
}

/// The Program row's View, headed "The Rust program" (docs/SCHEMAS.md
/// "`harness export`"): its Next line, then a few plain lines by state —
/// what is missing, where it would go, where it went and what to type
/// there, what changed since.
fn rust_program_view(app: &App, width: usize) -> Vec<Line<'static>> {
    let mut lines = next_lines(app, &Selection::RustProgram, width);
    let cx = app.rust_program_card_context(width);
    lines.extend(tone_lines(
        &crate::rust_program::card(app.rust_program_row(), &cx),
        width,
    ));
    lines
}

/// Card lines in their colours, wrapped to `width`; a list's item keeps
/// its indent on every row it wraps to. The words came from tools and
/// files: filtered.
fn tone_lines(card: &[crate::inputs::CardLine], width: usize) -> Vec<Line<'static>> {
    use crate::inputs::Tone as T;
    let mut lines = Vec::new();
    for l in card {
        let style = match l.tone {
            T::Plain => Style::default(),
            T::Good => good(),
            T::Bad => bad(),
            T::Attention => attention(),
            T::Label => label_role(),
        };
        let text = display::line(&l.text);
        let body = text.trim_start_matches(' ');
        let indent = " ".repeat(text.len() - body.len());
        for row in word_wrap(body, width.saturating_sub(indent.len()).max(1)) {
            lines.push(Line::from(Span::styled(format!("{indent}{row}"), style)));
        }
    }
    lines
}

fn speed_view(app: &App, width: usize, links: &mut Vec<(usize, Selection)>) -> Vec<Line<'static>> {
    let model = &app.speed;
    let mut lines = next_lines(app, &Selection::Speed, width);
    lines.extend(proposal_block(
        app,
        crate::app::features_edit::DraftKind::Workloads,
        width,
    ));
    match &model.group {
        speed::Group::NoFile => {
            lines.extend(wrapped(
                "Speed compares the C against the Rust in use: the program runs your \
                 workloads — inputs you choose — first as the C, then with each piece's \
                 Rust, many times each, and says which is faster and by how much.",
                width,
                Style::default(),
            ));
            return lines;
        }
        speed::Group::NoWorkload => {
            lines.extend(wrapped(
                "Your workloads file has no workload yet.",
                width,
                Style::default(),
            ));
            return lines;
        }
        speed::Group::FileError(why) => {
            lines.extend(wrapped(
                // The error names the file, its line and column.
                &display::line(why),
                width,
                bold(),
            ));
            lines.extend(wrapped(
                "Until it is fixed, the harness cannot measure speed — verify and migrations still work.",
                width,
                notice(),
            ));
            return lines;
        }
        _ => {}
    }
    lines.extend(wrapped(
        "Speed — your workloads, the C against the Rust in use",
        width,
        bold(),
    ));
    // The speed budget, one line (docs/SPEED-BUDGET-DESIGN.md §2).
    match &model.budget {
        Ok(b) => lines.extend(wrapped(
            &harness_core::perf::budget::budget_heading(b.percent),
            width,
            Style::default(),
        )),
        Err(e) => lines.extend(wrapped(
            &format!(
                "Budget: its file cannot be read — {}",
                display::line(e.lines().next().unwrap_or_default())
            ),
            width,
            bold(),
        )),
    }
    for h in &model.header {
        lines.extend(wrapped(h, width, label_role()));
    }
    // While a measurement runs, the Next line above says so (and that rows
    // appear as each finishes): not said twice.
    for e in &model.errors {
        lines.extend(wrapped(e, width, bold()));
    }
    lines.push(Line::from(""));
    // The workload column: the longest workload id + 2.
    let all_rows = model
        .c_rows
        .iter()
        .chain(&model.program_rows)
        .chain(model.units.iter().flat_map(|u| &u.rows));
    let column = all_rows
        .map(|r| width_of(&display::line(&r.workload)))
        .max()
        .unwrap_or(0)
        + 2;
    let column = column.min(width.saturating_sub(2 + 26).max(6));
    // Each row is a link (its unit, or Speed itself) so the focused one's
    // full sentence shows below.
    let mut section = SpeedSection {
        lines: &mut lines,
        links,
        sentences: Vec::new(),
        column,
        width,
        model,
        rerun: app.speed_rerun.as_ref(),
        now: app
            .run
            .as_ref()
            .filter(|_| app.running)
            .and_then(|r| r.narrator.perf_on()),
        focused: (app.focus == Focus::View).then_some(app.link).flatten(),
        shown: false,
    };
    if model.group == speed::Group::NotYetRun {
        section
            .lines
            .extend(wrapped("Nothing measured yet.", width, notice()));
    } else if model.c_rows.is_empty() {
        // Units measured alone (`--unit`): the C alone is not, yet.
        section
            .lines
            .push(Line::from(Span::styled("The original C", bold())));
        section.lines.extend(wrapped(
            "not measured yet — Measure speed on this row measures the C alone; measuring one \
             piece does not",
            width,
            notice(),
        ));
    } else {
        section.push(
            Line::from(Span::styled("The original C", bold())),
            None,
            speed::SideKey::C,
            &model.c_rows,
        );
    }
    if !model.program_rows.is_empty() {
        let held = model.held.len();
        let left = model.left_out.len();
        let heading = if left == 0 {
            format!("As it stands ({held} piece{})", plural_s(held))
        } else {
            format!(
                "As it stands ({held} of {} pieces — {left} left out)",
                held + left
            )
        };
        section.push(
            Line::from(clipped(vec![Span::styled(heading, bold())], width)),
            None,
            speed::SideKey::AsItStands,
            &model.program_rows,
        );
        for (fact, which) in model.program_differences() {
            section.lines.extend(wrapped(&fact, width, bad()));
            section.lines.extend(wrapped(&which, width, label_role()));
        }
    }
    for u in &model.units {
        // An acceptance that no longer holds, said on the piece's heading.
        let mut heading = vec![Span::styled(u.id.clone(), bold())];
        match model.standing(&u.id).map(|s| s.standing) {
            Some(harness_core::perf::budget::Standing::SlowerThanAccepted) => heading.push(
                Span::styled(" · slower than when you accepted it", attention()),
            ),
            Some(harness_core::perf::budget::Standing::Lapsed) => heading.push(Span::styled(
                " · its Rust changed since you accepted it",
                attention(),
            )),
            _ => {}
        }
        section.push(
            Line::from(clipped(heading, width)),
            Some(Selection::Unit(u.id.clone())),
            speed::SideKey::Unit(u.id.clone()),
            &u.rows,
        );
    }
    let shown = section.shown;
    let sentences = section.sentences;
    if !model.orphans.is_empty() {
        let more = match model.orphans_more {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        lines.push(Line::from(""));
        lines.extend(wrapped(
            &format!(
                "Results of pieces no longer in the plan (in {}/perf/units/): {}{more}",
                model.ledger_rel,
                model.orphans.join(", ")
            ),
            width,
            notice(),
        ));
    }
    // The focused row's full sentence is laid out under the row itself; with
    // none focused, how to read one.
    if !shown && sentences.iter().any(Option::is_some) {
        lines.push(Line::from(""));
        lines.extend(wrapped(
            "Move to a row (Tab, then ↓) to read its full words.",
            width,
            label_role(),
        ));
    }
    lines
}

/// A directory's View: its files and their states, each a link.
fn dir_view(
    app: &App,
    dir: &str,
    width: usize,
    links: &mut Vec<(usize, Selection)>,
) -> Vec<Line<'static>> {
    // Nothing to do on a folder: its Next line names the tool's step (§9.8).
    let mut lines = next_lines(app, &Selection::Dir(dir.to_string()), width);
    let rollup = dir_rollup(app, dir).words();
    if !rollup.is_empty() {
        lines.extend(wrapped(&rollup, width, label_role()));
    }
    let prefix = format!("{dir}/");
    for f in app
        .files
        .files
        .iter()
        .filter(|f| f.path.starts_with(&prefix))
    {
        let (glyph, word) = files::file_label(&app.files, &f.state);
        links.push((lines.len(), Selection::File(f.path.clone())));
        lines.push(Line::from(clipped(
            vec![
                Span::styled(format!("{glyph:<2} "), glyph_style(glyph)),
                Span::raw(f.path[prefix.len()..].to_string()),
                Span::styled(format!("  {word}"), label_role()),
            ],
            width,
        )));
    }
    lines
}

/// "From the last map" preface when the map is out of date or unreadable
/// (§8.4): every map-derived line below it is the last map's, and no
/// negative claim is made from it.
fn map_preface(app: &App, width: usize) -> Vec<Line<'static>> {
    match &app.features.map {
        featmap::MapStatus::OutOfDate(why) => wrapped(
            &format!("From the last map — out of date ({})", why.join(", ")),
            width,
            attention(),
        ),
        featmap::MapStatus::Unreadable(why) => wrapped(
            &format!("The map could not be read: {why}"),
            width,
            attention(),
        ),
        _ => Vec::new(),
    }
}

/// The Features group's View (§8.4).
fn features_view(
    app: &App,
    width: usize,
    links: &mut Vec<(usize, Selection)>,
) -> Vec<Line<'static>> {
    let mut lines = next_lines(app, &Selection::Features, width);
    lines.extend(proposal_block(
        app,
        crate::app::features_edit::DraftKind::Features,
        width,
    ));
    let model = &app.features;
    match &model.group {
        featmap::Group::NoFile => {
            lines.extend(wrapped(
                "A feature is something a person does with the program and can see the \
                 result of. Each is one or more runs of the whole program; every Re-check \
                 then runs them on the C and on the program with the piece's Rust.",
                width,
                Style::default(),
            ));
            lines.push(Line::from(""));
            if model.no_single_main && app.snapshot.facts.is_some() {
                lines.extend(wrapped(
                    "Features need a program with one main() — this target has none (a \
                     library?); not supported yet.",
                    width,
                    notice(),
                ));
            }
            return lines;
        }
        featmap::Group::Invalid(why) => {
            lines.extend(wrapped(
                &format!("features.toml has an error: {why}"),
                width,
                attention(),
            ));
            lines.push(Line::from(""));
            // The Next step above says Edit; two errors need another fix.
            if why.contains("symlink") {
                lines.extend(wrapped(
                    "Replace the symlink with a regular file outside the cockpit.",
                    width,
                    bold(),
                ));
            } else if why.contains("newer harness") {
                lines.extend(wrapped("Update the harness.", width, bold()));
            }
            lines.extend(wrapped(
                "Until it is fixed, checks do not run your features — Re-checks and \
                 migrations still work, and say so.",
                width,
                notice(),
            ));
            return lines;
        }
        featmap::Group::Valid => {}
    }
    if model.features.is_empty() {
        return lines;
    }
    if model.no_single_main {
        lines.extend(wrapped(
            "Features need a program with one main() — the scan shows none (a \
             library?); not supported yet.",
            width,
            notice(),
        ));
    }
    lines.extend(map_preface(app, width));
    for f in &model.features {
        links.push((lines.len(), Selection::Feature(f.id.clone())));
        let glyph = f.state.glyph();
        let mut word = f.state.word();
        if let Some(also) = &f.also {
            word.push_str(&format!(" · {also}"));
        }
        lines.push(Line::from(clipped(
            vec![
                Span::styled(format!("{glyph} "), glyph_style(glyph)),
                Span::raw(display::line(&f.name)),
                Span::styled(format!("  {word}"), label_role()),
            ],
            width,
        )));
        let count =
            |pick: fn(&featmap::UnitRow) -> bool| f.units.iter().filter(|r| pick(r)).count();
        // The units in the program (what "k of n" counts), and apart the
        // ones outside it; "not mapped" when the map has none of its
        // scenarios (review C6/C13).
        let outside = count(|r| r.result == featmap::UnitResult::Outside);
        let inside = f.units.len() - outside;
        let mapped = f.scenarios.iter().any(|s| s.record.is_some());
        let noted = f.scenarios.iter().all(|s| {
            s.record
                .as_ref()
                .is_some_and(|r| r.noted == "complete" && r.probe_agrees)
        });
        let mut parts = vec![if !mapped {
            "not mapped".to_string()
        } else if !noted && inside == 0 {
            "its pieces not known (map incomplete)".to_string()
        } else {
            format!("{inside} piece{}", plural_s(inside))
        }];
        if outside > 0 {
            parts.push(format!("{outside} outside the program"));
        }
        for (n, what) in [
            (count(|r| r.result == featmap::UnitResult::Passed), "pass"),
            (
                count(|r| matches!(r.result, featmap::UnitResult::Failed(_))),
                "fail",
            ),
            (
                count(|r| {
                    r.has_rust
                        && matches!(
                            r.result,
                            featmap::UnitResult::NotChecked | featmap::UnitResult::Absent
                        )
                }),
                "not re-checked",
            ),
            (
                count(|r| {
                    !r.has_rust
                        && matches!(
                            r.result,
                            featmap::UnitResult::NotChecked | featmap::UnitResult::Absent
                        )
                }),
                "still C",
            ),
        ] {
            if n > 0 {
                parts.push(format!("{n} {what}"));
            }
        }
        lines.push(Line::from(Span::styled(
            clip(&format!("    {}", parts.join(" · ")), width),
            label_role(),
        )));
    }
    lines.push(Line::from(""));
    if model.watched > 0 || !model.unwatched.is_empty() {
        let mut text = format!(
            "{}our features ran {} of the {} functions the map watches",
            if model.map.current() {
                "Y"
            } else {
                "In the last map, y"
            },
            model.ran,
            model.watched
        );
        if !model.unwatched.is_empty() {
            text.push_str(&format!(
                " ({} more could not be watched)",
                model.unwatched.len()
            ));
        }
        text.push('.');
        lines.extend(wrapped(&text, width, Style::default()));
    }
    if model.complete {
        let facts = app.snapshot.facts.as_ref();
        let never: Vec<(String, String)> = facts
            .map(|f| {
                let mut seen = std::collections::BTreeSet::new();
                f.symbols
                    .iter()
                    .filter(|s| s.is_function())
                    .map(|s| (s.file.clone(), s.name.clone()))
                    .filter(|p| seen.insert(p.clone()))
                    .filter(|p| !model.by_function.contains_key(p) && !model.unwatched.contains(p))
                    .collect()
            })
            .unwrap_or_default();
        if !never.is_empty() {
            lines.extend(wrapped(
                &format!(
                    "{} function{} no feature ran:",
                    never.len(),
                    plural_s(never.len())
                ),
                width,
                bold(),
            ));
            for (file, name) in never.iter().take(20) {
                links.push((lines.len(), Selection::Function(file.clone(), name.clone())));
                lines.push(Line::from(clipped(
                    vec![
                        Span::raw(format!("  {}()", short_symbol(name))),
                        Span::styled(format!("  {file}"), label_role()),
                    ],
                    width,
                )));
            }
            if never.len() > 20 {
                lines.push(Line::from(Span::styled(
                    format!("  … {} more", never.len() - 20),
                    label_role(),
                )));
            }
        }
    }
    lines.push(Line::from(""));
    lines.extend(wrapped(
        "Edited features.toml outside the cockpit? Press g to re-read.",
        width,
        label_role(),
    ));
    lines
}

/// A feature state's key in the summary's counts.
fn summary_key(state: &featmap::FeatureState) -> &'static str {
    use featmap::FeatureState as S;
    match state {
        S::Failing => "failing",
        S::ScenarioCannotRun => "cannot-run",
        S::NeedsRecheck => "recheck",
        S::NotMapped => "not-mapped",
        S::MapOutOfDate => "out-of-date",
        S::MapIncomplete => "incomplete",
        S::ReachesNoUnit => "no-unit",
        S::AllMigrated => "migrated",
        S::HoldsSoFar { .. } => "holds",
        S::AllC => "all-c",
        S::SeeUnits => "see",
    }
}

/// "3 need a re-check", "1 holds so far": a count in words (review C13).
fn summary_count(key: &str, n: usize) -> String {
    let one = n == 1;
    let words = match key {
        "failing" => "failing",
        "cannot-run" if one => "has a scenario that cannot run",
        "cannot-run" => "have a scenario that cannot run",
        "recheck" if one => "needs a re-check",
        "recheck" => "need a re-check",
        "not-mapped" => "not mapped yet",
        "out-of-date" => "with the map out of date",
        "incomplete" => "with the map incomplete",
        "no-unit" if one => "reaches no piece",
        "no-unit" => "reach no piece",
        "migrated" => "with all pieces migrated",
        "holds" if one => "holds so far",
        "holds" => "hold so far",
        "all-c" => "still all C",
        _ => "to see",
    };
    format!("{n} {words}")
}

/// The card's line for the tables the harness copied into a piece's Rust in
/// use: `Tables: 2 copied from the C by the harness (22,345 values)`. `None`
/// for a file that holds none.
fn tables_line(tables: crate::model::TablesInUse) -> Option<String> {
    (tables.tables > 0).then(|| {
        format!(
            "Tables: {} {}copied from the C by the harness ({} value{})",
            tables.tables,
            if tables.tables == 1 { "table " } else { "" },
            with_commas(tables.values),
            plural_s(tables.values)
        )
    })
}

/// `n` with its thousands separated by commas (`22,345`).
fn with_commas(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn plural_s(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// A unit result in words (§8.4's "Where its code lives").
fn result_words(row: &featmap::UnitRow) -> (String, Style) {
    if !row.has_rust
        && matches!(
            row.result,
            featmap::UnitResult::NotChecked | featmap::UnitResult::Absent
        )
    {
        return ("– still C".into(), muted());
    }
    match &row.result {
        featmap::UnitResult::Passed => ("✓ passed".into(), good()),
        featmap::UnitResult::Failed(ids) => (format!("✗ failed: {}", ids.join(", ")), bad()),
        featmap::UnitResult::CouldNotRun(reason) => {
            (format!("– could not run: {}", reason.words()), muted())
        }
        featmap::UnitResult::Absent => ("– not re-checked".into(), muted()),
        featmap::UnitResult::NotChecked => ("– not re-checked".into(), muted()),
        featmap::UnitResult::Outside => ("– outside the program".into(), muted()),
    }
}

/// The next step of a feature's state, in words (§8.2).
fn feature_next(f: &featmap::FeatureView) -> Option<String> {
    use featmap::FeatureState as S;
    Some(match &f.state {
        S::Failing => "Open the failing piece below and Show its checks.".into(),
        S::ScenarioCannotRun => {
            // The scenario's own reason, from wherever it is known: today's
            // read of its input file, a verdict's skip, then the map's
            // record — before any Re-check the map is all there is (the
            // whole-journey check, item 3).
            let why = f.scenarios.iter().find_map(|s| {
                let why = s
                    .unusable
                    .as_ref()
                    .map(|unusable| unusable.words())
                    .or_else(|| {
                        s.skipped
                            .map(|r| format!("{} — {}", r.words(), r.what_to_do()))
                    })
                    .or_else(|| {
                        let r = s.record.as_ref()?;
                        if !r.stable {
                            Some(
                                "its C output differs between runs — change or remove it"
                                    .to_string(),
                            )
                        } else if !r.end.starts_with("exit ") {
                            Some(format!(
                                "it did not exit ({}) — change or remove it",
                                display::line(&r.end)
                            ))
                        } else {
                            None
                        }
                    })?;
                Some(format!("Scenario {}: {why}.", s.id))
            });
            why.unwrap_or_else(|| "A scenario cannot run as written — change or remove it.".into())
        }
        // Said once, in the Next step (the whole-journey check, item 12).
        S::NeedsRecheck => return None,
        S::NotMapped | S::MapOutOfDate => "Map the features (press Enter).".into(),
        S::MapIncomplete => "A scenario's run left no usable notes, or behaved differently \
                             with them — see its line below."
            .into(),
        S::ReachesNoUnit => format!(
            "Its code is outside every piece ({} function{}), or the map could not watch it. \
             Nothing to do — or add a scenario that reaches a piece.",
            f.outside_units,
            plural_s(f.outside_units)
        ),
        S::AllMigrated | S::HoldsSoFar { .. } => {
            let mut text = "Each piece was checked with only its own Rust swapped in — no build \
                            has them all in Rust together yet."
                .to_string();
            if matches!(f.state, S::AllMigrated) && f.outside_units > 0 {
                text.push_str(&format!(
                    " {} function{} it runs {} outside every piece and stay C.",
                    f.outside_units,
                    plural_s(f.outside_units),
                    if f.outside_units == 1 { "is" } else { "are" }
                ));
            }
            text
        }
        S::AllC => return None,
        S::SeeUnits => "See its pieces below.".into(),
    })
}

/// A feature's View (§8.4).
fn feature_view(
    app: &App,
    id: &str,
    width: usize,
    links: &mut Vec<(usize, Selection)>,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let Some(f) = app.features.feature(id) else {
        return lines;
    };
    let glyph = f.state.glyph();
    let mut word = f.state.word();
    if let Some(also) = &f.also {
        word.push_str(&format!(" · {also}"));
    }
    // The id shows in each check's name, not here (the whole-journey
    // check, item 15).
    lines.push(Line::from(clipped(
        vec![
            Span::styled(format!("{glyph} "), glyph_style(glyph)),
            Span::styled(word, bold()),
        ],
        width,
    )));
    use featmap::FeatureState as S;
    // The mark in words, then the one thing to do — a re-check said once,
    // in the Next step (item 12).
    if !matches!(f.state, S::NeedsRecheck) {
        lines.extend(wrapped(&feature_mark_words(&f.state), width, label_role()));
    }
    if let Some(next) = app.pane_next(&Selection::Feature(f.id.clone())) {
        lines.extend(next_rows(app, &next, width));
    }
    if !matches!(
        f.state,
        S::NotMapped | S::MapOutOfDate | S::Failing | S::SeeUnits | S::NeedsRecheck
    ) {
        if let Some(next) = feature_next(f) {
            lines.extend(wrapped(&next, width, Style::default()));
        }
    }
    // F3's next step names its units, each a link (§8.2; review C3).
    if matches!(f.state, featmap::FeatureState::NeedsRecheck) {
        for u in &f.recheck {
            links.push((lines.len(), Selection::Unit(u.clone())));
            lines.push(Line::from(clipped(
                vec![
                    Span::raw(format!("  {u}")),
                    Span::styled("  open it", label_role()),
                ],
                width,
            )));
        }
    }
    if app.features.no_single_main {
        lines.extend(wrapped(
            "Features need a program with one main() — the scan shows none (a \
             library?); not supported yet.",
            width,
            notice(),
        ));
    }
    lines.push(Line::from(""));
    lines.extend(map_preface(app, width));
    lines.push(Line::from(Span::styled("Scenarios", bold())));
    let program = app.snapshot.program_name.clone();
    for s in &f.scenarios {
        let mut text = format!("  {} · {}", s.id, s.run.command(&program));
        text.push_str(&harness_core::beside::aside([
            s.input.clone().unwrap_or_default(),
            harness_core::beside::words(&s.run.files, display::line),
        ]));
        lines.extend(wrapped(&text, width, Style::default()));
        // Its input file cannot be used (§14.1): said before anything else.
        if let Some(why) = &s.unusable {
            let why = format!("    ⚑ {}", why.words());
            lines.extend(wrapped(&why, width, attention()));
        }
        if let Some(r) = &s.record {
            let stderr = if r.stderr_bytes == 0 {
                "stderr empty".to_string()
            } else if r.stderr_head.is_empty() {
                format!("stderr {} bytes", r.stderr_bytes)
            } else {
                format!("stderr: {}", r.stderr_head)
            };
            lines.extend(wrapped(
                &format!("    {} · stdout {} bytes · {stderr}", r.end, r.stdout_bytes),
                width,
                label_role(),
            ));
            let flag = if s.unusable.is_some() {
                None
            } else if !r.stable {
                Some("its output differs between runs — it cannot be a check".to_string())
            } else if !r.end.starts_with("exit ") {
                // Before "compares little": a run that crashed or timed out
                // is no check at all (review C10).
                Some(format!(
                    "it did not exit ({}) — it cannot be a check",
                    r.end
                ))
            } else if !r.probe_agrees {
                Some("the run with notes behaved differently — its map may be wrong".into())
            } else if r.noted != "complete" {
                Some(format!(
                    "no notes were recorded ({})",
                    r.reason.as_deref().unwrap_or("unreadable")
                ))
            } else if (!r.end.starts_with("exit 0") || r.stdout_bytes == 0) && r.files_left == 0 {
                // A run that leaves files has them compared too.
                Some(
                    "it compares little: only the exit status and stderr (it exited non-zero \
                     or printed nothing to stdout)"
                        .into(),
                )
            } else {
                None
            };
            if let Some(flag) = flag {
                lines.extend(wrapped(&format!("    ⚑ {flag}"), width, attention()));
            }
        }
        if let Some(reason) = s.skipped {
            lines.extend(wrapped(
                &format!(
                    "    ⚑ could not run: {} — {}",
                    reason.words(),
                    reason.what_to_do()
                ),
                width,
                attention(),
            ));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled("Where its code lives", bold())));
    if f.scenarios.iter().all(|s| s.record.is_none()) {
        lines.extend(wrapped(
            "  (not known — map the features)",
            width,
            label_role(),
        ));
    } else if f.units.is_empty() && f.outside_units == 0 && !app.features.complete {
        // Records without notes (fix check N5): not "nowhere".
        lines.extend(wrapped(
            "  (not known — the map has no usable notes for it)",
            width,
            label_role(),
        ));
    }
    for row in &f.units {
        let (glyph, uword) = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == row.unit)
            .and_then(|i| app.files.units.get(i))
            .map(files::UnitInfo::label)
            .unwrap_or(("", String::new()));
        let (result, style) = result_words(row);
        links.push((lines.len(), Selection::Unit(row.unit.clone())));
        // The feature's result right after the id: a narrow View cuts the
        // unit's own word first, never the result (review C7).
        lines.push(Line::from(clipped(
            vec![
                Span::styled(format!("  {glyph:<2} "), glyph_style(glyph)),
                Span::raw(row.unit.clone()),
                Span::styled(format!("  {result}"), style),
                Span::styled(
                    format!("  · runs {} of its {} · {uword}", row.ran, row.of),
                    label_role(),
                ),
            ],
            width,
        )));
    }
    if f.outside_units > 0 {
        lines.extend(wrapped(
            &format!(
                "  Outside every piece: {} function{} (headers, files with no exported functions)",
                f.outside_units,
                plural_s(f.outside_units)
            ),
            width,
            label_role(),
        ));
    }
    if !f.also_fails.is_empty() {
        // "not in them" is a negative claim: only from a complete map.
        lines.push(Line::from(Span::styled(
            if app.features.complete {
                "Also fails on (its functions are not in them)"
            } else {
                "Fails on"
            },
            bad(),
        )));
        for u in &f.also_fails {
            links.push((lines.len(), Selection::Unit(u.clone())));
            lines.push(Line::from(Span::raw(format!("  {u}"))));
        }
    }
    if app.features.features.len() >= 2 && app.features.complete {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("Only this feature runs", bold())));
        if f.specific.is_empty() {
            lines.extend(wrapped(
                "  everything it runs is also run by another feature",
                width,
                label_role(),
            ));
        }
        for (file, name) in &f.specific {
            links.push((lines.len(), Selection::Function(file.clone(), name.clone())));
            lines.push(Line::from(clipped(
                vec![
                    Span::raw(format!("  {}()", short_symbol(name))),
                    Span::styled(format!("  {file}"), label_role()),
                ],
                width,
            )));
        }
    }
    lines
}

/// Record the Next line among `shown` (the rows drawn from `area`'s top)
/// as clickable: a click on it is Space (§9.8) — only a line that ends in
/// " — press Space", from its `Next:` row to that end.
fn next_hits(app: &mut App, area: Rect, shown: &[Line<'static>]) {
    let text = |l: &Line<'static>| {
        l.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    };
    let end = app.space_suffix().trim_start();
    let Some(start) = shown
        .iter()
        .position(|l| l.spans.first().is_some_and(|s| s.content == "Next:"))
    else {
        return;
    };
    let Some(last) = shown[start..]
        .iter()
        .take(8)
        .position(|l| text(l).trim_end().ends_with("Space"))
        .map(|i| start + i)
        .filter(|i| {
            shown[start..=*i]
                .iter()
                .map(|l| text(l).trim_end().to_string())
                .collect::<Vec<_>>()
                .join(" ")
                .ends_with(end)
        })
    else {
        return;
    };
    for i in (start..=last).take_while(|i| *i < area.height as usize) {
        app.hits.push((
            Rect::new(area.x, area.y + i as u16, area.width, 1),
            Hit::Next,
        ));
    }
}

/// Draw `lines` (a list with links) scrolled, the link cursor shown.
fn draw_list(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    lines: Vec<Line<'static>>,
    links: Vec<(usize, Selection)>,
) {
    let height = area.height as usize;
    app.layout.total_rows = lines.len();
    app.layout.page = height;
    app.layout.pair_rows = Vec::new();
    let focused = app.focus == Focus::View;
    let link_row = if focused {
        app.link.and_then(|l| links.get(l)).map(|(row, _)| *row)
    } else {
        None
    };
    if let Some(row) = link_row.filter(|_| app.view_follow) {
        app.scroll = follow(lines.len(), height, row, app.scroll);
        // On the Speed View the focused row's full words sit under it, up
        // to the next row: shown with it, the row itself kept in view (fix
        // 17 of the newcomer walk).
        if app.selection == Selection::Speed {
            let end = links
                .iter()
                .map(|(r, _)| *r)
                .filter(|r| *r > row)
                .min()
                .unwrap_or(lines.len())
                .min(row + height);
            let last = end.saturating_sub(1);
            app.scroll = follow(lines.len(), height, last, app.scroll).min(row);
        }
    } else {
        app.scroll = app.scroll.min(lines.len().saturating_sub(1));
    }
    let shown: Vec<Line<'static>> = lines
        .into_iter()
        .enumerate()
        .skip(app.scroll)
        .take(height)
        .map(|(i, l)| {
            if Some(i) == link_row {
                l.style(selected_row())
            } else {
                l
            }
        })
        .collect();
    for (i, (row, _)) in links.iter().enumerate() {
        if *row >= app.scroll && *row < app.scroll + height {
            let y = area.y + (*row - app.scroll) as u16;
            app.hits
                .push((Rect::new(area.x, y, area.width, 1), Hit::Link(i)));
        }
    }
    app.links = links.into_iter().map(|(_, s)| s).collect();
    next_hits(app, area, &shown);
    frame.render_widget(Paragraph::new(shown), area);
}

fn is_wide(app: &App, width: u16) -> bool {
    match app.config.layout {
        LayoutMode::Split => true,
        LayoutMode::Stacked => false,
        LayoutMode::Auto => width >= SPLIT_VIEW_MIN,
    }
}

fn draw_view(frame: &mut Frame, app: &mut App, area: Rect) {
    let focused =
        app.focus == Focus::View && matches!(app.mode, Mode::Normal | Mode::Details { .. });
    // The chat's strip on this border: the title is cut before it (review
    // USE-10). The frame's two corners are not the title's.
    let room = if app.chat_on && area.width >= 20 {
        (area.width as usize).saturating_sub(20)
    } else {
        (area.width as usize).saturating_sub(2)
    };
    let title = fit::first_fitting(&view_title_forms(app), room.max(4));
    // A title cut after a word keeps the blank before the frame.
    let title = match title.strip_suffix('…') {
        Some(head) if width_of(&title) < room => format!("{head}… "),
        _ => title,
    };
    let block = pane_block(title, focused);
    let mut inner = block.inner(area);
    frame.render_widget(block, area);
    title_band(frame, area, focused);
    app.hits.push((area, Hit::Pane(Focus::View)));
    // The journey line under the title, on every screen (§9.4): where the
    // person is among the eight stages.
    if inner.height >= 3 {
        let spans = app
            .journey()
            .spans(inner.width as usize, frame.area().width);
        frame.render_widget(
            Paragraph::new(Line::from(clipped(spans, inner.width as usize))),
            Rect::new(inner.x, inner.y, inner.width, 1),
        );
        inner = Rect::new(inner.x, inner.y + 1, inner.width, inner.height - 1);
    }
    let width = inner.width as usize;
    let sel = app.selection.clone();
    // Lists: the project summary, a directory, the units group.
    let mut links = Vec::new();
    let list = match &sel {
        _ if app.in_project_view() => Some(project_pane::project_view(app, width, &mut links)),
        Selection::ProjectHome => Some(project_pane::home_view(app, width)),
        Selection::Project => Some(summary(app, width, &mut links)),
        Selection::Dir(d) => Some(dir_view(app, d, width, &mut links)),
        Selection::Units => {
            let mut lines = next_lines(app, &Selection::Units, width);
            for (u, info) in app.snapshot.units.iter().zip(&app.files.units) {
                links.push((lines.len(), Selection::Unit(u.unit.id.clone())));
                let (glyph, word) = info.label();
                lines.push(Line::from(clipped(
                    vec![
                        Span::styled(format!("{glyph:<2} "), glyph_style(glyph)),
                        Span::raw(u.unit.id.clone()),
                        Span::styled(format!("  {word}"), label_role()),
                    ],
                    width,
                )));
            }
            Some(lines)
        }
        Selection::Features => Some(features_view(app, width, &mut links)),
        Selection::Feature(id) => Some(feature_view(app, id, width, &mut links)),
        Selection::Speed => Some(speed_view(app, width, &mut links)),
        Selection::Inputs => Some(inputs_view(app, width)),
        Selection::RustProgram => Some(rust_program_view(app, width)),
        _ => None,
    };
    if let Some(lines) = list {
        draw_list(frame, app, inner, lines, links);
        return;
    }
    app.links.clear();
    // C source: a file no unit owns, a header, an internal function.
    if let Some(source) = app.source.clone() {
        let mut head: Vec<Line<'static>> = Vec::new();
        // Every row's Next line (§9.8): a header's or a file no piece owns
        // too — nothing to do here, and the tool's next step.
        if let Some(next) = app.pane_next(&sel) {
            head.extend(next_rows(app, &next, width));
        }
        if let Selection::Function(_, name) = &sel {
            if app.unit_view().is_some() {
                head.extend(wrapped(
                    &format!(
                        "{}() is internal: compared through the piece's exported functions",
                        short_symbol(name)
                    ),
                    width,
                    notice(),
                ));
            }
        }
        if let Selection::Function(file, name) = &sel {
            if let Some(line) = function_features_line(app, file, name) {
                head.extend(wrapped(&line, width, Style::default()));
            }
        }
        if let Some(note) = &source.note {
            head.extend(wrapped(note, width, notice()));
        }
        let gutter = gutter_of(&source.lines);
        let body_h = (inner.height as usize).saturating_sub(head.len());
        app.layout.total_rows = source.lines.len();
        app.layout.page = body_h;
        app.layout.pair_rows = Vec::new();
        app.scroll = app.scroll.min(source.lines.len().saturating_sub(1));
        let mut lines = head;
        for l in source.lines.iter().skip(app.scroll).take(body_h) {
            lines.push(Line::from(cell(Some(l), gutter, width, app.hscroll)));
        }
        next_hits(app, inner, &lines);
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    }
    // A unit's screen: header, pairs, checks.
    let Some(unit) = app.unit_view().cloned() else {
        frame.render_widget(
            Paragraph::new(wrapped("nothing to show", width, notice())),
            inner,
        );
        return;
    };
    if matches!(sel, Selection::Unit(_)) {
        draw_unit(frame, app, inner, &unit);
        return;
    }
    let mut head = unit_header(app, &unit, width);
    if let Selection::Function(file, name) = &sel {
        if let Some(line) = function_features_line(app, file, name) {
            head.extend(wrapped(&line, width, Style::default()));
        }
    }
    if let Selection::File(p) = &sel {
        let internal: Vec<String> = app
            .files
            .file(p)
            .map(|f| {
                f.functions
                    .iter()
                    .filter(|x| !x.in_unit)
                    .map(|x| format!("{}()", short_symbol(&x.name)))
                    .collect()
            })
            .unwrap_or_default();
        if !internal.is_empty() {
            head.extend(wrapped(
                &format!(
                    "Internal: {} (compared through the piece's exported functions)",
                    internal.join(", ")
                ),
                width,
                notice(),
            ));
        }
    }
    let checks_rows = 2u16.min(inner.height.saturating_sub(head.len() as u16 + 1));
    let head_h = (head.len() as u16).min(inner.height.saturating_sub(checks_rows + 1));
    let [head_area, pairs_area, checks_area] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(head_h),
            Constraint::Min(1),
            Constraint::Length(checks_rows),
        ])
        .areas(inner);
    next_hits(app, head_area, &head);
    frame.render_widget(Paragraph::new(head), head_area);
    let sides = Sides::of(is_wide(app, pairs_area.width));
    let (pw, ph) = (pairs_area.width as usize, pairs_area.height as usize);
    let (_, _, total) = pair_window(&app.pairs, pw, sides, 0, 0, 0);
    app.scroll = app.scroll.min(total.saturating_sub(1));
    let (visible, starts, total) = pair_window(&app.pairs, pw, sides, app.scroll, ph, app.hscroll);
    app.layout.pair_rows = starts;
    app.layout.total_rows = total;
    app.layout.page = ph;
    frame.render_widget(Paragraph::new(visible), pairs_area);
    frame.render_widget(
        Paragraph::new(checks_lines(
            app,
            checks_area.width as usize,
            checks_rows as usize,
        )),
        checks_area,
    );
}

/// A unit's View: its summary, then its code under a heading that folds it
/// — C beside Rust once the unit has Rust, else the C alone — scrolled as
/// one list; `]f` `[f` still jump between its functions.
fn draw_unit(frame: &mut Frame, app: &mut App, area: Rect, unit: &UnitView) {
    let (width, height) = (area.width as usize, area.height as usize);
    let mut lines = unit_summary(app, unit, width);
    let heading_row = lines.len();
    let open = app.code_open;
    let mut heading = Line::from(Span::styled(
        clip(
            match (open, app.focus) {
                (true, _) => "▾ C source",
                (false, Focus::View) => CODE_FOLDED_IN_VIEW,
                (false, _) => CODE_FOLDED,
            },
            width,
        ),
        Style::default(),
    ));
    // Folded, it is the View's one row to act on: Enter there opens it.
    if !open && app.focus == Focus::View {
        heading = heading.style(selected_row());
    }
    lines.push(heading);
    let lead = lines.len();
    let sides = if unit.crate_dir.is_some() {
        Sides::of(is_wide(app, area.width))
    } else {
        Sides::COnly
    };
    let code_rows = if open {
        pair_window(&app.pairs, width, sides, 0, 0, 0).2
    } else {
        0
    };
    let total = lead + code_rows;
    app.scroll = app.scroll.min(total.saturating_sub(1));
    let mut shown: Vec<Line<'static>> = lines.into_iter().skip(app.scroll).take(height).collect();
    app.layout.pair_rows = Vec::new();
    if open {
        let from = app.scroll.saturating_sub(lead);
        let room = height.saturating_sub(shown.len());
        let (visible, starts, _) = pair_window(&app.pairs, width, sides, from, room, app.hscroll);
        shown.extend(visible);
        app.layout.pair_rows = starts.into_iter().map(|r| r + lead).collect();
    }
    app.layout.total_rows = total;
    app.layout.page = height;
    if (app.scroll..app.scroll + height).contains(&heading_row) {
        let y = area.y + (heading_row - app.scroll) as u16;
        app.hits
            .push((Rect::new(area.x, y, area.width, 1), Hit::Code));
    }
    next_hits(app, area, &shown);
    frame.render_widget(Paragraph::new(shown), area);
}

// ----- the activity panel ----------------------------------------------------------

/// The activity line before the first command: how to start.
pub const READY_FIRST: &str = "Ready — ↑↓ to choose a row, Enter for what you can do";

/// The activity details before any command ran.
pub const NOTHING_RAN: &str = "Nothing has run yet. When a command runs, its output appears here.";

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// The hint line's words (docs/COCKPIT-WRAPPER-DESIGN.md §9.5): in the
/// panes, what the selected row is, in one sentence; in a menu, the
/// focused greyed item's reason. `None` elsewhere, and on the first screen
/// until the first move (its how-to stands there). The longest form of the
/// sentence that fits `width` columns.
pub fn hint_words(app: &App, width: usize) -> Option<String> {
    match &app.mode {
        Mode::Menu(m) => m.items.get(m.focus).and_then(menu_line),
        Mode::Normal if app.moved || !first_screen(app) => {
            Some(crate::explain::hint_in(app, &app.selection, width))
        }
        _ => None,
    }
}

/// A menu's highlighted item in one line (§9.8, point 4): what it does;
/// a greyed one's what it does, then why it cannot run now (fix 18 of the
/// newcomer walk: `… Not now: the chat is off …`), or `label: why` when it
/// has no line of its own.
pub fn menu_line(it: &crate::menu::Item) -> Option<String> {
    match &it.greyed {
        Some(why) if !it.about.is_empty() => {
            let about = it.about.trim_end();
            let stop = if about.ends_with(['.', '!', '?']) {
                ""
            } else {
                "."
            };
            Some(format!("{about}{stop} Not now: {why}"))
        }
        Some(why) => Some(format!("{}: {why}", it.label)),
        None => (!it.about.is_empty()).then(|| it.about.clone()),
    }
}

/// Nothing has run and the tree has the keys: the first screen's how-to
/// is true.
fn first_screen(app: &App) -> bool {
    app.run.is_none() && app.focus == Focus::Files && matches!(app.mode, Mode::Normal)
}

/// Row 1 holds the hint: nothing runs, nothing waits on the chat, no
/// `Last:` stands.
fn hint_on_row_one(app: &App) -> bool {
    !app.running && app.chat_waits_why(app.now).is_none() && app.last.is_none()
}

/// Row 1's buttons while nothing runs: Try again, Details.
fn idle_buttons(app: &App) -> Vec<(&'static str, &'static str)> {
    let in_chat = app.focus == Focus::Chat;
    let mut buttons = Vec::new();
    if app.try_again.is_some() {
        buttons.push((
            if in_chat {
                "[Try again]"
            } else {
                "[Try again t]"
            },
            "t",
        ));
    }
    if app.run.is_some() {
        buttons.push((if in_chat { "[Details]" } else { "[Details c]" }, "c"));
    }
    buttons
}

/// A menu's highlighted item's line (its greyed reason, or what it does),
/// said whole over the two status rows: the part that fits `first` columns (row 1), and the rest, when
/// there is any, for row 2. `None` without a menu on a greyed item, or
/// while a command runs (row 1 is its own then).
fn menu_reason_rows(app: &App, first: usize) -> Option<(String, Option<String>)> {
    if app.running {
        return None;
    }
    let Mode::Menu(m) = &app.mode else {
        return None;
    };
    let it = m.items.get(m.focus)?;
    let text = display::line(&menu_line(it)?);
    if width_of(&text) <= first {
        return Some((text, None));
    }
    let (one, rest) = split_row(&text, first);
    // A greyed item's what-it-does and why-not too long for the two rows:
    // its reason alone, never cut (the whole-journey check, item 13).
    let second = first;
    if let (Some(why), Some(r)) = (&it.greyed, &rest) {
        if width_of(r) > second {
            let short = display::line(&format!("{}: {why}", it.label));
            if width_of(&short) <= first {
                return Some((short, None));
            }
            let (one, rest) = split_row(&short, first);
            return Some((one, rest));
        }
    }
    Some((one, rest))
}

/// `text` split at a word into what fits `first` columns and the rest.
fn split_row(text: &str, first: usize) -> (String, Option<String>) {
    let mut one = String::new();
    let mut words = text.split(' ').peekable();
    while let Some(w) = words.peek() {
        let next = if one.is_empty() {
            w.to_string()
        } else {
            format!("{one} {w}")
        };
        if width_of(&next) > first && !one.is_empty() {
            break;
        }
        one = next;
        words.next();
    }
    let rest = words.collect::<Vec<&str>>().join(" ");
    (one, (!rest.is_empty()).then_some(rest))
}

/// Row 1: the running command in words, or "Ready. Last: …", or the hint
/// line; its buttons on the right.
fn activity_row(app: &mut App, area: Rect) -> Line<'static> {
    let width = area.width as usize;
    let mut buttons: Vec<(&'static str, &'static str)> = Vec::new();
    let in_chat = app.focus == Focus::Chat;
    let mut said_why = false;
    let (lead, lead_style) = match (&app.run, app.running) {
        (Some(run), true) => {
            let elapsed = run.started.elapsed();
            let frame = SPINNER
                [(elapsed.as_millis() / crate::frames::SPINNER_STEP_MS) as usize % SPINNER.len()];
            // In the chat letters are text: the keys that work there.
            buttons.push((
                if in_chat {
                    "[Cancel Ctrl-X]"
                } else {
                    "[Cancel x]"
                },
                "x",
            ));
            buttons.push((if in_chat { "[Details]" } else { "[Details c]" }, "c"));
            (
                format!(
                    "{frame} {}: {} · {}",
                    run.narrator.label,
                    run.narrator.step(),
                    elapsed_words(elapsed)
                ),
                status(),
            )
        }
        _ => {
            buttons = idle_buttons(app);
            let mut style = status();
            let taken: usize = buttons.iter().map(|(b, _)| width_of(b) + 1).sum();
            let reason = menu_reason_rows(app, width.saturating_sub(taken + 1));
            said_why = reason.is_some();
            let heartbeat = chat_heartbeat(app);
            let text = match (app.chat_waits_why(app.now), app.last_shown()) {
                // A focused greyed item's reason is never cut: it takes
                // this row while the menu is open and goes on in the notice
                // row (the whole-journey check, item 13).
                _ if reason.is_some() => reason.map(|(first, _)| first).unwrap_or_default(),
                // A command paused for the chat: the chat's clocks, first
                // (docs/RUN-LOG-DESIGN.md §4).
                // A person's command that ended while the pause stayed
                // open: its `Last:` is read first, then the wait comes back.
                (_, Some(last)) if heartbeat.is_some() && last_fresh(app) => {
                    style = last_style(app);
                    format!("Ready. Last: {last}")
                }
                _ if heartbeat.is_some() => {
                    style = notice();
                    heartbeat.unwrap_or_default()
                }
                (Some(why), _) => {
                    style = notice();
                    why.to_string()
                }
                // A hand-off's pause is a state that wants the person. A
                // write's or a build's words go on over row 2 when they do
                // not fit (a refusal's way out is at its end).
                (None, Some(last)) => {
                    style = last_style(app);
                    match last_rows(app, width) {
                        Some((first, _)) => first,
                        None => format!("Ready. Last: {last}"),
                    }
                }
                // The how-to only where it is true (the tree has the keys:
                // not a dialog, a menu or the chat), until the first move.
                (None, None) if first_screen(app) && !app.moved => READY_FIRST.to_string(),
                // Then what the selected row is (§9.5).
                (None, None) => hint_words(app, width.saturating_sub(taken + 1))
                    .unwrap_or_else(|| "Ready.".to_string()),
            };
            (text, style)
        }
    };
    let right: String = buttons.iter().map(|(b, _)| format!(" {b}")).collect();
    let right_w = width_of(&right);
    let lead = fit_status(&format!(" {lead}"), width.saturating_sub(right_w));
    let pad = width.saturating_sub(width_of(&lead) + right_w);
    let mut x = area.x + (width_of(&lead) + pad) as u16;
    for (b, key) in &buttons {
        x += 1;
        let w = width_of(b) as u16;
        // Only a button drawn whole is clickable (review ENG-B-5).
        if x + w <= area.x + area.width {
            app.hits
                .push((Rect::new(x, area.y, w, 1), Hit::Activity(key)));
        }
        x += w;
    }
    let mut spans = if said_why {
        not_now(&lead, lead_style, false)
    } else {
        vec![Span::styled(lead, lead_style)]
    };
    spans.push(Span::raw(" ".repeat(pad)));
    spans.push(Span::styled(right, bold()));
    Line::from(spans)
}

/// A menu's line under it in `style`, from its `Not now: …` on in the
/// attention colour (as built (e) of §9.8): why a greyed item cannot run
/// now is a state. `after`: the row goes on from one that already said
/// `Not now:`, so all of it is.
fn not_now(text: &str, style: Style, after: bool) -> Vec<Span<'static>> {
    if after {
        return vec![Span::styled(text.to_string(), attention())];
    }
    match text.find("Not now:") {
        Some(at) => vec![
            Span::styled(text[..at].to_string(), style),
            Span::styled(text[at..].to_string(), attention()),
        ],
        None => vec![Span::styled(text.to_string(), style)],
    }
}

/// A command ended after the pause for the chat began, within
/// [`crate::app::LAST_SHOWN_FOR`] of the screen's clock: the status row
/// shows its `Last:` before the chat's heartbeat comes back.
fn last_fresh(app: &App) -> bool {
    let (Some(ended), Some(p)) = (app.last_ended, app.chat_pause.as_ref()) else {
        return false;
    };
    ended > p.since
        && app.screen_now().saturating_duration_since(ended) < crate::app::LAST_SHOWN_FOR
}

/// The status row while the last command paused for the chat's answer
/// (docs/RUN-LOG-DESIGN.md §4): the chat's clocks first — how long the
/// reply has been thinking and when Claude Code was last heard from; a
/// reply that ended without the command being asked again; a chat that
/// ended, with the way out.
pub(crate) fn chat_heartbeat(app: &App) -> Option<String> {
    let w = chat_wait(app)?;
    let turn = &w.turn;
    let piece = w
        .piece
        .as_deref()
        .map(|u| format!(" for {u}"))
        .unwrap_or_default();
    Some(match w.state {
        WaitState::Ended => format!("Chat ended — {turn} waits; Ctrl-N for a new chat"),
        WaitState::Thinking { for_, heard } => format!(
            "Chat thinking {} · heard {} ago — answering {turn}{piece}",
            elapsed_words(for_),
            elapsed_words(heard)
        ),
        WaitState::Stopping => format!("Chat is stopping — {turn}{piece} stays open"),
        WaitState::Yours => "The chat waits for you: it asks for something".into(),
        WaitState::Continues(why) => why.into(),
        WaitState::Told => format!("Chat is told the outcome, then answers {turn}{piece}"),
        // No reply runs, or the person stopped the run it waits with: the
        // run's line.
        WaitState::Run => app
            .plan_run_line()
            .or_else(|| app.recheck_run_line_fit(200))?,
        WaitState::Held => {
            format!("The chat waits until the project can be read — then {turn}{piece} goes on")
        }
        WaitState::Quiet { heard } => format!(
            "Chat quiet {} — its reply ended; the command has not been asked again",
            elapsed_words(heard)
        ),
    })
}

/// The Log view's live row while a run the person stopped waits for the read
/// on its way ([`App::run_stops`]).
const STOPS_ROW: &str = "stopping: a read of the project has to end first";

/// The Log view's live row while a run stands still for the project.
fn run_waits_row(app: &App) -> String {
    if app.run_stops() {
        STOPS_ROW.into()
    } else if app.plan_run_paused_now() {
        "waiting for Claude Code's usage limit to reset, and until the project can be read".into()
    } else {
        "waiting until the project can be read".into()
    }
}

/// Where the chat stands while a command waits on its answer: the facts
/// both the status row ([`chat_heartbeat`]) and the Log view's live row
/// ([`log_now_row`]) say, read once so the two never disagree.
struct ChatWait {
    /// "turn 1" ("its turn" when the stream named none).
    turn: String,
    /// The paused piece.
    piece: Option<String>,
    /// What the chat is doing.
    state: WaitState,
}

/// The chat's state during a pause for its answer (docs/RUN-LOG-DESIGN.md §4).
enum WaitState {
    /// The chat ended with the turn open.
    Ended,
    /// A reply runs: for how long, and when Claude Code was last heard.
    Thinking {
        /// Since the reply began.
        for_: std::time::Duration,
        /// Since Claude Code last printed anything.
        heard: std::time::Duration,
    },
    /// The person stopped it, and its reply has not ended yet.
    Stopping,
    /// It asks for something that is the person's to answer.
    Yours,
    /// Its answer is here and goes on in a moment, or once what holds it is
    /// over ([`App::chat_waits_why`]).
    Continues(&'static str),
    /// The cockpit holds a request of the chat's: it is told the outcome.
    Told,
    /// Likewise, and it is told nothing until the project can be read
    /// ([`App::chat_held`]).
    Held,
    /// The run it is part of waits for the project, and the chat owes nothing
    /// (its reply ended, or it did itself), or the person stopped the run.
    Run,
    /// No reply runs and the command was not asked again.
    Quiet {
        /// Since Claude Code last printed anything.
        heard: std::time::Duration,
    },
}

/// The pause for the chat, read at the screen's clock; `None` when no
/// command waits on the chat.
fn chat_wait(app: &App) -> Option<ChatWait> {
    let p = app.chat_pause.as_ref()?;
    let now = app.screen_now();
    let turn = p
        .turn
        .map_or_else(|| "its turn".to_string(), |t| format!("turn {t}"));
    let state = if app.run_stands() && (!app.chat.turn || !app.chat.alive()) {
        WaitState::Run
    } else if !app.chat.alive() {
        WaitState::Ended
    } else if app.chat.turn && app.chat.stopping() {
        WaitState::Stopping
    } else if app.asks.shown().is_some() {
        WaitState::Yours
    } else if let Some(d) = app.chat.thinking_for(now) {
        WaitState::Thinking {
            for_: d,
            heard: app.chat.heard_ago(now),
        }
    } else if app.run_stops() {
        WaitState::Run
    } else if app.chat_held() {
        WaitState::Held
    } else if app.asks.waiting.is_some() {
        // Nothing holds it: it goes on at the next pass.
        let why = app.chat_waits_why(now);
        WaitState::Continues(why.unwrap_or("the chat's migration continues in a moment"))
    } else if app.chat.turn {
        WaitState::Told
    } else {
        WaitState::Quiet {
            heard: app.chat.heard_ago(now),
        }
    };
    Some(ChatWait {
        turn,
        piece: p.piece.clone(),
        state,
    })
}

/// The Log view's live row (docs/RUN-LOG-DESIGN.md §B, 2026-11-27): what
/// the cockpit waits for right now — a command running, the chat's answer,
/// the person — from the facts the status row says; drawn, never logged.
/// `None` when nothing is in progress.
pub(crate) fn log_now_row(app: &App) -> Option<(Option<String>, String)> {
    if let (Some(run), true) = (&app.run, app.running) {
        return Some((
            run.pending.unit.clone(),
            format!(
                "running — {} · {}",
                run.narrator.label,
                elapsed_words(run.started.elapsed())
            ),
        ));
    }
    // A request of the chat's read behind the overlay is the person's.
    if app.asks.shown().is_some() {
        return Some((None, "waiting for you — Esc to see".to_string()));
    }
    if let Some(w) = chat_wait(app) {
        let turn = &w.turn;
        return Some((
            w.piece.clone(),
            match w.state {
                WaitState::Thinking { for_, heard } => format!(
                    "waiting for the chat to answer {turn} — thinking {} · heard {} ago",
                    elapsed_words(for_),
                    elapsed_words(heard)
                ),
                WaitState::Run => run_waits_row(app),
                WaitState::Held => {
                    format!("waiting until the project can be read — then {turn} goes on")
                }
                WaitState::Stopping => {
                    format!("waiting for the chat to stop — {turn} stays open")
                }
                WaitState::Yours => "waiting for you — Esc to see".into(),
                WaitState::Continues(why) => why.into(),
                WaitState::Told => {
                    format!(
                        "waiting for the chat to answer {turn} — it is told how the command ended"
                    )
                }
                WaitState::Quiet { heard } => format!(
                "waiting — the chat's reply ended and the command has not been asked again ({})",
                elapsed_words(heard)
            ),
                WaitState::Ended => {
                    format!("waiting — the chat ended and {turn} is still open; Ctrl-N starts a new chat")
                }
            },
        ));
    }
    // A run that waits for the project.
    if app.run_stands() {
        let piece = (app.plan_run.as_ref().and_then(|r| r.piece()))
            .or(app.recheck_run.as_ref().and_then(|r| r.piece()))
            .map(str::to_string);
        return Some((piece, run_waits_row(app)));
    }
    // The person's own hand-off: theirs to answer.
    if app.last_waiting {
        let piece = app.run.as_ref().and_then(|r| r.pending.unit.clone());
        return Some((piece, "waiting for you — Esc to see".to_string()));
    }
    None
}

/// The live row drawn: the time now in the time column, the piece, the
/// words in the notice tone, cut to one row (it stays pinned at the
/// bottom of the Log view).
fn log_now_line(app: &mut App, width: usize) -> Option<Line<'static>> {
    let (piece, words) = log_now_row(app)?;
    let pw = log_piece_width(app);
    let time = crate::runlog::hms(app.runlog.wall_now(), app.runlog.offset());
    let piece = display::line(piece.as_deref().unwrap_or(""));
    let lead = if pw > 0 {
        format!("{time}  {piece:<pw$}  ")
    } else {
        format!("{time}  ")
    };
    Some(Line::from(Span::styled(
        safe(&format!("{lead}{words}"), width),
        notice(),
    )))
}

/// The Log view's piece column: as wide as the plan's longest unit id.
fn log_piece_width(app: &App) -> usize {
    app.snapshot
        .units
        .iter()
        .map(|u| width_of(&u.unit.id))
        .max()
        .unwrap_or(0)
}

/// A log row's style (the screen's tones; docs/RUN-LOG-DESIGN.md §3).
fn log_style(t: crate::runlog::Tone) -> Style {
    use crate::runlog::Tone as L;
    match t {
        L::Plain => Style::default(),
        L::Dim => muted(),
        L::Label => label_role(),
        L::Good => good(),
        L::Bad => bad(),
        L::Warn => attention(),
        L::Notice | L::Cockpit => notice(),
        L::You => bold(),
    }
}

/// The Log view's title: this session, raw on, what memory dropped, the
/// clock's zone when it is not the local one.
fn log_title(app: &App, raw: bool, utc: bool) -> String {
    let mut title = " Log — this session".to_string();
    if raw {
        title.push_str(" · raw");
    }
    if app.runlog.dropped > 0 {
        title.push_str(&format!(
            " (the first {} are in the file)",
            app.runlog.dropped
        ));
    }
    if utc {
        title.push_str(" · times in UTC");
    }
    title.push(' ');
    title
}

/// The Log view's rows (docs/RUN-LOG-DESIGN.md §3): one event per row —
/// the time, the piece in a column as wide as the plan's longest unit id,
/// the words wrapped under their own column — and, with `raw` on, the raw
/// line under every row that has one, in the dim tone.
fn log_rows(app: &mut App, width: usize, raw: bool) -> Vec<Line<'static>> {
    let offset = app.runlog.offset();
    let pw = log_piece_width(app);
    let lead_w = 8 + 2 + if pw > 0 { pw + 2 } else { 0 };
    let body_w = width.saturating_sub(lead_w).max(8);
    let blank = " ".repeat(lead_w);
    let mut lines = Vec::new();
    // The plain view leaves out what only the raw says (the harness's own
    // lines of a pause the plain view says in one row), each check said
    // twice, and a measurement's timed runs one by one (fix 23 of the
    // newcomer walk).
    let events: Vec<&crate::runlog::Event> = if raw {
        app.runlog.events.iter().collect()
    } else {
        plain_log(app.runlog.events.iter())
    };
    for e in events {
        let time = crate::runlog::hms(e.t, offset);
        let piece = display::line(e.piece.as_deref().unwrap_or(""));
        let lead = if pw > 0 {
            format!("{time}  {piece:<pw$}  ")
        } else {
            format!("{time}  ")
        };
        let style = log_style(e.tone);
        // A row in the notice or label role is one run (the theme's rule:
        // those colours start their line); the rest keep a muted lead.
        let lead_style = match e.tone {
            crate::runlog::Tone::Notice
            | crate::runlog::Tone::Cockpit
            | crate::runlog::Tone::Label => style,
            _ => muted(),
        };
        for (i, row) in word_wrap(&e.words, body_w).into_iter().enumerate() {
            let head = if i == 0 { lead.clone() } else { blank.clone() };
            lines.push(Line::from(vec![
                Span::styled(head, lead_style),
                Span::styled(row, style),
            ]));
        }
        if raw {
            if let Some(r) = &e.raw {
                for row in hard_wrap(&display::line(r), body_w.saturating_sub(2)) {
                    lines.push(Line::from(Span::styled(format!("{blank}  {row}"), muted())));
                }
            }
        }
    }
    if lines.is_empty() {
        lines.extend(wrapped(
            "Nothing yet: the log fills as commands run and the chat talks.",
            width,
            notice(),
        ));
    }
    lines
}

/// The Log's plain view (fix 23 of the newcomer walk): every event but the
/// raw-only ones; a command's own `verify: [PASS] symbol-set` line left out
/// when the cockpit's `[check] symbol-set ✓` says the same check; and a
/// measurement's `… — timed run N of M…` lines folded into one, the last
/// count kept. The raw view and the log file keep every line.
pub fn plain_log<'e>(
    events: impl IntoIterator<Item = &'e crate::runlog::Event> + Clone,
) -> Vec<&'e crate::runlog::Event> {
    let checked = |name: &str| {
        events
            .clone()
            .into_iter()
            .any(|e| e.words.starts_with(&format!("[check] {name} ")))
    };
    fn timed(words: &str) -> Option<&str> {
        words.find(" — timed run ").map(|i| &words[..i])
    }
    let mut out: Vec<&crate::runlog::Event> = Vec::new();
    for e in events.clone().into_iter().filter(|e| !e.raw_only) {
        if let Some(rest) = e.words.strip_prefix("verify: [") {
            let name = rest
                .split_once("] ")
                .map(|(_, n)| n.split_whitespace().next().unwrap_or_default());
            if name.is_some_and(|n| !n.is_empty() && checked(n)) {
                continue;
            }
        }
        if let Some(key) = timed(&e.words) {
            if let Some(last) = out.last_mut() {
                if timed(&last.words) == Some(key) {
                    *last = e;
                    continue;
                }
            }
        }
        out.push(e);
    }
    out
}

/// A path shortened to its last three parts: `…/a/b/c`; anything shorter
/// as it is. Punctuation after it (`:`, `;`, `,`, `.`, `)`) stays.
fn short_path(word: &str) -> String {
    let body = word.trim_end_matches([':', ';', ',', '.', ')']);
    let tail = &word[body.len()..];
    let parts: Vec<&str> = body.split('/').filter(|p| !p.is_empty()).collect();
    if !body.contains('/') || parts.len() <= 3 {
        return word.to_string();
    }
    format!("…/{}{tail}", parts[parts.len() - 3..].join("/"))
}

/// The status line's text in `width` columns: whole when it fits; else its
/// long paths shortened to their last three parts; else its head cut with
/// `…` — never the sentence's end after its last `; ` ("c for details"
/// stays in sight).
fn fit_status(text: &str, width: usize) -> String {
    let text = display::line(text);
    if width_of(&text) <= width {
        return text;
    }
    let shorter = text
        .split(' ')
        .map(short_path)
        .collect::<Vec<_>>()
        .join(" ");
    if width_of(&shorter) <= width {
        return shorter;
    }
    match shorter.rsplit_once("; ") {
        Some((head, end)) if width_of(end) + 3 < width => {
            let room = width - width_of(end) - 2;
            format!("{}; {end}", ellipsis(head, room))
        }
        _ => ellipsis(&shorter, width),
    }
}

/// The `Last:` words of a write of the Rust program or a build of both
/// programs, over the two status rows when they do not fit row 1 and row 2
/// has nothing of its own to say: row 1's part, and row 2's (with its
/// leading space; `None` when the shorter words fit row 1). A refusal's
/// way out is at its end, so the sentence must read whole (the status line
/// cut it at 80 columns before): when the words do not fit the two rows,
/// `Ready.` and the time go, then the longest path is cut in the middle,
/// as the dialogs cut a folder.
fn last_rows(app: &App, width: usize) -> Option<(String, Option<String>)> {
    if !app.last_wraps || app.running || matches!(app.mode, Mode::Menu(_)) {
        return None;
    }
    let last = app.last_shown()?;
    if app.chat_waits_why(app.now).is_some() || chat_heartbeat(app).is_some() {
        return None;
    }
    let taken: usize = idle_buttons(app).iter().map(|(b, _)| width_of(b) + 1).sum();
    // Row 1 starts with a space, row 2 too.
    let first = width.saturating_sub(taken + 1);
    let second = width.saturating_sub(1);
    let full = display::line(&format!("Ready. Last: {last}"));
    if width_of(&full) <= first || row_two_own(app, width).is_some() {
        return None;
    }
    let fits = |t: &str| {
        split_row(t, first)
            .1
            .is_none_or(|rest| width_of(&rest) <= second)
    };
    let untimed = match last.rsplit_once(" (") {
        Some((head, time)) if time.ends_with(')') => head,
        _ => &*last,
    };
    let short = display::line(&format!("Last: {untimed}"));
    let cut = || {
        let path = short
            .split(' ')
            .filter(|w| w.contains('/'))
            .max_by_key(|w| width_of(w))?;
        (12..path.chars().count())
            .rev()
            .map(|w| short.replacen(path, &crate::rust_program::cut_middle(path, w), 1))
            .find(|t| fits(t))
    };
    let text = [full.clone(), short.clone()]
        .into_iter()
        .find(|t| fits(t))
        .or_else(cut)
        .unwrap_or_else(|| short.clone());
    let (mut one, mut rest) = split_row(&text, first);
    // The time, "(12 s)", stays in one piece on row 2.
    if let (Some((head, open)), Some(r)) = (one.rsplit_once(' '), &rest) {
        if open.starts_with('(') && !open.contains(')') {
            rest = Some(format!("{open} {r}"));
            one = head.to_string();
        }
    }
    Some((one, rest.map(|r| fit_status(&format!(" {r}"), width))))
}

/// Row 2: the notice, else the plan summary, else the hand-offs' state.
fn notice_row(app: &App, width: usize) -> Line<'static> {
    // The rest of a greyed item's reason, before anything else (item 13).
    let taken: usize = idle_buttons(app).iter().map(|(b, _)| width_of(b) + 1).sum();
    let reason = menu_reason_rows(app, width.saturating_sub(taken + 1));
    if let Some((first, Some(rest))) = &reason {
        return Line::from(not_now(
            &fit_status(&format!(" {rest}"), width),
            status(),
            first.contains("Not now:"),
        ));
    }
    if let Some(line) = row_two_own(app, width) {
        return line;
    }
    // The rest of a write's or a build's `Last:` words (row 1 holds their
    // start).
    if let Some((_, Some(rest))) = last_rows(app, width) {
        return Line::from(Span::styled(rest, last_style(app)));
    }
    // Last: the hint line, when row 1 holds a run or its `Last:` (§9.5) —
    // never a greyed item's reason row 1 holds whole already.
    if !hint_on_row_one(app) && reason.is_none() {
        if let Some(h) = hint_words(app, width.saturating_sub(1)) {
            return Line::from(Span::styled(fit_status(&format!(" {h}"), width), status()));
        }
    }
    Line::from("")
}

/// Row 2's own words, when it has some: the notice, the chat's request, that
/// the project cannot be read (until it can), the plan run's or the
/// re-check's line, the plan's notice, the hand-offs' state, a mapped tool's
/// "project changed".
fn row_two_own(app: &App, width: usize) -> Option<Line<'static>> {
    if let Some(n) = &app.notice {
        return Some(Line::from(Span::styled(
            ellipsis(&format!(" {}", n.text), width),
            notice(),
        )));
    }
    // Under the log the chat's request is behind the overlay: Esc sees it
    // (docs/RUN-LOG-DESIGN.md §3).
    if matches!(app.mode, Mode::Log { .. }) {
        if let Some(r) = app.asks.shown() {
            return Some(Line::from(Span::styled(
                ellipsis(&format!(" The chat asks: {} — Esc to see", r.words), width),
                bold(),
            )));
        }
    }
    // A request of the chat's stays announced outside the chat until it is
    // answered, naming the key back from the focused pane (§3.2).
    if app.focus != Focus::Chat {
        if let Some(r) = app.asks.shown() {
            let key = if app.focus == Focus::Files {
                "Shift-Tab"
            } else {
                "Tab"
            };
            return Some(Line::from(Span::styled(
                ellipsis(
                    &format!(" The chat asks: {} — {key} to the chat", r.words),
                    width,
                ),
                bold(),
            )));
        }
    }
    // The project cannot be read: said until it can be, before every line
    // but those that wait for the person's answer. The others come back
    // with the read.
    if let Some(line) = app.unread_standing(width.saturating_sub(1)) {
        return Some(Line::from(Span::styled(
            ellipsis(&format!(" {line}"), width),
            attention(),
        )));
    }
    // The plan run's status line (docs/RUN-THE-PLAN-DESIGN.md).
    if let Some(line) = app.plan_run_line_fit(width.saturating_sub(1)) {
        return Some(Line::from(Span::styled(
            ellipsis(&format!(" {line}"), width),
            bold(),
        )));
    }
    // The re-check of the pieces made elsewhere: which piece, how far.
    if let Some(line) = app.recheck_run_line_fit(width.saturating_sub(1)) {
        return Some(Line::from(Span::styled(
            ellipsis(&format!(" {line}"), width),
            bold(),
        )));
    }
    if let Some(p) = &app.plan_notice {
        return Some(Line::from(Span::styled(
            ellipsis(&format!(" {p}"), width),
            notice(),
        )));
    }
    if let Some(aw) = app.awaiting.iter().find(|aw| aw.response_present) {
        let who = aw.attempt.as_deref().map(short_id).unwrap_or_default();
        return Some(Line::from(Span::styled(
            ellipsis(
                &format!(" The answer for {who} is present — select it and choose Resume (R)"),
                width,
            ),
            bold(),
        )));
    }
    if let Some(aw) = app.awaiting.last() {
        let who = aw.attempt.as_deref().map(short_id).unwrap_or_default();
        return Some(Line::from(Span::styled(
            ellipsis(
                &format!(" {who} is waiting for your answer at {}", aw.path.display()),
                width,
            ),
            notice(),
        )));
    }
    // A mapped tool's "project changed" notice stays in sight.
    if let Some(n) = app
        .snapshot
        .project_notice
        .as_ref()
        .filter(|_| !app.in_project_view())
    {
        return Some(Line::from(Span::styled(
            ellipsis(&format!(" {n}"), width),
            notice(),
        )));
    }
    None
}

/// The keys that work in the open overlay, when one is open (review USE-3);
/// `None` in the panes.
fn overlay_hints(app: &App) -> Option<Vec<(&'static str, &'static str)>> {
    Some(match &app.mode {
        Mode::Normal => return None,
        Mode::Menu(_) => vec![("↑↓", "move"), ("Enter", "choose"), ("Esc", "close")],
        // Esc never moves when arming adds entries after it (review
        // N-C1-2) — and never sits under the panes' first entry, `x cancel`
        // while a command runs, which opens this very kind of dialog (N2-6).
        Mode::Dialog(c) => {
            let mut h = vec![("↑↓", "scroll"), ("Esc", "cancel"), ("i", "what it does")];
            if app.dialog_command(c).is_some() {
                h.push(("c", crate::dialog::command_hint(c.dialog.show_command)));
            }
            if c.dialog.armed {
                h.push(("←→", "button"));
                h.push(("Enter", "press"));
            }
            h
        }
        Mode::Note { .. } | Mode::EditNote { .. } | Mode::RunName { .. } => {
            vec![("Enter", "continue"), ("Esc", "cancel")]
        }
        Mode::ProgramField { .. } => vec![("Enter", "keep"), ("Esc", "cancel the edit")],
        Mode::Typed(_) => vec![("Enter", "run"), ("Esc", "not now")],
        Mode::Log { raw, .. } => {
            let mut h = vec![
                ("↑↓", "scroll"),
                ("r", if *raw { "raw off" } else { "raw" }),
                ("Esc", "close"),
            ];
            if app.running {
                h.push((
                    if app.focus == Focus::Chat {
                        "Ctrl-X"
                    } else {
                        "x"
                    },
                    "cancel",
                ));
            }
            h
        }
        // Opened from the chat, the details keep the chat's keys: no
        // letters (review USE-1; fix check N2).
        Mode::Details { .. } if app.focus == Focus::Chat => {
            let mut h = vec![("↑↓", "scroll"), ("Esc", "close")];
            if app.running {
                h.push(("Ctrl-X", "cancel"));
            }
            h
        }
        Mode::Details { .. } => {
            let mut h = vec![("↑↓", "scroll"), ("c/Esc", "close")];
            if app.running {
                h.push(("x", "cancel"));
            }
            h
        }
        Mode::Help { .. } => vec![
            ("↑↓", "scroll"),
            (
                "m",
                if app.mouse {
                    "turn mouse off"
                } else {
                    "turn mouse on"
                },
            ),
            ("any other key", "close"),
        ],
        Mode::Verdict { .. } => vec![("↑↓", "check"), ("PgDn", "detail"), ("Esc", "close")],
        Mode::Diff { .. } => vec![("↑↓", "scroll"), ("Esc", "close")],
        Mode::Explain { back, .. } => {
            let mut h = vec![
                ("↑↓", "scroll"),
                (
                    "i/Esc",
                    if back.is_some() {
                        "back to the dialog"
                    } else {
                        "close"
                    },
                ),
            ];
            if app.unread().is_some() {
                h.push(("g", "read again"));
            }
            h
        }
    })
}

/// The focused pane's keys, in priority order.
fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    let mut h: Vec<(&'static str, &'static str)> = Vec::new();
    match app.focus {
        Focus::Chat => return chat_pane::chat_hints(app),
        // The Project view's rows do not fold.
        Focus::Files if app.in_project_view() => {
            h.push(("↑↓", "move"));
            h.push(("Enter", "actions"));
        }
        Focus::Files => {
            h.push(("↑↓", "move"));
            h.push(("←→", "fold/open"));
            h.push(("Enter", "actions"));
        }
        Focus::View => {
            // Enter goes to a link only once one is chosen (review NEW-6).
            let chosen = app.link.and_then(|l| app.links.get(l)).is_some();
            if app.code_folded() {
                h.push(("↑↓", "scroll"));
                h.push(("Enter", "open the code"));
            } else if app.links.is_empty() {
                h.push(("↑↓", "scroll"));
                h.push(("←→", "side/back"));
                h.push(("Enter", "actions"));
            } else if chosen {
                h.push(("↑↓", "choose"));
                h.push(("Enter", "go there"));
            } else {
                h.push(("↑↓", "choose"));
                h.push(("Enter", "actions"));
            }
        }
    }
    // The guided path first (§9.8): the step of the Next line, from here —
    // after `x cancel` while a command runs (Space then only says so).
    h.insert(0, ("Space", "next step"));
    if app.running {
        h.insert(0, ("x", "cancel"));
    }
    h.push(("Tab", "pane"));
    // While a run is on Esc is its key and nobody else's.
    if let Some(stop) = app.run_esc_hint() {
        h.insert(usize::from(app.running), ("Esc", stop));
    } else if !app.run_on() {
        h.push(("Esc", "back"));
    }
    if app.focus == Focus::View && !app.pairs.is_empty() && !app.code_folded() {
        h.push(("]f", "next pair"));
    }
    h.push(("c", "details"));
    h.push(("L", "log"));
    h.push(("i", "what is this?"));
    h.push(("g", "re-read"));
    h
}

fn draw_hints(frame: &mut Frame, app: &mut App, area: Rect) {
    let width = area.width as usize;
    // In an overlay, only its keys; in the panes, the focused pane's, with
    // `? help` and `q quit` always last.
    type Keys = Vec<(&'static str, &'static str)>;
    let panes = overlay_hints(app).is_none() && app.focus != Focus::Chat;
    let (list, tail): (Keys, Keys) = match overlay_hints(app) {
        Some(keys) => (keys, Vec::new()),
        // In the chat `?` and `q` are text: its own hints end in F1 and
        // Ctrl-C (docs/CHAT-PANE-DESIGN.md §5.4).
        None if app.focus == Focus::Chat => (hints(app), chat_pane::chat_hint_tail(app)),
        None => (hints(app), vec![("?", "help"), ("q", "quit")]),
    };
    let entry = |(k, v): &(&str, &str)| format!(" {k} {v} ");
    let tail_w: usize = tail.iter().map(|e| width_of(&entry(e)) + 1).sum();
    // Too wide: the less useful keys go first, in this order, so `i what
    // is this?` stays at 100 columns (the whole-journey check, item 17);
    // then whole entries from the end, never one cut.
    let mut list = list;
    let total = |l: &Keys| tail_w + l.iter().map(|e| width_of(&entry(e)) + 1).sum::<usize>();
    for least in ["L", "g", "c", "Esc", "Tab", "]f", "←→"] {
        if !panes || total(&list) <= width {
            break;
        }
        // A run's own key stays.
        list.retain(|(k, v)| *k != least || Some(*v) == app.run_esc_hint());
    }
    let mut chosen = Vec::new();
    let mut used = tail_w;
    for e in list {
        let w = width_of(&entry(&e)) + 1;
        if used + w > width {
            continue; // drop whole entries, never cut one
        }
        used += w;
        chosen.push(e);
    }
    chosen.extend(tail);
    let mut spans = Vec::new();
    let mut x = area.x;
    for (k, v) in &chosen {
        let text = entry(&(k, v));
        let w = width_of(&text) as u16;
        if x + w > area.x + area.width {
            break;
        }
        app.hits.push((Rect::new(x, area.y, w, 1), Hit::Hint(k)));
        spans.push(Span::styled(format!(" {k}"), bold()));
        spans.push(Span::styled(format!(" {v} "), label_role()));
        spans.push(Span::raw(" "));
        x += w + 1;
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

// ----- overlays ------------------------------------------------------------------------

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

fn pct(n: u16, p: u16) -> u16 {
    u16::try_from(u32::from(n) * u32::from(p) / 100).unwrap_or(n)
}

/// An overlay of pre-wrapped rows, scrolled by ROWS: `scroll` is clamped and
/// returned; `prompt` sits on the bottom border.
/// The backdrop (§9.4): while a dialog, a menu or the help is open, every
/// cell behind it in one grey — no bold, no state colours, no reverse — so
/// the page keeps its shape and the box holds every bright thing.
fn backdrop(frame: &mut Frame, area: Rect) {
    let style = theme::style(Role::Backdrop);
    let buf = frame.buffer_mut();
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            cell.fg = style.fg.unwrap_or(ratatui::style::Color::Reset);
            cell.bg = ratatui::style::Color::Reset;
            cell.modifier = style.add_modifier;
        }
    }
}

/// The panel (§9.4): a box's cells on the panel's background, one shade
/// off the page (none in the terminal and mono themes: the backdrop alone
/// sets the box apart there).
fn panel(frame: &mut Frame, rect: Rect) {
    let Some(bg) = theme::style(Role::Panel).bg else {
        return;
    };
    let buf = frame.buffer_mut();
    let rect = rect.intersection(buf.area);
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            buf[(x, y)].bg = bg;
        }
    }
}

fn overlay(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    rows: &[Line<'static>],
    scroll: usize,
    prompt: Option<&str>,
    more_key: Option<&str>,
) -> usize {
    // Its frame and title in the section role, bold (§9.4).
    let title = Line::from(Span::styled(
        safe(title, area.width.saturating_sub(4) as usize),
        section_role(),
    ));
    overlay_titled(frame, area, title, rows, scroll, prompt, more_key)
}

/// [`overlay`] with a title of its own styles (the checks' day in the label
/// role), already filtered; cut to the frame.
fn overlay_titled(
    frame: &mut Frame,
    area: Rect,
    title: Line<'static>,
    rows: &[Line<'static>],
    scroll: usize,
    prompt: Option<&str>,
    more_key: Option<&str>,
) -> usize {
    frame.render_widget(Clear, area);
    let page = area.height.saturating_sub(2) as usize;
    let scroll = scroll.min(rows.len().saturating_sub(page));
    let more = rows.len() > scroll + page;
    let title = Line::from(clipped(title.spans, area.width.saturating_sub(4) as usize));
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_style(section_role())
        .title(title);
    let hint = more_key.map(|k| format!(" — {k}")).unwrap_or_default();
    let bottom = match (prompt, more) {
        (Some(p), true) => Some(format!(" ↓ more below{hint} · {p} ")),
        (Some(p), false) => Some(format!(" {p} ")),
        (None, true) => Some(format!(" ↓ more below{hint} ")),
        (None, false) => None,
    };
    if let Some(b) = bottom {
        block = block.title_bottom(Line::from(Span::styled(
            clip(&b, area.width.saturating_sub(4) as usize),
            bold(),
        )));
    }
    let visible: Vec<Line<'static>> = rows.iter().skip(scroll).take(page).cloned().collect();
    frame.render_widget(Paragraph::new(visible).block(block), area);
    panel(frame, area);
    scroll
}

/// The scroll of a text-input overlay whose first `input_rows` rows are the
/// input (the cursor on the last).
fn follow_cursor(input_rows: usize, total_rows: usize, rect: Rect) -> usize {
    let page = rect.height.saturating_sub(2) as usize;
    let trailing = total_rows.saturating_sub(input_rows);
    input_rows.saturating_sub(page.saturating_sub(trailing).max(1))
}

const HELP_INTRO: &[&str] = &[
    "Move with the arrow keys, or click.",
    "Enter (or a double click) shows what you can do with the selection.",
    "? shows this screen.",
];

const HELP_MOUSE: &[&str] = &[
    "Click: select a row and its pane; a click on ▸ or ▾ opens or folds it. Double click: what \
     you can do (as Enter). The wheel scrolls the open menu or dialog, else the pane under the \
     pointer. A click on a key in the bottom bar presses it. A dialog's buttons answer a click \
     a second after it opened — Run and the others that act only once it is ready.",
    "To select text, hold Shift (most terminals) or Option (iTerm2); in Terminal, ⌘R turns \
     its mouse reporting off and on — or turn the mouse off here. In tmux, `set -g mouse on`. \
     If clicks print odd characters, start with --no-mouse.",
];

const HELP_KEYS: &[(&str, &str)] = &[
    ("↑ ↓", "move in the focused pane (tree: a row; View and details: scroll)"),
    ("← →", "tree: fold / open, or to the parent / into the View (a piece's code opens on the way); View: open a piece's folded code, scroll sideways, ← at the edge back to Files"),
    ("Enter", "tree: the action menu · View: open a piece's folded code, else the menu · menu: choose · dialog: the focused button"),
    ("Esc", "close a menu, dialog or overlay; with none open, View: back to Files; Files: back along your jumps; but while a run of the plan is on, or the re-check of all pieces checked elsewhere, stop that (pressed again, it changes nothing until that has stopped)"),
    ("Backspace", "back along your jumps"),
    ("Tab", "the other pane (below 80 columns: Files ⇄ View)"),
    ("PgUp PgDn Home End", "page, or go to the ends"),
    ("i", "what the selected row is, on a card (in a dialog: what the act does); also What is this? in every menu"),
    ("c", "the activity details: the command, every event, its exit"),
    ("L", "the log of this session, and its file (r: the raw lines)"),
    ("s", "the start screen: the whole journey on one screen (d there comes back here)"),
    ("g", "re-read the project"),
    ("t", "try again, after a refusal"),
    ("q", "quit (a dialog while a command runs)"),
    ("m (in Help)", "the mouse on or off"),
    ("a m e E r R x d v", "shortcuts for the selection's menu items (Accept, Modify, Hand edit, kept hand edit, Retry, Resume, Cancel, Compare, Show the checks)"),
    ("j k  ]f [f  J K", "also: move, next/previous pair, next/previous piece"),
];

/// The cockpit's two words, said once (the whole-journey check, item 14):
/// every screen says piece and try; the commands and files keep their own.
pub const HELP_WORDS: &str =
    "Words: a piece is a unit in the commands and files; a try is an attempt.";

const HELP_LEGEND: &[(&str, &str)] = &[
    ("✗", "failing: the judge's last check failed"),
    (
        "⚠",
        "needs attention: a cause you can fix, named in the View",
    ),
    (
        "✓",
        "done: its Rust is accepted and checked (edited by hand when you edited it; the View \
         says which try made it)",
    ),
    (
        "✓",
        "done · re-check due — in Rust and accepted; a piece it is checked with has changed \
         since its last check. Re-check brings it up to date; a plan run does it by itself at \
         its end.",
    ),
    (
        "✓?",
        "Rust green — accept it: a try passed every check and waits for you",
    ),
    ("◐", "Rust tried: tries exist, none green"),
    (
        "⚑",
        "waiting for your answer: a try stopped at a question for a model (the chat is \
         answering: the chat answers it now, nothing to do; waits for the project: its question \
         goes on once the project can be read; the run is stopping: it waits while the plan \
         run is stopping)",
    ),
    (
        "…",
        "being accepted (or being re-checked, being judged, or busy): a harness command is \
         writing its records right now — nothing is wrong, it takes a few seconds",
    ),
    ("◈", "test program ready: its Rust is next"),
    (
        "◈",
        "ready — the last piece: it holds the program's start and every other piece is in \
         Rust; its Rust is next, checked as the whole program (it has no test program)",
    ),
    (
        "◇",
        "no test program (or out of date): make its test program first",
    ),
    (
        "·",
        "moves last (the program's start): it holds the program's start, which moves when \
         every other piece is in Rust; on a file, a header",
    ),
    (
        "·",
        "stays C (no test found): asked for its test program, the model answered that none can \
         check it; nothing else is affected",
    ),
    (
        "⊘",
        "set aside: the plan no longer makes it a piece (its card says why)",
    ),
    ("!", "changed since the scan"),
    ("+", "not scanned yet"),
    (
        "?",
        "missing: the scan recorded it, the tree no longer has it",
    ),
    ("–", "nothing to move (no functions of its own)"),
    ("○", "not in the plan"),
    (
        files::NOT_IN_TOOL,
        "not part of this tool: a project file the open tool does not list",
    ),
    (
        "✓0/13",
        "on a folder: 0 of its 13 C files are in Rust (⚠1: one needs attention); the View says it in words",
    ),
];

const HELP_FEATURES: &[&str] = &[
    "A feature is something a person does with the program and sees the result of — \
     \"compress a file to zlib\", \"show the help\". Each is one or more scenarios: one run of \
     the whole program with fixed arguments and, at most, one of three samples as its input \
     (about 30 000 bytes of English text, 16 KiB of pseudo-random bytes, or an empty file). An \
     argument is a flag or a word — never a path: the program runs in an empty folder of its \
     own. Programs that fork are checked only up to the fork.",
    "Every Re-check (and every judged turn of a migration) runs each scenario on the C program \
     and on the program with that piece's Rust swapped in, and compares the exit status, stdout \
     and stderr. Each piece is checked with only its own Rust swapped in. A scenario the C \
     cannot run the same way twice is skipped and named — it never blocks a Re-check, and \
     neither does a features file with an error.",
    "Map the features runs each scenario on a scratch copy of the C in which every function \
     notes that it ran: the map says which pieces each feature runs (\"runs\"), from the \
     functions it could put a note in (\"watches\"). Changing a scenario makes checks made \
     before say \"not checked since you changed them\" until re-checked; renaming a feature does \
     not.",
    "The file, features/features.toml in the project's records (the `migration` folder, or a \
     mapped tool's migration/tools/<id>/): schema_version = 1, then a [[feature]] table \
     per feature (id = \"zlib\", name = \"Compress to zlib\") and a [[scenario]] table per \
     run (feature = \"zlib\", id = \"text\", args = [\"--zlib\", \"-c\", \"{input}\"], \
     input = \"sample:text\"). Ids are lowercase letters, digits and dashes; \"{input}\" \
     stands for the input's file name. An input may also be a small file of the project \
     (input = \"tests/small.lzg\": a real file, at most 8 MiB, not under migration/) — commit \
     it, so a fresh clone can run the scenario. files = [\"tests/small.dict\"] puts more such \
     files beside the input, at most 8, in the folder the program runs in.",
    "Enter on Features: Write / Edit the features file (in your editor — the cockpit says how \
     to save and leave: in nano, Ctrl-O then Enter saves and Ctrl-X leaves; in vi, press i to \
     type, then Esc and :wq and Enter to save and leave), Map the features. Edited it outside \
     the cockpit? Press g. Commit the records' features/ folder with your work.",
];

const HELP_FEATURE_LEGEND: &[(&str, &str)] = &[
    ("✗", "failing: a piece's check of it failed"),
    (
        "⚑",
        "a scenario cannot run as written — change or remove it",
    ),
    (
        "↻",
        "needs a re-check: a piece with Rust was not checked on it",
    ),
    ("⋯", "not mapped yet"),
    ("≃", "the map is out of date"),
    ("◔", "the map is incomplete for it"),
    ("∅", "reaches no piece"),
    ("✓", "all its pieces migrated, each checked alone"),
    (
        "◉",
        "holds so far: it runs Rust now, and its migrated pieces pass",
    ),
    ("◌", "still all C: none of its pieces is in Rust yet"),
    ("·", "see its pieces: they differ"),
];

const HELP_SPEED: &[&str] = &[
    "Speed compares the C against the Rust in use. A workload is one run of the whole program \
     with arguments you choose and, at most, one input file of yours (inside the project). \
     Speed runs it as the C alone, then each checked piece's Rust swapped in alone, then the \
     program as it stands (every checked piece together), the C and the Rust taking turns, many \
     times each, and says which is faster and by how much — or that it cannot tell. It never \
     changes a check's result.",
    "Speed compares what the program prints and how it ends: when the Rust prints or ends \
     differently on a workload, that row says \"behaves differently\" and keeps both outputs; \
     Compare the outputs shows them around their first difference. The judge's check does not \
     run your workloads, so only Speed finds this. Speed stops even a fork; the judge's check \
     allows a fork but not starting another program.",
    "The file, perf/workloads.toml in the records (migration/, or a mapped tool's \
     migration/tools/<id>/): schema_version = 1, then a [[workload]] table per \
     run (id = \"big-text\", args = [\"-c\", \"{input}\"], input = \"bench/big.txt\", \
     runs = 15). Enter on Speed: Write / Edit the workloads file, Measure speed; on a checked \
     piece, Measure this piece's speed. Keep the computer quiet while it measures. Commit \
     the records' perf/ folder to keep a history: measuring again replaces a row.",
    "When a piece's Rust is slower and speed matters, change the Rust the way it was made: \
     made by a model — Make it faster — ask in chat, on the piece's menu: the harness writes \
     the note from the measured numbers, a model changes the Rust and the judge checks it \
     behaves the same; then accept the faster try, re-check the pieces that call it and \
     measure again (an earlier Rust's try offers Go back if it is not faster); a hand \
     edit — Hand edit its Rust, Accept the new try in place of the Rust in use, measure \
     again, and Go back if it is not faster (a hand edit alone is recorded, never \
     accepted: Speed would time the same Rust); written outside the cockpit — commit its Rust \
     first (git), edit it in your editor, run harness verify <piece> in a terminal (with \
     --tool <id> on a mapped tool), then measure again.",
];

const HELP_SPEED_WORDS: &[(&str, &str)] = &[
    ("about as fast", "within 2 % of the C, either way"),
    (
        "slower 6.2 % (4.1–8.3 %)",
        "the best guess, and the range it lies in (the harness is at least 95 % sure of it)",
    ),
    (
        "probably slower",
        "slower, but not clearly past the 2 % line",
    ),
    ("close call", "too close to the 2 % line to call"),
    (
        "can't tell: ±3.4 %",
        "the runs varied too much — measure again with 31 runs, on a quiet computer",
    ),
    (
        "can't tell: slow cores",
        "many runs ran mostly on the slower cores — the computer may have been busy (close \
         other work and measure again), or the program runs there by design",
    ),
    (
        "can't tell: too few",
        "too few runs gave a value — measure again",
    ),
    (
        "short run: can't tell",
        "the run is too short to tell a difference this small — use a bigger input; more runs \
         will not settle it",
    ),
    (
        "no clear diff ±1.2 %",
        "31 runs found no difference bigger than that",
    ),
    (
        "too short to time",
        "the run is too quick to time — use a bigger input",
    ),
    (
        "behaves differently",
        "the Rust prints or ends differently from the C on this workload",
    ),
    (
        "out of date",
        "the C, the Rust or the workload changed since — measure again",
    ),
    (
        "parallel",
        "it uses several cores: the words compare total CPU work",
    ),
    (
        "earlier",
        "while a measurement runs: a row from before that it will measure again",
    ),
    (
        "was slower 63 %",
        "a row just measured again, and what it said before — same workload, C and computer, \
         so the difference is the Rust's",
    ),
];

/// The rows after Speed, said once: the whole program on real files, and
/// the finished program written to a folder.
const HELP_END: &[&str] = &[
    "Inputs: the whole program, as C and with your Rust pieces in it, run on many real files \
     and compared; its row says all agree, agree (some runs could not be compared), one way (every run agreed, but the program ran one \
     way only), differ or run again.",
    "Program: once every piece and the program's start are in Rust, Write the Rust program to \
     a folder (on its menu, or Space) builds it, compares it with the C program on three \
     samples and writes it to a folder of its own, outside the project, that builds with cargo \
     alone. Its row says not yet, to write, written, or changed (a piece's Rust changed since \
     it was written: write it again).",
];

const HELP_CHAT: &[&str] = &[
    "The chat (Tab, or click Chat): ask for model work in plain words — \"migrate this\". It \
     reads the project and ASKS: a request waits on a line above the input, still for a \
     second; Enter (on an empty input) reviews it in the same armed dialog as every act, Esc \
     declines it. Scan, the plan, Re-check and Accept stay yours: the chat says which to use.",
    "Letters in the chat are text. Enter sends; Ctrl-J, \\ then Enter, or Alt-Enter is a new \
     line. Esc: decline a request, hold a waiting Continue, or stop the reply. While a run of \
     the plan is on, or the re-check of all pieces checked elsewhere, Esc stops that instead. \
     Ctrl-C: stop, clear the draft, or quit (asked). Ctrl-X: cancel the running command. \
     Ctrl-N: a new chat (asked). Ctrl-L: the log. ↑↓ PgUp PgDn scroll; Home/End on an empty \
     input: the top / the newest line. F1: this screen.",
    "When you run a migration the chat asked for, it answers the model's turns here and each \
     answer continues the run without asking again — until you hold one, decline or cancel \
     one, stop the chat, or start a new one. Nothing is accepted without you.",
    "After you leave the chat with a draft, letters in the panes are dropped until you press \
     an arrow, Tab or Esc, or click — they would be commands there.",
];

const HELP_ROUTES: &[&str] = &[
    "Other routes for model work:",
    "  harness migrate <piece>: a fresh translation (a question the harness poses for a model \
     to answer, or a live provider); \
     each command takes --tool <id> on a mapped tool",
    "  harness-mcp in a separate Claude Code session: change tries with a note (README)",
    "  harness override <piece> <folder>: record an outside edit as a hand edit",
    "Every act shows its exact command and waits until it is ready: keys typed or pasted ahead never answer it, and a held Enter never runs anything.",
];

/// The Project view's states and what mapping does: its part of the long
/// page (the map is its first page, §9.8).
fn help_project_states(width: usize) -> Vec<Line<'static>> {
    let mut rows = vec![Line::from(Span::styled(
        "What the states mean",
        section_role(),
    ))];
    for (state, gloss) in project_pane::STATE_GLOSSES {
        // The mark as the list draws it, the words plain.
        let mark = state.split(' ').next().unwrap_or_default();
        rows.extend(popup::led(
            &format!("{state}: {gloss}"),
            mark,
            glyph_style(mark),
            Style::default(),
            width,
            2,
        ));
    }
    rows.extend(wrapped(project_pane::GROUPS_WORDS, width, Style::default()));
    rows.extend(wrapped(
        project_pane::MAPPING_WORDS,
        width,
        Style::default(),
    ));
    rows.push(Line::from(""));
    rows
}

/// Every mark a tool's tree draws, a word or two each (fix 21 of the
/// newcomer walk: the map listed four while the screen showed more): its
/// pieces', then its features', then its files'. Two lines on a 160-column
/// screen (the map widens to [`MAP_WIDE`] for them).
pub const TOOL_MARKS: &[&str] = &[
    "✓ done",
    "✓? accept it",
    "◐ tried",
    "◈ test ready",
    "◇ no test",
    "⚠ attention",
    "✗ failing",
    "⚑ waiting",
    "… busy",
    "· stays C",
    "⊘ set aside",
    "↻ re-check",
    "⋯ not mapped",
    "≃ map old",
    "◔ map partial",
    "∅ no piece",
    "◉ holds so far",
    "◌ all C",
    "? missing",
    "! changed",
    "+ new",
    "– no exports",
    "○ not planned",
    "⊖ not in tool",
];

/// How many of [`TOOL_MARKS`] are a piece's (the first ones).
pub const PIECE_MARKS: usize = 11;

/// "The judge", said once where a newcomer meets it (fix 22 of the
/// newcomer walk).
pub const MAP_JUDGE: &str = "The judge: the harness's own checks that the Rust behaves like the C.";

/// The widest the map grows on a tool's screen, so its marks fit two
/// lines.
pub const MAP_WIDE: u16 = 150;

/// The checks' box (`v`) at its widest: every check's sentence on one row
/// beside the longest name, and no wider on a wide screen.
const CHECKS_COLUMNS: u16 = 140;

/// The keys that matter, beside Space and Enter, in the map's Keys group
/// (§9.8, point 2): each `key  meaning`, in aligned columns.
pub const MAP_KEYS: &[(&str, &str)] = &[
    ("↑↓", "move"),
    ("Tab", "other pane"),
    ("i", "what is this row"),
    ("L", "what happened"),
    ("Esc", "back"),
    ("?", "this map"),
    ("q", "quit"),
];

/// The map's two keys first in its Keys group.
pub const MAP_SPACE_ENTER: &[(&str, &str)] = &[
    (
        "Space",
        "does the next step (a menu when the step is a choice)",
    ),
    (
        "Enter",
        "shows everything you can do with the row you are on",
    ),
];

/// The Project view's marks, as its list draws them.
pub const PROJECT_MARKS: &[&str] = &[
    "✓ links",
    "⚠ needs a decision",
    "✗ did not compile",
    "· not a tool",
];

/// The map's frame: the Help, and its name (a row of its own before as
/// built (e) of §9.8; the frame holds it so the map keeps one screen at
/// 80×24 with its three groups).
pub const MAP_TITLE: &str = " Help · Where things are ";

/// Beside the Marks heading when only the pieces' marks fit.
pub const MAP_MORE_MARKS: &str = "↓ more: all marks";

/// The map behind `?` (§9.8, point 2; as built (e)), one screen: where
/// things are, then three groups under bold headings — Keys, the rows in
/// the left pane with the project's own names, and the marks the tree
/// uses. `↓` opens the long page. `room`: the rows it may take (blank rows
/// between the groups when they fit).
pub fn help_map_page(app: &App, width: usize, room: usize) -> Vec<Line<'static>> {
    popup::map_page(app, width, room)
}

/// The tool screen's kinds of row, with its own names where it has them.
fn tool_map_rows(app: &App) -> Vec<(String, &'static str)> {
    let piece = app
        .snapshot
        .units
        .first()
        .map_or_else(|| "u-…".to_string(), |u| u.unit.id.clone());
    let attempt = app
        .snapshot
        .units
        .iter()
        .find_map(|u| u.attempts.first())
        .map_or_else(|| "a-…".to_string(), |a| short_id(&a.record.id));
    vec![
        (
            display::line(&node_name(app, &Selection::Project)),
            "the program you move to Rust: scan, plan, re-check",
        ),
        (
            "Pieces".into(),
            "the parts of its C; each moves to Rust by itself",
        ),
        (
            format!("  {}", display::line(&piece)),
            "a piece: its test program, its Rust, its speed",
        ),
        (
            "    Rust".into(),
            "the Rust it uses now, beside the C it replaces",
        ),
        (
            format!("    {attempt}"),
            "one try at its Rust: accept, compare or go back to it",
        ),
        (
            "Features".into(),
            "what your program does, checked on the real program",
        ),
        (
            "Speed".into(),
            "the C against the Rust on your workloads; your budget",
        ),
        (
            "folders and files".into(),
            "the C source; a function beside its Rust",
        ),
    ]
}

/// The Project view's kinds of row, with the map's own names where it has
/// them.
fn project_map_rows(app: &App) -> Vec<(String, &'static str)> {
    let tools: Vec<String> = app
        .project
        .as_ref()
        .map(|p| p.tools.to_vec())
        .unwrap_or_default();
    let program = app
        .project_map()
        .and_then(|m| {
            m.offered
                .iter()
                .find(|o| o.kind != "library" && !tools.contains(&o.id))
                .map(|o| display::line(&o.id))
        })
        .unwrap_or_else(|| "a program".to_string());
    let tool = tools
        .first()
        .map_or_else(|| "a tool".to_string(), |t| display::line(t));
    vec![
        (
            "Map the project".into(),
            "finds the programs your project builds",
        ),
        (
            "Programs".into(),
            "each program the map found; accept one to start",
        ),
        (
            format!("  {program}"),
            "a program not accepted yet; whether it links",
        ),
        (
            format!("  {tool}"),
            "an accepted tool: open it to move it to Rust",
        ),
        (
            "Libraries".into(),
            "code the programs share; accepted like a program",
        ),
        (
            "⚠ needs a decision".into(),
            "two files define the same functions; Accept picks",
        ),
    ]
}

/// The left pane's width, fixed in the settings file (fix pass, item 8).
pub const HELP_FILES_WIDTH: &str =
    "Left pane too narrow or too wide? files_width = 40 at the top of cockpit.toml fixes it.";

/// Help's rows, and which of them are the mouse on/off line (a click there
/// is `m`).
/// `chat`: the chat pane exists — `Some(why)` when it cannot be used.
/// `theme`: the theme line (which theme, and why); `project`: the Project
/// view's long page, with its states.
fn help_rows(
    width: usize,
    mouse: bool,
    chat: Option<Option<&str>>,
    theme: &str,
    project: bool,
) -> (Vec<Line<'static>>, std::ops::Range<usize>) {
    let mut rows = Vec::new();
    // The two settings lines the first page held before the map (§9.8).
    rows.extend(wrapped(HELP_FILES_WIDTH, width, label_role()));
    rows.extend(wrapped(theme, width, label_role()));
    rows.push(Line::from(""));
    if project {
        rows.extend(help_project_states(width));
    }
    for l in HELP_INTRO {
        rows.extend(wrapped(l, width, bold()));
    }
    if chat.is_some() {
        rows.extend(wrapped(
            "Tab moves Files → View → Chat; in the chat, ask for model work in plain words.",
            width,
            bold(),
        ));
    }
    rows.push(Line::from(""));
    let start = rows.len();
    let toggle = if mouse {
        "Mouse: on — click here, or press m, to turn it off"
    } else {
        "Mouse: off — press m to turn it on"
    };
    rows.extend(wrapped(toggle, width, bold()));
    let toggle = start..rows.len();
    for l in HELP_MOUSE {
        rows.extend(wrapped(l, width, Style::default()));
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled("Keys", section_role())));
    // Each key in the accent, its meaning plain and wrapped under itself
    // (as built (e) of §9.8).
    let hang = if width >= 60 { 19 } else { 2 };
    for (k, v) in HELP_KEYS {
        rows.extend(popup::led(
            &format!("{k:<18} {v}"),
            k,
            accent(),
            Style::default(),
            width,
            hang,
        ));
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled("States", section_role())));
    rows.extend(wrapped(HELP_WORDS, width, Style::default()));
    // Each mark exactly as the tree draws it, its words plain.
    for (g, v) in HELP_LEGEND {
        rows.extend(popup::led(
            &format!("{g:<3} {v}"),
            g,
            glyph_style(g),
            Style::default(),
            width,
            4,
        ));
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled("Features", section_role())));
    for l in HELP_FEATURES {
        rows.extend(wrapped(l, width, Style::default()));
    }
    for (g, v) in HELP_FEATURE_LEGEND {
        rows.extend(popup::led(
            &format!("{g:<3} {v}"),
            g,
            glyph_style(g),
            Style::default(),
            width,
            4,
        ));
    }
    // Why a scenario cannot run, and what to do (§6.1's table).
    rows.extend(wrapped(
        "When a scenario cannot run, its line says why:",
        width,
        Style::default(),
    ));
    for reason in harness_core::features::SkipReason::ALL {
        // The term in the label role, what to do plain.
        rows.extend(popup::led(
            &format!("  {} — {}", reason.words(), reason.what_to_do()),
            &format!("  {}", reason.words()),
            label_role(),
            Style::default(),
            width,
            4,
        ));
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled("Speed", section_role())));
    for l in HELP_SPEED {
        rows.extend(wrapped(l, width, Style::default()));
    }
    for (w, v) in HELP_SPEED_WORDS {
        rows.extend(popup::led(
            &format!("  {w} — {v}"),
            &format!("  {w}"),
            label_role(),
            Style::default(),
            width,
            4,
        ));
    }
    rows.push(Line::from(""));
    rows.push(Line::from(Span::styled(
        "Inputs and Program",
        section_role(),
    )));
    for l in HELP_END {
        rows.extend(wrapped(l, width, Style::default()));
    }
    rows.push(Line::from(""));
    if let Some(why) = chat {
        rows.push(Line::from(Span::styled("Chat", section_role())));
        // Unavailable: why, in words (§1.1).
        if let Some(why) = why {
            rows.extend(wrapped(
                &format!("The chat is unavailable here: {why}."),
                width,
                attention(),
            ));
        }
        for l in HELP_CHAT {
            rows.extend(wrapped(l, width, Style::default()));
        }
        rows.push(Line::from(""));
    }
    // Its first line heads the group; each route's command in the label
    // role, what it does plain.
    for (i, l) in HELP_ROUTES.iter().enumerate() {
        if i == 0 {
            rows.push(popup::group(l));
            continue;
        }
        match l
            .trim_start()
            .starts_with("harness")
            .then(|| l.split_once(": "))
        {
            Some(Some((term, _))) => rows.extend(popup::led(
                l,
                term,
                label_role(),
                Style::default(),
                width,
                4,
            )),
            _ => rows.extend(wrapped(l, width, Style::default())),
        }
    }
    (rows, toggle)
}

/// The run panel's lines (the activity details): the argv, every event
/// line, then its exit.
/// One command's words in the details: its command line, its lines (its
/// own records last) and how it ended.
fn run_rows(run: &crate::app::RunPanel, width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    // A run that paused on a hand-off says so first, in plain words
    // (docs/RUN-LOG-DESIGN.md §5): the harness's own "error:
    // awaiting" and "result: exit 1" lines below are true, and this
    // row says what they mean.
    if run
        .exit
        .as_deref()
        .is_some_and(|e| e.starts_with("paused: "))
    {
        let words = if run.pending.chat.is_some() {
            "This pause is normal: the harness wrote its question to a file and waits \
             for the chat's answer."
                .to_string()
        } else {
            format!(
                "This pause is normal: the harness wrote its question to a file and \
                 waits for your answer — {}",
                run.narrator.awaited_path().unwrap_or("see below")
            )
        };
        lines.extend(wrapped(&words, width, notice()));
    }
    lines.extend(wrapped(
        &format!("$ {}", shell_line(&run.argv)),
        width,
        label_role(),
    ));
    // A command's own records (`[scenario] {"k":…}`) come after the
    // plain lines that say the same in words (the whole-journey
    // check, item 15): kept for whoever reads them, never first.
    let raw = |l: &&crate::app::RunLine| {
        l.tone == Tone::Dim && l.text.starts_with('[') && l.text.contains("] {")
    };
    let records: Vec<&crate::app::RunLine> = run.lines.iter().filter(raw).collect();
    for l in run.lines.iter().filter(|l| !raw(l)) {
        // A line's indent is kept (a command's own screen nests its
        // lines), each wrapped row under it.
        let body = l.text.trim_start_matches(' ');
        let indent = (l.text.len() - body.len()).min(width / 2);
        let pad = " ".repeat(indent);
        for row in word_wrap(body, width.saturating_sub(indent)) {
            lines.push(Line::from(Span::styled(
                format!("{pad}{row}"),
                tone(l.tone),
            )));
        }
    }
    if let Some(exit) = &run.exit {
        // A pause is a state, said in the notice colour (§9.5,
        // step 8): never a failure.
        let style = if exit.starts_with("paused: ") {
            notice()
        } else if exit == "exit 0" {
            tone(Tone::Good)
        } else {
            tone(Tone::Warn)
        };
        lines.extend(wrapped(exit, width, style));
    }
    if !records.is_empty() {
        lines.push(Line::from(""));
        lines.extend(wrapped(
            "The command's own records, as it wrote them:",
            width,
            label_role(),
        ));
        for l in records {
            for row in hard_wrap(&display::line(&l.text), width) {
                lines.push(Line::from(Span::styled(row, tone(l.tone))));
            }
        }
    }
    lines
}

/// The details' title: the last command's label, after the set-up chain
/// every step's, in order.
fn details_title(app: &App) -> String {
    let Some(run) = &app.run else {
        return " Details ".into();
    };
    let labels: Vec<&str> = app
        .chain_runs
        .iter()
        .chain(std::iter::once(run))
        .map(|r| r.narrator.label.as_str())
        .collect();
    format!(" Details: {} ", labels.join(" · "))
}

fn details_rows(app: &App, width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    match &app.run {
        None => lines.extend(wrapped(NOTHING_RAN, width, notice())),
        // After the set-up chain, each step's words under its own heading,
        // in order: the Accept's (what its trial found), the scan's, the
        // plan's.
        Some(run) if !app.chain_runs.is_empty() => {
            for (i, r) in app
                .chain_runs
                .iter()
                .chain(std::iter::once(run))
                .enumerate()
            {
                if i > 0 {
                    lines.push(Line::from(""));
                }
                lines.extend(wrapped(&r.narrator.label, width, bold()));
                lines.extend(run_rows(r, width));
            }
        }
        Some(run) => lines.extend(run_rows(run, width)),
    }
    for aw in &app.awaiting {
        let who = aw.attempt.as_deref().map(short_id).unwrap_or_default();
        let text = if aw.response_present {
            format!("response present for {who} — Resume asks first")
        } else {
            format!("{who} awaits a response at {}", aw.path.display())
        };
        lines.extend(wrapped(&text, width, bold()));
    }
    lines
}

fn draw_menu(frame: &mut Frame, app: &mut App, area: Rect, m: &Menu) {
    // Wider (up to 96) when the recommended item's reason needs it, so it
    // stays one whole line where the screen allows.
    let reason_w = m
        .reason
        .as_ref()
        .map_or(0, |r| width_of(&display::line(r)) as u16 + 36);
    // As wide as its longest label (§9.5: a greyed item's reason is on the
    // hint line while it is focused, not in the menu), up to the screen
    // less 4.
    let longest = m
        .items
        .iter()
        .map(|it| width_of(&display::line(&it.label)) + it.accel.map_or(0, |a| a.len() + 1) + 4)
        .max()
        .unwrap_or(0);
    let longest = u16::try_from(longest).unwrap_or(u16::MAX);
    let width = 64u16
        .max(reason_w.min(96))
        .max(longest)
        .min(area.width.saturating_sub(4))
        .max(20);
    let inner_w = width.saturating_sub(2) as usize;
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut item_rows = Vec::new();
    let mut separated = false;
    // Accept's picker: its question and the model's advice above the
    // items.
    for n in &m.note {
        // A choice Space opened says so as the menu's heading (as built
        // (e) of §9.8).
        if n == crate::app::SPACE_CHOICE || n == crate::app::SPACE_CHOICES {
            rows.push(popup::group(&clip(n, inner_w)));
        } else {
            rows.extend(wrapped(n, inner_w, Style::default()));
        }
    }
    if !m.note.is_empty() {
        rows.push(Line::from(""));
    }
    for (i, it) in m.items.iter().enumerate() {
        // The recommended item stays first even when it uses a model: its
        // reason says so.
        let recommended = i == 0 && m.reason.is_some();
        if it.model && !separated && !recommended {
            separated = true;
            rows.push(Line::from(Span::styled(
                clip(&format!("── {MODEL_SEPARATOR} ──"), inner_w),
                section_role(),
            )));
        }
        let accel = it.accel.map(|a| format!(" {a}")).unwrap_or_default();
        let aw = width_of(&accel);
        let label = ellipsis(&display::line(&it.label), inner_w.saturating_sub(aw + 2));
        let pad = inner_w.saturating_sub(2 + width_of(&label) + aw);
        let mut style = if it.greyed.is_some() {
            disabled()
        } else if recommended {
            accent()
        } else {
            Style::default()
        };
        if i == m.focus {
            style = style.patch(selected_row());
        }
        item_rows.push((i, rows.len()));
        rows.push(Line::from(vec![
            Span::styled(format!("  {label}"), style),
            Span::styled(format!("{}{accel}", " ".repeat(pad)), style),
        ]));
        if let (true, Some(reason)) = (recommended, &m.reason) {
            let mut why = format!("recommended: {}", display::line(reason));
            if it.model {
                why.push_str(" · uses a model");
            }
            // `↳ recommended:` in the accent with its item, the reason in
            // the label role.
            let line = ellipsis(&format!("    ↳ {why}"), inner_w);
            let lead = "    ↳ recommended:";
            rows.push(Line::from(match line.strip_prefix(lead) {
                Some(rest) => vec![
                    Span::styled(lead, accent()),
                    Span::styled(rest.to_string(), label_role()),
                ],
                None => vec![Span::styled(line, label_role())],
            }));
        }
    }
    let items_h = (rows.len() as u16 + 2).min(area.height);
    if let Some(why) = &m.footer {
        rows.push(Line::from(""));
        rows.extend(wrapped(
            &format!("Why not: {why}"),
            inner_w,
            Style::default(),
        ));
    }
    // The items stay where they were when a footer appears — it grows the
    // menu downward — so the next click lands on the item it aimed at
    // (review USE-B-7).
    // Never moves them: a footer with no room below is cut (review N-C2-5).
    let base = centered(area, width, items_h);
    let bottom = area.y + area.height;
    let rect = Rect {
        height: (rows.len() as u16 + 2).min(bottom.saturating_sub(base.y)),
        ..base
    };
    let title = format!(
        " {} ",
        m.title
            .clone()
            .unwrap_or_else(|| node_name(app, &app.selection))
    );
    overlay(
        frame,
        rect,
        &title,
        &rows,
        0,
        Some("Enter choose · Esc close"),
        None,
    );
    app.hits.push((rect, Hit::Dialog));
    for (i, row) in item_rows {
        if (row as u16) < rect.height.saturating_sub(2) {
            app.hits.push((
                Rect::new(
                    rect.x + 1,
                    rect.y + 1 + row as u16,
                    rect.width.saturating_sub(2),
                    1,
                ),
                Hit::MenuItem(i),
            ));
        }
    }
}

fn draw_dialog(frame: &mut Frame, app: &mut App, area: Rect) {
    let mouse = app.mouse;
    // The command it runs, shown under its words only on its key.
    let command = match &app.mode {
        Mode::Dialog(c) => app.dialog_command(c),
        _ => None,
    };
    let Mode::Dialog(c) = &mut app.mode else {
        return;
    };
    let c: &mut Confirm = c;
    let width = DIALOG_COLUMNS.min(area.width.saturating_sub(2));
    let inner_w = width.saturating_sub(2) as usize;
    let mut rows: Vec<Line<'static>> = Vec::new();
    // A title too long for the border is repeated whole, first (review NEW-9).
    let title_w = width_of(&display::line(&c.title));
    if title_w + 2 > inner_w {
        rows.extend(wrapped(&c.title, inner_w, bold()));
    }
    // A labelled line's label in the label role (`Writes:`), the rest
    // plain (as built (e) of §9.8).
    for b in &c.body {
        rows.extend(popup::labelled(b, inner_w));
    }
    if let crate::app::Purpose::Act(p) = &c.purpose {
        if let Some(text) = p.chat.as_ref().and_then(|t| t.answer.as_deref()) {
            rows.extend(wrapped(
                &format!(
                    "The chat's answer ({} bytes), as the harness will file it — its lines \
                     numbered; a row without a number goes on with the line above:",
                    text.len()
                ),
                inner_w,
                Style::default(),
            ));
            rows.extend(answer_rows(text, inner_w).into_iter().map(Line::from));
            rows.push(Line::from("(end of the answer)"));
        }
    }
    // The command, behind its key (the owner's rule, 2026-12-15: the words
    // say what happens; the command is for whoever reads commands). Shown,
    // it is filtered but NEVER cut (it scrolls), in the label role.
    if let Some(command) = command.filter(|_| c.dialog.show_command) {
        rows.push(Line::from(""));
        let line = Sanitizer::default().push(&format!("Command: {command}"));
        for row in hard_wrap(&line, inner_w) {
            rows.push(Line::from(Span::styled(row, label_role())));
        }
    }
    // Two rows pinned at the bottom: the dialog's state, its buttons.
    let height = dialog_height(rows.len(), area.height);
    let rect = centered(area, width, height);
    let page = rect.height.saturating_sub(4) as usize;
    let total = rows.len();
    c.dialog.scroll = c.dialog.scroll.min(total.saturating_sub(page));
    let scroll = c.dialog.scroll;
    // Its words must be seen to their end before the dialog can arm — and only
    // on a terminal large enough to show it (review SAFE-5).
    let usable = inner_w >= 20 && page >= 2;
    c.dialog.usable = usable;
    // The user sees "ready" from this frame on: a click may answer it
    // (review SAFE-B-7).
    c.dialog.shown_armed = c.dialog.shown_armed || (usable && c.dialog.armed);
    c.dialog.seen = c.dialog.seen || (usable && scroll + page >= total);
    // Too small: this frame shows a note in place of the words — the
    // dialog's own words are never changed (review NEW-1).
    let rows: Vec<Line<'static>> = if usable {
        rows
    } else {
        wrapped(
            "The terminal is too small for this dialog; enlarge it, or press Esc.",
            inner_w.max(1),
            bold(),
        )
    };
    let (total, scroll) = if usable {
        (total, scroll)
    } else {
        (rows.len(), 0)
    };
    // The buttons and the dialog's state, pinned at the bottom.
    let mut spans = Vec::new();
    let mut spots = Vec::new();
    let mut x = 1u16;
    for (i, b) in c.dialog.buttons.iter().enumerate() {
        // Under the chat-dialog rules no letter presses a button: none is
        // shown on one (docs/CHAT-PANE-DESIGN.md §3.2).
        let text = if c.dialog.chat_rules && i > 0 {
            format!("[ {} ]", b.label)
        } else {
            format!("[ {}  {} ]", b.label, b.key)
        };
        // Only the focused button is reversed, so Enter's target is
        // unmistakable (fix pass, item 15): the safe one plain reversed,
        // the armed one in the accent reversed; the other plain, one not
        // armed yet muted.
        let focused = i == c.dialog.focus;
        let style = match (i, c.dialog.armed, focused) {
            (0, _, true) => selected_row().add_modifier(Modifier::BOLD),
            (0, _, false) => Style::default(),
            (_, true, true) => accent().patch(selected_row()),
            (_, true, false) => Style::default(),
            (_, false, _) => muted(),
        };
        let w = width_of(&text) as u16;
        spots.push((i, x, w));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(text, style));
        x += w + 1;
    }
    let state = if !usable {
        "too small to show".into()
    } else if mouse
        && c.dialog.armed
        && !c.dialog.click_refused
        && c.dialog.opened.elapsed() >= crate::dialog::CLICK_SETTLE
    {
        // Invited only once a click would answer (review N2-8).
        format!("{} · or click", c.dialog.state_text())
    } else {
        c.dialog.state_text()
    };
    let state_style = if c.dialog.armed && !c.dialog.click_refused {
        good()
    } else if c.dialog.too_soon || c.dialog.click_refused {
        attention()
    } else {
        muted()
    };
    let state_line = Line::from(Span::styled(
        clip(&format!(" {state}"), inner_w),
        state_style,
    ));
    let buttons = Line::from(clipped(spans, inner_w));
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(section_role())
        .title(Span::styled(
            ellipsis(&format!(" {} ", c.title), inner_w),
            section_role(),
        ));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let mut visible: Vec<Line<'static>> = rows.into_iter().skip(scroll).take(page).collect();
    if scroll + page < total {
        if let Some(last) = visible.last_mut() {
            *last = Line::from(Span::styled(
                clip("↓ more below — scroll to the end", inner_w),
                bold(),
            ));
        }
    }
    let body = Rect::new(
        inner.x,
        inner.y,
        inner.width,
        inner.height.saturating_sub(2),
    );
    frame.render_widget(Paragraph::new(visible), body);
    let state_row = Rect::new(
        inner.x,
        inner.y + inner.height.saturating_sub(2),
        inner.width,
        1,
    );
    frame.render_widget(Paragraph::new(state_line), state_row);
    let bar = Rect::new(
        inner.x,
        inner.y + inner.height.saturating_sub(1),
        inner.width,
        1,
    );
    frame.render_widget(Paragraph::new(buttons), bar);
    panel(frame, rect);
    app.hits.push((rect, Hit::Dialog));
    // Only a button drawn whole is clickable, on a frame that can show the
    // dialog: never one the bar cut, nor one past the dialog's edge.
    if usable {
        for (i, bx, w) in spots {
            if bx + w <= inner.width {
                app.hits
                    .push((Rect::new(inner.x + bx, bar.y, w, 1), Hit::Button(i)));
            }
        }
    }
}

/// Write the Rust program's typed field, in a box of the dialog's width
/// and title: the field with its cursor, then why the last Enter did not
/// keep it (in the failing colour), or what the field takes; its keys at
/// the bottom.
fn draw_program_field(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    field: crate::app::rust_program_acts::Field,
    input: &str,
    problem: Option<&str>,
) {
    use crate::app::rust_program_acts::Field;
    let rect = centered(
        area,
        DIALOG_COLUMNS.min(area.width.saturating_sub(2)),
        9.min(area.height),
    );
    let inner = rect.width.saturating_sub(2) as usize;
    let label = match field {
        Field::Folder | Field::BuildFolder => "Folder: ",
        Field::Name => "Name: ",
    };
    let mut rows: Vec<Line<'static>> =
        hard_wrap(&display::line(&format!("{label}{input}▏")), inner)
            .into_iter()
            .map(Line::from)
            .collect();
    let input_rows = rows.len();
    rows.push(Line::from(""));
    match problem {
        Some(why) => rows.extend(wrapped(&format!("Not kept: {why}."), inner, bad())),
        None => rows.extend(wrapped(
            match field {
                Field::Folder | Field::BuildFolder => {
                    "A folder outside this project; ~/ is your home folder, and a folder \
                     without / at its start goes beside the project."
                }
                Field::Name => {
                    "The program's name: a letter, then letters, digits, - and _ (cargo \
                     builds it under this name)."
                }
            },
            inner,
            notice(),
        )),
    }
    let at = follow_cursor(input_rows, rows.len(), rect);
    let title = match field {
        Field::BuildFolder => crate::both_programs::DIALOG_TITLE,
        Field::Folder | Field::Name => crate::rust_program::DIALOG_TITLE,
    };
    overlay(
        frame,
        rect,
        &format!(" {title} "),
        &rows,
        at,
        Some("Enter keeps · Esc cancels the edit"),
        None,
    );
    app.hits.push((rect, Hit::Overlay));
}

/// A small dialog of one typed line ([`crate::app::typed_ask`]): what it
/// asks, the line with its cursor, then why the last Enter did not run (in
/// the failing colour) or what Enter does; its keys at the bottom.
fn draw_typed(frame: &mut Frame, app: &mut App, area: Rect, t: &crate::app::typed_ask::Typed) {
    let words = app.typed_text(t);
    let width = DIALOG_COLUMNS.min(area.width.saturating_sub(2));
    let inner = width.saturating_sub(2) as usize;
    let mut rows: Vec<Line<'static>> = Vec::new();
    for (i, l) in words.lines.iter().enumerate() {
        if i > 0 {
            rows.push(Line::from(""));
        }
        rows.extend(wrapped(l, inner, Style::default()));
    }
    rows.push(Line::from(""));
    let field = rows.len();
    rows.extend(
        hard_wrap(&display::line(&format!("Flags: {}▏", t.input)), inner)
            .into_iter()
            .map(|r| Line::from(Span::styled(r, bold()))),
    );
    let field_end = rows.len();
    rows.push(Line::from(""));
    match &t.problem {
        _ if t.moved => rows.extend(wrapped(crate::app::typed_ask::MOVED, inner, bad())),
        // A reason that ends its own sentence ends it once.
        Some(why) => {
            let why = why.trim_end_matches('.');
            rows.extend(wrapped(&format!("Not run: {why}."), inner, bad()));
        }
        None => rows.extend(wrapped(&words.hint, inner, notice())),
    }
    let height = (rows.len() as u16 + 2).min(area.height);
    let rect = centered(area, width, height);
    let page = rect.height.saturating_sub(2) as usize;
    // The line typed stays in sight on a short terminal.
    let scroll = if rows.len() > page {
        field_end.saturating_sub(page).min(field)
    } else {
        0
    };
    overlay(
        frame,
        rect,
        &format!(" {} ", words.title),
        &rows,
        scroll,
        Some(&words.keys),
        None,
    );
    app.hits.push((rect, Hit::Overlay));
}

fn draw_overlay(frame: &mut Frame, app: &mut App, area: Rect) {
    match app.mode.clone() {
        Mode::Normal => {}
        Mode::Typed(t) => draw_typed(frame, app, area, &t),
        Mode::RunName { input, id, .. } => {
            let rect = centered(
                area,
                pct(area.width, 80).clamp(40, 76).min(area.width),
                9.min(area.height),
            );
            let inner = rect.width.saturating_sub(2) as usize;
            let mut rows: Vec<Line<'static>> =
                hard_wrap(&display::line(&format!("{input}▏")), inner)
                    .into_iter()
                    .map(Line::from)
                    .collect();
            let input_rows = rows.len();
            rows.push(Line::from(""));
            rows.extend(wrapped(
                "The file name features run the program as (empty: the program file's name \
                 without .c). The command is shown before it runs.",
                inner,
                notice(),
            ));
            let at = follow_cursor(input_rows, rows.len(), rect);
            overlay(
                frame,
                rect,
                &format!(" Accept {id}: its run name "),
                &rows,
                at,
                Some("Enter continue · Esc cancel"),
                None,
            );
            app.hits.push((rect, Hit::Overlay));
        }
        Mode::ProgramField {
            field,
            input,
            problem,
        } => draw_program_field(frame, app, area, field, &input, problem.as_deref()),
        Mode::Menu(m) => draw_menu(frame, app, area, &m),
        Mode::Dialog(_) => draw_dialog(frame, app, area),
        // The log over the whole panes area; the status rows stay underneath
        // (docs/RUN-LOG-DESIGN.md §3).
        Mode::Log {
            scroll,
            follow,
            raw,
        } => {
            let rect = Rect::new(area.x, area.y, area.width, area.height.saturating_sub(3));
            if rect.width < 40 || rect.height < 3 {
                let rows = wrapped(
                    "make the window wider to read the log — Esc closes",
                    rect.width.saturating_sub(2) as usize,
                    notice(),
                );
                overlay(frame, rect, " Log ", &rows, 0, None, None);
                app.hits.push((rect, Hit::Overlay));
                return;
            }
            let inner = rect.width.saturating_sub(2) as usize;
            let mut rows = log_rows(app, inner, raw);
            let utc = app.runlog.offset().is_none();
            let page = rect.height.saturating_sub(2) as usize;
            // The live row takes the page's last row: the events scroll in
            // the rows above it, and it is put right after the window
            // shown, so it stays at the bottom when scrolled up (and the
            // "↓ more below — End: newest" hint stays true).
            let now = log_now_line(app, inner);
            let events_page = if now.is_some() && page > 1 {
                page - 1
            } else {
                page
            };
            let max = rows.len().saturating_sub(events_page);
            let shown = if follow { max } else { scroll.min(max) };
            let follow = follow || shown >= max;
            if let Some(line) = now.filter(|_| page > 1) {
                let at = (shown + events_page).min(rows.len());
                rows.insert(at, line);
            }
            let title = log_title(app, raw, utc);
            let footer = app.runlog.footer_words();
            overlay(
                frame,
                rect,
                &title,
                &rows,
                shown,
                Some(&footer),
                if follow { None } else { Some("End: newest") },
            );
            app.mode = Mode::Log {
                scroll: shown,
                follow,
                raw,
            };
            app.hits.push((rect, Hit::Overlay));
        }
        Mode::Details { scroll } => {
            // Below 80 columns over the panes, the activity rows and the
            // hint bar still showing — so it can be closed with a click
            // (review USE-B-4; §1 "Activity and the hint bar stay").
            let rect = if area.width < SINGLE_PANE_BELOW {
                Rect::new(area.x, area.y, area.width, area.height.saturating_sub(3))
            } else {
                let h = area.height / 2;
                Rect::new(
                    area.x,
                    area.y + area.height.saturating_sub(h + 3),
                    area.width,
                    h,
                )
            };
            let rows = details_rows(app, rect.width.saturating_sub(2) as usize);
            let title = details_title(app);
            // The set-up chain stopped at a failure: open on its heading.
            let scroll = if scroll == crate::app::DETAILS_AT_LAST_HEADING {
                app.run
                    .as_ref()
                    .and_then(|run| {
                        rows.iter().rposition(|l| {
                            l.spans
                                .iter()
                                .map(|s| s.content.as_ref())
                                .collect::<String>()
                                == run.narrator.label
                        })
                    })
                    .unwrap_or(0)
            } else {
                scroll
            };
            let shown = overlay(
                frame,
                rect,
                &title,
                &rows,
                scroll,
                Some("c or Esc close"),
                Some("↑↓"),
            );
            app.mode = Mode::Details { scroll: shown };
            app.hits.push((rect, Hit::Overlay));
        }
        // Scroll 0 is the first page alone; ↓ opens the rest, its scroll
        // one less (↑ at its top goes back to the first page).
        Mode::Help { scroll: 0 } => {
            // The map (§9.8): as wide as the screen allows, up to 80
            // columns (a tool's, up to MAP_WIDE: its marks in two lines);
            // as tall as it needs, the screen less two rows.
            let most = if app.in_project_view() { 80 } else { MAP_WIDE };
            let width = area.width.saturating_sub(2).clamp(40, most).min(area.width);
            let rows = help_map_page(
                app,
                width.saturating_sub(2) as usize,
                usize::from(area.height.saturating_sub(4)),
            );
            let rect = centered(
                area,
                width,
                (rows.len() as u16 + 2).min(area.height.saturating_sub(2).max(10)),
            );
            overlay(
                frame,
                rect,
                MAP_TITLE,
                &rows,
                0,
                Some("↓ more · any other key closes"),
                None,
            );
            app.hits.push((rect, Hit::Overlay));
        }
        Mode::Explain {
            title,
            lines,
            scroll,
            back,
        } => {
            // Drawn like a dialog (its panel, its frame), without buttons.
            let width = DIALOG_COLUMNS.min(area.width.saturating_sub(2));
            let inner_w = width.saturating_sub(2) as usize;
            // Every card the same shape (as built (e) of §9.8).
            // The last plan run's report has a shape of its own.
            let rows = if title == crate::app::plan_report::TITLE {
                popup::report_rows(&lines, inner_w)
            } else if !crate::app::unread::part_of(&lines).is_empty() {
                popup::unread_rows(app, &lines, inner_w)
            } else {
                popup::card_rows(app, &lines, inner_w)
            };
            let height = (rows.len() as u16 + 2)
                .min(area.height.saturating_sub(2))
                .max(5);
            let rect = centered(area, width, height);
            let close = if back.is_some() {
                "Esc or i: back to the dialog"
            } else {
                "Esc or i closes"
            };
            let shown = overlay(
                frame,
                rect,
                &format!(" {} ", display::line(&title)),
                &rows,
                scroll,
                Some(close),
                Some("↓"),
            );
            if let Mode::Explain { scroll, .. } = &mut app.mode {
                *scroll = shown;
            }
            app.hits.push((rect, Hit::Overlay));
        }
        Mode::Help { scroll } => {
            let rect = centered(
                area,
                pct(area.width, 86).max(40),
                pct(area.height, 86).max(10),
            );
            let (rows, toggle) = help_rows(
                rect.width.saturating_sub(2) as usize,
                app.mouse,
                app.chat_on
                    .then(|| app.chat.bins.as_ref().err().map(String::as_str)),
                &app.theme_chosen.words(),
                app.in_project_view(),
            );
            let shown = overlay(
                frame,
                rect,
                " Help — more ",
                &rows,
                scroll - 1,
                Some("↑ at the top: the first page · any other key closes"),
                Some("↓"),
            );
            app.mode = Mode::Help { scroll: shown + 1 };
            app.hits.push((rect, Hit::Overlay));
            // The mouse on/off line answers a click as `m` does.
            let page = rect.height.saturating_sub(2) as usize;
            for row in toggle.filter(|r| *r >= shown && *r < shown + page) {
                let y = rect.y + 1 + (row - shown) as u16;
                app.hits.push((
                    Rect::new(rect.x + 1, y, rect.width.saturating_sub(2), 1),
                    Hit::Hint("m"),
                ));
            }
        }
        Mode::Verdict {
            selected,
            scroll,
            follow,
        } => {
            let Some(v) = app.shown_verdict() else {
                return;
            };
            let rect = centered(
                area,
                pct(area.width, 85).clamp(40, CHECKS_COLUMNS),
                pct(area.height, 80).max(8),
            );
            let inner = rect.width.saturating_sub(2) as usize;
            let page = rect.height.saturating_sub(2) as usize;
            // The checks in groups (as built (f) of §9.8, the person's look
            // on 2026-12-03): the judge's, then the scenarios, each under a
            // bold heading; `selected` is a position in their order.
            let groups = check_groups(app, v);
            let order = groups.order();
            let selected = selected.min(order.len().saturating_sub(1));
            let prefix = harness_core::features::CHECK_PREFIX;
            let shown_name = |name: &str| match name.strip_prefix(prefix) {
                Some(id) => id.to_string(),
                None => check_words(name),
            };
            // The words' column: after the longest name (with its mark) up
            // to 24 columns, or a quarter of a wide box up to 40; a longer
            // name sits on its own row.
            let most = (inner / 4).clamp(24, 40);
            let col = v
                .checks
                .iter()
                .map(|c| width_of(&shown_name(&c.name)) + 2)
                .filter(|w| *w <= most)
                .max()
                .unwrap_or(0)
                + 2;
            let mut blocks: Vec<(String, Vec<String>, &Vec<usize>)> =
                vec![("The judge's checks".to_string(), Vec::new(), &groups.judge)];
            match groups.unsplit {
                Some(why) => blocks.push((
                    format!("Your scenarios ({})", groups.running.len()),
                    vec![format!(
                        "Which of these run this piece is not shown: {why}."
                    )],
                    &groups.running,
                )),
                None => {
                    blocks.push((
                        format!(
                            "Your scenarios that run this piece ({})",
                            groups.running.len()
                        ),
                        Vec::new(),
                        &groups.running,
                    ));
                    blocks.push((
                        format!("Your other scenarios ({})", groups.other.len()),
                        vec![SCENARIOS_ELSEWHERE.to_string()],
                        &groups.other,
                    ));
                }
            }
            let mut rows: Vec<Line<'static>> = Vec::new();
            // The selected check's top row (its heading's, when it is the
            // first of its group) and its detail's first row.
            let mut seen: Option<(usize, usize)> = None;
            let mut said: Vec<&'static str> = Vec::new();
            let mut pos = 0;
            let mut scenarios_said = false;
            for (b, (heading, notes, list)) in blocks.iter().enumerate() {
                if list.is_empty() {
                    continue;
                }
                if !rows.is_empty() {
                    rows.push(Line::from(""));
                }
                let heading_row = rows.len();
                rows.push(popup::group(heading));
                let plain = |text: &str| {
                    popup::led(
                        &format!("  {text}"),
                        "",
                        Style::default(),
                        Style::default(),
                        inner,
                        2,
                    )
                };
                for n in notes {
                    rows.extend(plain(n));
                }
                // What a scenario proves, once, under the first scenarios'
                // heading.
                if b > 0 && !scenarios_said {
                    scenarios_said = true;
                    if let Some(p) = crate::narrate::check_proves(prefix) {
                        rows.extend(plain(p));
                    }
                }
                for (k, i) in list.iter().enumerate() {
                    let c = &v.checks[*i];
                    let top = if k == 0 { heading_row } else { rows.len() };
                    // A check that did not run is not run here as in `verify`.
                    let why = not_run_why(&c.name, c.passed, &c.detail, app.config.tool.as_deref());
                    let (mut style, mark) = match (&why, c.passed) {
                        (Some(_), _) => (attention(), "–"),
                        (None, true) => (good(), "✓"),
                        (None, false) => (bad(), "✗"),
                    };
                    // The mark in its state colour, the name bold.
                    let mut name = bold();
                    if pos == selected {
                        style = style.patch(selected_row());
                        name = name.patch(selected_row());
                    }
                    let mut words: Vec<popup::Words> = Vec::new();
                    if c.name.starts_with(prefix) {
                        if let Some(cmd) = feature_command(app, &c.name) {
                            words.push(popup::Words::plain(cmd, label_role()));
                        }
                        if !c.passed && why.is_none() && b == 2 {
                            words.push(popup::Words::plain(
                                "yet it failed: the map may be incomplete".into(),
                                attention(),
                            ));
                        }
                    } else {
                        let proves =
                            crate::narrate::check_proves(&c.name).filter(|p| !said.contains(p));
                        if let Some(p) = proves {
                            said.push(p);
                        }
                        // A whole-program run names its sample; the
                        // sentence only on the first.
                        match (c.name.strip_prefix("whole-program:"), proves) {
                            (Some(sample), Some(p)) => words.push(popup::Words {
                                text: format!("on {sample}: {p}"),
                                lead: format!("on {sample}:"),
                                lead_style: label_role(),
                                rest: Style::default(),
                            }),
                            (Some(sample), None) => words
                                .push(popup::Words::plain(format!("on {sample}"), label_role())),
                            (None, Some(p)) => {
                                words.push(popup::Words::plain(p.to_string(), Style::default()))
                            }
                            (None, None) => {}
                        }
                    }
                    if let Some(why) = &why {
                        words.push(popup::Words {
                            text: format!("not run: {why}"),
                            lead: "not run:".into(),
                            lead_style: attention(),
                            rest: label_role(),
                        });
                    }
                    rows.extend(popup::entry_line(
                        mark,
                        style,
                        &shown_name(&c.name),
                        name,
                        &words,
                        2,
                        col,
                        inner,
                    ));
                    if pos == selected {
                        let first = rows.len();
                        rows.extend(check_detail(c, inner));
                        seen = Some((top, first.min(rows.len().saturating_sub(1))));
                    }
                    pos += 1;
                }
            }
            if !v.inputs.features_skipped.is_empty() {
                rows.push(Line::from(""));
                rows.push(popup::group("Your scenarios that could not run"));
                for entry in &v.inputs.features_skipped {
                    if let Some((f, sc, reason)) = harness_core::features::parse_skip(entry) {
                        // Which file, where today's read still finds it so.
                        let file = (app.features.feature(&f))
                            .and_then(|f| f.scenarios.iter().find(|s| s.id == sc))
                            .and_then(|s| s.unusable.as_ref())
                            .filter(|_| reason == harness_core::features::SkipReason::FileUnusable);
                        let why = match file {
                            Some(unusable) => unusable.words(),
                            None => format!("{} — {}", reason.words(), reason.what_to_do()),
                        };
                        rows.extend(wrapped(
                            &format!("  {f}/{sc}: {why}"),
                            inner,
                            Style::default(),
                        ));
                    }
                }
            }
            // As tall as its rows need, its top where it was (↑↓ never move
            // the frame's top): no empty box on a tall screen.
            let rect = Rect {
                height: u16::try_from(rows.len())
                    .unwrap_or(u16::MAX)
                    .saturating_add(2)
                    .min(rect.height),
                ..rect
            };
            // After ↑↓, the selected check and its detail's first row in
            // view, its top before all.
            let mut scroll = scroll;
            if let (true, Some((top, end))) = (follow, seen) {
                if end >= scroll + page {
                    scroll = end + 1 - page.max(1);
                }
                if top < scroll {
                    scroll = top;
                }
            }
            // The day of the check, in the title (fix 22 of the newcomer
            // walk).
            // The day in the label role (as built (e) of §9.8).
            let title = match verdict_day(app) {
                Some(day) => Line::from(vec![
                    Span::styled(" The checks · ", section_role()),
                    // The frame's bold is the section's, not the day's.
                    Span::styled(day, label_role().remove_modifier(Modifier::BOLD)),
                    Span::styled(" ", section_role()),
                ]),
                None => Line::from(Span::styled(" The checks ", section_role())),
            };
            let shown = overlay_titled(
                frame,
                rect,
                title,
                &rows,
                scroll,
                Some("↑↓ check · Esc"),
                Some("PgDn"),
            );
            app.mode = Mode::Verdict {
                selected,
                scroll: shown,
                follow: false,
            };
            app.hits.push((rect, Hit::Overlay));
        }
        Mode::Diff { scroll, title, .. } => {
            let rect = centered(
                area,
                pct(area.width, 90).max(40),
                pct(area.height, 85).max(8),
            );
            let inner = rect.width.saturating_sub(2) as usize;
            if app.diff_rows.as_ref().map(|(w, _)| *w) != Some(inner) {
                let Mode::Diff { lines, .. } = &app.mode else {
                    return;
                };
                let rows = lines
                    .iter()
                    .flat_map(|l| {
                        let style = if l.starts_with("+++") || l.starts_with("---") {
                            bold()
                        } else if l.starts_with('+') {
                            good()
                        } else if l.starts_with('-') {
                            bad()
                        } else if l.starts_with("@@") {
                            muted()
                        } else {
                            Style::default()
                        };
                        hard_wrap(&display::line(l), inner)
                            .into_iter()
                            .map(move |row| Line::from(Span::styled(row, style)))
                    })
                    .collect();
                app.diff_rows = Some((inner, rows));
            }
            let rows = app
                .diff_rows
                .as_ref()
                .map_or(&[][..], |(_, r)| r.as_slice());
            let shown = overlay(
                frame,
                rect,
                &format!(" Compare: {title} "),
                rows,
                scroll,
                Some("Esc"),
                Some("↓"),
            );
            if let Mode::Diff { scroll, .. } = &mut app.mode {
                *scroll = shown;
            }
            app.hits.push((rect, Hit::Overlay));
        }
        Mode::Note { input, attempt, .. } => {
            let rect = centered(
                area,
                pct(area.width, 80).max(40),
                pct(area.height, 40).max(8),
            );
            let inner = rect.width.saturating_sub(2) as usize;
            let mut rows: Vec<Line<'static>> =
                hard_wrap(&display::line(&format!("{input}▏")), inner)
                    .into_iter()
                    .map(Line::from)
                    .collect();
            let input_rows = rows.len();
            rows.push(Line::from(""));
            rows.extend(wrapped(
                &format!(
                    "{}/{} bytes · the command is shown before it runs",
                    input.len(),
                    crate::app::MAX_NOTE_BYTES
                ),
                inner,
                label_role(),
            ));
            let at = follow_cursor(input_rows, rows.len(), rect);
            overlay(
                frame,
                rect,
                &format!(" Modify {}: your note for the model ", short_id(&attempt)),
                &rows,
                at,
                Some("Enter continue · Esc cancel (the note is kept)"),
                None,
            );
            app.hits.push((rect, Hit::Overlay));
        }
        Mode::EditNote { input, stage, .. } => {
            let rect = centered(
                area,
                pct(area.width, 80).max(40),
                pct(area.height, 40).max(8),
            );
            let inner = rect.width.saturating_sub(2) as usize;
            let mut rows: Vec<Line<'static>> =
                hard_wrap(&display::line(&format!("{input}▏")), inner)
                    .into_iter()
                    .map(Line::from)
                    .collect();
            let input_rows = rows.len();
            rows.push(Line::from(""));
            rows.extend(wrapped(
                &format!(
                    "an optional note (empty = none) · {}/{} bytes · staged as exactly \
                     src/logic.rs + src/ffi.rs in {}",
                    input.len(),
                    crate::app::MAX_EDIT_NOTE_BYTES,
                    stage.display()
                ),
                inner,
                label_role(),
            ));
            let at = follow_cursor(input_rows, rows.len(), rect);
            overlay(
                frame,
                rect,
                " Hand edit: a note for your own try ",
                &rows,
                at,
                Some("Enter continue · Esc keep for later"),
                None,
            );
            app.hits.push((rect, Hit::Overlay));
        }
    }
}

/// `r` with one blank column taken on its left and/or right, in the
/// designed themes (the panes stand apart, §9.7); as it is otherwise.
fn apart(r: Rect, left: bool, right: bool) -> Rect {
    if !bands() {
        return r;
    }
    let take = u16::from(left) + u16::from(right);
    if r.width <= take + 20 {
        return r;
    }
    Rect::new(r.x + u16::from(left), r.y, r.width - take, r.height)
}

/// Draw the whole cockpit, recording the layout and the clickable regions.
pub fn draw(frame: &mut Frame, app: &mut App) {
    theme::set(app.palette);
    // The chat's turn moves without a read: every place that names a
    // waiting piece says the chat answers it, from this frame on.
    if app.sync_chat_answering() {
        app.labels_steady = false;
    }
    cache_rows_need(app);
    app.hits.clear();
    let area = frame.area();
    app.layout.frame = area;
    // The start screen over the whole terminal, any box over it as over
    // the panes (crate::app::start_view).
    if app.start.up {
        crate::app::start_view::draw(frame, app, area);
        if !matches!(app.mode, Mode::Normal) {
            backdrop(frame, area);
        }
        draw_overlay(frame, app, area);
        return;
    }
    let [main, act1, act2, hint] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
    let single = area.width < SINGLE_PANE_BELOW;
    app.layout.single_pane = single;
    // The chat (docs/CHAT-PANE-DESIGN.md §5.1): a column of its own from
    // 156 columns once opened; below that the right column shows it only
    // while it has the focus, and a tab strip keeps it one click away.
    let chat = app.chat_on;
    if single {
        match app.focus {
            // The strip on whichever pane shows: the chat is one click away
            // at every width (review USE-11).
            Focus::Files => {
                draw_files(frame, app, main);
                if chat {
                    chat_pane::tab_strip(frame, app, main, Focus::Files);
                }
            }
            Focus::View => {
                draw_view(frame, app, main);
                if chat {
                    chat_pane::tab_strip(frame, app, main, Focus::View);
                }
            }
            Focus::Chat => chat_pane::draw_chat(frame, app, main, false, true),
        }
    } else {
        // The left pane follows its rows (§9.4).
        let files_w = files_width(app, area.width);
        let column = chat && app.chat_column && area.width >= CHAT_COLUMN_FROM;
        if column {
            // With the focus, the chat takes half of what the left pane
            // leaves (cockpit design §9.3); without it, the larger of its
            // usual 64 and a third of it (§9.4). The View keeps its columns
            // either way.
            let left = area.width.saturating_sub(files_w);
            let want = if app.focus == Focus::Chat {
                (left / 2).max(CHAT_COLUMN_MAX)
            } else {
                (left / 3).max(CHAT_COLUMN_MAX)
            };
            let chat_w = want.min(left - VIEW_KEEPS);
            let [files, view, chat_area] = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Length(files_w),
                    Constraint::Min(VIEW_KEEPS),
                    Constraint::Length(chat_w),
                ])
                .areas(main);
            // One blank column on each side of the View, taken from it (§9.7).
            let view = apart(view, true, true);
            draw_files(frame, app, files);
            draw_view(frame, app, view);
            chat_pane::draw_chat(frame, app, chat_area, true, false);
        } else {
            let [files, right] = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Length(files_w), Constraint::Min(20)])
                .areas(main);
            let right = apart(right, true, false);
            draw_files(frame, app, files);
            if chat && app.focus == Focus::Chat {
                chat_pane::draw_chat(frame, app, right, false, true);
            } else {
                draw_view(frame, app, right);
                if chat {
                    chat_pane::tab_strip(frame, app, right, Focus::View);
                }
            }
        }
    }
    let row = activity_row(app, act1);
    frame.render_widget(Paragraph::new(row), act1);
    frame.render_widget(Paragraph::new(notice_row(app, act2.width as usize)), act2);
    draw_hints(frame, app, hint);
    // A dialog, a menu or the help stands out: everything behind it but the
    // key bar (which names the box's own keys) in the backdrop (§9.4).
    // A menu's line under it (what the highlighted item does, its `Not
    // now: …`) is the menu's own, as the key bar is: kept bright (as built
    // (e) of §9.8).
    let menu_line = matches!(app.mode, Mode::Menu(_))
        && menu_reason_rows(app, usize::from(area.width)).is_some();
    let keep = if menu_line { act1.y } else { hint.y };
    // Every box, the checks, the diff and a note's among them (the person's
    // look on 2026-12-04: the checks alone left the page bright behind them).
    if !matches!(app.mode, Mode::Normal) {
        backdrop(frame, Rect::new(area.x, area.y, area.width, keep - area.y));
    }
    draw_overlay(frame, app, area);
}

/// The day the shown checks were made (`YYYY-MM-DD`, UTC): the time of
/// their record's file, the judge's record holding none. A try's own
/// record on a try's row, else the piece's last check.
pub fn verdict_day(app: &App) -> Option<String> {
    let ledger = app.snapshot.ledger();
    let path = match &app.selection {
        Selection::Attempt(u, a) => {
            harness_core::attempts::attempt_dir(&ledger, u, a).join("attempt-verdict.json")
        }
        _ => ledger.verdict_latest_path(&app.unit_view()?.unit.id),
    };
    let secs = std::fs::symlink_metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(
        harness_core::ledger::rfc3339_utc(secs)
            .chars()
            .take(10)
            .collect(),
    )
}

/// Where it stands, of a file piece whose test program works on files.
pub(crate) const TEST_PROGRAM_FILES: &str =
    "Its test program makes and reads files in an empty folder of its own";

/// Where it stands, of a file piece whose test program was made before
/// test programs could open files.
pub(crate) const TEST_PROGRAM_NO_FILES: &str =
    "Its test program does not open files, so it does not check this piece's work on files; \
     your features, which run the whole program on real files, do. Make its test program again \
     to have it check files too";

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::tests::{app, app_of, arm, attempt, code, key, LIB_C, PROVENANCE};
    use crate::app::{Act, Command, Purpose, RunLine, RunPanel};
    use crate::app::{QueueClock, DOUBLE_CLICK, DRAG_HINT};
    use crate::dialog::{Kind, CLICK_SETTLE};
    use crate::files::{Cause, FileInfo, FunctionInfo, Origin};
    use crate::narrate::Narrator;
    use crate::testutil::READ_SCALEFACTORS;
    use crate::theme::{Palette, Theme};
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::{
        Event as TermEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::crossterm::event::{KeyCode, KeyEvent};
    use ratatui::style::Color;
    use ratatui::Terminal;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::Duration;
    use std::time::Instant;
    pub(crate) use support::*;

    /// Tries and test programs the chat answers, or that wait for their
    /// answer.
    mod answers;
    /// A program that builds as it is is accepted at once: no build
    /// question, no second map (2026-12-16).
    mod as_it_builds;
    /// Build both programs for your own tests (2026-12-15).
    mod both_programs;
    /// How is this project built?: the build step's dialog of one typed
    /// line (2026-12-14).
    mod build_dialog;
    /// The checker's walk of 2026-12-15 on liblzg and cmark: a finished
    /// piece's step line, a folder's count, the chat-off refusals, and the
    /// small things beside them.
    mod checker_walk;
    /// The chat's connection, and the Project view's model work in chat.
    mod connection;
    /// A piece whose Rust behaves differently from its C.
    mod differences;
    /// The Features view: proposals, maps, scenarios and the features file.
    mod features;
    /// The first screens: Help, the Next step on every view, the tree's
    /// sections (passes 1 and 2 of the 2026-10-18 critique).
    mod first_screens;
    /// Nothing cut mid-word; a row's name outlives its state (2026-12-15).
    mod fitting;
    /// The goldens of the main screens, and the colours and themes they
    /// are drawn in.
    mod goldens;
    /// What holds the write of the finished program back (2026-12-27).
    pub(crate) mod held_back;
    /// The hint bar, the hint line, and dialogs shown whole.
    mod hints_and_dialogs;
    /// The whole program on many real inputs (2026-12-13).
    pub(crate) mod inputs;
    /// The real-inputs check that ran the program one way only.
    mod inputs_one_way;
    /// What is said of a report on real inputs in each of its states, in the
    /// status's words.
    mod inputs_said;
    /// The Log view (docs/RUN-LOG-DESIGN.md §3, §5).
    mod log_view;
    /// The run log while the cockpit waits (docs/RUN-LOG-DESIGN.md §B,
    /// 2026-11-27).
    mod log_waits;
    /// Make it faster in the cockpit (2026-12-01).
    mod make_faster;
    /// The map behind `?` and the menu's line (§9.8, 2026-12-02).
    mod map;
    /// The mouse (§7).
    mod mouse;
    /// The mouse's timing, from the checks of the mouse build.
    mod mouse_checks;
    /// The fixes from the newcomer walk (§9.8, 2026-12-02).
    mod newcomer;
    /// A piece's card.
    mod piece_card;
    /// The popups read like the panes (§9.8, as built (e)).
    mod popups;
    /// The piece holding the program's `main`: it moves last, then like
    /// any piece with no test program (2026-12-13).
    mod program_start;
    /// The Project view (pass 3 of the 2026-10-18 critique).
    mod project;
    /// The Project view's groups: tests, examples and benchmarks folded
    /// (2026-12-14).
    pub(crate) mod project_groups;
    /// The guards while a question is open (2026-11-27).
    mod question_guards;
    /// A piece in Rust whose check is due again because a piece it is
    /// checked with changed: calm, not needing attention (2026-12-09).
    mod recheck_due;
    /// Every piece checked elsewhere, re-checked here in one go
    /// (2026-12-15).
    mod recheck_here;
    /// Ask for a revision of this Rust, from what is worth knowing of it
    /// (2026-12-15).
    mod revision;
    /// How is <program> run?: the run dialog after an accept left the
    /// whole-program check off (2026-12-14).
    mod run_dialog;
    /// The finished program written to a folder of its own (2026-12-14).
    pub(crate) mod rust_program;
    /// A C file added to a project given as a folder, after its scan.
    mod scan_folder;
    /// The newcomer's flow from a map to a plan: the set-up after an
    /// Accept, and the plain words on its way (2026-12-15).
    mod setup_chain;
    /// A piece that owns exported variables: a try judged before the plan
    /// gave it one, and its card (2026-12-08).
    mod shared_variables;
    /// Space does the next step, from anywhere (§9.8, 2026-12-02).
    mod space;
    /// The speed budget in the cockpit (2026-12-01).
    mod speed_budget;
    /// What a measurement says on the Speed view.
    mod speed_measures;
    /// A measurement again, read as a comparison (2026-11-29).
    mod speed_rerun;
    /// The Speed view: its groups, workloads and menus.
    mod speed_view;
    /// What the start screen says of Space and what Space does agree, on each
    /// screen and under each thing that refuses it (2027-01-01).
    mod start_agreement;
    /// The start screen before a plan: the begin chain, the one thing to
    /// decide, a tool's own Next step.
    mod start_chain;
    /// The start screen while the chat cannot write (2026-12-27).
    mod start_chat;
    /// The start screen's question how the program is run (2026-12-27).
    mod start_how_run;
    /// The moment before Space acts on a start screen that has just changed
    /// by itself (2026-12-27).
    mod start_moment;
    /// The start screen when pieces were checked elsewhere:
    /// their check here first.
    mod start_recheck;
    mod start_run_elsewhere;
    /// The start screen in the cockpit: its states, keys and motion
    /// (2026-12-18).
    mod start_screen;
    /// The helpers the test files share.
    pub(crate) mod support;
    /// How strong a piece's test program is, on its card.
    mod test_program_strength;
    /// A project of tools.
    mod tools;
    /// While the project cannot be read: the standing line, the card, the one
    /// Next step, and a good read taking it all away (2026-12-27).
    pub(crate) mod unread;
    /// While the project cannot be read, nothing that goes by it starts.
    mod unread_starts;
    /// While the project cannot be read, a run that is on waits, and the
    /// screens say so.
    mod unread_waits;
    /// Every Next line has a step Space can do; an answer cut short says
    /// what to raise (2026-12-16).
    mod ways_out;
    /// One word per thing: the harness's own names never on screen (§9.8,
    /// 2026-12-02).
    mod words;
    /// What a finished piece's passed checks do not say (2026-12-14).
    mod worth_knowing;
}
