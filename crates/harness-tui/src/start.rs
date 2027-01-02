//! The start screen: the program's name in big letters, a crab walking the
//! track from C to Rust past the five stations, one cell per piece, a short
//! body, the one thing to press and the keys. The fun is in the look and the
//! motion; every word stays plain.
//!
//! [`draw`] draws a [`Start`], a plain description the caller fills from its
//! own state; it knows nothing of the app. The caller counts
//! [`Start::frame`] up on a timer for the motion (the title lighting up
//! from left to right in frames 0 to 12, the crab's claws, the pulse of the
//! action and of the piece in hand).
//!
//! Colour is a state only, and there is one accent on the screen: the
//! action when there is one, else the piece in hand. The title's reveal
//! uses no colour: bold left of its front, muted right of it. Nothing dims
//! or blinks: the "dim" lines are drawn in the muted role.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::theme::{self, Role};

mod glyphs;
pub use glyphs::{big, glyph};

#[cfg(test)]
mod tests;

/// The narrowest window that has the big letters and the crab; narrower,
/// the compact form.
pub const FULL_WIDTH: u16 = 64;
/// The shortest window that has the big letters and the crab; shorter,
/// the compact form.
pub const FULL_HEIGHT: u16 = 22;
/// The frames the title takes to light up, from frame 0 (all muted) to
/// this one (all bold, and so from then on).
pub const SHINE_FRAMES: u32 = 12;
/// Pieces drawn one cell each, on one row; more, rows of this many.
pub const CELLS_PER_ROW: usize = 60;
/// Pieces drawn as rows of cells; more, one bar.
pub const CELLS_MAX: usize = 180;

/// The tool's own name, the title when the screen has no program's name.
const TOOL: &str = "RuHarness";
/// Columns between two stations' dots.
const SPACING: u16 = 14;
/// The crab's width.
const CRAB: u16 = 12;

/// What the start screen shows: filled by the caller, drawn by [`draw`].
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    /// The program's name in big letters; `None`: the tool's own name.
    pub name: Option<String>,
    /// The line under the title.
    pub under: String,
    /// The five stations: check, read, move, real inputs, write.
    pub stations: [Station; 5],
    /// Where the crab stands: 0.0 the first station, 4.0 the last; 2.37 is
    /// 37 % of the way from the third to the fourth.
    pub at: f32,
    /// How the crab looks.
    pub mood: Mood,
    /// One per piece, in order; empty before there is a plan.
    pub cells: Vec<Cell>,
    /// The words beside (or under) the cells.
    pub cells_line: String,
    /// The body.
    pub rows: Vec<Row>,
    /// The one thing to press ("press Space to begin"); it pulses.
    pub action: Option<String>,
    /// One muted line under the action.
    pub note: Option<String>,
    /// What a Space that came too early is told: drawn in the note's place,
    /// whatever the note is.
    pub answer: Option<String>,
    /// The bottom line: a key, what it does.
    pub keys: Vec<(String, String)>,
    /// The animation's frame; the caller counts it up on a timer.
    pub frame: u32,
    /// `false`: nothing moves (every frame draws as frame 0).
    pub motion: bool,
    /// The action does nothing yet: drawn as a dialog draws a button that
    /// waits.
    pub waits: bool,
    /// The note answers the key just pressed: when rows run out it stays and
    /// the body's go.
    pub said: bool,
}

/// A station on the track: its dot and two short lines under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Station {
    /// The two lines under the dot.
    pub label: [String; 2],
    /// Its state.
    pub state: StationState,
}

/// A station's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationState {
    /// Not reached yet: `○`, muted.
    Ahead,
    /// Where the run is: `◉`, bold.
    Here,
    /// Done: `●`, good, `✓` after its first line.
    Done,
    /// Stopped on something: `●`, attention.
    Trouble,
}

/// How the crab looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    /// On its way: the claws open and close.
    Walking,
    /// Standing.
    Still,
    /// A pause: its eyes closed.
    Asleep,
    /// The end: its eyes smile.
    Glad,
}

/// One piece of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// Still to move: `□`, muted.
    ToGo,
    /// Being moved now: `▣`, the accent, pulsing.
    InHand,
    /// In Rust: `■`, good.
    Done,
    /// Needs the person: `▲`, attention.
    NeedsYou,
    /// Stays C: `·`, muted.
    StaysC,
}

