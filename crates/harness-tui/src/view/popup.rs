//! The popups read like the panes (docs/COCKPIT-WRAPPER-DESIGN.md §9.8, as
//! built (e)): a bold heading in the section role for each group, the lines
//! of a group under it; a key in the accent; a mark exactly as the tree
//! draws it; a name or a label in the label role, its words plain; the Next
//! line as the pane draws it. Every style is a role's, so the four themes
//! follow; in mono the headings' bold and the grouping carry it.

use super::*;

/// A group's heading in a popup: the section role (bold, and its colour in
/// the coloured themes).
pub(super) fn group(text: &str) -> Line<'static> {
    Line::from(Span::styled(text.to_string(), section_role()))
}

/// The words that label `line`: those before its first `: `, when they are
/// a label (`Now`, `Its Rust`, `Where it came from`, `Writes`) and not the
/// start of a sentence — at most five words, starting with a capital, no
/// dash, comma, bracket or stop in them.
pub(super) fn label_of(line: &str) -> Option<&str> {
    let (head, _) = line.split_once(": ")?;
    let ok = head.chars().next().is_some_and(char::is_uppercase)
        && head.split(' ').count() <= 5
        && head.chars().count() <= 30
        && !head.contains(['—', ',', '(', '.', ';', '/', '`', '<', '-'])
        && head != "Next";
    ok.then_some(head)
}

/// `text` cut after its first `cells` display columns.
fn split_cells(text: &str, cells: usize) -> (String, String) {
    let (mut head, mut tail) = (String::new(), String::new());
    let mut col = 0;
    graphemes(text, |g, w| {
        if col + w <= cells && tail.is_empty() {
            head.push_str(g);
        } else {
            tail.push_str(g);
        }
        col += w;
        true
    });
    (head, tail)
}

/// `text` word-wrapped to `width`, its first words — `lead`, a prefix of it
/// — in `lead_style` and the rest in `rest`. Its leading spaces indent
/// every row; the rows after the first start at column `hang` (or at that
/// indent, whichever is further).
pub(super) fn led(
    text: &str,
    lead: &str,
    lead_style: Style,
    rest: Style,
    width: usize,
    hang: usize,
) -> Vec<Line<'static>> {
    let body = text.trim_start_matches(' ');
    let indent = (text.len() - body.len()).min(width / 2);
    let lead = lead.trim_start_matches(' ');
    let hang = if hang * 2 > width {
        indent
    } else {
        hang.max(indent)
    };
    let mut left = width_of(&display::line(lead));
    word_wrap(body, width.saturating_sub(hang).max(1))
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            let pad = " ".repeat(if i == 0 { indent } else { hang });
            let (head, tail) = split_cells(&row, left);
            // A lead longer than the row goes on in the next, past the
            // space the wrap took.
            left = left.saturating_sub(width_of(&head) + 1);
            let mut spans = Vec::new();
            if !pad.is_empty() {
                spans.push(Span::raw(pad));
            }
            if !head.is_empty() {
                spans.push(Span::styled(head, lead_style));
            }
            if !tail.is_empty() {
                spans.push(Span::styled(tail, rest));
            }
            Line::from(spans)
        })
        .collect()
}

/// A line that may be labelled (a card's or a dialog's): its label in the
/// label role, the rest plain; any other line plain.
pub(super) fn labelled(line: &str, width: usize) -> Vec<Line<'static>> {
    match label_of(line) {
        Some(label) => led(
            line,
            &format!("{label}:"),
            label_role(),
            Style::default(),
            width,
            0,
        ),
        None => wrapped(line, width, Style::default()),
    }
}

/// One entry of a grid of aligned columns: its head (a key in the accent,
/// a mark in its state colour) and its plain words.
pub(super) struct Cell {
    /// The key or the mark.
    pub head: String,
    /// Its style.
    pub style: Style,
    /// What it means.
    pub words: String,
}

