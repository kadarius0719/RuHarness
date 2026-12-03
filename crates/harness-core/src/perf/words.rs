//! What perf says about a row (docs/PERF-DESIGN.md §3.8 and build notes
//! 10–21): computed from the stored numbers and closed values on every
//! read, the same in the CLI, the cockpit and the MCP reads. Std only.

use super::results::{Difference, Row, Run, SetupFacts};
use super::stats::{self, Shift};

/// The time margin, in percent.
pub const TIME_MARGIN: f64 = 2.0;
/// The instructions margin, in percent.
pub const INSTRUCTIONS_MARGIN: f64 = 1.5;
/// The floor of a full run: instructions.
pub const FLOOR_INSTRUCTIONS: f64 = 1e9;
/// The floor of a full run: CPU time, in microseconds.
pub const FLOOR_CPU_US: f64 = 500_000.0;
/// Above this median footprint (either side) a short run keeps its memory
/// line.
pub const MEMORY_LINE_BYTES: f64 = 4.0 * 1024.0 * 1024.0;
/// Rust's fixed start-up, in instructions (§6).
pub const STARTUP_INSTRUCTIONS: f64 = 1.04e7;
/// The start-up note's interval's highest upper end (build note 18).
pub const STARTUP_UPPER: f64 = 2.6e7;
/// The widest a short form may be, in columns.
pub const SHORT_WIDTH: usize = 26;
/// The CLI's width.
pub const CLI_WIDTH: usize = 80;

/// Which side a row measures against the C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side<'a> {
    /// The C alone.
    C,
    /// A unit's program: the C with only that unit's Rust.
    Unit(&'a str),
    /// The program as it stands.
    AsItStands,
}

impl Side<'_> {
    /// How a sentence names the other side's code.
    fn rust(&self) -> String {
        match self {
            Side::C => "the C".into(),
            Side::Unit(id) => format!("{id}'s Rust"),
            Side::AsItStands => "the program as it stands".into(),
        }
    }
}

/// What a row's words need beside the row.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// The side.
    pub side: Side<'a>,
    /// The workload's id.
    pub workload: &'a str,
    /// The workload's input as written, when it has one.
    pub input: Option<&'a str>,
    /// The mapped tool open, so the commands the words name run as
    /// printed (`None` for a folder-form target).
    pub tool: Option<&'a str>,
}

/// Every value [`RowWords::answer`] takes — the MCP's closed set: the time
/// answers, then each outcome's own.
pub const ANSWERS: &[&str] = &[
    "about-as-fast",
    "slower",
    "faster",
    "probably-slower",
    "probably-faster",
    "close-call-slower",
    "close-call-faster",
    "no-clear-difference",
    "cant-tell-estimate",
    "cant-tell-short-run",
    "cant-tell-too-few",
    "cant-tell-slow-cores",
    "baseline",
    "too-short",
    "behaves-differently",
    "stopped-by-sigkill",
    "run-failed-timeout",
    "run-failed-exit",
    "run-failed-signal",
    "c-unstable",
    "c-crashed",
    "c-timed-out",
    "output-too-large",
    "c-could-not-start",
    "could-not-start",
    "not-verified",
    "replaces-mismatch",
    "crate-does-not-build",
    "does-not-link",
    "mixed-panic",
    "input-unusable",
    "run-failed: unmeasurable",
];

/// A row's words.
#[derive(Debug, Clone, PartialEq)]
pub struct RowWords {
    /// The headline (after "perf: <side> on <workload> — ").
    pub headline: String,
    /// The details, each a fragment the CLI joins with " · ".
    pub details: Vec<String>,
    /// The short form, at most [`SHORT_WIDTH`] columns.
    pub short: String,
    /// The worst-first order's key: lower is worse; ties by `rank.1`,
    /// higher first — for slower kinds the shift, for faster kinds the
    /// signed shift (negative), so a smaller gain counts as worse.
    pub rank: (u8, f64),
    /// The MCP answer, from a closed set.
    pub answer: &'static str,
    /// The row's time shift and interval in percent, only when the answer
    /// is not a can't-tell kind.
    pub shift: Option<(f64, f64, f64)>,
    /// Whether "measure again with 31 runs" applies (build note 12).
    pub offers_more_runs: bool,
    /// A measured row's own numbers, in the form the C row gives its own:
    /// `CPU 3.13 s`, then `7.10 MB` when memory was measured — the side's
    /// medians, from the stored runs. Empty on every other row.
    pub numbers: Vec<String>,
    /// The answer as a wide row shows it: the short form, except that
    /// "about as fast" carries its small difference inside it, `about as
    /// fast (0.4 % less time)` — never a finding of its own.
    pub wide: String,
    /// Set only on the C alone's row when its own runs say it was measured
    /// on a busy computer (most of a run's work off the fast cores, or the
    /// load past the cores): the sentence that says so, also the first of
    /// [`Self::details`]. The short and wide forms then end with the mark
    /// (`· busy computer`, `· measured on a busy computer`). `None` on
    /// every other row.
    pub busy: Option<String>,
}

impl RowWords {
    /// The row's words in `width` columns: its numbers, then its answer
    /// (`CPU 3.13 s against 2.31 s · 7.10 MB · slower 35 % (34–36 %)`).
    /// When that is too wide the memory goes first, then `against …`, then
    /// the CPU time, then the answer's interval — never the answer; the
    /// short form when even that does not fit.
    pub fn line(&self, width: usize) -> String {
        for keep in (0..=self.numbers.len()).rev() {
            let line = with_answer(&join_numbers(&self.numbers[..keep]), &self.wide);
            if line.chars().count() <= width {
                return line;
            }
        }
        let bare = without_interval(&self.wide);
        if bare.chars().count() <= width {
            return bare.to_string();
        }
        self.short.clone()
    }
}

/// A row's numbers as a line shows them: `CPU 2.46 s against 2.35 s ·
/// 6.93 MB` — `against …` follows the CPU time it compares with; every
/// other number is set off by ` · `.
pub fn join_numbers(numbers: &[String]) -> String {
    let mut out = String::new();
    for n in numbers {
        if !out.is_empty() {
            out.push_str(if n.starts_with("against ") {
                " "
            } else {
                " · "
            });
        }
        out.push_str(n);
    }
    out
}

/// `numbers` (as [`join_numbers`] gives them), then `answer`.
pub fn with_answer(numbers: &str, answer: &str) -> String {
    if numbers.is_empty() {
        answer.to_string()
    } else {
        format!("{numbers} · {answer}")
    }
}

/// An answer without its interval: `slower 4.5 %` of `slower 4.5 % (4.2–4.9
/// %)`; the answer itself when it ends with none.
pub fn without_interval(answer: &str) -> &str {
    match answer.rfind(" (") {
        Some(i) if answer.ends_with(')') => &answer[..i],
        _ => answer,
    }
}

/// The time answer of a measured row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    /// Inside ±M.
    AboutAsFast,
    /// Past +M.
    Slower,
    /// Past −M.
    Faster,
    /// Near the line: narrow, excluding 0, not past M.
    CloseCall {
        /// Toward slower.
        slower: bool,
    },
    /// Excluding 0, not past M.
    Probably {
        /// Toward slower.
        slower: bool,
    },
    /// Holding 0 at 31 runs.
    NoClearDifference,
    /// Holding 0 below 31 runs.
    CantTellEstimate,
    /// A short run that would not be past the line.
    ShortRun,
    /// Fewer than five values on a side.
    TooFew,
    /// The share rule failed and the two metrics disagree.
    SlowCores,
}

/// Which branch an interval `[lo, hi]` (percent) takes against margin `m`.
pub fn branch(lo: f64, hi: f64, m: f64, runs: u32, short: bool) -> Answer {
    if lo >= -m && hi <= m {
        return if short {
            Answer::ShortRun
        } else {
            Answer::AboutAsFast
        };
    }
    if lo > m {
        return Answer::Slower;
    }
    if hi < -m {
        return Answer::Faster;
    }
    if lo > 0.0 || hi < 0.0 {
        let slower = lo > 0.0;
        return if hi - lo <= 2.0 * m {
            Answer::CloseCall { slower }
        } else {
            Answer::Probably { slower }
        };
    }
    if short {
        Answer::ShortRun
    } else if runs >= stats::MAX_RUNS as u32 {
        Answer::NoClearDifference
    } else {
        Answer::CantTellEstimate
    }
}

// ---- Numbers -----------------------------------------------------------

/// A percent at the design's precision: one decimal under 10, whole above.
fn decimals(v: f64) -> usize {
    if v.abs() < 9.95 {
        1
    } else {
        0
    }
}

/// `v` at `d` decimals, never "-0".
pub(crate) fn fmt_fixed(v: f64, d: usize) -> String {
    let s = format!("{v:.d$}");
    if s == "-0.0" || s == "-0" || s == "-0.00" {
        s[1..].to_string()
    } else {
        s
    }
}

/// `v` at the design's precision, nearest.
pub fn pct(v: f64) -> String {
    fmt_fixed(v, decimals(v))
}

/// A margin: whole when it is one, else one decimal (`2`, `1.5`, `8.5`).
pub fn margin(m: f64) -> String {
    if (m - m.round()).abs() < 0.05 {
        format!("{}", m.round() as u64)
    } else {
        format!("{m:.1}")
    }
}

/// `v` rounded up at the design's precision (Y in "within ±Y %").
pub fn pct_up(v: f64) -> String {
    let d = decimals(v);
    let scale = 10f64.powi(d as i32);
    let up = (v * scale - 1e-9).ceil() / scale;
    fmt_fixed(up.max(0.0), decimals(up))
}

/// An interval end at the design's precision, unless that would put it on
/// or past `boundary` from `v`'s side: then two decimals, rounded away
/// from the boundary (build note 13).
pub fn end(v: f64, boundaries: &[f64]) -> String {
    let near = pct(v);
    let shown: f64 = near.parse().unwrap_or(v);
    for b in boundaries {
        let crossed = (v > *b && shown <= *b) || (v < *b && shown >= *b);
        if crossed {
            return fmt_fixed(away_from(v, *b), 2);
        }
    }
    near
}

/// `v` at two decimals, rounded away from `b` — a value already on the
/// 0.01 step stays put (1.52 shows 1.52, not 1.53), and one a hair past
/// `b` still shows a step past it, never on it.
pub(crate) fn away_from(v: f64, b: f64) -> f64 {
    if v > b {
        up_past(v, b)
    } else {
        let down = ((v * 100.0) + 1e-9).floor() / 100.0;
        if down >= b {
            down - 0.01
        } else {
            down
        }
    }
}

/// `v` at two decimals, rounded up and at least one 0.01 step past `b`:
/// the side of a value known to be past `b`, even when float noise has
/// put `v` itself on `b`.
fn up_past(v: f64, b: f64) -> f64 {
    let up = ((v * 100.0) - 1e-9).ceil() / 100.0;
    if up <= b {
        up + 0.01
    } else {
        up
    }
}

/// An end of the "3.7× as slow" form: the ratio `1 + p/100` at one
/// decimal, unless the end is past the margin `m` (decided in percent, as
/// `end()` decides it) and one decimal would put it on or under the line
/// `1 + m/100`: then two decimals, rounded up past the line (build note
/// 13). Deciding in percent matters: a low end a float hair past 2 % is
/// the ratio 1.02 itself, and must still read 1.03×, not 1.0×.
fn ratio_end(p: f64, m: f64) -> String {
    let r = 1.0 + p / 100.0;
    let line = 1.0 + m / 100.0;
    let near = fmt_fixed(r, 1);
    let shown: f64 = near.parse().unwrap_or(r);
    if p > m && shown <= line {
        fmt_fixed(up_past(r, line), 2)
    } else {
        near
    }
}

/// "(a–b %)" from two shown ends; one number when they show equal.
fn interval(a: &str, b: &str, unit: &str) -> String {
    if a == b {
        format!("({a}{unit})")
    } else {
        format!("({a}–{b}{unit})")
    }
}

/// Seconds for people: three significant figures at a second or more, two
/// decimals under, milliseconds under a tenth.
pub fn seconds(us: f64) -> String {
    let s = us / 1e6;
    if s >= 1.0 {
        format!("{} s", sig3(s))
    } else if s >= 0.1 {
        format!("{s:.2} s")
    } else {
        format!("{} ms", (us / 1e3).round().max(1.0) as u64)
    }
}

/// Three significant figures.
fn sig3(v: f64) -> String {
    if v >= 100.0 {
        format!("{}", v.round() as u64)
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// Bytes for people: three significant figures in kB, MB or GB (decimal).
pub fn bytes(b: f64) -> String {
    if b >= 1e9 {
        format!("{} GB", sig3(b / 1e9))
    } else if b >= 1e6 {
        format!("{} MB", sig3(b / 1e6))
    } else if b >= 1e3 {
        format!("{} kB", sig3(b / 1e3))
    } else {
        format!("{} B", b.round() as u64)
    }
}

/// A count in scientific notation, three significant figures: `1.21e10`.
pub fn count(v: f64) -> String {
    if v < 1e4 {
        return format!("{}", v.round() as u64);
    }
    let exp = v.log10().floor() as i32;
    let mut mant = v / 10f64.powi(exp);
    let mut exp = exp;
    if (mant * 100.0).round() / 100.0 >= 10.0 {
        mant /= 10.0;
        exp += 1;
    }
    format!("{mant:.2}e{exp}")
}

/// A whole number with spaces between thousands: `40 961`.
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// A size factor: up to one decimal below 2 (never "1×"), whole above,
/// rounded up.
pub fn factor(f: f64) -> String {
    if f < 2.0 {
        let up = ((f * 10.0) - 1e-9).ceil() / 10.0;
        format!("{:.1}×", up.max(1.1))
    } else {
        format!("{}×", (f - 1e-9).ceil() as u64)
    }
}

// ---- Metrics -----------------------------------------------------------

/// A side's values of one metric, run by run.
fn values(runs: &[Run], f: impl Fn(&Run) -> Option<f64>) -> Vec<Option<f64>> {
    runs.iter().map(f).collect()
}

fn cycles(r: &Run) -> Option<f64> {
    r.cycles.map(|v| v as f64)
}

fn cpu(r: &Run) -> Option<f64> {
    r.cpu_us.map(|v| v as f64)
}

fn instructions(r: &Run) -> Option<f64> {
    r.instructions.map(|v| v as f64)
}

/// Performance-core-normalised cycles: P-core cycles per P-core
/// instruction × all instructions; a run with no P-core cycles has none.
fn pnorm(r: &Run) -> Option<f64> {
    let (pc, pi, i) = (r.p_cycles?, r.p_instructions?, r.instructions?);
    if pc == 0 || pi == 0 {
        return None;
    }
    Some(pc as f64 / pi as f64 * i as f64)
}

/// Whether a run had at least half its cycles on the performance cores.
fn mostly_fast(r: &Run) -> bool {
    match (r.p_cycles, r.cycles) {
        (Some(p), Some(c)) if c > 0 => p.saturating_mul(2) >= c,
        _ => false,
    }
}

/// The platforms' families, for [`choose_metric`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// macOS with `RUSAGE_INFO_V6`.
    MacV6,
    /// macOS with only `RUSAGE_INFO_V4` (no P fields).
    MacV4,
    /// Linux.
    Linux,
    /// Linux on a computer with two kinds of cores (per-type counts
    /// summed).
    LinuxHybrid,
}

/// The time metric a measured row uses (§3.8, build note 10): CPU time
/// without counters; raw cycles without two kinds of cores, or when no run
/// has performance-core counts (read as V4, as the oracle does); the share
/// rule when fewer than three quarters of the 2n runs ran mostly on the
/// performance cores; else normalised cycles when the P-core cost per
/// instruction is steady (or ≥ 97 % of the cycles were on the performance
/// cores), raw cycles ("phases") when it is not.
pub fn choose_metric(
    c: &[Run],
    other: &[Run],
    platform: Platform,
    two_kinds: bool,
) -> &'static str {
    let all: Vec<&Run> = c.iter().chain(other.iter()).collect();
    let counted = all
        .iter()
        .filter(|r| r.cycles.is_some_and(|v| v > 0))
        .count();
    if counted * 2 < all.len().max(1) {
        return "cpu-time";
    }
    match platform {
        Platform::MacV4 => return "macos-v4-cycles",
        Platform::Linux => return "linux-cycles",
        Platform::LinuxHybrid => return "linux-hybrid-summed",
        Platform::MacV6 if !two_kinds => return "macos-v6-cycles",
        Platform::MacV6 if all.iter().all(|r| r.p_cycles.is_none()) => return "macos-v4-cycles",
        Platform::MacV6 => {}
    }
    let fast = all.iter().filter(|r| mostly_fast(r)).count();
    if fast * 4 < all.len() * 3 {
        return "macos-v6-share";
    }
    let p_total: u128 = all.iter().filter_map(|r| r.p_cycles).map(u128::from).sum();
    let total: u128 = all.iter().filter_map(|r| r.cycles).map(u128::from).sum();
    if total > 0 && p_total as f64 >= 0.97 * total as f64 {
        return "macos-v6-pnorm";
    }
    let side_spreads = |runs: &[Run]| -> Option<(f64, f64)> {
        let cost: Vec<f64> = runs
            .iter()
            .filter_map(|r| match (r.p_cycles, r.p_instructions) {
                (Some(pc), Some(pi)) if pc > 0 && pi > 0 => Some((pc as f64 / pi as f64).ln()),
                _ => None,
            })
            .collect();
        let raw: Vec<f64> = runs.iter().filter_map(|r| cycles(r).map(f64::ln)).collect();
        Some((stats::robust_spread(&cost)?, stats::robust_spread(&raw)?))
    };
    match (side_spreads(c), side_spreads(other)) {
        (Some((pc, rc)), Some((po, ro))) if (pc + po) / 2.0 > (rc + ro) / 2.0 => {
            "macos-v6-cycles-phases"
        }
        (Some(_), Some(_)) => "macos-v6-pnorm",
        _ => "macos-v6-cycles",
    }
}

/// The time intervals a measured row's answer rests on, from the same
/// statistics [`words`] uses (never the rounded words): what the speed
/// budget judges (`super::budget`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimeIntervals {
    /// Not a `measured` row.
    NotMeasured,
    /// Fewer than five runs gave a value on a side.
    TooFew,
    /// The row's one measure.
    One(Shift),
    /// The share rule (`macos-v6-share`): raw cycles and, when the runs
    /// gave any, performance-core-normalised cycles, on the same runs.
    Share {
        /// Raw cycles.
        raw: Shift,
        /// Normalised cycles; `None` when no run gave a value.
        norm: Option<Shift>,
        /// Runs mostly on the slower cores.
        slow: usize,
        /// Runs in all (both sides).
        of: usize,
    },
}