/// A row of the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A bold heading.
    Heading(String),
    /// A label and its value, the value in its state's role.
    Fact {
        /// The label, in the label column.
        label: String,
        /// The value.
        value: String,
        /// The value's state.
        state: State,
    },
    /// More words under the value column.
    More(String),
    /// A numbered step: its name in one column, what it does beside.
    Step {
        /// Its number.
        n: u8,
        /// Its name.
        name: String,
        /// What it does.
        what: String,
    },
    /// One of a list to choose from.
    Choice {
        /// What it reads.
        text: String,
        /// The one chosen.
        selected: bool,
    },
    /// Plain words, wrapped to the window.
    Text(String),
    /// An empty line (the first to go when rows run out).
    Gap,
}

/// A fact's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Plain text.
    Plain,
    /// Fine: good, with `✓`.
    Good,
    /// Wants a look: attention, with `⚠`.
    Attention,
    /// Failed: bad, with `✗`.
    Bad,
    /// Secondary: muted.
    Dim,
}

/// What a line may lose first when the window runs out of rows: the lowest
/// goes first, the last of equals first.
mod keep {
    pub const GAP: u8 = 0;
    pub const NOTE: u8 = 1;
    pub const BODY: u8 = 3;
    pub const WRITTEN: u8 = 4;
    pub const CELLS_LINE: u8 = 5;
    pub const CELLS: u8 = 6;
    pub const CRAB: u8 = 7;
    pub const LABELS: u8 = 8;
    pub const UNDER: u8 = 9;
    pub const MUST: u8 = 10;
}

/// The label of the folder a run writes the program to, or wrote it to. Before
/// a run nothing else says it: its row is kept longer than the other facts.
pub const WRITTEN_TO: &str = "Written to";

/// Words at a column (from the area's left) in a style.
#[derive(Debug, Clone)]
struct Seg {
    x: u16,
    text: String,
    style: Style,
}

/// One row of the screen before it is placed.
#[derive(Debug, Clone, Default)]
struct Line {
    segs: Vec<Seg>,
    keep: u8,
    /// The rest of the sentence the line before it began: they go together.
    rest: bool,
    /// The title's columns, where the reveal passes.
    reveal: Option<(u16, u16)>,
}

impl Line {
    fn new(keep: u8) -> Line {
        Line {
            keep,
            ..Line::default()
        }
    }

    fn at(mut self, x: u16, text: impl Into<String>, style: Style) -> Line {
        self.segs.push(Seg {
            x,
            text: text.into(),
            style,
        });
        self
    }

    /// Words right after the last ones.
    fn then(self, text: impl Into<String>, style: Style) -> Line {
        let x = self.end();
        self.at(x, text, style)
    }

    fn end(&self) -> u16 {
        self.segs
            .last()
            .map_or(0, |s| s.x.saturating_add(width(&s.text)))
    }
}

fn width(s: &str) -> u16 {
    u16::try_from(s.width()).unwrap_or(u16::MAX)
}

fn style(role: Role) -> Style {
    theme::style(role)
}

/// The accent, bold on even frames and plain on odd ones (a "press start"
/// pulse, never the terminal's blink).
fn pulse(f: u32) -> Style {
    let s = style(Role::Accent);
    if f % 2 == 1 {
        s.remove_modifier(Modifier::BOLD)
    } else {
        s
    }
}

/// `text` within `max` columns: cut at a word with `…`, or within a word
/// when no word fits.
fn cut(text: &str, max: u16) -> String {
    let max = usize::from(max);
    if text.width() <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    for word in text.split(' ') {
        let next = if out.is_empty() {
            word.to_string()
        } else {
            format!("{out} {word}")
        };
        if next.width() + 1 > max {
            break;
        }
        out = next;
    }
    if out.is_empty() {
        let mut w = 0;
        for c in text.chars() {
            let cw = c.width().unwrap_or(0);
            if w + cw + 1 > max {
                break;
            }
            out.push(c);
            w += cw;
        }
    }
    let out = out.trim_end_matches([' ', ',', ';', ':']).to_string();
    format!("{out}…")
}