/// `cells` in aligned columns, row by row, as many across as fit `width`
/// (at most `most`), each row indented `indent`: a head padded to its
/// column's widest, `sep` spaces, the words padded to theirs, `gap` spaces
/// to the next column. One across when nothing more fits.
pub(super) fn grid(
    cells: &[Cell],
    indent: usize,
    sep: usize,
    gap: usize,
    width: usize,
    most: usize,
) -> Vec<Line<'static>> {
    let n = cells.len();
    for across in (1..=most.min(n)).rev() {
        let mut heads = vec![0; across];
        let mut words = vec![0; across];
        for (i, c) in cells.iter().enumerate() {
            heads[i % across] = heads[i % across].max(width_of(&c.head));
            words[i % across] = words[i % across].max(width_of(&c.words));
        }
        let total = indent
            + heads
                .iter()
                .zip(&words)
                .map(|(h, w)| h + sep + w)
                .sum::<usize>()
            + gap * (across - 1);
        if total > width && across > 1 {
            continue;
        }
        return cells
            .chunks(across)
            .map(|row| {
                let mut spans = vec![Span::raw(" ".repeat(indent))];
                for (c, cell) in row.iter().enumerate() {
                    let head_pad = heads[c].saturating_sub(width_of(&cell.head));
                    spans.push(Span::styled(cell.head.clone(), cell.style));
                    spans.push(Span::raw(" ".repeat(head_pad + sep)));
                    let last = c + 1 == row.len();
                    let words = if across == 1 {
                        ellipsis(&cell.words, width.saturating_sub(indent + heads[0] + sep))
                    } else if last {
                        cell.words.clone()
                    } else {
                        let pad = words[c].saturating_sub(width_of(&cell.words)) + gap;
                        format!("{}{}", cell.words, " ".repeat(pad))
                    };
                    spans.push(Span::raw(words));
                }
                Line::from(spans)
            })
            .collect();
    }
    Vec::new()
}

/// A key in the accent, bold, then its meaning plain, the meaning's rows
/// under itself (`Space  does the next step …`), indented `indent`.
pub(super) fn key_line(
    key: &str,
    meaning: &str,
    indent: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let text = format!("{key:<5}  {meaning}");
    led(
        &text,
        key,
        accent(),
        Style::default(),
        width.saturating_sub(indent),
        7,
    )
    .into_iter()
    .map(|l| {
        let mut spans = vec![Span::raw(" ".repeat(indent))];
        spans.extend(l.spans);
        Line::from(spans)
    })
    .collect()
}

/// A kind of row, as the map lists it: its name (its nesting as leading
/// spaces) in the label role — a mark before it as the tree draws it —
/// then its words plain from column `col`, wrapped under themselves; too
/// narrow for that (under 60 columns, or the name past half the width), the
/// name on its own row and the words under it, indented two more. Every
/// row indented `indent`.
pub(super) fn kind_line(
    name: &str,
    words: &str,
    indent: usize,
    col: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let pad = " ".repeat(indent);
    let nest = name.len() - name.trim_start().len();
    let bare = name.trim_start();
    let mut head = vec![Span::raw(format!("{pad}{}", " ".repeat(nest)))];
    match bare.split_once(' ') {
        Some((mark, rest)) if glyph_style(mark) != muted() && !mark.is_empty() => {
            head.push(Span::styled(format!("{mark} "), glyph_style(mark)));
            head.push(Span::styled(rest.to_string(), label_role()));
        }
        _ => head.push(Span::styled(bare.to_string(), label_role())),
    }
    let name_w = width_of(name);
    let room = width.saturating_sub(indent);
    if (room < 60 && col > 10) || col * 2 > room || name_w + 1 > col {
        let mut rows = vec![Line::from(head)];
        let under = indent + nest + 2;
        for row in word_wrap(words, width.saturating_sub(under).max(1)) {
            rows.push(Line::from(format!("{}{row}", " ".repeat(under))));
        }
        return rows;
    }
    word_wrap(words, room - col)
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            if i == 0 {
                let mut spans = head.clone();
                spans.push(Span::raw(format!("{}{row}", " ".repeat(col - name_w))));
                Line::from(spans)
            } else {
                Line::from(format!("{pad}{}{row}", " ".repeat(col)))
            }
        })
        .collect()
}