/// A measured row's [`TimeIntervals`], by its `platform_metrics` as
/// [`words`] reads them.
pub fn time_intervals(row: &Row) -> TimeIntervals {
    if row.outcome != "measured" {
        return TimeIntervals::NotMeasured;
    }
    let c = row.c.as_deref().unwrap_or_default();
    let o = row.other.as_deref().unwrap_or_default();
    let metric = row.platform_metrics.as_deref().unwrap_or("cpu-time");
    if metric == "macos-v6-share" {
        let Some(raw) = stats::hodges_lehmann(&values(c, cycles), &values(o, cycles)) else {
            return TimeIntervals::TooFew;
        };
        let norm = stats::hodges_lehmann(&values(c, pnorm), &values(o, pnorm));
        let of = c.len() + o.len();
        let slow = c.iter().chain(o.iter()).filter(|r| !mostly_fast(r)).count();
        return TimeIntervals::Share {
            raw,
            norm,
            slow,
            of,
        };
    }
    let f: fn(&Run) -> Option<f64> = match metric {
        "macos-v6-pnorm" => pnorm,
        "cpu-time" => cpu,
        _ => cycles,
    };
    match stats::hodges_lehmann(&values(c, f), &values(o, f)) {
        Some(s) => TimeIntervals::One(s),
        None => TimeIntervals::TooFew,
    }
}

/// The detail naming the metric, when it is not the usual one.
fn metric_note(metric: &str) -> Option<&'static str> {
    match metric {
        "macos-v6-cycles" | "macos-v4-cycles" | "linux-cycles" | "linux-hybrid-summed" => {
            Some("cycles")
        }
        "macos-v6-cycles-phases" => Some("cycles — the program's phases differ in speed"),
        "cpu-time" => Some("CPU time (no counters)"),
        _ => None,
    }
}

// ---- Words -------------------------------------------------------------

/// A row's words (see [`RowWords`]).
pub fn words(row: &Row, cx: &Context) -> RowWords {
    let mut w = match row.outcome.as_str() {
        "baseline" => baseline(row, cx),
        "measured" => measured(row, cx),
        "too-short" => too_short(row, cx),
        "behaves-differently" => behaves_differently(row, cx),
        "stopped-by-sigkill" => fixed(
            format!(
                "{} was stopped by a SIGKILL perf did not send",
                side_subject(cx)
            ),
            "stopped by SIGKILL",
            (2, 0.0),
            "stopped-by-sigkill",
        ),
        o if o.starts_with("run-failed: ") && o != "run-failed: unmeasurable" => {
            run_failed(row, cx)
        }
        "c-unstable" => fixed(
            "the C ends or prints differently from one run to the next — perf cannot compare \
             against it"
                .into(),
            "C output unstable",
            (0, 0.0),
            "c-unstable",
        ),
        "c-crashed" => fixed(
            format!("the C crashes on {}{}", cx.workload, c_end_words(row)),
            "C crashed",
            (0, 0.0),
            "c-crashed",
        ),
        "c-timed-out" => fixed(
            format!("the C timed out on {}", cx.workload),
            "C timed out",
            (0, 0.0),
            "c-timed-out",
        ),
        "output-too-large" => fixed(
            "the C prints more than 64 MiB; give it an output-file argument — then perf times it \
             but no longer compares its output"
                .into(),
            "C output too large",
            (0, 0.0),
            "output-too-large",
        ),
        "c-could-not-start" => fixed(
            format!("the C never started{}", never_started(row.setup.as_ref())),
            "C could not start",
            (0, 0.0),
            "c-could-not-start",
        ),
        "could-not-start" => fixed(
            format!(
                "{} never started{}",
                side_subject(cx),
                never_started(row.setup.as_ref())
            ),
            "could not start",
            (8, 0.0),
            "could-not-start",
        ),
        o => fixed(
            set_up_words(o, row.setup.as_ref(), cx),
            "not measured",
            (9, 0.0),
            static_outcome(o),
        ),
    };
    if let Some(t) = &row.last_try {
        w.details.push(format!(
            "last try: {}",
            match t.outcome.as_str() {
                o if super::results::is_c_side(o) => c_side_words(o, cx),
                o => set_up_words(o, t.setup.as_ref(), cx),
            }
        ));
    }
    if let Some(d) = &row.found_before {
        w.details.push(format!(
            "a difference found before: {} — measure again to check",
            difference_words(d)
        ));
    }
    w
}

fn static_outcome(o: &str) -> &'static str {
    super::results::OUTCOMES
        .iter()
        .find(|x| **x == o)
        .copied()
        .unwrap_or("not-verified")
}

fn fixed(headline: String, short: &str, rank: (u8, f64), answer: &'static str) -> RowWords {
    RowWords {
        headline,
        details: Vec::new(),
        short: short.into(),
        rank,
        answer,
        shift: None,
        offers_more_runs: false,
        numbers: Vec::new(),
        wide: short.into(),
        busy: None,
    }
}

fn side_subject(cx: &Context) -> String {
    match cx.side {
        Side::C => "the C".into(),
        Side::Unit(id) => format!("the program with {id}'s Rust"),
        Side::AsItStands => "the program as it stands".into(),
    }
}

/// The end of the C's step-1 run that crashed — the first of the two that
/// ended by a signal, which need not be the first run.
fn c_end_words(row: &Row) -> String {
    row.step1
        .as_ref()
        .and_then(|s| {
            [&s.c_first, &s.c_second]
                .into_iter()
                .find(|r| r.end.starts_with("signal "))
        })
        .map(|r| format!(" ({})", r.end))
        .unwrap_or_default()
}

fn never_started(setup: Option<&SetupFacts>) -> String {
    match setup.and_then(|s| s.never_started.as_deref()) {
        Some("no-ready") => " (the launcher's trampoline never ran)".into(),
        Some(errno) => format!(" (exec failed: errno {errno})"),
        None => String::new(),
    }
}

fn c_side_words(o: &str, cx: &Context) -> String {
    match o {
        "c-unstable" => "the C ends or prints differently from one run to the next".into(),
        "c-crashed" => format!("the C crashes on {}", cx.workload),
        "c-timed-out" => format!("the C timed out on {}", cx.workload),
        "output-too-large" => "the C prints more than 64 MiB".into(),
        _ => "the C never started".into(),
    }
}

/// The ledger folder, root-relative, of the mapped tool open (`None`: the
/// folder form's `migration`) — the inverse of
/// [`crate::runtime_view::tool_of`], so a path named is that tool's own.
fn ledger_rel(tool: Option<&str>) -> String {
    match tool {
        None => crate::ledger::MIGRATION_DIR.to_string(),
        Some(id) => format!(
            "{}/{}/{id}",
            crate::ledger::MIGRATION_DIR,
            crate::config::TOOLS_DIR
        ),
    }
}

/// The words of a set-up outcome, rebuilt from its facts (§3.9).
pub fn set_up_words(o: &str, setup: Option<&SetupFacts>, cx: &Context) -> String {
    let unit = match cx.side {
        Side::Unit(id) => id.to_string(),
        _ => "the unit".into(),
    };
    let s = setup.cloned().unwrap_or_default();
    let log = s
        .log
        .as_deref()
        .map(|l| format!(" — see {}/build/perf-logs/{l}", ledger_rel(cx.tool)))
        .unwrap_or_default();
    match o {
        "not-verified" => match s.reason.as_deref() {
            Some("replaces-changed") => {
                format!("{unit}'s replaced files changed since verify — Re-check it")
            }
            Some("rust-changed") => format!("{unit}'s Rust changed since verify — Re-check it"),
            Some("accept-interrupted") => format!(
                "{}; Measure does not",
                super::accept_interrupted_words(
                    s.attempt.as_deref().unwrap_or("legacy"),
                    &unit,
                    cx.tool
                )
            ),
            _ => format!("{unit} is not verified fresh today — Re-check it"),
        },
        "replaces-mismatch" => format!(
            "{unit}'s replaces entry {} names no top-level C file of the program — Re-check it",
            s.index.map_or(1, |i| i.saturating_add(1))
        ),
        "crate-does-not-build" => format!("{unit}'s crate does not build{log}"),
        "does-not-link" => {
            let units = s.units.unwrap_or_default();
            let first = units.first().cloned().unwrap_or_else(|| unit.clone());
            match s.cause.as_deref() {
                Some("no-std") => {
                    format!("{first} uses no std — it cannot be linked beside units that use std")
                }
                Some("two-no-std") => format!(
                    "two units use no std ({}) — they cannot be linked together",
                    units.join(", ")
                ),
                Some("lto") => format!(
                    "{first} is built with lto — it cannot be linked beside another Rust unit; \
                     set lto = false in its Cargo.toml and run {}",
                    crate::runtime_view::command_line(&format!("verify {first}"), cx.tool)
                ),
                Some("two-lto") => format!(
                    "two units are built with lto ({}) — set lto = false in their Cargo.toml \
                     and verify them again",
                    units.join(", ")
                ),
                _ => format!("the program did not link{log}"),
            }
        }
        "mixed-panic" => {
            let r = s.runtimes.unwrap_or_default();
            let found: Vec<String> = r
                .iter()
                .filter(|u| u.runtime != "none")
                .map(|u| {
                    let how = if u.runtime == "abort" {
                        "aborts"
                    } else {
                        "unwinds"
                    };
                    format!("{} {how}", u.id)
                })
                .collect();
            let unwinding: Vec<&str> = r
                .iter()
                .filter(|u| u.runtime == "unwind")
                .map(|u| u.id.as_str())
                .collect();
            let first = unwinding.first().copied().unwrap_or("the unwinding unit");
            format!(
                "{} — the program as it stands would silently use one. Add [profile.release] \
                 panic = \"abort\" to {first}'s Cargo.toml, then run {}",
                found.join("; "),
                crate::runtime_view::command_line(&format!("verify {first}"), cx.tool)
            )
        }
        "input-unusable" => {
            let reason = s
                .input
                .as_deref()
                .and_then(super::workloads::InputUnusable::from_token)
                .unwrap_or(super::workloads::InputUnusable::Unreadable);
            reason.words(cx.input.unwrap_or("its input"))
        }
        "run-failed: unmeasurable" => "the launcher stopped before measuring".into(),
        "could-not-start" => format!(
            "{} never started{}",
            side_subject(cx),
            never_started(Some(&s))
        ),
        other => other.to_string(),
    }
}

fn baseline(row: &Row, _cx: &Context) -> RowWords {
    let c = row.c.as_deref().unwrap_or_default();
    let cpu_med = stats::median(&values(c, cpu));
    let mem_med = stats::median(&values(c, |r| r.memory.map(|v| v as f64)));
    let ins_med = stats::median(&values(c, instructions));
    let mut parts = Vec::new();
    if let Some(t) = cpu_med {
        parts.push(format!(
            "CPU about {} here today (varies with load)",
            seconds(t)
        ));
    }
    if let Some(m) = mem_med {
        parts.push(bytes(m));
    }
    if let Some(i) = ins_med {
        parts.push(format!("{} instructions", count(i)));
    }
    let mut short = match (cpu_med, mem_med) {
        (Some(t), Some(m)) => format!("CPU {} · {}", seconds(t), bytes(m)),
        (Some(t), None) => format!("CPU {}", seconds(t)),
        _ => "measured".into(),
    };
    let mut wide = short.clone();
    let mut details = Vec::new();
    let busy = busy_baseline(row);
    if let Some(b) = &busy {
        // The mark ends every form: the narrow one gives up the memory for
        // it, never the mark.
        wide = format!("{wide} · measured on a busy computer");
        short = match cpu_med {
            Some(t) => format!("CPU {} · busy computer", seconds(t)),
            None => "measured · busy computer".into(),
        };
        details.push(b.clone());
    }
    details.push(format!("{} runs", row.runs.unwrap_or(0)));
    // A short run is under both legs of the floor (§3.5 step 2).
    if row.short == Some(true) {
        details.push(
            "a short run: under 1e9 instructions and half a second of CPU — use a bigger input"
                .into(),
        );
    }
    RowWords {
        headline: parts.join(" · "),
        details,
        wide,
        short,
        rank: (14, 0.0),
        answer: "baseline",
        shift: None,
        offers_more_runs: false,
        numbers: Vec::new(),
        busy,
    }
}

/// The time words of a measured row.
fn measured(row: &Row, cx: &Context) -> RowWords {
    let c = row.c.as_deref().unwrap_or_default();
    let o = row.other.as_deref().unwrap_or_default();
    let runs = row.runs.unwrap_or(0);
    let short = row.short == Some(true);
    let metric = row.platform_metrics.as_deref().unwrap_or("cpu-time");
    let f: fn(&Run) -> Option<f64> = match metric {
        "macos-v6-pnorm" => pnorm,
        "cpu-time" => cpu,
        _ => cycles,
    };
    let mut details = Vec::new();
    let (answer, shift, share_note) = if metric == "macos-v6-share" {
        share_rule(c, o, row)
    } else {
        match stats::hodges_lehmann(&values(c, f), &values(o, f)) {
            None => (Answer::TooFew, None, None),
            Some(s) => {
                let (lo, hi) = s.percent_interval();
                (branch(lo, hi, TIME_MARGIN, runs, short), Some(s), None)
            }
        }
    };
    // Each side's own medians: the CPU times the headline gives, and the
    // numbers a wide row shows.
    let c_cpu = stats::median(&values(c, cpu));
    let o_cpu = stats::median(&values(o, cpu));
    let headline = time_headline(
        answer,
        shift.as_ref(),
        share_note.as_deref(),
        c_cpu.zip(o_cpu),
    );
    let offers = offers_more_runs(answer, runs);
    if let Some(n) = metric_note(metric) {
        details.push(format!("measured in {n}"));
    }
    // CPU seconds: from the estimate on a time answer, else each side's own.
    let answered = !matches!(
        answer,
        Answer::CantTellEstimate | Answer::ShortRun | Answer::TooFew | Answer::SlowCores
    );
    match (c_cpu, o_cpu, shift.as_ref()) {
        (Some(ct), _, Some(s)) if answered => details.push(format!(
            "CPU about {} → about {} (from the estimate)",
            seconds(ct),
            seconds(ct * (1.0 + s.percent() / 100.0))
        )),
        (Some(ct), Some(ot), _) => details.push(format!(
            "CPU about {} and {} here today (they vary with load)",
            seconds(ct),
            seconds(ot)
        )),
        _ => {}
    }
    details.push(instruction_words(c, o, row.std == Some(true), cx));
    let mem_c = stats::median(&values(c, |r| r.memory.map(|v| v as f64)));
    let mem_o = stats::median(&values(o, |r| r.memory.map(|v| v as f64)));
    let big = [mem_c, mem_o]
        .into_iter()
        .flatten()
        .any(|m| m > MEMORY_LINE_BYTES);
    if !short || big {
        if let Some(m) = memory_words(c, o) {
            details.push(m);
        }
    }
    details.push(format!("{runs} runs each"));
    if short {
        details.push(
            "a short run: under 1e9 instructions and half a second of CPU on one side".into(),
        );
    }
    let parallel = several_cores(c, o);
    if let Some(p) = &parallel {
        details.push(p.clone());
    }
    if row.fat_lto == Some(true) {
        details.push("built with fat LTO".into());
    }
    for p in row.profile.iter().flatten() {
        details.push(format!(
            "the crate's manifest sets {} = {}",
            p.key,
            crate::text::safe_line(&p.value)
        ));
    }
    if answer == Answer::AboutAsFast && matches!(cx.side, Side::Unit(_)) {
        details.push(format!(
            "(perf cannot tell whether {} runs this unit's code)",
            cx.workload
        ));
    }
    let (short_form, rank, answer_name) = time_short(answer, shift.as_ref(), parallel.is_some());
    // The side's own numbers, in the C row's form: no CPU time, none. Then
    // `against` names the C's time from the runs interleaved with this
    // row's — the one its percentage compares with, not the C row's (fix 1
    // of the newcomer walk, 2026-12-02).
    let numbers = match o_cpu {
        Some(t) => std::iter::once(format!("CPU {}", seconds(t)))
            .chain(c_cpu.map(|c| format!("against {}", seconds(c))))
            .chain(mem_o.map(bytes))
            .collect(),
        None => Vec::new(),
    };
    let wide = match (answer, shift.as_ref()) {
        (Answer::AboutAsFast, Some(s)) => {
            let head = format!("about as fast ({})", small_difference(s.percent()));
            if parallel.is_some() {
                format!("{head} · parallel")
            } else {
                head
            }
        }
        _ => short_form.clone(),
    };
    RowWords {
        headline,
        details,
        short: short_form,
        rank,
        answer: answer_name,
        shift: shift.filter(|_| answered).map(|s| {
            let (lo, hi) = s.percent_interval();
            (s.percent(), lo, hi)
        }),
        offers_more_runs: offers,
        numbers,
        wide,
        busy: None,
    }
}

/// Whether a row's words offer "measure again with 31 runs" (§3.8, build
/// note 12): below 31 runs, on probably, a close call and "can't tell: the
/// estimate" — never on an answer, a short run, too few or slow cores.
fn offers_more_runs(answer: Answer, runs: u32) -> bool {
    runs < stats::MAX_RUNS as u32
        && matches!(
            answer,
            Answer::CloseCall { .. } | Answer::Probably { .. } | Answer::CantTellEstimate
        )
}

/// The share rule (§3.8, build note 11): both metrics on the same runs; a
/// difference only when both agree past the line.
fn share_rule(c: &[Run], o: &[Run], row: &Row) -> (Answer, Option<Shift>, Option<String>) {
    let raw = stats::hodges_lehmann(&values(c, cycles), &values(o, cycles));
    let norm = stats::hodges_lehmann(&values(c, pnorm), &values(o, pnorm));
    let all: Vec<&Run> = c.iter().chain(o.iter()).collect();
    let slow = all.iter().filter(|r| !mostly_fast(r)).count();
    let of = all.len();
    // Too few only when the runs gave too few cycles. A program kept off
    // the performance cores (a low priority, say) has no normalised value
    // at all: the two metrics cannot agree, so it reads as slow cores with
    // its cause — measuring again would find the same.
    let Some(raw) = raw else {
        return (Answer::TooFew, None, None);
    };
    let (rl, rh) = raw.percent_interval();
    let m = TIME_MARGIN;
    let note = format!("{slow} of the {of} runs ran mostly on the slower cores");
    if let Some(norm) = norm {
        let (nl, nh) = norm.percent_interval();
        if rl > m && nl > m {
            return (Answer::Slower, Some(raw), Some(format!("cycles; {note}")));
        }
        if rh < -m && nh < -m {
            return (Answer::Faster, Some(raw), Some(format!("cycles; {note}")));
        }
    }
    let load = median_load(all.iter().copied());
    let fast = row.inputs.computer.fast_cores;
    let parallelism = parallelism(&[c, o]);
    let busy = load.map(|l| {
        format!(
            "the computer may have been busy (load about {} on {fast} fast cores)",
            l.round() as u64
        )
    });
    let design = "the program may run there by design (several threads, a low priority)";
    let cause = match busy {
        Some(b) if load.unwrap_or(0.0) - parallelism >= fast as f64 => format!("{b}, or {design}"),
        Some(b) => format!("{design}, or {b}"),
        None => design.to_string(),
    };
    (Answer::SlowCores, None, Some(format!("{note} — {cause}")))
}

