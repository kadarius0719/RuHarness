//! The speed note (docs/SPEED-BUDGET-DESIGN.md §4): what `harness migrate
//! <piece> --steer-speed` tells the model, written from the piece's stored
//! Speed rows alone — one function of them, so the same rows give the same
//! bytes. Nothing is read from the Rust and no profiler runs: the proof of
//! section 6 showed a note of this shape enough on lz4's `u-lz4hc`.
//!
//! The workloads' arguments are the person's free text: each is cut and
//! made safe, so a note is never refused for what a workload holds, and
//! the note always fits a steer note ([`MAX_STEER_NOTE_BYTES`], accepted by
//! [`note_problem`]).

use super::budget::{slower_shift, UnitNow};
use super::results::{Row, Run};
use super::stats;
use super::words::{self, TIME_MARGIN};
use super::workloads::{Workloads, INPUT_ARG};
use crate::attempts::{note_problem, MAX_STEER_NOTE_BYTES};

/// The most workloads a note lists (the worst first).
pub const MAX_NOTE_WORKLOADS: usize = 3;
/// The most bytes one argument is shown with (`…` included).
pub const MAX_ARG_SHOWN: usize = 48;
/// The most bytes a workload's arguments are shown with, all together.
pub const MAX_ARGS_SHOWN: usize = 160;
/// The most bytes the program's name, the CPU's name and the Rust
/// compiler's line are each shown with.
const MAX_NAME_SHOWN: usize = 64;
/// The most bytes a failed check's name is shown with.
const MAX_CHECK_SHOWN: usize = 40;

/// The fixed paragraph's opening sentence.
const ASK: &str = "Make this piece's Rust faster on these runs.";
/// Where to look.
const WHERE: &str = "Work out from the arguments which of the piece's functions these runs \
                     spend their time in, and compare how the C and your Rust do the innermost \
                     loops there.";
/// Said when no argument of a listed workload starts with `-`.
const NO_FLAGS: &str = "The arguments do not say which part of the piece these runs use: start \
                        from the functions the checks exercise most.";
/// Said when a listed workload has instruction counts.
const INSTRUCTIONS: &str =
    "The instruction counts say how much more work the Rust does for the same result.";
/// The usual causes (the one sentence a note may lose to fit).
const CAUSES: &str = "The usual causes in translated Rust: a checked read or a test repeated for \
                      every element where one check per call or per candidate would do; a byte \
                      read at a time where the C reads a word; an index recomputed so the \
                      compiler cannot lift its bounds check out of the loop; a value rebuilt on \
                      every iteration; a helper too large to be inlined.";
/// From how many percent slower a gap is called steep (five times as slow).
const STEEP_PERCENT: f64 = 400.0;
/// Said before the usual causes, and trimmed with them, when a listed
/// workload is steeply slower: a gap of that size was, the first time one
/// was met (cmark's scanners on 2026-12-15, fifty times as slow), not in
/// any inner loop but in the shim, which walked to the end of the text
/// before every call; the model found it from the measurement alone and
/// asked for this hint.
const STEEP: &str = "A gap this large is rarely a slower inner loop: look first for work that \
                     grows with the size of the input and is done again on every call, for \
                     example a whole string or buffer measured, copied or converted (in ffi.rs \
                     too) before a call that the C answers after reading a few bytes.";
/// The two rules, never trimmed.
const RULES: &str = "Keep the behaviour byte for byte: the judge runs every check again. Keep \
                     logic.rs free of unsafe. Change only what these runs need.";

/// An earlier speed try of the same seed that failed the judge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedTry {
    /// Its id.
    pub id: String,
    /// What failed: the first failed check's name, or its outcome
    /// (`blocked`, `format`, `truncated`) when the judge stored no check.
    pub failed: String,
}

/// Why there is no note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteRefusal {
    /// No measured row of the piece is current.
    NotMeasured,
    /// No current row is surely slower than the C.
    NotSlower,
}

impl NoteRefusal {
    /// The refusal in a person's words, with the way out (`tool`: the
    /// mapped tool open, so the command runs as printed).
    pub fn words(self, unit: &str, tool: Option<&str>) -> String {
        match self {
            NoteRefusal::NotMeasured => format!(
                "{unit} has no current speed measurement of the Rust it uses — measure it first: \
                 {}",
                crate::runtime_view::command_line(&format!("perf run --unit {unit}"), tool)
            ),
            NoteRefusal::NotSlower => format!(
                "{unit} is not slower than the C on any workload measured now — there is \
                 nothing to make faster ({} shows its rows)",
                crate::runtime_view::command_line("perf show", tool)
            ),
        }
    }
}