/// The words' column of the map's rows: after the longest name up to 22
/// columns (28 in a wide map: a tool's own row is its project's name and
/// the tool's); a longer name (a long folder) sits on its own row, its
/// words under it.
pub(super) fn kinds_column<'a>(names: impl Iterator<Item = &'a str>, width: usize) -> usize {
    let most = if width >= 100 { 28 } else { 22 };
    names
        .map(width_of)
        .filter(|w| *w <= most)
        .max()
        .unwrap_or(0)
        + 2
}

/// Words in an entry's words column: `text`, its first words `lead` (a
/// prefix of it) in `lead_style`, the rest in `rest`.
pub(super) struct Words {
    /// The words.
    pub text: String,
    /// Their first words, styled apart (may be empty).
    pub lead: String,
    /// The lead's style.
    pub lead_style: Style,
    /// The rest's style.
    pub rest: Style,
}

impl Words {
    /// `text` all in one style.
    pub(super) fn plain(text: String, style: Style) -> Words {
        Words {
            text,
            lead: String::new(),
            lead_style: style,
            rest: style,
        }
    }
}

/// An entry of a list with a name column (a check, as the map's rows are
/// laid out by [`kind_line`]): its mark in `mark_style`, its name in
/// `name_style`, then its words from column `col`, each part's rows under
/// themselves; a name too long for the column on its own row, its words
/// under it in the column; too narrow for a column (`kind_line`'s rule),
/// the name on its own row and the words under it, indented two more.
/// Every row indented `indent`.
#[allow(clippy::too_many_arguments)]
pub(super) fn entry_line(
    mark: &str,
    mark_style: Style,
    name: &str,
    name_style: Style,
    words: &[Words],
    indent: usize,
    col: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let pad = " ".repeat(indent);
    let head = vec![
        Span::raw(pad.clone()),
        Span::styled(mark.to_string(), mark_style),
        Span::raw(" "),
        Span::styled(name.to_string(), name_style),
    ];
    let name_w = width_of(mark) + 1 + width_of(name);
    let room = width.saturating_sub(indent);
    let cramped = (room < 60 && col > 10) || col * 2 > room;
    // A name too long for the column alone: its own row, its words still
    // in the column.
    let narrow = cramped || name_w + 1 > col;
    let (at, wrap) = if cramped {
        (indent + 2, width.saturating_sub(indent + 2).max(1))
    } else {
        (indent + col, room - col)
    };
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut first = Some(head);
    if narrow || words.is_empty() {
        rows.push(Line::from(first.take().unwrap_or_default()));
    }
    for w in words {
        for l in led(&w.text, &w.lead, w.lead_style, w.rest, wrap, 0) {
            let mut spans = match first.take() {
                Some(mut h) => {
                    h.push(Span::raw(" ".repeat(col - name_w)));
                    h
                }
                None => vec![Span::raw(" ".repeat(at))],
            };
            spans.extend(l.spans);
            rows.push(Line::from(spans));
        }
    }
    rows
}

/// A Next line as the pane draws it, from its words: `Next:` in the
/// accent, the sentence bold, the Space ending (` — press Space`, or the
/// chat's) in the hint's style; a line without the ending, as
/// [`next_step`] draws it.
pub(super) fn next_text_rows(app: &App, line: &str, width: usize) -> Vec<Line<'static>> {
    let suffix = app.space_suffix();
    match line.strip_suffix(suffix) {
        Some(head) => next_line_rows(head, suffix, width),
        None => next_step(line, width),
    }
}

/// A card's rows (`i`), every card the same shape so a person learns where
/// to look: its first line, what the row is, plain; then its labelled
/// lines, each label in the label role; then the Next line as on the pane;
/// a blank row between the three parts.
///
/// From 60 columns the labelled lines of the middle part are two columns
/// (as built (f) of §9.8): the label, without its colon, padded to the
/// card's widest (at most [`CARD_LABEL_MOST`]; a longer one on its own row,
/// its text under the column), then its text plain, wrapped under itself.
/// Narrower, `Label: text` inline.
pub(super) fn card_rows(app: &App, lines: &[String], width: usize) -> Vec<Line<'static>> {
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut part = 0;
    let middle = |i: usize, l: &str| i > 0 && !l.starts_with("Next:");
    let widest = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| middle(*i, l))
        .filter_map(|(_, l)| label_of(l))
        .map(width_of)
        .filter(|w| *w <= CARD_LABEL_MOST)
        .max();
    let col = widest.filter(|_| width >= CARD_COLUMNS).map(|w| w + 2);
    for (i, l) in lines.iter().enumerate() {
        let next = l.starts_with("Next:");
        let this = if i == 0 {
            0
        } else if next {
            2
        } else {
            1
        };
        if i > 0 && this != part {
            rows.push(Line::from(""));
        }
        part = this;
        rows.extend(match this {
            0 => wrapped(l, width, Style::default()),
            2 => next_text_rows(app, l, width),
            _ => match col {
                Some(col) => label_column(l, col, width),
                None => labelled(l, width),
            },
        });
    }
    rows
}