/// The median load the runs recorded, in load units (the stored
/// hundredths ÷ 100); `None` when no run recorded one.
fn median_load<'r>(runs: impl IntoIterator<Item = &'r Run>) -> Option<f64> {
    stats::median(
        &runs
            .into_iter()
            .map(|r| r.load.map(|l| l as f64 / 100.0))
            .collect::<Vec<_>>(),
    )
}

/// The program's own parallelism: the ceiling of the largest side's median
/// CPU time over clock time, at least 1.
fn parallelism(sides: &[&[Run]]) -> f64 {
    sides
        .iter()
        .filter_map(|side| {
            let ratios: Vec<Option<f64>> = side
                .iter()
                .map(|r| match (r.cpu_us, r.wall_us) {
                    (Some(cu), Some(w)) if w > 0 => Some(cu as f64 / w as f64),
                    _ => None,
                })
                .collect();
            stats::median(&ratios)
        })
        .fold(1.0f64, f64::max)
        .ceil()
}

/// Below this median share of a run's instructions on the fast cores, a
/// C-alone row on a computer with two kinds of cores was measured on a busy
/// computer: more than 5 % of a typical run's work was done elsewhere. A
/// quiet M3 keeps about 99.8 % there; a busy one about 82 %.
pub const BUSY_FAST_SHARE: f64 = 0.95;

/// The C-alone row's own runs read as measured on a busy computer: on a
/// computer with two kinds of cores, when the median share of each run's
/// instructions done on the fast cores is under [`BUSY_FAST_SHARE`]; on one
/// with one kind, when the median load less the program's own parallelism
/// is at least the cores. The values it needs absent (no fast-core counts,
/// no load, no core count): not busy — never guessed. The sentence the
/// full words give when it is busy.
fn busy_baseline(row: &Row) -> Option<String> {
    let c = row.c.as_deref().unwrap_or_default();
    let computer = &row.inputs.computer;
    let load = median_load(c);
    let slower = if computer.two_kinds {
        let shares: Vec<Option<f64>> = c
            .iter()
            .map(|r| match (r.p_instructions, r.instructions) {
                (Some(p), Some(i)) if i > 0 => Some(p as f64 / i as f64),
                _ => None,
            })
            .collect();
        let fast = stats::median(&shares)?;
        if fast >= BUSY_FAST_SHARE {
            return None;
        }
        Some(1.0 - fast)
    } else {
        let l = load?;
        let cores = computer.fast_cores;
        if cores == 0 || l - parallelism(&[c]) < cores as f64 {
            return None;
        }
        None
    };
    let mut facts = Vec::new();
    if let Some(l) = load {
        let kind = if computer.two_kinds {
            "fast cores"
        } else {
            "cores"
        };
        facts.push(format!(
            "load about {} on {} {kind}",
            l.round() as u64,
            computer.fast_cores
        ));
    }
    if let Some(s) = slower {
        facts.push(format!(
            "about {} % of the work on the slower cores",
            (s * 100.0).round() as u64
        ));
    }
    Some(format!(
        "measured while the computer was busy ({}): on a quiet computer this time is lower — \
         measure the C again when it is quiet",
        facts.join(", ")
    ))
}

/// Whether the computer is busy now: its 1-minute load average `load` at
/// least its `cores` (all of them, of either kind). On an M3 (8 cores) at
/// load 5.5–7.9, 99.5 % of the work stayed on the fast cores; at 15–21 it
/// did not. `None`: the load could not be read — not busy.
pub fn busy_now(load: Option<f64>, cores: usize) -> bool {
    load.is_some_and(|l| cores > 0 && l >= cores as f64)
}

/// How the busy-now warning opens, in the dialog and in the run's message.
pub const BUSY_NOW_OPENING: &str = "The computer is busy now";

fn busy_now_head(load: f64, cores: usize) -> String {
    format!(
        "{BUSY_NOW_OPENING}, or was until a moment ago (load about {} on {cores} cores): times \
         measured now will read high",
        load.round() as u64
    )
}

/// The warning a Measure dialog opens with when [`busy_now`] (the load
/// average trails by about a minute, hence "or was until a moment ago");
/// `None` when it is not busy.
pub fn busy_now_words(load: Option<f64>, cores: usize) -> Option<String> {
    let l = load.filter(|_| busy_now(load, cores))?;
    Some(format!(
        "{}. Wait until it is quiet, or measure anyway.",
        busy_now_head(l, cores)
    ))
}

/// The same warning as `perf run`'s progress message, said once before the
/// first row; `None` when it is not busy.
pub fn busy_now_message(load: Option<f64>, cores: usize) -> Option<String> {
    let l = load.filter(|_| busy_now(load, cores))?;
    Some(format!(
        "{} — cancel and measure when it is quiet, or let it run",
        busy_now_head(l, cores)
    ))
}

/// The small difference inside "about as fast": `0.4 % less time`, `0.4 %
/// more time`, or `no difference` when it rounds to 0.0 — from the
/// estimate, one decimal. It stays inside the words that say the row is
/// within the line: never a finding of its own.
pub fn small_difference(x: f64) -> String {
    let r = (x.abs() * 10.0).round() / 10.0;
    if r == 0.0 {
        "no difference".into()
    } else {
        format!("{r:.1} % {} time", if x < 0.0 { "less" } else { "more" })
    }
}

/// A time answer's full words. `cpus`: the C's and the other side's median
/// CPU time, in microseconds, when both were measured — an answer gives
/// both (`: CPU 3.13 s against 2.32 s`), before any share-rule note.
fn time_headline(
    answer: Answer,
    shift: Option<&Shift>,
    share: Option<&str>,
    cpus: Option<(f64, f64)>,
) -> String {
    let m = TIME_MARGIN;
    let against = cpus.map(|(c, o)| format!("CPU {} against {}", seconds(o), seconds(c)));
    let times = |s: String| match &against {
        Some(a) => format!("{s}: {a}"),
        None => s,
    };
    let suffix = |s: String| match share {
        Some(n) => format!("{} — {n}", times(s)),
        None => times(s),
    };
    let Some(s) = shift else {
        return match answer {
            Answer::SlowCores => format!("can't tell — {}", share.unwrap_or("")),
            _ => "can't tell — too few runs gave a value; measure again".into(),
        };
    };
    let x = s.percent();
    let (lo, hi) = s.percent_interval();
    // Both ends of slower, faster and a close call keep off ±M: the far
    // end too, so a narrow interval just past the line never reads
    // backwards, and a close call's far end never shows inside the line.
    match answer {
        // The opening words stay as they were: what recognises them still
        // does. The small difference follows, inside them.
        Answer::AboutAsFast => {
            let small = small_difference(x);
            format!(
                "about as fast as the C (within {} %): {}",
                margin(m),
                match &against {
                    Some(a) => format!("{a}, {small}"),
                    None => small,
                }
            )
        }
        Answer::Slower if x >= 99.95 => suffix(format!(
            "{}× as slow {}",
            fmt_fixed(1.0 + x / 100.0, 1),
            interval(&ratio_end(lo, m), &ratio_end(hi, m), "×")
        )),
        Answer::Slower => suffix(format!(
            "slower by {} % {}",
            pct(x),
            interval(&end(lo, &[m]), &end(hi, &[m]), " %")
        )),
        Answer::Faster => suffix(format!(
            "faster: takes {} % less time {}",
            pct(-x),
            interval(&end(-hi, &[m]), &end(-lo, &[m]), " %")
        )),
        Answer::CloseCall { slower } => {
            let (a, b, word) = if slower {
                (end(lo, &[0.0, m]), end(hi, &[m]), "slower")
            } else {
                (end(-hi, &[0.0, m]), end(-lo, &[m]), "faster")
            };
            times(format!(
                "about {} % {word} {} — too close to the {} % line to call",
                pct(x.abs()),
                interval(&a, &b, " %"),
                margin(m)
            ))
        }
        Answer::Probably { slower } => {
            let (a, b, word) = if slower {
                (end(lo, &[0.0]), end(hi, &[]), "slower")
            } else {
                (end(-hi, &[0.0]), end(-lo, &[]), "faster")
            };
            times(format!(
                "probably {word}, by about {} % {} — not clearly past the {} % line",
                pct(x.abs()),
                interval(&a, &b, " %"),
                margin(m)
            ))
        }
        Answer::NoClearDifference => {
            format!(
                "no clear difference: within ±{} %",
                pct_up(lo.abs().max(hi.abs()))
            )
        }
        Answer::CantTellEstimate => {
            format!(
                "can't tell: the estimate is ±{} %",
                pct_up(lo.abs().max(hi.abs()))
            )
        }
        Answer::ShortRun => "can't tell on a run this short — use a bigger input".into(),
        Answer::TooFew => "can't tell — too few runs gave a value; measure again".into(),
        Answer::SlowCores => format!("can't tell — {}", share.unwrap_or("")),
    }
}

/// The short form, the worst-first rank and the MCP answer of a time
/// answer.
fn time_short(
    answer: Answer,
    shift: Option<&Shift>,
    parallel: bool,
) -> (String, (u8, f64), &'static str) {
    let x = shift.map_or(0.0, Shift::percent);
    let (lo, hi) = shift.map_or((0.0, 0.0), Shift::percent_interval);
    let m = TIME_MARGIN;
    let with_parallel = |s: String| {
        let p = format!("{s} · parallel");
        if parallel && p.chars().count() <= SHORT_WIDTH {
            p
        } else {
            s
        }
    };
    match answer {
        Answer::AboutAsFast => (
            with_parallel("about as fast".into()),
            (14, 0.0),
            "about-as-fast",
        ),
        Answer::Slower if x >= 99.95 => (
            with_parallel(format!("{}× as slow", fmt_fixed(1.0 + x / 100.0, 1))),
            (4, x),
            "slower",
        ),
        Answer::Slower => {
            let full = format!(
                "slower {} % {}",
                pct(x),
                interval(&end(lo, &[m]), &end(hi, &[m]), " %")
            );
            let s = if parallel {
                with_parallel(format!("slower {} %", pct(x)))
            } else {
                full
            };
            (s, (4, x), "slower")
        }
        Answer::Faster => {
            let full = format!(
                "faster {} % {}",
                pct(-x),
                interval(&end(-hi, &[m]), &end(-lo, &[m]), " %")
            );
            let s = if parallel {
                with_parallel(format!("faster {} %", pct(-x)))
            } else {
                full
            };
            // The faster kinds' key is the signed shift: a smaller gain is
            // the worse row, so it comes first.
            (s, (17, x), "faster")
        }
        Answer::CloseCall { slower: true } => (
            format!("close call: ≈{} % slower", pct(x)),
            (7, x),
            "close-call-slower",
        ),
        Answer::CloseCall { slower: false } => (
            format!("close call: ≈{} % faster", pct(-x)),
            (15, x),
            "close-call-faster",
        ),
        Answer::Probably { slower: true } => (
            format!("probably slower ≈{} %", pct(x)),
            (6, x),
            "probably-slower",
        ),
        Answer::Probably { slower: false } => (
            format!("probably faster ≈{} %", pct(-x)),
            (16, x),
            "probably-faster",
        ),
        Answer::NoClearDifference => (
            format!("no clear diff ±{} %", pct_up(lo.abs().max(hi.abs()))),
            (11, 0.0),
            "no-clear-difference",
        ),
        Answer::CantTellEstimate => (
            format!("can't tell: ±{} %", pct_up(lo.abs().max(hi.abs()))),
            (10, 1.0),
            "cant-tell-estimate",
        ),
        Answer::ShortRun => (
            "short run: can't tell".into(),
            (12, 0.0),
            "cant-tell-short-run",
        ),
        Answer::TooFew => ("can't tell: too few".into(), (10, 2.0), "cant-tell-too-few"),
        Answer::SlowCores => (
            "can't tell: slow cores".into(),
            (10, 3.0),
            "cant-tell-slow-cores",
        ),
    }
}

/// The instructions detail (§3.8, build note 18).
fn instruction_words(c: &[Run], o: &[Run], std: bool, cx: &Context) -> String {
    let (ci, oi) = (values(c, instructions), values(o, instructions));
    let Some(s) = stats::hodges_lehmann(&ci, &oi) else {
        return "instructions not counted".into();
    };
    let m = INSTRUCTIONS_MARGIN;
    let (lo, hi) = s.percent_interval();
    let x = s.percent();
    let base = match branch(lo, hi, m, 0, false) {
        Answer::AboutAsFast => format!("about the same instructions (within {} %)", margin(m)),
        Answer::Slower => format!(
            "{} % more instructions {}",
            pct(x),
            interval(&end(lo, &[m]), &end(hi, &[m]), " %")
        ),
        Answer::Faster => format!(
            "{} % fewer instructions {}",
            pct(-x),
            interval(&end(-hi, &[m]), &end(-lo, &[m]), " %")
        ),
        Answer::CloseCall { slower } => format!(
            "about {} % {} instructions — too close to the {} % line to call",
            pct(x.abs()),
            if slower { "more" } else { "fewer" },
            margin(m)
        ),
        _ => "instructions: can't tell".into(),
    };
    let startup = std
        && !matches!(cx.side, Side::C)
        && stats::hodges_lehmann_linear(&ci, &oi).is_some_and(|d| {
            d.lo <= STARTUP_INSTRUCTIONS && STARTUP_INSTRUCTIONS <= d.hi && d.hi <= STARTUP_UPPER
        });
    if startup {
        format!("{base} (about Rust's fixed start-up)")
    } else {
        base
    }
}

/// The memory detail (§3.8): its margin max(5 %, min(1 MiB, 20 %)) of the
/// C's median; no near-the-line wording.
fn memory_words(c: &[Run], o: &[Run]) -> Option<String> {
    let mem = |r: &Run| r.memory.map(|v| v as f64);
    let c_med = stats::median(&values(c, mem))?;
    let margin = 5f64.max((1024.0 * 1024.0 / c_med * 100.0).min(20.0));
    let Some(s) = stats::hodges_lehmann(&values(c, mem), &values(o, mem)) else {
        return Some("memory: can't tell — too few runs gave a value".into());
    };
    let (lo, hi) = s.percent_interval();
    let x = s.percent();
    let shown_margin = self::margin(margin);
    Some(if lo >= -margin && hi <= margin {
        format!("about the same memory (within {shown_margin} %)")
    } else if lo > margin {
        format!(
            "uses about {} % more memory {}",
            pct(x),
            interval(&end(lo, &[margin]), &end(hi, &[margin]), " %")
        )
    } else if hi < -margin {
        format!(
            "uses about {} % less memory {}",
            pct(-x),
            interval(&end(-hi, &[margin]), &end(-lo, &[margin]), " %")
        )
    } else {
        "memory: can't tell — memory varied from run to run".into()
    })
}

/// "uses several cores …" when either side's median CPU time exceeds 1.2 ×
/// its median clock time.
fn several_cores(c: &[Run], o: &[Run]) -> Option<String> {
    let clock = |r: &Run| r.wall_us.map(|v| v as f64);
    let (cc, oc) = (
        stats::median(&values(c, cpu)),
        stats::median(&values(o, cpu)),
    );
    let (cw, ow) = (
        stats::median(&values(c, clock)),
        stats::median(&values(o, clock)),
    );
    let parallel = |cpu: Option<f64>, wall: Option<f64>| match (cpu, wall) {
        (Some(c), Some(w)) => c > 1.2 * w,
        _ => false,
    };
    if !(parallel(cc, cw) || parallel(oc, ow)) {
        return None;
    }
    let (cw, ow) = (cw?, ow?);
    Some(format!(
        "uses several cores: the words compare total CPU work, not waiting — clock time {} → {}",
        seconds(cw),
        seconds(ow)
    ))
}

fn too_short(row: &Row, cx: &Context) -> RowWords {
    let s = row.step1.as_ref();
    let c_first = s.map(|s| &s.c_first);
    let c_second = s.map(|s| &s.c_second);
    // The C's numbers from its step-1 run with fewer instructions.
    let c_run = match (c_first, c_second) {
        (Some(a), Some(b)) => {
            if b.instructions.unwrap_or(u64::MAX) < a.instructions.unwrap_or(u64::MAX) {
                Some(b)
            } else {
                Some(a)
            }
        }
        (a, b) => a.or(b),
    };
    let other = s.and_then(|s| s.other.as_ref());
    let c_cpu = c_run.and_then(|r| r.cpu_us).map(|v| v as f64);
    let o_cpu = other.and_then(|r| r.cpu_us).map(|v| v as f64);
    let ran = match (cx.side, c_cpu, o_cpu) {
        (Side::C, Some(c), _) => format!("the C ran {} of CPU", seconds(c)),
        (_, Some(c), Some(o)) => {
            format!(
                "the C ran {} of CPU and the Rust {}",
                seconds(c),
                seconds(o)
            )
        }
        _ => "the runs were too short".into(),
    };
    let smallest_ins = [
        c_run.and_then(|r| r.instructions),
        other.and_then(|r| r.instructions),
    ]
    .into_iter()
    .flatten()
    .min();
    let smallest_cpu = [c_cpu, o_cpu]
        .into_iter()
        .flatten()
        .fold(f64::INFINITY, f64::min);
    let half = (smallest_cpu.is_finite() && smallest_cpu > 0.0)
        .then(|| factor(FLOOR_CPU_US / smallest_cpu));
    let fix = match (smallest_ins.filter(|v| *v > 0), half) {
        (Some(i), Some(h)) => format!(
            "use an input at least about {} bigger ({h} for half a second)",
            factor(FLOOR_INSTRUCTIONS / i as f64)
        ),
        (Some(i), None) => {
            format!(
                "use an input at least about {} bigger",
                factor(FLOOR_INSTRUCTIONS / i as f64)
            )
        }
        (None, Some(h)) => format!("use an input at least about {h} bigger for half a second"),
        (None, None) => "use a bigger input".into(),
    };
    let check = c_run.is_some_and(|r| r.stdout_bytes == 0 || r.end != "exit 0");
    let mut headline = format!("too short to time: {ran} on {} — {fix}", cx.workload);
    if check {
        headline.push_str(" — check the workload's options first");
    }
    // A gap (build note 14): the Rust slower by more than 2× against both
    // step-1 C runs, both sides at least 20 ms of CPU.
    let gap = match (
        c_first.and_then(|r| r.cpu_us),
        c_second.and_then(|r| r.cpu_us),
        other.and_then(|r| r.cpu_us),
    ) {
        (Some(a), Some(b), Some(o))
            if a.min(b) >= 20_000 && o >= 20_000 && o > a.max(b).saturating_mul(2) =>
        {
            Some(o as f64 / a.max(b) as f64)
        }
        _ => None,
    };
    let (short, rank) = match gap {
        Some(g) => (
            format!("too short · Rust {}× CPU", g.round() as u64),
            (5, g),
        ),
        None => ("too short to time".into(), (13, 0.0)),
    };
    RowWords {
        headline,
        details: Vec::new(),
        wide: short.clone(),
        short,
        rank,
        answer: "too-short",
        shift: None,
        offers_more_runs: false,
        numbers: Vec::new(),
        busy: None,
    }
}