/// One workload line's facts.
struct Listed<'a> {
    row: &'a Row,
    shift: (f64, f64, f64),
}

/// How hard the note is trimmed to fit (one step a level).
#[derive(Clone, Copy)]
struct Trim {
    /// Bytes for a workload's arguments, all together (0: `…`).
    args: usize,
    /// Bytes for one argument.
    arg: usize,
    /// Earlier tries named by id (the rest are counted).
    earlier: usize,
    /// The usual causes are said.
    causes: bool,
    /// Workloads listed.
    workloads: usize,
}

/// The speed note of `unit` (its rows with today's currency), from the
/// workloads file (`None`: not readable now; the workload's id stands in
/// for its arguments), `input_bytes` (the size of a workload's input file,
/// target-relative, when it can be read) and the earlier speed tries of the
/// same seed that failed the judge — or why there is none.
///
/// Listed: the current rows the row words answer "slower" (surely past the
/// 2 % line; "probably slower" is not enough), the worst first, at most
/// [`MAX_NOTE_WORKLOADS`]. Each line gives the program and its arguments
/// (`{input}` as the input's file name, then its size), the answer with its
/// interval, the medians of the instructions and the cycles of both sides
/// with their ratio, and the memory of both sides — each part only when the
/// row holds its values. Then the earlier failed tries, then the fixed
/// paragraph (when a listed workload is at least five times as slow, it
/// says before the usual causes where such a gap usually comes from).
/// Trimmed to fit, in this order: the arguments, the earlier tries (counted
/// instead of named), the usual causes (and that sentence with them), the
/// workloads past the first; never the two rules.
pub fn speed_note(
    unit: &UnitNow<'_>,
    workloads: Option<&Workloads>,
    input_bytes: &dyn Fn(&str) -> Option<u64>,
    earlier: &[FailedTry],
) -> Result<String, NoteRefusal> {
    let current: Vec<&Row> = unit
        .rows
        .iter()
        .filter(|r| r.out_of_date.is_empty() && r.row.outcome == "measured")
        .map(|r| r.row)
        .collect();
    if current.is_empty() {
        return Err(NoteRefusal::NotMeasured);
    }
    let mut listed: Vec<Listed> = current
        .into_iter()
        .filter_map(|row| slower_shift(unit.id, row).map(|shift| Listed { row, shift }))
        .collect();
    if listed.is_empty() {
        return Err(NoteRefusal::NotSlower);
    }
    // The worst first; equal estimates keep the rows' order.
    listed.sort_by(|a, b| b.shift.0.total_cmp(&a.shift.0));
    listed.truncate(MAX_NOTE_WORKLOADS);
    let mut levels: Vec<Trim> = Vec::new();
    let full = Trim {
        args: MAX_ARGS_SHOWN,
        arg: MAX_ARG_SHOWN,
        earlier: earlier.len(),
        causes: true,
        workloads: listed.len(),
    };
    levels.push(full);
    for (args, arg) in [(96, MAX_ARG_SHOWN), (48, 24), (0, 0)] {
        levels.push(Trim { args, arg, ..full });
    }
    let bare = Trim {
        args: 0,
        arg: 0,
        ..full
    };
    for n in (0..earlier.len()).rev() {
        levels.push(Trim { earlier: n, ..bare });
    }
    let no_causes = Trim {
        earlier: 0,
        causes: false,
        ..bare
    };
    levels.push(no_causes);
    for n in (1..listed.len()).rev() {
        levels.push(Trim {
            workloads: n,
            ..no_causes
        });
    }
    let mut note = String::new();
    for trim in levels {
        note = render(&listed, workloads, input_bytes, earlier, trim);
        if note.len() <= MAX_STEER_NOTE_BYTES
            && note_problem(&note, MAX_STEER_NOTE_BYTES, true).is_none()
        {
            break;
        }
    }
    Ok(note)
}