/// The rows of a card whose head says why the project cannot be read
/// ([`crate::app::unread`]): the head's words wrapped, the reason's lines
/// each on its own row, its spaces kept (a TOML error points under the
/// column it means), one too long for the card wrapped; then the card's own
/// lines as [`card_rows`] draws them; a blank row between the parts.
pub(super) fn unread_rows(app: &App, lines: &[String], width: usize) -> Vec<Line<'static>> {
    let head = crate::app::unread::part_of(lines);
    let own = &lines[head.len()..];
    let mut rows: Vec<Line<'static>> = Vec::new();
    for (i, l) in head.iter().enumerate() {
        if i == 0 {
            rows.extend(wrapped(l, width, Style::default()));
            rows.push(Line::from(""));
        } else if i + 1 == head.len() {
            rows.push(Line::from(""));
            rows.extend(wrapped(l, width, Style::default()));
        } else if width_of(&display::line(l)) <= width {
            rows.push(Line::from(display::line(l)));
        } else {
            let room = width.saturating_sub(2);
            rows.extend(
                word_wrap(l.trim_start(), room)
                    .into_iter()
                    .map(|r| Line::from(format!("  {r}"))),
            );
        }
    }
    if !own.is_empty() {
        rows.push(Line::from(""));
        rows.extend(card_rows(app, own, width));
    }
    rows
}

/// The rows of the card "The last plan run" ([`crate::app::plan_report`]):
/// its head line plain; each section's heading in the section role; under
/// "What needs you" each piece's row — its name in the label role, the
/// rows its reason goes on in starting under the reason — and its Next
/// line, `Next:` in the accent, going on under the sentence; under the
/// other sections, the pieces as a list that wraps between two pieces,
/// never inside one; a blank line kept blank.
pub(super) fn report_rows(lines: &[String], width: usize) -> Vec<Line<'static>> {
    use crate::app::plan_report::{ACCEPTED, NOT_REACHED};
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut list = false;
    for (i, l) in lines.iter().enumerate() {
        let body = l.trim_start_matches(' ');
        let indent = l.len() - body.len();
        let follows_blank = i > 0 && lines[i - 1].is_empty();
        let heads = lines.get(i + 1).is_some_and(|n| n.starts_with("  "));
        if l.is_empty() {
            rows.push(Line::from(""));
        } else if i > 0 && indent == 0 && follows_blank && heads {
            list = l.starts_with(ACCEPTED) || l.starts_with(NOT_REACHED);
            rows.extend(
                word_wrap(l, width)
                    .into_iter()
                    .map(|r| Line::from(Span::styled(r, section_role()))),
            );
        } else if l == crate::app::plan_report::UNREAD_HEAD {
            rows.extend(wrapped(l, width, attention()));
        } else if indent == 0 {
            rows.extend(wrapped(l, width, Style::default()));
        } else if body.starts_with("Next:") {
            rows.extend(hanging(l, "Next:", accent(), width, indent + 6));
        } else if list {
            rows.extend(list_rows(body, indent, width));
        } else {
            // `piece — reason (time, usage)`; a line with no piece (Since
            // the run, Nothing needs you) plain.
            let (lead, hang) = match body.split_once(" — ") {
                Some((id, _)) => (id, indent + width_of(id) + 3),
                None => ("", indent),
            };
            rows.extend(hanging(l, lead, label_role(), width, hang));
        }
    }
    rows
}