/// A difference in words: "prints differently (stdout, byte 40 961)",
/// "exits differently (…)", "the Rust crashes (signal 11)", "prints more
/// than 64 MiB …".
pub fn difference_words(d: &Difference) -> String {
    if d.over_cap {
        return format!(
            "prints more than 64 MiB where the C prints {}",
            bytes(d.c_len as f64)
        );
    }
    if d.other_end.starts_with("signal") && !d.c_end.starts_with("signal") {
        return format!("the Rust crashes ({})", d.other_end);
    }
    if d.other_end != d.c_end {
        return format!(
            "exits differently ({} where the C has {})",
            d.other_end, d.c_end
        );
    }
    if d.stream == "exit" {
        return format!(
            "exits differently ({} where the C has {})",
            d.other_end, d.c_end
        );
    }
    // A committed file can be forged: a stored offset is never trusted to
    // leave room for the 1-based byte.
    format!(
        "prints differently ({}, byte {})",
        d.stream,
        grouped(d.offset.saturating_add(1))
    )
}

fn behaves_differently(row: &Row, cx: &Context) -> RowWords {
    let Some(d) = &row.first_difference else {
        return fixed(
            "behaves differently".into(),
            "prints differently",
            (1, 0.0),
            "behaves-differently",
        );
    };
    let (short, sub) = if d.over_cap {
        ("prints too much", 2.0)
    } else if d.other_end.starts_with("signal") && !d.c_end.starts_with("signal") {
        ("Rust crashed", 4.0)
    } else if d.other_end != d.c_end || d.stream == "exit" {
        ("exits differently", 3.0)
    } else {
        ("prints differently", 1.0)
    };
    let headline = format!(
        "with {} the program {} on {} — verify does not run this workload",
        cx.side.rust(),
        difference_words(d),
        cx.workload
    );
    RowWords {
        headline,
        details: Vec::new(),
        short: short.into(),
        rank: (1, sub),
        answer: "behaves-differently",
        shift: None,
        offers_more_runs: false,
        numbers: Vec::new(),
        wide: short.into(),
        busy: None,
    }
}

fn run_failed(row: &Row, cx: &Context) -> RowWords {
    let kind = row.outcome.trim_start_matches("run-failed: ");
    let which = row
        .failed_run
        .as_ref()
        .map(|f| {
            let side = if f.side == "c" {
                "the C".to_string()
            } else {
                cx.side.rust()
            };
            format!(": {side}'s timed run {} ended {}", f.index, f.end)
        })
        .unwrap_or_default();
    let answer = match kind {
        "timeout" => "run-failed-timeout",
        "exit" => "run-failed-exit",
        _ => "run-failed-signal",
    };
    RowWords {
        headline: format!("run failed{which} — unlike its first runs"),
        details: Vec::new(),
        short: format!("run failed: {kind}"),
        rank: (3, 0.0),
        answer,
        shift: None,
        offers_more_runs: false,
        numbers: Vec::new(),
        wide: format!("run failed: {kind}"),
        busy: None,
    }
}

/// Worst first (§3.11): by the rank's place in the design's order, then
/// its key, larger first — a unit's rows, and units by their worst row.
pub fn worst_first(a: &RowWords, b: &RowWords) -> std::cmp::Ordering {
    a.rank.0.cmp(&b.rank.0).then(b.rank.1.total_cmp(&a.rank.1))
}

/// "— measure again with 31 runs: <command> (about N s a row; on a busy
/// computer it may still not tell)", for a row whose words offer it.
pub fn more_runs_words(command: &str, seconds_a_row: u64) -> String {
    format!(
        "— measure again with 31 runs: {command} (about {seconds_a_row} s a row; on a busy \
         computer it may still not tell)"
    )
}

/// The CLI's lines for a row (§3.8): `perf: <label> on <workload> —
/// <headline>`, then the details joined with " · ", every line wrapped at
/// 80 columns with a 6-space hanging indent.
pub fn cli_lines(label: &str, workload: &str, w: &RowWords) -> Vec<String> {
    let mut lines = wrap_words(&format!("perf: {label} on {workload} — {}", w.headline));
    let indent = "      ";
    let mut line = String::new();
    for (i, d) in w.details.iter().enumerate() {
        let piece = if i == 0 { d.clone() } else { format!("· {d}") };
        let len = line.chars().count();
        if len == 0 {
            line = format!("{indent}{piece}");
        } else if len + 1 + piece.chars().count() <= CLI_WIDTH {
            line.push(' ');
            line.push_str(&piece);
        } else {
            lines.extend(wrap_words(&line));
            line = format!("{indent}{piece}");
        }
    }
    if !line.is_empty() {
        lines.extend(wrap_words(&line));
    }
    lines
}

/// One CLI line (`perf: …`) wrapped as the rows are: at 80 columns by
/// words, continuing with a 6-space indent.
pub fn wrap(text: &str) -> Vec<String> {
    wrap_words(text)
}

/// Wrap `text` at 80 columns by words, continuing with a 6-space indent;
/// leading spaces are kept.
fn wrap_words(text: &str) -> Vec<String> {
    let body = text.trim_start_matches(' ');
    let lead = &text[..text.len() - body.len()];
    let mut out = Vec::new();
    let mut line = lead.to_string();
    for word in body.split(' ') {
        let len = line.chars().count();
        if len > lead.len() && len + 1 + word.chars().count() > CLI_WIDTH {
            out.push(line);
            line = format!("      {word}");
        } else if len == lead.len() {
            line.push_str(word);
        } else {
            line.push(' ');
            line.push_str(word);
        }
    }
    out.push(line);
    out
}

#[cfg(test)]
mod tests {
    use super::super::results::{Compilers, Computer, RowInputs, Step1, Step1Run};
    use super::*;

    const UNIT: Context = Context {
        side: Side::Unit("u001"),
        workload: "big-text",
        input: Some("bench/big.txt"),
        tool: None,
    };

    fn run(cycles: f64) -> Run {
        let c = cycles.round() as u64;
        Run {
            instructions: Some(4_000_000_000),
            cycles: Some(c),
            cpu_us: Some((cycles / 3_200.0) as u64),
            wall_us: Some((cycles / 3_200.0) as u64 + 5_000),
            memory: Some(12_400_000),
            p_instructions: Some(4_000_000_000),
            p_cycles: Some(c),
            load: Some(250),
            end: "exit 0".into(),
            ..Run::default()
        }
    }

    fn row(c: Vec<Run>, other: Vec<Run>, metric: &str, short: bool) -> Row {
        let n = c.len() as u32;
        Row {
            workload: "big-text".into(),
            outcome: "measured".into(),
            short: Some(short),
            runs: Some(n),
            platform_metrics: Some(metric.into()),
            inputs: RowInputs {
                workload: format!("blake3:{}", "a".repeat(64)),
                program: format!("blake3:{}", "b".repeat(64)),
                crates: None,
                replaces: None,
                program_name: "tool".into(),
                units: None,
                left_out: None,
                recipe: super::super::PERF_RECIPE.into(),
                launcher: super::super::PERF_LAUNCHER.into(),
                computer: Computer {
                    os: "15.6".into(),
                    build: "24G84".into(),
                    arch: "arm64".into(),
                    cpu: "Apple M3".into(),
                    two_kinds: true,
                    fast_cores: 8,
                },
                compilers: Compilers {
                    cc: "cc".into(),
                    rustc: Some("rustc 1.94.1".into()),
                },
            },
            c: Some(c),
            other: Some(other),
            std: Some(true),
            fat_lto: None,
            profile: None,
            step1: None,
            failed_run: None,
            setup: None,
            first_difference: None,
            found_before: None,
            last_try: None,
        }
    }

    /// A time answer's sentence without the CPU times it ends with.
    fn sentence(headline: &str) -> &str {
        headline.split(": CPU ").next().unwrap_or(headline)
    }

    /// A side of `n` runs around `base` cycles, spread ±`spread` (a
    /// fraction) evenly.
    fn side(n: usize, base: f64, spread: f64) -> Vec<Run> {
        (0..n)
            .map(|i| run(base * (1.0 + spread * ((i as f64 + 0.5) / n as f64 - 0.5) * 2.0)))
            .collect()
    }