fn render(
    listed: &[Listed],
    workloads: Option<&Workloads>,
    input_bytes: &dyn Fn(&str) -> Option<u64>,
    earlier: &[FailedTry],
    trim: Trim,
) -> String {
    let listed = &listed[..trim.workloads.min(listed.len())];
    let mut out = format!(
        "Speed. The harness measured the whole program with this piece's Rust against the all-C \
         program ({}):\n",
        computer(listed)
    );
    let mut flags = false;
    let mut counted = false;
    for l in listed {
        let w = workloads.and_then(|w| w.get(&l.row.workload));
        flags |= w.is_some_and(|w| w.args.iter().any(|a| a.starts_with('-')));
        let (line, has_counts) = workload_line(l, w, input_bytes, trim);
        counted |= has_counts;
        out.push_str(&line);
        out.push('\n');
    }
    if !earlier.is_empty() {
        out.push_str(&earlier_line(earlier, trim.earlier));
        out.push('\n');
    }
    let mut para = vec![ASK, WHERE];
    if !flags {
        para.push(NO_FLAGS);
    }
    if counted {
        para.push(INSTRUCTIONS);
    }
    if trim.causes {
        if listed.iter().any(|l| l.shift.0 >= STEEP_PERCENT) {
            para.push(STEEP);
        }
        para.push(CAUSES);
    }
    para.push(RULES);
    out.push_str(&para.join(" "));
    out
}

/// The opening line's parenthesis: the computer and the runs a side.
fn computer(listed: &[Listed]) -> String {
    let id = |r: &Row| {
        (
            r.inputs.computer.cpu.clone(),
            r.inputs.compilers.rustc.clone(),
        )
    };
    let first = id(listed[0].row);
    let mut parts = Vec::new();
    if listed.iter().all(|l| id(l.row) == first) {
        let cpu = shown(&first.0, MAX_NAME_SHOWN);
        if !cpu.trim().is_empty() {
            parts.push(cpu);
        }
        if let Some(line) = first.1.as_deref().and_then(|r| r.lines().next()) {
            let line = shown(line.trim(), MAX_NAME_SHOWN);
            if !line.is_empty() {
                parts.push(line);
            }
        }
    } else {
        parts.push("measured on more than one computer".into());
    }
    let runs: Vec<u32> = listed.iter().filter_map(|l| l.row.runs).collect();
    match (runs.iter().min(), runs.iter().max()) {
        (Some(lo), Some(hi)) if lo == hi => parts.push(format!("{lo} runs a side")),
        (Some(lo), Some(hi)) => parts.push(format!("{lo} to {hi} runs a side")),
        _ => {}
    }
    parts.join(", ")
}

/// One workload's line, and whether it holds instruction counts.
fn workload_line(
    l: &Listed,
    w: Option<&super::workloads::Workload>,
    input_bytes: &dyn Fn(&str) -> Option<u64>,
    trim: Trim,
) -> (String, bool) {
    let row = l.row;
    let mut line = format!("- {}", shown(&row.inputs.program_name, MAX_NAME_SHOWN));
    match w {
        Some(w) => {
            let input_name = w.input.as_deref().map(|rel| {
                let name = rel.rsplit('/').next().unwrap_or(rel);
                shown(name, MAX_ARG_SHOWN)
            });
            let args = args_shown(&w.args, input_name.as_deref(), trim);
            if !args.is_empty() {
                line.push(' ');
                line.push_str(&args);
            }
            if let Some(size) = w.input.as_deref().and_then(input_bytes) {
                line.push_str(&format!(" ({} input)", size_words(size)));
            }
        }
        None => line.push_str(&format!(
            " (workload {})",
            shown(&row.workload, MAX_ARG_SHOWN)
        )),
    }
    line.push_str(": ");
    line.push_str(&answer(l.shift));
    let c = row.c.as_deref().unwrap_or_default();
    let o = row.other.as_deref().unwrap_or_default();
    let med = |runs: &[Run], f: fn(&Run) -> Option<u64>| {
        stats::median(
            &runs
                .iter()
                .map(|r| f(r).map(|v| v as f64))
                .collect::<Vec<_>>(),
        )
    };
    let ins = (med(o, |r| r.instructions), med(c, |r| r.instructions));
    let cyc = (med(o, |r| r.cycles), med(c, |r| r.cycles));
    let mem = (med(o, |r| r.memory), med(c, |r| r.memory));
    let mut work = String::new();
    let mut counted = false;
    if let (Some(rust), Some(cc)) = ins {
        if cc > 0.0 {
            counted = true;
            work.push_str(&format!(
                "the Rust ran {} instructions where the C ran {} ({:.2} times)",
                count_words(rust),
                count_words(cc),
                rust / cc
            ));
        }
    }
    if let (Some(rust), Some(cc)) = cyc {
        if counted {
            work.push_str(&format!(
                ", in {} cycles for the C's {}",
                count_words(rust),
                count_words(cc)
            ));
        } else {
            work.push_str(&format!(
                "the Rust ran {} cycles where the C ran {}",
                count_words(rust),
                count_words(cc)
            ));
        }
    }
    if !work.is_empty() {
        line.push_str("; ");
        line.push_str(&work);
    }
    if let (Some(rust), Some(cc)) = mem {
        line.push_str(&format!(
            "; memory {} for {}",
            words::bytes(rust),
            words::bytes(cc)
        ));
    }
    line.push('.');
    (line, counted)
}