/// `line` wrapped to `width`: its leading spaces indent its first row,
/// which fills the width; the rows it goes on in start at column `hang`
/// (its indent when `hang` would take more than half the width). Its first
/// words, `lead`, in `lead_style`; the rest plain.
fn hanging(
    line: &str,
    lead: &str,
    lead_style: Style,
    width: usize,
    hang: usize,
) -> Vec<Line<'static>> {
    let body = line.trim_start_matches(' ');
    let indent = (line.len() - body.len()).min(width / 2);
    let hang = if hang * 2 > width {
        indent
    } else {
        hang.max(indent)
    };
    let text = display::line(body);
    let first = word_wrap(&text, width.saturating_sub(indent).max(1))
        .into_iter()
        .next()
        .unwrap_or_default();
    let rest = text
        .get(first.len()..)
        .unwrap_or_default()
        .trim_start_matches(' ');
    let (head, tail) = split_cells(&first, width_of(&display::line(lead)));
    let mut spans = vec![Span::raw(" ".repeat(indent))];
    if !head.is_empty() {
        spans.push(Span::styled(head, lead_style));
    }
    if !tail.is_empty() {
        spans.push(Span::raw(tail));
    }
    let mut rows = vec![Line::from(spans)];
    if !rest.is_empty() {
        let pad = " ".repeat(hang);
        rows.extend(
            word_wrap(rest, width.saturating_sub(hang).max(1))
                .into_iter()
                .map(|r| Line::from(format!("{pad}{r}"))),
        );
    }
    rows
}

/// Pieces `a (1 min, $0.10), b, c` as rows of `width` indented `indent`:
/// broken only between two pieces (at a `, ` outside brackets), each row
/// but the last ending with its comma; a piece wider than a row is
/// word-wrapped on its own.
fn list_rows(body: &str, indent: usize, width: usize) -> Vec<Line<'static>> {
    let mut items: Vec<String> = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    let bytes = body.as_bytes();
    for (at, c) in body.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 && bytes.get(at + 1) == Some(&b' ') => {
                items.push(body[start..at].to_string());
                start = at + 2;
            }
            _ => {}
        }
    }
    items.push(body[start..].to_string());
    let room = width.saturating_sub(indent).max(1);
    let pad = " ".repeat(indent.min(width / 2));
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    let n = items.len();
    for (k, item) in items.iter().enumerate() {
        let piece = if k + 1 < n {
            format!("{item},")
        } else {
            item.clone()
        };
        let candidate = if row.is_empty() {
            piece.clone()
        } else {
            format!("{row} {piece}")
        };
        if width_of(&display::line(&candidate)) <= room {
            row = candidate;
            continue;
        }
        if !row.is_empty() {
            rows.push(std::mem::take(&mut row));
        }
        if width_of(&display::line(&piece)) > room {
            let mut parts = word_wrap(&piece, room);
            row = parts.pop().unwrap_or_default();
            rows.extend(parts);
        } else {
            row = piece;
        }
    }
    rows.push(row);
    rows.into_iter()
        .map(|r| Line::from(format!("{pad}{}", display::line(&r))))
        .collect()
}

/// A card's label column holds labels this wide at most.
const CARD_LABEL_MOST: usize = 20;

/// A card lays out its labels in a column from this popup width.
const CARD_COLUMNS: usize = 60;

/// A card's middle line in two columns: its label (label role, no colon)
/// padded to `col`, its text plain from there, wrapped under itself; a
/// label too wide for the column on its own row, its text under the
/// column; a line with no label, full width and plain.
fn label_column(line: &str, col: usize, width: usize) -> Vec<Line<'static>> {
    let Some(label) = label_of(line) else {
        return wrapped(line, width, Style::default());
    };
    let text = &line[label.len() + 2..];
    let room = width.saturating_sub(col).max(1);
    let mut rows = Vec::new();
    let mut head = Some(label);
    let label_w = width_of(label);
    if label_w + 2 > col {
        rows.push(Line::from(Span::styled(label.to_string(), label_role())));
        head = None;
    }
    for row in word_wrap(text, room) {
        rows.push(Line::from(match head.take() {
            Some(l) => vec![
                Span::styled(l.to_string(), label_role()),
                Span::raw(format!("{}{row}", " ".repeat(col - label_w))),
            ],
            None => vec![Span::raw(format!("{}{row}", " ".repeat(col)))],
        }));
    }
    rows
}

