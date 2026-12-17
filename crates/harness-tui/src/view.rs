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
        Selection::Units => format!("Pieces ({})", app.snapshot.units.len()),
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
/// was made on another computer.
pub(crate) fn made_elsewhere_words(n: usize) -> String {
    format!("{n} pieces were checked on another computer")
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
    // A piece in Rust whose check was made on another computer is said by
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
            let glyph = match app
                .snapshot
                .unit(u)
                .and_then(|x| x.attempt(a))
                .map(|x| x.record.outcome.as_str())
            {
                Some("green") => "✓",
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
            let state = match sel {
                Selection::File(p) => match app.files.file(p).map(|f| &f.state) {
                    Some(FileState::Owned(u)) => app.files.units.get(*u).map(|i| &i.state),
                    _ => None,
                },
                _ => app
                    .owning_unit(sel)
                    .and_then(|u| app.files.units.get(u))
                    .map(|i| &i.state),
            };
            state.map(|s| s.short_word())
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

/// The colour of the Inputs row's state words: good when every run
/// agreed, failing when one differed (or the program did not link), out of
/// date (the colour of a row that wants a look) when it must run again or
/// compared nothing; else the label's.
fn inputs_row_style(row: crate::inputs::Row) -> Style {
    use crate::inputs::Row;
    match row {
        Row::Agree => good(),
        Row::Differ | Row::NoLink => bad(),
        Row::RunAgain | Row::NoneCompared => attention(),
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
        return format!(" Real inputs · {} ", app.snapshot.inputs.row().word());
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
    app.snapshot
        .units
        .iter()
        .position(|u| u.unit.id == unit.unit.id)
        .and_then(|i| app.files.units.get(i))
        .map(|i| &i.state)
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
    if let Some(s) = state {
        let mut spans = vec![
            Span::styled(
                if s.glyph().is_empty() {
                    String::new()
                } else {
                    format!("{} ", s.glyph())
                },
                glyph_style(s.glyph()),
            ),
            Span::styled(format!("{} ", unit.unit.id), bold()),
            // A piece being written says what is happening, in full here.
            Span::raw(match s {
                UnitState::Busy(b) => b.lead(),
                _ => s.word(),
            }),
        ];
        // One state per unit: needing attention leads, with its cause; the
        // judge's own words sit under it (the newcomer's ten minutes,
        // finding 7).
        if let UnitState::Attention(cause) = &s {
            spans.push(Span::raw(format!(": {}", cause.lead())));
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
            let style = if matches!(s, UnitState::Attention(_)) {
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
        crate::files::program_start_lines(unit, s, run_off.as_deref())
    });
    if !start.is_empty() {
        for why in &start {
            lines.extend(wrapped(why, width, Style::default()));
        }
    } else if let Some(why) = &unit.cannot_move {
        // Its C uses what the rules cannot grant: the refusal's own words.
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
            let chat = r.outcome == "in-progress"
                && app.asks.table.contains_key(&r.id)
                && app.chat_answering(&unit.unit.id);
            let outcome = match r.outcome.as_str() {
                "in-progress" if app.running => "running".to_string(),
                "in-progress" if chat => "the chat is answering".to_string(),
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
                    if chat {
                        "it stopped at a question the chat is answering"
                    } else {
                        outcome_gloss(&r.outcome)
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
                // Made on another computer (an adopted folder): not "up to
                // date" beside "needs attention" (fix 6 of the newcomer
                // walk).
                (Some(true), true) if unit.report.made_elsewhere => {
                    "green, but not made on this computer".to_string()
                }
                (Some(true), true) => "green, up to date".to_string(),
                (Some(false), true) if unit.report.made_elsewhere => {
                    "red, and not made on this computer".to_string()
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
                    unit.report
                        .verdict
                        .stale
                        .iter()
                        .map(|s| match s.as_str() {
                            "dependencies" => harness_core::status::CHECKED_WITH_CHANGED,
                            "exports" => "the plan's shared variables changed",
                            _ => s.as_str(),
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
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
    if unit.file_grant && unit.cannot_move.is_none() {
        piece.extend(wrapped(
            "Reads and writes files — its Rust may too, as its C does",
            inner,
            Style::default(),
        ));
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
    // What checks a file piece: a test program made since 2026-11-29 makes
    // and reads files in a folder of its own; an older one ran where no file
    // could be opened, so the program's own runs, the features, are that
    // piece's real check. Without a test program there is nothing to say.
    if unit.file_grant
        && unit.cannot_move.is_none()
        && unit.driver != crate::model::DriverState::None
    {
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
    let running = count(&|a| a.record.outcome == "in-progress");
    let red = n - green - old_plan - old_c - running;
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
        "{}: {} {}",
        display::line(&f.name),
        app.snapshot.program_name,
        s.argv.join(" ")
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
            for (n, what) in [
                // The stale paths hold the missing files too (ENG-6).
                (s.stale.saturating_sub(count(FileState::Missing)), "changed"),
                (count(FileState::New), "new"),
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
        for info in &app.files.units {
            let word = info.state.word();
            let key = format!("{} {word}", info.state.glyph()).trim().to_string();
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
            &format!("Pieces ({}): {text}", app.snapshot.units.len()),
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
    type UnitPick = fn(&UnitState) -> bool;
    let unit_groups: [(&str, UnitPick); 2] = [
        ("Failing", |s| matches!(s, UnitState::Failing)),
        ("Needs attention", |s| matches!(s, UnitState::Attention(_))),
    ];
    for (title, pick) in unit_groups {
        let picked: Vec<(&UnitView, &UnitState)> = app
            .snapshot
            .units
            .iter()
            .zip(&app.files.units)
            .filter(|(_, info)| pick(&info.state))
            .map(|(u, info)| (u, &info.state))
            .collect();
        if picked.is_empty() {
            continue;
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(format!("{title}:"), bold())));
        // Two or more pieces whose last check was made on another computer
        // wait for the same thing: said once, the pieces named briefly (the
        // checker's walk of 2026-12-15 read the same line under each of
        // cmark's 18 pieces). One piece keeps its own line.
        let elsewhere =
            |s: &UnitState| matches!(s, UnitState::Attention(files::Cause::MadeElsewhere { .. }));
        let ids: Vec<String> = picked
            .iter()
            .filter(|(_, s)| elsewhere(s))
            .map(|(u, _)| u.unit.id.clone())
            .collect();
        let picked: Vec<(&UnitView, &UnitState)> = if ids.len() >= 2 {
            let glyph = picked
                .iter()
                .find(|(_, s)| elsewhere(s))
                .map_or("⚠", |(_, s)| s.glyph());
            lines.push(Line::from(clipped(
                vec![
                    Span::raw("  "),
                    Span::styled(format!("{glyph} "), glyph_style(glyph)),
                    Span::raw(made_elsewhere_words(ids.len())),
                ],
                width,
            )));
            let what = if app.recheck_run.is_some() {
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
        for (unit, state) in picked {
            // Each item says why and what to do, not its state again.
            let word = match state {
                UnitState::Attention(cause) => cause.short().to_string(),
                _ => "its last check was red — open it, Show the checks".into(),
            };
            links.push((lines.len(), Selection::Unit(unit.unit.id.clone())));
            lines.push(Line::from(clipped(
                vec![
                    Span::raw("  "),
                    Span::styled(format!("{} ", state.glyph()), glyph_style(state.glyph())),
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
/// found — every word the report's or the read's; `offset` the local
/// clock's, for the time of the last check.
fn inputs_view(app: &App, width: usize, offset: Option<i32>) -> Vec<Line<'static>> {
    use crate::inputs::Tone as T;
    let mut lines = next_lines(app, &Selection::Inputs, width);
    lines.extend(wrapped(crate::inputs::INTRO, width, Style::default()));
    lines.push(Line::from(""));
    let cx = app.inputs_card_context(offset);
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
                    .clone()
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
        let mut argv = vec![program.clone()];
        argv.extend(s.argv.iter().cloned());
        let mut text = format!("  {} · {}", s.id, argv.join(" "));
        if let Some(input) = &s.input {
            text.push_str(&format!(" ({input})"));
        }
        lines.extend(wrapped(&text, width, Style::default()));
        // Its input file cannot be used (§14.1): said before anything else.
        if let Some(why) = &s.unusable {
            lines.extend(wrapped(&format!("    ⚑ {why}"), width, attention()));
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
            .map(|i| (i.state.glyph(), i.state.word()))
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
                lines.push(Line::from(clipped(
                    vec![
                        Span::styled(
                            format!("{:<2} ", info.state.glyph()),
                            glyph_style(info.state.glyph()),
                        ),
                        Span::raw(u.unit.id.clone()),
                        Span::styled(format!("  {}", info.state.word()), label_role()),
                    ],
                    width,
                )));
            }
            Some(lines)
        }
        Selection::Features => Some(features_view(app, width, &mut links)),
        Selection::Feature(id) => Some(feature_view(app, id, width, &mut links)),
        Selection::Speed => Some(speed_view(app, width, &mut links)),
        Selection::Inputs => {
            let offset = app.runlog.offset();
            Some(inputs_view(app, width, offset))
        }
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
            let text = match (app.chat_waits_why(app.now), &app.last) {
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
fn chat_heartbeat(app: &App) -> Option<String> {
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
        WaitState::Told => format!("Chat is told the outcome, then answers {turn}{piece}"),
        WaitState::Quiet { heard } => format!(
            "Chat quiet {} — its reply ended; the command has not been asked again",
            elapsed_words(heard)
        ),
    })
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
    /// The cockpit holds a request of the chat's: it is told the outcome.
    Told,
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
    let state = if !app.chat.alive() {
        WaitState::Ended
    } else if let Some(d) = app.chat.thinking_for(now) {
        WaitState::Thinking {
            for_: d,
            heard: app.chat.heard_ago(now),
        }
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
    let last = app.last.as_ref()?;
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
        _ => last.as_str(),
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

/// Row 2's own words, when it has some: the notice, the chat's request,
/// the plan run's or the re-check's line, the plan's notice, the
/// hand-offs' state, a mapped tool's "project changed".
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
        Mode::Explain { back, .. } => vec![
            ("↑↓", "scroll"),
            (
                "i/Esc",
                if back.is_some() {
                    "back to the dialog"
                } else {
                    "close"
                },
            ),
        ],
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
    h.push(("Esc", "back"));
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
        list.retain(|(k, _)| *k != least);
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
    ("Esc", "close a menu, dialog or overlay; View: back to Files; Files: back along your jumps"),
    ("Backspace", "back along your jumps"),
    ("Tab", "the other pane (below 80 columns: Files ⇄ View)"),
    ("PgUp PgDn Home End", "page, or go to the ends"),
    ("i", "what the selected row is, on a card (in a dialog: what the act does); also What is this? in every menu"),
    ("c", "the activity details: the command, every event, its exit"),
    ("L", "the log of this session, and its file (r: the raw lines)"),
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
         answering: the chat answers it now, nothing to do)",
    ),
    (
        "…",
        "being accepted (or being re-checked, or busy): a harness command is writing its \
         records right now — nothing is wrong, it takes a few seconds",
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
     it, so a fresh clone can run the scenario.",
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
     and compared; its row says all agree, differ or run again.",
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
     line. Esc: decline a request, hold a waiting Continue, or stop the reply. Ctrl-C: stop, \
     clear the draft, or quit (asked). Ctrl-X: cancel the running command. Ctrl-N: a new \
     chat (asked). Ctrl-L: the log. ↑↓ PgUp PgDn scroll; Home/End on an empty input: the \
     top / the newest line. F1: this screen.",
    "When you run a migration the chat asked for, it answers the model's turns here and each \
     answer continues the run without asking again — until you hold one (Esc), decline or \
     cancel one, stop the chat, or start a new one. Nothing is accepted without you.",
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
        Some(why) => rows.extend(wrapped(&format!("Not run: {why}."), inner, bad())),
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
                        rows.extend(wrapped(
                            &format!("  {f}/{sc}: {} — {}", reason.words(), reason.what_to_do()),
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
    use crate::testutil::READ_SCALEFACTORS;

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
    /// Nothing cut mid-word; a row's name outlives its state (2026-12-15).
    mod fitting;
    /// The whole program on many real inputs (2026-12-13).
    pub(crate) mod inputs;
    /// The run log while the cockpit waits (docs/RUN-LOG-DESIGN.md §B,
    /// 2026-11-27).
    mod log_waits;
    /// Make it faster in the cockpit (2026-12-01).
    mod make_faster;
    /// The map behind `?` and the menu's line (§9.8, 2026-12-02).
    mod map;
    /// The fixes from the newcomer walk (§9.8, 2026-12-02).
    mod newcomer;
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
    /// Every piece checked on another computer, re-checked here in one go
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
    /// A measurement again, read as a comparison (2026-11-29).
    mod speed_rerun;
    /// One word per thing: the harness's own names never on screen (§9.8,
    /// 2026-12-02).
    mod words;
    /// What a finished piece's passed checks do not say (2026-12-14).
    mod worth_knowing;
    use crate::app::{Act, Command, Purpose, RunLine, RunPanel};
    use crate::files::{Cause, FileInfo, FunctionInfo, Origin};
    use crate::narrate::Narrator;
    use crate::theme::{Palette, Theme};
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::{KeyCode, KeyEvent};
    use ratatui::style::Color;
    use ratatui::Terminal;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::Instant;

    pub(crate) fn text(buffer: &Buffer) -> String {
        let area = buffer.area;
        let mut out = String::new();
        for y in 0..area.height {
            let mut line = String::new();
            for x in 0..area.width {
                line.push_str(buffer[(x, y)].symbol());
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    /// Review SAF-2, fix check N1: an answer's line is shown whole — never
    /// cut, its indentation kept — and a row that goes on with a line is
    /// the cockpit's to mark: an answer's own `↩`, `│` or `┆` never passes a
    /// line of its own off as the rest of the line above.
    #[test]
    fn an_answer_is_drawn_whole_behind_the_cockpits_gutter() {
        let long = format!("pub fn f() {{}}{}HIDDEN();", " ".repeat(5000));
        let forged = "    // see below ↩\n    std::process::abort();\n  ┆ x();\n\tdone│";
        let rows = answer_rows(&format!("{long}\n{forged}"), 60);
        assert!(rows.iter().all(|r| width_of(r) <= 60), "{rows:?}");
        // The long line: one numbered row, then rows without a number that
        // hold every byte of it.
        assert!(rows[0].starts_with("1│ pub fn f()"), "{}", rows[0]);
        let first_of = |n: &str| rows.iter().position(|r| r.starts_with(n)).unwrap();
        let two = first_of("2│");
        let joined: String = rows[..two]
            .iter()
            .map(|r| {
                r.split_once(['│', '┆'])
                    .unwrap()
                    .1
                    .strip_prefix(' ')
                    .unwrap()
            })
            .collect();
        assert_eq!(joined, long);
        assert!(rows[1..two].iter().all(|r| r.starts_with(" ┆ ")));
        // Each line of the forged part starts a numbered row, indentation
        // kept — its own marks are only its text.
        assert_eq!(rows[two], "2│     // see below ↩");
        assert_eq!(rows[two + 1], "3│     std::process::abort();");
        assert_eq!(rows[two + 2], "4│   ┆ x();");
        assert_eq!(rows[two + 3], "5│         done│");
        assert_eq!(rows.len(), two + 4);
        // CRLF: the `\r` shown as ␍ (fix check 2, finding 7).
        assert_eq!(answer_rows("a\r\nb", 60), ["1│ a␍", "2│ b"]);
    }

    /// Fix check 2, finding 7: a dialog of more rows than a u16 counts is
    /// as high as the screen allows — never a wrapped count.
    #[test]
    fn a_dialog_of_many_rows_fills_the_screen() {
        for rows in [65_532, 65_535, 70_000, 600_000] {
            assert_eq!(dialog_height(rows, 30), 28, "{rows}");
        }
        assert_eq!(dialog_height(3, 30), 7);
    }

    pub(crate) fn render(app: &mut App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// The marks a state colour may stand beside (docs/COCKPIT-WRAPPER-DESIGN.md
    /// §2.3, §9.2): a token of its own.
    const STATE_MARKS: [&str; 13] = [
        "✓", "✗", "⚠", "!", "?", "◐", "⚑", "↻", "◉", "–", "●", "✓?", "◇",
    ];
    /// …or the words that say a state.
    const STATE_WORDS: [&str; 26] = [
        // The speed budget's (docs/SPEED-BUDGET-DESIGN.md §2).
        "over your budget",
        "you accepted it",
        "waiting",
        "passed",
        "failed",
        "failing",
        "not run",
        "needs attention",
        "busy",
        "being written",
        "out of date",
        "could not",
        "cannot",
        "error",
        "ready",
        "too soon",
        "unavailable",
        "red",
        "green",
        "migrated",
        "ended",
        "refused",
        "rejected",
        "limit",
        "nothing from the model",
        // A greyed menu item's reason, under the menu (as built (e) of
        // §9.8).
        "not now",
    ];

    /// One run of a row: cells side by side with the same colour.
    pub(crate) struct Run {
        /// Its first column.
        pub(crate) x: u16,
        /// Its colour.
        pub(crate) fg: Color,
        /// Its cells' letters.
        pub(crate) text: String,
    }

    /// Row `y` of `buffer` in its runs of one colour.
    pub(crate) fn runs(buffer: &Buffer, y: u16) -> Vec<Run> {
        let mut out: Vec<Run> = Vec::new();
        for x in 0..buffer.area.width {
            let cell = &buffer[(x, y)];
            match out.last_mut() {
                Some(r) if r.fg == cell.fg => r.text.push_str(cell.symbol()),
                _ => out.push(Run {
                    x,
                    fg: cell.fg,
                    text: cell.symbol().to_string(),
                }),
            }
        }
        out
    }

    /// Where the section role may appear (docs/COCKPIT-WRAPPER-DESIGN.md
    /// §9.7), by screen, beside the pane titles on every screen's top row
    /// (Files or Project, the View's title, the chat's) and the frames and
    /// titles of a dialog, a menu and the help. A pattern ending in `(` is a
    /// heading with its count (`Units (11)`); one starting `──` the menu's
    /// separator; any other is the whole heading.
    const SECTION_ALLOWED: [(&str, &[&str]); 5] = [
        (
            "the tool's tree",
            &[
                "Pieces (",
                "Features (",
                "Speed",
                "Speed (",
                "Inputs",
                "Program",
            ],
        ),
        (
            "the Project view's tree",
            &[
                "Programs (",
                "Libraries (",
                "Tests (",
                "Examples (",
                "Benchmarks (",
            ],
        ),
        (
            "a View",
            &[
                "Checks",
                "This piece",
                "Where it stands",
                "Functions (",
                "Helpers (",
            ],
        ),
        (
            "the help",
            &[
                "Keys",
                "States",
                "Features",
                "Speed",
                "Chat",
                "What the states mean",
            ],
        ),
        ("a menu", &["──"]),
    ];

    /// `text` (a run in the section colour) is on [`SECTION_ALLOWED`]; a
    /// group with nothing in it yet (`Features (none yet)`, `Speed — not
    /// set up`) is a row, never.
    fn section_allowed(text: &str) -> bool {
        // A focused pane's frame shares the colour: its edge is not the run's.
        let text = text
            .trim_start_matches(['│', ' '])
            .trim_end_matches(['│', ' ']);
        if text.contains("none yet") || text.contains("not set up") {
            return false;
        }
        SECTION_ALLOWED
            .iter()
            .flat_map(|(_, patterns)| patterns.iter())
            .any(|p| {
                if p.ends_with('(') || p.starts_with("──") {
                    text.starts_with(p)
                } else {
                    text == *p
                }
            })
    }

    #[test]
    fn the_section_allow_list_says_no_to_rows_and_the_journey() {
        for ok in [
            "Pieces (11)",
            "Features (7)",
            "Speed",
            "Speed (C only)",
            "Programs (3) · 1 accepted",
            "Checks",
            "This piece",
            "Where it stands",
            "Functions (34)",
            "Helpers (10)",
            "── uses a model ──",
        ] {
            assert!(section_allowed(ok), "{ok}");
        }
        for no in [
            "Features (none yet)",
            "Speed — not set up",
            "Step 6 of 8: Test program",
            "◂ Back to the project view",
            "▸ C source (12 lines)",
            "About: u-cache",
            "Needs attention:",
            "Scenarios",
        ] {
            assert!(!section_allowed(no), "{no}");
        }
    }

    /// The colour rules on one rendered screen, in `palette`: nothing dims or
    /// blinks, no dark grey, no background; every colour on screen is one of
    /// the palette's roles (in mono: none); every good, bad or attention run
    /// stands beside a state mark or word (a wrapped paragraph counts as
    /// one: its rows start at the same column); the accent marks at most the
    /// Next step's label and one menu item.
    fn assert_colour_rules(name: &str, palette: Palette, buffer: &Buffer) {
        let theme = palette.theme;
        let roles: Vec<Color> = Role::ALL.iter().filter_map(|r| palette.fg(*r)).collect();
        // The backdrop behind a box (§9.4): its grey (the terminal's "bright
        // black" in the terminal theme), dim in mono; the box on the panel.
        let backdrop = palette.style(Role::Backdrop);
        let panel = palette.bg(Role::Panel).unwrap_or(Color::Reset);
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                let cell = &buffer[(x, y)];
                let behind = backdrop.fg.is_none_or(|c| c == cell.fg)
                    && cell.modifier == backdrop.add_modifier
                    && cell.bg == Color::Reset;
                let banned = if behind {
                    Modifier::SLOW_BLINK | Modifier::RAPID_BLINK
                } else {
                    Modifier::DIM | Modifier::SLOW_BLINK | Modifier::RAPID_BLINK
                };
                assert!(
                    !cell.modifier.intersects(banned),
                    "{name} ({}): dim or blinking at {x},{y}",
                    theme.name()
                );
                assert!(
                    (cell.fg == Color::Reset || roles.contains(&cell.fg))
                        && (cell.fg != Color::DarkGray || behind)
                        && (cell.bg == Color::Reset || cell.bg == panel),
                    "{name} ({}): a colour {:?}/{:?} that is no role's at {x},{y}",
                    theme.name(),
                    cell.fg,
                    cell.bg
                );
            }
        }
        let colour = |role: Role| palette.fg(role);
        let states = [Role::Good, Role::Bad, Role::Attention].map(colour);
        let says_state = |text: &str| {
            let lower = text.to_lowercase();
            text.split_whitespace()
                .any(|t| STATE_MARKS.contains(&t) || t.starts_with(['✓', '✗', '⚠', '–']))
                || STATE_WORDS.iter().any(|w| lower.contains(w))
        };
        // Paragraphs: (x, fg) → (text so far, its first row, whether it
        // reached its row's end). A run at a row's start goes on from one
        // that reached the end of the row above (the line under a menu,
        // said over the two status rows).
        type Open = (u16, Color, String, u16, bool);
        let mut open: Vec<Open> = Vec::new();
        let mut done: Vec<(String, u16)> = Vec::new();
        let mut accents: Vec<(String, u16)> = Vec::new();
        for y in 0..buffer.area.height {
            let mut next: Vec<Open> = Vec::new();
            let row = runs(buffer, y);
            for (i, r) in row.iter().enumerate() {
                if r.text.trim().is_empty() {
                    continue;
                }
                if Some(r.fg) == colour(Role::Accent) {
                    accents.push((r.text.trim().to_string(), y));
                }
                if !states.contains(&Some(r.fg)) {
                    continue;
                }
                let to_end = row[i + 1..].iter().all(|r| r.text.trim().is_empty());
                let at = open
                    .iter()
                    .position(|o| o.0 == r.x && o.1 == r.fg)
                    .or_else(|| {
                        let lead = r.text.len() - r.text.trim_start().len();
                        (r.x as usize + lead <= 1)
                            .then(|| open.iter().position(|o| o.1 == r.fg && o.4))
                            .flatten()
                    });
                let (mut text, first) = match at {
                    Some(i) => {
                        let o = open.remove(i);
                        (o.2, o.3)
                    }
                    None => (String::new(), y),
                };
                text.push(' ');
                text.push_str(r.text.trim());
                next.push((r.x, r.fg, text, first, to_end));
            }
            done.extend(open.drain(..).map(|o| (o.2, o.3)));
            open = next;
        }
        done.extend(open.drain(..).map(|o| (o.2, o.3)));
        for (text, y) in done {
            assert!(
                says_state(&text),
                "{name} ({}): row {}: a state colour without a mark or word: {text:?}\n{}",
                theme.name(),
                y + 1,
                text_of(buffer)
            );
        }
        // The journey line's current stage is its one accent (§9.4).
        let (journey, accents): (Vec<_>, Vec<_>) = accents
            .into_iter()
            .partition(|(t, _)| t.ends_with(" ○") || t.starts_with("Step "));
        // The folded line's stage: a stage's name, with its count or not.
        let journey_stage = |t: &str| {
            crate::journey::STAGES.iter().any(|s| {
                t.strip_prefix(s)
                    .is_some_and(|rest| rest.trim().chars().all(|c| c.is_ascii_digit() || c == '/'))
            })
        };
        let (journey_short, accents): (Vec<_>, Vec<_>) = accents
            .into_iter()
            .partition(|(t, _)| journey_stage(t) && !t.contains(':'));
        assert!(
            journey.len() + journey_short.len() <= 1,
            "{name} ({}): more than one journey stage in the accent: {journey:?} {journey_short:?}",
            theme.name()
        );
        // The recommended item's `↳ recommended:` is its own (as built (e)
        // of §9.8).
        let accents: Vec<_> = accents
            .into_iter()
            .filter(|(t, _)| !t.starts_with("↳ recommended:"))
            .collect();
        let (next, items): (Vec<_>, Vec<_>) = accents
            .iter()
            .partition(|(t, _)| t == "Next step:" || t == "Next:");
        assert!(
            next.len() <= 1 && items.len() <= 1,
            "{name} ({}): the accent is on more than the Next step and one menu item: {accents:?}",
            theme.name()
        );
        // The roles that delineate: checked where their colour is theirs
        // alone in this palette (the terminal theme leaves status and label
        // the terminal's foreground).
        let own = |role: Role| {
            colour(role).filter(|c| {
                Role::ALL
                    .iter()
                    .filter(|r| **r != role)
                    .all(|r| palette.fg(*r) != Some(*c))
            })
        };
        let row = |y: u16| -> Vec<String> {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect()
        };
        for y in 0..buffer.area.height {
            let cells = row(y);
            // A run starts its line: only frame, blank or a frame's rule
            // before it, back to the pane's edge (a title band's edge: where
            // the band's background or reverse ends, §9.7).
            let starts_line = |x: u16| {
                let look = |x: u16| {
                    let c = &buffer[(x, y)];
                    (c.bg, c.modifier.contains(Modifier::REVERSED))
                };
                let band = look(x);
                cells[..usize::from(x)]
                    .iter()
                    .enumerate()
                    .rev()
                    .take_while(|(i, c)| {
                        !matches!(c.as_str(), "│" | "┌" | "└" | "┐" | "┘")
                            && look(*i as u16) == band
                    })
                    .map(|(_, c)| c)
                    .all(|c| matches!(c.as_str(), " " | "─" | "▾" | "▸"))
            };
            for r in runs(buffer, y) {
                let text = r.text.trim();
                if text.is_empty() {
                    continue;
                }
                let lead = r.text.len() - r.text.trim_start().len();
                let x = r.x + lead as u16;
                // The Next step's line (a View's "Next step:", the Project
                // view's "Next:").
                let next_step = text.contains("Next step:") || text.contains("Next:");
                let at = |what: &str| {
                    format!(
                        "{name} ({}): row {}: {what}: {text:?}\n{}",
                        theme.name(),
                        y + 1,
                        text_of(buffer)
                    )
                };
                // The focused pane's frame is drawn in the section colour
                // (§9.3): a run of frame alone is not a heading.
                let frame = text
                    .chars()
                    .all(|c| matches!(c, '│' | '┌' | '┐' | '└' | '┘' | '─'));
                // A box's frame with its title in it (a dialog, a menu, §9.4).
                let frame = frame || text.starts_with(['┌', '└']);
                if Some(r.fg) == own(Role::Section) && !frame {
                    assert!(
                        starts_line(x) && !next_step,
                        "{}",
                        at("the section colour off a heading or a pane title")
                    );
                    // Only where §9.7 allows it: a pane's title (the top
                    // row) or a heading on the allow-list.
                    assert!(
                        y == 0 || section_allowed(text),
                        "{}",
                        at("the section colour on what is not a pane title or a group heading")
                    );
                }
                if Some(r.fg) == own(Role::Notice) {
                    assert!(
                        starts_line(x) && !next_step,
                        "{}",
                        at("the notice colour on part of a line")
                    );
                }
                if Some(r.fg) == own(Role::Label) {
                    assert!(
                        !next_step
                            && !text
                                .split_whitespace()
                                .any(|t| t.starts_with(['✓', '✗', '⚠'])),
                        "{}",
                        at("the label colour on more than secondary words")
                    );
                }
            }
        }
    }

    fn text_of(buffer: &Buffer) -> String {
        text(buffer)
    }

    /// A screen with its styles: each row's text, then under it every run
    /// that is not plain text — its columns, its colour and its modifiers.
    fn styled(buffer: &Buffer) -> String {
        let mut out = String::new();
        for y in 0..buffer.area.height {
            let mut row = String::new();
            for x in 0..buffer.area.width {
                row.push_str(buffer[(x, y)].symbol());
            }
            out.push_str(row.trim_end());
            out.push('\n');
            let mut x = 0;
            while x < buffer.area.width {
                let cell = &buffer[(x, y)];
                let (fg, m) = (cell.fg, cell.modifier);
                let start = x;
                let mut text = String::new();
                while x < buffer.area.width
                    && buffer[(x, y)].fg == fg
                    && buffer[(x, y)].modifier == m
                    && buffer[(x, y)].bg == cell.bg
                {
                    text.push_str(buffer[(x, y)].symbol());
                    x += 1;
                }
                if (fg == Color::Reset && m.is_empty() && cell.bg == Color::Reset)
                    || text.trim().is_empty()
                {
                    continue;
                }
                let name = |c: Color| match c {
                    Color::Indexed(i) => format!("{i}"),
                    Color::Reset => "-".into(),
                    named => format!("{named:?}"),
                };
                // The panel's background, where a box sets one (§9.4).
                let bg = if cell.bg == Color::Reset {
                    String::new()
                } else {
                    format!(" bg {}", name(cell.bg))
                };
                out.push_str(&format!(
                    "  @{start}-{} fg {}{bg} {m:?} {:?}\n",
                    x - 1,
                    name(fg),
                    text.trim()
                ));
            }
        }
        out
    }

    /// The rules' check catches a state colour with no mark or word, and a
    /// second accent.
    #[test]
    fn the_colour_rules_catch_decoration() {
        let paint = |text: &str, role: Role| {
            let mut b = Buffer::empty(Rect::new(0, 0, 30, 2));
            b.set_string(0, 0, text, Theme::Dark.style(role));
            b
        };
        let fails = |b: Buffer| {
            std::panic::catch_unwind(|| assert_colour_rules("t", Palette::of(Theme::Dark), &b))
                .is_err()
        };
        assert!(!fails(paint("✓ passed", Role::Good)));
        assert!(!fails(paint("⚠ u-lib", Role::Attention)));
        assert!(fails(paint("Speed", Role::Good)));
        assert!(fails(paint("Project: hello", Role::Attention)));
        let mut b = paint("Next step:", Role::Accent);
        assert!(!fails(b.clone()));
        b.set_string(0, 1, "Open", Theme::Dark.style(Role::Accent));
        assert!(!fails(b.clone()));
        b.set_string(12, 0, "Settings", Theme::Dark.style(Role::Accent));
        assert!(fails(b.clone()));
        // The journey line's current stage is its own accent, once.
        let mut j = paint("Next:", Role::Accent);
        j.set_string(0, 1, "Test program ○", Theme::Dark.style(Role::Accent));
        assert!(!fails(j.clone()));
        j.set_string(16, 1, "Rust ○", Theme::Dark.style(Role::Accent));
        assert!(fails(j));
    }

    /// The first screen, a unit's View and the Project view, in each theme
    /// (four, the terminal's own first),
    /// with their styles (the text goldens hold the words; these hold the
    /// colours): the rules hold in every theme, and a change of colour is a
    /// reviewed diff.
    #[test]
    fn the_designed_themes_draw_title_bands_and_a_gap() {
        for theme in Theme::ALL {
            let mut app = app_of("targets/zopfli", "theme-bands");
            app.palette = Palette::of(theme);
            let buffer = render(&mut app, 80, 30);
            let files = files_width(&app, 80);
            let (corner, view_corner) = (&buffer[(0, 0)], &buffer[(files + 1, 0)]);
            if matches!(theme, Theme::Dark | Theme::Light) {
                let panel = theme.bg(Role::Panel).unwrap();
                // The focused pane (Files): its band in the section colour,
                // reversed, across its width.
                assert_eq!(corner.symbol(), " ", "{}", theme.name());
                assert!(corner.modifier.contains(Modifier::REVERSED));
                assert_eq!(corner.fg, theme.fg(Role::Section).unwrap());
                // The View's band on the panel; one blank column before it.
                assert_eq!(view_corner.symbol(), " ");
                assert_eq!(view_corner.bg, panel, "{}", theme.name());
                let gap = &buffer[(files, 5)];
                assert_eq!((gap.symbol(), gap.bg), (" ", Color::Reset));
                assert_eq!(buffer[(files + 1, 5)].symbol(), "│");
            } else {
                // Unchanged: the plain frame, the panes side by side.
                assert_eq!(corner.symbol(), "┌", "{}", theme.name());
                assert_eq!(buffer[(files, 0)].symbol(), "┌");
                assert_eq!(corner.bg, Color::Reset);
            }
        }
    }

    #[test]
    fn three_screens_in_four_themes() {
        for theme in Theme::ALL {
            let mut first = app_of("targets/zopfli", "theme-first");
            let mut unit = app_of("targets/zopfli", "theme-unit");
            unit.select(Selection::Unit("u-cache".into()));
            let (_tmp, root) = project::project("theme-project");
            let mut proj = project::cockpit(&root);
            // A dialog, armed, over its backdrop, on its panel (§9.4).
            let mut dialog = app("theme-dialog");
            dialog.select(Selection::Unit("u-lib".into()));
            let mut p = dialog
                .act_argv(Act::Verify, Some("u-lib"), None, None)
                .unwrap();
            p.argv[4] = OsString::from("--target=/work/read_scalefactors_lib");
            dialog.ask(p);
            arm(&mut dialog);
            for (screen, app, w, h) in [
                ("first", &mut first, 80, 30),
                ("unit", &mut unit, 80, 30),
                ("project", &mut proj, 120, 30),
                ("dialog", &mut dialog, 100, 24),
            ] {
                app.palette = Palette::of(theme);
                let buffer = render(app, w, h);
                let name = format!("styles/{screen}-{}.txt", theme.name());
                assert_colour_rules(&name, app.palette, &buffer);
                let got =
                    styled(&buffer).replace(&app.config.target.display().to_string(), "<target>");
                let got = mask_scratch(&got);
                let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/golden")
                    .join(&name);
                if std::env::var("RUHARNESS_UPDATE_TUI_GOLDENS").as_deref() == Ok("1") {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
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

    /// With the chat off, the test-program step says in words that it needs
    /// the chat, that the chat is off and the way out; the command for a
    /// terminal is on the `i` card only, never on the line or the menu;
    /// Space says the same sentence (the cold walk of 2026-12-15).
    #[test]
    fn with_the_chat_off_the_command_line_way_is_named() {
        let show = |what: &str, screen: &str| {
            if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
                eprintln!("── {what} ──\n{screen}");
            }
        };
        let mut app = app_of("targets/zopfli", "chat-off-way");
        app.chat_on = false;
        let sel = Selection::Unit("u-cache".into());
        app.select(sel.clone());
        let next = app.advice(&sel).unwrap();
        let words = "Make the test program — it needs the chat, and the chat is off — to use it, \
                     quit (q) and start the cockpit again without --no-chat";
        assert_eq!(next.text, words);
        assert_eq!(next.action, None);
        assert_eq!(next.terminal.as_deref(), Some("harness gen-driver u-cache"));
        let screen = text(&render(&mut app, 80, 30));
        show("chat off: the piece's Next line at 80 columns", &screen);
        assert!(!screen.contains("harness gen-driver"), "{screen}");
        // The card: the sentence, then the command in one place.
        let card = crate::explain::explain(&app, &sel).card;
        let at = card
            .iter()
            .position(|l| l.starts_with("Next: Make the test program"))
            .expect("the Next line on the card");
        assert_eq!(
            card[at + 1],
            format!(
                "{}harness gen-driver u-cache",
                crate::explain::TERMINAL_LEAD
            ),
            "{card:#?}"
        );
        crate::app::tests::key(&mut app, 'i');
        let shown = text(&render(&mut app, 80, 30));
        show("chat off: the piece's card at 80 columns", &shown);
        assert!(shown.contains("harness gen-driver u-cache"), "{shown}");
        app.mode = Mode::Normal;
        app.notice = None;
        // Space: the same sentence, nothing run.
        let command = app.space();
        assert_eq!(command, crate::app::Command::None);
        assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
        assert_eq!(app.notice.as_ref().map(|n| n.text.as_str()), Some(words));
        app.open_menu();
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        let make = m
            .items
            .iter()
            .find(|i| i.label == "Make the test program — ask in chat")
            .unwrap();
        assert_eq!(
            make.greyed.as_deref(),
            Some(crate::app::faster::CHAT_OFF_WAY)
        );
    }

    /// The card's command for a terminal carries the provider the cockpit
    /// was started with (its first `--provider`, as Modify passes it), so a
    /// person with a model provider of their own can paste it and have
    /// their model answer; started without one (the hand-off), it stays as
    /// it was.
    #[test]
    fn the_cards_command_carries_the_cockpits_own_provider() {
        let show = |what: &str, screen: &str| {
            if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
                eprintln!("── {what} ──\n{screen}");
            }
        };
        let mut app = app_of("targets/zopfli", "chat-off-provider");
        app.chat_on = false;
        let sel = Selection::Unit("u-cache".into());
        app.select(sel.clone());
        // The default: the hand-off, no provider named.
        assert_eq!(app.config.providers, ["external"]);
        assert_eq!(
            app.advice(&sel).unwrap().terminal.as_deref(),
            Some("harness gen-driver u-cache")
        );
        // Started with --provider my-gateway (and the hand-off after it).
        app.config.providers = vec!["my-gateway".into(), "external".into()];
        assert_eq!(
            app.advice(&sel).unwrap().terminal.as_deref(),
            Some("harness gen-driver u-cache --provider my-gateway")
        );
        assert_eq!(
            app.command_line_way("migrate", "u-cache"),
            "harness migrate u-cache --no-promote --provider my-gateway"
        );
        let screen = text(&render(&mut app, 80, 30));
        assert!(!screen.contains("--provider"), "{screen}");
        let card = crate::explain::explain(&app, &sel).card;
        assert!(
            card.contains(&format!(
                "{}harness gen-driver u-cache --provider my-gateway",
                crate::explain::TERMINAL_LEAD
            )),
            "{card:#?}"
        );
        crate::app::tests::key(&mut app, 'i');
        let shown = text(&render(&mut app, 80, 30));
        show(
            "chat off, started with a provider: the piece's card",
            &shown,
        );
        assert!(shown.contains("my-gateway"), "{shown}");
    }

    /// Fix pass, item 3: an attempt the command line left waiting is the
    /// unit's state, and its Next names the answer file — never a new try.
    #[test]
    fn a_unit_whose_try_waits_says_so_and_names_its_answer_file() {
        let mut app = app("waiting-try");
        let target = app.config.target.clone();
        let edit = |rel: &str, f: &dyn Fn(String) -> String| {
            let p = target.join(rel);
            std::fs::write(&p, f(std::fs::read_to_string(&p).unwrap())).unwrap();
        };
        edit("migration/plan.toml", &|s| {
            s.replace("status = \"verified\"", "status = \"pending\"")
        });
        std::fs::remove_dir_all(target.join("migration/units/u-lib/u_lib_rs")).unwrap();
        std::fs::remove_file(target.join("migration/units/u-lib/oracle-latest.json")).unwrap();
        let rec = target.join(format!(
            "migration/units/u-lib/attempts/{PROVENANCE}/attempt.json"
        ));
        edit(&rec.to_string_lossy(), &|s| {
            s.replace("\"outcome\": \"green\"", "\"outcome\": \"in-progress\"")
        });
        let traces = target.join("migration/units/u-lib/traces");
        std::fs::create_dir_all(&traces).unwrap();
        std::fs::write(traces.join("0badcafe.request.json"), "{}").unwrap();
        assert!(app.reload(true));
        assert_eq!(app.files.units[0].state, UnitState::Waiting);
        app.select(Selection::Unit("u-lib".into()));
        let next = app.advice(&app.selection.clone()).unwrap();
        // The facts, no command's name: the answer is written in its file,
        // or the try dropped and asked again here (Space: its dialog).
        assert!(
            next.text
                .starts_with("a try started on the command line waits for an answer you write (…/")
                && next.text.contains("0badcafe.response.json")
                && next.text.ends_with("— or drop it and ask again here"),
            "{}",
            next.text
        );
        assert_eq!(next.action, Some(crate::menu::Action::Act(Act::DropTry)));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("⚑ u-lib waiting for your answer"),
            "{screen}"
        );
        // At 80 columns: the line, no command's name on it.
        let narrow = text(&render(&mut app, 80, 30));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── a try the command line left waiting, 80 columns ──\n{narrow}");
        }
        assert!(
            narrow.contains("Next: A try started on the command line"),
            "{narrow}"
        );
        assert!(!narrow.contains("migrate command"), "{narrow}");
        // The card: the line, then where the answer goes and the command
        // to run again there.
        let card = crate::explain::explain(&app, &app.selection.clone()).card;
        let at = card
            .iter()
            .position(|l| l.starts_with("Next: A try started on the command line"))
            .expect("the Next line on the card");
        assert_eq!(
            card[at + 1],
            "Its answer goes in migration/units/u-lib/traces/0badcafe.response.json: write it \
             there, then run the same migrate command again in the terminal where it was started."
        );
        crate::app::tests::key(&mut app, 'i');
        let shown = text(&render(&mut app, 80, 30));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── its card, 80 columns ──\n{shown}");
        }
        app.mode = Mode::Normal;
        // Space: the Drop dialog, never a silent deletion.
        app.space();
        let Mode::Dialog(c) = &app.mode else {
            panic!("the Drop dialog: {:?}", app.mode)
        };
        assert_eq!(c.title, "Drop u-lib's waiting try?");
        let dialog = text(&render(&mut app, 80, 30));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── Space: the Drop dialog, 80 columns ──\n{dialog}");
        }
        app.mode = Mode::Normal;
        assert!(app
            .next_step()
            .unwrap()
            .text
            .starts_with("u-lib waits for your answer"));
    }

    /// The tool's Next step recommends the first piece in the plan's
    /// execution order, not in the file's (docs/BEYOND-LEAVES-DESIGN.md
    /// §5): with u-lz77 (which calls u-cache and u-hash) listed first, the
    /// leaf u-cache is still the one to open.
    #[test]
    fn the_next_piece_is_the_first_in_execution_order() {
        let mut app = app_of("targets/zopfli", "next-order");
        let i = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == "u-lz77")
            .unwrap();
        let unit = app.snapshot.units.remove(i);
        app.snapshot.units.insert(0, unit);
        let info = app.files.units.remove(i);
        app.files.units.insert(0, info);
        assert_eq!(app.snapshot.units[0].unit.id, "u-lz77");
        let next = app.next_step().expect("a Next step");
        assert!(next.text.starts_with("Open u-cache, "), "{}", next.text);
        let order: Vec<&str> = app
            .snapshot
            .execution_order()
            .into_iter()
            .map(|i| app.snapshot.units[i].unit.id.as_str())
            .collect();
        let at = |id: &str| order.iter().position(|o| *o == id).unwrap();
        assert!(
            at("u-cache") < at("u-lz77") && at("u-hash") < at("u-lz77"),
            "{order:?}"
        );
    }

    /// The owner's rule for rows (2026-12-15, after fix pass item 8): a
    /// unit row keeps its name whole as long as it can — its state word
    /// goes short (`no test`) first, then goes (its mark stays) — and only
    /// then is its name cut, in the middle, its ending kept.
    #[test]
    fn narrow_rows_keep_the_name_and_shorten_the_state() {
        let mut app = app_of("targets/zopfli", "narrow-words");
        app.files_width = Some(24);
        let screen = text(&render(&mut app, 80, 30));
        let row = row_with(&screen, "u-hash");
        assert!(row.contains("u-hash no test"), "{row}");
        // No room for a word beside the whole name: the word goes.
        let row = row_with(&screen, "◇ u-cache");
        assert!(row.contains("◇ u-cache       │"), "{row}");
        let row = row_with(&screen, "· u-zopfli_bin");
        assert!(row.contains("· u-zopfli_bin  │"), "{row}");
        // Only a name wider than the row is cut, in the middle.
        assert!(screen.contains("◇ u-block…queeze"), "{screen}");
        assert!(UnitState::TestProgramReady.short_word() == "ready");
        assert_eq!(UnitState::RustGreen.short_word(), "accept?");
    }

    /// §9.5: menus stay narrow — a greyed item shows its label only, as
    /// wide as the longest label; its reason is on the hint line while it
    /// is focused (and in the menu's "Why not:" after Enter on it).
    #[test]
    fn a_menus_greyed_reason_is_on_the_hint_line() {
        let mut app = app_of("targets/zopfli", "menu-narrow");
        app.chat_on = false;
        app.select(Selection::Unit("u-cache".into()));
        app.open_menu();
        let reason = crate::app::faster::CHAT_OFF_WAY;
        let screen = text(&render(&mut app, 200, 40));
        assert!(!screen.contains(reason), "{screen}");
        // The menu is as wide as its longest label, well under 100 columns.
        let widest = screen
            .lines()
            .filter_map(|l| l.find("┌ u-cache ─").map(|at| (at, l)))
            .map(|(at, l)| l[at..].chars().take_while(|c| *c != '┐').count() + 1)
            .next()
            .unwrap();
        assert!(widest <= 80, "{widest}\n{screen}");
        let Mode::Menu(m) = &mut app.mode else {
            panic!()
        };
        m.focus = m
            .items
            .iter()
            .position(|i| i.greyed.as_deref() == Some(reason))
            .unwrap();
        let it = m.items[m.focus].clone();
        let screen = text(&render(&mut app, 200, 40));
        // What it does, then why not (fix 18 of the newcomer walk), or —
        // where the two rows cannot hold both — `label: why`, never cut.
        let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
        let short = format!("{}: {reason}", it.label);
        assert!(
            flat.contains(&format!("Not now: {reason}")) || flat.contains(&short),
            "{screen}"
        );
    }

    /// Panes that fit (§9.4): the Files pane as wide as its longest row
    /// needs, within 30 and a third of the screen while the View keeps 80,
    /// the state words whole; `files_width` fixes it within 24 and half the
    /// screen. Goldens at 100, 120, 200 and 280 columns.
    #[test]
    fn the_files_pane_fits_its_rows() {
        let mut app = app_of("targets/zopfli", "fit");
        app.select(Selection::Unit("u-cache".into()));
        for w in [100u16, 120, 200, 280] {
            let buffer = render(&mut app, w, 30);
            golden(&format!("fit-{w}.txt"), &app, &buffer);
            let files = files_width(&app, w);
            let need = app.rows.iter().map(|r| row_need(&app, r)).max().unwrap() as u16 + 2;
            let upper = (w / 3).min(w - VIEW_KEEPS).max(FILES_MIN);
            assert_eq!(files, need.clamp(FILES_MIN, upper), "{w}");
            let screen = text(&buffer);
            // Every unit row keeps its state word whole once the pane can
            // hold it.
            if files >= need {
                for row in screen.lines().filter(|l| l.contains("◇ u-")) {
                    assert!(row.contains("no test program"), "{w}: {row}");
                }
            }
        }
        // The View keeps 80 from 120 columns.
        assert!(120 - files_width(&app, 120) >= VIEW_KEEPS);
        // files_width fixes it, within 24 and half the screen.
        for (set, w, want) in [(40, 200, 40), (10, 200, 24), (500, 200, 100), (50, 80, 40)] {
            app.files_width = Some(set);
            assert_eq!(files_width(&app, w), want, "{set} at {w}");
        }
        app.files_width = Some(40);
        let buffer = render(&mut app, 200, 30);
        assert_eq!(buffer[(40, 0)].symbol(), "┌", "{}", text(&buffer));
    }

    /// A name that does not fit is cut in the middle; the project row keeps
    /// its tool's name and gives way at the folder's front (§9.4).
    #[test]
    fn names_are_cut_in_the_middle_and_the_tool_kept() {
        assert_eq!(middle("u-checksum", 9), "u-ch…ksum");
        assert_eq!(middle("u-checksum", 10), "u-checksum");
        assert_eq!(width_of(&middle("u-blocksplitter-deflate-squeeze", 17)), 17);
        let mut app = app_of("targets/zopfli", "fit-name");
        app.config.tool = Some("t-benchmark".into());
        // The word "tool" goes first, then the folder's front, then the
        // folder; the tool's name stays whole.
        let fit = project_name_fit(&app, 30);
        assert!(
            fit.starts_with('…') && fit.ends_with(" · t-benchmark"),
            "{fit}"
        );
        assert_eq!(width_of(&fit), 30, "{fit}");
        assert_eq!(project_name_fit(&app, 14), "t-benchmark");
        app.config.target = PathBuf::from("/p/cmark");
        app.config.tool = Some("t-src-main".into());
        assert_eq!(project_name_fit(&app, 30), "cmark · tool t-src-main");
        assert_eq!(project_name_fit(&app, 20), "cmark · t-src-main");
    }

    /// The scratch copy's path appears in some texts: replaced so goldens
    /// are machine-independent (the project row shows the copy's name).
    fn golden(name: &str, app: &App, buffer: &Buffer) {
        // Every golden screen keeps the colour rules (§9.2).
        assert_colour_rules(name, app.palette, buffer);
        let text = text(buffer).replace(&app.config.target.display().to_string(), "<target>");
        let got = mask_scratch(&text);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(name);
        if std::env::var("RUHARNESS_UPDATE_TUI_GOLDENS").as_deref() == Ok("1") {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &got).unwrap();
            return;
        }
        let want = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!(
                "missing golden {} — render it with RUHARNESS_UPDATE_TUI_GOLDENS=1 and review it",
                path.display()
            )
        });
        if want != got {
            let (i, (w, g)) = want
                .lines()
                .chain(std::iter::repeat("<end>"))
                .zip(got.lines().chain(std::iter::repeat("<end>")))
                .enumerate()
                .find(|(_, (w, g))| w != g)
                .unwrap_or((0, ("", "")));
            panic!(
                "the view differs from golden {name} at row {}:\n  golden: {w}\n  now:    {g}\n\
                 A view change updates its golden in the same commit \
                 (RUHARNESS_UPDATE_TUI_GOLDENS=1 cargo test -p harness-tui) so the diff is reviewed.\n\
                 Full render:\n{got}",
                i + 1
            );
        }
    }

    /// The scratch copy's name holds the pid: its digits are masked by
    /// position (a name cut with `…` keeps its length).
    pub(crate) fn mask_scratch(text: &str) -> String {
        // A name cut in the middle (§9.4) shows the scratch copy's digits
        // after its "…": masked too.
        let masked = mask_after_ellipsis(text);
        let text = masked.as_str();
        let mut got = String::new();
        let mut rest = text;
        while let Some(i) = rest.find("harness-tui-") {
            got.push_str(&rest[..i + "harness-tui-".len()]);
            rest = &rest[i + "harness-tui-".len()..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .unwrap_or(rest.len());
            got.extend(
                rest[..end]
                    .chars()
                    .map(|c| if c.is_ascii_digit() { '0' } else { c }),
            );
            rest = &rest[end..];
        }
        got.push_str(rest);
        got
    }

    fn mask_after_ellipsis(text: &str) -> String {
        let mut out = String::new();
        let mut digits = false;
        for c in text.chars() {
            if c == '…' {
                digits = true;
                out.push(c);
                continue;
            }
            // The rest of the cut name: its digits masked.
            if digits && (c.is_ascii_alphanumeric() || c == '-') {
                out.push(if c.is_ascii_digit() { '0' } else { c });
                continue;
            }
            digits = false;
            out.push(c);
        }
        out
    }

    fn row_with<'a>(screen: &'a str, needle: &str) -> &'a str {
        screen
            .lines()
            .find(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no row with {needle:?} in\n{screen}"))
    }

    /// Golden 1: 120 columns, an owned file selected: the tree with its
    /// states in words, the View's pairs side by side with cut marks, the
    /// checks in words, the two activity rows, the hint bar.
    #[test]
    fn the_checks_say_an_unconfigured_whole_program_check_did_not_run() {
        let mut app = app("notrun");
        app.select(Selection::File(LIB_C.into()));
        let screen = text(&render(&mut app, 120, 40));
        let strip = row_with(&screen, "Checks ");
        assert!(strip.contains("– whole program not run"), "{strip}");
        assert!(!screen.contains("✓ whole program"), "{screen}");
        // The checks overlay: marked as not run, with the CLI's reason.
        app.mode = Mode::Verdict {
            selected: 0,
            scroll: 0,
            follow: false,
        };
        let screen = text(&render(&mut app, 160, 40));
        let row = row_with(&screen, "– whole program");
        // The plain name, then what it proves in the words' column (as
        // built (f) of §9.8); the record's name in the selected check's
        // detail; the check's day in the title.
        assert!(!row.contains("(whole-program)"), "{row}");
        assert!(
            screen.contains("The whole program, with this Rust inside, prints and ends as"),
            "{screen}"
        );
        assert!(screen.contains("in the judge's record ("), "{screen}");
        assert!(screen.contains(" The checks · 20"), "{screen}");
        assert!(
            screen.contains("not run: not configured for this target (add"),
            "{screen}"
        );
    }

    /// A proposal as harness-mcp writes it: its header, then the chat's
    /// text, a one-line why above each scenario but the last.
    const PROPOSED: &str =
        "# The chat's proposal for your features file, written by m on 2026-10-20.\n\n\
schema_version = 1\n\n[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n\n\
[[feature]]\nid = \"help\"\nname = \"Show the help\"\n\n\
# Compresses English text to gzip.\n[[scenario]]\nfeature = \"gzip\"\nid = \"text\"\n\
args = [\"-c\", \"{input}\"]\ninput = \"sample:text\"\n\n\
# Compresses nothing at all.\n[[scenario]]\nfeature = \"gzip\"\nid = \"empty\"\n\
args = [\"-c\", \"{input}\"]\ninput = \"sample:empty\"\n\n\
[[scenario]]\nfeature = \"help\"\nid = \"flag\"\nargs = [\"-h\"]\n";

    fn propose(app: &App, workloads: bool, text: &str) {
        let kind = if workloads {
            crate::app::features_edit::DraftKind::Workloads
        } else {
            crate::app::features_edit::DraftKind::Features
        };
        let path = kind.proposed_path(&app.config).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }

    /// The person saw only the chat's summary and asked where the draft
    /// was: the Features view shows the proposal under its Next line —
    /// its counts and file, one line per scenario (the chat's why, else its
    /// arguments), and what Enter opens; the hint line says the same.
    #[test]
    fn the_features_view_shows_the_chats_proposal() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "proposed");
        app.select(Selection::Features);
        let none = text(&render(&mut app, 120, 40));
        assert!(!none.contains("The chat's proposal"), "{none}");
        assert_eq!(
            app.proposal_hint(crate::app::features_edit::DraftKind::Features),
            None
        );
        propose(&app, false, PROPOSED);
        let buffer = render(&mut app, 120, 40);
        golden("features-proposed.txt", &app, &buffer);
        // Too long for this View: the file's end kept.
        assert!(text(&buffer).contains("3 scenarios) — …atures/features.proposed.toml│"));
        let screen = text(&render(&mut app, 160, 40));
        for line in [
            "The chat's proposal (2 features, 3 scenarios) — migration/features/features.proposed.toml",
            "  gzip/text: Compresses English text to gzip.",
            "  gzip/empty: Compresses nothing at all.",
            "  help/flag: -h",
            "Enter: Write your features file — opens it in your editor to change and save",
        ] {
            assert!(screen.contains(line), "{line}\n{screen}");
        }
        // Under the Next line.
        let next = screen.find("Next:").unwrap();
        assert!(screen.find("The chat's proposal").unwrap() > next);
        assert_eq!(
            app.proposal_hint(crate::app::features_edit::DraftKind::Features)
                .as_deref(),
            Some(
                "The chat proposed 2 features; Write your features file opens them as your draft."
            )
        );
        // A proposal that does not read: said, with the way out.
        propose(
            &app,
            false,
            "schema_version = 1\n[[scenario]]\nfeature = \"x\"\n",
        );
        let broken = text(&render(&mut app, 160, 40));
        assert!(
            broken.contains("The chat's proposal does not read:")
                && broken.contains("propose again"),
            "{broken}"
        );
        assert!(
            !broken.contains("Enter: Write your features file —"),
            "{broken}"
        );
        assert_eq!(
            app.proposal_hint(crate::app::features_edit::DraftKind::Features),
            None
        );
        // Not UTF-8: the same, in the opening's words.
        propose(&app, false, "\u{FFFD}");
        let path = crate::app::features_edit::DraftKind::Features
            .proposed_path(&app.config)
            .unwrap();
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains("not UTF-8 text"), "{screen}");
    }

    /// The same block on the Speed view, for a workloads proposal.
    #[test]
    fn the_speed_view_shows_the_chats_workloads_proposal() {
        let mut app = crate::app::tests::app_of_without_features("targets/zopfli", "wl-proposed");
        app.select(Selection::Speed);
        propose(
            &app,
            true,
            "# The chat's proposal for your workloads file.\n\nschema_version = 1\n\n\
             # A long text, timed whole.\n[[workload]]\nid = \"big\"\n\
             args = [\"-c\", \"{input}\"]\ninput = \"src/zopfli/deflate.c\"\n",
        );
        let screen = text(&render(&mut app, 160, 40));
        for line in [
            "The chat's proposal (1 workload) — migration/perf/workloads.proposed.toml",
            "  big: A long text, timed whole.",
            "Enter: Write your workloads file — opens it in your editor to change and save",
        ] {
            assert!(screen.contains(line), "{line}\n{screen}");
        }
        assert_eq!(
            app.proposal_hint(crate::app::features_edit::DraftKind::Workloads)
                .as_deref(),
            Some(
                "The chat proposed 1 workload; Write your workloads file opens them as your draft."
            )
        );
    }

    #[test]
    fn golden_120_columns() {
        let mut app = app("g120");
        app.select(Selection::File(LIB_C.into()));
        let buffer = render(&mut app, 120, 40);
        golden("wide.txt", &app, &buffer);
        let screen = text(&buffer);
        assert!(row_with(&screen, "✓ lib.c").contains("done"));
        assert!(screen.contains("⇄"));
        assert!(screen.contains("›"), "a cut code line ends with a dim ›");
        assert!(screen.contains("same outputs as C"));
        // Once the selection moved, the status line says what the row is
        // (§9.5; before that, how to start).
        assert!(row_with(&screen, "lib.c is the C of the piece u-lib")
            .starts_with(" lib.c is the C of the piece u-lib; "));
        assert!(screen.lines().last().is_some_and(|l| l.ends_with("q quit")));
    }

    /// Golden 2: 80 columns — one layout, the Files pane 24 wide, the pairs
    /// stacked (the View is under 78 columns); below 80, one pane at a time.
    #[test]
    fn golden_80_columns_and_below() {
        let mut app = app("g80");
        app.select(Selection::Unit("u-lib".into()));
        // Its code opened below its summary (→ in the View).
        app.focus = Focus::View;
        crate::app::tests::code(&mut app, KeyCode::Right);
        assert!(app.code_open);
        app.focus = Focus::Files;
        let buffer = render(&mut app, 80, 30);
        golden("narrow.txt", &app, &buffer);
        let screen = text(&buffer);
        assert!(
            screen.lines().any(|l| l.contains("│C    ")),
            "stacked:\n{screen}"
        );
        assert!(!screen.contains(" ⇄ "));
        // --layout split forbids stacking; below 80 columns, one pane.
        app.config.layout = LayoutMode::Split;
        assert!(text(&render(&mut app, 80, 30)).contains(" ⇄ "));
        let narrow = text(&render(&mut app, 70, 30));
        assert!(
            narrow.contains(" Files ") && !narrow.contains("⇄"),
            "{narrow}"
        );
        crate::app::tests::code(&mut app, KeyCode::Tab);
        let narrow = text(&render(&mut app, 70, 30));
        assert!(
            !narrow.contains(" Files ") && narrow.contains("u-lib"),
            "{narrow}"
        );
        // Activity stays at every width (the View has the keys: what the
        // row is, never the tree's how-to).
        assert!(
            narrow.contains("\n u-lib: one piece of the program; done.\n")
                && !narrow.contains("Ready —"),
            "{narrow}"
        );
    }

    /// Golden 3: a tree showing every glyph, each with its word.
    #[test]
    fn golden_every_glyph() {
        let mut app = app_of("targets/zopfli", "gglyph");
        let states = [
            UnitState::Blocked,
            UnitState::Attention(Cause::ChangedOutside),
            UnitState::Failing,
            UnitState::Migrated(Origin::Pipeline),
            UnitState::Migrated(Origin::Steered),
            UnitState::OriginUnknown,
            UnitState::RustGreen,
            UnitState::RustTried,
            UnitState::TestProgramReady,
            UnitState::NoTestProgram,
            UnitState::Other("in-progress".into()),
        ];
        for (i, s) in states.into_iter().enumerate() {
            app.files.units[i].state = s;
        }
        // A blocked unit owns no file (§2.3: ⊘ on unit rows only): its file
        // is nobody's, as `files::build` leaves it (review USE-7).
        for f in app.files.files.iter_mut().filter(|f| f.owner == Some(0)) {
            f.owner = None;
            f.state = FileState::NotInPlan;
        }
        let extra = [
            ("src/zopfli/gone.c", FileState::Missing),
            ("src/zopfli/edited.c", FileState::Changed),
            ("src/zopfli/fresh.c", FileState::New),
            ("src/zopfli/statics.c", FileState::NoExports),
            ("src/zopfli/loose.c", FileState::NotInPlan),
        ];
        for (path, state) in extra {
            app.files.files.push(FileInfo {
                path: path.into(),
                state,
                owner: None,
                functions: vec![FunctionInfo {
                    name: "f".into(),
                    line: 1,
                    in_unit: false,
                }],
            });
        }
        app.files.files.sort_by(|a, b| a.path.cmp(&b.path));
        app.rows = crate::tree::rows(
            &app.snapshot,
            &app.files,
            &app.features,
            &app.walk,
            &app.expansion,
        );
        // The directory's View lists every file with its glyph and word; the
        // units group's View every unit.
        app.select(Selection::Dir("src/zopfli".into()));
        let buffer = render(&mut app, 120, 50);
        golden("glyphs.txt", &app, &buffer);
        app.select(Selection::Units);
        let screen = format!("{}{}", text(&buffer), text(&render(&mut app, 120, 50)));
        for (glyph, word) in [
            ("⊘", "set aside"),
            ("⚠", "needs attention"),
            ("✗", "failing"),
            ("✓", "done"),
            ("✓?", "Rust green — accept it"),
            ("◐", "Rust tried"),
            ("◇", "test program ready"),
            ("◇", "no test program"),
            ("?", "missing"),
            ("!", "changed since scan"),
            ("+", "not scanned yet"),
            ("·", "header"),
            ("–", "no exported functions"),
            ("○", "not in the plan"),
        ] {
            assert!(
                screen
                    .lines()
                    .any(|l| l.contains(&format!("{glyph} ")) && l.contains(word)),
                "{glyph} {word} missing:\n{screen}"
            );
        }
    }

    /// Golden 4: a menu with a greyed item, and its reason in the footer
    /// once Enter is pressed on it.
    #[test]
    fn golden_menu_with_a_greyed_item() {
        let mut app = app("gmenu");
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        assert!(app.reload(true));
        app.open_menu();
        let Mode::Menu(m) = &mut app.mode else {
            panic!()
        };
        m.focus = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
        app.on_key(KeyEvent::from(KeyCode::Enter), Instant::now());
        let buffer = render(&mut app, 120, 30);
        golden("menu.txt", &app, &buffer);
        let screen = text(&buffer);
        assert!(
            screen.contains("Why not: 1 file changed or new since the scan — scan first"),
            "{screen}"
        );
        assert!(screen.contains("Next: 1 file changed since the scan"));
    }

    /// The whole-journey check, item 13: a greyed item's reason is never
    /// cut — what row 1 cannot hold goes on in the notice row, even with a
    /// `Last:` standing.
    #[test]
    fn a_greyed_reason_is_never_cut() {
        let mut app = app("greyed-long");
        app.last = Some("Scan the project — done (1 s)".into());
        app.open_menu();
        let Mode::Menu(m) = &mut app.mode else {
            panic!()
        };
        let long = "it waits for a long list of things to happen first, each one named here \
                    so that a person reading it knows the whole way through, then Make the end";
        m.items[0].greyed = Some(long.into());
        let buffer = render(&mut app, 100, 30);
        let screen = text(&buffer);
        let rows: Vec<&str> = screen.lines().collect();
        let n = rows.len();
        let both = format!("{} {}", rows[n - 3].trim(), rows[n - 2].trim());
        assert!(both.contains(long), "{screen}");
    }

    fn running(app: &mut App) {
        let argv: Vec<OsString> = [
            "/opt/ruharness/bin/harness",
            "--json",
            "verify",
            "u-lib",
            "--target=/work/case",
        ]
        .map(OsString::from)
        .to_vec();
        let mut narrator = Narrator::new("Re-check u-lib", &argv);
        narrator.on_event(&crate::events::Event::Check {
            unit: "u-lib".into(),
            name: "differential-driver".into(),
            passed: true,
            detail: "183832 bytes identical".into(),
        });
        let pending = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        app.running = true;
        app.run = Some(RunPanel {
            argv,
            lines: vec![
                RunLine {
                    tone: Tone::Good,
                    text: "[check] symbol-set ✓ 1 exported symbol(s) match".into(),
                },
                RunLine {
                    tone: Tone::Good,
                    text: "[check] differential-driver ✓ 183832 bytes identical".into(),
                },
            ],
            exit: None,
            saw_result: false,
            expect_attempt: None,
            act: Act::Verify,
            recorded: false,
            cleanup: None,
            narrator,
            // The elapsed time shows as whole seconds: a start in the past
            // that renders the same whatever the test's speed.
            started: Instant::now() - std::time::Duration::from_millis(41_050),
            plan_changes: 0,
            pending,
            collect: Default::default(),
            log_from: 0,
            status: None,
            trial_event: None,
            cut_short: None,
        });
    }

    /// Golden 5: the activity panel while a command runs — the step in
    /// words, the elapsed time, Cancel and Details; `x cancel` leads the
    /// hint bar.
    #[test]
    fn golden_activity_while_running() {
        let mut app = app("grun");
        running(&mut app);
        let buffer = render(&mut app, 120, 20);
        let screen = text(&buffer);
        let row = row_with(&screen, "Re-check u-lib");
        assert!(
            row.contains("Checked: same outputs as C — passed · 41 s"),
            "{row}"
        );
        assert!(row.ends_with("[Cancel x] [Details c]"), "{row}");
        // The spinner frame depends on the clock: masked for the golden.
        let masked = Buffer::with_lines(
            screen
                .lines()
                .map(|l| SPINNER.iter().fold(l.to_string(), |l, f| l.replace(f, "*")))
                .collect::<Vec<_>>(),
        );
        golden("running.txt", &app, &masked);
        assert!(screen.lines().last().unwrap().starts_with(" x cancel"));
    }

    /// Golden 6: the details (`c`): the argv, every event line, the exit.
    #[test]
    fn golden_details() {
        let mut app = app("gdetails");
        running(&mut app);
        app.running = false;
        if let Some(run) = app.run.as_mut() {
            run.exit = Some("exit 0".into());
        }
        app.last = Some("Re-check u-lib — GREEN — all 8 checks passed (41 s)".into());
        key(&mut app, 'c');
        let buffer = render(&mut app, 120, 30);
        golden("details.txt", &app, &buffer);
        let screen = text(&buffer);
        assert!(screen.contains("$ /opt/ruharness/bin/harness --json verify u-lib"));
        assert!(screen.contains("exit 0"));
        assert!(screen.contains("Ready. Last: Re-check u-lib — GREEN"));
    }

    /// §5, §13: a dialog before and after arming — Run dim with "reading…",
    /// then "ready: → then Enter, or y"; the argv whole.
    #[test]
    fn golden_dialog_before_and_after_arming() {
        let mut app = app("gdialog");
        app.select(Selection::Unit("u-lib".into()));
        let mut p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        // A fixed target path: the golden must not depend on the machine.
        p.argv[4] = OsString::from("--target=/work/read_scalefactors_lib");
        app.ask(p);
        let buffer = render(&mut app, 120, 30);
        golden("dialog-unarmed.txt", &app, &buffer);
        assert!(text(&buffer).contains("reading…"));
        assert!(text(&buffer).contains("Re-check u-lib with the judge?"));
        arm(&mut app);
        let buffer = render(&mut app, 120, 30);
        golden("dialog-armed.txt", &app, &buffer);
        assert!(text(&buffer).contains("ready: → then Enter, or y"));
    }

    /// §5.1: a dialog's words are shown whole — wrapped, never cut — and
    /// it arms only once they were scrolled to their end; its command is
    /// behind `c` (the owner's rule, 2026-12-15), and shown it is whole
    /// too, wrapped and scrolled to its end.
    #[test]
    fn a_long_argv_must_be_seen_to_its_end() {
        let mut app = app("glong");
        attempt(&mut app, PROVENANCE);
        let note: String = (0..60).map(|i| format!("word{i} ")).collect();
        key(&mut app, 'm');
        app.on_paste(note.trim_end());
        app.on_key(KeyEvent::from(KeyCode::Enter), Instant::now());
        let screen = text(&render(&mut app, 80, 12));
        assert!(screen.contains("↓ more below"), "{screen}");
        assert!(!screen.contains("Command:"), "{screen}");
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert!(!c.dialog.seen);
        for _ in 0..40 {
            key(&mut app, 'j');
        }
        let screen = text(&render(&mut app, 80, 12));
        assert!(screen.contains("Can take minutes."), "{screen}");
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert!(c.dialog.seen);
        // The command shown: the note's last word is in it, at its end.
        key(&mut app, 'c');
        for _ in 0..60 {
            key(&mut app, 'j');
        }
        let screen = text(&render(&mut app, 80, 12));
        assert!(screen.contains("--steer="), "{screen}");
        assert!(screen.contains("word59"), "{screen}");
        assert!(screen.contains("c hide command"), "{screen}");
    }

    /// Every untrusted string passes the display filter: a control
    /// character in a file name never reaches the terminal.
    #[test]
    fn a_control_character_in_a_file_name_is_filtered() {
        let mut app = app("gctrl");
        let bad = app.config.target.join("test_case/src/bad\u{1b}[31mname.c");
        std::fs::write(&bad, "int bad(void) { return 0; }\n").unwrap();
        assert!(app.reload(true));
        let screen = text(&render(&mut app, 120, 30));
        assert!(!screen.contains('\u{1b}'));
        assert!(screen.contains("bad?[31mname.c"), "{screen}");
    }

    /// §8: the hint bar drops whole entries, never cuts one; `? help` and
    /// `q quit` are always last and never dropped.
    #[test]
    fn the_hint_bar_drops_whole_entries() {
        let mut app = app("ghints");
        for width in [40u16, 60, 80, 100, 120] {
            let screen = text(&render(&mut app, width, 24));
            let bar = screen.lines().last().unwrap();
            assert!(bar.ends_with("? help   q quit"), "{width}: {bar}");
            for (k, v) in hints(&app) {
                let entry = format!("{k} {v}");
                assert!(
                    bar.contains(&entry) || !bar.contains(&format!(" {k} ")) || k == "Enter",
                    "{width}: {bar}"
                );
            }
        }
    }

    /// Review USE-3: the hint bar lists the keys that work in the open
    /// overlay; `? help` and `q quit` only in the panes.
    #[test]
    fn the_hint_bar_follows_the_mode() {
        let mut app = app("ghintmode");
        let bar = |app: &mut App| {
            text(&render(app, 120, 24))
                .lines()
                .last()
                .unwrap()
                .to_string()
        };
        assert!(bar(&mut app).ends_with("? help   q quit"));
        app.open_menu();
        assert_eq!(bar(&mut app).trim(), "↑↓ move   Enter choose   Esc close");
        crate::app::tests::code(&mut app, KeyCode::Esc);
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'm');
        assert_eq!(bar(&mut app).trim(), "Enter continue   Esc cancel");
        crate::app::tests::code(&mut app, KeyCode::Esc);
        key(&mut app, 'a');
        // Esc where arming never moves it (review N-C1-2), not first — under
        // the panes' `x cancel` (N2-6).
        assert_eq!(
            bar(&mut app).trim(),
            "↑↓ scroll   Esc cancel   i what it does   c show command"
        );
        arm(&mut app);
        assert_eq!(
            bar(&mut app).trim(),
            "↑↓ scroll   Esc cancel   i what it does   c show command   ←→ button   Enter press"
        );
        // Shown, the key says it hides it.
        key(&mut app, 'c');
        assert_eq!(
            bar(&mut app).trim(),
            "↑↓ scroll   Esc cancel   i what it does   c hide command   ←→ button   Enter press"
        );
    }

    /// Second fix pass, NEW-6 (hints): with links in the View but none
    /// chosen, Enter opens the actions — the bar says so.
    #[test]
    fn the_view_hints_follow_the_link() {
        let mut app = app("glinkhint");
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        assert!(app.reload(true));
        crate::app::tests::code(&mut app, KeyCode::Tab);
        let bar = |app: &mut App| {
            text(&render(app, 160, 24))
                .lines()
                .last()
                .unwrap()
                .to_string()
        };
        assert!(bar(&mut app).contains("Enter actions"), "{}", bar(&mut app));
        crate::app::tests::code(&mut app, KeyCode::Down);
        assert!(
            bar(&mut app).contains("Enter go there"),
            "{}",
            bar(&mut app)
        );
    }

    /// Review SAFE-5: a terminal too small to show a dialog whole never
    /// lets it arm.
    #[test]
    fn a_dialog_on_a_tiny_terminal_never_arms() {
        let mut app = app("gtiny");
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        // Even scrolled to its end, a dialog too small to show its command
        // never counts as seen.
        for (w, h) in [(18u16, 30u16), (120, 5), (120, 4)] {
            if let Mode::Dialog(c) = &mut app.mode {
                c.dialog.scroll = usize::MAX / 2;
            }
            render(&mut app, w, h);
            let Mode::Dialog(c) = &app.mode else { panic!() };
            assert!(!c.dialog.seen, "{w}x{h}");
        }
        render(&mut app, 120, 30);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert!(c.dialog.seen);
        // Its words survive the small frames (review NEW-1).
        assert!(
            c.body
                .iter()
                .any(|b| b.contains("runs the judge on it once more")),
            "{:?}",
            c.body
        );
    }

    /// Second fix pass, NEW-9: a title too long for the border is shown
    /// whole in the dialog.
    #[test]
    fn a_long_title_is_shown_whole() {
        let mut app = app("glongtitle");
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        if let Mode::Dialog(c) = &mut app.mode {
            c.title = format!(
                "Replace {}'s verified crate with a-13c941dfff95?",
                "u".repeat(60)
            );
        }
        let screen = text(&render(&mut app, 120, 30));
        assert!(screen.contains("with a-13c941dfff95?"), "{screen}");
    }

    /// Review USE-15: no blank strip at 150 columns and wider — the View
    /// takes the width until the chat exists.
    #[test]
    fn no_blank_strip_at_wide_widths() {
        let mut app = app("gwide160");
        render(&mut app, 160, 20);
        let (view, _) = app
            .hits
            .iter()
            .find(|(_, h)| *h == Hit::Pane(Focus::View))
            .unwrap();
        assert_eq!(view.x + view.width, 160);
    }

    /// The hit-record API (Build B's mouse): each drawn tree row, the panes,
    /// the dialog and its buttons are recorded at the cells they occupy.
    #[test]
    fn clickable_regions_are_recorded() {
        let mut app = app("ghits");
        render(&mut app, 120, 30);
        let row = app
            .hits
            .iter()
            .find(|(_, h)| *h == Hit::Row(Selection::Unit("u-lib".into())))
            .map(|(r, _)| *r)
            .expect("the piece row");
        let buffer = render(&mut app, 120, 30);
        let line: String = (row.x..row.x + row.width)
            .map(|x| buffer[(x, row.y)].symbol())
            .collect();
        assert!(line.contains("u-lib"), "{line}");
        assert!(app.hits.iter().any(|(_, h)| *h == Hit::Pane(Focus::View)));
        assert!(app.hits.iter().any(|(_, h)| *h == Hit::Hint("q")));
        app.running = true;
        key(&mut app, 'q');
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit));
        let buffer = render(&mut app, 120, 30);
        let (b, _) = app
            .hits
            .iter()
            .find(|(_, h)| *h == Hit::Button(2))
            .expect("the third button");
        let label: String = (b.x..b.x + b.width)
            .map(|x| buffer[(x, b.y)].symbol())
            .collect();
        assert_eq!(label, "[ Stop it and quit  x ]");
        arm(&mut app);
        assert_eq!(key(&mut app, 'x'), Command::CancelAndQuit);
    }

    // ----- the mouse (§7) ------------------------------------------------------

    use crate::app::{QueueClock, DOUBLE_CLICK, DRAG_HINT};
    use crate::dialog::{Kind, CLICK_SETTLE};
    use ratatui::crossterm::event::{
        Event as TermEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use std::time::Duration;

    const LEFT: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
    const UP: MouseEventKind = MouseEventKind::Up(MouseButton::Left);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn mouse(kind: MouseEventKind, (column, row): (u16, u16)) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    /// One mouse event read at `now` on time, through the loop's own step
    /// (`App::on_event`: the quiet time, then the gesture).
    fn event(app: &mut App, kind: MouseEventKind, at: (u16, u16), now: Instant) -> Command {
        app.on_event(TermEvent::Mouse(mouse(kind, at)), now, Duration::ZERO)
    }

    /// A left press and its release at `at`, read at `now`: what the
    /// release (or the press) did.
    fn click(app: &mut App, at: (u16, u16), now: Instant) -> Command {
        let pressed = event(app, LEFT, at, now);
        let released = event(app, UP, at, now + ms(20));
        if pressed == Command::None {
            released
        } else {
            pressed
        }
    }

    /// A spot inside the region the last frame recorded for `hit` (the one
    /// on top).
    fn spot(app: &App, hit: &Hit) -> (u16, u16) {
        let (r, _) = app
            .hits
            .iter()
            .rev()
            .find(|(_, h)| h == hit)
            .unwrap_or_else(|| panic!("{hit:?} is not drawn: {:?}", app.hits));
        (r.x + r.width / 2, r.y)
    }

    /// [`click`] on the region recorded for `hit`.
    fn click_on(app: &mut App, hit: &Hit, now: Instant) -> Command {
        let at = spot(app, hit);
        click(app, at, now)
    }

    fn drawn(app: &App, hit: &Hit) -> bool {
        app.hits.iter().any(|(_, h)| h == hit)
    }

    /// The text the buffer shows inside `r`.
    fn under(buffer: &Buffer, r: Rect) -> String {
        (r.y..r.y + r.height)
            .flat_map(|y| (r.x..r.x + r.width).map(move |x| (x, y)))
            .map(|(x, y)| buffer[(x, y)].symbol().to_string())
            .collect()
    }

    /// A dialog that has been open long enough, armed and drawn armed: what
    /// a click may answer.
    fn ready(app: &mut App, width: u16, height: u16, opened: Instant) -> Instant {
        render(app, width, height);
        app.arm(opened + ms(400), false);
        app.arm(opened + ms(800), false);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.armed));
        render(app, width, height);
        opened + CLICK_SETTLE + ms(1)
    }

    /// Review TEST-B-1: every clickable region is where its thing is drawn —
    /// on a scrolled tree, a scrolled list, the activity row while a command
    /// runs, Help, a menu and a dialog — never a region the frame moved.
    #[test]
    fn every_hit_is_where_it_is_drawn() {
        let check = |app: &App, buffer: &Buffer| {
            let mut seen = 0;
            for (i, (r, h)) in app.hits.iter().enumerate() {
                // Only where it is on top: an overlay may cover it.
                let mid = ratatui::layout::Position::new(r.x + r.width / 2, r.y);
                if app.hits[i + 1..]
                    .iter()
                    .any(|(o, oh)| o.contains(mid) && !matches!(oh, Hit::Fold(_)))
                {
                    continue;
                }
                let text = under(buffer, *r);
                let want: Option<String> = match h {
                    Hit::Row(sel) => Some(node_name(app, sel).chars().take(4).collect()),
                    Hit::Code => Some("C source".into()),
                    Hit::Fold(_) => Some(
                        if text.starts_with('▾') {
                            "▾"
                        } else {
                            "▸"
                        }
                        .into(),
                    ),
                    Hit::Link(i) => app.links.get(*i).map(|sel| {
                        let name = node_name(app, sel);
                        name.rsplit('/')
                            .next()
                            .unwrap_or(&name)
                            .chars()
                            .take(4)
                            .collect()
                    }),
                    Hit::Activity(k) | Hit::Hint(k) if *k != "m" || text.contains('m') => {
                        Some((*k).into())
                    }
                    Hit::Hint("m") => Some("Mouse".into()),
                    Hit::MenuItem(i) => match &app.mode {
                        Mode::Menu(m) => Some(m.items[*i].label.chars().take(8).collect()),
                        _ => None,
                    },
                    Hit::Button(i) => match &app.mode {
                        Mode::Dialog(c) => Some(format!(
                            "[ {}  {} ]",
                            c.dialog.buttons[*i].label, c.dialog.buttons[*i].key
                        )),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(want) = want {
                    assert!(
                        text.contains(&want),
                        "{h:?} at {r:?} shows {text:?}, not {want:?}"
                    );
                    seen += 1;
                }
            }
            seen
        };
        // A scrolled tree (the source folder open: taller than the pane),
        // and a scrolled list.
        let mut app = app_of("targets/zopfli", "mwhere");
        app.expansion.set(&Selection::Dir("src".into()), true);
        app.rebuild_rows();
        let t = Instant::now();
        render(&mut app, 120, 16);
        let files = spot(&app, &Hit::Pane(Focus::Files));
        event(&mut app, MouseEventKind::ScrollDown, files, t);
        event(&mut app, MouseEventKind::ScrollDown, files, t);
        let buffer = render(&mut app, 120, 16);
        assert!(app.tree_offset > 0);
        assert!(check(&app, &buffer) > 5);
        app.select(Selection::Dir("src/zopfli".into()));
        render(&mut app, 120, 16);
        let view = spot(&app, &Hit::Pane(Focus::View));
        event(&mut app, MouseEventKind::ScrollDown, view, t);
        let buffer = render(&mut app, 120, 16);
        assert!(app.scroll > 0);
        assert!(check(&app, &buffer) > 5);
        // A unit's View: its code heading.
        app.select(Selection::Unit("u-cache".into()));
        let buffer = render(&mut app, 120, 40);
        assert!(drawn(&app, &Hit::Code));
        assert!(check(&app, &buffer) > 5);
        // The activity row while running, Help, a menu, a dialog.
        let mut app = crate::app::tests::app("mwhere2");
        running(&mut app);
        let buffer = render(&mut app, 120, 30);
        assert!(drawn(&app, &Hit::Activity("x")) && drawn(&app, &Hit::Activity("c")));
        check(&app, &buffer);
        key(&mut app, '?');
        key(&mut app, 'j'); // past the first page
        let buffer = render(&mut app, 120, 30);
        let (r, _) = app
            .hits
            .iter()
            .rev()
            .find(|(_, h)| *h == Hit::Hint("m"))
            .unwrap();
        assert!(under(&buffer, *r).contains("Mouse: on"), "Help's line");
        check(&app, &buffer);
        app.mode = Mode::Normal;
        app.select(Selection::Unit("u-lib".into()));
        app.open_menu();
        let buffer = render(&mut app, 120, 30);
        assert!(check(&app, &buffer) >= 3);
        app.mode = Mode::Normal;
        key(&mut app, 'q');
        let buffer = render(&mut app, 120, 30);
        assert_eq!(
            app.hits
                .iter()
                .filter(|(_, h)| matches!(h, Hit::Button(_)))
                .count(),
            3
        );
        check(&app, &buffer);
    }

    /// §7: a left click focuses the pane and selects the row; a click on a
    /// View link chooses it; a single click opens nothing.
    #[test]
    fn a_click_selects_the_row_and_focuses_its_pane() {
        let mut app = app("mclick");
        let t = Instant::now();
        app.focus = Focus::View;
        render(&mut app, 120, 30);
        let unit = Hit::Row(Selection::Unit("u-lib".into()));
        assert_eq!(click_on(&mut app, &unit, t), Command::None);
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        assert_eq!(app.focus, Focus::Files);
        assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Pane(Focus::View), t + ms(1000));
        assert_eq!(app.focus, Focus::View);
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        // A directory's View lists its files: a click chooses one.
        app.select(Selection::Dir("test_case/src".into()));
        app.focus = Focus::Files;
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Link(0), t + ms(2000));
        assert_eq!(app.focus, Focus::View);
        assert_eq!(app.link, Some(0));
        assert_eq!(
            app.selection,
            Selection::Dir("test_case/src".into()),
            "a link is chosen, not followed"
        );
    }

    /// Review USE-B-1: a click on a row's ▸/▾ opens or folds it (and
    /// selects it) — the mouse reaches every node.
    #[test]
    fn a_click_on_the_marker_opens_and_folds() {
        let mut app = app("mfold");
        let t = Instant::now();
        render(&mut app, 120, 30);
        let unit = Selection::Unit("u-lib".into());
        let fold = Hit::Fold(unit.clone());
        let rows = app.rows.len();
        assert!(!app.expansion.is_open(&unit));
        click_on(&mut app, &fold, t);
        assert!(app.expansion.is_open(&unit));
        assert_eq!(app.selection, unit);
        assert!(app.rows.len() > rows, "its crate and tries show");
        render(&mut app, 120, 30);
        click_on(&mut app, &fold, t + ms(1000));
        assert!(!app.expansion.is_open(&unit));
        assert_eq!(app.rows.len(), rows);
        // The hint bar's ←→ does the same to the selection.
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("←→"), t + ms(2000));
        assert!(app.expansion.is_open(&unit));
    }

    /// §7: a double click is `Enter` — two presses on the same row within
    /// 400 ms, the first known to have been read on time; never slower,
    /// never on two rows, never with a key between them.
    #[test]
    fn a_double_click_is_enter_on_the_row() {
        let mut app = app("mdouble");
        let t = Instant::now();
        render(&mut app, 120, 30);
        let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
        let units = spot(&app, &Hit::Row(Selection::Units));
        let normal = |app: &App| matches!(app.mode, Mode::Normal);
        // Too slow.
        click(&mut app, unit, t);
        render(&mut app, 120, 30);
        click(&mut app, unit, t + DOUBLE_CLICK + ms(1));
        assert!(normal(&app), "slower than the window");
        // Two rows.
        render(&mut app, 120, 30);
        click(&mut app, units, t + ms(2000));
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(2100));
        assert!(normal(&app), "two rows");
        // The first press may have waited in the queue (a stall): the two
        // may have been far apart.
        render(&mut app, 120, 30);
        app.on_event(
            TermEvent::Mouse(mouse(LEFT, unit)),
            t + ms(3000),
            DOUBLE_CLICK,
        );
        event(&mut app, UP, unit, t + ms(3010));
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(3100));
        assert!(normal(&app), "across a stall");
        // A key between the two presses.
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(4000));
        crate::app::tests::code(&mut app, KeyCode::Right);
        crate::app::tests::code(&mut app, KeyCode::Left);
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(4100));
        assert!(normal(&app), "a key between");
        // A double click on the row: its menu, as Enter.
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(5000));
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(5000) + DOUBLE_CLICK);
        assert!(matches!(app.mode, Mode::Menu(_)), "{:?}", app.mode);
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        // A double click on a View link follows it.
        app.mode = Mode::Normal;
        app.select(Selection::Dir("test_case/src".into()));
        render(&mut app, 120, 30);
        let target = app.links[0].clone();
        let link = spot(&app, &Hit::Link(0));
        click(&mut app, link, t + ms(7000));
        render(&mut app, 120, 30);
        click(&mut app, link, t + ms(7100));
        assert_eq!(app.selection, target);
        // Two presses on an empty part of a pane: nothing.
        app.focus = Focus::Files;
        render(&mut app, 120, 30);
        let empty = (5, 20);
        click(&mut app, empty, t + ms(9000));
        render(&mut app, 120, 30);
        click(&mut app, empty, t + ms(9100));
        assert!(normal(&app));
        // A paste between the two presses.
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(11000));
        app.on_event(TermEvent::Paste("p".into()), t + ms(11050), Duration::ZERO);
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(11100));
        assert!(normal(&app), "a paste between");
    }

    /// The real drive (E2E-1): a click, then a quick double click on the
    /// same row — a triple click — opened the menu and closed it again. A
    /// quick press right after the double click (which opened the menu) is
    /// swallowed: a triple click, even a quadruple one, is a double click.
    /// The window runs from the double click: a swallowed press never
    /// extends it (review N-C1-3).
    #[test]
    fn a_triple_click_is_a_double_click() {
        let mut app = app("mtriple");
        let t = Instant::now();
        render(&mut app, 120, 30);
        let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
        for i in 0..4 {
            click(&mut app, unit, t + ms(150 * i));
            render(&mut app, 120, 30);
            if i >= 1 {
                assert!(
                    matches!(app.mode, Mode::Menu(_)),
                    "press {i}: {:?}",
                    app.mode
                );
            }
        }
        // The window of the double click (at 150 ms) is over: a click outside
        // the menu closes it.
        click(&mut app, unit, t + ms(150) + DOUBLE_CLICK + ms(1));
        assert!(matches!(app.mode, Mode::Normal));
    }

    /// Review USE-B-3: a double click that dismisses a menu or Help only
    /// dismisses it — the second press never opens the menu under it.
    #[test]
    fn a_double_click_to_dismiss_only_dismisses() {
        let mut app = app("mdismiss");
        let t = Instant::now();
        // 40 rows: the map with its groups apart stays below the unit's
        // row (as built (e) of §9.8).
        render(&mut app, 120, 40);
        // The unit's row, left of the menu and of Help.
        let unit = (3, spot(&app, &Hit::Row(Selection::Unit("u-lib".into()))).1);
        for open in [
            |a: &mut App| {
                a.open_menu();
            },
            |a: &mut App| {
                key(a, '?');
            },
        ] {
            open(&mut app);
            render(&mut app, 120, 40);
            click(&mut app, unit, t);
            render(&mut app, 120, 40);
            click(&mut app, unit, t + ms(150));
            assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
        }
    }

    /// Mutation-checked rule (§7, §12.1): a click never runs an unarmed
    /// dialog. A press on a button before arming, before a frame showed it
    /// armed, or within a second of it opening is dropped ("Too soon") and
    /// restarts the quiet time; a press dragged off the button does
    /// nothing; a ready button answers its release.
    #[test]
    fn a_click_never_runs_an_unarmed_dialog() {
        let mut app = app("mbutton");
        let t0 = Instant::now();
        let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.now = t0;
        app.ask(scan.clone());
        render(&mut app, 120, 30);
        app.arm(t0, false);
        let (cancel, run) = (spot(&app, &Hit::Button(0)), spot(&app, &Hit::Button(1)));
        for (i, at) in [run, cancel].into_iter().enumerate() {
            let now = t0 + ms(100 * (i as u64 + 1));
            assert_eq!(click(&mut app, at, now), Command::None);
            let Mode::Dialog(c) = &app.mode else {
                panic!("an unarmed click closed the dialog")
            };
            assert!(c.dialog.too_soon && !c.dialog.armed);
            assert_eq!(
                c.dialog.quiet_since,
                now + ms(20),
                "the release restarted it"
            );
        }
        // Armed, but no frame has shown it armed yet.
        app.arm(t0 + ms(600), false);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.armed));
        assert_eq!(click(&mut app, run, t0 + CLICK_SETTLE), Command::None);
        // Shown armed, but within a second of opening.
        render(&mut app, 120, 30);
        assert_eq!(
            click(&mut app, run, t0 + CLICK_SETTLE - ms(30)),
            Command::None
        );
        // A press on Run dragged off: nothing.
        let later = t0 + CLICK_SETTLE + ms(100);
        event(&mut app, LEFT, run, later);
        assert_eq!(
            event(&mut app, UP, (run.0, run.1 - 3), later),
            Command::None
        );
        assert!(matches!(app.mode, Mode::Dialog(_)));
        // Ready: its release runs it.
        assert_eq!(event(&mut app, LEFT, run, later + ms(500)), Command::None);
        assert_eq!(
            event(&mut app, UP, run, later + ms(550)),
            Command::Spawn(scan)
        );
        // The quit dialog: its third button, once ready.
        let mut app = crate::app::tests::app("mquitclick");
        app.running = true;
        let t = Instant::now();
        app.now = t;
        key(&mut app, 'q');
        render(&mut app, 120, 30);
        let stop = spot(&app, &Hit::Button(2));
        assert_eq!(click(&mut app, stop, t), Command::None);
        assert!(matches!(app.mode, Mode::Dialog(_)));
        let when = ready(&mut app, 120, 30, t);
        assert_eq!(click(&mut app, stop, when), Command::CancelAndQuit);
    }

    /// Review SAFE-B-2: the second press of a slow double click on a menu
    /// item never presses the button of the dialog that item opened, even
    /// with the dialog armed and drawn under the pointer — until a second
    /// after it opened.
    #[test]
    fn a_slow_double_click_never_presses_the_dialog_it_opened() {
        let mut app = app("mslow");
        let t = Instant::now();
        app.select(Selection::Project);
        app.open_menu();
        render(&mut app, 120, 30);
        let Mode::Menu(m) = &app.mode else { panic!() };
        let detect = m
            .items
            .iter()
            .position(|i| i.label.starts_with("Find risky patterns"))
            .unwrap();
        click_on(&mut app, &Hit::MenuItem(detect), t);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.title.starts_with("Find risky patterns")));
        render(&mut app, 120, 30);
        app.arm(t + ms(30), false);
        app.arm(t + ms(350), false);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.armed));
        render(&mut app, 120, 30);
        let run = spot(&app, &Hit::Button(1));
        // Two refused clicks close together are no double click that could
        // swallow the next, allowed one (review PROC-B-2).
        for late in [450, 500, 700, 950, 1000] {
            assert_eq!(
                click(&mut app, run, t + ms(late)),
                Command::None,
                "at {late} ms"
            );
            assert!(matches!(app.mode, Mode::Dialog(_)));
        }
        render(&mut app, 120, 30);
        assert!(matches!(
            click(&mut app, run, t + CLICK_SETTLE + ms(100)),
            Command::Spawn(_)
        ));
    }

    /// Verification NEW-1: the same mechanism stopped a running command — a
    /// slow double click on "Cancel the running command" landed on the
    /// Cancel dialog's `[Stop it x]`. Every size the verifier swept, and a
    /// second press at any time within the settle time.
    #[test]
    fn a_slow_double_click_on_cancel_never_stops_the_command() {
        let mut app = app("mcancel");
        running(&mut app);
        attempt(&mut app, PROVENANCE);
        let t0 = Instant::now();
        for (i, (w, h)) in [(80, 24), (100, 25), (120, 30), (160, 41)]
            .into_iter()
            .enumerate()
        {
            let t = t0 + Duration::from_secs(10 * i as u64);
            app.mode = Mode::Normal;
            app.open_menu();
            render(&mut app, w, h);
            let Mode::Menu(m) = &app.mode else { panic!() };
            let cancel = m
                .items
                .iter()
                .position(|i| i.label.starts_with("Cancel the running"))
                .unwrap();
            let at = spot(&app, &Hit::MenuItem(cancel));
            click(&mut app, at, t);
            assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel));
            render(&mut app, w, h);
            app.arm(t + ms(30), false);
            app.arm(t + ms(340), false);
            render(&mut app, w, h);
            let stop = spot(&app, &Hit::Button(1));
            // Within the window of the click that opened it: swallowed; after
            // a pause, refused while it settles.
            for late in [380, 450, 950] {
                for spot in [at, stop] {
                    assert_eq!(
                        click(&mut app, spot, t + ms(late)),
                        Command::None,
                        "{w}x{h}"
                    );
                }
            }
            assert!(matches!(app.mode, Mode::Dialog(_)), "{w}x{h}");
        }
    }

    /// Reviews SAFE-B-1, SAFE-B-8: the activity row's buttons answer only in
    /// the panes. Under a dialog they do nothing (never its letter: `x` on
    /// an armed quit dialog is "Stop it and quit"); under a note they never
    /// type; under a menu they are outside it.
    #[test]
    fn activity_buttons_answer_only_in_the_panes() {
        let mut app = app("mactivity");
        let t = Instant::now();
        running(&mut app);
        app.now = t;
        key(&mut app, 'q');
        let when = ready(&mut app, 120, 30, t);
        assert_eq!(click_on(&mut app, &Hit::Activity("x"), when), Command::None);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit));
        app.mode = Mode::Normal;
        key(&mut app, 'x');
        let when = ready(&mut app, 120, 30, when);
        assert_eq!(click_on(&mut app, &Hit::Activity("x"), when), Command::None);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel));
        // A note being typed.
        app.mode = Mode::Note {
            input: "tighten".into(),
            unit: "u-lib".into(),
            attempt: PROVENANCE.into(),
        };
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Activity("c"), when + ms(1000));
        assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "tighten"));
        // A menu: outside it.
        app.mode = Mode::Normal;
        app.open_menu();
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Activity("c"), when + ms(2000));
        assert!(matches!(app.mode, Mode::Normal), "closed, no details");
        // The panes: the button's key.
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Activity("c"), when + ms(3000));
        assert!(matches!(app.mode, Mode::Details { .. }));
    }

    /// Review §R5, ENG-B-5, TEST-B-5: a button is clickable only where it is
    /// drawn whole — the dialog's and the activity row's — and a dialog's
    /// only on a frame big enough to show it.
    #[test]
    fn only_whole_buttons_on_a_usable_dialog_are_clickable() {
        let mut app = app("mclip");
        app.running = true;
        key(&mut app, 'q');
        // The narrowest frame that shows the third button whole.
        let whole = (40..=90)
            .find(|w| {
                render(&mut app, *w, 30);
                drawn(&app, &Hit::Button(2))
            })
            .unwrap();
        let buffer = render(&mut app, whole, 30);
        let (r, _) = app.hits.iter().find(|(_, h)| *h == Hit::Button(2)).unwrap();
        assert_eq!(under(&buffer, *r), "[ Stop it and quit  x ]");
        render(&mut app, whole - 1, 30);
        assert!(!drawn(&app, &Hit::Button(2)), "one column less cuts it");
        assert!(drawn(&app, &Hit::Button(1)));
        // Too small to show it: no button at all, armed or not.
        arm(&mut app);
        render(&mut app, 22, 7);
        assert!(!app.hits.iter().any(|(_, h)| matches!(h, Hit::Button(_))));
        let Mode::Dialog(c) = &mut app.mode else {
            panic!()
        };
        assert!(!c.dialog.usable);
        c.dialog.shown_armed = true;
        assert!(!c
            .dialog
            .press_button(1, Instant::now() + CLICK_SETTLE, Duration::ZERO));
        // The activity row's buttons, cut by a narrow frame.
        let mut app = crate::app::tests::app("mclip2");
        running(&mut app);
        for w in 16..40 {
            let buffer = render(&mut app, w, 12);
            for (r, h) in &app.hits {
                if let Hit::Activity(_) = h {
                    assert!(r.x + r.width <= w, "{h:?} past the frame at {w}");
                    assert!(under(&buffer, *r).ends_with(']'), "{h:?} cut at {w}");
                }
            }
        }
    }

    /// §7: a click outside a menu closes it (and does nothing else); inside
    /// it, on no item, nothing; on an item, what `Enter` on it does. A click
    /// outside a dialog, or on its words, does nothing; inside Help, the
    /// checks or the diff, nothing — outside, they close; a note is never
    /// closed by a click.
    #[test]
    fn outside_a_menu_closes_it_outside_a_dialog_nothing() {
        let mut app = app("moutside");
        let t = Instant::now();
        app.select(Selection::Unit("u-lib".into()));
        app.open_menu();
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Dialog, t);
        assert!(matches!(app.mode, Mode::Menu(_)), "inside the menu");
        click(&mut app, (0, 29), t + ms(500));
        assert!(matches!(app.mode, Mode::Menu(_)), "the hint bar's ↑↓");
        click(&mut app, (0, 0), t + ms(1000));
        assert!(matches!(app.mode, Mode::Normal));
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        // An item: as Enter on it (a greyed one says why, and stays).
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        assert!(app.reload(true));
        app.select(Selection::Project);
        app.open_menu();
        render(&mut app, 120, 30);
        let Mode::Menu(m) = &app.mode else { panic!() };
        let greyed = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
        let scan = m
            .items
            .iter()
            .position(|i| i.label == "Scan the project")
            .unwrap();
        click_on(&mut app, &Hit::MenuItem(greyed), t + ms(2000));
        assert!(matches!(&app.mode, Mode::Menu(m) if m.focus == greyed && m.footer.is_some()));
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::MenuItem(scan), t + ms(3000));
        assert!(
            matches!(&app.mode, Mode::Dialog(c) if c.title == "Scan the project?"),
            "{:?}",
            app.mode
        );
        render(&mut app, 120, 30);
        for at in [(0, 0), (119, 28), spot(&app, &Hit::Dialog)] {
            assert_eq!(click(&mut app, at, t + ms(4000)), Command::None);
            assert!(
                matches!(app.mode, Mode::Dialog(_)),
                "a click at {at:?} closed it"
            );
        }
        // Help: inside nothing, outside closes.
        app.mode = Mode::Help { scroll: 0 };
        render(&mut app, 120, 30);
        click(&mut app, (60, 15), t + ms(5000));
        assert!(matches!(app.mode, Mode::Help { .. }), "inside Help");
        click(&mut app, (0, 0), t + ms(6000));
        assert!(matches!(app.mode, Mode::Normal));
        // A note: never closed by a click.
        app.mode = Mode::Note {
            input: "keep".into(),
            unit: "u-lib".into(),
            attempt: PROVENANCE.into(),
        };
        render(&mut app, 120, 30);
        for at in [(0, 0), (60, 15)] {
            click(&mut app, at, t + ms(7000));
            assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "keep"));
        }
    }

    /// Review USE-B-7: a greyed item's "Why not" grows the menu downward —
    /// the items stay under the pointer.
    #[test]
    fn a_menu_footer_never_moves_its_items() {
        let mut app = app("mfooter");
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        assert!(app.reload(true));
        app.open_menu();
        render(&mut app, 100, 24);
        let items = |app: &App| -> Vec<(Rect, Hit)> {
            app.hits
                .iter()
                .filter(|(_, h)| matches!(h, Hit::MenuItem(_)))
                .cloned()
                .collect()
        };
        let before = items(&app);
        let Mode::Menu(m) = &app.mode else { panic!() };
        let greyed = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
        click_on(&mut app, &Hit::MenuItem(greyed), Instant::now());
        render(&mut app, 100, 24);
        assert!(matches!(&app.mode, Mode::Menu(m) if m.footer.is_some()));
        assert_eq!(items(&app), before);
    }

    /// §7: the wheel scrolls an open menu (clamped: it never wraps) or
    /// dialog (restarting its quiet time), else the pane under the pointer
    /// — the tree and a list without moving what is chosen, until the next
    /// key there; sideways over the View's code; one check a notch.
    #[test]
    fn the_wheel_scrolls_menus_dialogs_and_the_pane_under_it() {
        let mut app = app_of("targets/zopfli", "mwheel");
        app.expansion.set(&Selection::Dir("src".into()), true);
        app.rebuild_rows();
        let t = Instant::now();
        render(&mut app, 120, 16);
        let files = spot(&app, &Hit::Pane(Focus::Files));
        let before = app.selection.clone();
        assert!(
            app.rows.len() > app.layout.tree_page,
            "the tree must scroll"
        );
        event(&mut app, MouseEventKind::ScrollDown, files, t);
        assert_eq!(app.tree_offset, 3);
        assert_eq!(app.selection, before, "the wheel never selects");
        render(&mut app, 120, 16);
        assert_eq!(app.tree_offset, 3, "not snapped back to the selection");
        event(&mut app, MouseEventKind::ScrollUp, files, t);
        event(&mut app, MouseEventKind::ScrollUp, files, t);
        assert_eq!(app.tree_offset, 0, "clamped");
        event(&mut app, MouseEventKind::ScrollDown, files, t);
        // A key in the View, or the wheel in an overlay — with the focus in
        // the tree too — leaves it (review USE-B-13, ENG-B-4); a key in the
        // tree follows the selection.
        app.focus = Focus::View;
        crate::app::tests::code(&mut app, KeyCode::Down);
        key(&mut app, 'c');
        app.focus = Focus::Files;
        render(&mut app, 120, 16);
        let details = spot(&app, &Hit::Overlay);
        event(&mut app, MouseEventKind::ScrollDown, details, t);
        assert!(matches!(app.mode, Mode::Details { .. }));
        app.mode = Mode::Normal;
        render(&mut app, 120, 16);
        assert_eq!(app.tree_offset, 3, "still where the wheel left it");
        app.focus = Focus::Files;
        crate::app::tests::code(&mut app, KeyCode::Home);
        render(&mut app, 120, 16);
        assert_eq!(
            app.tree_offset, 0,
            "a key in the tree follows the selection again"
        );
        // A list: the chosen link stays chosen, and stays where wheeled.
        app.select(Selection::Dir("src/zopfli".into()));
        render(&mut app, 120, 16);
        click_on(&mut app, &Hit::Link(0), t + ms(1000));
        render(&mut app, 120, 16);
        let view = spot(&app, &Hit::Pane(Focus::View));
        event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
        event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
        render(&mut app, 120, 16);
        assert_eq!(app.link, Some(0), "still chosen");
        assert_eq!(app.scroll, 6, "not snapped back to the link");
        // A unit's View: its rows, and sideways, the focus kept.
        app.select(Selection::Unit(app.snapshot.units[0].unit.id.clone()));
        app.focus = Focus::Files;
        render(&mut app, 120, 16);
        let view = spot(&app, &Hit::Pane(Focus::View));
        event(&mut app, MouseEventKind::ScrollDown, view, t);
        assert_eq!(app.scroll, 3.min(app.layout.total_rows.saturating_sub(1)));
        assert!(app.code_cols > 16, "code wider than a notch");
        event(&mut app, MouseEventKind::ScrollRight, view, t);
        assert_eq!(app.hscroll, 8);
        event(&mut app, MouseEventKind::ScrollLeft, files, t);
        assert_eq!(app.hscroll, 8, "not over the View");
        assert_eq!(app.focus, Focus::Files);
        // A menu: one item a notch, never wrapping.
        app.open_menu();
        render(&mut app, 120, 16);
        let n = match &app.mode {
            Mode::Menu(m) => m.items.len(),
            _ => panic!(),
        };
        for _ in 0..n + 2 {
            event(&mut app, MouseEventKind::ScrollDown, files, t);
        }
        assert!(matches!(&app.mode, Mode::Menu(m) if m.focus == n - 1));
        event(&mut app, MouseEventKind::ScrollUp, (0, 0), t);
        assert!(matches!(&app.mode, Mode::Menu(m) if m.focus == n - 2));
        // The checks: one a notch.
        app.mode = Mode::Verdict {
            selected: 0,
            scroll: 0,
            follow: false,
        };
        event(&mut app, MouseEventKind::ScrollDown, (0, 0), t);
        assert!(matches!(app.mode, Mode::Verdict { selected: 1, .. }));
        // A dialog: it scrolls wherever the pointer is, and the wheel is
        // input — the quiet time restarts.
        app.mode = Mode::Normal;
        let p = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.ask(p);
        render(&mut app, 120, 16);
        event(&mut app, MouseEventKind::ScrollDown, (0, 0), t + ms(500));
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert_eq!(c.dialog.scroll, 3);
        assert_eq!(c.dialog.quiet_since, t + ms(500));
        assert!(!c.dialog.armed);
        // A note: the wheel does nothing.
        app.mode = Mode::Note {
            input: "n".into(),
            unit: "u".into(),
            attempt: "a".into(),
        };
        event(&mut app, MouseEventKind::ScrollDown, (0, 0), t);
        assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "n"));
    }

    /// Review TEST-B-3: every mouse event restarts an open dialog's quiet
    /// time through the loop's step — a release, a click outside, the
    /// sideways wheel, a right click.
    #[test]
    fn every_mouse_event_restarts_the_quiet_time() {
        let mut app = app("mquiet");
        let t = Instant::now();
        let p = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.ask(p);
        render(&mut app, 120, 30);
        for (i, kind) in [
            UP,
            LEFT,
            MouseEventKind::ScrollLeft,
            MouseEventKind::Down(MouseButton::Right),
        ]
        .into_iter()
        .enumerate()
        {
            let now = t + ms(100 * (i as u64 + 1));
            app.on_event(TermEvent::Mouse(mouse(kind, (0, 0))), now, Duration::ZERO);
            let Mode::Dialog(c) = &app.mode else { panic!() };
            assert_eq!(c.dialog.quiet_since, now, "{kind:?}");
        }
    }

    /// §7: hint-bar entries and the activity buttons do what their key does
    /// — Quit is asked first, running or not (review SAFE-B-4) — and a
    /// double click on one presses it once.
    #[test]
    fn hints_and_buttons_press_their_keys() {
        let mut app = app("mhints");
        let t = Instant::now();
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("?"), t);
        assert!(matches!(app.mode, Mode::Help { .. }));
        // A quick press anywhere right after the click that opened it is
        // part of that gesture — not a click outside Help.
        render(&mut app, 120, 30);
        click(&mut app, (0, 0), t + ms(150));
        assert!(matches!(app.mode, Mode::Help { .. }), "swallowed");
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("any other key"), t + ms(1000));
        assert!(matches!(app.mode, Mode::Normal), "Help closed");
        // Nothing running: Quit asks, and its Quit quits once ready.
        render(&mut app, 120, 30);
        app.now = t + ms(2000);
        assert_eq!(
            click_on(&mut app, &Hit::Hint("q"), t + ms(2000)),
            Command::None
        );
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.kind == Kind::QuitIdle));
        let when = ready(&mut app, 120, 30, t + ms(2020));
        assert_eq!(click_on(&mut app, &Hit::Button(1), when), Command::Quit);
        // Running: the quit dialog.
        app.mode = Mode::Normal;
        running(&mut app);
        render(&mut app, 120, 30);
        assert_eq!(
            click_on(&mut app, &Hit::Hint("q"), when + ms(1000)),
            Command::None
        );
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.kind == Kind::Quit));
        app.mode = Mode::Normal;
        render(&mut app, 120, 30);
        // `[Details c]`, double-clicked: open (a second `c` would close it).
        let details = spot(&app, &Hit::Activity("c"));
        // A triple click too (verification: a third press pressed it again).
        for i in 0..3 {
            click(&mut app, details, when + ms(3000 + 100 * i));
            render(&mut app, 120, 30);
            assert!(
                matches!(app.mode, Mode::Details { .. }),
                "{i}: {:?}",
                app.mode
            );
        }
        // `c/Esc close` closes them.
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("c/Esc"), when + ms(4000));
        assert!(matches!(app.mode, Mode::Normal));
        // `Enter actions`, double-clicked: the menu opens, and stays (the
        // second press never lands on its `Esc close`; review TEST-B-2).
        app.running = false;
        render(&mut app, 120, 30);
        let enter = spot(&app, &Hit::Hint("Enter"));
        click(&mut app, enter, when + ms(5000));
        render(&mut app, 120, 30);
        click(&mut app, enter, when + ms(5100));
        assert!(matches!(app.mode, Mode::Menu(_)), "{:?}", app.mode);
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("Esc"), when + ms(6000));
        assert!(matches!(app.mode, Mode::Normal));
        // Tab; ]f; ↑↓ says what moves.
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("Tab"), when + ms(7000));
        assert_eq!(app.focus, Focus::View);
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("↑↓"), when + ms(8000));
        assert!(app
            .notice
            .as_ref()
            .is_some_and(|n| n.text.contains("wheel")));
        app.select(Selection::Unit("u-lib".into()));
        app.focus = Focus::View;
        // Its code open below its summary.
        app.code_open = true;
        render(&mut app, 120, 12);
        let rows = app.layout.pair_rows.clone();
        click_on(&mut app, &Hit::Hint("]f"), when + ms(9000));
        assert_eq!(
            Some(app.scroll),
            rows.iter().copied().find(|r| *r > 0).or(Some(0))
        );
        // The checks' PgDn.
        app.mode = Mode::Verdict {
            selected: 0,
            scroll: 0,
            follow: false,
        };
        render(&mut app, 120, 12);
        click_on(&mut app, &Hit::Hint("PgDn"), when + ms(10000));
        assert!(matches!(app.mode, Mode::Verdict { scroll, .. } if scroll > 0));
    }

    /// §7, reviews USE-B-10, SAFE-B-5, SAFE-B-6: a drag — a press and a
    /// release outside what it pressed — says how to select text, unless
    /// the press itself said something; a key pressed and dragged off does
    /// nothing; Ctrl or Alt clicks are never an answer; mouse events outside
    /// the frame are ignored.
    #[test]
    fn a_drag_says_how_to_select_text_and_presses_nothing() {
        let mut app = app("mdrag");
        let t = Instant::now();
        render(&mut app, 120, 30);
        let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
        let said = |app: &App| app.notice.as_ref().map(|n| n.text.clone());
        click(&mut app, unit, t);
        assert_ne!(said(&app).as_deref(), Some(DRAG_HINT));
        // A slip of one cell: a click.
        event(&mut app, LEFT, unit, t + ms(1000));
        event(&mut app, UP, (unit.0 + 1, unit.1 + 1), t + ms(1100));
        assert_ne!(said(&app).as_deref(), Some(DRAG_HINT));
        // Two cells along the row, or across the View's code: a drag.
        event(&mut app, LEFT, unit, t + ms(2000));
        event(&mut app, UP, (unit.0 + 2, unit.1), t + ms(2100));
        assert_eq!(said(&app).as_deref(), Some(DRAG_HINT));
        app.notice = None;
        event(&mut app, LEFT, (60, 7), t + ms(2500));
        event(&mut app, UP, (80, 9), t + ms(2600));
        assert_eq!(said(&app).as_deref(), Some(DRAG_HINT));
        // A key's words, from its release on it, are never covered.
        render(&mut app, 120, 30);
        let arrows = spot(&app, &Hit::Hint("↑↓"));
        event(&mut app, LEFT, arrows, t + ms(2800));
        event(&mut app, UP, (arrows.0 + 1, arrows.1), t + ms(2810));
        assert!(said(&app).is_some_and(|w| w.contains("wheel")));
        // A key pressed and dragged off: not pressed.
        render(&mut app, 120, 30);
        let help = spot(&app, &Hit::Hint("?"));
        event(&mut app, LEFT, help, t + ms(3000));
        event(&mut app, UP, (help.0, help.1 - 5), t + ms(3100));
        assert!(matches!(app.mode, Mode::Normal));
        // Ctrl or Alt: ignored.
        for modifiers in [KeyModifiers::ALT, KeyModifiers::CONTROL] {
            let ev = MouseEvent {
                kind: LEFT,
                column: help.0,
                row: help.1,
                modifiers,
            };
            app.on_event(TermEvent::Mouse(ev), t + ms(4000), Duration::ZERO);
            event(&mut app, UP, help, t + ms(4050));
            assert!(matches!(app.mode, Mode::Normal), "{modifiers:?}");
        }
        // Outside the frame: ignored — a press outside never pairs with a
        // release inside.
        app.open_menu();
        render(&mut app, 120, 30);
        click(&mut app, (120, 5), t + ms(5000));
        click(&mut app, (5, 30), t + ms(6000));
        assert!(
            matches!(app.mode, Mode::Menu(_)),
            "outside the frame: ignored"
        );
        event(&mut app, LEFT, (40, 5), t + ms(7000));
        event(&mut app, UP, (130, 5), t + ms(7100));
        event(&mut app, UP, (40, 9), t + ms(7200));
        assert_ne!(said(&app).as_deref(), Some(DRAG_HINT));
    }

    /// Pass 1 of the 2026-10-18 critique, then §9.8: Help opens on one
    /// screen, the map; ↓ opens the rest, ↑ at its top goes back.
    #[test]
    fn help_opens_on_a_short_first_page() {
        let mut app = app("helppage");
        key(&mut app, '?');
        let screen = text(&render(&mut app, 120, 40));
        assert!(screen.contains("Where things are"), "{screen}");
        assert!(screen.contains("↓ more"), "{screen}");
        assert!(!screen.contains("Mouse:"), "the manual waits: {screen}");
        assert!(!screen.contains("a m e E r R x d v"), "{screen}");
        key(&mut app, 'j');
        let screen = text(&render(&mut app, 120, 60));
        assert!(screen.contains("Mouse: on"), "{screen}");
        assert!(screen.contains("a m e E r R x d v"), "{screen}");
        key(&mut app, 'k');
        let screen = text(&render(&mut app, 120, 40));
        assert!(
            screen.contains("Where things are"),
            "back on the first page: {screen}"
        );
    }

    /// Pass 1 of the 2026-10-18 critique: the project's View, a unit's View
    /// and the needs-attention list each say what to do next; the menus
    /// open on it; the root's counts are words; the details say what will
    /// appear before anything ran.
    #[test]
    fn every_view_says_its_next_step() {
        // u-lib's plan status says pending while its verdict is green: it
        // needs attention (the words of each cause: files.rs's tests).
        let mut app = app("nextviews");
        let plan = app.config.target.join("migration/plan.toml");
        let text_of = std::fs::read_to_string(&plan).unwrap();
        std::fs::write(
            &plan,
            text_of.replace("status = \"verified\"", "status = \"pending\""),
        )
        .unwrap();
        assert!(app.reload(true));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains(
                "Next: u-lib needs attention: its record and its last check disagree — Re-check \
                 with the judge — press Space"
            ),
            "{screen}"
        );
        assert!(
            screen
                .contains("· its one piece that can move is not in Rust yet · 1 needs attention "),
            "the title's counts in words: {screen}"
        );
        assert!(screen.contains("Needs attention:"), "{screen}");
        assert!(
            screen.contains("    its record and its last check disagree — Re-check with the judge"),
            "cause and action per item: {screen}"
        );
        // The project's menu: the jump to the unit first, with its reason.
        app.open_menu();
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert_eq!(m.items[0].label, "Open piece u-lib");
        assert_eq!(
            m.reason.as_deref(),
            Some("u-lib needs attention: its record and its last check disagree")
        );
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains(
                "↳ recommended: u-lib needs attention: its record and its last check disagree"
            ),
            "{screen}"
        );
        // The unit's View: one state word, its Next step; its menu opens on
        // Re-check with the judge.
        app.mode = Mode::Normal;
        app.select(Selection::Unit("u-lib".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen
                .contains("Next: Its record and its last check disagree — Re-check with the judge"),
            "{screen}"
        );
        assert!(!screen.contains("· status"), "one state word: {screen}");
        app.open_menu();
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert_eq!(m.items[0].label, "Re-check with the judge");
        assert_eq!(m.focus, 0);
        // The details before any command.
        app.mode = Mode::Details { scroll: 0 };
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains(NOTHING_RAN), "{screen}");
        assert!(!screen.contains("no command yet"), "{screen}");
    }

    /// Pass 2 of the 2026-10-18 critique, the tree: Units, Features and
    /// Speed come before the source folder, which starts folded once the
    /// project has units — so a 30-row terminal shows all three headings,
    /// at 80 columns and wider.
    #[test]
    fn thirty_rows_show_the_three_section_headings() {
        for width in [80, 150] {
            let mut app = app_of("targets/zopfli", &format!("heads{width}"));
            let buffer = render(&mut app, width, 30);
            let screen = text(&buffer);
            let tree: Vec<&str> = screen
                .lines()
                .map(|l| l.split("││").next().unwrap_or(l))
                .collect();
            let row = |needle: &str| {
                tree.iter()
                    .position(|l| l.contains(needle))
                    .unwrap_or_else(|| panic!("{needle} is not on screen at {width}×30:\n{screen}"))
            };
            let (units, features, speed, src) = (
                row("▾ Pieces (11)"),
                row("Features (7)"),
                row("Speed"),
                row("▸ src/"),
            );
            assert!(
                units < features && features < speed && speed < src,
                "{screen}"
            );
            // The units' rows, and the folder summing up their marks.
            assert!(screen.contains("◇ u-c"), "{screen}");
            // (At 80 columns a long count gives way to the name, as on
            // every row.)
            if width == 150 {
                // The pieces in it that can move, as the title counts.
                assert!(tree[src].contains("✓1/10"), "{screen}");
            }
            assert!(
                !screen.contains("cache.c"),
                "the folder is folded: {screen}"
            );
            if width == 80 {
                golden("first-80x30.txt", &app, &buffer);
            }
        }
        // A short terminal folds the features group first, never a heading.
        let mut app = app_of("targets/zopfli", "heads20");
        let screen = text(&render(&mut app, 80, 24));
        for needle in ["Pieces (11)", "▸ Features (7)", "Speed", "▸ src/"] {
            assert!(screen.contains(needle), "{needle}:\n{screen}");
        }
        // A jump to a file opens its folder; the needs-attention list jumps
        // to the unit's row (its one place).
        let mut app = app_of("targets/zopfli", "headsjump");
        app.select(Selection::File("src/zopfli/cache.c".into()));
        render(&mut app, 80, 30);
        assert!(app.cursor().is_some(), "the file's row is shown");
        assert!(app.expansion.is_open(&Selection::Dir("src".into())));
    }

    /// Pass 2, a unit's View: its state and Next step, then what it is in
    /// words — its functions and their sizes, its files, its Rust, which
    /// features run it, its attempts — and only then its code, under a
    /// folded heading that → or Enter opens.
    #[test]
    fn a_unit_that_needs_attention_has_one_state_and_the_tree_words_are_glossed() {
        // A verdict that came with the folder: adopted after it was made.
        harness_core::adopt::testing::adoption_file();
        let tmp = crate::testutil::TmpDir::new("one-state");
        let target = tmp.0.join("case");
        crate::testutil::copy(
            &crate::testutil::repo().join(crate::testutil::READ_SCALEFACTORS),
            &target,
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        harness_core::adopt::adopt(&target).unwrap();
        let target = target.canonicalize().unwrap();
        let mut app = crate::app::tests::app_of_path(&target);
        let id = app.snapshot.units[0].unit.id.clone();
        app.select(Selection::Unit(id.clone()));
        let screen = text(&render(&mut app, 160, 40));
        // One state, with its cause, first.
        assert!(
            screen.contains(&format!(
                "⚠ {id} needs attention: its last check was not made on this computer"
            )),
            "{screen}"
        );
        // The judge's words under it, as its last verdict — never beside
        // it as a second state.
        assert!(
            screen.contains(
                "The judge's last check: green, but not made on this computer · its Rust "
            ),
            "{screen}"
        );
        assert!(!screen.contains("· verdict green"), "{screen}");
        // One casing for the attempts' outcomes.
        assert!(!screen.contains("GREEN,"), "{screen}");
        // The tool's count says what is true (fix 5 of the newcomer walk):
        // in Rust, not checked here — not "none in Rust" beside "needs
        // attention".
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("1 in Rust — none checked on this computer yet"),
            "{screen}"
        );
        assert!(!screen.contains("1 needs attention"), "{screen}");
        assert_eq!(crate::explain::not_checked_here(&app), 1);
        app.select(Selection::Unit(id.clone()));
        // The crate and an attempt say what their tree words mean.
        app.select(Selection::Crate(id.clone()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("This is the piece's Rust in use now"),
            "{screen}"
        );
        let attempt = app.snapshot.units[0].attempts[0].record.clone();
        app.select(Selection::Attempt(id.clone(), attempt.id.clone()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains(&format!(
                "A try is one go at this piece's Rust; {}: {}.",
                attempt.outcome,
                outcome_gloss(&attempt.outcome)
            )),
            "{screen}"
        );
        assert_eq!(outcome_gloss("truncated"), crate::app::CUT_SHORT_WORDS);
    }

    /// Activity's how-to line is said only while the tree has the keys:
    /// "Ready." under a menu, a dialog or with the View focused.
    #[test]
    fn the_ready_line_says_the_trees_keys_only_in_the_tree() {
        let mut app = crate::app::tests::app("ready-line");
        let screen = text(&render(&mut app, 120, 30));
        assert!(row_with(&screen, "Ready").starts_with(&format!(" {READY_FIRST}")));
        app.open_menu();
        let screen = text(&render(&mut app, 120, 30));
        // A menu open: the line says what its highlighted item does (§9.8).
        let Mode::Menu(m) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        let line = menu_line(&m.items[m.focus]).expect("every item has a line");
        assert!(!screen.contains(READY_FIRST), "{screen}");
        assert!(
            row_with(&screen, &line).starts_with(&format!(" {line}")),
            "{screen}"
        );
        // With the View focused, the line says what the selected row is
        // (§9.5): the tree's how-to would not be true there.
        app.mode = Mode::Normal;
        crate::app::tests::code(&mut app, KeyCode::Tab);
        let screen = text(&render(&mut app, 120, 30));
        assert!(!screen.contains("Ready"), "{screen}");
        assert!(screen.contains(" harness-tui-ready-line-"), "{screen}");
    }

    /// The hint line (§9.5): the first screen's how-to until the first
    /// move; then what the selected row is, in the longest form that fits;
    /// a focused greyed menu item's reason; under a `Last:` line, the row
    /// below it.
    #[test]
    fn the_hint_line_says_what_the_selected_row_is() {
        let mut app = crate::app::tests::app("hint-line");
        let screen = text(&render(&mut app, 120, 30));
        assert!(screen.contains(READY_FIRST), "{screen}");
        crate::app::tests::code(&mut app, KeyCode::Down);
        let said = crate::explain::hint(&app, &app.selection);
        assert!(app.moved);
        let screen = text(&render(&mut app, 160, 30));
        assert_eq!(row_with(&screen, &said).trim(), said, "{screen}");
        assert!(!screen.contains(READY_FIRST), "{screen}");
        // The card of a unit's Rust, drawn like a dialog without buttons.
        app.select(Selection::Crate("u-lib".into()));
        crate::app::tests::key(&mut app, 'i');
        let buffer = render(&mut app, 120, 30);
        golden("explain-card.txt", &app, &buffer);
        assert!(text(&buffer).contains(" u-lib's Rust "));
        crate::app::tests::key(&mut app, 'i');
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 30));
        // The key bar and the help name `i`.
        assert!(screen.contains(" i what is this? "), "{screen}");
        app.mode = Mode::Help { scroll: 0 };
        let help = text(&render(&mut app, 160, 40));
        assert!(help.contains("i  what is this row"), "{help}");
        app.mode = Mode::Normal;
        // A narrow line takes a shorter form of the sentence, whole.
        app.select(Selection::Unit("u-lib".into()));
        let short = crate::explain::hint_in(&app, &app.selection, 79);
        assert!(short.chars().count() <= 79, "{short}");
        let screen = text(&render(&mut app, 80, 30));
        assert!(screen.contains(&format!(" {short}")), "{screen}");
        // A greyed item, focused in a menu: its reason, on the hint line.
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        assert!(app.reload(true));
        app.select(Selection::Project);
        app.open_menu();
        let Mode::Menu(m) = &mut app.mode else {
            panic!()
        };
        m.focus = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
        let it = m.items[m.focus].clone();
        let screen = text(&render(&mut app, 160, 30));
        // What it does, then why not (fix 18), or `label: why` when the
        // two rows cannot hold both.
        let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
        let why = it.greyed.clone().unwrap();
        let reason = format!("{}: {why}", it.label);
        assert!(
            flat.contains(&format!("Not now: {why}")) || flat.contains(&reason),
            "{screen}"
        );
        // Under a `Last:` line, the hint takes the row below it (a notice
        // goes first).
        app.mode = Mode::Normal;
        app.notice = None;
        app.last = Some("Re-check u-lib — GREEN — all 8 checks passed (41 s)".into());
        let screen = text(&render(&mut app, 160, 30));
        let said = crate::explain::hint(&app, &app.selection);
        let last = row_with(&screen, "Ready. Last: Re-check u-lib");
        let rows: Vec<&str> = screen.lines().collect();
        let at = rows.iter().position(|r| *r == last).unwrap();
        assert_eq!(rows[at + 1].trim(), said, "{screen}");
    }

    /// New files are listed with their own words; what to do is said once,
    /// under the list (finding 15 of the newcomer's ten minutes).
    #[test]
    fn the_scan_is_named_once_under_the_new_files() {
        let mut app = crate::app::tests::app("scan-once");
        for n in 0..3 {
            std::fs::write(
                app.config.target.join(format!("test_case/src/new{n}.c")),
                "int f(void) { return 0; }\n",
            )
            .unwrap();
        }
        assert!(app.reload(true));
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains("New (not scanned yet):"), "{screen}");
        // Once in the Next step, once under the list — never per file.
        assert_eq!(screen.matches("Scan the project").count(), 2, "{screen}");
        assert!(
            screen.contains("Scan the project to read them."),
            "{screen}"
        );
    }

    #[test]
    fn a_units_view_leads_with_its_summary_and_folds_its_code() {
        let mut app = app_of("targets/zopfli", "unitsum");
        app.select(Selection::Unit("u-cache".into()));
        let buffer = render(&mut app, 80, 30);
        golden("unit-80x30.txt", &app, &buffer);
        let screen = text(&buffer);
        let view: Vec<String> = screen
            .lines()
            .filter_map(|l| l.split("││").nth(1))
            .map(|l| l.trim_end_matches('│').trim_end().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(view[0], "Step 6 of 8: Test program", "{screen}");
        let view = &view[1..];
        assert_eq!(
            view.first().map(String::as_str),
            Some("◇ u-cache no test program"),
            "{screen}"
        );
        assert!(view[1].starts_with("Next: "), "{screen}");
        assert_eq!(
            view.last().map(String::as_str),
            Some(CODE_FOLDED),
            "{screen}"
        );
        for words in [
            "This piece",
            "  5 exported functions in 1 file — src/zopfli/cache.c",
            "Where it stands",
            "  No Rust yet",
            "  5 of your features run it",
            "  Tries: none yet",
            "Functions (5)  lines of C",
            "  ZopfliCacheToSublen   22",
            "ZopfliSublenToCache   32",
        ] {
            assert!(screen.contains(words), "{words}:\n{screen}");
        }
        assert!(
            !screen.contains("void ZopfliCacheToSublen"),
            "folded: {screen}"
        );
        // Enter in the View opens it (the heading is its one row to act on);
        // Files' → into the View does too. The heading says the way that
        // works from where the keys are: Tab, then Enter, as it promises.
        crate::app::tests::code(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, Focus::View);
        let screen = text(&render(&mut app, 80, 30));
        assert!(screen.contains(CODE_FOLDED_IN_VIEW), "{screen}");
        assert!(hints(&app).contains(&("Enter", "open the code")));
        crate::app::tests::code(&mut app, KeyCode::Enter);
        assert!(app.code_open && matches!(app.mode, Mode::Normal));
        let screen = text(&render(&mut app, 80, 30));
        assert!(screen.contains("▾ C source"), "{screen}");
        assert!(screen.contains("void ZopfliCacheToSublen"), "{screen}");
        // Open, Enter is the menu again; another unit starts folded.
        crate::app::tests::code(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Menu(_)));
        app.mode = Mode::Normal;
        app.focus = Focus::Files;
        app.select(Selection::Unit("u-hash".into()));
        assert!(!app.code_open);
        // Nothing under it (no Rust, no tries: no ▸, item 18): → goes
        // straight into its View, the code open.
        crate::app::tests::code(&mut app, KeyCode::Right);
        assert!(app.code_open && app.focus == Focus::View);
        // A file's View keeps its code: there is nothing else to say.
        app.select(Selection::File("src/zopfli/cache.h".into()));
        let screen = text(&render(&mut app, 80, 30));
        assert!(!screen.contains(CODE_FOLDED), "{screen}");
    }

    /// A piece's card says, one line each, what the build said against the
    /// scan: functions left out because this build does not compile them, or
    /// a build that names its functions differently, so nothing was left out.
    /// With neither, the card says nothing about it.
    #[test]
    fn a_units_summary_says_what_the_build_left_out() {
        let app = app_of("targets/zopfli", "unitbuilt");
        let summary = |unit: &UnitView| -> String {
            unit_summary(&app, unit, 300)
                .iter()
                .map(|l| {
                    l.spans
                        .iter()
                        .map(|s| s.content.as_ref())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut unit = app
            .snapshot
            .units
            .iter()
            .find(|u| u.unit.id == "u-cache")
            .expect("u-cache")
            .clone();
        let plain = summary(&unit);
        assert!(!plain.contains("Left out:"), "{plain}");
        assert!(
            !plain.contains("names its functions differently"),
            "{plain}"
        );

        unit.unit.not_built = vec!["ZopfliOld".into(), "ZopfliOlder".into()];
        let left_out = summary(&unit);
        assert!(
            left_out.contains(
                "Left out: 2 functions in the source that this build does not compile — ZopfliOld, ZopfliOlder"
            ),
            "{left_out}"
        );
        assert!(
            !left_out.contains("names its functions differently"),
            "{left_out}"
        );

        unit.unit.not_built.clear();
        unit.unit.build_only = vec!["zopfli_renamed".into()];
        let renamed = summary(&unit);
        assert!(
            renamed.contains(
                "The build names its functions differently from the source (1 name the scan does not know) — nothing was left out"
            ),
            "{renamed}"
        );
        assert!(!renamed.contains("Left out:"), "{renamed}");
        assert!(!plain.contains("Built under other names"), "{plain}");

        // A rename the plan step made certain: one row in words.
        unit.unit.build_only.clear();
        let all: Vec<(String, String)> = unit
            .unit
            .symbols
            .iter()
            .map(|s| (s.clone(), format!("LZ4_{s}")))
            .collect();
        let first = all[0].0.clone();
        unit.unit.link_names = all.into_iter().collect();
        let built = summary(&unit);
        assert!(
            built.contains(&format!(
                "Built under other names: LZ4_ in front of each ({first} is LZ4_{first})"
            )),
            "{built}"
        );
        assert!(
            !built.contains("names its functions differently"),
            "{built}"
        );
        unit.unit.link_names = [(first.clone(), format!("NS_{first}"))]
            .into_iter()
            .collect();
        if unit.unit.symbols.len() > 1 {
            assert!(
                summary(&unit).contains(&format!(
                    "Built under other names: NS_ in front of 1 of them ({first} is NS_{first})"
                )),
                "{}",
                summary(&unit)
            );
        }
    }

    /// A piece whose C opens files says so under This piece, and under
    /// Where it stands what its test program does with files; a piece that
    /// stays C says why, in the refusal's own words, and nothing of files
    /// (DECISIONS 2026-11-28). Without either, the card says nothing of it.
    #[test]
    fn a_file_piece_and_a_piece_that_stays_c_say_so_on_the_card() {
        let app = app_of("targets/zopfli", "filecard");
        let mut unit = app
            .snapshot
            .units
            .iter()
            .find(|u| u.unit.id == "u-cache")
            .expect("u-cache")
            .clone();
        use crate::model::DriverState;
        let opens = "Reads and writes files — its Rust may too, as its C does";
        let (old, new) = (TEST_PROGRAM_NO_FILES, TEST_PROGRAM_FILES);
        let plain = summary_text(&app, &unit, 300).join("\n");
        assert!(
            !plain.contains(opens) && !plain.contains(old) && !plain.contains(new),
            "{plain}"
        );

        // A file piece with no test program yet: the file line, no line
        // about a test program it does not have.
        unit.file_grant = true;
        unit.driver = DriverState::None;
        let none = summary_text(&app, &unit, 300).join("\n");
        assert!(
            none.contains(opens) && !none.contains(old) && !none.contains(new),
            "{none}"
        );

        // With a test program made before test programs could open files.
        unit.driver = DriverState::Validated;
        let lines = summary_text(&app, &unit, 300);
        let at = |needle: &str| lines.iter().position(|l| l.contains(needle));
        let (piece, stands) = (at("This piece").unwrap(), at("Where it stands").unwrap());
        let opens_at = at(opens).expect("the file line");
        let checked_at = at(old).expect("the check line");
        assert!(piece < opens_at && opens_at < stands, "{lines:?}");
        assert!(stands < checked_at, "{lines:?}");
        assert!(at(new).is_none(), "{lines:?}");

        // With one whose check compared the files its runs left.
        unit.test_program_files = true;
        let with = summary_text(&app, &unit, 300).join("\n");
        assert!(with.contains(new) && !with.contains(old), "{with}");
        let checked = new;

        let why = "u-cache stays in C for now: its C starts or signals other programs \
                   (popen), which the harness cannot yet move — nothing else is affected";
        unit.cannot_move = Some(why.into());
        let stays = summary_text(&app, &unit, 300).join("\n");
        assert!(stays.contains(why), "{stays}");
        assert!(
            !stays.contains(opens) && !stays.contains(checked),
            "{stays}"
        );
    }

    /// A piece whose Rust in use holds tables the harness copied from its
    /// C says so in one line under Where it stands, drawn at 80 columns:
    /// how many, and how many values, thousands separated; one table in the
    /// singular. A piece without them says nothing of tables.
    #[test]
    fn a_piece_with_copied_tables_says_so_where_it_stands() {
        let mut app = app_of("targets/zopfli", "tablescard");
        let id = app.snapshot.units[0].unit.id.clone();
        app.select(Selection::Unit(id));
        app.focus = Focus::View;
        let plain = text(&render(&mut app, 80, 60));
        assert!(!plain.contains("Tables:"), "{plain}");

        app.snapshot.units[0].tables = Some(crate::model::TablesInUse {
            tables: 2,
            values: 22_345,
        });
        // The View's column of each row (right of the tree's border), its
        // wrapped rows read as one text.
        let view_text = |screen: &str| -> String {
            screen
                .lines()
                .filter_map(|r| r.rsplit_once("││").map(|(_, v)| v))
                .map(|v| v.trim_end_matches('│').trim())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let screen = text(&render(&mut app, 80, 60));
        let view = view_text(&screen);
        let line = view
            .find("Tables: 2 copied from the C by the harness (22,345 values)")
            .unwrap_or_else(|| panic!("{screen}"));
        let stands = view.find("Where it stands").expect("the heading");
        let tries = view.find("Tries:").expect("the tries line");
        assert!(stands < line && line < tries, "{screen}");
        assert!(!screen.contains("tables.rs"), "{screen}");
        assert!(screen.lines().all(|r| r.chars().count() <= 80));

        app.snapshot.units[0].tables = Some(crate::model::TablesInUse {
            tables: 1,
            values: 520,
        });
        let screen = text(&render(&mut app, 80, 60));
        assert!(
            view_text(&screen)
                .contains("Tables: 1 table copied from the C by the harness (520 values)"),
            "{screen}"
        );
    }

    /// The count is read from the harness's own file, as it writes it.
    #[test]
    fn the_tables_count_is_read_from_the_crates_file() {
        // The shape of harness-scan's `tables_rs` (format 1), cut short.
        let file = "// RuHarness tables, format 1. Copied from this piece's C by the harness, \
                    value for value.\n// Not written by a model and not for editing: the \
                    harness writes this file itself.\n#![allow(dead_code)]\n\n\
                    /// C: `static const unsigned char a[600]` (src/t.c:1)\n\
                    pub(crate) static A: [u8; 600] = [\n    0, 1,\n];\n\n\
                    /// C: `static const int b[601]` (src/t.c:2)\n\
                    pub(crate) static B: [i32; 601] = [\n    0x0, -1,\n];\n";
        let dir = std::env::temp_dir().join(format!(
            "harness-tui-tables-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        assert_eq!(crate::model::tables_in(&dir), None);
        std::fs::write(dir.join("src/tables.rs"), file).unwrap();
        assert_eq!(
            crate::model::tables_in(&dir),
            Some(crate::model::TablesInUse {
                tables: 2,
                values: 1201
            })
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(with_commas(0), "0");
        assert_eq!(with_commas(999), "999");
        assert_eq!(with_commas(1000), "1,000");
        assert_eq!(with_commas(1_234_567), "1,234,567");
    }

    /// A summary's lines as plain text, one string per line.
    fn summary_text(app: &App, unit: &UnitView, width: usize) -> Vec<String> {
        unit_summary(app, unit, width)
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect()
    }

    /// The groups' headings in a summary, in order; and every heading
    /// after the lead stands under exactly one blank line, with its rows
    /// indented two (or the checks' own strip), never two blanks running.
    fn summary_groups(lines: &[String]) -> Vec<String> {
        let headings = [
            "This piece",
            "Where it stands",
            "Checks",
            "Functions (",
            "Shared variables (",
            "Helpers (",
        ];
        let mut found = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if headings.iter().any(|h| line.starts_with(h)) {
                assert!(i >= 1 && lines[i - 1].is_empty(), "{i}: {lines:#?}");
                assert!(i < 2 || !lines[i - 2].is_empty(), "{i}: {lines:#?}");
                assert!(
                    lines
                        .get(i + 1)
                        .is_some_and(|l| l.starts_with("  ") || line.starts_with("Checks")),
                    "{i}: {lines:#?}"
                );
                found.push(line.clone());
            }
        }
        assert!(
            !lines.windows(2).any(|w| w[0].is_empty() && w[1].is_empty()),
            "{lines:#?}"
        );
        assert_eq!(lines.last().map(String::as_str), Some(""), "{lines:#?}");
        found
    }

    /// A piece's card is groups under titles, in order — This piece, Where
    /// it stands, Functions — and without a verdict no Checks group.
    #[test]
    fn a_units_summary_comes_in_groups() {
        let mut app = app_of("targets/zopfli", "unitgroups");
        app.select(Selection::Unit("u-cache".into()));
        let unit = app
            .snapshot
            .units
            .iter()
            .find(|u| u.unit.id == "u-cache")
            .expect("u-cache")
            .clone();
        assert!(app.shown_verdict().is_none());
        let lines = summary_text(&app, &unit, 80);
        assert_eq!(
            summary_groups(&lines),
            ["This piece", "Where it stands", "Functions (5)  lines of C"],
            "{lines:#?}"
        );
        // The lead, unchanged, is first; then its blank, then This piece.
        let lead: Vec<String> = unit_lead(&app, &unit, 80)
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(lead[0].starts_with("◇ u-cache"), "{lead:#?}");
        assert!(lead.iter().any(|l| l.starts_with("Next: ")), "{lead:#?}");
        assert_eq!(lines[..lead.len()], lead[..], "{lines:#?}");
        let piece = lines.iter().position(|l| l == "This piece").unwrap();
        assert_eq!(piece, lead.len() + 1, "{lines:#?}");
        assert_eq!(
            lines[piece + 1],
            "  5 exported functions in 1 file — src/zopfli/cache.c"
        );
        // The names left the first row: they are under Functions only.
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.contains("ZopfliInitCache"))
                .count(),
            1,
            "{lines:#?}"
        );
    }

    /// With a verdict, its checks are a group of their own between Where it
    /// stands and Functions.
    #[test]
    fn a_checked_units_summary_has_its_checks_group() {
        let mut app = app("unitchecks");
        app.select(Selection::Unit("u-lib".into()));
        assert!(app.shown_verdict().is_some());
        let unit = app
            .snapshot
            .units
            .iter()
            .find(|u| u.unit.id == "u-lib")
            .expect("u-lib")
            .clone();
        let lines = summary_text(&app, &unit, 80);
        let groups = summary_groups(&lines);
        assert_eq!(groups.len(), 4, "{lines:#?}");
        assert_eq!(groups[..2], ["This piece", "Where it stands"], "{lines:#?}");
        assert!(groups[2].starts_with("Checks"), "{lines:#?}");
        assert_eq!(groups[3], "Functions (1)  lines of C", "{lines:#?}");
    }

    /// A piece with no exported functions has no Functions group (and no
    /// sizes, its pairs unread: no "lines of C" either).
    #[test]
    fn a_units_summary_without_functions_has_no_functions_group() {
        let app = app_of("targets/zopfli", "unitnofns");
        let mut unit = app
            .snapshot
            .units
            .iter()
            .find(|u| u.unit.id == "u-cache")
            .expect("u-cache")
            .clone();
        let lines = summary_text(&app, &unit, 80);
        assert!(
            summary_groups(&lines).contains(&"Functions (5)".to_string()),
            "unread pairs: names, no sizes: {lines:#?}"
        );
        unit.unit.symbols.clear();
        let lines = summary_text(&app, &unit, 80);
        assert_eq!(
            summary_groups(&lines),
            ["This piece", "Where it stands"],
            "{lines:#?}"
        );
        assert!(
            lines.contains(&"  0 exported functions in 1 file — src/zopfli/cache.c".to_string()),
            "{lines:#?}"
        );
    }

    /// The column layout: read down each column, every cell as wide as the
    /// widest, counts right-aligned in the label role (a 0 leaves its place
    /// empty), three spaces between columns, one column when narrow, a cell
    /// wider than the pane clipped; nothing for nothing.
    #[test]
    fn the_names_are_laid_out_in_columns() {
        let rows = |lines: &[Line<'static>]| -> Vec<String> {
            lines
                .iter()
                .map(|l| {
                    l.spans
                        .iter()
                        .map(|s| s.content.as_ref())
                        .collect::<String>()
                })
                .collect()
        };
        assert!(columns(&[], 80).is_empty());
        // Sized: five cells, room for two columns (11 + 3 + 11 = 25 of 28).
        let sized = [
            ("alpha", Some(22)),
            ("b", Some(5)),
            ("gamma", Some(19)),
            ("d", Some(0)),
            ("epsilon", Some(132)),
        ];
        let lines = columns(&sized, 30);
        assert_eq!(
            rows(&lines),
            [
                "  alpha    22   d",
                "  b         5   epsilon 132",
                "  gamma    19",
            ]
        );
        // The counts in the label role, the names and padding plain.
        for line in &lines {
            for span in &line.spans {
                let is_count =
                    span.content.chars().all(|c| c.is_ascii_digit()) && !span.content.is_empty();
                let want = if is_count {
                    label_role()
                } else {
                    Style::default()
                };
                assert_eq!(span.style, want, "{span:?}");
            }
        }
        assert_eq!(lines[1].spans.len(), 6, "{:?}", lines[1]);
        // Unsized, uniform cells: one row of three.
        let three = [("a", None), ("bbb", None), ("cc", None)];
        assert_eq!(rows(&columns(&three, 20)), ["  a     bbb   cc"]);
        // Narrow: one column, still in order.
        assert_eq!(rows(&columns(&three, 6)), ["  a", "  bbb", "  cc"]);
        // Wider than the pane: clipped, never wrapped.
        assert_eq!(rows(&columns(&[("abcdefghij", None)], 6)), ["  abcd"]);
        assert_eq!(rows(&columns(&sized, 6)).len(), 5);
        for row in rows(&columns(&sized, 6)) {
            assert!(width_of(&row) <= 6, "{row:?}");
        }
    }

    /// A piece whose test program the model, asked about today's C,
    /// answered none can check stays C: its
    /// row, its short word, its card, its Next line, its menu (Make the
    /// test program still offered, Migrate greyed saying why); not counted
    /// among the pieces that can move, never the tool's next step, and the
    /// tool reads as done once every other piece is in Rust. Asked about
    /// other C, or with a test program written since, it is an ordinary
    /// piece again.
    #[test]
    fn a_piece_no_test_program_can_check_stays_c() {
        use crate::app::asks::tests::{test_program_blocked, write_test_program};
        let mut app = app_of("targets/zopfli", "no-test-possible");
        app.chat_on = true;
        app.chat.bins = Ok(crate::chat::runtime::Binaries {
            claude: "/bin/sh".into(),
            mcp: "/bin/sh".into(),
        });
        test_program_blocked(&mut app, "u-cache", None);
        let i = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == "u-cache")
            .unwrap();
        let state = app.files.units[i].state.clone();
        assert_eq!(state, UnitState::NoTestPossible);
        assert_eq!(state.glyph(), "·");
        assert_eq!(state.word(), "stays C (no test found)");
        assert_eq!(state.short_word(), "stays C");
        let sel = Selection::Unit("u-cache".into());
        app.select(sel.clone());
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("· u-cache stays C (no test found)"),
            "{screen}"
        );
        // Nothing to do on it: the line is the tool's step (§9.8); why it
        // stays C is the line above.
        assert!(
            screen.contains("Next: Run the plan — 8 pieces, one after another — press Space"),
            "{screen}"
        );
        let card = crate::explain::explain(&app, &sel).card;
        assert_eq!(
            card[1],
            "Now: it stays in C — asked for its test program, the model answered that none can \
             check this piece.",
            "{card:#?}"
        );
        assert_eq!(
            card[2], "Nothing else is affected: the program runs it in C as before.",
            "{card:#?}"
        );
        assert!(
            card[3].starts_with("To ask again: Make the test program"),
            "{card:#?}"
        );
        // With the model's recorded reason read, the card gives it, in the
        // model's words, before what follows from it.
        app.snapshot.units[i].no_test_reason = Some("it prints only speeds".into());
        let card = crate::explain::explain(&app, &sel).card;
        assert_eq!(
            card[2], "The model's reason: it prints only speeds",
            "{card:#?}"
        );
        assert_eq!(
            card[3], "Nothing else is affected: the program runs it in C as before.",
            "{card:#?}"
        );
        app.snapshot.units[i].no_test_reason = None;
        app.open_menu();
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        let make = m
            .items
            .iter()
            .find(|i| i.label == "Make the test program — ask in chat")
            .expect("Make the test program listed");
        assert_eq!(make.greyed, None);
        let migrate = m
            .items
            .iter()
            .find(|i| i.label == "Migrate — ask in chat")
            .expect("Migrate listed");
        assert_eq!(
            migrate.greyed.as_deref(),
            Some("it stays in C: no test program can check it")
        );
        app.mode = Mode::Normal;
        // Two stay C (main's piece and this one): 9 can move, 1 done.
        assert_eq!(crate::explain::piece_counts(&app), (9, 1, 2));
        // With the chat on, the plan run takes the 8 others (never it);
        // by hand, the count says the same.
        let chat = app.chat_on;
        app.chat_on = true;
        let next = app.next_step().expect("a Next step");
        assert_eq!(next.text, "Run the plan — 8 pieces, one after another");
        app.chat_on = false;
        let next = app.next_step().expect("a Next step");
        assert!(!next.text.contains("u-cache"), "{}", next.text);
        assert!(next.text.ends_with("(1 of 9 in Rust)"), "{}", next.text);
        app.chat_on = chat;
        // Every other piece in Rust: done as far as this version goes.
        for info in app.files.units.iter_mut() {
            if !info.state.stays_c() {
                info.state = UnitState::Migrated(crate::files::Origin::Pipeline);
            }
        }
        app.speed.group = crate::speed::Group::NotYetRun;
        let next = app.next_step().expect("a Next step");
        assert!(!next.text.contains("u-cache"), "{}", next.text);
        // Only the finish: the check on real inputs, never features or
        // speed (the cold walk of 2026-12-15).
        assert!(
            next.text == "Done as far as this version goes — 2 pieces stay C"
                || next.text == crate::inputs::CHECK_NEXT,
            "{}",
            next.text
        );
        // Asked about other C: an ordinary piece.
        let mut other = app_of("targets/zopfli", "no-test-other-c");
        test_program_blocked(&mut other, "u-cache", Some("blake3:other"));
        assert_eq!(other.files.units[i].state, UnitState::NoTestProgram);
        // A test program written since: an ordinary piece again.
        write_test_program(&mut app, "u-cache");
        assert_eq!(app.files.units[i].state, UnitState::TestProgramStale);
    }

    /// A piece handed a stream whose test program was checked before test
    /// programs could make streams, drawn at 80 columns: its row and card
    /// say its test program is out of date, and its Next step makes it
    /// again — also once a try at its Rust was made with the old one.
    #[test]
    fn a_stream_pieces_old_test_program_reads_out_of_date_at_80_columns() {
        let mut app = app_of("targets/zopfli", "stream-old-80");
        app.chat_on = true;
        app.chat.bins = Ok(crate::chat::runtime::Binaries {
            claude: "/bin/sh".into(),
            mcp: "/bin/sh".into(),
        });
        crate::app::asks::tests::stream_piece_with_old_test_program(&mut app, "u-cache");
        app.select(Selection::Unit("u-cache".into()));
        // At 80 columns: the card's title and state line say it, the Next
        // line (its last words wrapped) leads to the test program, and the
        // status line under the panes says it too. The Files pane has no
        // room for the row's word beside the name.
        let screen = text(&render(&mut app, 80, 30));
        for words in [
            "u-cache · test program out of date",
            "◇ u-cache test program out of date",
            "Step 6 of 8: Test program",
            "Next: Make the test program again — ask in chat —",
            "u-cache: one piece of the program; test program out of date.",
        ] {
            assert!(screen.contains(words), "{words}: {screen}");
        }
        assert!(!screen.contains("Migrate"), "{screen}");
        // Wider, the row's whole word.
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("◇ u-cache test program out of date "),
            "{screen}"
        );
        // A try at its Rust made with the old test program: still its test
        // program first, never Migrate (which the chat would refuse).
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        let dir = harness_core::attempts::attempt_dir(&ledger, "u-cache", "a-0123456789ab");
        std::fs::create_dir_all(&dir).unwrap();
        let mut r = crate::app::asks::tests::finished_rust_try("u-cache", "a-0123456789ab");
        r.outcome = "red".into();
        r.store(&dir).unwrap();
        app.reload(true);
        let i = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == "u-cache")
            .unwrap();
        assert_eq!(app.files.units[i].state, UnitState::RustTried);
        let screen = text(&render(&mut app, 80, 30));
        assert!(
            screen.contains("Next: Make the test program again — ask in chat —"),
            "{screen}"
        );
        assert!(screen.contains("◐ u-cache Rust tried"), "{screen}");
        assert!(!screen.contains("migrate it again"), "{screen}");
        // Accepted once, then red on a re-check (the check refuses its old
        // test program): its test program first too.
        app.files.units[i].state = UnitState::Failing;
        let screen = text(&render(&mut app, 80, 30));
        assert!(
            screen.contains("Next: Make the test program again — ask in chat —"),
            "{screen}"
        );
        assert!(!screen.contains("migrate it again"), "{screen}");
    }

    /// A unit with no test program says "No Rust yet" and leads to its test
    /// program (§9.4): its Next step, its menu's first item, Migrate greyed
    /// saying why; the project's Next step opens it. Once it has one, the
    /// Next step is its Rust.
    #[test]
    fn a_unit_with_no_test_program_leads_to_it() {
        let mut app = app_of("targets/zopfli", "planned-next");
        app.chat_on = true;
        app.chat.bins = Ok(crate::chat::runtime::Binaries {
            claude: "/bin/sh".into(),
            mcp: "/bin/sh".into(),
        });
        app.select(Selection::Unit("u-cache".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains("◇ u-cache no test program "), "{screen}");
        assert!(screen.contains("No Rust yet"), "{screen}");
        assert!(
            screen.contains("Next: Make the test program — ask in chat — press Space"),
            "{screen}"
        );
        app.open_menu();
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert_eq!(m.items[0].label, "Make the test program — ask in chat");
        assert_eq!(m.items[0].greyed, None);
        let migrate = m
            .items
            .iter()
            .find(|i| i.label == "Migrate — ask in chat")
            .expect("Migrate listed");
        assert_eq!(
            migrate.greyed.as_deref(),
            Some("it has no test program yet — Make the test program first")
        );
        app.mode = Mode::Normal;
        // With the chat on, the tool row offers the plan run; the piece by
        // hand with it off (docs/RUN-THE-PLAN-DESIGN.md).
        let next = app.next_step().expect("a Next step");
        assert_eq!(next.text, "Run the plan — 10 pieces, one after another");
        app.chat_on = false;
        let next = app.next_step().expect("a Next step");
        assert_eq!(
            next.text, "Open u-cache, the next piece to move (1 of 10 in Rust)",
            "{}",
            next.text
        );
        assert_eq!(
            next.action,
            Some(crate::menu::Action::OpenUnit("u-cache".into()))
        );
        app.chat_on = true;
        crate::app::asks::tests::give_test_program(&mut app, "u-cache");
        app.select(Selection::Unit("u-cache".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains("◈ u-cache test program ready "), "{screen}");
        assert!(
            screen.contains("Next: No Rust yet — ask the chat to migrate it"),
            "{screen}"
        );
        assert!(!screen.contains("No crate yet"), "{screen}");
        assert!(!screen.contains("no crate"), "{screen}");
        // Its code opens with no Rust column beside it: the C alone.
        app.code_open = true;
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("C  ZopfliCacheToSublen (cache.c:87)"),
            "{screen}"
        );
        assert!(!screen.contains("│ no Rust yet"), "{screen}");
        assert!(!screen.contains("⇄"), "{screen}");
        assert!(!screen.contains(" │ ~"), "{screen}");
        app.chat_on = false;
        let next = app.next_step().expect("a Next step");
        assert_eq!(
            next.text,
            "Migrate u-cache, the next piece to move (1 of 10 in Rust) — the chat writes its Rust"
        );
        app.chat_on = true;
        assert_eq!(next.action, Some(crate::menu::Action::Migrate));
        // A unit that calls other units moves like any other
        // (docs/BEYOND-LEAVES-DESIGN.md §5): its stage words, its test
        // program recommended, nothing greyed for what it calls.
        app.select(Selection::Unit("u-lz77".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains("◇ u-lz77 no test program "), "{screen}");
        assert!(!screen.contains("u-lz77 stays C"), "{screen}");
        app.open_menu();
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert_eq!(m.items[0].label, "Make the test program — ask in chat");
        assert_eq!(m.items[0].greyed, None);
        app.mode = Mode::Normal;
        // The piece holding main moves last: said, and nothing recommended
        // in its menu while other pieces are still C.
        app.select(Selection::Unit("u-zopfli_bin".into()));
        let screen = text(&render(&mut app, 160, 40));
        // Said plainly (fix 22 of the newcomer walk).
        let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(
                "It holds the program's start: it moves last, when every other piece is in Rust."
            ),
            "{screen}"
        );
        assert!(
            screen.contains("· u-zopfli_bin moves last (the program's start)"),
            "{screen}"
        );
        app.open_menu();
        let Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert!(m.reason.is_none());
        for (label, why) in [
            (
                "Make the test program — ask in chat",
                crate::files::NO_TEST_PROGRAM_FOR_START,
            ),
            (
                "Migrate — ask in chat",
                "it moves last: 9 pieces are still C",
            ),
        ] {
            let it = m.items.iter().find(|i| i.label == label).expect(label);
            assert_eq!(it.greyed.as_deref(), Some(why), "{label}");
        }
    }

    /// §7: Help's "Mouse on/off" (a key, `m`, and a click on its line);
    /// with the mouse off every mouse event is ignored.
    #[test]
    fn help_turns_the_mouse_off_and_on() {
        let mut app = app("mtoggle");
        let t = Instant::now();
        key(&mut app, '?');
        key(&mut app, 'j'); // past the first page
        let screen = text(&render(&mut app, 120, 30));
        assert!(
            screen.contains("Mouse: on — click here, or press m, to turn it off"),
            "{screen}"
        );
        let (r, _) = app
            .hits
            .iter()
            .rev()
            .find(|(_, h)| *h == Hit::Hint("m"))
            .unwrap();
        let toggle = (r.x + 2, r.y);
        click(&mut app, toggle, t);
        assert!(!app.mouse);
        assert!(matches!(app.mode, Mode::Help { .. }), "Help stays open");
        render(&mut app, 120, 30);
        click(&mut app, toggle, t + ms(1000));
        assert!(!app.mouse, "a click with the mouse off is ignored");
        assert!(text(&render(&mut app, 120, 30)).contains("Mouse: off — press m to turn it on"));
        key(&mut app, 'm');
        assert!(app.mouse);
        key(&mut app, 'm');
        key(&mut app, 'z');
        assert!(matches!(app.mode, Mode::Normal));
        render(&mut app, 120, 30);
        let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
        click(&mut app, unit, t + ms(2000));
        assert_eq!(app.selection, Selection::Project, "the mouse is off");
    }

    /// The details sit over the lower half: the tree above answers clicks
    /// and the wheel as without them; the wheel over them scrolls them.
    /// Below 80 columns they leave the activity rows and the hint bar, so a
    /// click closes them (review USE-B-4).
    #[test]
    fn the_details_leave_the_panes_above_them_alive() {
        let mut app = app("mdetails");
        let t = Instant::now();
        running(&mut app);
        key(&mut app, 'c');
        render(&mut app, 120, 30);
        let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
        let over = spot(&app, &Hit::Overlay);
        click(&mut app, over, t);
        assert_eq!(app.selection, Selection::Project, "a click on the details");
        click(&mut app, unit, t + ms(1000));
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        assert!(matches!(app.mode, Mode::Details { .. }));
        app.mode = Mode::Details { scroll: 0 };
        event(&mut app, MouseEventKind::ScrollDown, over, t + ms(2000));
        assert!(
            matches!(app.mode, Mode::Details { scroll: 3 }),
            "{:?}",
            app.mode
        );
        // Below 80 columns.
        let buffer = render(&mut app, 70, 24);
        assert!(text(&buffer)
            .lines()
            .last()
            .unwrap()
            .contains("c/Esc close"));
        click_on(&mut app, &Hit::Hint("c/Esc"), t + ms(3000));
        assert!(matches!(app.mode, Mode::Normal));
    }

    /// Review PROC-B-5, TEST-B-4: an event may have waited in the queue
    /// since the last poll that saw it empty — a poll that found nothing,
    /// or had to wait for its event; never since one that returned at once.
    #[test]
    fn the_queue_clock_bounds_how_long_input_waited() {
        let t = Instant::now();
        let mut q = QueueClock::new(t);
        q.polled(t, true, false, t + ms(60));
        assert_eq!(q.late(t + ms(70)), ms(10));
        // Input already queued (the zero poll found it): it may have waited
        // since the last empty poll — a stall included — however long the
        // poll that returned it took (review N2-3: a slow poll proves
        // nothing).
        q.polled(t + ms(500), false, true, t + ms(502));
        assert_eq!(q.late(t + ms(502)), ms(442));
        // Proved empty, then returned by the wait: it came during the wait,
        // and is charged all of it.
        q.polled(t + ms(600), true, true, t + ms(630));
        assert_eq!(q.late(t + ms(631)), ms(31));
    }

    // ----- the check of the fix pass (§R7) -----------------------------------

    /// Mutation-checked rule, checks N-C1-1 / N-C2-1 / N-C3-1 (found by all
    /// three): a press held while a key opens something is dropped — its
    /// release never answers a dialog it was not pressed in, nor a screen
    /// it was not pressed on.
    #[test]
    fn a_held_press_never_answers_what_a_key_opened() {
        // (a) [Cancel x] held in the panes; `q` opens the quit dialog; it
        // arms; the release.
        let mut app = app("mheld");
        running(&mut app);
        let t = Instant::now();
        render(&mut app, 120, 30);
        let cancel = spot(&app, &Hit::Activity("x"));
        event(&mut app, LEFT, cancel, t);
        app.now = t + ms(10);
        app.on_event(
            TermEvent::Key(KeyEvent::from(KeyCode::Char('q'))),
            t + ms(10),
            Duration::ZERO,
        );
        let when = ready(&mut app, 120, 30, t + ms(10));
        assert_eq!(event(&mut app, UP, cancel, when), Command::None);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit));
        // (b) An accepted press on "Quit, let it finish"; Esc, x: the cancel
        // dialog, unarmed, where the button was; the release.
        let quit = spot(&app, &Hit::Button(1));
        assert_eq!(event(&mut app, LEFT, quit, when + ms(100)), Command::None);
        crate::app::tests::code(&mut app, KeyCode::Esc);
        key(&mut app, 'x');
        render(&mut app, 120, 30);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel));
        assert_eq!(event(&mut app, UP, quit, when + ms(200)), Command::None);
        assert!(matches!(app.mode, Mode::Dialog(_)));
        // (c) A ready Scan dialog: Run pressed; Esc; the same dialog again,
        // at the same place; the release.
        let mut app = crate::app::tests::app("mheld2");
        let t = Instant::now();
        let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.now = t;
        app.ask(scan.clone());
        let when = ready(&mut app, 120, 30, t);
        let run = spot(&app, &Hit::Button(1));
        event(&mut app, LEFT, run, when);
        crate::app::tests::code(&mut app, KeyCode::Esc);
        app.now = when + ms(50);
        app.ask(scan);
        render(&mut app, 120, 30);
        assert_eq!(event(&mut app, UP, run, when + ms(100)), Command::None);
        // A paste drops it too.
        let when = ready(&mut app, 120, 30, when + ms(50));
        event(&mut app, LEFT, run, when);
        app.on_event(TermEvent::Paste("x".into()), when, Duration::ZERO);
        assert_eq!(event(&mut app, UP, run, when + ms(50)), Command::None);
    }

    /// Check N-C2-2: every window allows for how long a press may have
    /// waited in the queue — a press read late may have come within the
    /// settle time (refused) or right after the gesture (swallowed).
    #[test]
    fn a_press_read_late_is_judged_by_when_it_may_have_come() {
        let mut app = app("mlate");
        let t = Instant::now();
        let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.now = t;
        app.ask(scan);
        let _ = ready(&mut app, 120, 30, t);
        let run = spot(&app, &Hit::Button(1));
        let read = t + CLICK_SETTLE + ms(100);
        app.on_event(TermEvent::Mouse(mouse(LEFT, run)), read, ms(610));
        assert_eq!(
            app.on_event(TermEvent::Mouse(mouse(UP, run)), read + ms(5), ms(610)),
            Command::None
        );
        // A triple click whose third press was read late: still swallowed.
        let mut app = crate::app::tests::app("mlate2");
        render(&mut app, 120, 30);
        let unit = spot(&app, &Hit::Row(Selection::Unit("u-lib".into())));
        let t = Instant::now();
        click(&mut app, unit, t);
        render(&mut app, 120, 30);
        click(&mut app, unit, t + ms(150));
        assert!(matches!(app.mode, Mode::Menu(_)));
        render(&mut app, 120, 30);
        app.on_event(TermEvent::Mouse(mouse(LEFT, unit)), t + ms(700), ms(420));
        app.on_event(TermEvent::Mouse(mouse(UP, unit)), t + ms(705), ms(420));
        assert!(
            matches!(app.mode, Mode::Menu(_)),
            "swallowed, the menu open"
        );
    }

    /// Checks N-C1-3 / N-C3-2: the swallow window runs from the gesture —
    /// steady clicks on the dialog it opened are not all eaten; and keys
    /// that open nothing count every click.
    #[test]
    fn a_swallow_never_eats_steady_clicks() {
        let mut app = app("mchain");
        let t = Instant::now();
        app.select(Selection::Project);
        app.open_menu();
        render(&mut app, 120, 30);
        let Mode::Menu(m) = &app.mode else { panic!() };
        let detect = m
            .items
            .iter()
            .position(|i| i.label.starts_with("Find risky patterns"))
            .unwrap();
        click_on(&mut app, &Hit::MenuItem(detect), t);
        render(&mut app, 120, 30);
        app.arm(t + ms(30), false);
        app.arm(t + ms(340), false);
        render(&mut app, 120, 30);
        let cancel = spot(&app, &Hit::Button(0));
        // 370: swallowed; 720: refused, it says so; 1070: settled — closed.
        click(&mut app, cancel, t + ms(370));
        assert!(matches!(&app.mode, Mode::Dialog(c) if !c.dialog.click_refused));
        click(&mut app, cancel, t + ms(720));
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.click_refused));
        render(&mut app, 120, 30);
        assert!(text(&render(&mut app, 120, 30)).contains("Too soon — click again"));
        click(&mut app, cancel, t + ms(1070));
        assert!(matches!(app.mode, Mode::Normal), "{:?}", app.mode);
        // Tab, clicked twice quickly: two Tabs.
        render(&mut app, 120, 30);
        let tab = spot(&app, &Hit::Hint("Tab"));
        let focus = app.focus;
        click(&mut app, tab, t + ms(3000));
        render(&mut app, 120, 30);
        click(&mut app, tab, t + ms(3150));
        assert_eq!(app.focus, focus, "two Tabs");
    }

    /// Check N-C3-3: the tree follows its selection again after a key in
    /// the panes that leaves the focus in it (Tab into it), never after a
    /// key in or out of an overlay; the same for a list's chosen link.
    #[test]
    fn follow_comes_back_only_with_a_key_in_the_panes() {
        let mut app = app_of("targets/zopfli", "mfollow");
        app.expansion.set(&Selection::Dir("src".into()), true);
        app.rebuild_rows();
        let t = Instant::now();
        render(&mut app, 120, 16);
        let files = spot(&app, &Hit::Pane(Focus::Files));
        for _ in 0..3 {
            event(&mut app, MouseEventKind::ScrollDown, files, t);
        }
        render(&mut app, 120, 16);
        let wheeled = app.tree_offset;
        assert!(wheeled > 0);
        // Help, opened and closed with the focus in the tree: still wheeled.
        key(&mut app, '?');
        crate::app::tests::code(&mut app, KeyCode::Esc);
        render(&mut app, 120, 16);
        assert_eq!(app.tree_offset, wheeled);
        // Tab to the View and back into the tree: it shows the selection.
        crate::app::tests::code(&mut app, KeyCode::Tab);
        render(&mut app, 120, 16);
        assert_eq!(app.tree_offset, wheeled, "a key in the View");
        crate::app::tests::code(&mut app, KeyCode::Tab);
        render(&mut app, 120, 16);
        assert_eq!(app.tree_offset, 0, "Tab into the tree follows");
        // A list: wheeled; Help in and out; still where wheeled; a key in the
        // View follows its link again.
        app.select(Selection::Dir("src/zopfli".into()));
        render(&mut app, 120, 16);
        click_on(&mut app, &Hit::Link(0), t + ms(1000));
        render(&mut app, 120, 16);
        let view = spot(&app, &Hit::Pane(Focus::View));
        event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
        event(&mut app, MouseEventKind::ScrollDown, view, t + ms(2000));
        key(&mut app, '?');
        crate::app::tests::code(&mut app, KeyCode::Esc);
        render(&mut app, 120, 16);
        assert_eq!(app.scroll, 6);
        crate::app::tests::code(&mut app, KeyCode::Home);
        render(&mut app, 120, 16);
        // The first link is the list's fourth row (under the one-row Next
        // line, a blank row and the roll-up).
        assert_eq!(app.scroll, 3, "a key in the View follows the link");
    }

    /// Checks N-C1-5 / N-C2-4 / N-C3-4, N-C2-3 / N-C3-6: a double click on
    /// ▸ opens it once; a click that slipped two cells along a key presses
    /// it and says nothing about selecting text.
    #[test]
    fn a_double_click_on_a_marker_and_a_slipped_click() {
        let mut app = app("mmarker");
        let t = Instant::now();
        render(&mut app, 120, 30);
        let unit = Selection::Unit("u-lib".into());
        let fold = spot(&app, &Hit::Fold(unit.clone()));
        click(&mut app, fold, t);
        render(&mut app, 120, 30);
        click(&mut app, fold, t + ms(150));
        assert!(app.expansion.is_open(&unit), "opened once");
        // A slipped click on Tab, read now (a key clears older notices).
        let mut app = crate::app::tests::app("mslip");
        render(&mut app, 120, 30);
        let (r, _) = app
            .hits
            .iter()
            .find(|(_, h)| *h == Hit::Hint("Tab"))
            .cloned()
            .unwrap();
        let focus = app.focus;
        let now = Instant::now();
        event(&mut app, LEFT, (r.x + 1, r.y), now);
        event(&mut app, UP, (r.x + r.width - 1, r.y), now);
        assert_ne!(app.focus, focus, "pressed");
        assert!(app.notice.as_ref().is_none_or(|n| n.text != DRAG_HINT));
    }

    /// Check N-C3-5: the mouse is in use while a press is down and for a
    /// moment after any mouse event — the loop reads its last reports away
    /// then, and only then (a key-driven quit or edit drains nothing).
    #[test]
    fn the_mouse_is_busy_only_around_its_events() {
        let mut app = app("mbusy");
        let t = Instant::now();
        render(&mut app, 120, 30);
        assert!(!app.mouse_busy(t));
        event(&mut app, LEFT, (40, 5), t);
        assert!(app.mouse_busy(t + ms(5000)), "a press is down");
        event(&mut app, UP, (40, 5), t + ms(10));
        assert!(app.mouse_busy(t + ms(400)));
        assert!(!app.mouse_busy(t + ms(600)));
        // After the loop stopped reading with the mouse on (a stopped
        // command's wait), reports may still come (review N2-1).
        app.mouse_may_report(t + ms(5000));
        assert!(app.mouse_busy(t + ms(5400)));
        app.mouse = false;
        assert!(!app.mouse_busy(t + ms(20)));
    }

    /// Check N-C2-5: a menu's footer never moves its items, even on a frame
    /// with no room for it below (it is cut).
    #[test]
    fn a_menu_footer_is_cut_before_its_items_move() {
        let mut app = app("mfooter2");
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        assert!(app.reload(true));
        for h in [10, 11, 14] {
            app.mode = Mode::Normal;
            app.open_menu();
            render(&mut app, 50, h);
            let items = |app: &App| -> Vec<(Rect, Hit)> {
                app.hits
                    .iter()
                    .filter(|(_, h)| matches!(h, Hit::MenuItem(_)))
                    .cloned()
                    .collect()
            };
            let before = items(&app);
            let Mode::Menu(m) = &mut app.mode else {
                panic!()
            };
            m.focus = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
            crate::app::tests::code(&mut app, KeyCode::Enter);
            render(&mut app, 50, h);
            assert_eq!(items(&app), before, "at 50x{h}");
        }
    }

    /// Checks' test gaps: a menu item acts on its release (a press alone, or
    /// dragged off, chooses nothing); the activity row is outside the checks
    /// and the diff; `]f`, `g`, `t` and the wheel over the panes above the
    /// details do what they say; a click in a dialog on `↑↓` says what
    /// moves there.
    #[test]
    fn the_rest_of_the_gestures() {
        let mut app = app("mrest");
        let t = Instant::now();
        app.select(Selection::Unit("u-lib".into()));
        app.open_menu();
        render(&mut app, 120, 30);
        let item = spot(&app, &Hit::MenuItem(0));
        event(&mut app, LEFT, item, t);
        assert!(matches!(app.mode, Mode::Menu(_)), "a press alone");
        event(&mut app, UP, (item.0, item.1 + 3), t + ms(50));
        assert!(matches!(app.mode, Mode::Menu(_)), "dragged off");
        // The activity row under the checks: outside them.
        app.mode = Mode::Verdict {
            selected: 0,
            scroll: 0,
            follow: false,
        };
        running(&mut app);
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Activity("c"), t + ms(1000));
        assert!(matches!(app.mode, Mode::Normal), "closed, no details");
        // `]f` goes to the next pair; `g` re-reads; `[Try again t]` offers
        // the command again.
        app.running = false;
        app.focus = Focus::View;
        app.code_open = true;
        render(&mut app, 120, 30);
        app.layout.pair_rows = vec![0, 7];
        click_on(&mut app, &Hit::Hint("]f"), t + ms(2000));
        assert_eq!(app.scroll, 7);
        render(&mut app, 160, 30);
        assert_eq!(
            click_on(&mut app, &Hit::Hint("g"), t + ms(3000)),
            Command::Reload
        );
        app.try_again = app.run.as_ref().map(|r| r.pending.clone());
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Activity("t"), t + ms(4000));
        assert!(matches!(&app.mode, Mode::Dialog(c) if matches!(c.purpose, Purpose::Act(_))));
        // In the dialog, `↑↓`: the wheel or the keys, no rows.
        render(&mut app, 120, 30);
        click_on(&mut app, &Hit::Hint("↑↓"), t + ms(5000));
        assert!(app
            .notice
            .as_ref()
            .is_some_and(|n| n.text == "turn the wheel to scroll; ↑↓ are keys"));
        // The wheel over the panes above the details scrolls the pane.
        let mut app = app_of("targets/zopfli", "mrest2");
        app.expansion.set(&Selection::Dir("src".into()), true);
        app.rebuild_rows();
        key(&mut app, 'c');
        render(&mut app, 120, 30);
        let details = match app.mode {
            Mode::Details { scroll } => scroll,
            _ => panic!(),
        };
        // A tree row above the details.
        let files = (5, 2);
        event(&mut app, MouseEventKind::ScrollDown, files, t);
        assert_eq!(app.tree_offset, 3, "the tree scrolled");
        assert!(matches!(app.mode, Mode::Details { scroll } if scroll == details));
    }

    // ----- the check of the second fix pass (§R8) ----------------------------

    /// Check N2-9 / p8: the key alone drops a held press — a click on the
    /// dialog's `Enter press` held while `→` moves the focus to Run never
    /// runs it (the same screen and dialog: only the key guards this).
    /// And N2-4: that hint presses the focused button as a click on it
    /// would — never within the settle time.
    #[test]
    fn the_dialogs_enter_hint_is_a_click_on_the_focused_button() {
        let mut app = app("menterhint");
        let t = Instant::now();
        let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.now = t;
        app.ask(scan.clone());
        let when = ready(&mut app, 120, 30, t);
        let enter = spot(&app, &Hit::Hint("Enter"));
        event(&mut app, LEFT, enter, when);
        crate::app::tests::code(&mut app, KeyCode::Right);
        render(&mut app, 120, 30);
        assert_eq!(event(&mut app, UP, enter, when + ms(50)), Command::None);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.focus == 1));
        // Focus on Run by a key, then a click on `Enter press` within the
        // settle time of a fresh dialog: refused.
        let mut app = crate::app::tests::app("menterhint2");
        let t = Instant::now();
        app.now = t;
        app.ask(scan.clone());
        render(&mut app, 120, 30);
        app.arm(t + ms(10), false);
        app.arm(t + ms(320), false);
        render(&mut app, 120, 30);
        app.now = t + ms(350);
        app.on_key(KeyEvent::from(KeyCode::Right), t + ms(350));
        render(&mut app, 120, 30);
        let enter = spot(&app, &Hit::Hint("Enter"));
        assert_eq!(click(&mut app, enter, t + ms(420)), Command::None);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.dialog.click_refused));
        assert_eq!(
            click(&mut app, enter, t + CLICK_SETTLE + ms(100)),
            Command::Spawn(scan)
        );
    }

    /// Check N2-7: keys the details pass to the panes — Tab back into the
    /// tree, which moves no selection — bring a wheeled tree back to it.
    #[test]
    fn a_key_through_the_details_follows_the_tree() {
        let mut app = app_of("targets/zopfli", "mfollow2");
        // The source folder open: a tree taller than the pane.
        app.expansion.set(&Selection::Dir("src".into()), true);
        app.rebuild_rows();
        let t = Instant::now();
        app.focus = Focus::View;
        key(&mut app, 'c');
        render(&mut app, 120, 30);
        for _ in 0..4 {
            event(&mut app, MouseEventKind::ScrollDown, (5, 2), t);
        }
        render(&mut app, 120, 30);
        assert!(app.tree_offset > 0);
        crate::app::tests::code(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, Focus::Files);
        render(&mut app, 120, 30);
        let cursor = app.cursor().unwrap();
        assert!(
            cursor >= app.tree_offset && cursor < app.tree_offset + app.layout.tree_page,
            "the selection is in view"
        );
        assert!(matches!(app.mode, Mode::Details { .. }));
    }

    /// Checks N2-8b, N2-9: "· or click" only with the mouse on and once a
    /// click would answer; "Too soon — click again" in the waiting colour.
    #[test]
    fn the_ready_line_invites_a_click_only_when_one_answers() {
        let mut app = app("mready");
        let t = Instant::now();
        let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.ask(scan);
        // The dialog's state line, and the colour of its first letter.
        let state = |app: &mut App| -> (String, Color) {
            let buffer = render(app, 120, 30);
            for y in 0..30u16 {
                let row: Vec<String> = (0..120u16)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect();
                let line = row.concat();
                for word in ["ready:", "Too soon —"] {
                    if let Some(byte) = line.find(word) {
                        let x = line[..byte].chars().count() as u16;
                        return (line.trim().to_string(), buffer[(x, y)].fg);
                    }
                }
            }
            panic!("no state line")
        };
        render(&mut app, 120, 30);
        app.arm(t, false);
        app.arm(t + ms(400), false);
        // Not settled yet, however slowly this test runs: on a loaded
        // machine the renders above alone could outlast the settle time,
        // and the line would already invite a click.
        if let Mode::Dialog(c) = &mut app.mode {
            c.dialog.opened = Instant::now() + CLICK_SETTLE * 60;
        }
        let (line, fg) = state(&mut app);
        assert!(
            line.contains("ready") && !line.contains("or click"),
            "{line}"
        );
        assert_eq!(Some(fg), good().fg);
        if let Mode::Dialog(c) = &mut app.mode {
            c.dialog.opened = Instant::now().checked_sub(CLICK_SETTLE * 2).unwrap();
        }
        let (line, _) = state(&mut app);
        assert!(line.contains("· or click"), "{line}");
        app.mouse = false;
        let (line, _) = state(&mut app);
        assert!(!line.contains("or click"), "the mouse off: {line}");
        app.mouse = true;
        if let Mode::Dialog(c) = &mut app.mode {
            c.dialog.click_refused = true;
        }
        let (line, fg) = state(&mut app);
        assert!(line.contains("Too soon — click again"), "{line}");
        assert_eq!(Some(fg), attention().fg);
        // Under the chat's dialog rules a click is invited too (review
        // USE-8).
        if let Mode::Dialog(c) = &mut app.mode {
            c.dialog.click_refused = false;
            c.dialog.chat_rules = true;
        }
        let (line, _) = state(&mut app);
        assert!(line.contains("· or click"), "chat rules: {line}");
    }

    // ----- the person's features (docs/FEATURES-DESIGN.md §8) -----------------

    const FEATURES_TOML: &str = "schema_version = 1\n\
[[feature]]\nid = \"gzip\"\nname = \"Compress to gzip\"\n\
[[feature]]\nid = \"help\"\nname = \"Show the help\"\n\
[[scenario]]\nfeature = \"gzip\"\nid = \"text\"\nargs = [\"-c\", \"{input}\"]\ninput = \"sample:text\"\n\
[[scenario]]\nfeature = \"help\"\nid = \"flag\"\nargs = [\"-h\"]\n";

    /// zopfli with `text` as its features, and u001's verdicts from before
    /// it had any (their features inputs dropped).
    fn zopfli_with_features(tag: &str, text: &str) -> App {
        let app = crate::app::tests::app_of_without_features("targets/zopfli", tag);
        let unit = app.config.target.join("migration/units/u001-katajainen");
        for name in ["oracle-latest.json", "oracle-last-green.json"] {
            let path = unit.join(name);
            let mut v: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let inputs = v["inputs"].as_object_mut().unwrap();
            for key in ["features", "program", "features_skipped"] {
                inputs.remove(key);
            }
            std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
        }
        let dir = app.config.target.join("migration/features");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("features.toml"), text).unwrap();
        crate::app::tests::app_of_path(&app.config.target)
    }

    /// A current map in which gzip runs katajainen and main, help runs main.
    fn write_current_map(app: &App) {
        write_map_with(app, |_| {});
    }

    /// [`write_current_map`], changed by `tweak` before it is written.
    fn write_map_with(app: &App, tweak: impl Fn(&mut harness_core::features::FeatureMap)) {
        let read = crate::load::read(&app.config.target).unwrap();
        let now = read.map_now.expect("today's inputs");
        let record =
            |f: &str, s: &str, funcs: Vec<(&str, &str)>| harness_core::features::ScenarioRecord {
                feature: f.into(),
                scenario: s.into(),
                end: "exit 0".into(),
                stdout_bytes: 1,
                stderr_bytes: 0,
                stderr_head: String::new(),
                stable: true,
                probe_agrees: true,
                noted: "complete".into(),
                reason: None,
                functions: funcs
                    .into_iter()
                    .map(|(a, b)| (a.into(), b.into()))
                    .collect(),
                files_left: 0,
            };
        let mut map = harness_core::features::FeatureMap {
            schema: harness_core::features::MAP_SCHEMA_NAME.into(),
            schema_version: 1,
            inputs: now,
            unwatched: vec![],
            unwatched_reasons: Vec::new(),
            scenarios: vec![
                record(
                    "gzip",
                    "text",
                    vec![
                        ("src/zopfli/katajainen.c", "ZopfliLengthLimitedCodeLengths"),
                        ("src/zopfli/zopfli_bin.c", "main"),
                    ],
                ),
                record("help", "flag", vec![("src/zopfli/zopfli_bin.c", "main")]),
            ],
        };
        tweak(&mut map);
        std::fs::write(
            harness_core::features::map_path(&harness_core::ledger::Ledger::new(
                &app.config.target,
            )),
            map.to_bytes().unwrap(),
        )
        .unwrap();
    }

    /// Speed results on a copy of zopfli: the C alone, the program as it
    /// stands and u001, each on two workloads, with today's digests (or
    /// `stale` ones).
    fn write_speed_results(app: &App, stale: bool) -> App {
        use harness_core::perf::results::{
            self as res, Compilers, Computer, CrateDigest, LeftOut, ProgramResults, Row, RowInputs,
            Run, Step1, Step1Run, UnitRef, UnitResults,
        };
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        std::fs::create_dir_all(root.join("bench")).unwrap();
        std::fs::write(root.join("bench/big.txt"), "big ".repeat(1000)).unwrap();
        std::fs::write(root.join("bench/small.txt"), "small\n").unwrap();
        std::fs::create_dir_all(&perf).unwrap();
        std::fs::write(
            perf.join("workloads.toml"),
            "schema_version = 1\n\
             [[workload]]\nid = \"big-text\"\nargs = [\"-c\", \"{input}\"]\ninput = \"bench/big.txt\"\n\
             [[workload]]\nid = \"many-small\"\nargs = [\"-c\", \"{input}\"]\ninput = \"bench/small.txt\"\n",
        )
        .unwrap();
        // A first read gives today's digests.
        let id = "u001-katajainen";
        let fake = format!("blake3:{}", "f".repeat(64));
        std::fs::create_dir_all(perf.join(res::UNITS_DIR)).unwrap();
        let mut file = UnitResults::new(id);
        file.rows.push(Row {
            workload: "big-text".into(),
            outcome: "not-verified".into(),
            short: None,
            runs: None,
            platform_metrics: None,
            inputs: RowInputs {
                workload: fake.clone(),
                program: fake.clone(),
                crates: None,
                replaces: None,
                program_name: "zopfli".into(),
                units: None,
                left_out: None,
                recipe: harness_core::perf::PERF_RECIPE.into(),
                launcher: harness_core::perf::PERF_LAUNCHER.into(),
                computer: Computer {
                    os: "15.6".into(),
                    build: "24G84".into(),
                    arch: "arm64".into(),
                    cpu: "Apple M3".into(),
                    two_kinds: true,
                    fast_cores: 4,
                },
                compilers: Compilers {
                    cc: "Apple clang version 17.0.0".into(),
                    rustc: Some("rustc 1.94.1 (e408947bf 2026-03-25)".into()),
                },
            },
            c: None,
            other: None,
            std: None,
            fat_lto: None,
            profile: None,
            step1: None,
            failed_run: None,
            setup: Some(res::SetupFacts {
                reason: Some("not-fresh".into()),
                ..res::SetupFacts::default()
            }),
            first_difference: None,
            found_before: None,
            last_try: None,
        });
        res::write_unit(&res::unit_path(&perf, id), &file).unwrap();
        let read = crate::load::read(&root).unwrap();
        let p = &read.snapshot.perf;
        let digest = |w: &str| match p.inputs.get(w) {
            Some(crate::perfread::InputNow::Digest(d)) if !stale => d.clone(),
            _ => fake.clone(),
        };
        let program = if stale {
            fake.clone()
        } else {
            p.program_now.clone().expect("the program's digest")
        };
        let krate = p.crates.get(id).expect("u001's crate digest").clone();
        let program_name = read.snapshot.program_name.clone();
        // Runs around `base` cycles, spread ±1 % evenly.
        let side = |base: f64| -> Vec<Run> {
            (0..15)
                .map(|i| {
                    let c = base * (1.0 + 0.01 * (i as f64 / 7.0 - 1.0));
                    Run {
                        instructions: Some(33_000_000_000),
                        cycles: Some(c as u64),
                        cpu_us: Some((c / 3_200.0) as u64),
                        wall_us: Some((c / 3_200.0) as u64 + 5_000),
                        memory: Some(12_400_000),
                        p_instructions: Some(33_000_000_000),
                        p_cycles: Some(c as u64),
                        load: Some(150),
                        end: "exit 0".into(),
                        ..Run::default()
                    }
                })
                .collect()
        };
        let short = |cpu: u64| Step1 {
            c_first: Step1Run {
                instructions: Some(2_000_000),
                cpu_us: Some(cpu),
                end: "exit 0".into(),
                stdout_bytes: 30,
                stderr_bytes: 0,
            },
            other: None,
            c_second: Step1Run {
                instructions: Some(2_000_000),
                cpu_us: Some(cpu),
                end: "exit 0".into(),
                stdout_bytes: 30,
                stderr_bytes: 0,
            },
        };
        let base = file.rows[0].clone();
        let inputs = |w: &str, rust: bool| RowInputs {
            workload: digest(w),
            program: program.clone(),
            program_name: program_name.clone(),
            compilers: Compilers {
                cc: base.inputs.compilers.cc.clone(),
                rustc: rust.then(|| base.inputs.compilers.rustc.clone().unwrap()),
            },
            ..base.inputs.clone()
        };
        let measured = |w: &str, rust: bool, slower: Option<f64>| Row {
            workload: w.into(),
            outcome: if slower.is_some() {
                "measured"
            } else {
                "baseline"
            }
            .into(),
            short: Some(false),
            runs: Some(15),
            platform_metrics: Some("macos-v6-cycles".into()),
            inputs: inputs(w, rust),
            c: Some(side(3.9e9)),
            other: slower.map(|s| side(3.9e9 * (1.0 + s))),
            std: rust.then_some(true),
            setup: None,
            ..base.clone()
        };
        let too_short = |w: &str, rust: bool| Row {
            workload: w.into(),
            outcome: "too-short".into(),
            inputs: inputs(w, rust),
            step1: Some(Step1 {
                other: rust.then(|| short(1_100).c_first),
                ..short(1_000)
            }),
            setup: None,
            ..base.clone()
        };
        let mut unit = UnitResults::new(id);
        let mut u_big = measured("big-text", true, Some(0.062));
        u_big.inputs.crates = Some(vec![CrateDigest {
            id: id.into(),
            digest: krate.clone(),
        }]);
        u_big.inputs.replaces = Some(
            read.snapshot
                .unit(id)
                .unwrap()
                .unit
                .oracle_param_list("replaces"),
        );
        let mut u_small = too_short("many-small", true);
        u_small.inputs.crates = u_big.inputs.crates.clone();
        u_small.inputs.replaces = u_big.inputs.replaces.clone();
        unit.rows = vec![u_big, u_small];
        res::write_unit(&res::unit_path(&perf, id), &unit).unwrap();
        let held = |mut r: Row| {
            r.inputs.units = Some(vec![UnitRef {
                id: id.into(),
                crate_digest: krate.clone(),
            }]);
            r.inputs.left_out = Some(vec![LeftOut {
                id: "u-zopfli_bin".into(),
                crate_digest: String::new(),
                reason: "does-not-link".into(),
            }]);
            r
        };
        let program_file = ProgramResults {
            c_alone: vec![
                measured("big-text", false, None),
                too_short("many-small", false),
            ],
            as_it_stands: vec![
                held(measured("big-text", true, Some(0.062))),
                held(too_short("many-small", true)),
            ],
            ..ProgramResults::default()
        };
        res::write_program(&res::program_path(&perf), &program_file).unwrap();
        crate::app::tests::app_of_path(&root)
    }

    /// The workload whose id is the longest allowed (24 characters).
    const LONG_WORKLOAD: &str = "compress-a-big-text-file";

    /// [`write_speed_results`] and what the Speed View's golden must show
    /// (§4 *The cockpit*, build notes 16, 23 and 28): a workload whose id is
    /// 24 characters, its C-alone line at 12.41 s and 124.3 MB with a C-side
    /// last try beside it, a unit row on several cores, and the program as
    /// it stands built with a second rustc.
    fn write_speed_golden(app: &App) -> App {
        use harness_core::perf::results::{self as res, LastTry};
        let app = write_speed_results(app, false);
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        assert_eq!(LONG_WORKLOAD.len(), 24);
        let workloads = perf.join("workloads.toml");
        let mut text = std::fs::read_to_string(&workloads).unwrap();
        text.push_str(&format!(
            "[[workload]]\nid = \"{LONG_WORKLOAD}\"\nargs = [\"--i10\", \"{{input}}\"]\n\
             input = \"bench/big.txt\"\n"
        ));
        std::fs::write(&workloads, text).unwrap();
        let read = crate::load::read(&root).unwrap();
        let Some(crate::perfread::InputNow::Digest(digest)) =
            read.snapshot.perf.inputs.get(LONG_WORKLOAD).cloned()
        else {
            panic!("{:?}", read.snapshot.perf.inputs)
        };
        let path = res::program_path(&perf);
        let mut program = res::read_program(&path).unwrap().unwrap();
        let mut c = program.c_alone[0].clone();
        c.workload = LONG_WORKLOAD.into();
        c.inputs.workload = digest.clone();
        for r in c.c.iter_mut().flatten() {
            r.cpu_us = Some(12_410_000);
            r.wall_us = Some(12_415_000);
            r.memory = Some(124_300_000);
        }
        c.last_try = Some(LastTry {
            outcome: "c-unstable".into(),
            setup: None,
            units: None,
        });
        program.c_alone.push(c);
        for r in &mut program.as_it_stands {
            r.inputs.compilers.rustc = Some("rustc 1.95.0 (0a1b2c3d4 2026-05-14)".into());
        }
        res::write_program(&path, &program).unwrap();
        let id = "u001-katajainen";
        let path = res::unit_path(&perf, id);
        let mut unit = res::read_unit(&path, id).unwrap().unwrap();
        let mut u = unit.rows[0].clone();
        u.workload = LONG_WORKLOAD.into();
        u.inputs.workload = digest;
        for r in u.other.iter_mut().flatten() {
            r.wall_us = r.cpu_us.map(|c| c / 4);
        }
        unit.rows.push(u);
        res::write_unit(&path, &unit).unwrap();
        crate::app::tests::app_of_path(&root)
    }

    #[test]
    fn the_speed_view_at_54_columns() {
        let app = app_of("targets/zopfli", "speed-view");
        let mut app = write_speed_golden(&app);
        assert!(
            app.snapshot.perf.units.values().all(Result::is_ok),
            "{:?}",
            app.snapshot.perf.units
        );
        assert!(
            matches!(app.snapshot.perf.program, Ok(Some(_))),
            "{:?}",
            app.snapshot.perf.program
        );
        app.select(Selection::Speed);
        let buffer = render(&mut app, 80, 40);
        golden("speed-54.txt", &app, &buffer);
        let screen = text(&buffer);
        // The 24-character id whole, its short forms whole beside it at
        // column 2 + 26, the last try under its row, the header's compilers.
        let view: Vec<&str> = screen.lines().filter_map(|l| l.split('│').nth(3)).collect();
        for (short, at) in [("CPU 12.4 s · 124 MB", 0), ("slower 6.2 % · parallel", 1)] {
            let line = view
                .iter()
                .filter(|l| l.starts_with(&format!("  {LONG_WORKLOAD}  ")))
                .nth(at)
                .unwrap_or_else(|| panic!("{screen}"));
            assert_eq!(line.trim_end(), format!("  {LONG_WORKLOAD}  {short}"));
        }
        let c = view
            .iter()
            .position(|l| l.starts_with(&format!("  {LONG_WORKLOAD}  CPU")))
            .unwrap();
        assert!(
            view[c + 1].starts_with("    last try: the C ends or prints"),
            "{screen}"
        );
        assert!(
            view.iter()
                .any(|l| l.contains("with 2 compilers — see each row")),
            "{screen}"
        );
        // The focused row's full sentence below the list, and the computer
        // and compilers it records.
        app.focus = Focus::View;
        app.link = Some(6);
        let screen = text(&render(&mut app, 160, 60));
        assert!(
            screen.contains("u001-katajainen on big-text — slower"),
            "{screen}"
        );
        assert!(
            screen.contains("measured on Apple M3, 15.6 24G84, with rustc 1.94.1"),
            "{screen}"
        );
        // The unit's header and the project summary.
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Speed: slower 6.2 % on big-text"),
            "{screen}"
        );
        assert!(
            screen.contains("(5.6–6.8 %) · 2 of 3 workloads"),
            "{screen}"
        );
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Speed: 1 of 1 piece measured — 1 slower, 1 parallel — see Speed"),
            "{screen}"
        );
        let mut app = write_speed_results(&app, false);
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("(5.6–6.8 %) · 1 of 2 workloads"),
            "{screen}"
        );
        // Stale digests: every row says why, dimmed.
        let mut app = write_speed_results(&app, true);
        app.select(Selection::Speed);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains(
                "slower 6.2 % (5.6–6.8 %) · out of date: your workload changed, the C changed"
            ),
            "{screen}"
        );
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains("· 1 out of date — see Speed"), "{screen}");
    }

    /// Every group lists its workloads in the workloads file's order (the
    /// first live run: one piece read `hc9-big` then `hc12-big`, the next
    /// the reverse), at 54 columns and wide; the pieces stay worst first
    /// and a piece's header still names its worst row.
    #[test]
    fn every_group_lists_its_workloads_in_the_files_order() {
        let app = app_of("targets/zopfli", "speed-order");
        let mut app = write_speed_golden(&app);
        let file_order = ["big-text", "many-small", LONG_WORKLOAD];
        for width in [80u16, 160] {
            app.select(Selection::Speed);
            let screen = text(&render(&mut app, width, 40));
            let view: Vec<&str> = screen.lines().filter_map(|l| l.split('│').nth(3)).collect();
            // Each group's rows, under its heading, in the order shown.
            let mut groups: Vec<(String, Vec<String>)> = Vec::new();
            for l in &view {
                if let Some(w) = l
                    .strip_prefix("  ")
                    .and_then(|r| r.split_whitespace().next())
                {
                    if !l.starts_with("    ") && file_order.contains(&w) {
                        if let Some(g) = groups.last_mut() {
                            g.1.push(w.to_string());
                        }
                        continue;
                    }
                }
                if !l.starts_with(' ') && !l.trim().is_empty() {
                    groups.push((l.trim().to_string(), Vec::new()));
                }
            }
            let mut seen = 0;
            for (heading, rows) in &groups {
                if rows.is_empty() {
                    continue;
                }
                seen += 1;
                let want: Vec<&str> = file_order
                    .iter()
                    .copied()
                    .filter(|w| rows.iter().any(|r| r == w))
                    .collect();
                assert_eq!(rows, &want, "{width}: {heading}\n{screen}");
            }
            assert_eq!(seen, 3, "the C, as it stands, u001: {screen}");
            let u001: Vec<&String> = groups
                .iter()
                .find(|(h, _)| h == "u001-katajainen")
                .map(|(_, r)| r.iter().collect())
                .unwrap_or_else(|| panic!("{screen}"));
            assert_eq!(u001, ["big-text", "many-small", LONG_WORKLOAD], "{screen}");
        }
        // The piece's header names its worst row, as before.
        assert_eq!(
            app.speed
                .unit("u001-katajainen")
                .unwrap()
                .worst()
                .unwrap()
                .workload,
            "big-text"
        );
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Speed: slower 6.2 % on big-text"),
            "{screen}"
        );
    }

    /// [`write_speed_results`] with the C's row on big-text measured on a
    /// busy computer: a fifth of each run's work on the slower cores, at
    /// load 18.
    fn write_busy_c(app: &App) -> App {
        use harness_core::perf::results as res;
        let app = write_speed_results(app, false);
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let path = res::program_path(&perf);
        let mut program = res::read_program(&path).unwrap().unwrap();
        let c = program
            .c_alone
            .iter_mut()
            .find(|r| r.workload == "big-text")
            .unwrap();
        for r in c.c.iter_mut().flatten() {
            r.p_instructions = r.instructions.map(|i| i / 5 * 4);
            r.load = Some(1800);
        }
        res::write_program(&path, &program).unwrap();
        crate::app::tests::app_of_path(&root)
    }

    /// The C's row measured on a busy computer (change of 2026-11-30): its
    /// line ends with the mark in the attention colour, its full words say
    /// why, and Speed's Next step names the workload; a quiet one says
    /// none of it.
    #[test]
    fn a_c_row_measured_on_a_busy_computer_is_marked() {
        let app = app_of("targets/zopfli", "speed-busy");
        let quiet = write_speed_results(&app, false);
        assert!(quiet.speed.busy_c().is_empty());
        let next = quiet.advice(&Selection::Speed).unwrap();
        assert!(!next.text.contains("busy"), "{next:?}");
        let mut app = write_busy_c(&app);
        assert_eq!(app.speed.busy_c(), ["big-text"]);
        app.select(Selection::Speed);
        let buffer = render(&mut app, 160, 40);
        let screen = text(&buffer);
        assert!(
            screen.contains("big-text    CPU 1.22 s · 12.4 MB · measured on a busy computer"),
            "{screen}"
        );
        let y = (0..buffer.area.height)
            .find(|&y| {
                runs(&buffer, y)
                    .iter()
                    .any(|r| r.text.contains("12.4 MB · measured on a busy computer"))
            })
            .expect("the marked row");
        let run = runs(&buffer, y)
            .into_iter()
            .find(|r| r.text.contains("12.4 MB · measured on a busy computer"))
            .unwrap();
        assert_eq!(Some(run.fg), attention().fg, "the attention colour");
        // The many-small row is not marked, nor coloured.
        assert!(!screen.contains("many-small  too short · busy"), "{screen}");
        let next = app.advice(&Selection::Speed).unwrap();
        assert_eq!(
            next.line(),
            "Next: The C's time on big-text was measured on a busy computer — Measure the C again"
        );
        assert_eq!(next.action, Some(crate::menu::Action::Act(Act::MeasureC)));
        // The menu offers it, naming the workload; its command measures
        // only the C, only there; a quiet project offers no such item.
        let items = app.menu_items();
        let item = items
            .iter()
            .find(|i| i.label == "Measure the C again (big-text)")
            .unwrap_or_else(|| panic!("{items:?}"));
        if cfg!(target_os = "macos") {
            assert_eq!(item.greyed, None, "{item:?}");
            let p = item.pending.clone().unwrap();
            let argv = crate::app::tests::strs(&p.argv);
            assert_eq!(argv[argv.len() - 2..], ["--c-only", "--workload=big-text"]);
            let (title, body) = app.dialog_words(&p);
            assert_eq!(title, "Measure the C again?");
            assert_eq!(
                body[0],
                "Runs the C alone again on 1 workload (big-text) — the rows measured on a busy \
                 computer — 15 runs. No piece's Rust is built, and no other row changes."
            );
            assert!(body[1].starts_with("Takes about "), "{body:?}");
        }
        let mut quiet = quiet;
        quiet.select(Selection::Speed);
        assert!(
            !quiet
                .menu_items()
                .iter()
                .any(|i| i.label.starts_with("Measure the C again")),
            "quiet: not offered"
        );
        // The focused row's full words give the sentence.
        app.focus = Focus::View;
        app.link = Some(0);
        let screen = text(&render(&mut app, 200, 60));
        assert!(
            screen.contains(
                "measured while the computer was busy (load about 18 on 4 fast cores, about 20 % \
                 of the work on the slower cores)"
            ),
            "{screen}"
        );
    }

    #[test]
    fn speed_menus_build_the_measure_commands() {
        use crate::speed::SideKey;
        let find = |items: &[crate::menu::Item], label: &str| {
            items.iter().find(|i| i.label.starts_with(label)).cloned()
        };
        let mut app = app_of("targets/zopfli", "speed-menu");
        app.select(Selection::Speed);
        let items = app.menu_items();
        assert!(
            find(&items, "Write your workloads file (in ").is_some(),
            "{items:?}"
        );
        let measure = find(&items, "Measure speed").expect("Measure speed");
        assert!(measure.greyed.is_some(), "no workloads file: {measure:?}");
        let mut app = write_speed_results(&app, false);
        app.select(Selection::Speed);
        let items = app.menu_items();
        assert!(
            find(&items, "Edit the workloads file (in ").is_some(),
            "{items:?}"
        );
        let measure = find(&items, "Measure speed").unwrap();
        if !cfg!(target_os = "macos") {
            assert!(
                measure
                    .greyed
                    .as_deref()
                    .is_some_and(|g| g.contains("macOS only")),
                "{measure:?}"
            );
            return;
        }
        assert_eq!(measure.greyed, None, "{measure:?}");
        let p = measure.pending.unwrap();
        let target = format!("--target={}", app.config.target.display());
        assert_eq!(
            crate::app::tests::strs(&p.argv),
            [crate::app::tests::HARNESS, "--json", "perf", "run", &target]
        );
        assert!(
            find(&items, "Measure the program as it stands").is_none(),
            "one measurable piece: {items:?}"
        );
        let (_, short) = app.dialog_words(&p);
        assert!(short.len() <= 3, "{short:#?}");
        assert_eq!(short[0..2], app.act_words(&p).1[0..2]);
        let (title, body) = app.act_words(&p);
        assert_eq!(title, "Measure speed?");
        assert_eq!(
            body[0],
            "Runs your program on 2 workloads (big-text, many-small): the C alone, then the \
             program with each verified piece's Rust alone (u001-katajainen) — 15 runs a side."
        );
        assert!(
            body[1].starts_with("Takes about ") && body[1].contains("builds included"),
            "{body:?}"
        );
        assert!(
            body.iter().any(|l| l.starts_with("No check changes")),
            "{body:?}"
        );
        assert!(
            body.iter()
                .any(|l| l.starts_with("Keep the computer quiet")),
            "{body:?}"
        );
        // A unit: its own command; nothing asks for more runs yet.
        app.select(Selection::Unit("u001-katajainen".into()));
        let items = app.menu_items();
        let this = find(&items, "Measure this piece's speed").expect("on a verified piece");
        let argv = crate::app::tests::strs(&this.pending.unwrap().argv);
        assert_eq!(
            argv.last().map(String::as_str),
            Some("--unit=u001-katajainen")
        );
        assert!(find(&items, "Measure again with 31 runs").is_none());
        app.select(Selection::Unit("u-cache".into()));
        assert!(
            find(&app.menu_items(), "Measure this piece's speed").is_none(),
            "a piece still in C has no speed of its own"
        );
        // A row that cannot tell asks for 31 runs on its workload only.
        let perf =
            harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
        let path = harness_core::perf::results::unit_path(&perf, "u001-katajainen");
        let mut file = harness_core::perf::results::read_unit(&path, "u001-katajainen")
            .unwrap()
            .unwrap();
        for (i, r) in file.rows[0].other.as_mut().unwrap().iter_mut().enumerate() {
            let f = if i % 2 == 0 { 0.88 } else { 1.14 };
            r.cycles = Some((3.9e9 * f) as u64);
            r.p_cycles = r.cycles;
        }
        harness_core::perf::results::write_unit(&path, &file).unwrap();
        let mut app = crate::app::tests::app_of_path(&app.config.target);
        let side = SideKey::Unit("u001-katajainen".into());
        assert_eq!(
            app.speed.more_runs(&side),
            ["big-text"],
            "{:?}",
            app.speed.unit("u001-katajainen")
        );
        app.select(Selection::Unit("u001-katajainen".into()));
        let items = app.menu_items();
        let more = find(
            &items,
            "Measure this piece's speed again with 31 runs (big-text)",
        )
        .expect("offered");
        let p = more.pending.unwrap();
        let argv = crate::app::tests::strs(&p.argv);
        assert_eq!(
            argv[5..],
            ["--unit=u001-katajainen", "--workload=big-text", "--runs=31"]
        );
        let (title, body) = app.dialog_words(&p);
        assert_eq!(title, "Measure u001-katajainen's speed again with 31 runs?");
        assert!(body[0].contains("on 1 workload (big-text)"), "{body:?}");
    }

    /// A unit row that behaves differently: its fact, its next step, the
    /// change by provenance; the outputs compared from the kept files —
    /// never from files that do not match what the row recorded.
    #[test]
    fn a_difference_is_a_fact_with_its_outputs_to_compare() {
        use harness_core::perf::results::{self as res, Difference, KeptFile};
        let app = app_of("targets/zopfli", "speed-differs");
        let mut app = write_speed_results(&app, false);
        // The slower row first: its next step, by provenance (zopfli's u001
        // records no attempt: commit, edit, verify).
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, 200, 50));
        // No lead-in naming a folder to commit: the way to change it alone.
        assert!(
            !screen.contains("The harness times the Rust in use")
                && !screen.contains("note these numbers"),
            "{screen}"
        );
        assert!(
            screen.contains(
                "Next: Its Rust is slower than the C (6.2 % on big-text) — accept it as it is, \
                 or change it as said below"
            ),
            "{screen}"
        );
        assert!(
            screen.contains("Commit the piece's Rust first (git) — replacing it deletes it"),
            "{screen}"
        );
        // Now its row prints differently, both outputs kept.
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let id = "u001-katajainen";
        let path = res::unit_path(&perf, id);
        let mut file = res::read_unit(&path, id).unwrap().unwrap();
        let kept_dir = harness_core::perf::kept_outputs_dir(
            &harness_core::ledger::Ledger::new(&root),
            Some(id),
        );
        std::fs::create_dir_all(&kept_dir).unwrap();
        let outputs = [
            ("big-text.c.stdout", &b"line one\nline two\n"[..]),
            ("big-text.c.stderr", &b""[..]),
            ("big-text.other.stdout", &b"line one\nline 2\n"[..]),
            ("big-text.other.stderr", &b""[..]),
        ];
        let mut kept = Vec::new();
        for (name, bytes) in outputs {
            std::fs::write(kept_dir.join(name), bytes).unwrap();
            kept.push(KeptFile {
                name: name.into(),
                size: bytes.len() as u64,
                blake3: harness_core::hash::bytes_hash(bytes),
            });
        }
        let r = &mut file.rows[0];
        r.outcome = "behaves-differently".into();
        r.c = None;
        r.other = None;
        r.runs = None;
        r.short = None;
        r.platform_metrics = None;
        r.std = None;
        r.first_difference = Some(Difference {
            stream: "stdout".into(),
            c_len: 18,
            other_len: 16,
            offset: 14,
            c_end: "exit 0".into(),
            other_end: "exit 0".into(),
            over_cap: false,
            kept,
        });
        res::write_unit(&path, &file).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        app.select(Selection::Unit(id.into()));
        let screen = text(&render(&mut app, 200, 50));
        assert!(
            screen.contains(
                "With u001-katajainen's Rust the program prints differently (stdout, byte 15) on \
                 big-text — verify does not run this workload"
            ),
            "{screen}"
        );
        assert!(
            screen.contains("Compare the outputs; then change the piece's Rust (below)"),
            "{screen}"
        );
        assert!(
            screen.contains(
                "Next: With its Rust the program behaves differently on big-text — Compare \
                 the outputs"
            ),
            "{screen}"
        );
        assert!(
            !screen.contains("The harness times the Rust in use"),
            "{screen}"
        );
        let items = app.menu_items();
        let compare = items
            .iter()
            .find(|i| i.label == "Compare the outputs (big-text)")
            .expect("offered")
            .clone();
        let crate::menu::Action::CompareOutputs(side, workload) = compare.action else {
            panic!()
        };
        let Ok(Mode::Diff { lines, title, .. }) = app.compare_outputs(&side, &workload) else {
            panic!("the comparison")
        };
        assert_eq!(title, "the C and u001-katajainen's Rust on big-text");
        assert!(lines.iter().any(|l| l == "-line two"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "+line 2"), "{lines:?}");
        assert!(
            lines[2].contains("first difference at byte 15"),
            "{lines:?}"
        );
        // A kept file that changed since: not compared.
        std::fs::write(
            kept_dir.join("big-text.other.stdout"),
            b"line one\nline 3\n",
        )
        .unwrap();
        assert_eq!(
            app.compare_outputs(&side, &workload).err().as_deref(),
            Some("the two outputs are not on this computer — measure again")
        );
    }

    /// A unit row that behaves differently on a workload whose outputs were
    /// not kept (nothing to Compare): the Next line offers the cockpit's own
    /// way to change its Rust, on the try in use — Modify a model's Rust
    /// with a note (Space goes to that try and opens the note), Hand edit
    /// the person's own; a Rust whose making is not recorded only says so.
    #[test]
    fn a_difference_with_nothing_to_compare_offers_to_change_the_rust() {
        use harness_core::perf::results as res;
        let app = app_of("targets/zopfli", "speed-differs-change");
        let app = write_speed_results(&app, false);
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let id = "u001-katajainen";
        let path = res::unit_path(&perf, id);
        let mut file = res::read_unit(&path, id).unwrap().unwrap();
        let r = &mut file.rows[0];
        r.outcome = "behaves-differently".into();
        r.c = None;
        r.other = None;
        r.runs = None;
        r.short = None;
        r.platform_metrics = None;
        r.std = None;
        r.first_difference = Some(res::Difference {
            stream: "stdout".into(),
            c_len: 18,
            other_len: 16,
            offset: 14,
            c_end: "exit 0".into(),
            other_end: "exit 0".into(),
            over_cap: false,
            kept: Vec::new(),
        });
        res::write_unit(&path, &file).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        let unit = Selection::Unit(id.into());
        app.select(unit.clone());
        // Its Rust's making not recorded (the fixture): the line says so,
        // as before — the card says the command line's way.
        let next = app.advice(&unit).unwrap();
        assert_eq!(
            next.text,
            "with its Rust the program behaves differently on a workload — change its Rust as \
             said below"
        );
        assert!(!next.has_step());
        // A model's Rust (the pipeline's try a-ef81857896e5 in use): Modify
        // it with a note, on that try.
        let try_id = "a-ef81857896e5";
        let u = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == id)
            .unwrap();
        app.snapshot.units[u].provenance = crate::model::ProvenanceView::Pipeline(try_id.into());
        let next = app.advice(&unit).unwrap();
        assert_eq!(
            next.text,
            "with its Rust the program behaves differently on a workload — Modify a-ef81 with a \
             note to change its Rust"
        );
        assert_eq!(next.action, Some(crate::menu::Action::Modify));
        let at = Selection::Attempt(id.into(), try_id.into());
        assert_eq!(next.at.as_ref(), Some(&at));
        // The try's own row says the same, and Space takes it there.
        assert_eq!(app.advice(&at).unwrap().text, next.text);
        let screen = text(&render(&mut app, 80, 30));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── a difference, nothing to compare: the piece, 80 columns ──\n{screen}");
        }
        assert!(
            screen.contains("Next: With its Rust the program behaves differently on"),
            "{screen}"
        );
        app.focus = Focus::Files;
        app.space();
        assert_eq!(app.selection, at);
        match &app.mode {
            Mode::Note { unit, attempt, .. } => {
                assert_eq!(unit, id);
                assert_eq!(attempt, try_id);
            }
            other => panic!(
                "the note of Modify: {other:?} ({:?})",
                app.notice.as_ref().map(|n| &n.text)
            ),
        }
        let note = text(&render(&mut app, 80, 30));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── Space: Modify's note, 80 columns ──\n{note}");
        }
        app.mode = Mode::Normal;
        // The person's own Rust (a hand edit in use, in the two files a
        // hand edit stages): Hand edit it.
        app.select(unit.clone());
        let dir = app.snapshot.units[u].crate_dir.clone().unwrap();
        for f in ["src/logic.rs", "src/ffi.rs"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        app.snapshot.units[u].provenance = crate::model::ProvenanceView::Human {
            attempt: try_id.into(),
            origin: try_id.into(),
        };
        let next = app.advice(&unit).unwrap();
        assert_eq!(
            next.text,
            "with its Rust the program behaves differently on a workload — Hand edit its Rust to \
             change it"
        );
        assert_eq!(next.action, Some(crate::menu::Action::HandEdit));
        assert_eq!(next.at.as_ref(), Some(&at));
    }

    /// A behaves-differently fact is kept through an Accept (§3.11 [m25]):
    /// it clears only when a re-measure ends measured or too-short; after
    /// the unit's crate changed it stays, "found before the unit's Rust
    /// changed", with its next step and the outputs still to compare — and
    /// a later measure that ended another way keeps it as found before.
    #[test]
    fn a_difference_is_kept_through_an_accept() {
        use harness_core::perf::results::{self as res, Difference, KeptFile};
        let app = app_of("targets/zopfli", "speed-differs-accept");
        let app = write_speed_results(&app, false);
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let id = "u001-katajainen";
        let path = res::unit_path(&perf, id);
        let mut file = res::read_unit(&path, id).unwrap().unwrap();
        let kept_dir = harness_core::perf::kept_outputs_dir(
            &harness_core::ledger::Ledger::new(&root),
            Some(id),
        );
        std::fs::create_dir_all(&kept_dir).unwrap();
        let mut kept = Vec::new();
        for (name, bytes) in [
            ("big-text.c.stdout", &b"line one\nline two\n"[..]),
            ("big-text.other.stdout", &b"line one\nline 2\n"[..]),
        ] {
            std::fs::write(kept_dir.join(name), bytes).unwrap();
            kept.push(KeptFile {
                name: name.into(),
                size: bytes.len() as u64,
                blake3: harness_core::hash::bytes_hash(bytes),
            });
        }
        let difference = Difference {
            stream: "stdout".into(),
            c_len: 18,
            other_len: 16,
            offset: 14,
            c_end: "exit 0".into(),
            other_end: "exit 0".into(),
            over_cap: false,
            kept,
        };
        let r = &mut file.rows[0];
        r.outcome = "behaves-differently".into();
        r.c = None;
        r.other = None;
        r.runs = None;
        r.short = None;
        r.platform_metrics = None;
        r.std = None;
        r.first_difference = Some(difference.clone());
        // The state an Accept leaves: today's crate is not the one the row
        // measured (the verdict stays green and fresh).
        for c in r.inputs.crates.iter_mut().flatten() {
            c.digest = format!("blake3:{}", "e".repeat(64));
        }
        res::write_unit(&path, &file).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        let unit = app.snapshot.unit(id).unwrap().clone();
        let fact =
            "With u001-katajainen's Rust the program prints differently (stdout, byte 15) on \
                    big-text — verify does not run this workload";
        let next = "Compare the outputs; then change the piece's Rust (below) and measure this \
                    piece again";
        let advice = app.speed.advice(&unit, true);
        assert_eq!(
            advice.differences,
            [format!(
                "{fact} — found before the piece's Rust changed — measure this piece again to \
                 check"
            )]
        );
        assert_eq!(advice.next.as_deref(), Some(next));
        app.select(Selection::Unit(id.into()));
        let screen = text(&render(&mut app, 300, 50));
        assert!(
            screen.contains("found before the piece's Rust changed"),
            "{screen}"
        );
        assert!(
            app.menu_items()
                .iter()
                .any(|i| i.label == "Compare the outputs (big-text)"),
            "the outputs are still there to compare"
        );
        // A later measure that ended another way (a set-up row): kept as
        // found before.
        let mut file = res::read_unit(&path, id).unwrap().unwrap();
        let today = file.rows[1].inputs.crates.clone();
        let r = &mut file.rows[0];
        r.outcome = "not-verified".into();
        r.first_difference = None;
        r.found_before = Some(difference);
        r.setup = Some(res::SetupFacts {
            reason: Some("not-fresh".into()),
            ..res::SetupFacts::default()
        });
        r.inputs.crates = today;
        res::write_unit(&path, &file).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        assert_eq!(
            app.speed.advice(&unit, true).differences,
            [format!(
                "{fact} — found before; the last measure ended another way — measure again to \
                 check"
            )]
        );
    }

    /// The program as it stands printing differently: on its heading and
    /// in the summary, with which unit to measure alone.
    #[test]
    fn a_difference_as_it_stands_names_its_units() {
        use harness_core::perf::results::{self as res, Difference};
        let app = app_of("targets/zopfli", "speed-differs-ais");
        let mut app = write_speed_results(&app, false);
        let perf =
            harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
        let path = res::program_path(&perf);
        let mut program = res::read_program(&path).unwrap().unwrap();
        let r = &mut program.as_it_stands[0];
        r.outcome = "behaves-differently".into();
        r.c = None;
        r.other = None;
        r.runs = None;
        r.short = None;
        r.platform_metrics = None;
        r.std = None;
        r.first_difference = Some(Difference {
            stream: "exit".into(),
            c_len: 0,
            other_len: 0,
            offset: 0,
            c_end: "exit 0".into(),
            other_end: "exit 1".into(),
            over_cap: false,
            kept: Vec::new(),
        });
        res::write_program(&path, &program).unwrap();
        app = crate::app::tests::app_of_path(&app.config.target);
        let diffs = app.speed.program_differences();
        assert_eq!(
            diffs,
            [(
                "With the program as it stands (u001-katajainen) the program exits differently \
                 (exit 1 where the C has exit 0) on big-text"
                    .to_string(),
                "no piece's Rust differs alone — it is how they work together".to_string()
            )]
        );
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 200, 50));
        assert!(
            screen.contains(
                "Speed: With the program as it stands (u001-katajainen) the program exits"
            ),
            "{screen}"
        );
        // The help says what perf compares.
        let (rows, _) = help_rows(1000, true, None, "", false);
        let help: String = rows
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
                    + "\n"
            })
            .collect();
        assert!(
            help.contains("Speed stops even a fork; the judge's check allows a fork but not"),
            "{help}"
        );
    }

    /// How to change a unit's Rust follows where it came from (§3.11).
    #[test]
    fn the_change_follows_the_provenance() {
        use crate::model::ProvenanceView as P;
        use crate::speed::change_words;
        let app = crate::app::tests::app("speed-change");
        let mut unit = app.snapshot.unit("u-lib").unwrap().clone();
        unit.provenance = P::Pipeline("a-13c941dfff95".into());
        assert_eq!(
            change_words(&unit, true, "migration"),
            "Modify a-13c9 with a note about speed (give these numbers), then Accept the new try \
             in place of the Rust in use, measure this piece again — and if it is not \
             faster, Go back to a-13c9"
        );
        // No provider: Modify is greyed, said in the cockpit's own words
        // (build note 30) — the very reason the greyed item gives.
        let mut no_provider = App::new(
            crate::app::Config {
                providers: Vec::new(),
                ..app.config.clone()
            },
            crate::load::read(&app.config.target).unwrap(),
        );
        no_provider.select(Selection::Attempt(
            "u-lib".into(),
            crate::app::tests::PROVENANCE.into(),
        ));
        let modify = no_provider
            .menu_items()
            .into_iter()
            .find(|i| i.label == "Modify with a note")
            .expect("Modify offered, greyed");
        assert_eq!(modify.greyed.as_deref(), Some(crate::model::NO_PROVIDER));
        assert_eq!(
            change_words(&unit, false, "migration"),
            format!(
                "Modify is greyed: {} — with one, Modify a-13c9 with a note about speed (give \
                 these numbers), then Accept the new try in place of the Rust in use, \
                 measure this piece again — and if it is not faster, Go back to a-13c9",
                crate::model::NO_PROVIDER
            )
        );
        // A steer's attempt and a chat's are a model's too: the same words.
        let modify = change_words(&unit, true, "migration");
        for made in [
            P::Steered("a-13c941dfff95".into()),
            P::Chat("a-13c941dfff95".into()),
        ] {
            unit.provenance = made.clone();
            assert_eq!(change_words(&unit, true, "migration"), modify, "{made:?}");
        }
        unit.provenance = P::Ambiguous(vec!["a-28d8aaaa".into(), "a-13c9bbbb".into()]);
        assert!(
            change_words(&unit, true, "migration").starts_with("Modify a-13c9 "),
            "the lowest id"
        );
        let dir = std::env::temp_dir().join(format!("speed-change-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/logic.rs"), "").unwrap();
        std::fs::write(dir.join("src/ffi.rs"), "").unwrap();
        unit.crate_dir = Some(dir.clone());
        // A recorded hand edit: the edit alone is never accepted, so the
        // words name Replace (and the way back to the attempt in use now) —
        // build note 22; tests/speed_change.rs runs each act.
        unit.provenance = P::Human {
            attempt: "a-77b2aaaa".into(),
            origin: "a-66c1bbbb".into(),
        };
        assert_eq!(
            change_words(&unit, true, "migration"),
            "Hand edit u-lib's Rust, then Accept the new try in place of the Rust in use \
             and measure this piece again — and if it is not faster, Go back to a-77b2"
        );
        // A crate without either file Hand edit opens: commit, edit, verify.
        for missing in ["src/ffi.rs", "src/logic.rs"] {
            std::fs::remove_file(dir.join(missing)).unwrap();
            assert!(
                change_words(&unit, true, "migration")
                    .starts_with("Commit the piece's Rust first (git)"),
                "without {missing}"
            );
            std::fs::write(dir.join(missing), "").unwrap();
        }
        // Code the cockpit did not record, even with both files: there is
        // no attempt to Replace it back with.
        unit.provenance = P::None;
        assert!(change_words(&unit, true, "migration")
            .starts_with("Commit the piece's Rust first (git)"));
        assert!(change_words(&unit, true, "migration")
            .contains("run harness verify u-lib in a terminal"));
        // On a mapped tool the command carries its `--tool`.
        assert!(change_words(&unit, true, "migration/tools/t-lzg")
            .contains("run harness verify u-lib --tool t-lzg in a terminal"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_speed_group_says_its_state() {
        let mut app = app_of("targets/zopfli", "speed-states");
        assert_eq!(app.speed.label(), "Speed — not set up");
        app.select(Selection::Speed);
        let screen = text(&render(&mut app, 80, 40));
        assert!(screen.contains("Next: No workloads file yet"), "{screen}");
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            !screen.contains("Speed:"),
            "no workloads file, no line: {screen}"
        );
        let dir =
            harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&app.config.target));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("workloads.toml"),
            harness_core::perf::workloads::STARTER,
        )
        .unwrap();
        let app = crate::app::tests::app_of_path(&app.config.target);
        assert_eq!(app.speed.label(), "Speed (no workload)");
        std::fs::write(
            dir.join("workloads.toml"),
            "schema_version = 1\n[[workload]]\nid = \"W\"\n",
        )
        .unwrap();
        let mut app = crate::app::tests::app_of_path(&app.config.target);
        assert_eq!(app.speed.label(), "Speed (file error)");
        assert_eq!(
            app.node_label(&Selection::Speed),
            ("⚠", "error".to_string())
        );
        app.select(Selection::Speed);
        let screen = text(&render(&mut app, 80, 40));
        assert!(
            screen.contains("workloads.toml line 3, column 6:"),
            "{screen}"
        );
        std::fs::write(
            dir.join("workloads.toml"),
            "schema_version = 1\n[[workload]]\nid = \"w\"\nargs = [\"-h\"]\n",
        )
        .unwrap();
        let mut app = crate::app::tests::app_of_path(&app.config.target);
        assert_eq!(app.speed.label(), "Speed (not yet run)");
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Speed: not measured yet — see Speed"),
            "{screen}"
        );
    }

    /// "Measurable today" is perf's own selection (§3.2, build note 24): a
    /// unit whose plan `replaces` changed since its verdict — which stays
    /// green and fresh — is left out, its Measure greyed in perf's words,
    /// and the program as it stands is judged against that.
    #[test]
    fn measurable_today_follows_every_condition_of_perfs_selection() {
        use harness_core::perf::results::{self as res, LeftOut};
        let app = app_of("targets/zopfli", "speed-measurable");
        let app = write_speed_results(&app, false);
        let id = "u001-katajainen";
        let root = app.config.target.clone();
        assert_eq!(app.speed.measurable, [id]);
        assert!(
            app.speed.program_rows[0].out_of_date.is_empty(),
            "{:?}",
            app.speed.program_rows[0].out_of_date
        );
        // The plan's replaces edited after verify.
        let plan = root.join("migration/plan.toml");
        let text = std::fs::read_to_string(&plan).unwrap();
        let edited = text.replace(
            r#"replaces = ["src/zopfli/katajainen.c"]"#,
            r#"replaces = ["src/zopfli/katajainen.c", "src/zopfli/util.c"]"#,
        );
        assert_ne!(edited, text);
        std::fs::write(&plan, edited).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        assert!(app.snapshot.unit(id).unwrap().report.fresh_green());
        assert!(
            app.speed.measurable.is_empty(),
            "{:?}",
            app.speed.measurable
        );
        // Held by the row, left out now.
        assert_eq!(
            app.speed.program_rows[0].out_of_date,
            ["u001-katajainen is left out now"]
        );
        app.select(Selection::Unit(id.into()));
        let this = app
            .menu_items()
            .into_iter()
            .find(|i| i.label == "Measure this piece's speed")
            .expect("on a verified piece");
        if cfg!(target_os = "macos") {
            assert_eq!(
                this.greyed.as_deref(),
                Some("u001-katajainen's replaced files changed since verify — Re-check it")
            );
        }
        // A row that left it out for that reason is current: nothing was
        // verified since.
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let path = res::program_path(&perf);
        let mut program = res::read_program(&path).unwrap().unwrap();
        for r in &mut program.as_it_stands {
            let held = r.inputs.units.take().unwrap();
            r.inputs.units = Some(Vec::new());
            r.inputs.left_out.as_mut().unwrap().push(LeftOut {
                id: id.into(),
                crate_digest: held[0].crate_digest.clone(),
                reason: "replaces-changed".into(),
            });
        }
        res::write_program(&path, &program).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        for r in &app.speed.program_rows {
            assert!(r.out_of_date.is_empty(), "{:?}", r.out_of_date);
        }
    }

    /// A unit's header (§3.11, build note 16): line 1 the short form without
    /// its interval or "· parallel"; line 2 the interval the headline gives
    /// (the × one at 2× and more), "parallel" whenever the row uses several
    /// cores — even where the short form had no room for it —, the count.
    #[test]
    fn the_unit_header_carries_the_interval_and_parallel() {
        use harness_core::perf::results as res;
        let app = app_of("targets/zopfli", "speed-header");
        let app = write_speed_golden(&app);
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let id = "u001-katajainen";
        let path = res::unit_path(&perf, id);
        // The other side `f` times the C's cycles, on four cores.
        let header = |f: f64| {
            let mut file = res::read_unit(&path, id).unwrap().unwrap();
            file.rows.retain(|r| r.workload == LONG_WORKLOAD);
            let c = file.rows[0].c.clone().unwrap();
            for (o, c) in file.rows[0].other.iter_mut().flatten().zip(&c) {
                let cycles = (c.cycles.unwrap() as f64 * f) as u64;
                o.cycles = Some(cycles);
                o.p_cycles = Some(cycles);
                o.cpu_us = Some(cycles / 3_200);
                o.wall_us = Some(cycles / 3_200 / 4);
            }
            res::write_unit(&path, &file).unwrap();
            let app = crate::app::tests::app_of_path(&root);
            let (a, b) = app.speed.unit_header(id).unwrap();
            assert!(a.chars().count() <= 54 && b.chars().count() <= 54);
            (
                app.speed.unit(id).unwrap().rows[0].words.short.clone(),
                a,
                b,
            )
        };
        let (short, a, b) = header(1.062);
        assert_eq!(short, "slower 6.2 % · parallel");
        assert_eq!(a, format!("Speed: slower 6.2 % on {LONG_WORKLOAD}"));
        assert_eq!(b, "(5.6–6.8 %) · parallel · 1 of 1 workload");
        let (short, a, b) = header(3.7);
        assert_eq!(short, "3.7× as slow · parallel");
        assert_eq!(a, format!("Speed: 3.7× as slow on {LONG_WORKLOAD}"));
        assert!(
            b.starts_with('(') && b.ends_with("×) · parallel · 1 of 1 workload"),
            "{b}"
        );
        // No room for "· parallel" in a close call's short form: the
        // header's second line still says it.
        let (short, a, b) = header(1.021);
        assert!(short.starts_with("close call: ≈"), "{short}");
        assert!(!short.contains("parallel"), "{short}");
        assert!(a.starts_with("Speed: close call: ≈"), "{a}");
        assert!(
            b.starts_with('(') && b.ends_with("%) · parallel · 1 of 1 workload"),
            "{b}"
        );
    }

    /// A unit whose only rows are set-up rows ("not measured") is counted
    /// among those that could be, never as measured (§3.11 summary).
    #[test]
    fn a_unit_with_only_set_up_rows_is_not_counted_as_measured() {
        use harness_core::perf::results as res;
        let app = app_of("targets/zopfli", "speed-set-up-only");
        let mut app = write_speed_results(&app, false);
        let root = app.config.target.clone();
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let id = "u001-katajainen";
        let path = res::unit_path(&perf, id);
        let mut file = res::read_unit(&path, id).unwrap().unwrap();
        let mut set_up = file.rows[0].clone();
        set_up.outcome = "not-verified".into();
        set_up.short = None;
        set_up.runs = None;
        set_up.platform_metrics = None;
        set_up.c = None;
        set_up.other = None;
        set_up.std = None;
        set_up.setup = Some(res::SetupFacts {
            reason: Some("not-fresh".into()),
            ..res::SetupFacts::default()
        });
        file.rows = vec![set_up];
        res::write_unit(&path, &file).unwrap();
        app = crate::app::tests::app_of_path(&root);
        assert_eq!(app.speed.label(), "Speed (0 of 1)");
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Speed: 0 of 1 piece measured — 1 not measured — see Speed"),
            "{screen}"
        );
    }

    /// Unit rows with no C-alone rows (a first `--unit` measure): the view
    /// says the C alone is not measured yet, never "Nothing measured yet"
    /// above the rows it lists.
    #[test]
    fn units_measured_alone_say_the_c_is_not_measured_yet() {
        let app = app_of("targets/zopfli", "speed-units-only");
        let app = write_speed_results(&app, false);
        let root = app.config.target.clone();
        std::fs::remove_file(harness_core::perf::results::program_path(
            &harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root)),
        ))
        .unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        app.select(Selection::Speed);
        let screen = text(&render(&mut app, 80, 40));
        assert!(!screen.contains("Nothing measured yet"), "{screen}");
        assert!(screen.contains("The original C"), "{screen}");
        assert!(
            screen.contains("not measured yet — Measure speed on this row measures"),
            "{screen}"
        );
        // The Rust's own CPU time, then its answer; the memory left out
        // for want of room.
        assert!(
            screen.contains("big-text    CPU 1.29 s · slower 6.2 % (5.6–6.8 %)"),
            "{screen}"
        );
    }

    /// Rows from different computers and compilers: the header points to
    /// the rows once, and each row names its own (§3.11, build note 28).
    #[test]
    fn rows_from_other_computers_name_their_own() {
        use harness_core::perf::results as res;
        let app = app_of("targets/zopfli", "speed-computers");
        let app = write_speed_golden(&app);
        let root = app.config.target.clone();
        let path = res::program_path(&harness_core::perf::perf_dir(
            &harness_core::ledger::Ledger::new(&root),
        ));
        let mut program = res::read_program(&path).unwrap().unwrap();
        for r in &mut program.c_alone {
            r.inputs.computer.cpu = "Apple M1".into();
        }
        res::write_program(&path, &program).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        assert_eq!(app.speed.header.len(), 1);
        let header = &app.speed.header[0];
        assert!(
            header.starts_with("measured on 2 kinds of computer with 2 compilers — see each row"),
            "{header}"
        );
        assert_eq!(header.matches("see each row").count(), 1, "{header}");
        assert!(app
            .speed
            .row(&crate::speed::SideKey::C, "big-text")
            .unwrap()
            .measured_on
            .starts_with("measured on Apple M1, 15.6 24G84, with Apple clang"));
        app.select(Selection::Speed);
        app.focus = Focus::View;
        app.link = Some(0);
        let screen = text(&render(&mut app, 120, 60));
        assert!(
            screen.contains("measured on Apple M1, 15.6 24G84, with Apple clang version 17.0.0"),
            "{screen}"
        );
    }

    /// Every short form, at its longest, whole beside a 24-character
    /// workload id within 54 columns; a last-try line wrapped whole under
    /// its row, never cut mid-word.
    #[test]
    fn short_forms_fit_beside_the_longest_workload_id() {
        let app = app_of("targets/zopfli", "speed-widths");
        let app = write_speed_golden(&app);
        let mut row = app
            .speed
            .row(&crate::speed::SideKey::C, LONG_WORKLOAD)
            .unwrap()
            .clone();
        let column = LONG_WORKLOAD.len() + 2;
        for short in [
            "slower 12 % (10.1–14.6 %)",
            "faster 12 % (10.1–14.6 %)",
            "close call: ≈9.9 % slower",
            "probably slower ≈9.9 %",
            "about as fast · parallel",
            "slower 9.9 % · parallel",
            "can't tell: slow cores",
            "short run: can't tell",
            "too short · Rust 99× CPU",
            "no clear diff ±99 %",
            "CPU 12.4 s · 124 MB",
        ] {
            row.words.short = short.into();
            row.words.wide = short.into();
            let lines = speed_row_lines(&row, &speed::RowMark::None, column, 54, &[]);
            let first: String = lines[0].spans.iter().map(|s| s.content.as_ref()).collect();
            assert_eq!(first, format!("  {LONG_WORKLOAD}  {short}"));
            assert!(width_of(&first) <= 54, "{first}");
            // The last try: whole, in rows of at most 54 columns.
            let rest: Vec<String> = lines[1..]
                .iter()
                .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
                .collect();
            assert!(rest.iter().all(|l| width_of(l) <= 54), "{rest:?}");
            let joined = rest.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
            assert_eq!(
                joined,
                "last try: the C ends or prints differently from one run to the next"
            );
        }
    }

    /// A measured row shows its own numbers in the C row's form, then its
    /// answer: lz4's three rows as the person saw them (2026-11-29), with
    /// and without memory, and in a narrow pane memory goes first, then the
    /// CPU time, never the answer. An out-of-date row keeps its short form.
    #[test]
    fn a_measured_row_shows_its_numbers_beside_its_answer() {
        let app = app_of("targets/zopfli", "speed-numbers");
        let app = write_speed_golden(&app);
        let mut row = app
            .speed
            .row(&crate::speed::SideKey::C, "big-text")
            .unwrap()
            .clone();
        row.words.details.clear();
        row.workload = "hc12-big".into();
        let line = |row: &crate::speed::SpeedRow, width: usize| -> String {
            speed_row_lines(row, &speed::RowMark::None, "hc12-big".len() + 2, width, &[])[0]
                .spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect()
        };
        let set = |row: &mut crate::speed::SpeedRow, numbers: &[&str], wide: &str, short: &str| {
            row.words.numbers = numbers.iter().map(|s| s.to_string()).collect();
            row.words.wide = wide.into();
            row.words.short = short.into();
        };
        set(
            &mut row,
            &["CPU 3.13 s", "7.10 MB"],
            "slower 35 % (34–36 %)",
            "slower 35 % (34–36 %)",
        );
        assert_eq!(
            line(&row, 80),
            "  hc12-big  CPU 3.13 s · 7.10 MB · slower 35 % (34–36 %)"
        );
        assert_eq!(
            line(&row, 46),
            "  hc12-big  CPU 3.13 s · slower 35 % (34–36 %)"
        );
        assert_eq!(line(&row, 45), "  hc12-big  slower 35 % (34–36 %)");
        set(
            &mut row,
            &["CPU 2.31 s", "6.93 MB"],
            "about as fast (0.4 % less time)",
            "about as fast",
        );
        assert_eq!(
            line(&row, 80),
            "  hc12-big  CPU 2.31 s · 6.93 MB · about as fast (0.4 % less time)"
        );
        assert_eq!(line(&row, 30), "  hc12-big  about as fast");
        row.workload = "hc9-big".into();
        set(
            &mut row,
            &["CPU 1.25 s"],
            "can't tell: ±2.2 %",
            "can't tell: ±2.2 %",
        );
        assert_eq!(
            line(&row, 80),
            "  hc9-big   CPU 1.25 s · can't tell: ±2.2 %"
        );
        // Out of date: today's words, the numbers left out.
        row.out_of_date = vec!["your workload changed".into()];
        assert_eq!(
            line(&row, 80),
            "  hc9-big   can't tell: ±2.2 % · out of date: your workload changed"
        );
        // The whole Speed view, from the stored rows: u001's slower row
        // gives the Rust's own CPU time and memory.
        let mut app = write_speed_results(&app, false);
        app.select(Selection::Speed);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains(
                "big-text    CPU 1.29 s against 1.22 s · 12.4 MB · slower 6.2 % (5.6–6.8 %)"
            ),
            "{screen}"
        );
        // The C row as before.
        assert!(
            screen.contains("big-text    CPU 1.22 s · 12.4 MB"),
            "{screen}"
        );
    }

    /// While a measurement runs, the Next line says what is happening and
    /// how far it is, in the count the tree's Speed row gives.
    #[test]
    fn the_next_line_while_measuring_says_how_far_it_is() {
        let app = app_of("targets/zopfli", "speed-measuring");
        let mut app = write_speed_results(&app, false);
        assert_eq!(app.speed.label(), "Speed (1 of 1)");
        app.speed.measuring = true;
        app.select(Selection::Speed);
        let speed_next = |app: &App| app.advice(&Selection::Speed).unwrap().text;
        let next = app.advice(&Selection::Speed).unwrap();
        assert_eq!(
            next.text,
            "measuring speed — 1 of 1 piece measured; rows appear as each finishes"
        );
        assert_eq!(next.action, None);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains(
                "Next: Measuring speed — 1 of 1 piece measured; rows appear as each finishes"
            ),
            "{screen}"
        );
        assert!(!screen.contains("Nothing to do"), "{screen}");
        app.speed.group = crate::speed::Group::Units { measured: 2, of: 8 };
        assert_eq!(
            speed_next(&app),
            "measuring speed — 2 of 8 pieces measured; rows appear as each finishes"
        );
        app.speed.group = crate::speed::Group::NotYetRun;
        assert_eq!(
            speed_next(&app),
            "measuring speed — rows appear as each finishes"
        );
        // Done: the usual words again.
        app.speed.measuring = false;
        app.speed.group = crate::speed::Group::Units { measured: 1, of: 1 };
        assert!(!speed_next(&app).starts_with("measuring speed"));
    }

    /// Help's glossary has an entry for each can't-tell short form, each
    /// with its own next step (more runs only where they can settle it).
    #[test]
    fn the_glossary_names_each_kind_of_cant_tell() {
        let (rows, _) = help_rows(1000, true, None, "", false);
        let help: String = rows
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
                    + "\n"
            })
            .collect();
        for (short, next) in [
            ("can't tell: ±", "measure again with 31 runs"),
            ("can't tell: slow cores", "may have been busy"),
            ("can't tell: too few", "measure again"),
            (
                "short run: can't tell",
                "use a bigger input; more runs will not settle it",
            ),
            ("no clear diff ±", "31 runs found no difference"),
        ] {
            let line = help
                .lines()
                .find(|l| l.trim_start().starts_with(short))
                .unwrap_or_else(|| panic!("{short}: {help}"));
            assert!(line.contains(next), "{line}");
        }
        assert!(help.contains("at least 95 % sure"), "{help}");
        assert!(!help.contains("surely"), "{help}");
    }

    /// A unit the program as it stands left out with its crate's digest
    /// (its own link failed) is judged by that crate — hashed even with no
    /// results file of its own, as after an as-it-stands-only measure.
    #[test]
    fn a_unit_left_out_is_judged_by_its_own_crate() {
        use harness_core::perf::results::{self as res, LeftOut};
        let app = app_of("targets/zopfli", "speed-left-out");
        let app = write_speed_results(&app, false);
        let root = app.config.target.clone();
        let id = "u001-katajainen";
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        let path = res::program_path(&perf);
        let mut program = res::read_program(&path).unwrap().unwrap();
        for r in &mut program.as_it_stands {
            let held = r.inputs.units.take().unwrap();
            r.inputs.units = Some(Vec::new());
            r.inputs.left_out.as_mut().unwrap().push(LeftOut {
                id: id.into(),
                crate_digest: held[0].crate_digest.clone(),
                reason: "does-not-link".into(),
            });
        }
        res::write_program(&path, &program).unwrap();
        std::fs::remove_file(res::unit_path(&perf, id)).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        assert!(app.snapshot.perf.crates.contains_key(id));
        for r in &app.speed.program_rows {
            assert!(r.out_of_date.is_empty(), "{:?}", r.out_of_date);
        }
    }

    /// The inputs the cockpit hashes (§3.11): never while a perf run holds
    /// the lock — the holder read inside `Snapshot::load` —, "can't check"
    /// past the load's budget, and perf's own words for an input it refuses
    /// (the target still opens).
    #[test]
    fn the_cockpit_hashes_no_input_while_measuring_and_says_what_it_cannot_check() {
        use crate::perfread::InputNow;
        use crate::speed::SideKey;
        let app = app_of("targets/zopfli", "speed-inputs");
        let app = write_speed_results(&app, false);
        let root = app.config.target.clone();
        let lock = harness_core::ledger::Ledger::new(&root).lock_path();
        let holder = |command: &str| {
            format!(
                "{{\"pid\":{},\"command\":\"{command}\",\"started\":\"2026-09-25T00:00:00Z\"}}\n",
                std::process::id()
            )
        };
        let big = |app: &App| app.speed.row(&SideKey::C, "big-text").unwrap().clone();
        std::fs::write(
            &lock,
            holder(&format!("{} --target .", harness_core::perf::PERF_RUN_LOCK)),
        )
        .unwrap();
        std::fs::write(root.join("bench/big.txt"), "changed while measuring").unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        assert!(app.snapshot.perf.measuring);
        assert_eq!(
            app.snapshot.perf.inputs["big-text"],
            InputNow::WhileMeasuring
        );
        assert!(
            matches!(app.snapshot.perf.inputs["many-small"], InputNow::Digest(_)),
            "unchanged: its cached digest"
        );
        assert_eq!(big(&app).out_of_date, ["can't check while measuring"]);
        assert_eq!(big(&app).out_of_date_tokens, ["measuring"]);
        app.select(Selection::Speed);
        // Said once, on the Next line.
        let wide = text(&render(&mut app, 200, 40));
        assert!(wide.contains("Next: Measuring speed — "), "{wide}");
        assert_eq!(wide.matches("rows appear as each").count(), 1, "{wide}");
        let screen = text(&render(&mut app, 80, 40));
        assert!(
            !screen.contains("The harness is measuring speed now"),
            "{screen}"
        );
        // The summary says what runs in the screen's words, never the
        // command.
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 120, 60));
        let busy: Vec<&str> = screen
            .lines()
            .filter_map(|l| l.split("││").nth(1))
            .map(|l| l.trim_end_matches('│').trim())
            .filter(|l| l.starts_with("Busy:"))
            .collect();
        assert_eq!(busy, ["Busy: measuring speed"], "{screen}");
        assert!(
            !screen.contains('`') && !screen.contains("perf run"),
            "{screen}"
        );
        // Another writer is no perf run: the input is hashed.
        std::fs::write(&lock, holder("verify u001-katajainen")).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        assert!(!app.snapshot.perf.measuring);
        assert_eq!(big(&app).out_of_date_tokens, ["workload"]);
        std::fs::remove_file(&lock).unwrap();
        // Past the load's budget: "can't check", the row's digest kept.
        let mut snapshot = app.snapshot.clone();
        snapshot
            .perf
            .inputs
            .insert("big-text".into(), InputNow::TooLarge);
        let model = crate::speed::build(&snapshot);
        let row = model.row(&SideKey::C, "big-text").unwrap();
        assert_eq!(
            row.out_of_date,
            ["can't check: inputs too large to hash here"]
        );
        assert_eq!(row.out_of_date_tokens, ["too-large"]);
        // An input perf refuses (over 64 MiB): its words, unread; the
        // target opens.
        std::fs::File::create(root.join("bench/huge.bin"))
            .unwrap()
            .set_len(harness_core::perf::workloads::MAX_INPUT_BYTES + 1)
            .unwrap();
        let workloads = harness_core::perf::workloads::workloads_path(
            &harness_core::ledger::Ledger::new(&root),
        );
        let text = std::fs::read_to_string(&workloads).unwrap();
        std::fs::write(&workloads, text.replace("bench/big.txt", "bench/huge.bin")).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        assert_eq!(
            big(&app).out_of_date,
            ["bench/huge.bin is over 64 MiB — use a smaller input"]
        );
        assert_eq!(big(&app).out_of_date_tokens, ["input-unusable"]);
    }

    /// Day one (§3.6): the C alone measured before a plan is judged as any
    /// row is; without facts only the C (and the units the program as it
    /// stands holds) go unchecked, and the header says so.
    #[test]
    fn the_c_alone_is_judged_before_a_plan() {
        use crate::speed::SideKey;
        let app = app_of("targets/zopfli", "speed-day-one");
        let app = write_speed_results(&app, false);
        let root = app.config.target.clone();
        std::fs::remove_file(root.join("migration/plan.toml")).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        assert_eq!(
            app.snapshot.note.as_deref(),
            Some(crate::model::no_plan("migration").as_str())
        );
        let big = |app: &App| app.speed.row(&SideKey::C, "big-text").unwrap().clone();
        assert!(
            big(&app).out_of_date.is_empty(),
            "{:?}",
            big(&app).out_of_date
        );
        std::fs::write(root.join("bench/big.txt"), "another input").unwrap();
        let app = crate::app::tests::app_of_path(&root);
        assert_eq!(big(&app).out_of_date, ["your workload changed"]);
        // Without facts: the C cannot be hashed here; the rest is judged.
        std::fs::remove_file(root.join("migration/facts.jsonl")).unwrap();
        let app = crate::app::tests::app_of_path(&root);
        assert_eq!(big(&app).out_of_date_tokens, ["workload"]);
        assert!(
            app.speed
                .header
                .iter()
                // The program as it stands is stored too: its held units
                // are not checked either, said in the same line.
                .any(|h| h
                    == "the C and the pieces the program as it stands holds are not checked \
                        here: not scanned — Scan the project"),
            "{:?}",
            app.speed.header
        );
    }

    /// Measure is greyed in the words `perf run` refuses with: the
    /// workloads file's state (§3.1), an interrupted Accept (§3.2), and the
    /// program as it stands's 31 runs with one measurable unit (§3.10).
    #[test]
    fn measure_is_greyed_with_perfs_own_words() {
        use harness_core::perf::results as res;
        use harness_core::perf::workloads::{self as wl, WorkloadsState};
        if !cfg!(target_os = "macos") {
            return; // greyed "macOS only" first.
        }
        let greyed = |app: &mut App, sel: Selection, label: &str| -> Option<String> {
            app.select(sel);
            app.menu_items()
                .into_iter()
                .find(|i| i.label == label)
                .unwrap_or_else(|| panic!("{label}"))
                .greyed
        };
        let mut app = app_of("targets/zopfli", "speed-greyed");
        let root = app.config.target.clone();
        assert_eq!(
            greyed(&mut app, Selection::Speed, "Measure speed"),
            WorkloadsState::NoFile.cockpit_blocker("migration")
        );
        let dir = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&root));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("workloads.toml"), wl::STARTER).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        assert_eq!(
            greyed(&mut app, Selection::Speed, "Measure speed"),
            WorkloadsState::NoWorkload.blocker("migration")
        );
        std::fs::write(
            dir.join("workloads.toml"),
            "schema_version = 1\n[[workload]]\nid = \"w\"\nruns = 99\n",
        )
        .unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        let words = greyed(&mut app, Selection::Speed, "Measure speed").unwrap();
        assert_eq!(
            Some(words.clone()),
            wl::load(&harness_core::ledger::Ledger::new(&root))
                .unwrap()
                .cockpit_blocker("migration")
        );
        assert!(
            words.contains("workloads.toml line 4, column")
                && words.ends_with("— fix it, or Edit the workloads file"),
            "{words}"
        );
        // An interrupted Accept: perf's own words for it.
        write_speed_results(&app, false);
        let id = "u001-katajainen";
        let marker = root
            .join("migration/units")
            .join(id)
            .join(".promote-a-1234");
        std::fs::create_dir_all(&marker).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        assert_eq!(
            greyed(
                &mut app,
                Selection::Unit(id.into()),
                "Measure this piece's speed"
            )
            .as_deref(),
            Some(
                "an Accept of a-1234 was interrupted — Re-check with the judge to finish or undo \
                 it; Measure does not"
            )
        );
        std::fs::remove_dir(&marker).unwrap();
        // The program as it stands asks for 31 runs, but only one unit is
        // measurable: perf would build everything, then refuse.
        let path = res::program_path(&dir);
        let mut program = res::read_program(&path).unwrap().unwrap();
        for (i, r) in program.as_it_stands[0]
            .other
            .as_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            let f = if i % 2 == 0 { 0.88 } else { 1.14 };
            r.cycles = Some((3.9e9 * f) as u64);
            r.p_cycles = r.cycles;
        }
        res::write_program(&path, &program).unwrap();
        let mut app = crate::app::tests::app_of_path(&root);
        assert_eq!(app.speed.measurable, [id]);
        assert_eq!(
            app.speed.more_runs(&crate::speed::SideKey::AsItStands),
            ["big-text"]
        );
        assert_eq!(
            greyed(
                &mut app,
                Selection::Speed,
                "Measure the program as it stands again with 31 runs"
            )
            .as_deref(),
            Some(
                "the program as it stands needs two verified pieces — with one, that piece's own \
                 row measures the same program"
            )
        );
    }

    /// The committed zopfli (the dogfood): its features, its map, u001
    /// verified on them.
    #[test]
    fn the_committed_zopfli_features_are_mapped_and_hold() {
        let mut app = crate::app::tests::app_of("targets/zopfli", "feat-dogfood");
        app.select(Selection::Features);
        let screen = text(&render(&mut app, 160, 40));
        if harness_core::features::platform() != "macos-aarch64" {
            // The committed map was made on macOS (aarch64).
            assert!(screen.contains("made on another platform"), "{screen}");
            return;
        }
        assert!(app.features.map.current());
        for line in [
            "◉ Compress to gzip  holds so far · 1 of 10 pieces",
            "◉ Compress to raw deflate  holds so far · 1 of 9 pieces",
            "◌ Show the help  still all C",
            "◌ Report a missing file  still all C",
            "Your features ran 108 of the 111 functions the map watches.",
        ] {
            assert!(screen.contains(line), "{line}\n{screen}");
        }
        // The selected feature's mark, said in words (pass 1 of the
        // 2026-10-18 critique).
        let id_of = |app: &App, name: &str| {
            app.features
                .features
                .iter()
                .find(|f| f.name == name)
                .map(|f| f.id.clone())
                .unwrap()
        };
        let help = id_of(&app, "Show the help");
        app.select(Selection::Feature(help));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("◌ still all C: none of the pieces it runs is in Rust yet"),
            "{screen}"
        );
        let gzip = id_of(&app, "Compress to gzip");
        app.select(Selection::Feature(gzip));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains(
                "◉ runs Rust now: 1 of its 10 pieces is in Rust, and each passed this feature's \
                 checks"
            ),
            "{screen}"
        );
        // Nothing to do on it: the tool's step, naming its piece.
        assert!(screen.contains("Next: Open u-cache, "), "{screen}");
        // The summary: counts only, no dense parenthetical.
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Features: 7 — 5 hold so far, 2 still all C\u{20}"),
            "{screen}"
        );
        assert!(!screen.contains("watched functions"), "{screen}");
        assert!(!screen.contains("swapped in)"), "{screen}");
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("the judge says green, up to date\u{20}"),
            "no marker on a verdict that covers today's features: {screen}"
        );
        assert!(!screen.contains("your features:"), "{screen}");
        assert!(
            screen.contains("5 of your features run it · all passed — see Features"),
            "{screen}"
        );
        // Review C7: a narrow View keeps the result, right after the id.
        app.select(Selection::Feature("gzip".into()));
        let screen = text(&render(&mut app, 80, 40));
        assert!(screen.contains("u001-katajainen  ✓ passed"), "{screen}");
        // Review C8: a unit still in C is not "not re-checked".
        app.select(Selection::Unit("u-zopfli_bin".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("of your features run it · still C"),
            "{screen}"
        );
        assert!(!screen.contains("not re-checked"), "{screen}");
        let path = harness_core::features::features_path(&harness_core::ledger::Ledger::new(
            &app.config.target,
        ));
        let text_now = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text_now.replace("\"--i1\"", "\"--i2\"")).unwrap();
        let mut app = crate::app::tests::app_of_path(&app.config.target);
        assert!(!app.features.map.current());
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, 200, 40));
        assert!(
            screen.contains("your features: not checked since you changed them — Re-check it"),
            "{screen}"
        );
        // Review C14: its feature checks ran an earlier features file.
        assert!(
            screen.contains("(from an earlier features file)"),
            "{screen}"
        );
        // Review C6: what the last map says, said as the last map's.
        app.select(Selection::Features);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("In the last map, your features ran 108 of the 111 functions"),
            "{screen}"
        );
        assert!(!screen.contains("functions no feature ran"), "{screen}");
    }

    /// A scenario that prints nothing to stdout "compares little" — unless
    /// its C run left files in its folder, which are compared too
    /// (2026-11-29).
    #[test]
    fn a_scenario_that_leaves_files_does_not_compare_little() {
        let mut app = zopfli_with_features("feat-files-left", FEATURES_TOML);
        let read = crate::load::read(&app.config.target).unwrap();
        let now = read.map_now.expect("today's inputs");
        let record = |s: &str, files_left: u64| harness_core::features::ScenarioRecord {
            feature: if s == "text" { "gzip" } else { "help" }.into(),
            scenario: s.into(),
            end: "exit 0".into(),
            stdout_bytes: 0,
            stderr_bytes: 0,
            stderr_head: String::new(),
            stable: true,
            probe_agrees: true,
            noted: "complete".into(),
            reason: None,
            functions: vec![("src/zopfli/zopfli_bin.c".into(), "main".into())],
            files_left,
        };
        let screen_of = |app: &mut App, files_left: u64| {
            let map = harness_core::features::FeatureMap {
                schema: harness_core::features::MAP_SCHEMA_NAME.into(),
                schema_version: 1,
                inputs: now.clone(),
                unwatched: vec![],
                unwatched_reasons: Vec::new(),
                scenarios: vec![record("text", files_left), record("flag", 0)],
            };
            std::fs::write(
                harness_core::features::map_path(&harness_core::ledger::Ledger::new(
                    &app.config.target,
                )),
                map.to_bytes().unwrap(),
            )
            .unwrap();
            *app = crate::app::tests::app_of_path(&app.config.target);
            app.select(Selection::Feature("gzip".into()));
            text(&render(app, 160, 40))
        };
        let screen = screen_of(&mut app, 0);
        assert!(screen.contains("it compares little"), "{screen}");
        let screen = screen_of(&mut app, 2);
        assert!(!screen.contains("compares little"), "{screen}");
    }

    /// Review C5/C6/C10/C12/C14 and fix check N5: an incomplete map makes no
    /// negative claim, a crashed scenario is no check, Help says the rest.
    #[test]
    fn an_incomplete_map_makes_no_negative_claim() {
        let mut app = zopfli_with_features("feat-incomplete", FEATURES_TOML);
        let read = crate::load::read(&app.config.target).unwrap();
        let now = read.map_now.expect("today's inputs");
        let record = |f: &str, s: &str, end: &str, noted: &str, funcs: Vec<(&str, &str)>| {
            harness_core::features::ScenarioRecord {
                feature: f.into(),
                scenario: s.into(),
                end: end.into(),
                stdout_bytes: 1,
                stderr_bytes: 0,
                stderr_head: String::new(),
                stable: true,
                probe_agrees: true,
                noted: noted.into(),
                reason: (noted != "complete").then(|| "none written".to_string()),
                functions: funcs
                    .into_iter()
                    .map(|(a, b)| (a.into(), b.into()))
                    .collect(),
                files_left: 0,
            }
        };
        let map = harness_core::features::FeatureMap {
            schema: harness_core::features::MAP_SCHEMA_NAME.into(),
            schema_version: 1,
            inputs: now,
            unwatched: vec![],
            unwatched_reasons: Vec::new(),
            scenarios: vec![
                record("gzip", "text", "exit 0", "unavailable", vec![]),
                record(
                    "help",
                    "flag",
                    "signal 11",
                    "complete",
                    vec![("src/zopfli/zopfli_bin.c", "main")],
                ),
            ],
        };
        std::fs::write(
            harness_core::features::map_path(&harness_core::ledger::Ledger::new(
                &app.config.target,
            )),
            map.to_bytes().unwrap(),
        )
        .unwrap();
        app = crate::app::tests::app_of_path(&app.config.target);
        assert!(app.features.map.current() && !app.features.complete);
        app.select(Selection::Features);
        let screen = text(&render(&mut app, 160, 40));
        assert!(!screen.contains("functions no feature ran"), "{screen}");
        assert!(
            screen.contains("its pieces not known (map incomplete)"),
            "{screen}"
        );
        app.select(Selection::Feature("gzip".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("(not known — the map has no usable notes for it)"),
            "{screen}"
        );
        assert!(!screen.contains("Only this feature runs"), "{screen}");
        app.select(Selection::Feature("help".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("it did not exit (signal 11) — it cannot be a check"),
            "{screen}"
        );
        assert!(!screen.contains("compares little"), "{screen}");
        app.select(Selection::Function(
            "src/zopfli/katajainen.c".into(),
            "ZopfliLengthLimitedCodeLengths".into(),
        ));
        let screen = text(&render(&mut app, 160, 40));
        assert!(!screen.contains("Run by none"), "{screen}");
        let (help, _) = help_rows(160, false, None, "", false);
        // Wrapped lines, read as one text.
        let help: String = help
            .iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for words in [
            "see its pieces: they differ",
            harness_core::features::SkipReason::CSideUnstable.words(),
            "[[scenario]] table per",
        ] {
            assert!(help.contains(words), "{words}\n{help}");
        }
    }

    #[test]
    fn features_start_with_a_map_then_a_re_check() {
        let mut app = zopfli_with_features("feat-next", FEATURES_TOML);
        let next = app.next_step().expect("a next step");
        assert!(next.text.starts_with("Map the features"), "{}", next.text);
        assert_eq!(
            next.action,
            Some(crate::menu::Action::Act(crate::app::Act::MapFeatures))
        );
        let mut items = app.menu_items();
        let map = items
            .iter()
            .find(|i| i.label == "Map the features")
            .expect("the project menu offers it");
        assert!(map.greyed.is_none(), "{:?}", map.greyed);
        let argv = crate::app::tests::strs(&map.pending.as_ref().unwrap().argv);
        assert_eq!(
            argv,
            [
                crate::app::tests::HARNESS,
                "--json",
                "features",
                "map",
                &format!("--target={}", app.config.target.display())
            ]
        );
        // The menu puts it first, with the Next step as its reason.
        assert_eq!(
            crate::menu::recommend(&mut items, Some(&next)).as_deref(),
            Some("Map the features")
        );
        assert_eq!(items[0].label, "Map the features");
        // Mapped: u001 has Rust, and its verdict predates the features.
        write_current_map(&app);
        app = crate::app::tests::app_of_path(&app.config.target);
        assert!(app.features.map.current());
        // The tool's Next step: every piece behind, in one Re-check.
        let next = app.next_step().expect("a next step");
        assert_eq!(next.text, "Re-check the 1 piece not yet checked");
        let behind = Some(crate::menu::Action::Act(crate::app::Act::RecheckBehind));
        assert_eq!(next.action, behind);
        assert_eq!(app.behind_pieces(), ["u001-katajainen"]);
        // Its item, on the tool's row and the Features row, recommended.
        let label = "Re-check the 1 piece not yet checked";
        for sel in [Selection::Project, Selection::Features] {
            app.select(sel.clone());
            let next = app.advice(&sel).expect("a next step");
            assert_eq!(next.action, behind, "{sel:?}: {}", next.text);
            let mut items = app.menu_items();
            let it = items
                .iter()
                .find(|i| i.label == label)
                .unwrap_or_else(|| panic!("{sel:?}: {items:#?}"));
            assert!(it.greyed.is_none(), "{:?}", it.greyed);
            let pending = it.pending.as_ref().unwrap();
            assert_eq!(pending.label, "Re-check 1 piece");
            assert_eq!(
                crate::app::tests::strs(&pending.argv),
                [
                    crate::app::tests::HARNESS,
                    "--json",
                    "verify",
                    "--behind",
                    &format!("--target={}", app.config.target.display())
                ]
            );
            assert_eq!(
                crate::menu::recommend(&mut items, Some(&next)).as_deref(),
                Some("Re-check the 1 piece not yet checked")
            );
            assert_eq!(items[0].label, label);
        }
        // Not on a feature's own row.
        app.select(Selection::Feature("help".into()));
        assert!(!app.menu_items().iter().any(|i| i.label == label));
        // Enter on the tool's row: the menu opens on it; Enter again opens
        // its dialog.
        app.select(Selection::Project);
        crate::app::tests::code(&mut app, KeyCode::Enter);
        let crate::app::Mode::Menu(m) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert_eq!(m.items[m.focus].label, label);
        crate::app::tests::code(&mut app, KeyCode::Enter);
        let crate::app::Mode::Dialog(c) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert_eq!(c.title, "Re-check the 1 piece not yet checked?");
        assert!(
            matches!(&c.purpose, crate::app::Purpose::Act(p) if p.act == crate::app::Act::RecheckBehind)
        );
        crate::app::tests::code(&mut app, KeyCode::Esc);
        app.mode = crate::app::Mode::Normal;
        // The unit's screen: the marker on its verdict line, the features line.
        app.select(Selection::Unit("u001-katajainen".into()));
        let screen = text(&render(&mut app, 220, 40));
        assert!(
            screen.contains("your features: not checked on this piece yet"),
            "{screen}"
        );
        assert!(
            screen.contains("1 of your features runs it · 1 not re-checked"),
            "{screen}"
        );
        // The Features view: gzip needs a re-check; help is all C.
        app.select(Selection::Features);
        let screen = text(&render(&mut app, 160, 40));
        // Every unit with Rust counts: help needs the re-check too (§8.2 F3).
        assert!(
            screen.contains("↻ Compress to gzip  needs a re-check"),
            "{screen}"
        );
        assert!(
            screen.contains("2 pieces · 1 not re-checked · 1 still C"),
            "{screen}"
        );
        assert!(
            screen.contains("↻ Show the help  needs a re-check"),
            "{screen}"
        );
        assert!(screen.contains("1 piece · 1 still C"), "{screen}");
        assert!(screen.contains("Your features ran 2 of the"), "{screen}");
        // Review C3: help touches only a C unit, yet needs the re-check of
        // u001 — its View names it, a link; the summary counts it.
        app.select(Selection::Feature("help".into()));
        let mut links = Vec::new();
        let lines = feature_view(&app, "help", 160, &mut links);
        let screen: String = lines.iter().map(|l| format!("{l}\n")).collect();
        // The re-check said once, in the Next step (the whole-journey
        // check, item 12); the unit below is its link.
        assert!(
            screen.contains("Next: Open u001-katajainen below, then Re-check"),
            "{screen}"
        );
        assert_eq!(screen.matches("Re-check").count(), 1, "{screen}");
        assert_eq!(
            screen.matches("re-check").count(),
            1,
            "the state line: {screen}"
        );
        assert!(
            links
                .iter()
                .any(|(_, sel)| *sel == Selection::Unit("u001-katajainen".into())),
            "{links:?}"
        );
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Features: 2 — 2 need a re-check"),
            "{screen}"
        );
        assert!(screen.contains("1 piece not re-checked"), "{screen}");

        // §8.4/§8.5: the acts' cards (`i` in their dialogs, §9.5) say what
        // the features do.
        let words = |app: &App, act, unit, attempt| {
            let p = app.act_argv(act, unit, attempt, None).expect("pending");
            app.act_words(&p).1.join("\n")
        };
        let recheck = words(&app, crate::app::Act::Verify, Some("u001-katajainen"), None);
        assert!(
            recheck.contains("It also runs your 2 feature scenarios"),
            "{recheck}"
        );
        assert!(
            recheck.contains("1 of your features runs it · 1 not re-checked"),
            "{recheck}"
        );
        let migrate = {
            let p = app
                .act_argv(
                    crate::app::Act::Modify,
                    Some("u001-katajainen"),
                    Some("a-d6b377fb9257"),
                    Some("keep it"),
                )
                .expect("pending");
            app.act_words(&p).1.join("\n")
        };
        assert!(
            migrate.contains("Each judged turn also runs your 2 feature scenarios."),
            "{migrate}"
        );
        let accept = words(
            &app,
            crate::app::Act::Accept,
            Some("u001-katajainen"),
            Some("a-ef81857896e5"),
        );
        assert!(
            accept.contains("Your features that run it: Compress to gzip."),
            "{accept}"
        );
        let scan = words(&app, crate::app::Act::Scan, None, None);
        assert!(
            scan.contains("A change in the C makes the features map out of date."),
            "{scan}"
        );
    }

    /// §7.2 step 3 and §8.5: the editor dialog's button names the editor;
    /// the menu focuses what the Features row's state asks for.
    #[test]
    fn the_features_menu_and_its_dialog_say_what_opens() {
        let mut app =
            crate::app::tests::app_of_without_features("targets/zopfli", "feat-openlabel");
        app.select(Selection::Features);
        app.open_menu();
        let crate::app::Mode::Menu(menu) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert!(
            menu.items[menu.focus]
                .label
                .starts_with("Write your features file"),
            "{:?}",
            menu.items[menu.focus]
        );
        app.mode = crate::app::Mode::Normal;
        app.start_features_edit();
        let crate::app::Mode::Dialog(c) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        let name = crate::app::features_edit::editor_name(&app.features_editor());
        assert!(
            c.dialog
                .buttons
                .iter()
                .any(|b| b.label == format!("Open {name}")),
            "{:?}",
            c.dialog.buttons
        );
        // With an error, Edit is focused.
        let mut app = zopfli_with_features("feat-focus-error", "schema_version = 1\nnope = 1\n");
        app.select(Selection::Features);
        app.open_menu();
        let crate::app::Mode::Menu(menu) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert!(
            menu.items[menu.focus]
                .label
                .starts_with("Edit the features file"),
            "{:?}",
            menu.items[menu.focus]
        );
    }

    #[test]
    fn a_features_file_with_an_error_is_a_row_and_a_sentence_not_a_failure() {
        let mut app = zopfli_with_features("feat-invalid", "schema_version = 1\nnope = 1\n");
        assert!(matches!(app.features.group, featmap::Group::Invalid(_)));
        let (glyph, _) = app.node_label(&Selection::Features);
        assert_eq!(glyph, "⚠");
        app.select(Selection::Features);
        let screen = text(&render(&mut app, 140, 30));
        assert!(screen.contains("Features (error)"), "{screen}");
        assert!(screen.contains("unknown key \"nope\""), "{screen}");
        assert!(screen.contains("Re-checks and"), "{screen}");
        assert!(
            !app.menu_items()
                .iter()
                .any(|i| i.label == "Map the features"),
            "nothing to map"
        );
    }

    #[test]
    fn a_unit_no_feature_reaches_says_so_only_from_a_current_complete_map() {
        let mut app = zopfli_with_features("feat-none-runs", FEATURES_TOML);
        app.select(Selection::Unit("u-cache".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("Which features run it: not known"),
            "{screen}"
        );
        write_current_map(&app);
        let mut app = crate::app::tests::app_of_path(&app.config.target);
        app.select(Selection::Unit("u-cache".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(
            screen.contains("None of your features runs this piece's functions"),
            "{screen}"
        );
    }

    /// A try of `unit`'s stopped at a hand-off, as the command line leaves
    /// it: its record in progress (a test program's when `driver`) and its
    /// request with no answer yet.
    fn waiting_try(app: &App, unit: &str, id: &str, driver: bool) {
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        let seed = app
            .snapshot
            .unit("u001-katajainen")
            .and_then(|u| u.attempts.first())
            .expect("u001's try")
            .record
            .clone();
        let record = harness_core::attempts::AttemptRecord {
            id: id.into(),
            unit: unit.into(),
            stage: driver.then(|| "driver".to_string()),
            outcome: "in-progress".into(),
            turns: vec![],
            candidate_digest: String::new(),
            promoted: false,
            seeded_from: None,
            steer_note: None,
            ..seed
        };
        let dir = if driver {
            harness_core::attempts::driver_attempt_dir(&ledger, unit, id)
        } else {
            harness_core::attempts::attempt_dir(&ledger, unit, id)
        };
        std::fs::create_dir_all(&dir).unwrap();
        record.store(&dir).unwrap();
        let traces = ledger
            .unit_dir(unit)
            .join(if driver { "driver-traces" } else { "traces" });
        std::fs::create_dir_all(&traces).unwrap();
        std::fs::write(traces.join("0badf00d.request.json"), "{}").unwrap();
    }

    /// The same try as a chat asked for it: its record carries the chat's
    /// label and its request waits under the chat's own traces folder.
    fn chat_left_try(app: &App, unit: &str, id: &str) {
        waiting_try(app, unit, id, false);
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        let dir = harness_core::attempts::attempt_dir(&ledger, unit, id);
        let mut record = harness_core::attempts::AttemptRecord::load(&dir).unwrap();
        record.requester = Some(harness_core::attempts::REQUESTER_CHAT.into());
        record.schema_version = harness_core::attempts::schema_version_for(Some("chat"));
        record.store(&dir).unwrap();
        let traces = ledger.unit_dir(unit).join("traces");
        let chat = traces.join(harness_core::attempts::CHAT_TRACES);
        std::fs::create_dir_all(&chat).unwrap();
        // Posed after its record was written, as a try's question is: an
        // older request is not the try's (`harness_core::waiting`).
        std::fs::remove_file(traces.join("0badf00d.request.json")).unwrap();
        std::fs::write(chat.join("0badf00d.request.json"), "{}").unwrap();
    }

    /// The person's screen of 2026-12-11 (u-houdini_html_u after a run
    /// whose chat ended its reply first, the cockpit started again): a try
    /// a chat asked for and left has no answer the person could write, so
    /// its Next step names no file and no command — it offers the try's
    /// Drop dialog, and Space opens it. Read at 80 columns.
    #[test]
    fn a_try_an_earlier_chat_left_offers_its_drop_not_a_file() {
        let mut app = app_of("targets/zopfli", "chat-left-try");
        crate::app::asks::tests::give_test_program(&mut app, "u-cache");
        let id = "a-0000000000e1";
        chat_left_try(&app, "u-cache", id);
        assert!(app.reload(true));
        let unit = Selection::Unit("u-cache".into());
        app.select(unit.clone());
        let next = app.advice(&unit).unwrap();
        assert_eq!(next.text, crate::next::LEFT_BY_A_CHAT_NEXT);
        assert_eq!(next.action, Some(crate::menu::Action::Act(Act::DropTry)));
        let screen = text(&render(&mut app, 80, 40));
        let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
        let flat = flat.replace("│ │", "").replace("││", "");
        assert!(
            flat.contains("Next: Drop the try an earlier chat left unfinished"),
            "{screen}"
        );
        assert!(!screen.contains("response.json"), "{screen}");
        assert!(!screen.contains("migrate command"), "{screen}");
        // The try's own row says the same.
        let sel = Selection::Attempt("u-cache".into(), id.into());
        assert_eq!(
            app.advice(&sel).unwrap().text,
            crate::next::LEFT_BY_A_CHAT_NEXT
        );
        // Space on the piece opens the Drop dialog of that try.
        app.select(unit);
        app.space();
        let Mode::Dialog(c) = &app.mode else {
            panic!("the Drop dialog")
        };
        assert_eq!(c.title, "Drop u-cache's waiting try?");
    }

    /// The screens of the person's run (u-lz4frame, both kinds of try):
    /// while the cockpit's chat answers a piece's open hand-off, every
    /// place that names the piece says the chat is answering — the tree
    /// row, the View's title, the state line, the Next step, the hint line
    /// and the chat's About line — and the View names no answer file and no
    /// command; once the chat's turn is over (or a Stop is ending it), the
    /// question is the person's again and today's words come back.
    #[test]
    fn a_piece_the_chat_answers_says_so_everywhere() {
        for (driver, id) in [(false, "a-0000000000c1"), (true, "d-0000000000c1")] {
            let tag = if driver {
                "chat-answers-d"
            } else {
                "chat-answers-a"
            };
            let tmp = crate::testutil::TmpDir::new(tag);
            let mut app = app_of("targets/zopfli", tag);
            waiting_try(&app, "u-cache", id, driver);
            assert!(app.reload(true));
            app.chat_on = true;
            app.chat_column = true;
            app.chat.test_live(&tmp.0, "claude-opus-5-5");
            let gen = app.chat.gen;
            app.asks.table.insert(
                id.into(),
                crate::app::asks::HandOff {
                    key: "0badf00d".into(),
                    gen,
                    act: "Make u-cache's test program".into(),
                    turn: Some(1),
                    unit: "u-cache".into(),
                },
            );
            app.select(Selection::Unit("u-cache".into()));
            let kind = if driver { "test program" } else { "Rust" };
            // The chat is in its turn: the chat's words, everywhere.
            assert!(app.chat_answering("u-cache"), "{kind}");
            let screen = text(&render(&mut app, 200, 50));
            for want in [
                "⚑ u-cache",
                "u-cache · the chat is answering",
                "⚑ u-cache the chat is answering",
                "Next: The chat is answering — nothing to do; Esc in the chat stops it",
                "the chat is answering its question.",
                "About: the piece u-cache (the chat is answering)",
            ] {
                assert!(screen.contains(want), "{kind}: {want}:\n{screen}");
            }
            assert!(
                !screen.contains("waiting for your answer"),
                "{kind}:\n{screen}"
            );
            // The View alone (the chat's own column folded: its greeting
            // names "migrate this" as an example).
            app.chat_column = false;
            let alone = text(&render(&mut app, 200, 50));
            app.chat_column = true;
            assert!(!alone.contains("Chat —"), "{kind}:\n{alone}");
            let view = app.pane_next(&app.selection).unwrap().text;
            for never in [".response.json", "gen-driver", "migrate"] {
                assert!(!view.contains(never), "{kind}: {never}: {view}");
                assert!(!alone.contains(never), "{kind}: {never}:\n{alone}");
            }
            // The project's Next step never sends the person to it, nor to
            // a new try beside it.
            let root = app.next_step().unwrap().text;
            assert!(
                root.starts_with("the chat is answering u-cache's question — nothing to do"),
                "{kind}: {root}"
            );
            // The try's own row says the same (a test program's try has no
            // row of its own in the tree).
            let (_, word) = app.node_label(&Selection::Attempt("u-cache".into(), id.into()));
            if !driver {
                assert!(word.starts_with("the chat is answering"), "{word}");
            }
            // A Stop on its way: no longer the chat's to promise.
            app.chat.stop();
            assert!(!app.chat_answering("u-cache"), "{kind}: stopping");
            // The turn over, the question still open: the person's again,
            // with today's words.
            app.chat.turn = false;
            assert!(!app.chat_answering("u-cache"), "{kind}: turn over");
            let screen = text(&render(&mut app, 200, 50));
            assert!(
                !screen.contains("the chat is answering"),
                "{kind}:\n{screen}"
            );
            assert!(
                screen.contains("⚑ u-cache waiting for your answer"),
                "{kind}:\n{screen}"
            );
            assert!(
                screen.contains("a try stopped to wait for your answer."),
                "{kind}:\n{screen}"
            );
            assert!(
                screen.contains("About: the piece u-cache (waiting for your answer)"),
                "{kind}:\n{screen}"
            );
            let advice = app.pane_next(&app.selection).unwrap();
            let next = advice.text;
            let command = if driver { "gen-driver" } else { "migrate" };
            assert!(
                next.starts_with("a try started on the command line waits for an answer you write")
                    && next.contains("0badf00d.response.json")
                    && next.ends_with("— or drop it and ask again here"),
                "{kind}: {next}"
            );
            assert!(
                advice
                    .card
                    .is_some_and(|c| c.contains(&format!("the same {command} command again"))),
                "{kind}"
            );
            let (_, word) = app.node_label(&Selection::Attempt("u-cache".into(), id.into()));
            if !driver {
                assert!(word.starts_with("waiting for your answer"), "{word}");
            }
            let root = app.next_step().unwrap().text;
            assert!(
                root.starts_with("u-cache waits for your answer"),
                "{kind}: {root}"
            );
        }
    }

    /// The person's run (u-lz4io, an Accept over accepted Rust): for the
    /// seconds a live Accept holds the ledger and the piece's verdict and
    /// status disagree, the piece is being accepted — its row, the View's
    /// header and its card say so, nothing says it needs attention, the
    /// harness's own command is not on screen, the tool's Next line sends
    /// the person nowhere, and the acts that change it wait, saying why.
    #[test]
    fn a_piece_being_accepted_is_no_false_alarm() {
        let mut app = app_of("targets/zopfli", "busy-accept");
        let id = "u001-katajainen";
        let (before, before_done, _) = crate::explain::piece_counts(&app);
        use crate::menu::Action;
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        // Mid-Accept: the verdict written, the status not yet.
        let plan = ledger.plan_path();
        let saved = std::fs::read_to_string(&plan).unwrap();
        std::fs::write(
            &plan,
            saved.replacen("status = \"verified\"", "status = \"pending\"", 1),
        )
        .unwrap();
        std::fs::write(
            ledger.lock_path(),
            format!(
                "{{\"pid\":{},\"command\":\"promote {id} a-75060e53adfc\",\
                 \"started\":\"2026-11-29T00:00:00Z\"}}\n",
                std::process::id()
            ),
        )
        .unwrap();
        assert!(app.reload(true));
        app.refresh_holder();
        let u = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == id)
            .unwrap();
        assert!(app.snapshot.units[u].report.write_in_flight.is_some());
        assert_eq!(
            app.files.units[u].state,
            UnitState::Busy(files::Busy::Accepting {
                attempt: "a-75060e53adfc".into()
            })
        );
        // Not counted as needing attention, nor done; it can move.
        assert_eq!(app.files.rollup("").attention, 0);
        assert_eq!(app.files.rollup("").migrated, 0);
        let (pieces, done, _) = crate::explain::piece_counts(&app);
        assert_eq!((pieces, done), (before, before_done - 1));
        // The tool's Next line: what is happening, nowhere to go.
        let next = app.next_step().unwrap();
        assert_eq!(next.text, format!("{id} is being accepted — nothing to do"));
        assert_eq!(next.action, None);
        app.select(Selection::Unit(id.into()));
        let screen = text(&render(&mut app, 200, 50));
        for want in [
            format!("… {id}"),
            format!(
                "… {id} being accepted — try a-7506 is checked before it becomes this piece's Rust"
            ),
            "Next: Nothing to do — wait a few seconds for it to finish".into(),
        ] {
            assert!(screen.contains(&want), "{want}:\n{screen}");
        }
        for never in ["⚠", "needs attention", "promote", "being written by"] {
            assert!(!screen.contains(never), "{never}:\n{screen}");
        }
        // The tree's row word.
        let (_, word) = app.node_label(&Selection::Unit(id.into()));
        assert_eq!(word, "being accepted");
        // The tool's summary: its Next line on screen, no alarm.
        app.select(Selection::Project);
        let summary = text(&render(&mut app, 200, 50));
        assert!(
            summary.contains(&format!("{id} is being accepted — nothing to do")),
            "{summary}"
        );
        assert!(!summary.contains("needs attention"), "{summary}");
        assert!(!summary.contains("⚠"), "{summary}");
        assert!(!summary.contains("promote"), "{summary}");
        // Its card.
        let card = crate::explain::explain(&app, &Selection::Unit(id.into())).card;
        assert!(
            card.contains(
                &"Now: it is being accepted — its new Rust is in place and the check result is \
                  being written; this takes a few seconds."
                    .to_string()
            ),
            "{card:#?}"
        );
        assert!(!card.iter().any(|l| l.contains("promote")), "{card:#?}");
        // Its menu: what would change it waits, in the state's own words.
        app.select(Selection::Unit(id.into()));
        let items = app.menu_items();
        let recheck = items
            .iter()
            .find(|i| i.action == Action::Act(Act::Verify))
            .expect("Re-check is offered");
        assert_eq!(
            recheck.greyed.as_deref(),
            Some("it is being accepted — wait for that to finish")
        );
        for it in items.iter().filter(|i| {
            matches!(
                i.action,
                Action::Act(_) | Action::Migrate | Action::GenDriver | Action::ChooseAttempt(_)
            )
        }) {
            assert_eq!(
                it.greyed.as_deref(),
                Some("it is being accepted — wait for that to finish"),
                "{}",
                it.label
            );
        }
        // Once it is done (the lock gone, the status written): itself again.
        std::fs::remove_file(ledger.lock_path()).unwrap();
        std::fs::write(&plan, &saved).unwrap();
        assert!(app.reload(true));
        assert!(matches!(
            app.files.units[u].state,
            UnitState::Migrated(_) | UnitState::OriginUnknown
        ));
    }

    /// The whole-journey check, item 7: a test program waiting for its
    /// answer is a waiting piece — the mark, the words, its answer file
    /// and the command to run again — at the test program's stage.
    #[test]
    fn a_test_program_waiting_for_its_answer_shows() {
        let mut app = app_of("targets/zopfli", "driver-waits");
        waiting_try(&app, "u-cache", "d-000000000001", true);
        assert!(app.reload(true));
        let u = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == "u-cache")
            .unwrap();
        assert_eq!(app.files.units[u].state, UnitState::Waiting);
        assert_eq!(
            crate::journey::unit_stage(&app.snapshot.units[u], &app.files.units[u].state),
            Some(6)
        );
        app.select(Selection::Unit("u-cache".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(screen.contains("⚑ u-cache"), "{screen}");
        assert!(screen.contains("waiting for your answer"), "{screen}");
        assert!(!screen.contains("◇ u-cache"), "{screen}");
        let next = app.advice(&app.selection).unwrap();
        assert!(
            next.text
                .starts_with("a try started on the command line waits for an answer you write")
                && next.text.contains("driver-traces/0badf00d.response.json")
                && next.text.ends_with("— or drop it and ask again here"),
            "{}",
            next.text
        );
        assert!(
            next.card
                .as_deref()
                .is_some_and(|c| c.contains("the same gen-driver command")),
            "{:?}",
            next.card
        );
    }

    /// A try with no question found (it may still be running elsewhere):
    /// Space goes to it and opens its menu, which offers to drop it (and
    /// Retry, when it may be asked again); a test program's try, which has
    /// no row, opens the piece's menu, which offers the same.
    #[test]
    fn a_try_that_has_not_finished_leads_to_its_menu() {
        let show = |what: &str, screen: &str| {
            if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
                eprintln!("── {what} ──\n{screen}");
            }
        };
        let mut app = app_of("targets/zopfli", "try-unfinished");
        crate::app::asks::tests::give_test_program(&mut app, "u-cache");
        let id = "a-000000000001";
        waiting_try(&app, "u-cache", id, false);
        let traces = harness_core::ledger::Ledger::new(&app.config.target)
            .unit_dir("u-cache")
            .join("traces");
        std::fs::remove_file(traces.join("0badf00d.request.json")).unwrap();
        assert!(app.reload(true));
        let unit = Selection::Unit("u-cache".into());
        app.select(unit.clone());
        let next = app.advice(&unit).unwrap();
        assert_eq!(
            next.text,
            "try a-0000 has not finished — it may still be running elsewhere; its menu offers to \
             drop it"
        );
        let at = Selection::Attempt("u-cache".into(), id.into());
        assert_eq!(next.at.as_ref(), Some(&at));
        assert!(next.choice);
        show(
            "an unfinished try: the piece, 80 columns",
            &text(&render(&mut app, 80, 30)),
        );
        app.focus = Focus::Files;
        app.space();
        assert_eq!(app.selection, at);
        let Mode::Menu(m) = &app.mode else {
            panic!("its menu: {:?}", app.mode)
        };
        let labels: Vec<&str> = m.items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"Drop the waiting try"), "{labels:?}");
        show(
            "Space: the try's menu, 80 columns",
            &text(&render(&mut app, 80, 30)),
        );
        app.mode = Mode::Normal;
        // A test program's try: no row of its own — the piece's menu.
        let mut app = app_of("targets/zopfli", "driver-unfinished");
        waiting_try(&app, "u-cache", "d-000000000001", true);
        let traces = harness_core::ledger::Ledger::new(&app.config.target)
            .unit_dir("u-cache")
            .join("driver-traces");
        std::fs::remove_file(traces.join("0badf00d.request.json")).unwrap();
        assert!(app.reload(true));
        app.select(unit.clone());
        let next = app.advice(&unit).unwrap();
        assert_eq!(
            next.text,
            "a try has not finished — it may still be running elsewhere; the piece's menu offers \
             to drop it"
        );
        app.focus = Focus::Files;
        app.space();
        let Mode::Menu(m) = &app.mode else {
            panic!("the piece's menu: {:?}", app.mode)
        };
        assert!(
            m.items
                .iter()
                .any(|i| i.action == crate::menu::Action::Act(Act::DropTry)),
            "{:?}",
            m.items.iter().map(|i| &i.label).collect::<Vec<_>>()
        );
    }

    /// A test program's hand-off this cockpit posed, waiting for the answer
    /// the person writes in its file: Space asks for the test program
    /// again, on that piece (its menu's item, which types the request into
    /// the chat).
    #[test]
    fn a_test_programs_hand_off_here_is_asked_again_with_space() {
        let tmp = crate::testutil::TmpDir::new("driver-awaits-here");
        let mut app = app_of("targets/zopfli", "driver-awaits-here");
        let id = "d-000000000001";
        waiting_try(&app, "u-cache", id, true);
        assert!(app.reload(true));
        app.chat_on = true;
        app.chat.test_live(&tmp.0, "claude-opus-5-5");
        app.chat.turn = false;
        let file = harness_core::ledger::Ledger::new(&app.config.target)
            .unit_dir("u-cache")
            .join("driver-traces/0badf00d.response.json");
        app.awaiting.push(crate::app::Awaiting {
            attempt: Some(id.into()),
            path: file,
            argv: Vec::new(),
            label: "Make the test program".into(),
            resume_hint: String::new(),
            response_present: false,
        });
        let unit = Selection::Unit("u-cache".into());
        app.select(unit.clone());
        let next = app.advice(&unit).unwrap();
        assert!(
            next.text.starts_with("waiting for your answer: ")
                && next
                    .text
                    .contains("write the reply there, then Make the test program again"),
            "{}",
            next.text
        );
        assert_eq!(next.action, Some(crate::menu::Action::GenDriver));
        let screen = text(&render(&mut app, 80, 30));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("── a test program's hand-off posed here, 80 columns ──\n{screen}");
        }
        app.focus = Focus::Files;
        app.space();
        assert_eq!(app.chat.input.text, "Make the test program for u-cache");
        assert_eq!(app.focus, Focus::Chat);
    }

    /// A model's answer cut short at its reply limit: the command line's
    /// sentence (the setting, the file, a value to try) is kept for its try
    /// when it ends here; the bottom line says it in plain words and that
    /// the card says what to raise; the try's card and the piece's card say
    /// the sentence; the try's Next line offers Retry.
    #[test]
    fn an_answer_cut_short_says_what_to_raise_on_the_card() {
        use std::os::unix::process::ExitStatusExt;
        let show = |what: &str, screen: &str| {
            if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
                eprintln!("── {what} ──\n{screen}");
            }
        };
        let mut app = app_of("targets/zopfli", "cut-short");
        crate::app::asks::tests::give_test_program(&mut app, "u-cache");
        let id = "a-00000000c0de";
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        let seed = app
            .snapshot
            .unit("u001-katajainen")
            .and_then(|u| u.attempts.first())
            .expect("u001's try")
            .record
            .clone();
        let record = harness_core::attempts::AttemptRecord {
            id: id.into(),
            unit: "u-cache".into(),
            outcome: "truncated".into(),
            provider: "anthropic".into(),
            provider_kind: "anthropic".into(),
            promoted: false,
            seeded_from: None,
            steer_note: None,
            requester: None,
            ..seed
        };
        let dir = harness_core::attempts::attempt_dir(&ledger, "u-cache", id);
        std::fs::create_dir_all(&dir).unwrap();
        record.store(&dir).unwrap();
        // The command that made it, as the cockpit reads it.
        let said = format!(
            "migrate: {} 8,192 tokens (max_tokens): set max_tokens = 16384 under [llm] (or \
             [llm.migrate], for this stage alone) in harness.toml and run again, or answer \
             through the hand-off (--provider external), which has no such limit",
            harness_core::config::REPLY_CUT_SHORT
        );
        let p = crate::app::Pending {
            act: Act::Retry,
            argv: vec!["harness".into(), "--json".into(), "migrate".into()],
            label: "Retry a-0000".into(),
            unit: Some("u-cache".into()),
            attempt: None,
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
            stdin: None,
        };
        app.on_spawned(&p);
        for line in [
            format!(r#"{{"k":"message","text":"migrate: u-cache attempt {id} -> TRUNCATED"}}"#),
            serde_json::json!({"k": "message", "text": said}).to_string(),
            format!(
                r#"{{"k":"attempt","unit":"u-cache","id":"{id}","outcome":"truncated","provider":"anthropic","model":"m","promoted":false,"promotion":"not promoted: not green"}}"#
            ),
            r#"{"k":"result","exit":3}"#.to_string(),
        ] {
            app.on_child_msg(crate::spawn::ChildMsg::event(crate::events::parse_line(
                &line,
            )));
        }
        let _ = app.on_child_exit(std::process::ExitStatus::from_raw(3 << 8));
        assert!(app.reload(true));
        let last = app.last.clone().unwrap_or_default();
        assert!(
            last.starts_with(
                "Retry a-0000 — the model's answer was cut short at its length limit; the piece's \
                 card (i) says what to raise ("
            ),
            "{last}"
        );
        let sentence = said
            .strip_prefix("migrate: t")
            .map(|rest| format!("T{rest}"))
            .unwrap();
        assert_eq!(app.cut_short.get(id), Some(&sentence));
        // The bottom line, at 80 columns: plain words, no setting's name.
        let unit = Selection::Unit("u-cache".into());
        app.select(unit.clone());
        app.notice = None;
        let screen = text(&render(&mut app, 80, 30));
        show("an answer cut short: the bottom line, 80 columns", &screen);
        assert!(!screen.contains("max_tokens"), "{screen}");
        // The try: its Next line, and its card with the sentence.
        let at = Selection::Attempt("u-cache".into(), id.into());
        let next = app.advice(&at).unwrap();
        assert_eq!(
            next.text,
            "the model's answer was cut short at its length limit — its card (i) says what to \
             raise; then Retry it"
        );
        assert_eq!(next.action, Some(crate::menu::Action::Act(Act::Retry)));
        let card = crate::explain::explain(&app, &at).card;
        assert!(card.contains(&sentence), "{card:#?}");
        app.select(at.clone());
        crate::app::tests::key(&mut app, 'i');
        show(
            "an answer cut short: the try's card, 80 columns",
            &text(&render(&mut app, 80, 30)),
        );
        app.mode = Mode::Normal;
        // The piece's card: its last try, in the sentence.
        let card = crate::explain::explain(&app, &unit).card;
        assert!(
            card.contains(&format!(
                "Its last try (a-0000): {}",
                said.strip_prefix("migrate: ").unwrap()
            )),
            "{card:#?}"
        );
        app.select(unit.clone());
        crate::app::tests::key(&mut app, 'i');
        show(
            "an answer cut short: the piece's card, 80 columns",
            &text(&render(&mut app, 80, 30)),
        );
        app.mode = Mode::Normal;
        // Not kept (a try another session made): the words, then where
        // the setting is.
        app.cut_short.clear();
        let card = crate::explain::explain(&app, &unit).card;
        assert!(
            card.contains(&format!(
                "Its last try (a-0000): {}.",
                crate::app::CUT_SHORT_WORDS
            )),
            "{card:#?}"
        );
        assert_eq!(
            app.cut_short_card(id, false),
            "Its length limit is the setting max_tokens under [llm] (or [llm.migrate], for this \
             stage alone) in harness.toml: raise it, then ask again."
        );
    }

    /// The whole-journey check, item 6: a Rust try that waits says the
    /// piece's waiting sentence on its own row and card — never "it has not
    /// finished", never "in 0 turns" — and the card ends with the pane's
    /// Next line (item 12).
    #[test]
    fn a_waiting_try_says_its_answer_file() {
        let mut app = app_of("targets/zopfli", "try-waits");
        crate::app::asks::tests::give_test_program(&mut app, "u-cache");
        let id = "a-000000000001";
        waiting_try(&app, "u-cache", id, false);
        assert!(app.reload(true));
        let sel = Selection::Attempt("u-cache".into(), id.into());
        app.select(sel.clone());
        let next = app.advice(&sel).unwrap().text;
        assert!(
            next.contains("traces/0badf00d.response.json")
                && next.ends_with("— or drop it and ask again here"),
            "{next}"
        );
        let card = crate::explain::explain(&app, &sel).card;
        assert!(!card.iter().any(|l| l.contains("0 turns")), "{card:?}");
        // The pane's Next line, then the card's own line under it.
        let line = app.pane_next(&sel).unwrap().line();
        assert!(card.iter().any(|l| l.starts_with(&line)), "{card:?}");
        assert!(
            card.last()
                .is_some_and(|l| l.contains("the same migrate command again")),
            "{card:?}"
        );
        let screen = text(&render(&mut app, 160, 40));
        assert!(!screen.contains("has not finished"), "{screen}");
    }

    /// The whole-journey check, item 8: the tool's journey stays on its
    /// earliest unfinished stage — a Re-check of a done piece is no reason
    /// to say "Step 8 of 8" while other pieces have no test program.
    #[test]
    fn the_tools_journey_is_at_its_earliest_unfinished_stage() {
        let app = zopfli_with_features("journey-earliest", FEATURES_TOML);
        write_current_map(&app);
        let mut app = crate::app::tests::app_of_path(&app.config.target);
        app.select(Selection::Project);
        let next = app.next_step().unwrap().text;
        assert_eq!(next, "Re-check the 1 piece not yet checked");
        assert!(
            app.journey()
                .short()
                .starts_with("Step 6 of 8: Test program"),
            "{}",
            app.journey().short()
        );
    }

    /// The whole-journey check, items 17 and 18: at 100 columns the key
    /// bar keeps `i what is this?`; Fold is offered only on a row with rows
    /// under it; a piece shows ▸ only when its Rust or its tries are there.
    #[test]
    fn the_key_bar_keeps_i_and_only_rows_with_children_fold() {
        let mut app = app("keys-100");
        let screen = text(&render(&mut app, 100, 30));
        assert!(screen.contains(" i what is this? "), "{screen}");
        let folds = |app: &App| {
            app.menu_items()
                .iter()
                .any(|i| i.label == "Fold" || i.label == "Unfold")
        };
        app.select(Selection::Features);
        assert!(!folds(&app), "Features (none yet) has nothing to fold");
        app.select(Selection::Units);
        assert!(folds(&app));
        let app = app_of("targets/zopfli", "fold-marks");
        let expandable = |id: &str| {
            app.rows
                .iter()
                .find(|r| r.selection() == Some(&Selection::Unit(id.into())))
                .map(|r| r.expandable)
                .unwrap()
        };
        assert!(!expandable("u-cache"), "no Rust, no tries: no ▸");
        assert!(expandable("u001-katajainen"));
    }

    /// The whole-journey check, item 17, under the owner's rule for rows
    /// (2026-12-15): a selected feature row never cuts its state word —
    /// whole, or its shorter word, or none (its mark says it) — and keeps
    /// its name whole before any word, at 100 and 80 columns.
    #[test]
    fn a_feature_row_never_cuts_its_state_word() {
        let text_ = format!(
            "{FEATURES_TOML}[[scenario]]\nfeature = \"gzip\"\nid = \"small\"\n\
             args = [\"-c\", \"{{input}}\"]\ninput = \"tests/small.txt\"\n"
        );
        let mut app = zopfli_with_features("feat-row-word", &text_);
        app.select(Selection::Feature("gzip".into()));
        for w in [100, 80] {
            let screen = text(&render(&mut app, w, 44));
            let row = screen
                .lines()
                .find(|l| l.split('│').nth(1).is_some_and(|f| f.contains("⚑ C")))
                .unwrap_or_else(|| panic!("{screen}"));
            let files = row.split('│').nth(1).unwrap_or(row).trim_end();
            // Its name (a phrase) whole, else cut between whole words, its
            // ending kept; its word never cut, or gone.
            assert!(files.contains("⚑ Compress"), "{w}: {row}");
            assert!(
                files.ends_with("a scenario cannot run")
                    || files.ends_with("can't run")
                    || files.ends_with(" gzip"),
                "{w}: {row}"
            );
            if w == 100 {
                assert!(files.contains("⚑ Compress to gzip"), "{w}: {row}");
            }
        }
    }

    /// The whole-journey check, item 3: before any Re-check, a scenario
    /// whose input file is missing is named with its own reason, never
    /// "differs between runs".
    #[test]
    fn a_scenario_that_cannot_run_is_named_with_its_reason() {
        let text = format!(
            "{FEATURES_TOML}[[scenario]]\nfeature = \"gzip\"\nid = \"small\"\n\
             args = [\"-c\", \"{{input}}\"]\ninput = \"tests/small.txt\"\n"
        );
        let mut app = zopfli_with_features("feat-input-missing", &text);
        app.select(Selection::Feature("gzip".into()));
        let mut links = Vec::new();
        let lines = feature_view(&app, "gzip", 160, &mut links);
        let screen: String = lines.iter().map(|l| format!("{l}\n")).collect();
        assert!(
            screen.contains(
                "Scenario small: its input tests/small.txt is not here — put the file back or \
                 change the scenario."
            ),
            "{screen}"
        );
        assert!(!screen.contains("differs between runs"), "{screen}");
    }

    /// The whole-journey check, item 2: a current map that is incomplete
    /// only because a scenario cannot run says what the others ran, and the
    /// way out — never "not known — map the features" right after a map.
    #[test]
    fn a_scenario_that_cannot_run_leaves_what_the_others_ran() {
        let app = zopfli_with_features("feat-cannot-run", FEATURES_TOML);
        write_map_with(&app, |m| {
            m.scenarios[1] = harness_core::features::ScenarioRecord::input_unusable(
                "help",
                "flag",
                harness_core::perf::workloads::InputUnusable::Missing,
            );
        });
        let mut app = crate::app::tests::app_of_path(&app.config.target);
        assert!(!app.features.complete);
        assert!(app.features.complete_but_cannot_run);
        let line = unit_features_line(&app, "u001-katajainen").unwrap();
        assert_eq!(
            line,
            "1 of your features runs it · 1 not re-checked — fix the scenario that cannot run (Features)"
        );
        app.select(Selection::Unit("u-cache".into()));
        let screen = text(&render(&mut app, 160, 40));
        assert!(!screen.contains("not known — map the features"), "{screen}");
        assert!(
            screen.contains("one that cannot run might — fix the scenario that cannot run"),
            "{screen}"
        );
        // A scenario not mapped at all is still not known.
        write_map_with(&app, |m| {
            m.scenarios.pop();
        });
        let app = crate::app::tests::app_of_path(&app.config.target);
        assert!(!app.features.complete_but_cannot_run);
        assert_eq!(
            unit_features_line(&app, "u-cache").as_deref(),
            Some("Which features run it: not known — map the features.")
        );
    }

    /// One scanned file is said in the singular.
    #[test]
    fn one_file_scanned_is_said_in_the_singular() {
        use crate::testutil::{file_list_tool, LZG_TOOL};
        let dir = file_list_tool("view-one-file");
        let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
        let mut app = App::new(
            crate::app::Config {
                target: dir.0.clone(),
                tool: Some(LZG_TOOL.into()),
                harness: Some(PathBuf::from(crate::app::tests::HARNESS)),
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            read,
        );
        app.snapshot.facts_state = Some(crate::model::FactsState {
            files: 1,
            stale: 0,
            stale_paths: Vec::new(),
        });
        let mut links = Vec::new();
        let said: String = summary(&app, 120, &mut links)
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
            .collect();
        assert!(said.contains("1 file scanned"), "{said}");
        assert!(!said.contains("1 files"), "{said}");
    }

    /// An accepted tool whose map digests differ from the project map's
    /// shows the "project changed" notice: on the project summary and in
    /// the notice row (docs/PROJECT-MAP-DESIGN.md §3.7).
    #[test]
    fn the_project_changed_notice_is_shown() {
        use crate::testutil::{file_list_tool, LZG_TOOL};
        let dir = file_list_tool("view-project-notice");
        let config = dir
            .0
            .join("migration/tools")
            .join(LZG_TOOL)
            .join("harness.toml");
        let stamped = std::fs::read_to_string(&config).unwrap().replace(
            "configuration = {",
            &format!(
                "map = {{ root_hash = \"blake3:{}\", inputs_hash = \"blake3:{}\" }}\n\
                 configuration = {{",
                "a".repeat(64),
                "b".repeat(64)
            ),
        );
        std::fs::write(&config, stamped).unwrap();
        std::fs::create_dir_all(dir.0.join("migration/map")).unwrap();
        std::fs::write(
            dir.0.join("migration/map/project-map.json"),
            format!(
                "{{\"root_hash\": \"blake3:{}\", \"inputs_hash\": \"blake3:{}\"}}",
                "c".repeat(64),
                "b".repeat(64)
            ),
        )
        .unwrap();
        let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
        let mut app = App::new(
            crate::app::Config {
                target: dir.0.clone(),
                tool: Some(LZG_TOOL.into()),
                harness: Some(PathBuf::from(crate::app::tests::HARNESS)),
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            read,
        );
        const SAYS: &str = "the project changed since this tool was accepted: run `harness \
                            project map`, then `accept` again";
        assert_eq!(app.snapshot.project_notice.as_deref(), Some(SAYS));
        let mut links = Vec::new();
        let said: String = summary(&app, 400, &mut links)
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
            .collect();
        assert!(said.contains(&format!("Project: {SAYS}")), "{said}");
        let row: String = notice_row(&app, 400)
            .spans
            .iter()
            .map(|s| s.content.to_string())
            .collect();
        assert_eq!(row, format!(" {SAYS}"));
        let screen = text(&render(&mut app, 200, 40));
        assert!(
            screen.contains("the project changed since this tool was accepted"),
            "{screen}"
        );
    }

    /// In a project of tools the screen names the tool open, on the title
    /// row; a project file outside it has a mark of its own (not the
    /// Features legend's `◌`), listed in the help's States, its label
    /// read whole on a narrow row.
    #[test]
    fn the_open_tool_is_named_and_its_outside_files_marked_apart() {
        use crate::testutil::{file_list_tool, LZG_TOOL};
        let dir = file_list_tool("view-tool-title");
        let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).unwrap();
        let mut app = App::new(
            crate::app::Config {
                target: dir.0.clone(),
                tool: Some(LZG_TOOL.into()),
                harness: Some(PathBuf::from(crate::app::tests::HARNESS)),
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            read,
        );
        app.select(Selection::Project);
        let screen = text(&render(&mut app, 140, 30));
        assert!(screen.contains("· tool t-lzg"), "{screen}");
        assert!(view_title(&app).contains("· tool t-lzg"));
        // The mark: its own, and in the States legend.
        let outside = Selection::File("src/other/decode.c".into());
        let (glyph, word) = row_label(&app, &outside);
        assert_eq!(
            (glyph, word.as_str()),
            (files::NOT_IN_TOOL, "not part of this tool")
        );
        assert!(HELP_FEATURE_LEGEND.iter().all(|(g, _)| *g != glyph));
        assert!(HELP_LEGEND
            .iter()
            .any(|(g, w)| *g == glyph && w.starts_with("not part of this tool")));
        // The selected row: the word whole when there is room for both.
        let row = Row {
            depth: 3,
            kind: RowKind::Node(outside),
            expandable: false,
            open: false,
        };
        let shown = |width| -> String {
            let line = tree_row(&app, &row, width);
            line.spans.iter().map(|s| s.content.as_ref()).collect()
        };
        assert!(shown(40).contains("decode.c"), "{:?}", shown(40));
        assert!(
            shown(40).ends_with("not part of this tool"),
            "{:?}",
            shown(40)
        );
        // On a narrow pane the name stays whole and the word gives way: the
        // mark and the View's title say the rest.
        for width in [24, 20] {
            let s = shown(width);
            assert!(s.contains("decode.c"), "{width}: {s:?}");
            assert!(!s.contains("not part of this tool"), "{width}: {s:?}");
        }
        // Too narrow for any of the word: it is dropped, not left as "…".
        assert!(
            shown(20).trim_end().ends_with("decode.c"),
            "{:?}",
            shown(20)
        );
    }

    /// Fixed events for the Log view's goldens (docs/RUN-LOG-DESIGN.md §3),
    /// at a fixed clock shown in UTC.
    fn log_events(app: &mut App) {
        use crate::runlog::{Kind, Tone as L};
        use std::time::{Duration, UNIX_EPOCH};
        app.runlog.set_offset(Some(0));
        let t0 = UNIX_EPOCH + Duration::from_secs(1_762_535_553);
        let at = |s: u64| t0 + Duration::from_secs(s);
        type Row<'a> = (u64, Kind, Option<&'a str>, &'a str, Option<&'a str>, L);
        let rows: [Row; 10] = [
            (0, Kind::Dialog, Some("u-lib"), "Re-check u-lib? — Run", None, L::Label),
            (
                1,
                Kind::Command,
                Some("u-lib"),
                "Re-check u-lib — started (allowed by you)",
                Some("/opt/ruharness/bin/harness --json verify u-lib --target=/work/case"),
                L::Plain,
            ),
            (
                2,
                Kind::Command,
                Some("u-lib"),
                "[check] symbol-set ✓ 1 exported symbol(s) match",
                Some(r#"{"k":"check","unit":"u-lib","name":"symbol-set","passed":true,"detail":"1 exported symbol(s) match"}"#),
                L::Good,
            ),
            (
                40,
                Kind::Command,
                Some("u-lib"),
                "turn 1 generate → …  (d-8378804af048)",
                Some(r#"{"k":"turn-start","unit":"u-lib","attempt":"d-8378804af048","index":1,"kind":"generate"}"#),
                L::Plain,
            ),
            (
                41,
                Kind::Command,
                Some("u-lib"),
                "waiting for the chat's answer to turn 1",
                Some("exit 1 · paused: waiting for the chat's answer to turn 1 (the reply goes to …/bec63844.response.json) (41 s)"),
                L::Notice,
            ),
            (
                42,
                Kind::Chat,
                Some("u-lib"),
                "told the chat how it ended: waiting for its answer",
                Some("told the chat: Ran by the cockpit after the person confirmed it: {\"outcome\":\"awaiting\"}"),
                L::Dim,
            ),
            (
                55,
                Kind::Chat,
                Some("u-lib"),
                "· read the request of d-8378804a… (page 1)",
                Some(r#"harness_request {"attempt":"d-8378804af048","page":1}"#),
                L::Dim,
            ),
            (
                56,
                Kind::Chat,
                Some("u-lib"),
                "· read the request of d-8378804a… (page 1) — done",
                None,
                L::Dim,
            ),
            (
                400,
                Kind::Chat,
                Some("u-lib"),
                "Claude Code says: the reply hit the output limit; the chat goes on from where it was cut",
                None,
                L::Cockpit,
            ),
            (
                401,
                Kind::Notice,
                None,
                "a notice the row showed, with a \u{1b}[31mcontrol\u{1b}[0m in it",
                None,
                L::Notice,
            ),
        ];
        for (s, k, piece, words, raw, tone) in rows {
            app.runlog.push_at(at(s), k, piece, words, raw, tone);
        }
    }

    /// Goldens of the Log view (docs/RUN-LOG-DESIGN.md §3): plain, raw,
    /// scrolled with its hint, the footer's two states, the narrow
    /// terminal's one row, the title's count of what memory dropped.
    #[test]
    fn golden_log_plain_raw_and_scrolled() {
        let mut app = app("glog");
        log_events(&mut app);
        key(&mut app, 'L');
        assert!(matches!(
            app.mode,
            Mode::Log {
                follow: true,
                raw: false,
                ..
            }
        ));
        let buffer = render(&mut app, 120, 30);
        golden("log.txt", &app, &buffer);
        let screen = text(&buffer);
        assert!(
            screen.contains("17:12:33  u-lib  Re-check u-lib? — Run"),
            "{screen}"
        );
        assert!(
            screen.contains("copy this file when reporting a problem"),
            "{screen}"
        );
        assert!(
            !screen.contains("verify u-lib --target"),
            "raw off: {screen}"
        );
        assert!(!screen.contains('\u{1b}'), "filtered: {screen}");
        assert!(
            screen.lines().last().unwrap().contains(" r raw "),
            "{screen}"
        );
        // Raw on: the command line, the event record, the tool call.
        key(&mut app, 'r');
        let buffer = render(&mut app, 120, 30);
        golden("log-raw.txt", &app, &buffer);
        let screen = text(&buffer);
        assert!(screen.contains("Log — this session · raw"), "{screen}");
        assert!(screen.contains("verify u-lib --target"), "{screen}");
        assert!(screen.contains(r#"harness_request {"attempt""#), "{screen}");
        assert!(
            screen.lines().last().unwrap().contains(" r raw off "),
            "{screen}"
        );
        // Scrolled up: the hint to the newest; End follows again.
        key(&mut app, 'r');
        let buffer = render(&mut app, 120, 14);
        assert!(
            text(&buffer).contains("Claude Code says"),
            "follows the end"
        );
        code(&mut app, KeyCode::Up);
        code(&mut app, KeyCode::Up);
        let buffer = render(&mut app, 120, 14);
        golden("log-scrolled.txt", &app, &buffer);
        let screen = text(&buffer);
        assert!(screen.contains("End: newest"), "{screen}");
        assert!(matches!(app.mode, Mode::Log { follow: false, .. }));
        code(&mut app, KeyCode::End);
        let buffer = render(&mut app, 120, 14);
        assert!(matches!(app.mode, Mode::Log { follow: true, .. }));
        assert!(!text(&buffer).contains("End: newest"));
        // The footer when the file is not written; the title's count.
        app.runlog.not_written =
            Some("migration/build is not a directory (symlinks are refused)".into());
        app.runlog.dropped = 12;
        let screen = text(&render(&mut app, 120, 30));
        assert!(
            screen.contains("not written: migration/build is not a directory (symlinks are refused) — this view shows this session only"),
            "{screen}"
        );
        assert!(
            screen.contains("(the first 12 are in the file)"),
            "{screen}"
        );
        // Too narrow: one row, offering Esc.
        let screen = text(&render(&mut app, 38, 20));
        assert!(
            screen.contains("make the window wider") && screen.contains("Esc closes"),
            "{screen}"
        );
        code(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal));
        // Nothing yet: said.
        let mut empty = app_of(READ_SCALEFACTORS, "glog-empty");
        empty.runlog.events.clear();
        key(&mut empty, 'L');
        assert!(text(&render(&mut empty, 120, 30)).contains("Nothing yet: the log fills"));
    }

    /// docs/RUN-LOG-DESIGN.md §3: the keys the Log keeps and the ones it
    /// passes — `r` is raw, never Retry; `m` does nothing; `x` cancels and
    /// `q` quits through their dialogs; `L` and Esc close; Ctrl-L opens it
    /// from the chat; the wheel scrolls it.
    #[test]
    fn the_log_keeps_its_keys_and_passes_cancel_and_quit() {
        let mut app = app("log-keys");
        log_events(&mut app);
        running(&mut app);
        key(&mut app, 'L');
        render(&mut app, 120, 30);
        key(&mut app, 'm');
        assert!(matches!(app.mode, Mode::Log { .. }));
        assert_eq!(
            app.notice.as_ref().map(|n| n.text.as_str()),
            Some("the log is open — Esc closes it")
        );
        key(&mut app, 'r');
        assert!(
            matches!(app.mode, Mode::Log { raw: true, .. }),
            "raw, never Retry"
        );
        key(&mut app, 'a');
        assert!(
            matches!(app.mode, Mode::Log { .. }),
            "no accelerator: {:?}",
            app.mode
        );
        key(&mut app, 'x');
        assert!(
            matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel),
            "{:?}",
            app.mode
        );
        app.mode = Mode::Normal;
        key(&mut app, 'L');
        key(&mut app, 'q');
        assert!(
            matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Quit),
            "{:?}",
            app.mode
        );
        app.mode = Mode::Normal;
        key(&mut app, 'L');
        key(&mut app, 'L');
        assert!(matches!(app.mode, Mode::Normal));
        // From the chat: Ctrl-L; letters there are text.
        app.focus = Focus::Chat;
        app.chat_on = true;
        key(&mut app, 'L');
        assert!(
            matches!(app.mode, Mode::Normal),
            "a letter is text in the chat"
        );
        app.on_key(
            KeyEvent::new(
                KeyCode::Char('l'),
                ratatui::crossterm::event::KeyModifiers::CONTROL,
            ),
            Instant::now(),
        );
        assert!(matches!(app.mode, Mode::Log { .. }));
        let screen = text(&render(&mut app, 120, 30));
        assert!(
            screen.lines().last().unwrap().contains("Ctrl-X cancel"),
            "{screen}"
        );
        // The wheel scrolls the log, never the pane under it.
        let before = app.mode.clone();
        app.on_mouse(
            ratatui::crossterm::event::MouseEvent {
                kind: ratatui::crossterm::event::MouseEventKind::ScrollUp,
                column: 40,
                row: 10,
                modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
            },
            Instant::now(),
            std::time::Duration::ZERO,
        );
        assert!(
            matches!(app.mode, Mode::Log { follow: false, .. }),
            "{:?} from {before:?}",
            app.mode
        );
    }

    /// docs/RUN-LOG-DESIGN.md §5: a run that paused on a hand-off says so
    /// first in Details, in plain words; a finished run has no such row.
    #[test]
    fn details_say_the_pause_is_normal_first() {
        let mut app = app("details-pause");
        running(&mut app);
        app.running = false;
        if let Some(run) = app.run.as_mut() {
            run.narrator.on_event(&crate::events::Event::Awaiting {
                attempt: Some("a-0123456789ab".into()),
                path: "/work/case/migration/units/u-lib/traces/external/0123abcd.response.json"
                    .into(),
                resume: "harness migrate u-lib".into(),
                args: None,
                request_key: Some("0123abcd".into()),
            });
            run.exit = Some("paused: waiting for your answer — …/0123abcd.response.json".into());
        }
        key(&mut app, 'c');
        let screen = text(&render(&mut app, 120, 30));
        let first = screen
            .lines()
            .position(|l| {
                l.contains("This pause is normal: the harness wrote its question to a file")
            })
            .expect(&screen);
        let argv = screen
            .lines()
            .position(|l| l.contains("$ /opt/ruharness"))
            .unwrap();
        assert!(first < argv, "the pause row comes first: {screen}");
        assert!(screen.contains("waits for your answer —"), "{screen}");
        assert!(
            screen.contains(
                "/work/case/migration/units/u-lib/traces/external/0123abcd.response.json"
            ),
            "{screen}"
        );
        app.mode = Mode::Normal;
        if let Some(run) = app.run.as_mut() {
            run.exit = Some("exit 0".into());
        }
        key(&mut app, 'c');
        assert!(!text(&render(&mut app, 120, 30)).contains("This pause is normal"));
    }
}