/// The answer with its interval: `64 % slower (62 to 66 %)`, or `2.4 times
/// as slow (2.3 to 2.5 times)` from 100 % on.
fn answer((x, lo, hi): (f64, f64, f64)) -> String {
    if x >= 99.95 {
        let r = |p: f64| words::fmt_fixed(1.0 + p / 100.0, 1);
        let (a, b) = (r(lo), r(hi));
        let range = if a == b {
            format!("{a} times")
        } else {
            format!("{a} to {b} times")
        };
        return format!("{} times as slow ({range})", r(x));
    }
    let (a, b) = (words::end(lo, &[TIME_MARGIN]), words::end(hi, &[]));
    let range = if a == b {
        format!("{a} %")
    } else {
        format!("{a} to {b} %")
    };
    format!("{} % slower ({range})", words::pct(x))
}

/// A count for people: `31.1 billion`, `812.4 million`, else whole.
fn count_words(v: f64) -> String {
    if v >= 1e9 {
        format!("{:.1} billion", v / 1e9)
    } else if v >= 1e6 {
        format!("{:.1} million", v / 1e6)
    } else {
        format!("{}", v.round() as u64)
    }
}

/// An input's size in MB: whole from 10 MB, one decimal from 0.1 MB.
fn size_words(b: u64) -> String {
    let mb = b as f64 / 1e6;
    if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else if mb >= 0.05 {
        format!("{mb:.1} MB")
    } else {
        "under 0.1 MB".into()
    }
}

/// The arguments as shown: `{input}` as the input's file name, each cut to
/// `trim.arg` bytes and all to `trim.args` (`…` when cut; only `…` when the
/// arguments are trimmed away).
fn args_shown(args: &[String], input_name: Option<&str>, trim: Trim) -> String {
    if args.is_empty() {
        return String::new();
    }
    if trim.args == 0 {
        return "…".into();
    }
    let each: Vec<String> = args
        .iter()
        .map(|a| match (a.as_str(), input_name) {
            (INPUT_ARG, Some(name)) => name.to_string(),
            _ => shown(a, trim.arg),
        })
        .collect();
    cut(&each.join(" "), trim.args)
}

/// `text` made safe to travel in a note (every character a terminal or a
/// prompt must not take as itself — a control character among them — as
/// `?`) and cut to `max` bytes.
fn shown(text: &str, max: usize) -> String {
    cut(&crate::text::safe_line(text), max)
}

/// `text` cut to at most `max` bytes on a character boundary, ending `…`
/// when cut.
fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let room = max.saturating_sub('…'.len_utf8());
    let mut end = room;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", text[..end].trim_end())
}

/// `Earlier attempts at this failed the judge: a-1234 (differential-driver),
/// a-5678 (blocked).`, naming `named` of them and counting the rest.
fn earlier_line(earlier: &[FailedTry], named: usize) -> String {
    let mut items: Vec<String> = earlier
        .iter()
        .take(named)
        .map(|t| {
            let why: String = t
                .failed
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(MAX_CHECK_SHOWN)
                .collect();
            let id = shown(&t.id, MAX_NAME_SHOWN);
            if why.is_empty() {
                id
            } else {
                format!("{id} ({why})")
            }
        })
        .collect();
    let rest = earlier.len() - items.len();
    match (items.is_empty(), rest) {
        (true, n) => format!("Earlier attempts at this failed the judge: {n} in all."),
        (false, 0) => format!(
            "Earlier attempts at this failed the judge: {}.",
            items.join(", ")
        ),
        (false, n) => {
            items.push(format!("and {n} more"));
            format!(
                "Earlier attempts at this failed the judge: {}.",
                items.join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests;