/// The map's groups (§9.8, point 2, as built (e)), each a list of rows: the
/// opening lines, Keys, the rows (Rows on a tool's screen, What the list
/// shows on the Project view) and Marks.
pub(super) fn map_groups(app: &App, width: usize) -> Vec<Vec<Line<'static>>> {
    let project = app.in_project_view();
    // Its name, `Where things are`, is on the frame (MAP_TITLE): the
    // opening lines plain, first.
    let mut opening = Vec::new();
    let intro = if project {
        "The left pane lists what your project builds; the right pane shows the row you are on."
    } else {
        "The left pane lists your project; the middle pane shows the row you are on."
    };
    opening.extend(wrapped(intro, width, Style::default()));
    if !project {
        opening.extend(wrapped(MAP_JUDGE, width, Style::default()));
    }
    let mut keys = vec![group("Keys")];
    for (k, v) in MAP_SPACE_ENTER {
        keys.extend(key_line(k, v, 2, width));
    }
    // Esc as the bottom row has it: a run's own words, nothing once the person
    // stopped that run; with the keyboard in the chat the chat's; and nothing
    // on the start screen, where it is not back.
    let esc = match app.focus {
        _ if app.run_on() || app.start.up => app.run_esc_hint(),
        Focus::Chat => super::chat_pane::chat_esc(app),
        _ => Some("back"),
    };
    let cells: Vec<Cell> = MAP_KEYS
        .iter()
        .filter_map(|(k, v)| Some((*k, if *k == "Esc" { esc? } else { *v })))
        .map(|(k, v)| Cell {
            head: k.to_string(),
            style: accent(),
            words: v.to_string(),
        })
        .collect();
    keys.extend(grid(&cells, 2, 2, 3, width, 4));
    let mut kinds = vec![group(if project {
        "What the list shows"
    } else {
        "Rows"
    })];
    let list = if project {
        project_map_rows(app)
    } else {
        tool_map_rows(app)
    };
    let col = kinds_column(list.iter().map(|(l, _)| l.as_str()), width);
    for (name, what) in &list {
        kinds.extend(kind_line(name, what, 2, col, width));
    }
    let (marks, more): (Vec<&str>, bool) = if project {
        (PROJECT_MARKS.to_vec(), false)
    } else if width + 4 >= usize::from(MAP_WIDE) {
        (TOOL_MARKS.to_vec(), false)
    } else {
        // Narrower than a wide screen's map: the pieces' marks, the rest a
        // key away (the map stays one screen at 80×24).
        (TOOL_MARKS[..PIECE_MARKS].to_vec(), true)
    };
    let mut head = vec![Span::styled("Marks", section_role())];
    if more {
        head.push(Span::styled(format!("   {MAP_MORE_MARKS}"), label_role()));
    }
    let mut legend = vec![Line::from(head)];
    let cells: Vec<Cell> = marks
        .iter()
        .map(|m| {
            let (mark, words) = m.split_once(' ').unwrap_or((m, ""));
            Cell {
                head: mark.to_string(),
                style: glyph_style(mark),
                words: words.to_string(),
            }
        })
        .collect();
    legend.extend(grid(&cells, 2, 1, 2, width, 12));
    vec![opening, keys, kinds, legend]
}

/// The map's rows in `width` columns: its groups, a blank row between two
/// when all of it still fits `room` rows (at 80×24 it does not: the
/// headings and the indentation set the groups apart there).
pub fn map_page(app: &App, width: usize, room: usize) -> Vec<Line<'static>> {
    let groups = map_groups(app, width);
    let total: usize = groups.iter().map(Vec::len).sum();
    let spaced = total + groups.len() - 1 <= room;
    let mut rows = Vec::new();
    for (i, g) in groups.into_iter().enumerate() {
        if i > 0 && spaced {
            rows.push(Line::from(""));
        }
        rows.extend(g);
    }
    rows
}