    /// A seeded xorshift for reproducible noise.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        fn normal(&mut self) -> f64 {
            let (u, v) = (self.next().max(1e-12), self.next());
            (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
        }
    }

    fn noisy(rng: &mut Rng, n: usize, base: f64, sigma: f64) -> Vec<Run> {
        (0..n)
            .map(|_| run(base * (1.0 + sigma * rng.normal()).max(0.1)))
            .collect()
    }

    /// One run of `base` cycles per percent, each scaled by it. Against a
    /// C side of equal runs every pairwise difference is one of these, so
    /// the interval is known by hand: at 15 runs its ends are the 5th and
    /// 11th smallest percents and the estimate the 8th (c = 64 of 225
    /// pairs); at 31 runs the 12th and 20th, the estimate the 16th (c =
    /// 341 of 961).
    fn at(base: f64, percents: &[f64]) -> Vec<Run> {
        percents
            .iter()
            .map(|p| run(base * (1.0 + p / 100.0)))
            .collect()
    }

    /// A C side of `n` equal runs at 1e9 cycles.
    fn flat(n: usize) -> Vec<Run> {
        at(1e9, &vec![0.0; n])
    }

    #[test]
    fn each_branch_from_constructed_intervals() {
        let m = TIME_MARGIN;
        assert_eq!(branch(-1.0, 1.5, m, 15, false), Answer::AboutAsFast);
        assert_eq!(branch(-1.0, 1.5, m, 15, true), Answer::ShortRun);
        assert_eq!(branch(4.1, 8.3, m, 15, false), Answer::Slower);
        assert_eq!(branch(-14.0, -10.0, m, 15, false), Answer::Faster);
        assert_eq!(
            branch(0.6, 3.4, m, 15, false),
            Answer::CloseCall { slower: true }
        );
        assert_eq!(
            branch(-3.4, -0.6, m, 15, false),
            Answer::CloseCall { slower: false }
        );
        assert_eq!(
            branch(0.5, 5.5, m, 15, false),
            Answer::Probably { slower: true }
        );
        assert_eq!(
            branch(-5.5, -0.5, m, 15, false),
            Answer::Probably { slower: false }
        );
        assert_eq!(branch(-3.0, 4.0, m, 31, false), Answer::NoClearDifference);
        assert_eq!(branch(-3.0, 4.0, m, 15, false), Answer::CantTellEstimate);
        assert_eq!(branch(-3.0, 4.0, m, 15, true), Answer::ShortRun);
    }

    /// `n` (15 or 31) percents whose interval against [`flat`] is exactly
    /// [`lo`, `hi`] with estimate `est` (see [`at`]); the rest spread
    /// around them in order.
    fn known(n: usize, lo: f64, est: f64, hi: f64) -> Vec<f64> {
        let (a, e, b) = if n == 31 { (11, 15, 19) } else { (4, 7, 10) };
        (0..n)
            .map(|i| match i {
                i if i < a => lo - 0.1 * (a - i) as f64,
                i if i == a => lo,
                i if i < e => lo + (est - lo) * (i - a) as f64 / (e - a) as f64,
                i if i == e => est,
                i if i < b => est + (hi - est) * (i - e) as f64 / (b - e) as f64,
                i if i == b => hi,
                i => hi + 0.1 * (i - b) as f64,
            })
            .collect()
    }

    #[test]
    fn each_branch_from_constructed_samples_with_the_31_run_offer() {
        // Each row's interval is known by hand (see `at`), so the whole
        // headline is: the answer, both ends, and the offer exactly on
        // probably, close call and can't tell below 31 runs (note 12).
        let (cc, pr) = (
            "too close to the 2 % line to call",
            "not clearly past the 2 % line",
        );
        let short = "can't tell on a run this short — use a bigger input";
        // (runs, [lo, estimate, hi] %, short, answer, headline, the offer)
        #[rustfmt::skip]
        // Each answer gives both sides' CPU times: the C's runs are 1e9
        // cycles, 0.31 s; the other side's median is the estimate's.
        let t = |o: &str| format!(": CPU {o} s against 0.31 s");
        let cases = [
            (
                15,
                [-1.0, 0.2, 1.5],
                false,
                "about-as-fast",
                "about as fast as the C (within 2 %): CPU 0.31 s against 0.31 s, 0.2 % more time"
                    .to_string(),
                false,
            ),
            (
                15,
                [4.1, 6.2, 8.3],
                false,
                "slower",
                format!("slower by 6.2 % (4.1–8.3 %){}", t("0.33")),
                false,
            ),
            (
                15,
                [-14.0, -12.0, -10.0],
                false,
                "faster",
                format!("faster: takes 12 % less time (10–14 %){}", t("0.28")),
                false,
            ),
            (
                15,
                [0.6, 2.3, 3.4],
                false,
                "close-call-slower",
                format!("about 2.3 % slower (0.6–3.4 %) — {cc}{}", t("0.32")),
                true,
            ),
            (
                15,
                [-3.4, -2.3, -0.6],
                false,
                "close-call-faster",
                format!("about 2.3 % faster (0.6–3.4 %) — {cc}{}", t("0.31")),
                true,
            ),
            (
                15,
                [0.5, 3.1, 5.5],
                false,
                "probably-slower",
                format!(
                    "probably slower, by about 3.1 % (0.5–5.5 %) — {pr}{}",
                    t("0.32")
                ),
                true,
            ),
            (
                15,
                [-5.5, -3.1, -0.5],
                false,
                "probably-faster",
                format!(
                    "probably faster, by about 3.1 % (0.5–5.5 %) — {pr}{}",
                    t("0.30")
                ),
                true,
            ),
            (
                15,
                [-3.0, 0.5, 4.0],
                false,
                "cant-tell-estimate",
                "can't tell: the estimate is ±4.0 %".into(),
                true,
            ),
            (
                31,
                [-3.0, 0.5, 4.0],
                false,
                "no-clear-difference",
                "no clear difference: within ±4.0 %".into(),
                false,
            ),
            (
                31,
                [0.5, 3.1, 5.5],
                false,
                "probably-slower",
                format!(
                    "probably slower, by about 3.1 % (0.5–5.5 %) — {pr}{}",
                    t("0.32")
                ),
                false,
            ),
            (
                31,
                [-3.4, -2.3, -0.6],
                false,
                "close-call-faster",
                format!("about 2.3 % faster (0.6–3.4 %) — {cc}{}", t("0.31")),
                false,
            ),
            (
                15,
                [-1.0, 0.2, 1.5],
                true,
                "cant-tell-short-run",
                short.into(),
                false,
            ),
            (
                15,
                [-3.0, 0.5, 4.0],
                true,
                "cant-tell-short-run",
                short.into(),
                false,
            ),
            (
                15,
                [0.6, 2.3, 3.4],
                true,
                "close-call-slower",
                format!("about 2.3 % slower (0.6–3.4 %) — {cc}{}", t("0.32")),
                true,
            ),
        ];
        for (n, [lo, est, hi], short, answer, headline, offer) in cases {
            let r = row(
                flat(n),
                at(1e9, &known(n, lo, est, hi)),
                "macos-v6-cycles",
                short,
            );
            let w = words(&r, &UNIT);
            assert_eq!(
                (w.answer, w.headline.as_str(), w.offers_more_runs),
                (answer, headline.as_str(), offer),
                "n = {n}, [{lo}, {hi}]"
            );
            if let Some((x, a, b)) = w.shift {
                for (got, want) in [(x, est), (a, lo), (b, hi)] {
                    assert!((got - want).abs() < 1e-9, "{got} against {want}");
                }
            }
        }
        // The offer's set, every answer, either side of 31 runs.
        for a in [
            Answer::AboutAsFast,
            Answer::Slower,
            Answer::Faster,
            Answer::CloseCall { slower: true },
            Answer::CloseCall { slower: false },
            Answer::Probably { slower: true },
            Answer::Probably { slower: false },
            Answer::NoClearDifference,
            Answer::CantTellEstimate,
            Answer::ShortRun,
            Answer::TooFew,
            Answer::SlowCores,
        ] {
            let set = matches!(
                a,
                Answer::CloseCall { .. } | Answer::Probably { .. } | Answer::CantTellEstimate
            );
            assert_eq!(offers_more_runs(a, 15), set, "{a:?}");
            assert_eq!(offers_more_runs(a, 30), set, "{a:?}");
            assert!(!offers_more_runs(a, 31), "{a:?}");
        }
    }

    #[test]
    fn rounding_keeps_off_each_boundary() {
        assert_eq!(pct(6.24), "6.2");
        assert_eq!(pct(12.4), "12");
        assert_eq!(end(0.01, &[0.0]), "0.01");
        assert_eq!(end(0.004, &[0.0]), "0.01");
        assert_eq!(end(2.004, &[TIME_MARGIN]), "2.01");
        assert_eq!(end(1.996, &[0.0, TIME_MARGIN]), "1.99");
        assert_eq!(end(4.14, &[TIME_MARGIN]), "4.1");
        assert_eq!(pct_up(3.41), "3.5");
        assert_eq!(pct_up(11.2), "12");
        assert_eq!(interval("3", "3", " %"), "(3 %)");
        assert_eq!(factor(1.03), "1.1×");
        assert_eq!(factor(7.0), "7×");
        assert_eq!(factor(6.2), "7×");
        assert_eq!(seconds(1_210_000.0), "1.21 s");
        assert_eq!(seconds(12_410_000.0), "12.4 s");
        assert_eq!(seconds(700_000.0), "0.70 s");
        assert_eq!(seconds(40_000.0), "40 ms");
        assert_eq!(bytes(12_400_000.0), "12.4 MB");
        assert_eq!(bytes(124_300_000.0), "124 MB");
        assert_eq!(bytes(2_100_000_000.0), "2.10 GB");
        assert_eq!(count(1.21e10), "1.21e10");
        assert_eq!(grouped(40_961), "40 961");
        // A value already on the 0.01 step stays put, float noise or not.
        assert_eq!(end(1.520_000_000_000_01, &[INSTRUCTIONS_MARGIN]), "1.52");
        assert_eq!(end(2.010_000_000_000_000_2, &[TIME_MARGIN]), "2.01");
        assert_eq!(end(2.04, &[TIME_MARGIN]), "2.04");
        assert_eq!(end(2.03, &[TIME_MARGIN]), "2.03");
        // From under the line too: 1.97 a hair under its step stays 1.97.
        assert_eq!(end(1.969_999_999_999_997, &[0.0, TIME_MARGIN]), "1.97");
        // A hair past a line still shows a step past it, never on it.
        assert_eq!(end(1e-12, &[0.0]), "0.01");
        assert_eq!(end(2.0 + 1e-12, &[TIME_MARGIN]), "2.01");
        assert_eq!(end(-2.0 - 1e-12, &[-TIME_MARGIN]), "-2.01");
        // Memory's margin is off the 0.01 step: the nearest step past it.
        assert_eq!(end(8.447, &[8.446]), "8.45");
    }

    #[test]
    fn an_interval_just_past_the_line_never_reads_backwards() {
        // Time: every ratio 1.02005 — before, "(2.01–2.0 %)".
        let w = words(
            &row(flat(15), at(1e9, &[2.005; 15]), "macos-v6-cycles", false),
            &UNIT,
        );
        assert_eq!(w.answer, "slower");
        assert_eq!(
            w.headline,
            "slower by 2.0 % (2.01 %): CPU 0.32 s against 0.31 s"
        );
        assert_eq!(w.short, "slower 2.0 % (2.01 %)");
        // An ordered pair when the ends differ: 2.01 … 2.04.
        let mut p = [2.01; 15];
        p[10..].copy_from_slice(&[2.04; 5]);
        let w = words(&row(flat(15), at(1e9, &p), "macos-v6-cycles", false), &UNIT);
        assert_eq!(
            w.headline,
            "slower by 2.0 % (2.01–2.04 %): CPU 0.32 s against 0.31 s"
        );
        assert_eq!(w.short, "slower 2.0 % (2.01–2.04 %)");
        assert!(w.short.chars().count() <= SHORT_WIDTH);
        // Faster, the mirror: 2.01 % less time on every run.
        let w = words(
            &row(flat(15), at(1e9, &[-2.01; 15]), "macos-v6-cycles", false),
            &UNIT,
        );
        assert_eq!(w.answer, "faster");
        assert_eq!(
            w.headline,
            "faster: takes 2.0 % less time (2.01 %): CPU 0.31 s against 0.31 s"
        );
        assert_eq!(w.short, "faster 2.0 % (2.01 %)");
        // Instructions, nearly the same on every run: 1.52 % more and
        // fewer — before, "(1.53–1.5 %)".
        let ins = |v: f64| -> Vec<Run> {
            (0..15)
                .map(|_| Run {
                    instructions: Some(v as u64),
                    ..run(1e9)
                })
                .collect()
        };
        assert_eq!(
            instruction_words(&ins(4.0e9), &ins(4.0608e9), false, &UNIT),
            "1.5 % more instructions (1.52 %)"
        );
        assert_eq!(
            instruction_words(&ins(4.0e9), &ins(3.9392e9), false, &UNIT),
            "1.5 % fewer instructions (1.52 %)"
        );
        // Memory: a 30 MB C (margin 5 %) and 5.02 % more on every run.
        let mem = |v: u64| -> Vec<Run> {
            (0..15)
                .map(|_| Run {
                    memory: Some(v),
                    ..run(1e9)
                })
                .collect()
        };
        assert_eq!(
            memory_words(&mem(30_000_000), &mem(31_506_000)).as_deref(),
            Some("uses about 5.0 % more memory (5.02 %)")
        );
        assert_eq!(
            memory_words(&mem(30_000_000), &mem(28_494_000)).as_deref(),
            Some("uses about 5.0 % less memory (5.02 %)")
        );
    }

    #[test]
    fn the_times_form_rounds_its_low_end_off_the_line_and_shows_equal_ends_once() {
        let w = |percents: &[f64]| {
            words(
                &row(flat(15), at(1e9, percents), "macos-v6-cycles", false),
                &UNIT,
            )
        };
        // The design's example: the interval [+240, +300] %.
        let wide: Vec<f64> = (0..15).map(|i| 200.0 + 10.0 * i as f64).collect();
        assert_eq!(sentence(&w(&wide).headline), "3.7× as slow (3.4–4.0×)");
        // Every run exactly twice the C: one number.
        assert_eq!(sentence(&w(&[100.0; 15]).headline), "2.0× as slow (2.0×)");
        // A narrow 3.7×: one number, the whole headline.
        let narrow = words(
            &row(
                side(15, 4e9, 0.004),
                side(15, 1.48e10, 0.004),
                "macos-v6-pnorm",
                false,
            ),
            &UNIT,
        );
        assert_eq!(sentence(&narrow.headline), "3.7× as slow (3.7×)");
        assert_eq!(narrow.short, "3.7× as slow");
        // A two-cluster Rust: [+3, +250] %, estimate +200 % — the low end
        // shows 1.03×, never "1.0×", which reads as the same speed.
        let bimodal = [
            1.0, 1.0, 1.0, 1.0, 3.0, 100.0, 150.0, 200.0, 210.0, 220.0, 250.0, 260.0, 270.0, 280.0,
            290.0,
        ];
        let b = w(&bimodal);
        assert_eq!(b.answer, "slower");
        assert_eq!(sentence(&b.headline), "3.0× as slow (1.03–3.5×)");
        // A low end of +2.2 % is 1.022×: two decimals at the nearest would
        // show 1.02×, the line itself, so it rounds up past it — 1.03×.
        let mut near = bimodal;
        near[4] = 2.2;
        let n = w(&near);
        assert_eq!(n.answer, "slower");
        assert_eq!(sentence(&n.headline), "3.0× as slow (1.03–3.5×)");
        // A low end of exactly +2 % in the pair that sets it comes out a
        // float hair past the line (2.0000000000000053 %), which as a
        // ratio is 1.02 itself: it is past the line, so it still reads one
        // step past it — 1.03×, never "1.0×" or "1.02×".
        let mut on = bimodal;
        on[4] = 2.0;
        let o = w(&on);
        assert_eq!(o.answer, "slower");
        assert_eq!(sentence(&o.headline), "3.0× as slow (1.03–3.5×)");
    }

    #[test]
    fn a_close_call_shows_its_far_end_past_the_line() {
        // [+0.5, +2.03] %, estimate +1.2 %: before, "(0.5–2.0 %)", an
        // interval inside the line, which is what "about as fast" means.
        let slower = [
            0.1, 0.2, 0.3, 0.4, 0.5, 0.8, 1.0, 1.2, 1.4, 1.6, 2.03, 2.5, 2.6, 2.7, 2.8,
        ];
        let w = words(
            &row(flat(15), at(1e9, &slower), "macos-v6-cycles", false),
            &UNIT,
        );
        assert_eq!(w.answer, "close-call-slower");
        assert_eq!(
            sentence(&w.headline),
            "about 1.2 % slower (0.5–2.03 %) — too close to the 2 % line to call"
        );
        let faster: Vec<f64> = slower.iter().rev().map(|p| -p).collect();
        let w = words(
            &row(flat(15), at(1e9, &faster), "macos-v6-cycles", false),
            &UNIT,
        );
        assert_eq!(w.answer, "close-call-faster");
        assert_eq!(
            sentence(&w.headline),
            "about 1.2 % faster (0.5–2.03 %) — too close to the 2 % line to call"
        );
    }

    #[test]
    fn a_near_end_keeps_off_zero_and_the_line_and_stays_on_its_step() {
        let (cc, pr) = (
            "too close to the 2 % line to call",
            "not clearly past the 2 % line",
        );
        let w = |percents: Vec<f64>| {
            words(
                &row(flat(15), at(1e9, &percents), "macos-v6-cycles", false),
                &UNIT,
            )
        };
        // A close call whose near end is 1.97 %: at one decimal it would
        // show 2.0, on the line, so it shows two decimals rounded away from
        // the line. Measured, that end is a hair under its 0.01 step
        // (1.969 999 …), and it stays 1.97 — never 1.96.
        let s = w(known(15, 1.97, 2.5, 3.6));
        assert_eq!(s.answer, "close-call-slower");
        assert_eq!(
            sentence(&s.headline),
            format!("about 2.5 % slower (1.97–3.6 %) — {cc}")
        );
        let f = w(known(15, -3.6, -2.5, -1.97));
        assert_eq!(f.answer, "close-call-faster");
        assert_eq!(
            sentence(&f.headline),
            format!("about 2.5 % faster (1.97–3.6 %) — {cc}")
        );
        // A near end just past 0 % shows a step past it, never "0.0", which
        // reads as no difference: on a close call and on probably.
        let s = w(known(15, 0.004, 1.2, 2.5));
        assert_eq!(s.answer, "close-call-slower");
        assert_eq!(
            sentence(&s.headline),
            format!("about 1.2 % slower (0.01–2.5 %) — {cc}")
        );
        let f = w(known(15, -2.5, -1.2, -0.004));
        assert_eq!(f.answer, "close-call-faster");
        assert_eq!(
            sentence(&f.headline),
            format!("about 1.2 % faster (0.01–2.5 %) — {cc}")
        );
        let s = w(known(15, 0.004, 3.1, 6.0));
        assert_eq!(s.answer, "probably-slower");
        assert_eq!(
            sentence(&s.headline),
            format!("probably slower, by about 3.1 % (0.01–6.0 %) — {pr}")
        );
        let f = w(known(15, -6.0, -3.1, -0.004));
        assert_eq!(f.answer, "probably-faster");
        assert_eq!(
            sentence(&f.headline),
            format!("probably faster, by about 3.1 % (0.01–6.0 %) — {pr}")
        );
    }

    #[test]
    fn a_v_a_at_half_a_percent_is_about_as_fast_at_every_n() {
        for n in [5, 7, 10, 15, 20, 31] {
            let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ n as u64);
            let r = row(
                noisy(&mut rng, n, 4e9, 0.005),
                noisy(&mut rng, n, 4e9, 0.005),
                "macos-v6-pnorm",
                false,
            );
            let w = words(&r, &UNIT);
            assert_eq!(w.answer, "about-as-fast", "n = {n}: {}", w.headline);
            assert!(w
                .headline
                .starts_with("about as fast as the C (within 2 %)"));
            assert!(w
                .details
                .iter()
                .any(|d| d.contains("runs this unit's code")));
        }
    }

    #[test]
    fn three_percent_slower_at_high_noise_is_mostly_probably_never_faster() {
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        let mut total = 0;
        for seed in 0..12u64 {
            let mut rng = Rng(0xD1B5_4A32_D192_ED03 ^ (seed * 0x9E37_79B9));
            for i in 0..200 {
                let sigma = 0.04 + 0.01 * (i % 2) as f64;
                let r = row(
                    noisy(&mut rng, 31, 4e9, sigma),
                    noisy(&mut rng, 31, 4.12e9, sigma),
                    "macos-v6-pnorm",
                    false,
                );
                let w = words(&r, &UNIT);
                assert!(!w.offers_more_runs, "never at 31 runs: {}", w.headline);
                *counts.entry(w.answer).or_insert(0) += 1;
                total += 1;
            }
        }
        let most = counts.iter().max_by_key(|(_, c)| **c).map(|(a, _)| *a);
        assert_eq!(most, Some("probably-slower"), "{counts:?}");
        let wrong = counts.get("faster").copied().unwrap_or(0)
            + counts.get("about-as-fast").copied().unwrap_or(0);
        assert!(wrong * 200 < total, "{counts:?}");
    }

    #[test]
    fn the_words_for_each_answer() {
        let slower = row(
            side(15, 4e9, 0.004),
            side(15, 4.25e9, 0.004),
            "macos-v6-pnorm",
            false,
        );
        let w = words(&slower, &UNIT);
        assert_eq!(w.answer, "slower");
        assert!(
            w.headline.starts_with("slower by 6.2 % ("),
            "{}",
            w.headline
        );
        assert!(
            w.details[0].starts_with("CPU about 1.25 s → about 1.33 s"),
            "{:?}",
            w.details
        );
        assert!(!w.offers_more_runs);
        let twice = row(
            side(15, 4e9, 0.004),
            side(15, 1.48e10, 0.004),
            "macos-v6-pnorm",
            false,
        );
        let w = words(&twice, &UNIT);
        assert!(w.headline.starts_with("3.7× as slow ("), "{}", w.headline);
        assert_eq!(w.short, "3.7× as slow");
        let faster = row(
            side(15, 4e9, 0.004),
            side(15, 3.52e9, 0.004),
            "macos-v6-pnorm",
            false,
        );
        let w = words(&faster, &UNIT);
        assert!(
            w.headline.starts_with("faster: takes 12 % less time ("),
            "{}",
            w.headline
        );
        let cant = row(
            side(15, 4e9, 0.2),
            side(15, 4e9, 0.2),
            "macos-v6-pnorm",
            false,
        );
        let w = words(&cant, &UNIT);
        assert_eq!(w.answer, "cant-tell-estimate", "{}", w.headline);
        assert!(w.offers_more_runs);
        assert!(w.shift.is_none(), "no shift exported on a can't-tell row");
        assert!(
            w.details
                .iter()
                .any(|d| d.contains("here today (they vary with load)")),
            "{:?}",
            w.details
        );
        let at31 = row(
            side(31, 4e9, 0.2),
            side(31, 4e9, 0.2),
            "macos-v6-pnorm",
            false,
        );
        let w = words(&at31, &UNIT);
        assert_eq!(w.answer, "no-clear-difference");
        assert!(!w.offers_more_runs);
        let short = row(
            side(15, 4e8, 0.004),
            side(15, 4e8, 0.004),
            "macos-v6-pnorm",
            true,
        );
        let w = words(&short, &UNIT);
        assert_eq!(w.answer, "cant-tell-short-run");
        assert!(
            !w.offers_more_runs,
            "never on a short run's inside-the-margin row"
        );
        let mut few = row(
            side(15, 4e9, 0.01),
            side(15, 4e9, 0.01),
            "macos-v6-pnorm",
            false,
        );
        for r in few.other.as_mut().expect("runs").iter_mut().take(11) {
            r.p_cycles = Some(0);
        }
        let w = words(&few, &UNIT);
        assert_eq!(
            w.headline,
            "can't tell — too few runs gave a value; measure again"
        );
        assert!(
            !w.offers_more_runs,
            "too few is not the estimate's can't tell"
        );
    }

    #[test]
    fn the_share_rule_words_a_difference_only_when_both_metrics_agree() {
        // Identical programs, most runs on the slower cores: never slower.
        let mut c = side(15, 4e9, 0.01);
        let mut o = side(15, 4e9, 0.01);
        for r in c.iter_mut().chain(o.iter_mut()).take(20) {
            r.p_cycles = r.cycles.map(|v| v / 4);
            r.p_instructions = r.instructions.map(|v| v / 4);
            r.load = Some(1400);
        }
        let r = row(c.clone(), o.clone(), "macos-v6-share", false);
        let w = words(&r, &UNIT);
        assert_eq!(w.answer, "cant-tell-slow-cores", "{}", w.headline);
        assert!(
            w.headline
                .contains("20 of the 30 runs ran mostly on the slower cores"),
            "{}",
            w.headline
        );
        assert!(
            w.headline
                .contains("the computer may have been busy (load about 14 on 8 fast cores), or"),
            "{}",
            w.headline
        );
        assert_eq!(w.short, "can't tell: slow cores");
        // Scaled ×1.5, ×2 and ×3.7: both agree — slower, from raw cycles.
        for (scale, starts) in [
            (1.5, "slower by 50 %"),
            (2.0, "2.0× as slow"),
            (3.7, "3.7× as slow"),
        ] {
            let o2: Vec<Run> = c
                .iter()
                .map(|r| {
                    let mut r = r.clone();
                    r.cycles = r.cycles.map(|v| (v as f64 * scale) as u64);
                    r.p_cycles = r.p_cycles.map(|v| (v as f64 * scale) as u64);
                    r
                })
                .collect();
            let w = words(&row(c.clone(), o2, "macos-v6-share", false), &UNIT);
            assert_eq!(w.answer, "slower", "{}", w.headline);
            assert!(w.headline.starts_with(starts), "{}", w.headline);
            assert!(
                w.headline
                    .contains("— cycles; 30 of the 30 runs ran mostly on the slower cores"),
                "{}",
                w.headline
            );
        }
    }

    /// `runs` with `fast` (a fraction) of their cycles and instructions on
    /// the performance cores, every run at `load` (hundredths), and
    /// `threads` the CPU time over the clock time.
    fn on_slow_cores(runs: Vec<Run>, fast: f64, load: Option<u32>, threads: u64) -> Vec<Run> {
        runs.into_iter()
            .map(|mut r| {
                r.p_cycles = r.cycles.map(|v| (v as f64 * fast) as u64);
                r.p_instructions = r.instructions.map(|v| (v as f64 * fast) as u64);
                r.load = load;
                if threads > 1 {
                    r.wall_us = r.cpu_us.map(|v| v.div_ceil(threads));
                }
                r
            })
            .collect()
    }

    #[test]
    fn the_share_rules_cause_puts_busy_first_only_past_the_programs_own_threads() {
        let w = |fast: f64, load: Option<u32>, threads: u64| {
            let side = || on_slow_cores(side(15, 4e9, 0.01), fast, load, threads);
            words(&row(side(), side(), "macos-v6-share", false), &UNIT)
        };
        let design = "the program may run there by design (several threads, a low priority)";
        let busy =
            |l: u32| format!("the computer may have been busy (load about {l} on 8 fast cores)");
        let cases = [
            // One thread at load 14 on 8 fast cores: 14 − 1 ≥ 8, busy first.
            (Some(1400), 1, format!("{}, or {design}", busy(14))),
            // Eight threads at load 14: 14 − 8 < 8, by design first.
            (Some(1400), 8, format!("{design}, or {}", busy(14))),
            // One thread at load 3 (a background-priority harness).
            (Some(300), 1, format!("{design}, or {}", busy(3))),
            // Two threads at load 10: 10 − 2 is exactly 8, busy first;
            // at load 9 it is 7, by design first.
            (Some(1000), 2, format!("{}, or {design}", busy(10))),
            (Some(900), 2, format!("{design}, or {}", busy(9))),
            // No load recorded: the design's cause alone.
            (None, 1, design.to_string()),
        ];
        for (load, threads, cause) in cases {
            let got = w(0.25, load, threads);
            assert_eq!(got.answer, "cant-tell-slow-cores", "{}", got.headline);
            assert_eq!(
                got.headline,
                format!("can't tell — 30 of the 30 runs ran mostly on the slower cores — {cause}"),
                "load {load:?}, {threads} threads"
            );
            assert_eq!(got.short, "can't tell: slow cores");
            assert!(!got.offers_more_runs, "never on a slow-cores row");
        }
    }

    #[test]
    fn a_program_kept_off_the_fast_cores_reads_slow_cores_never_too_few() {
        // A background-priority harness: every run on the slower cores, no
        // performance-core cycles at all — so no normalised value.
        let zero = |runs: Vec<Run>, load: u32| on_slow_cores(runs, 0.0, Some(load), 1);
        let w = words(
            &row(
                zero(side(15, 4e9, 0.01), 150),
                zero(side(15, 4e9, 0.01), 150),
                "macos-v6-share",
                false,
            ),
            &UNIT,
        );
        assert_eq!(w.answer, "cant-tell-slow-cores", "{}", w.headline);
        assert_eq!(
            w.headline,
            "can't tell — 30 of the 30 runs ran mostly on the slower cores — the program may run \
             there by design (several threads, a low priority), or the computer may have been \
             busy (load about 2 on 8 fast cores)"
        );
        assert_eq!(w.short, "can't tell: slow cores");
        assert!(!w.offers_more_runs);
        // Busy: the busy clause first.
        let w = words(
            &row(
                zero(side(15, 4e9, 0.01), 1400),
                zero(side(15, 4e9, 0.01), 1400),
                "macos-v6-share",
                false,
            ),
            &UNIT,
        );
        assert!(
            w.headline.contains(
                "slower cores — the computer may have been busy (load about 14 on 8 fast cores), \
                 or the program may run there by design"
            ),
            "{}",
            w.headline
        );
        // A Rust 3.7× the cycles: the metrics cannot agree — never "slower",
        // never "too few".
        let w = words(
            &row(
                zero(side(15, 4e9, 0.01), 150),
                zero(side(15, 1.48e10, 0.01), 150),
                "macos-v6-share",
                false,
            ),
            &UNIT,
        );
        assert_eq!(w.answer, "cant-tell-slow-cores", "{}", w.headline);
        // A few runs on the fast cores, fewer than five a side: the same.
        let some = |runs: Vec<Run>| -> Vec<Run> {
            let mut runs = zero(runs, 150);
            for r in runs.iter_mut().take(3) {
                r.p_cycles = r.cycles.map(|v| v / 4);
                r.p_instructions = r.instructions.map(|v| v / 4);
            }
            runs
        };
        let w = words(
            &row(
                some(side(15, 4e9, 0.01)),
                some(side(15, 4e9, 0.01)),
                "macos-v6-share",
                false,
            ),
            &UNIT,
        );
        assert_eq!(w.answer, "cant-tell-slow-cores", "{}", w.headline);
        // Too few still means too few cycles: under five runs with cycles.
        let mut c = zero(side(15, 4e9, 0.01), 150);
        for r in c.iter_mut().take(11) {
            r.cycles = None;
        }
        let w = words(
            &row(c, zero(side(15, 4e9, 0.01), 150), "macos-v6-share", false),
            &UNIT,
        );
        assert_eq!(w.answer, "cant-tell-too-few", "{}", w.headline);
        assert!(!w.offers_more_runs);
    }

    #[test]
    fn the_metric_choice() {
        let c = side(15, 4e9, 0.01);
        assert_eq!(
            choose_metric(&c, &c, Platform::MacV6, true),
            "macos-v6-pnorm"
        );
        assert_eq!(
            choose_metric(&c, &c, Platform::MacV6, false),
            "macos-v6-cycles"
        );
        assert_eq!(
            choose_metric(&c, &c, Platform::MacV4, false),
            "macos-v4-cycles"
        );
        assert_eq!(
            choose_metric(&c, &c, Platform::Linux, false),
            "linux-cycles"
        );
        let none: Vec<Run> = c
            .iter()
            .map(|r| Run {
                cycles: None,
                ..r.clone()
            })
            .collect();
        assert_eq!(
            choose_metric(&none, &none, Platform::MacV6, true),
            "cpu-time"
        );
        // Under three quarters mostly fast: the share rule.
        let mut slow = c.clone();
        for r in slow.iter_mut() {
            r.p_cycles = r.cycles.map(|v| v / 4);
        }
        assert_eq!(
            choose_metric(&slow, &slow, Platform::MacV6, true),
            "macos-v6-share"
        );
        // A phased program: P cost unsteady (some runs 60 % on the fast cores
        // at varying cost) while raw cycles are steady.
        let phased: Vec<Run> = c
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut r = r.clone();
                let share = 0.6 + 0.03 * (i % 5) as f64;
                r.p_cycles = r.cycles.map(|v| (v as f64 * share) as u64);
                r.p_instructions = r
                    .instructions
                    .map(|v| (v as f64 * (0.95 - 0.2 * (i % 3) as f64)) as u64);
                r
            })
            .collect();
        assert_eq!(
            choose_metric(&phased, &phased, Platform::MacV6, true),
            "macos-v6-cycles-phases"
        );
        // An Intel-style record (no P fields): never the share rule — raw
        // cycles on a computer with one kind of core, and read as V4 when
        // a computer with two kinds recorded no P counts at all.
        let intel: Vec<Run> = slow
            .iter()
            .map(|r| Run {
                p_cycles: None,
                p_instructions: None,
                ..r.clone()
            })
            .collect();
        assert_eq!(
            choose_metric(&intel, &intel, Platform::MacV6, false),
            "macos-v6-cycles"
        );
        assert_eq!(
            choose_metric(&intel, &intel, Platform::MacV6, true),
            "macos-v4-cycles"
        );
        let w = words(&row(c.clone(), intel, "macos-v6-cycles", false), &UNIT);
        assert_eq!(w.answer, "about-as-fast", "{}", w.headline);
        assert!(w.details.iter().any(|d| d == "measured in cycles"));
    }

    #[test]
    fn a_real_cost_slowdown_keeps_normalisation_and_phases_never_differ() {
        // Both sides with about 70 % of their cycles on the fast cores, the
        // share wandering 0.68–0.72 from run to run, so raw cycles wander
        // while each side's P-core cost per instruction is steady. The
        // other side costs 1.1× per P-core instruction, which adds only to
        // its P-core cycles (build note 10: it keeps normalisation and
        // reads slower). Each side's own spread decides: pooled, the two
        // sides' costs would look unsteady and call it phases.
        let p_ins = 2_800_000_000.0;
        let make = |cost: f64| -> Vec<Run> {
            (0..15)
                .map(|i| {
                    let share = 0.68 + 0.04 * ((i * 7) % 15) as f64 / 14.0;
                    let noise = 1.0 + 0.0005 * (((i * 11) % 15) as f64 / 14.0 - 0.5);
                    let fast = p_ins * noise;
                    let rest = fast / share - fast;
                    let p_cycles = fast * cost;
                    Run {
                        p_cycles: Some(p_cycles as u64),
                        p_instructions: Some(p_ins as u64),
                        ..run(p_cycles + rest)
                    }
                })
                .collect()
        };
        let (c, o) = (make(1.0), make(1.1));
        let metric = choose_metric(&c, &o, Platform::MacV6, true);
        assert_eq!(metric, "macos-v6-pnorm");
        let w = words(&row(c, o, metric, false), &UNIT);
        assert_eq!(w.answer, "slower", "{}", w.headline);
        assert!(w.headline.starts_with("slower by 10 % ("), "{}", w.headline);
        assert!(!w.details.iter().any(|d| d.contains("phases")));
        // Identical phased programs (a shuffle, then a chase), each side
        // its own runs: raw cycles, never slower or faster.
        let phased = |offset: usize| -> Vec<Run> {
            side(15, 4e9, 0.01)
                .into_iter()
                .enumerate()
                .map(|(i, mut r)| {
                    let k = i + offset;
                    let share = 0.6 + 0.03 * (k % 5) as f64;
                    r.p_cycles = r.cycles.map(|v| (v as f64 * share) as u64);
                    r.p_instructions = r
                        .instructions
                        .map(|v| (v as f64 * (0.95 - 0.2 * (k % 3) as f64)) as u64);
                    r
                })
                .collect()
        };
        let (c, o) = (phased(0), phased(1));
        let metric = choose_metric(&c, &o, Platform::MacV6, true);
        assert_eq!(metric, "macos-v6-cycles-phases");
        let w = words(&row(c, o, metric, false), &UNIT);
        assert!(
            !matches!(
                w.answer,
                "slower"
                    | "faster"
                    | "probably-slower"
                    | "probably-faster"
                    | "close-call-slower"
                    | "close-call-faster"
            ),
            "{}",
            w.headline
        );
        assert!(w
            .details
            .iter()
            .any(|d| d == "measured in cycles — the program's phases differ in speed"));
    }

    #[test]
    fn instructions_memory_and_parallel_details() {
        // The start-up note: a std unit, 1.04e7 ± 0.3e7 more instructions
        // on a 1e9 C.
        let mut c = side(15, 4e9, 0.004);
        let mut o = side(15, 4e9, 0.004);
        for (i, r) in c.iter_mut().enumerate() {
            r.instructions = Some(1_000_000_000 - 3_000_000 + (i as u64 % 3) * 3_000_000);
        }
        for (i, r) in o.iter_mut().enumerate() {
            r.instructions = Some(1_010_400_000 - 3_000_000 + (i as u64 % 3) * 3_000_000);
        }
        let w = words(&row(c.clone(), o.clone(), "macos-v6-pnorm", false), &UNIT);
        assert!(
            w.details
                .iter()
                .any(|d| d.ends_with("(about Rust's fixed start-up)")),
            "{:?}",
            w.details
        );
        let mut no_std = row(c, o, "macos-v6-pnorm", false);
        no_std.std = Some(false);
        assert!(!words(&no_std, &UNIT)
            .details
            .iter()
            .any(|d| d.contains("start-up")));
        // Memory: a 1 MB program's margin is 20 %.
        let mut c = side(15, 4e9, 0.004);
        let mut o = side(15, 4e9, 0.004);
        for r in c.iter_mut() {
            r.memory = Some(1_000_000);
        }
        for r in o.iter_mut() {
            r.memory = Some(1_150_000);
        }
        let w = words(&row(c, o, "macos-v6-pnorm", false), &UNIT);
        assert!(
            w.details
                .iter()
                .any(|d| d == "about the same memory (within 20 %)"),
            "{:?}",
            w.details
        );
        // Several cores.
        let c = side(15, 4e9, 0.004);
        let o: Vec<Run> = side(15, 4e9, 0.004)
            .into_iter()
            .map(|mut r| {
                r.wall_us = r.cpu_us.map(|v| v / 4);
                r
            })
            .collect();
        let w = words(&row(c, o, "macos-v6-pnorm", false), &UNIT);
        assert!(
            w.details
                .iter()
                .any(|d| d.starts_with("uses several cores")),
            "{:?}",
            w.details
        );
        assert_eq!(w.short, "about as fast · parallel");
    }

    /// 15 runs of `base` × `ratio` instructions, spread ±`spread` (a
    /// fraction) evenly — at 15 runs against a steady C, the interval's
    /// ends are the ratio × (1 ∓ 0.4 × spread).
    fn counted(base: f64, ratio: f64, spread: f64) -> Vec<Run> {
        (0..15)
            .map(|i| Run {
                instructions: Some(
                    (base * ratio * (1.0 + spread * ((i as f64 + 0.5) / 15.0 - 0.5) * 2.0)) as u64,
                ),
                ..run(1e9)
            })
            .collect()
    }

    #[test]
    fn the_instruction_words_either_side_of_the_line() {
        let c = counted(4e9, 1.0, 0.0);
        let w = |ratio: f64, spread: f64| {
            instruction_words(&c, &counted(4e9, ratio, spread), false, &UNIT)
        };
        let close = "too close to the 1.5 % line to call";
        for (ratio, spread, want) in [
            (
                1.018,
                0.002,
                "1.8 % more instructions (1.7–1.9 %)".to_string(),
            ),
            (0.982, 0.002, "1.8 % fewer instructions (1.7–1.9 %)".into()),
            (
                1.015,
                0.012,
                format!("about 1.5 % more instructions — {close}"),
            ),
            (
                0.985,
                0.012,
                format!("about 1.5 % fewer instructions — {close}"),
            ),
            (
                1.0,
                0.004,
                "about the same instructions (within 1.5 %)".into(),
            ),
            // Either side of the 1.5 % line, nearly the same every run.
            (
                1.014,
                0.0,
                "about the same instructions (within 1.5 %)".into(),
            ),
            (1.016, 0.0, "1.6 % more instructions (1.6 %)".into()),
            (
                0.986,
                0.0,
                "about the same instructions (within 1.5 %)".into(),
            ),
            (0.984, 0.0, "1.6 % fewer instructions (1.6 %)".into()),
            // Just past the line: the end shows two decimals, off it.
            (1.01504, 0.0, "1.5 % more instructions (1.51 %)".into()),
            // Holding 0 and wide: can't tell.
            (1.0, 0.04, "instructions: can't tell".into()),
            // Clear of 0 but wide ([+0.5, +5.5] %): instructions have no
            // "probably" — can't tell.
            (1.03, 0.0607, "instructions: can't tell".into()),
        ] {
            assert_eq!(w(ratio, spread), want, "×{ratio} ±{spread}");
        }
    }

    #[test]
    fn the_start_up_note_needs_an_interval_ending_by_2_6e7() {
        // 15 runs a side: run i at base + (i/14 − ½) × width.
        let at_ins = |base: f64, width: f64| -> Vec<Option<f64>> {
            (0..15)
                .map(|i| Some(base + (i as f64 / 14.0 - 0.5) * width))
                .collect()
        };
        let runs = |v: &[Option<f64>]| -> Vec<Run> {
            v.iter()
                .map(|x| Run {
                    instructions: x.map(|x| x as u64),
                    ..run(1e9)
                })
                .collect()
        };
        let note = |c: &[Option<f64>], o: &[Option<f64>]| {
            instruction_words(&runs(c), &runs(o), true, &UNIT)
                .ends_with("(about Rust's fixed start-up)")
        };
        // A std unit at 1.04e7 ± 0.3e7 on a 4e9 C, and on a 1e9 C.
        for base in [4e9, 1e9] {
            let (c, o) = (at_ins(base, 6e6), at_ins(base + 1.04e7, 6e6));
            assert!(note(&c, &o), "a {base} C");
            // Never on the C alone, never on a no-std unit.
            assert!(!instruction_words(
                &runs(&c),
                &runs(&o),
                true,
                &Context {
                    side: Side::C,
                    ..UNIT
                }
            )
            .contains("start-up"));
            assert!(!instruction_words(&runs(&c), &runs(&o), false, &UNIT).contains("start-up"));
        }
        // 0.9 % real work on a 4e9 C: the interval holds 1.04e7 but runs
        // on to about 6.5e7 — real work, never the start-up.
        let (c, o) = (at_ins(4e9, 1e8), at_ins(4.036e9, 1e8));
        let d = stats::hodges_lehmann_linear(&c, &o).expect("values");
        assert!(d.lo <= STARTUP_INSTRUCTIONS && STARTUP_INSTRUCTIONS <= d.hi);
        assert!(d.hi > STARTUP_UPPER, "{}", d.hi);
        assert!(!note(&c, &o));
        // Either side of the upper end: a steady C, the Rust's 11th
        // smallest difference (the interval's top) at 2.59e7 and 2.61e7.
        let flat_c = at_ins(4e9, 0.0);
        let tops = |top: f64| -> Vec<Option<f64>> {
            let mut d = [
                1e6, 2e6, 3e6, 4e6, 5e6, 7e6, 9e6, 1.04e7, 1.5e7, 2e7, top, 3e7, 3.1e7, 3.2e7,
                3.3e7,
            ];
            d.sort_by(f64::total_cmp);
            d.iter().map(|x| Some(4e9 + x)).collect()
        };
        assert!(note(&flat_c, &tops(2.59e7)));
        assert!(!note(&flat_c, &tops(2.61e7)));
    }

    #[test]
    fn memory_never_gives_identical_code_a_direction() {
        let mem = |v: &[u64]| -> Vec<Run> {
            v.iter()
                .map(|m| Run {
                    memory: Some(*m),
                    ..run(1e9)
                })
                .collect()
        };
        let varied = "memory: can't tell — memory varied from run to run";
        let (lo, hi) = (12_400_000u64, 13_900_000u64);
        // The same allocating binary on both sides under load: its
        // footprint lands in one of two clusters, both sides from the
        // same mix. Only "about the same" or "varied" — never a direction
        // or any near-the-line words.
        let mut seen_varied = 0;
        for seed in 0..12u64 {
            for p in [0.3, 0.5, 0.7] {
                let mut rng = Rng(0xA076_1D64_78BD_642F ^ ((seed + 1) * 0x9E37_79B9));
                let mut draw = || -> Vec<u64> {
                    (0..15)
                        .map(|_| if rng.next() < p { hi } else { lo })
                        .collect()
                };
                let (c, o) = (draw(), draw());
                let got = memory_words(&mem(&c), &mem(&o)).expect("memory");
                for word in ["more", "less", "too close", "probably", "slower", "faster"] {
                    assert!(!got.contains(word), "seed {seed}, p {p}: {got}");
                }
                assert!(
                    got.starts_with("about the same memory (within ") || got == varied,
                    "seed {seed}, p {p}: {got}"
                );
                seen_varied += usize::from(got == varied);
            }
        }
        assert!(seen_varied > 0, "the varied words were never reached");
        // A two-cluster sample: one side mostly low, the other mostly high.
        let two = |highs: usize| -> Vec<u64> {
            (0..15).map(|i| if i < highs { hi } else { lo }).collect()
        };
        assert_eq!(
            memory_words(&mem(&two(5)), &mem(&two(10))).as_deref(),
            Some(varied)
        );
        // Stand-ins for the design's recorded windows: zopfli's clusters
        // near 12.7 and 14.7 MB (an interval one margin wide that holds
        // 0), and a pair at 12.9–14.2 against 13.9–14.9 MB (about [+4.0,
        // +8.7] % against a 7.7 % margin).
        let z = |highs: usize| -> Vec<u64> {
            (0..15)
                .map(|i| if i < highs { 14_700_000 } else { 12_700_000 })
                .collect()
        };
        assert_eq!(
            memory_words(&mem(&z(5)), &mem(&z(9))).as_deref(),
            Some(varied)
        );
        let spread = |from: f64, to: f64| -> Vec<u64> {
            (0..15)
                .map(|i| (from + (to - from) * i as f64 / 14.0) as u64)
                .collect()
        };
        assert_eq!(
            memory_words(&mem(&spread(12.9e6, 14.2e6)), &mem(&spread(13.9e6, 14.9e6))).as_deref(),
            Some(varied)
        );
        // The margin: max(5 %, min(1 MiB, 20 %)) of the C's median.
        let same = |m: u64, other: u64| memory_words(&mem(&[m; 15]), &mem(&[other; 15]));
        assert_eq!(
            same(lo, lo).as_deref(),
            Some("about the same memory (within 8.5 %)")
        );
        assert_eq!(
            same(1_000_000, 1_150_000).as_deref(),
            Some("about the same memory (within 20 %)")
        );
        assert_eq!(
            same(100_000_000, 104_000_000).as_deref(),
            Some("about the same memory (within 5 %)")
        );
        assert_eq!(
            same(100_000_000, 115_000_000).as_deref(),
            Some("uses about 15 % more memory (15 %)")
        );
        assert_eq!(
            same(100_000_000, 85_000_000).as_deref(),
            Some("uses about 15 % less memory (15 %)")
        );
    }

    #[test]
    fn a_short_run_is_named_by_both_legs_of_the_floor() {
        let short = "a short run: under 1e9 instructions and half a second of CPU on one side";
        // A memory-bound program at 2.6 s of CPU and 0.9e9 instructions is
        // measured in full: inside the line it reads about as fast, with
        // its memory line and no short-run words.
        let bound = |runs: Vec<Run>| -> Vec<Run> {
            runs.into_iter()
                .map(|r| Run {
                    instructions: Some(900_000_000),
                    p_instructions: Some(900_000_000),
                    ..r
                })
                .collect()
        };
        let full = row(
            bound(side(15, 8.32e9, 0.004)),
            bound(side(15, 8.32e9, 0.004)),
            "macos-v6-pnorm",
            false,
        );
        let w = words(&full, &UNIT);
        assert_eq!(w.answer, "about-as-fast", "{}", w.headline);
        assert!(w.details.iter().any(|d| d.starts_with("CPU about 2.60 s")));
        assert!(w
            .details
            .iter()
            .any(|d| d == "about the same memory (within 8.5 %)"));
        assert!(!w.details.iter().any(|d| d.contains("short run")));
        // Marked short: the short-run words, and the memory line only
        // over 4 MiB.
        let mut s = full.clone();
        s.short = Some(true);
        let w = words(&s, &UNIT);
        assert_eq!(w.answer, "cant-tell-short-run");
        assert!(w.details.iter().any(|d| d == short), "{:?}", w.details);
        assert!(w.details.iter().any(|d| d.contains("memory")));
        let small = |runs: &mut Vec<Run>| {
            for r in runs.iter_mut() {
                r.memory = Some(1_000_000);
            }
        };
        small(s.c.as_mut().expect("runs"));
        small(s.other.as_mut().expect("runs"));
        let w = words(&s, &UNIT);
        assert!(!w.details.iter().any(|d| d.contains("memory")));
        // The C alone's baseline, marked short (an older file's row).
        let mut b = full.clone();
        b.outcome = "baseline".into();
        b.other = None;
        b.platform_metrics = None;
        b.short = Some(true);
        let w = words(
            &b,
            &Context {
                side: Side::C,
                ..UNIT
            },
        );
        assert_eq!(
            w.details,
            [
                "15 runs",
                "a short run: under 1e9 instructions and half a second of CPU — use a bigger \
                 input"
            ]
        );
    }

    fn step1(c_cpu: u64, c_ins: u64, o_cpu: u64, o_ins: u64) -> Step1 {
        let r = |cpu: u64, ins: u64| Step1Run {
            instructions: Some(ins),
            cpu_us: Some(cpu),
            end: "exit 0".into(),
            stdout_bytes: 10,
            stderr_bytes: 0,
        };
        Step1 {
            c_first: r(c_cpu, c_ins),
            other: Some(r(o_cpu, o_ins)),
            c_second: r(c_cpu, c_ins),
        }
    }

    #[test]
    fn too_short_words_and_factors() {
        let mut r = row(Vec::new(), Vec::new(), "macos-v6-pnorm", false);
        r.outcome = "too-short".into();
        r.c = None;
        r.other = None;
        r.short = None;
        r.runs = None;
        r.platform_metrics = None;
        r.step1 = Some(step1(40_000, 140_000_000, 360_000, 1_260_000_000));
        let cx = Context {
            workload: "small-text",
            ..UNIT
        };
        let w = words(&r, &cx);
        assert_eq!(
            w.headline,
            "too short to time: the C ran 40 ms of CPU and the Rust 0.36 s on small-text — use an \
             input at least about 8× bigger (13× for half a second)"
        );
        assert_eq!(w.short, "too short · Rust 9× CPU");
        assert_eq!(w.rank.0, 5, "a gap ranks after slower");
        // Close to the floor: 1.1×, never 1×.
        r.step1 = Some(step1(480_000, 970_000_000, 490_000, 980_000_000));
        let w = words(&r, &cx);
        assert!(w.headline.contains("1.1×"), "{}", w.headline);
        assert_eq!(w.short, "too short to time");
        // The gap (build note 14) only when the Rust is slower by more
        // than 2× against both step-1 C runs, both sides at least 20 ms:
        // (the C's first and second CPU, the Rust's) → its short form.
        let mut gap = |a: u64, b: u64, o: u64| {
            let mut s = step1(a, 140_000_000, o, 1_260_000_000);
            s.c_second.cpu_us = Some(b);
            r.step1 = Some(s);
            let w = words(&r, &cx);
            (w.short, w.rank)
        };
        let none = ("too short to time".to_string(), (13, 0.0));
        // Start-up noise: a 3 ms C and a 9 ms Rust.
        assert_eq!(gap(3_000, 3_000, 9_000), none);
        // Either side of 20 ms.
        assert_eq!(gap(19_999, 19_999, 60_000), none);
        assert_eq!(
            gap(20_000, 20_000, 60_000),
            ("too short · Rust 3× CPU".to_string(), (5, 3.0))
        );
        // 20 ms is the faster C run's: 15 and 25 ms, the Rust at 100 ms.
        assert_eq!(gap(15_000, 25_000, 100_000), none);
        assert_eq!(gap(25_000, 15_000, 100_000), none);
        // More than 2× against both: 40 and 200 ms, the Rust at 360 ms is
        // 9× the faster run but under 2× the slower.
        assert_eq!(gap(40_000, 200_000, 360_000), none);
        assert_eq!(gap(200_000, 40_000, 360_000), none);
        // The Rust the slower side only: a C 9× the Rust is no gap.
        assert_eq!(gap(360_000, 360_000, 40_000), none);
    }

    #[test]
    fn short_forms_fit_26_columns_with_the_longest_numbers() {
        let rows = [
            row(
                side(15, 4e9, 0.004),
                side(15, 4.38e9, 0.05),
                "macos-v6-pnorm",
                false,
            ),
            row(
                side(15, 4e9, 0.004),
                side(15, 7.9e9, 0.004),
                "macos-v6-pnorm",
                false,
            ),
            row(
                side(15, 4e9, 0.004),
                side(15, 2.1e9, 0.004),
                "macos-v6-pnorm",
                false,
            ),
            row(
                side(15, 4e9, 0.3),
                side(15, 4e9, 0.3),
                "macos-v6-pnorm",
                false,
            ),
            row(
                side(31, 4e9, 0.3),
                side(31, 4e9, 0.3),
                "macos-v6-pnorm",
                false,
            ),
        ];
        for r in &rows {
            let w = words(r, &UNIT);
            assert!(
                w.short.chars().count() <= SHORT_WIDTH,
                "{:?} ({})",
                w.short,
                w.short.chars().count()
            );
        }
        for s in [
            "can't tell: slow cores",
            "short run: can't tell",
            "too short · Rust 99× CPU",
            "close call: ≈9.9 % slower",
            "probably slower ≈9.9 %",
            "no clear diff ±99 %",
            "C output too large",
        ] {
            assert!(s.chars().count() <= SHORT_WIDTH, "{s}");
        }
    }

    #[test]
    fn behaves_differently_is_named_by_its_end_first() {
        let mut r = row(Vec::new(), Vec::new(), "macos-v6-pnorm", false);
        r.outcome = "behaves-differently".into();
        r.c = None;
        r.other = None;
        r.short = None;
        r.runs = None;
        r.platform_metrics = None;
        let d = |stream: &str, other_end: &str, over: bool| Difference {
            stream: stream.into(),
            c_len: 2_100_000,
            other_len: 2_100_000,
            offset: 40_960,
            c_end: "exit 0".into(),
            other_end: other_end.into(),
            over_cap: over,
            kept: Vec::new(),
        };
        r.first_difference = Some(d("stdout", "signal 11", false));
        assert_eq!(
            words(&r, &UNIT).short,
            "Rust crashed",
            "a crash part-way reads as a crash"
        );
        r.first_difference = Some(d("stdout", "exit 1", false));
        assert_eq!(words(&r, &UNIT).short, "exits differently");
        r.first_difference = Some(d("stdout", "exit 0", true));
        assert_eq!(words(&r, &UNIT).short, "prints too much");
        r.first_difference = Some(d("stdout", "exit 0", false));
        let w = words(&r, &UNIT);
        assert_eq!(w.short, "prints differently");
        assert_eq!(
            w.headline,
            "with u001's Rust the program prints differently (stdout, byte 40 961) on big-text — \
             verify does not run this workload"
        );
    }

    #[test]
    fn set_up_words_rebuild_from_their_facts() {
        let s = |f: SetupFacts| Some(f);
        let words = |o: &str, f: Option<SetupFacts>| set_up_words(o, f.as_ref(), &UNIT);
        assert_eq!(
            words(
                "not-verified",
                s(SetupFacts {
                    reason: Some("accept-interrupted".into()),
                    attempt: Some("a-1234".into()),
                    ..SetupFacts::default()
                })
            ),
            "an Accept of a-1234 was interrupted — Re-check u001 (or run harness verify u001) to \
             finish or undo it; Measure does not"
        );
        assert_eq!(
            words(
                "does-not-link",
                s(SetupFacts {
                    cause: Some("no-std".into()),
                    units: Some(vec!["u003".into()]),
                    ..SetupFacts::default()
                })
            ),
            "u003 uses no std — it cannot be linked beside units that use std"
        );
        assert!(words(
            "does-not-link",
            s(SetupFacts {
                cause: Some("lto".into()),
                units: Some(vec!["u002".into()]),
                ..SetupFacts::default()
            })
        )
        .ends_with("set lto = false in its Cargo.toml and run harness verify u002"));
        // On a mapped tool every command named carries its `--tool`.
        let on_tool = Context {
            tool: Some("t-lzg"),
            ..UNIT
        };
        let lto = SetupFacts {
            cause: Some("lto".into()),
            units: Some(vec!["u002".into()]),
            ..SetupFacts::default()
        };
        assert!(set_up_words("does-not-link", Some(&lto), &on_tool)
            .ends_with("run harness verify u002 --tool t-lzg"));
        let interrupted = SetupFacts {
            reason: Some("accept-interrupted".into()),
            attempt: Some("a-1".into()),
            ..SetupFacts::default()
        };
        assert!(set_up_words("not-verified", Some(&interrupted), &on_tool)
            .contains("(or run harness verify u001 --tool t-lzg)"));
        // A run's log is named by the tool's own path; the folder form's
        // stays under migration/.
        let logged = SetupFacts {
            log: Some("run-1.log".into()),
            ..SetupFacts::default()
        };
        assert_eq!(
            set_up_words("crate-does-not-build", Some(&logged), &on_tool),
            "u001's crate does not build — see migration/tools/t-lzg/build/perf-logs/run-1.log"
        );
        assert_eq!(
            set_up_words("crate-does-not-build", Some(&logged), &UNIT),
            "u001's crate does not build — see migration/build/perf-logs/run-1.log"
        );
        let mixed = words(
            "mixed-panic",
            s(SetupFacts {
                runtimes: Some(vec![
                    super::super::results::UnitRuntime {
                        id: "u001".into(),
                        runtime: "unwind".into(),
                    },
                    super::super::results::UnitRuntime {
                        id: "u002".into(),
                        runtime: "abort".into(),
                    },
                    super::super::results::UnitRuntime {
                        id: "u003".into(),
                        runtime: "none".into(),
                    },
                ]),
                ..SetupFacts::default()
            }),
        );
        assert!(mixed.starts_with("u001 unwinds; u002 aborts — "), "{mixed}");
        assert!(
            mixed.ends_with("to u001's Cargo.toml, then run harness verify u001"),
            "{mixed}"
        );
        assert_eq!(
            words(
                "input-unusable",
                s(SetupFacts {
                    input: Some("too-large".into()),
                    ..SetupFacts::default()
                })
            ),
            "bench/big.txt is over 64 MiB — use a smaller input"
        );
    }

    #[test]
    fn every_outcome_answers_from_the_closed_set() {
        let base = row(
            side(15, 1e9, 0.01),
            side(15, 1.05e9, 0.01),
            "macos-v6-cycles",
            false,
        );
        for o in super::super::results::OUTCOMES {
            let mut r = base.clone();
            r.outcome = (*o).into();
            if *o == "baseline" {
                r.other = None;
            }
            for cx in [
                UNIT,
                Context {
                    side: Side::C,
                    ..UNIT
                },
            ] {
                let w = words(&r, &cx);
                assert!(ANSWERS.contains(&w.answer), "{o}: {}", w.answer);
            }
        }
    }

    #[test]
    fn odd_and_forged_numbers_never_panic() {
        // Every metric over runs a real record can hold (a V4 record with
        // no P fields, p_instructions = 0, a program that backgrounds
        // itself part-way) and ones only a forged file can (a stored 0,
        // every number at its largest): words, never a panic.
        let base = side(15, 4e9, 0.01);
        let map = |f: &dyn Fn(usize, &mut Run)| -> Vec<Run> {
            base.iter()
                .cloned()
                .enumerate()
                .map(|(i, mut r)| {
                    f(i, &mut r);
                    r
                })
                .collect()
        };
        let max = u64::MAX;
        let sides: Vec<(&str, Vec<Run>)> = vec![
            (
                "V4, no P fields",
                map(&|_, r| {
                    r.p_cycles = None;
                    r.p_instructions = None;
                }),
            ),
            ("p_instructions 0", map(&|_, r| r.p_instructions = Some(0))),
            (
                "backgrounds itself",
                map(&|i, r| {
                    if i >= 5 {
                        r.p_cycles = r.cycles.map(|v| v / 50);
                        r.p_instructions = r.instructions.map(|v| v / 50);
                    }
                }),
            ),
            (
                "a stored 0",
                map(&|_, r| {
                    *r = Run {
                        instructions: Some(0),
                        cycles: Some(0),
                        cpu_us: Some(0),
                        wall_us: Some(0),
                        memory: Some(0),
                        p_instructions: Some(0),
                        p_cycles: Some(0),
                        load: Some(0),
                        ..r.clone()
                    }
                }),
            ),
            (
                "the largest",
                map(&|_, r| {
                    *r = Run {
                        instructions: Some(max),
                        cycles: Some(max),
                        cpu_us: Some(max),
                        wall_us: Some(max),
                        memory: Some(max),
                        p_instructions: Some(max),
                        p_cycles: Some(max),
                        load: Some(u32::MAX),
                        ..r.clone()
                    }
                }),
            ),
        ];
        for (name, odd) in &sides {
            for platform in [
                Platform::MacV6,
                Platform::MacV4,
                Platform::Linux,
                Platform::LinuxHybrid,
            ] {
                for two_kinds in [true, false] {
                    let _ = choose_metric(&base, odd, platform, two_kinds);
                    let _ = choose_metric(odd, odd, platform, two_kinds);
                }
            }
            for metric in super::super::results::PLATFORM_METRICS {
                for (c, o) in [(&base, odd), (odd, &base), (odd, odd)] {
                    for short in [false, true] {
                        let w = words(&row(c.clone(), o.clone(), metric, short), &UNIT);
                        assert!(ANSWERS.contains(&w.answer), "{name}, {metric}");
                    }
                }
            }
            let mut b = row(odd.clone(), Vec::new(), "macos-v6-pnorm", false);
            b.outcome = "baseline".into();
            b.other = None;
            let cx = Context {
                side: Side::C,
                ..UNIT
            };
            assert_eq!(words(&b, &cx).answer, "baseline", "{name}");
        }
        // A forged step 1, difference, set-up index and failed run.
        let mut r = row(Vec::new(), Vec::new(), "macos-v6-pnorm", false);
        r.c = None;
        r.other = None;
        r.short = None;
        r.runs = None;
        r.platform_metrics = None;
        for (c, o) in [(max, max), (max / 2 + 1, max), (0, 0), (20_000, max)] {
            let mut t = r.clone();
            t.outcome = "too-short".into();
            t.step1 = Some(step1(c, c, o, o));
            assert_eq!(words(&t, &UNIT).answer, "too-short");
        }
        let d = Difference {
            stream: "stdout".into(),
            c_len: max,
            other_len: max,
            offset: max,
            c_end: "exit 0".into(),
            other_end: "exit 0".into(),
            over_cap: false,
            kept: Vec::new(),
        };
        assert_eq!(
            difference_words(&d),
            "prints differently (stdout, byte 18 446 744 073 709 551 615)"
        );
        let mut t = r.clone();
        t.outcome = "behaves-differently".into();
        t.first_difference = Some(d.clone());
        t.found_before = Some(d);
        assert_eq!(words(&t, &UNIT).answer, "behaves-differently");
        let facts = SetupFacts {
            index: Some(u32::MAX),
            ..SetupFacts::default()
        };
        assert_eq!(
            set_up_words("replaces-mismatch", Some(&facts), &UNIT),
            "u001's replaces entry 4294967295 names no top-level C file of the program — \
             Re-check it"
        );
        let mut t = r;
        t.outcome = "run-failed: exit".into();
        t.failed_run = Some(super::super::results::FailedRun {
            side: "other".into(),
            index: u32::MAX,
            end: "exit 1".into(),
        });
        assert_eq!(words(&t, &UNIT).answer, "run-failed-exit");
    }

    #[test]
    fn the_worst_order_is_the_designs() {
        let r = |rank: (u8, f64)| RowWords {
            headline: String::new(),
            details: Vec::new(),
            short: String::new(),
            rank,
            answer: "measured",
            shift: None,
            offers_more_runs: false,
            numbers: Vec::new(),
            wide: String::new(),
            busy: None,
        };
        let base = row(Vec::new(), Vec::new(), "macos-v6-pnorm", false);
        let of = |outcome: &str| {
            let mut x = base.clone();
            x.outcome = outcome.into();
            words(&x, &UNIT).rank
        };
        let t = |a: Answer| time_short(a, None, false).1;
        let order = [
            (1, 4.0), // Rust crashed
            (1, 3.0), // exits differently
            (1, 2.0), // prints too much
            (1, 1.0), // prints differently
            of("stopped-by-sigkill"),
            of("run-failed: exit"),
            t(Answer::Slower),
            (5, 3.0), // too short with a CPU gap
            t(Answer::Probably { slower: true }),
            t(Answer::CloseCall { slower: true }),
            of("could-not-start"),
            of("crate-does-not-build"),
            t(Answer::SlowCores),
            t(Answer::TooFew),
            t(Answer::CantTellEstimate),
            t(Answer::NoClearDifference),
            t(Answer::ShortRun),
            (13, 0.0), // too short
            t(Answer::AboutAsFast),
            t(Answer::CloseCall { slower: false }),
            t(Answer::Probably { slower: false }),
            t(Answer::Faster),
        ];
        for pair in order.windows(2) {
            assert_eq!(
                worst_first(&r(pair[0]), &r(pair[1])),
                std::cmp::Ordering::Less,
                "{:?} before {:?}",
                pair[0],
                pair[1]
            );
        }
        // Within a kind, the worse row first: the bigger slowdown, and the
        // smaller gain — never the fastest row first among faster ones.
        let shift = |p: f64| {
            let d = (1.0 + p / 100.0).ln();
            Shift {
                estimate: d,
                lo: d,
                hi: d,
                m: 15,
                n: 15,
            }
        };
        let k = |a: Answer, p: f64| r(time_short(a, Some(&shift(p)), false).1);
        for (a, worse, better) in [
            (Answer::Slower, 20.0, 5.0),
            (Answer::Faster, -5.0, -20.0),
            (Answer::Probably { slower: false }, -2.0, -8.0),
            (Answer::CloseCall { slower: false }, -0.5, -1.5),
            (Answer::Probably { slower: true }, 8.0, 2.0),
            (Answer::CloseCall { slower: true }, 1.5, 0.5),
        ] {
            assert_eq!(
                worst_first(&k(a, worse), &k(a, better)),
                std::cmp::Ordering::Less,
                "{a:?}: {worse} % before {better} %"
            );
        }
        // Through the words: a unit 5 % faster before one 20 % faster.
        let five = words(
            &row(flat(15), at(1e9, &[-5.0; 15]), "macos-v6-cycles", false),
            &UNIT,
        );
        let twenty = words(
            &row(flat(15), at(1e9, &[-20.0; 15]), "macos-v6-cycles", false),
            &UNIT,
        );
        assert_eq!((five.answer, twenty.answer), ("faster", "faster"));
        let mut both = [twenty, five];
        both.sort_by(worst_first);
        assert_eq!(both[0].short, "faster 5.0 % (5.0 %)");
    }

    #[test]
    fn the_cli_lines_wrap_at_80_with_a_hanging_indent() {
        let r = row(
            side(15, 4e9, 0.004),
            side(15, 4.25e9, 0.004),
            "macos-v6-pnorm",
            false,
        );
        let w = words(&r, &UNIT);
        let lines = cli_lines("u001-katajainen", "big-text", &w);
        assert!(
            lines[0].starts_with("perf: u001-katajainen on big-text — slower by 6.2 % ("),
            "{lines:?}"
        );
        for l in &lines {
            assert!(l.chars().count() <= CLI_WIDTH, "{l:?}");
        }
        for l in &lines[1..] {
            assert!(l.starts_with("      "), "{l:?}");
        }
    }

    /// "The C crashes" quotes the run that crashed: when only the second
    /// step-1 run did, its signal — never the first run's normal end.
    #[test]
    fn the_c_crash_quotes_the_run_that_crashed() {
        let step = |end: &str| Step1Run {
            instructions: None,
            cpu_us: None,
            end: end.into(),
            stdout_bytes: 0,
            stderr_bytes: 0,
        };
        let mut r = row(Vec::new(), Vec::new(), "macos-v6-pnorm", false);
        r.outcome = "c-crashed".into();
        r.c = None;
        r.other = None;
        r.short = None;
        r.runs = None;
        r.platform_metrics = None;
        r.step1 = Some(Step1 {
            c_first: step("exit 0"),
            other: None,
            c_second: step("signal 11"),
        });
        let cx = Context {
            side: Side::C,
            workload: "big-text",
            input: None,
            tool: None,
        };
        assert_eq!(
            words(&r, &cx).headline,
            "the C crashes on big-text (signal 11)"
        );
        r.step1 = Some(Step1 {
            c_first: step("signal 6"),
            other: None,
            c_second: step("signal 11"),
        });
        assert_eq!(
            words(&r, &cx).headline,
            "the C crashes on big-text (signal 6)"
        );
    }

    /// lz4's rows (2026-11-29): the C at 2.32 s of CPU on every run, with
    /// 6.93 MB when memory was measured; the other side `percents` of it,
    /// with `memory` bytes (`None`: neither side's memory measured).
    fn lz4_row(percents: &[f64], memory: Option<u64>) -> Row {
        let base = 2.32e6 * 3_200.0;
        let with = |runs: Vec<Run>, m: Option<u64>| -> Vec<Run> {
            runs.into_iter().map(|r| Run { memory: m, ..r }).collect()
        };
        row(
            with(at(base, &[0.0; 15]), memory.map(|_| 6_930_000)),
            with(at(base, percents), memory),
            "macos-v6-cycles",
            false,
        )
    }

    #[test]
    fn a_measured_row_shows_its_own_numbers_then_its_answer() {
        // Slower: the Rust's own CPU time and memory, then the short form.
        let slower = words(
            &lz4_row(&known(15, 34.0, 35.0, 36.0), Some(7_100_000)),
            &UNIT,
        );
        // The C's own time from the runs interleaved with this row's
        // follows the Rust's (fix 1 of the newcomer walk).
        assert_eq!(slower.numbers, ["CPU 3.13 s", "against 2.32 s", "7.10 MB"]);
        assert_eq!(slower.wide, "slower 35 % (34–36 %)");
        assert_eq!(
            slower.line(80),
            "CPU 3.13 s against 2.32 s · 7.10 MB · slower 35 % (34–36 %)"
        );
        // Too narrow: the memory goes first, then `against …`, then the CPU
        // time, then the interval — never the answer.
        assert_eq!(
            slower.line(50),
            "CPU 3.13 s against 2.32 s · slower 35 % (34–36 %)"
        );
        assert_eq!(slower.line(40), "CPU 3.13 s · slower 35 % (34–36 %)");
        assert_eq!(slower.line(30), "slower 35 % (34–36 %)");
        assert_eq!(slower.line(15), "slower 35 %");
        assert_eq!(slower.line(5), "slower 35 % (34–36 %)");
        // About as fast: the small difference inside its words.
        let same = words(
            &lz4_row(&known(15, -1.0, -0.4, 1.0), Some(6_930_000)),
            &UNIT,
        );
        assert_eq!(same.answer, "about-as-fast");
        assert_eq!(same.short, "about as fast");
        assert_eq!(
            same.line(80),
            "CPU 2.31 s against 2.32 s · 6.93 MB · about as fast (0.4 % less time)"
        );
        // The wide answer alone too wide: the short form, still the answer.
        assert_eq!(same.line(20), "about as fast");
        let more = words(&lz4_row(&known(15, -1.0, 0.4, 1.0), Some(6_930_000)), &UNIT);
        assert_eq!(more.wide, "about as fast (0.4 % more time)");
        // Can't tell, without memory: the CPU time alone, as the C row.
        let unsure = words(&lz4_row(&known(15, -2.1, 0.3, 2.2), None), &UNIT);
        assert_eq!(unsure.answer, "cant-tell-estimate");
        assert_eq!(unsure.numbers, ["CPU 2.33 s", "against 2.32 s"]);
        assert_eq!(
            unsure.line(80),
            "CPU 2.33 s against 2.32 s · can't tell: ±2.2 %"
        );
        // Faster, with its existing answer words.
        let faster = words(
            &lz4_row(&known(15, -14.0, -12.0, -10.0), Some(6_930_000)),
            &UNIT,
        );
        assert_eq!(
            faster.line(80),
            "CPU 2.04 s against 2.32 s · 6.93 MB · faster 12 % (10–14 %)"
        );
        // A row that is not a measured one keeps today's words alone.
        let mut r = lz4_row(&known(15, 34.0, 35.0, 36.0), None);
        r.outcome = "behaves-differently".into();
        let w = words(&r, &UNIT);
        assert!(w.numbers.is_empty());
        assert_eq!(w.line(80), w.short);
        let mut c = lz4_row(&[0.0; 15], Some(1));
        c.outcome = "baseline".into();
        let w = words(
            &c,
            &Context {
                side: Side::C,
                ..UNIT
            },
        );
        assert!(w.numbers.is_empty());
        assert_eq!(w.line(80), "CPU 2.32 s · 6.93 MB");
    }

    #[test]
    fn the_full_words_give_both_times() {
        let same = words(
            &lz4_row(&known(15, -1.0, -0.4, 1.0), Some(6_930_000)),
            &UNIT,
        );
        assert_eq!(
            same.headline,
            "about as fast as the C (within 2 %): CPU 2.31 s against 2.32 s, 0.4 % less time"
        );
        // Still recognised by its opening words.
        assert!(same
            .headline
            .starts_with("about as fast as the C (within 2 %)"));
        let slower = words(
            &lz4_row(&known(15, 34.0, 35.0, 36.0), Some(7_100_000)),
            &UNIT,
        );
        assert_eq!(
            slower.headline,
            "slower by 35 % (34–36 %): CPU 3.13 s against 2.32 s"
        );
        let faster = words(&lz4_row(&known(15, -14.0, -12.0, -10.0), None), &UNIT);
        assert_eq!(
            faster.headline,
            "faster: takes 12 % less time (10–14 %): CPU 2.04 s against 2.32 s"
        );
        // No difference: an estimate that rounds to 0.0, either way.
        let none = words(&lz4_row(&known(15, -1.0, 0.0, 1.0), None), &UNIT);
        assert_eq!(none.wide, "about as fast (no difference)");
        assert_eq!(
            none.headline,
            "about as fast as the C (within 2 %): CPU 2.32 s against 2.32 s, no difference"
        );
        assert_eq!(small_difference(0.04), "no difference");
        assert_eq!(small_difference(-0.04), "no difference");
        assert_eq!(small_difference(-0.06), "0.1 % less time");
        assert_eq!(small_difference(1.96), "2.0 % more time");
        // Without CPU times the sentence keeps its small difference inside
        // "about as fast", and the row has no numbers.
        let mut r = lz4_row(&known(15, -1.0, -0.4, 1.0), None);
        for run in r.other.iter_mut().flatten() {
            run.cpu_us = None;
        }
        let w = words(&r, &UNIT);
        assert_eq!(
            w.headline,
            "about as fast as the C (within 2 %): 0.4 % less time"
        );
        assert!(w.numbers.is_empty());
        assert_eq!(w.line(80), "about as fast (0.4 % less time)");
    }

    /// One run of the C alone as the M3 measured it: 26.1 billion
    /// instructions, `share` of them on the fast cores, `cpu` seconds at
    /// `cpu / wall` = `ratio`, the load in hundredths.
    fn m3_run(cpu: f64, share: f64, load: Option<u32>, ratio: f64) -> Run {
        let ins: u64 = 26_100_000_000;
        let cycles = (cpu * 4.05e9) as u64;
        Run {
            instructions: Some(ins),
            p_instructions: Some((ins as f64 * share) as u64),
            cycles: Some(cycles),
            p_cycles: Some((cycles as f64 * share) as u64),
            cpu_us: Some((cpu * 1e6).round() as u64),
            wall_us: Some((cpu * 1e6 / ratio).round() as u64),
            memory: Some(7_000_000),
            load,
            end: "exit 0".into(),
            ..Run::default()
        }
    }

    /// The C alone's row of these runs on a computer of `fast_cores`, two
    /// kinds or one.
    fn c_alone_row(runs: Vec<Run>, two_kinds: bool, fast_cores: u32) -> Row {
        let mut r = row(runs, Vec::new(), "macos-v6-pnorm", false);
        r.outcome = "baseline".into();
        r.other = None;
        r.inputs.computer.two_kinds = two_kinds;
        r.inputs.computer.fast_cores = fast_cores;
        r
    }

    const C_SIDE: Context = Context {
        side: Side::C,
        ..UNIT
    };

    /// The M3's two measurements of the same C on the same workload (4
    /// fast cores, 4 slow): quiet, load 4.1–5.4 and a median of 99.8 % of
    /// the work on the fast cores; busy, load 15–21 and 82 % — with the
    /// load recorded or not.
    fn m3_rows(load: bool) -> (Row, Row) {
        let l = |v: u32| load.then_some(v);
        let quiet_cpu = [
            2.28, 2.29, 2.30, 2.31, 2.31, 2.32, 2.32, 2.33, 2.34, 2.36, 2.40, 2.45, 2.50, 2.58,
            2.63,
        ];
        let quiet_share = [
            0.94, 0.99, 0.995, 0.996, 0.997, 0.997, 0.998, 0.998, 0.998, 0.999, 0.999, 1.0, 1.0,
            1.0, 1.0,
        ];
        let quiet_load = [
            409, 420, 430, 440, 450, 460, 470, 480, 490, 500, 505, 510, 520, 530, 537,
        ];
        let busy_cpu = [
            2.99, 3.10, 3.25, 3.40, 3.50, 3.60, 3.65, 3.68, 3.75, 3.85, 3.95, 4.00, 4.10, 4.20,
            4.23,
        ];
        let busy_share = [
            0.62, 0.70, 0.74, 0.76, 0.78, 0.80, 0.81, 0.82, 0.84, 0.86, 0.88, 0.90, 0.93, 0.96,
            0.99,
        ];
        let busy_load = [
            1516, 1600, 1650, 1700, 1720, 1750, 1780, 1800, 1820, 1850, 1900, 1950, 2000, 2050,
            2091,
        ];
        let quiet = (0..15)
            .map(|i| m3_run(quiet_cpu[i], quiet_share[i], l(quiet_load[i]), 0.99))
            .collect();
        // The runs in the reverse order of their shares: the median is the
        // values', not the order's.
        let busy = (0..15)
            .map(|i| m3_run(busy_cpu[i], busy_share[14 - i], l(busy_load[i]), 0.85))
            .collect();
        (c_alone_row(quiet, true, 4), c_alone_row(busy, true, 4))
    }

    #[test]
    fn the_cs_row_measured_on_a_busy_computer_says_so_and_a_quiet_one_does_not() {
        let (quiet, busy) = m3_rows(true);
        let q = words(&quiet, &C_SIDE);
        assert_eq!(q.busy, None);
        assert_eq!(q.short, "CPU 2.33 s · 7.00 MB");
        assert_eq!(q.line(80), "CPU 2.33 s · 7.00 MB");
        assert_eq!(q.details, ["15 runs"]);
        assert_eq!(q.answer, "baseline");
        let b = words(&busy, &C_SIDE);
        let sentence =
            "measured while the computer was busy (load about 18 on 4 fast cores, about \
                        18 % of the work on the slower cores): on a quiet computer this time is \
                        lower — measure the C again when it is quiet";
        assert_eq!(b.busy.as_deref(), Some(sentence));
        assert_eq!(b.details, [sentence, "15 runs"]);
        assert_eq!(
            b.headline,
            "CPU about 3.68 s here today (varies with load) · 7.00 MB · 2.61e10 instructions"
        );
        assert_eq!(b.answer, "baseline", "the MCP's closed set is unchanged");
        assert_eq!(b.rank, q.rank);
        // Every form keeps the mark: wide, then the narrow form gives up the
        // memory for it.
        assert_eq!(
            b.line(80),
            "CPU 3.68 s · 7.00 MB · measured on a busy computer"
        );
        assert_eq!(b.short, "CPU 3.68 s · busy computer");
        assert!(b.short.chars().count() <= SHORT_WIDTH);
        for width in [49, 30, 26, 10] {
            assert_eq!(b.line(width), b.short, "{width}");
        }
        // The CLI prints the sentence under the row.
        let lines = cli_lines("the C", "hc12-big", &b).join("\n");
        assert!(
            lines.contains("measured while the computer was busy"),
            "{lines}"
        );
        // Without the load recorded: the share alone says it.
        let (quiet, busy) = m3_rows(false);
        assert_eq!(words(&quiet, &C_SIDE).busy, None);
        assert_eq!(
            words(&busy, &C_SIDE).busy.as_deref(),
            Some(
                "measured while the computer was busy (about 18 % of the work on the slower \
                 cores): on a quiet computer this time is lower — measure the C again when it is \
                 quiet"
            )
        );
        // No fast-core counts on a two-kinds computer: not busy, whatever
        // the load.
        let (_, mut busy) = m3_rows(true);
        for r in busy.c.iter_mut().flatten() {
            r.p_instructions = None;
        }
        assert_eq!(words(&busy, &C_SIDE).busy, None);
        // At the line: a median of exactly 95 % on the fast cores is quiet,
        // just under it busy.
        let at = |share: f64| {
            let runs = (0..15)
                .map(|_| m3_run(2.5, share, Some(500), 0.99))
                .collect();
            words(&c_alone_row(runs, true, 4), &C_SIDE).busy
        };
        assert_eq!(at(0.951), None);
        assert!(at(0.949).is_some());
        // Only the C alone's row: a measured row never carries the mark.
        let (_, mut measured) = m3_rows(true);
        measured.outcome = "measured".into();
        measured.other = measured.c.clone();
        assert_eq!(words(&measured, &UNIT).busy, None);
    }

    #[test]
    fn on_one_kind_of_core_the_load_past_the_programs_own_threads_decides() {
        // Eight cores of one kind; every run at `load` hundredths with
        // `threads` the CPU time over the clock time.
        let w = |load: Option<u32>, threads: f64| {
            let runs = (0..15).map(|_| m3_run(2.5, 1.0, load, threads)).collect();
            words(&c_alone_row(runs, false, 8), &C_SIDE).busy
        };
        assert_eq!(
            w(Some(1800), 0.9).as_deref(),
            Some(
                "measured while the computer was busy (load about 18 on 8 cores): on a quiet \
                 computer this time is lower — measure the C again when it is quiet"
            )
        );
        // One thread: 9 − 1 is 8, busy; 8.99 − 1 is not.
        assert!(w(Some(900), 1.0).is_some());
        assert_eq!(w(Some(899), 1.0), None);
        // Two threads of its own: 10 − 2 is 8, busy; 9.5 − 2 is not.
        assert!(w(Some(1000), 2.0).is_some());
        assert_eq!(w(Some(950), 2.0), None);
        // A quiet machine, and no load recorded: not busy.
        assert_eq!(w(Some(480), 1.0), None);
        assert_eq!(w(None, 1.0), None);
        // No core count: never guessed.
        let runs = (0..15).map(|_| m3_run(2.5, 1.0, Some(5000), 1.0)).collect();
        assert_eq!(words(&c_alone_row(runs, false, 0), &C_SIDE).busy, None);
    }

    #[test]
    fn busy_now_is_the_load_at_the_cores() {
        assert!(busy_now(Some(8.0), 8));
        assert!(!busy_now(Some(7.99), 8));
        assert!(busy_now(Some(18.2), 8));
        assert!(!busy_now(None, 8));
        assert!(!busy_now(Some(5.0), 0));
        assert_eq!(busy_now_words(Some(7.9), 8), None);
        assert_eq!(busy_now_message(None, 8), None);
        assert_eq!(
            busy_now_words(Some(18.2), 8).as_deref(),
            Some(
                "The computer is busy now, or was until a moment ago (load about 18 on 8 cores): \
                 times measured now will read high. Wait until it is quiet, or measure anyway."
            )
        );
        assert_eq!(
            busy_now_message(Some(8.0), 8).as_deref(),
            Some(
                "The computer is busy now, or was until a moment ago (load about 8 on 8 cores): \
                 times measured now will read high — cancel and measure when it is quiet, or let \
                 it run"
            )
        );
    }
}