/// `text` in lines of at most `max` columns, at words (a longer word cut).
fn wrap(text: &str, max: u16) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if next.width() <= usize::from(max) {
            line = next;
        } else {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            line = cut(word, max);
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// `text` in at most two lines of `max` columns, at words; a word wider
/// than the column (a long folder) breaks after a `/`, else where the
/// column ends, so its end is kept. What does not fit in two is cut at a
/// word with `…` on the second.
fn wrap_two(text: &str, max: u16) -> Vec<String> {
    let room = usize::from(max).max(1);
    // The words, each wide one in parts glued without a space.
    let mut parts: Vec<(String, bool)> = Vec::new();
    for word in text.split_whitespace() {
        let mut left = word;
        let mut first = true;
        while left.width() > room {
            let mut end = 0;
            let mut slash = None;
            let mut w = 0;
            for (i, c) in left.char_indices() {
                w += c.width().unwrap_or(0);
                if w > room {
                    break;
                }
                end = i + c.len_utf8();
                if c == '/' {
                    slash = Some(end);
                }
            }
            let at = slash
                .unwrap_or(end)
                .max(left.chars().next().map_or(1, char::len_utf8));
            parts.push((left[..at].to_string(), first));
            left = &left[at..];
            first = false;
        }
        parts.push((left.to_string(), first));
    }
    // Each line, and whether it began at a space (not inside a word).
    let mut lines: Vec<(String, bool)> = Vec::new();
    let mut line = (String::new(), true);
    for (part, spaced) in parts {
        let next = match (line.0.is_empty(), spaced) {
            (true, _) => part.clone(),
            (false, true) => format!("{} {part}", line.0),
            (false, false) => format!("{}{part}", line.0),
        };
        if next.width() <= room {
            line.0 = next;
        } else {
            lines.push(std::mem::replace(&mut line, (part, spaced)));
        }
    }
    if !line.0.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    if lines.len() > 2 {
        let mut rest = String::new();
        for (l, spaced) in &lines[1..] {
            if !rest.is_empty() && *spaced {
                rest.push(' ');
            }
            rest.push_str(l);
        }
        return vec![lines.swap_remove(0).0, cut(&rest, max)];
    }
    lines.into_iter().map(|(l, _)| l).collect()
}

/// The note `text` fits a window `w` wide in at most `lines` lines, as
/// [`draw`] wraps it under the action.
pub fn note_fits(text: &str, w: u16, lines: usize) -> bool {
    wrap(text, w.saturating_sub(4).max(1)).len() <= lines
}

/// `text` centred in a window `w` wide: its column.
fn centre(text: &str, w: u16) -> u16 {
    w.saturating_sub(width(text)) / 2
}

/// Draws `start` into `area` of `buf`: the full screen from
/// [`FULL_WIDTH`] by [`FULL_HEIGHT`] up, a compact form below. Draws
/// nothing outside `area`, at any size.
pub fn draw(start: &Start, area: Rect, buf: &mut Buffer) {
    let area = area.intersection(buf.area);
    if area.width == 0 || area.height == 0 {
        return;
    }
    let f = if start.motion { start.frame } else { 0 };
    // How far the title has lit up: `None` once it is whole.
    let lit = (start.motion && start.frame < SHINE_FRAMES).then_some(start.frame);
    let (w, h) = (area.width, area.height);
    let mut lines = if w >= FULL_WIDTH && h >= FULL_HEIGHT {
        full(start, w, f)
    } else {
        compact(start, w, f)
    };
    let keys = keys_line(&start.keys, w);
    let slots = if keys.is_some() {
        h.saturating_sub(1)
    } else {
        h
    };
    fit(&mut lines, usize::from(slots));
    let top = (slots - lines.len() as u16) / 2;
    for (i, line) in lines.iter().enumerate() {
        put(buf, area, top + i as u16, line, lit);
    }
    if let Some(keys) = keys {
        put(buf, area, h - 1, &keys, None);
    }
}

/// Drops lines, the least kept first and the last of equals first, until
/// `lines` fits in `slots` rows. A sentence that lost its end goes whole: half
/// of it could say what is not so.
fn fit(lines: &mut Vec<Line>, slots: usize) {
    while lines.len() > slots {
        let least = lines.iter().map(|l| l.keep).min().unwrap_or(0);
        let mut at = lines.iter().rposition(|l| l.keep == least).unwrap_or(0);
        while lines.remove(at).rest && at > 0 {
            at -= 1;
        }
    }
    // A blank first or last line is no use.
    while lines.first().is_some_and(|l| l.segs.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.segs.is_empty()) {
        lines.pop();
    }
}

/// `line` on row `y` of `area`, cut at the area's right edge. On the
/// title while it lights up (`lit`: the frame, below [`SHINE_FRAMES`]),
/// the columns from the front on are muted, not bold: the front moves from
/// the title's left edge in frame 0 to its right edge.
fn put(buf: &mut Buffer, area: Rect, y: u16, line: &Line, lit: Option<u32>) {
    for seg in &line.segs {
        if seg.x >= area.width {
            continue;
        }
        let room = usize::from(area.width - seg.x);
        buf.set_stringn(area.x + seg.x, area.y + y, &seg.text, room, seg.style);
    }
    if let (Some((x, tw)), Some(f)) = (line.reveal, lit) {
        let front = u32::from(x) + u32::from(tw) * f / SHINE_FRAMES;
        let end = (u32::from(x) + u32::from(tw)).min(u32::from(area.width));
        let dark = style(Role::Muted).remove_modifier(Modifier::BOLD);
        for c in front..end {
            buf[(area.x + c as u16, area.y + y)].set_style(dark);
        }
    }
}

/// The full screen's lines (without the keys), `w` columns wide.
fn full(s: &Start, w: u16, f: u32) -> Vec<Line> {
    let l = (w - FULL_WIDTH) / 2;
    let mut out = title(s, w);
    out.push(Line::new(keep::GAP));
    out.push(crab(s, l, w, f));
    out.extend(track(s, l));
    let cells = cells(
        s,
        l + 2,
        w,
        w.saturating_sub(l + 2).min(CELLS_PER_ROW as u16),
        f,
    );
    if !cells.is_empty() {
        out.push(Line::new(keep::GAP));
        out.extend(cells);
    }
    let body = body(&s.rows, l, w);
    if !body.is_empty() {
        out.push(Line::new(keep::GAP));
        out.extend(body);
    }
    let end = action(s, w, f);
    if !end.is_empty() {
        out.push(Line::new(keep::GAP));
        out.extend(end);
    }
    out
}

/// The compact form's lines (without the keys): no big letters, no crab.
fn compact(s: &Start, w: u16, f: u32) -> Vec<Line> {
    let m = match w {
        40.. => 2,
        10.. => 1,
        _ => 0,
    };
    let room = w.saturating_sub(2 * m);
    let name = s.name.as_deref().unwrap_or(TOOL);
    let head = if s.under.is_empty() {
        name.to_string()
    } else {
        format!("{name} {}", s.under)
    };
    let mut out = vec![Line::new(keep::MUST).at(m, cut(&head, room), style(Role::Heading))];
    out.push(Line::new(keep::LABELS).at(m, cut(&step_words(&s.stations), room), style(Role::Text)));
    let cells = cells(s, m, w, room, f);
    if !cells.is_empty() {
        out.push(Line::new(keep::GAP));
        out.extend(cells);
    }
    let body = body(&s.rows, m, w);
    if !body.is_empty() {
        out.push(Line::new(keep::GAP));
        out.extend(body);
    }
    let end = action(s, w, f);
    if !end.is_empty() {
        out.push(Line::new(keep::GAP));
        out.extend(end);
    }
    out
}

/// "Step 3 of 5: move, 7 of 19": the station the run is at.
fn step_words(stations: &[Station; 5]) -> String {
    let at = stations
        .iter()
        .position(|s| matches!(s.state, StationState::Here | StationState::Trouble))
        .or_else(|| stations.iter().position(|s| s.state == StationState::Ahead));
    let Some(i) = at else {
        return format!("All {} steps done", stations.len());
    };
    let [first, second] = &stations[i].label;
    let sep = if second.starts_with(|c: char| c.is_ascii_digit()) {
        ", "
    } else {
        " "
    };
    let what = if second.is_empty() {
        first.clone()
    } else {
        format!("{first}{sep}{second}")
    };
    format!("Step {} of {}: {what}", i + 1, stations.len())
}

/// The title (big letters when they fit, else one bold line) and the line
/// under it, centred.
fn title(s: &Start, w: u16) -> Vec<Line> {
    let name = s.name.as_deref().unwrap_or(TOOL);
    let heading = style(Role::Heading);
    let mut out = Vec::new();
    match big(name).filter(|(top, _)| width(top) <= w) {
        Some((top, bottom)) => {
            let (x, tw) = (centre(&top, w), width(&top));
            for row in [top, bottom] {
                let mut line = Line::new(keep::MUST).at(x, row, heading);
                line.reveal = Some((x, tw));
                out.push(line);
            }
        }
        None => {
            let text = cut(name, w);
            let (x, tw) = (centre(&text, w), width(&text));
            let mut line = Line::new(keep::MUST).at(x, text, heading);
            line.reveal = Some((x, tw));
            out.push(line);
        }
    }
    if !s.under.is_empty() {
        let under = cut(&s.under, w);
        out.push(Line::new(keep::UNDER).at(centre(&under, w), under, style(Role::Text)));
    }
    out
}

/// The crab's line: `(V)(o,,o)(V)` above the point `at` on the track,
/// within the window.
fn crab(s: &Start, l: u16, w: u16, f: u32) -> Line {
    let claw = if s.mood == Mood::Walking && f % 2 == 1 {
        "(v)"
    } else {
        "(V)"
    };
    let eye = match s.mood {
        Mood::Walking | Mood::Still => 'o',
        Mood::Asleep => '-',
        Mood::Glad => '^',
    };
    let at = if s.at.is_finite() {
        s.at.clamp(0.0, 4.0)
    } else {
        0.0
    };
    let point = l + 2 + (at * f32::from(SPACING)).round() as u16;
    let x = point.saturating_sub(CRAB / 2).min(w.saturating_sub(CRAB));
    Line::new(keep::CRAB).at(x, format!("{claw}({eye},,{eye}){claw}"), style(Role::Text))
}

/// The track (`C ●━━━…━○ Rust`) and the two lines of labels under it.
fn track(s: &Start, l: u16) -> Vec<Line> {
    let dot = |i: usize| l + 2 + SPACING * i as u16;
    let mut rail = Line::new(keep::MUST).at(l, "C", style(Role::Text));
    let mut first = Line::new(keep::LABELS);
    let mut second = Line::new(keep::CRAB);
    let last = s.stations.len() - 1;
    for (i, st) in s.stations.iter().enumerate() {
        let (mark, role) = match st.state {
            StationState::Done => ("●", Role::Good),
            StationState::Here => ("◉", Role::Heading),
            StationState::Ahead => ("○", Role::Muted),
            StationState::Trouble => ("●", Role::Attention),
        };
        rail = rail.at(dot(i), mark, style(role));
        if i < last {
            let both =
                st.state == StationState::Done && s.stations[i + 1].state == StationState::Done;
            let role = if both { Role::Good } else { Role::Muted };
            rail = rail.at(
                dot(i) + 1,
                "━".repeat(usize::from(SPACING - 1)),
                style(role),
            );
        }
        let words = match st.state {
            StationState::Here => style(Role::Heading),
            StationState::Ahead => style(Role::Muted),
            StationState::Done | StationState::Trouble => style(Role::Text),
        };
        let room = SPACING - 1;
        if st.state == StationState::Done {
            first = first
                .at(dot(i), cut(&st.label[0], room - 2), words)
                .then(" ✓", style(Role::Good));
        } else {
            first = first.at(dot(i), cut(&st.label[0], room), words);
        }
        second = second.at(dot(i), cut(&st.label[1], room), words);
    }
    rail = rail.at(dot(last) + 2, "Rust", style(Role::Text));
    let mut out = vec![rail, first];
    if !second.segs.iter().all(|s| s.text.is_empty()) {
        out.push(second);
    }
    out
}

/// The cells from column `x`, at most `room` wide: one row, rows of
/// [`CELLS_PER_ROW`], or one bar; the words beside a single row when they
/// fit, under otherwise.
fn cells(s: &Start, x: u16, w: u16, room: u16, f: u32) -> Vec<Line> {
    let n = s.cells.len();
    let words = (!s.cells_line.is_empty()).then(|| cut(&s.cells_line, w.saturating_sub(x)));
    let mut out = Vec::new();
    // The accent is the action's when there is one.
    let hand = if s.action.is_some() {
        let h = style(Role::Heading);
        if f % 2 == 1 {
            h.remove_modifier(Modifier::BOLD)
        } else {
            h
        }
    } else {
        pulse(f)
    };
    let look = |c: Cell| match c {
        Cell::Done => ("■", style(Role::Good)),
        Cell::InHand => ("▣", hand),
        Cell::NeedsYou => ("▲", style(Role::Attention)),
        Cell::ToGo => ("□", style(Role::Muted)),
        Cell::StaysC => ("·", style(Role::Muted)),
    };
    let row = |cells: &[Cell]| {
        let mut line = Line::new(keep::CELLS);
        let mut at = x;
        for c in cells {
            let (mark, st) = look(*c);
            match line.segs.last_mut() {
                Some(seg) if seg.style == st => seg.text.push_str(mark),
                _ => line = line.at(at, mark, st),
            }
            at += 1;
        }
        line
    };
    if n > 0 && n <= usize::from(room).min(CELLS_PER_ROW) {
        let mut line = row(&s.cells);
        if let Some(t) = &words {
            let beside = line.end() + 3;
            if beside + width(t) <= w {
                line = line.at(beside, t.clone(), style(Role::Text));
                out.push(line);
                return out;
            }
        }
        out.push(line);
    } else if n > 0 && n <= CELLS_MAX && usize::from(room) >= CELLS_PER_ROW {
        out.extend(s.cells.chunks(CELLS_PER_ROW).map(row));
    } else if n > 0 && room > 0 {
        out.push(bar(&s.cells, x, room));
    }
    if let Some(t) = words {
        out.push(Line::new(keep::CELLS_LINE).at(x, t, style(Role::Text)));
    }
    out
}

/// The cells as one bar `room` wide: done good, needs-you attention, the
/// rest muted, each in proportion and never a part that exists as none.
fn bar(cells: &[Cell], x: u16, room: u16) -> Line {
    let count = |want: &[Cell]| cells.iter().filter(|c| want.contains(c)).count();
    let counts = [
        count(&[Cell::Done]),
        count(&[Cell::NeedsYou]),
        count(&[Cell::ToGo, Cell::InHand, Cell::StaysC]),
    ];
    let [done, needs, rest] = shares(counts, usize::from(room));
    let mut line = Line::new(keep::CELLS);
    let mut at = x;
    for (n, mark, role) in [
        (done, "█", Role::Good),
        (needs, "█", Role::Attention),
        (rest, "░", Role::Muted),
    ] {
        if n > 0 {
            line = line.at(at, mark.repeat(n), style(role));
            at += n as u16;
        }
    }
    line
}

/// `width` columns shared among `counts` in proportion (the largest
/// remainders get the odd columns), a part that exists never at zero
/// while there are columns enough.
pub(crate) fn shares(counts: [usize; 3], width: usize) -> [usize; 3] {
    let total: usize = counts.iter().sum();
    let mut out = [0; 3];
    if total == 0 || width == 0 {
        return out;
    }
    let mut rem = [(0, 0); 3];
    for i in 0..3 {
        let exact = counts[i] * width;
        out[i] = exact / total;
        rem[i] = (exact % total, i);
    }
    rem.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut left = width - out.iter().sum::<usize>();
    for (_, i) in rem {
        if left > 0 && counts[i] > 0 {
            out[i] += 1;
            left -= 1;
        }
    }
    for i in 0..3 {
        if counts[i] > 0 && out[i] == 0 {
            let big = (0..3).max_by_key(|j| out[*j]).unwrap_or(0);
            if out[big] > 1 {
                out[big] -= 1;
                out[i] = 1;
            }
        }
    }
    out
}

/// The body's lines from column `x` in a window `w` wide.
fn body(rows: &[Row], x: u16, w: u16) -> Vec<Line> {
    let room = w.saturating_sub(x);
    let labels = rows
        .iter()
        .filter_map(|r| match r {
            Row::Fact { label, .. } => Some(width(label)),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let label_w = (labels + 3).max(14).min(room / 2);
    let names = rows
        .iter()
        .filter_map(|r| match r {
            Row::Step { name, .. } => Some(width(name)),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let value_x = x + label_w;
    let value_room = w.saturating_sub(value_x);
    let mut out = Vec::new();
    for row in rows {
        match row {
            Row::Heading(t) => {
                out.push(Line::new(keep::BODY).at(x, cut(t, room), style(Role::Heading)));
            }
            Row::Fact {
                label,
                value,
                state,
            } => {
                let (mark, role) = match state {
                    State::Plain => ("", Role::Text),
                    State::Good => ("✓ ", Role::Good),
                    State::Attention => ("⚠ ", Role::Attention),
                    State::Bad => ("✗ ", Role::Bad),
                    State::Dim => ("", Role::Muted),
                };
                // The value wraps in its own column, under its first word
                // (past the mark), two lines at most: never into the
                // label's.
                let indent = width(mark);
                let lines = wrap_two(value, value_room.saturating_sub(indent));
                let written = label == WRITTEN_TO;
                let keep = match written {
                    true => keep::WRITTEN,
                    false => keep::BODY,
                };
                for (i, part) in lines.into_iter().enumerate() {
                    let mut line = if i == 0 {
                        Line::new(keep)
                            .at(x, cut(label, label_w.saturating_sub(1)), style(Role::Label))
                            .at(value_x, format!("{mark}{part}"), style(role))
                    } else {
                        // A state's colour stays beside its mark: the rest
                        // of its words plain (a muted value stays muted).
                        let rest = if role == Role::Muted {
                            Role::Muted
                        } else {
                            Role::Text
                        };
                        Line::new(keep).at(value_x + indent, part, style(rest))
                    };
                    // The folder goes with the words on its second line.
                    line.rest = written && i > 0;
                    out.push(line);
                }
            }
            Row::More(t) => {
                for (i, part) in wrap_two(t, value_room).into_iter().enumerate() {
                    let mut line = Line::new(keep::BODY).at(value_x, part, style(Role::Text));
                    line.rest = i > 0;
                    out.push(line);
                }
            }
            Row::Step { n, name, what } => {
                let what_x = x + 5 + names + 3;
                out.push(
                    Line::new(keep::BODY)
                        .at(x, format!("  {n:>1}  "), style(Role::Text))
                        .at(x + 5, name.clone(), style(Role::Text))
                        .at(
                            what_x,
                            cut(what, w.saturating_sub(what_x)),
                            style(Role::Muted),
                        ),
                );
            }
            Row::Choice { text, selected } => {
                let line = if *selected {
                    Line::new(keep::BODY).at(
                        x,
                        cut(&format!("▸ {text}"), room),
                        style(Role::Selected),
                    )
                } else {
                    Line::new(keep::BODY).at(x, cut(&format!("  {text}"), room), style(Role::Text))
                };
                out.push(line);
            }
            Row::Text(t) => {
                for part in wrap(t, room) {
                    out.push(Line::new(keep::BODY).at(x, part, style(Role::Text)));
                }
            }
            Row::Gap => out.push(Line::new(keep::GAP)),
        }
    }
    out
}

/// The action (`▶  press Space to begin`, centred, pulsing; muted while it
/// waits) and the answer to an early Space or else the note under it (muted,
/// centred, wrapped).
fn action(s: &Start, w: u16, f: u32) -> Vec<Line> {
    let mut out = Vec::new();
    if let Some(a) = &s.action {
        let text = cut(&format!("▶  {a}"), w);
        let look = match s.waits {
            true => style(Role::Muted),
            false => pulse(f),
        };
        out.push(Line::new(keep::MUST).at(centre(&text, w), text, look));
    }
    if let Some(n) = s.answer.as_ref().or(s.note.as_ref()) {
        let keep = match s.said || s.answer.is_some() {
            true => keep::CELLS_LINE,
            false => keep::NOTE,
        };
        for part in wrap(n, w.saturating_sub(4).max(1)) {
            out.push(Line::new(keep).at(centre(&part, w), part, style(Role::Muted)));
        }
    }
    out
}

/// The keys' line, centred: each key bold, its words muted; the pairs
/// that do not fit are left out from the end.
fn keys_line(keys: &[(String, String)], w: u16) -> Option<Line> {
    if keys.is_empty() {
        return None;
    }
    let total = |n: usize, sep: u16| -> u16 {
        keys[..n]
            .iter()
            .map(|(k, d)| width(k) + 2 + width(d))
            .sum::<u16>()
            + sep * n.saturating_sub(1) as u16
    };
    let (n, sep) = (1..=keys.len())
        .rev()
        .flat_map(|n| [(n, 6), (n, 3)])
        .find(|(n, sep)| total(*n, *sep) <= w)
        .unwrap_or((1, 0));
    let mut line = Line::new(keep::MUST);
    let mut x = w.saturating_sub(total(n, sep)) / 2;
    for (i, (k, d)) in keys[..n].iter().enumerate() {
        if i > 0 {
            x += sep;
        }
        line = line.at(x, k.clone(), style(Role::Heading)).at(
            x + width(k) + 2,
            d.clone(),
            style(Role::Muted),
        );
        x += width(k) + 2 + width(d);
    }
    Some(line)
}
