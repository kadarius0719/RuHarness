//! The speed budget (docs/SPEED-BUDGET-DESIGN.md §2, §3): how much slower
//! than the C the person lets the Rust be, and the pieces they accepted as
//! they are — `perf/budget.toml`, written only by the harness — and the one
//! judging function every surface (the command line, the chat's read, the
//! cockpit) turns into the same words.
//!
//! The file is no input of any row: changing it makes no measurement out of
//! date. No file is the normal state: no budget, nothing accepted.

use super::results::Row;
use super::stats::Shift;
use super::words::{self, TimeIntervals, TIME_MARGIN};
use crate::error::Error;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file's name, beside `workloads.toml` in the tool's `perf/`.
pub const BUDGET_FILE: &str = "budget.toml";
/// The file's `schema_version`.
pub const BUDGET_SCHEMA_VERSION: i64 = 1;
/// The most bytes the reader takes.
pub const MAX_BUDGET_BYTES: u64 = 256 * 1024;
/// The smallest budget, in percent: the time margin under which Speed
/// already reads the Rust as about as fast as the C.
pub const MIN_BUDGET_PERCENT: u32 = TIME_MARGIN as u32;
/// The largest budget, in percent (11× as slow as the C).
pub const MAX_BUDGET_PERCENT: u32 = 1000;
/// The largest percent an accepted workload may hold.
pub const MAX_ACCEPTED_PERCENT: u32 = 100_000;
/// The longest unit id the file holds.
pub const MAX_UNIT_ID_BYTES: usize = 128;
/// How the words say that no piece is slower alone: the program's
/// difference is in how the pieces work together (also the cockpit's words
/// for a difference no piece shows alone).
pub const TOGETHER: &str = "it is how they work together";

/// `perf/budget.toml` in the ledger's `perf/` folder.
pub fn budget_path(perf_dir: &Path) -> PathBuf {
    perf_dir.join(BUDGET_FILE)
}

/// The file: the budget, and the pieces accepted as they are.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Budget {
    /// How much slower than the C the Rust may be, in whole percent
    /// ([`MIN_BUDGET_PERCENT`] to [`MAX_BUDGET_PERCENT`]); `None`: no budget.
    pub percent: Option<u32>,
    /// One entry per accepted unit, in unit order.
    pub accepted: Vec<Accepted>,
}

impl Budget {
    /// The entry of `unit`, when it is accepted.
    pub fn accepted(&self, unit: &str) -> Option<&Accepted> {
        self.accepted.iter().find(|a| a.unit == unit)
    }

    /// Nothing set and nothing accepted: the file need not exist.
    pub fn is_empty(&self) -> bool {
        self.percent.is_none() && self.accepted.is_empty()
    }

    /// Record `entry`, replacing the unit's earlier one; units kept in id
    /// order.
    pub fn accept(&mut self, entry: Accepted) {
        self.accepted.retain(|a| a.unit != entry.unit);
        self.accepted.push(entry);
        self.accepted.sort_by(|a, b| a.unit.cmp(&b.unit));
    }

    /// Remove `unit`'s entry; `false` when it had none.
    pub fn unaccept(&mut self, unit: &str) -> bool {
        let before = self.accepted.len();
        self.accepted.retain(|a| a.unit != unit);
        self.accepted.len() != before
    }
}

/// A piece accepted as it is, with the figures of the day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    /// The unit's id.
    pub unit: String,
    /// The digest of its Rust as its rows record it (`inputs.crates[].digest`).
    pub crate_digest: String,
    /// The day it was accepted, `YYYY-MM-DD` (UTC).
    pub on: String,
    /// Per workload id, the whole percent accepted (the high end of its
    /// interval that day, rounded up, at least 2).
    pub high: BTreeMap<String, u32>,
}

/// Check a budget asked for: a whole percent from [`MIN_BUDGET_PERCENT`]
/// to [`MAX_BUDGET_PERCENT`]; the refusal says why.
pub fn check_percent(n: i64) -> Result<u32, String> {
    if n < MIN_BUDGET_PERCENT as i64 {
        return Err(format!(
            "the smallest budget is {MIN_BUDGET_PERCENT} %: under that, Speed already reads the \
             Rust as about as fast as the C"
        ));
    }
    if n > MAX_BUDGET_PERCENT as i64 {
        return Err(format!(
            "the largest budget is {MAX_BUDGET_PERCENT} % ({} as slow as the C)",
            ratio_words(MAX_BUDGET_PERCENT as f64)
        ));
    }
    Ok(n as u32)
}

/// Why the file could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// A broken rule, in a plain sentence.
    Rule(String),
    /// A newer `schema_version`.
    TooNew(u64),
}

/// Read `perf/budget.toml`: `Ok(None)` when there is none. A link, a file
/// over [`MAX_BUDGET_BYTES`], or a broken rule is refused with a sentence
/// that names the file; a newer `schema_version` asks for a newer harness.
pub fn read_budget(path: &Path) -> Result<Option<Budget>, Error> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(path, e)),
        Ok(_) => {}
    }
    let bytes = crate::ledger::read_regular(path, MAX_BUDGET_BYTES)?;
    let refused = |why: String| {
        Error::Invariant(format!(
            "{}: {why} — the harness writes this file: remove it to start again (the budget and \
             the accepted pieces go with it)",
            path.display()
        ))
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| refused("not UTF-8 text".into()))?;
    match parse(text) {
        Ok(b) => Ok(Some(b)),
        Err(ParseError::Rule(why)) => Err(refused(why)),
        Err(ParseError::TooNew(found)) => Err(Error::SchemaTooNew {
            path: path.to_path_buf(),
            found,
            supported: BUDGET_SCHEMA_VERSION as u64,
        }),
    }
}

fn rule(why: impl Into<String>) -> ParseError {
    ParseError::Rule(why.into())
}

/// Validate the text of a budget file (see [`read_budget`]).
pub fn parse(text: &str) -> Result<Budget, ParseError> {
    let doc: toml::Table = text.parse().map_err(|e: toml::de::Error| {
        rule(format!(
            "not valid TOML: {}",
            crate::features::one_line(e.message())
        ))
    })?;
    let version = doc.get("schema_version");
    if let Some(n) = version.and_then(toml::Value::as_integer) {
        if n > BUDGET_SCHEMA_VERSION {
            return Err(ParseError::TooNew(n as u64));
        }
    }
    for key in doc.keys() {
        if !matches!(key.as_str(), "schema_version" | "percent" | "accepted") {
            return Err(rule(format!(
                "unknown key {key:?} (the keys are schema_version, percent and [[accepted]])"
            )));
        }
    }
    match version {
        None => return Err(rule("`schema_version = 1` is missing")),
        Some(v) if v.as_integer() == Some(BUDGET_SCHEMA_VERSION) => {}
        Some(_) => return Err(rule("schema_version must be 1")),
    }
    let percent = match doc.get("percent") {
        None => None,
        Some(v) => {
            let n = v
                .as_integer()
                .ok_or_else(|| rule("percent must be a whole number"))?;
            Some(check_percent(n).map_err(|why| rule(format!("percent {n}: {why}")))?)
        }
    };
    let mut accepted: Vec<Accepted> = Vec::new();
    if let Some(v) = doc.get("accepted") {
        let items = v
            .as_array()
            .ok_or_else(|| rule("`accepted` must be written as [[accepted]] tables"))?;
        if items.len() > super::results::MAX_UNITS {
            return Err(rule(format!(
                "{} accepted pieces; at most {}",
                items.len(),
                super::results::MAX_UNITS
            )));
        }
        for (i, item) in items.iter().enumerate() {
            let t = item
                .as_table()
                .ok_or_else(|| rule(format!("accepted[{i}] must be a table ([[accepted]])")))?;
            let entry = parse_accepted(t, i)?;
            if accepted.iter().any(|a| a.unit == entry.unit) {
                return Err(rule(format!(
                    "the piece {:?} is accepted twice",
                    entry.unit
                )));
            }
            accepted.push(entry);
        }
    }
    Ok(Budget { percent, accepted })
}

fn is_digest(s: &str) -> bool {
    s.strip_prefix(crate::hash::HASH_PREFIX).is_some_and(|hex| {
        hex.len() == 64
            && hex
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    })
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

fn parse_accepted(t: &toml::Table, i: usize) -> Result<Accepted, ParseError> {
    let unit_text = t
        .get("unit")
        .and_then(toml::Value::as_str)
        .filter(|u| is_unit_id(u));
    let what = match unit_text {
        Some(u) => format!("the accepted piece {u:?}"),
        None => format!("accepted[{i}]"),
    };
    for key in t.keys() {
        if !matches!(key.as_str(), "unit" | "crate" | "on" | "high") {
            return Err(rule(format!(
                "{what}: unknown key {key:?} (an accepted piece has unit, crate, on and high)"
            )));
        }
    }
    let text = |key: &str| -> Result<&str, ParseError> {
        match t.get(key) {
            None => Err(rule(format!("{what}: `{key}` is missing"))),
            Some(v) => v
                .as_str()
                .ok_or_else(|| rule(format!("{what}: `{key}` must be a string"))),
        }
    };
    let unit = text("unit")?;
    if !is_unit_id(unit) {
        return Err(rule(format!("{what}: {unit:?} is not a piece's id")));
    }
    let crate_digest = text("crate")?;
    if !is_digest(crate_digest) {
        return Err(rule(format!(
            "{what}: `crate` must be the digest of its Rust (blake3: and 64 hex digits)"
        )));
    }
    let on = text("on")?;
    if !is_date(on) {
        return Err(rule(format!("{what}: `on` must be a date, YYYY-MM-DD")));
    }
    let high_table = match t.get("high") {
        None => return Err(rule(format!("{what}: `high` is missing"))),
        Some(v) => v
            .as_table()
            .ok_or_else(|| rule(format!("{what}: `high` must be a table of workloads")))?,
    };
    if high_table.is_empty() {
        return Err(rule(format!("{what}: `high` names no workload")));
    }
    if high_table.len() > super::workloads::MAX_WORKLOADS {
        return Err(rule(format!(
            "{what}: `high` names {} workloads; at most {}",
            high_table.len(),
            super::workloads::MAX_WORKLOADS
        )));
    }
    let mut high = BTreeMap::new();
    for (w, v) in high_table {
        if !super::workloads::is_id(w) {
            return Err(rule(format!("{what}: {w:?} is not a workload id")));
        }
        let n = v
            .as_integer()
            .ok_or_else(|| rule(format!("{what}: the percent on {w} must be a whole number")))?;
        if n < MIN_BUDGET_PERCENT as i64 || n > MAX_ACCEPTED_PERCENT as i64 {
            return Err(rule(format!(
                "{what}: the percent on {w} must be {MIN_BUDGET_PERCENT} to \
                 {MAX_ACCEPTED_PERCENT}"
            )));
        }
        high.insert(w.clone(), n as u32);
    }
    Ok(Accepted {
        unit: unit.to_string(),
        crate_digest: crate_digest.to_string(),
        on: on.to_string(),
        high,
    })
}

fn is_unit_id(s: &str) -> bool {
    s.len() <= MAX_UNIT_ID_BYTES && crate::plan::is_clean_segment(s)
}

/// The file's text: exactly the documented shape, units by id, workloads
/// by id.
pub fn render(b: &Budget) -> String {
    let mut out = format!("schema_version = {BUDGET_SCHEMA_VERSION}\n");
    if let Some(p) = b.percent {
        out.push_str(&format!("percent = {p}\n"));
    }
    let mut accepted: Vec<&Accepted> = b.accepted.iter().collect();
    accepted.sort_by(|x, y| x.unit.cmp(&y.unit));
    for a in accepted {
        out.push_str(&format!(
            "\n[[accepted]]\nunit = \"{}\"\ncrate = \"{}\"\non = \"{}\"\n[accepted.high]\n",
            a.unit, a.crate_digest, a.on
        ));
        for (w, n) in &a.high {
            out.push_str(&format!("{w} = {n}\n"));
        }
    }
    out
}

/// Write the file through a temporary file and a rename; the caller holds
/// the writer lock and resolved the folder with links refused. The text is
/// checked by the reader's own rules first.
pub fn write_budget(path: &Path, b: &Budget) -> Result<(), Error> {
    let text = render(b);
    match parse(&text) {
        Ok(_) => {}
        Err(_) => {
            return Err(Error::Invariant(format!(
                "{}: the budget to write breaks its own rules",
                path.display()
            )))
        }
    }
    crate::ledger::write_atomic(path, text.as_bytes())
}

// ---- Judging -----------------------------------------------------------

/// Every value a reading takes — the chat's closed set.
pub const READINGS: &[&str] = &["within", "over", "not-sure", "not-judged"];

/// Every reason a reading is not judged — the chat's closed set.
pub const UNJUDGED: &[&str] = &[
    "out-of-date",
    "not-measured",
    "short-run",
    "too-few",
    "slow-cores",
    "measures-disagree",
    "behaves-differently",
    "too-short",
    "outcome",
];

/// Why a row is not judged against the budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unjudged {
    /// The row is out of date: its reasons, in words.
    OutOfDate(Vec<String>),
    /// No row to judge.
    NotMeasured,
    /// A short run: no interval perf trusts.
    ShortRun,
    /// Fewer than five runs gave a value.
    TooFew,
    /// Timed partly on the slower cores and the normalised measure gave no
    /// value.
    SlowCores {
        /// Runs mostly on the slower cores.
        slow: usize,
        /// Runs in all.
        of: usize,
    },
    /// Timed partly on the slower cores, and one measure is surely over
    /// while the other is surely within.
    Disagree {
        /// Runs mostly on the slower cores.
        slow: usize,
        /// Runs in all.
        of: usize,
    },
    /// The row is another outcome than `measured` (its outcome).
    Outcome(String),
}

impl Unjudged {
    /// The closed value ([`UNJUDGED`]).
    pub fn token(&self) -> &'static str {
        match self {
            Unjudged::OutOfDate(_) => "out-of-date",
            Unjudged::NotMeasured => "not-measured",
            Unjudged::ShortRun => "short-run",
            Unjudged::TooFew => "too-few",
            Unjudged::SlowCores { .. } => "slow-cores",
            Unjudged::Disagree { .. } => "measures-disagree",
            Unjudged::Outcome(o) if o == "behaves-differently" => "behaves-differently",
            Unjudged::Outcome(o) if o == "too-short" => "too-short",
            Unjudged::Outcome(_) => "outcome",
        }
    }

    /// The reason in words.
    pub fn words(&self) -> String {
        match self {
            Unjudged::OutOfDate(why) => format!("out of date: {}", why.join("; ")),
            Unjudged::NotMeasured => "not measured".into(),
            Unjudged::ShortRun => "a short run, too small to time".into(),
            Unjudged::TooFew => "too few runs gave a value".into(),
            Unjudged::SlowCores { slow, of } => {
                format!("{slow} of the {of} runs ran mostly on the slower cores")
            }
            Unjudged::Disagree { slow, of } => format!(
                "{slow} of the {of} runs ran mostly on the slower cores, and its two measures \
                 disagree"
            ),
            Unjudged::Outcome(o) => match o.as_str() {
                "behaves-differently" => "it behaves differently from the C".into(),
                "too-short" => "the run is too short to time".into(),
                "stopped-by-sigkill" => "it was stopped by a SIGKILL".into(),
                o if o.starts_with("run-failed") => "a run failed".into(),
                _ => "it could not be measured".into(),
            },
        }
    }
}

/// How one row reads against the budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    /// Sure it is at or under the budget.
    Within,
    /// Sure it is more than the budget slower.
    Over,
    /// The interval straddles the budget.
    NotSure,
    /// Not judged, and why.
    NotJudged(Unjudged),
}

impl Reading {
    /// The closed value ([`READINGS`]).
    pub fn token(&self) -> &'static str {
        match self {
            Reading::Within => "within",
            Reading::Over => "over",
            Reading::NotSure => "not-sure",
            Reading::NotJudged(_) => "not-judged",
        }
    }
}

/// A row's estimate and interval, in percent, as the words show them (the
/// raw measure on a share-rule row, as the row's own words do).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figure {
    /// The estimate.
    pub estimate: f64,
    /// The interval's low end.
    pub low: f64,
    /// The interval's high end.
    pub high: f64,
}

impl Figure {
    fn of(s: &Shift) -> Figure {
        let (low, high) = s.percent_interval();
        Figure {
            estimate: s.percent(),
            low,
            high,
        }
    }
}

/// What a reading rests on: the shown figure and every interval that must
/// agree (one, or a share-rule row's two).
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// The figure shown.
    pub figure: Figure,
    /// Each measure's interval `(low, high)`, in percent.
    pub ends: Vec<(f64, f64)>,
    /// Runs a side.
    pub runs: u32,
    /// On a share-rule row: runs mostly on the slower cores, and of how
    /// many.
    pub slow_cores: Option<(usize, usize)>,
}

impl Band {
    /// The lowest low end: over only when it is past the line.
    pub fn low(&self) -> f64 {
        self.ends.iter().map(|e| e.0).fold(f64::INFINITY, f64::min)
    }

    /// The highest high end: within only when it is at or under the line.
    pub fn high(&self) -> f64 {
        self.ends
            .iter()
            .map(|e| e.1)
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

/// The band of a measured row, from the statistics the words use, or why
/// it has none.
pub fn band(row: &Row) -> Result<Band, Unjudged> {
    if row.outcome != "measured" {
        return Err(Unjudged::Outcome(row.outcome.clone()));
    }
    if row.short == Some(true) {
        return Err(Unjudged::ShortRun);
    }
    let runs = row.runs.unwrap_or(0);
    match words::time_intervals(row) {
        TimeIntervals::NotMeasured => Err(Unjudged::Outcome(row.outcome.clone())),
        TimeIntervals::TooFew => Err(Unjudged::TooFew),
        TimeIntervals::One(s) => Ok(Band {
            figure: Figure::of(&s),
            ends: vec![s.percent_interval()],
            runs,
            slow_cores: None,
        }),
        TimeIntervals::Share {
            norm: None,
            slow,
            of,
            ..
        } => Err(Unjudged::SlowCores { slow, of }),
        TimeIntervals::Share {
            raw,
            norm: Some(norm),
            slow,
            of,
        } => Ok(Band {
            figure: Figure::of(&raw),
            ends: vec![raw.percent_interval(), norm.percent_interval()],
            runs,
            slow_cores: Some((slow, of)),
        }),
    }
}

/// The reading of `band` against a budget of `budget` percent: over when
/// every low end is past it, within when every high end is at or under it;
/// two measures one surely over and one surely within are not judged;
/// otherwise not sure.
pub fn read_band(band: &Band, budget: f64) -> Reading {
    if band.low() > budget {
        return Reading::Over;
    }
    if band.high() <= budget {
        return Reading::Within;
    }
    let over = band.ends.iter().any(|e| e.0 > budget);
    let within = band.ends.iter().any(|e| e.1 <= budget);
    match (over && within, band.slow_cores) {
        (true, Some((slow, of))) => Reading::NotJudged(Unjudged::Disagree { slow, of }),
        _ => Reading::NotSure,
    }
}

/// One row judged against a budget.
#[derive(Debug, Clone, PartialEq)]
pub struct Judgement {
    /// The reading.
    pub reading: Reading,
    /// The band, when the row has one.
    pub band: Option<Band>,
}

/// The one judging function: `row` against a budget of `budget` percent,
/// `out_of_date` its reasons as `currency.rs` gives them today (a row out
/// of date is never judged).
pub fn judge(row: &Row, budget: f64, out_of_date: &[String]) -> Judgement {
    if !out_of_date.is_empty() {
        return Judgement {
            reading: Reading::NotJudged(Unjudged::OutOfDate(out_of_date.to_vec())),
            band: band(row).ok(),
        };
    }
    match band(row) {
        Ok(b) => Judgement {
            reading: read_band(&b, budget),
            band: Some(b),
        },
        Err(why) => Judgement {
            reading: Reading::NotJudged(why),
            band: None,
        },
    }
}

// ---- The whole program --------------------------------------------------

/// A stored row and why it is out of date today (empty: current).
#[derive(Debug, Clone)]
pub struct RowNow<'a> {
    /// The row.
    pub row: &'a Row,
    /// Its out-of-date reasons, in words (`currency.rs`).
    pub out_of_date: Vec<String>,
}

impl RowNow<'_> {
    fn current(&self) -> bool {
        self.out_of_date.is_empty()
    }
}

/// A unit's stored rows.
#[derive(Debug, Clone)]
pub struct UnitNow<'a> {
    /// The unit's id.
    pub id: &'a str,
    /// Its rows.
    pub rows: Vec<RowNow<'a>>,
    /// The digest of its Rust today, when the reader computed it.
    pub crate_now: Option<&'a str>,
}

impl<'a> UnitNow<'a> {
    fn row(&self, workload: &str) -> Option<&RowNow<'a>> {
        self.rows.iter().find(|r| r.row.workload == workload)
    }

    /// The digest of its Rust its rows record, the first found.
    fn recorded_digest(&self) -> Option<&str> {
        self.rows.iter().find_map(|r| {
            r.row
                .inputs
                .crates
                .iter()
                .flatten()
                .find(|c| c.id == self.id)
                .map(|c| c.digest.as_str())
        })
    }

    /// The digest of its Rust: today's, else the one its rows record.
    pub fn digest(&self) -> Option<&str> {
        self.crate_now.or_else(|| self.recorded_digest())
    }

    /// Its current rows answered "slower" by the row words (surely past the
    /// 2 % line), with their estimates.
    pub fn surely_slower(&self) -> Vec<(String, f64)> {
        self.rows
            .iter()
            .filter(|r| r.current())
            .filter_map(|r| slower_estimate(self.id, r.row).map(|x| (r.row.workload.clone(), x)))
            .collect()
    }
}

/// The estimate of `row` when its words answer "slower".
fn slower_estimate(unit: &str, row: &Row) -> Option<f64> {
    slower_shift(unit, row).map(|s| s.0)
}

/// The shift `(estimate, low, high)` of `row`, in percent, when its words
/// answer "slower" (surely past the 2 % line): the rule that raises a
/// piece, which the speed note (`super::note`) lists workloads by.
pub(crate) fn slower_shift(unit: &str, row: &Row) -> Option<(f64, f64, f64)> {
    let w = words::words(
        row,
        &words::Context {
            side: words::Side::Unit(unit),
            workload: &row.workload,
            input: None,
            tool: None,
        },
    );
    if w.answer == "slower" {
        w.shift
    } else {
        None
    }
}

/// Everything stored for one program, with today's currency.
#[derive(Debug, Clone)]
pub struct ProgramNow<'a> {
    /// The workloads, in the workloads file's order.
    pub workloads: Vec<&'a str>,
    /// The program as it stands's rows.
    pub as_it_stands: Vec<RowNow<'a>>,
    /// Every unit in the plan that has rows.
    pub units: Vec<UnitNow<'a>>,
    /// The units measurable today, in plan order; `None` when not known.
    pub measurable: Option<&'a [String]>,
}

/// Where the program's row on a workload comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The program as it stands's row.
    AsItStands,
    /// The one piece measured: its row is the program's.
    OnePiece(String),
    /// No row.
    Missing,
}

/// A unit that costs a workload its time: its own row there is surely
/// slower.
#[derive(Debug, Clone, PartialEq)]
pub struct Cost {
    /// The unit.
    pub unit: String,
    /// Its own estimate there, in percent.
    pub estimate: f64,
    /// The person accepted it as it is (the acceptance counts).
    pub accepted: bool,
}

/// The program's reading on one workload.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkloadReading {
    /// The workload.
    pub workload: String,
    /// The reading.
    pub reading: Reading,
    /// The band it rests on, when there is one.
    pub band: Option<Band>,
    /// Where the row comes from.
    pub source: Source,
    /// Measurable pieces the program's row leaves out.
    pub left_out: Vec<String>,
    /// Who costs it (over or not sure), largest estimate first.
    pub costs: Vec<Cost>,
}

/// How an accepted or raised unit stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Slower and not accepted: the person makes it faster or accepts it.
    Raised,
    /// Accepted as it is, and still as accepted.
    Accepted,
    /// Accepted, and now surely worse than accepted on some workload.
    SlowerThanAccepted,
    /// Accepted, but its Rust changed since.
    Lapsed,
}

impl Standing {
    /// The chat's closed value.
    pub fn token(self) -> &'static str {
        match self {
            Standing::Raised => "raised",
            Standing::Accepted => "accepted",
            Standing::SlowerThanAccepted => "slower-than-accepted",
            Standing::Lapsed => "lapsed",
        }
    }

    /// The person is asked to act.
    pub fn raised(self) -> bool {
        !matches!(self, Standing::Accepted)
    }
}

/// Every [`Standing`]'s closed value.
pub const STANDINGS: &[&str] = &["raised", "accepted", "slower-than-accepted", "lapsed"];

/// Why a unit is raised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaisedFor {
    /// No budget: it is surely slower than the C.
    Slower,
    /// It costs a workload the program is over the budget on.
    CostsBudget,
    /// The program is not judged there, and its own row is over the budget.
    OverAlone,
}

/// One workload where an accepted unit is now worse.
#[derive(Debug, Clone, PartialEq)]
pub struct Worse {
    /// The workload.
    pub workload: String,
    /// The percent accepted there; `None`: the entry does not list it.
    pub then: Option<u32>,
    /// The estimate now.
    pub now: f64,
}

/// A unit the person is asked about, or accepted.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitStanding {
    /// The unit.
    pub unit: String,
    /// How it stands.
    pub standing: Standing,
    /// Why it is raised (for [`Standing::Raised`]).
    pub raised_for: Option<RaisedFor>,
    /// Where it is raised: workload and its own estimate.
    pub on: Vec<(String, f64)>,
    /// Where it is worse than accepted.
    pub worse: Vec<Worse>,
    /// Its entry in the file, when it has one.
    pub entry: Option<Accepted>,
}

/// The program against its budget: one plain structure every surface turns
/// into the same words.
#[derive(Debug, Clone, PartialEq)]
pub struct Assessment {
    /// The budget; `None`: none set (no program reading then).
    pub percent: Option<u32>,
    /// The program's reading per workload (only with a budget).
    pub workloads: Vec<WorkloadReading>,
    /// The raised and accepted units, in unit order.
    pub units: Vec<UnitStanding>,
}

impl Assessment {
    /// Something to say: a budget, or a unit raised or accepted.
    pub fn says_something(&self) -> bool {
        self.percent.is_some() || !self.units.is_empty()
    }

    /// The raised units (including those worse than accepted and lapsed).
    pub fn raised(&self) -> Vec<&UnitStanding> {
        self.units.iter().filter(|u| u.standing.raised()).collect()
    }
}

/// The program's row on `workload`: the program as it stands's; else, when
/// exactly one unit has measured rows and fewer than two pieces are
/// measurable, that unit's.
fn program_row<'p, 'a>(p: &'p ProgramNow<'a>, workload: &str) -> (Source, Option<&'p RowNow<'a>>) {
    if let Some(r) = p.as_it_stands.iter().find(|r| r.row.workload == workload) {
        return (Source::AsItStands, Some(r));
    }
    let measured: Vec<&UnitNow> = p
        .units
        .iter()
        .filter(|u| u.rows.iter().any(|r| r.row.outcome == "measured"))
        .collect();
    let few = p.measurable.is_none_or(|m| m.len() < 2);
    if let ([one], true) = (measured.as_slice(), few) {
        return (Source::OnePiece(one.id.to_string()), one.row(workload));
    }
    (Source::Missing, None)
}

/// Judge the whole program `p` against `budget` (see the module).
pub fn assess(p: &ProgramNow<'_>, budget: &Budget) -> Assessment {
    // Which acceptances count: the entry's Rust is the unit's.
    let counts = |u: &UnitNow| -> bool {
        budget
            .accepted(u.id)
            .is_some_and(|a| u.digest() == Some(a.crate_digest.as_str()))
    };
    let mut workloads = Vec::new();
    // Per unit: where it is raised, and why.
    let mut raised: BTreeMap<String, (RaisedFor, Vec<(String, f64)>)> = BTreeMap::new();
    let mut raise = |unit: &str, why: RaisedFor, w: &str, x: f64| {
        let e = raised.entry(unit.to_string()).or_insert((why, Vec::new()));
        if why == RaisedFor::CostsBudget {
            e.0 = why;
        }
        if !e.1.iter().any(|(id, _)| id == w) {
            e.1.push((w.to_string(), x));
        }
    };
    let ids: Vec<&str> = p.units.iter().map(|u| u.id).collect();
    let units: BTreeMap<&str, &UnitNow> = p.units.iter().map(|u| (u.id, u)).collect();
    if let Some(b) = budget.percent {
        let b = b as f64;
        for w in &p.workloads {
            let (source, row) = program_row(p, w);
            let judged = match row {
                Some(r) => judge(r.row, b, &r.out_of_date),
                None => Judgement {
                    reading: Reading::NotJudged(Unjudged::NotMeasured),
                    band: None,
                },
            };
            let left_out: Vec<String> = match (&source, row) {
                (Source::AsItStands, Some(r)) => r
                    .row
                    .inputs
                    .left_out
                    .iter()
                    .flatten()
                    .map(|l| l.id.clone())
                    .collect(),
                (Source::OnePiece(one), _) => p
                    .measurable
                    .iter()
                    .flat_map(|m| m.iter())
                    .filter(|id| *id != one)
                    .cloned()
                    .collect(),
                _ => Vec::new(),
            };
            let mut costs: Vec<Cost> = Vec::new();
            if matches!(judged.reading, Reading::Over | Reading::NotSure) {
                for u in &p.units {
                    let Some(r) = u.row(w).filter(|r| r.current()) else {
                        continue;
                    };
                    if let Some(x) = slower_estimate(u.id, r.row) {
                        costs.push(Cost {
                            unit: u.id.to_string(),
                            estimate: x,
                            accepted: counts(u),
                        });
                    }
                }
                costs.sort_by(|a, c| c.estimate.total_cmp(&a.estimate));
            }
            match judged.reading {
                Reading::Over => {
                    for c in costs.iter().filter(|c| !c.accepted) {
                        raise(&c.unit, RaisedFor::CostsBudget, w, c.estimate);
                    }
                }
                // The program cannot be judged here: a piece whose own row
                // is surely over the budget is raised all the same.
                Reading::NotJudged(_) => {
                    for u in p.units.iter().filter(|u| !counts(u)) {
                        let Some(r) = u.row(w).filter(|r| r.current()) else {
                            continue;
                        };
                        let own = judge(r.row, b, &[]);
                        if let (Reading::Over, Some(band)) = (&own.reading, &own.band) {
                            raise(u.id, RaisedFor::OverAlone, w, band.figure.estimate);
                        }
                    }
                }
                _ => {}
            }
            workloads.push(WorkloadReading {
                workload: w.to_string(),
                reading: judged.reading,
                band: judged.band,
                source,
                left_out,
                costs,
            });
        }
    } else {
        for u in p.units.iter().filter(|u| !counts(u)) {
            for (w, x) in u.surely_slower() {
                raise(u.id, RaisedFor::Slower, &w, x);
            }
        }
    }
    let mut out_units = Vec::new();
    let mut all: Vec<&str> = ids.clone();
    for a in &budget.accepted {
        if !all.contains(&a.unit.as_str()) {
            all.push(&a.unit);
        }
    }
    all.sort();
    all.dedup();
    for id in all {
        let entry = budget.accepted(id).cloned();
        let unit = units.get(id).copied();
        let raised_here = raised.remove(id);
        let (standing, worse) = match (&entry, unit) {
            (Some(_), Some(u)) if !counts(u) => (Some(Standing::Lapsed), Vec::new()),
            (Some(a), Some(u)) => {
                let worse = worse_than_accepted(u, a);
                if worse.is_empty() {
                    (Some(Standing::Accepted), worse)
                } else {
                    (Some(Standing::SlowerThanAccepted), worse)
                }
            }
            // Accepted, but no rows of it are stored: as accepted.
            (Some(_), None) => (Some(Standing::Accepted), Vec::new()),
            (None, _) => (raised_here.as_ref().map(|_| Standing::Raised), Vec::new()),
        };
        let Some(standing) = standing else {
            continue;
        };
        let (raised_for, on) = match (standing, raised_here) {
            (Standing::Raised, Some((why, on))) => (Some(why), on),
            (Standing::Lapsed, Some((why, on))) => (Some(why), on),
            _ => (None, Vec::new()),
        };
        out_units.push(UnitStanding {
            unit: id.to_string(),
            standing,
            raised_for,
            on,
            worse,
            entry,
        });
    }
    Assessment {
        percent: budget.percent,
        workloads,
        units: out_units,
    }
}

/// Where an accepted unit is now worse: a current row whose interval is
/// surely above what was accepted plus the 2 % line, or surely slower on a
/// workload the entry does not list.
fn worse_than_accepted(u: &UnitNow, a: &Accepted) -> Vec<Worse> {
    let mut out = Vec::new();
    for r in u.rows.iter().filter(|r| r.current()) {
        let w = &r.row.workload;
        match a.high.get(w) {
            Some(&then) => {
                if let Ok(b) = band(r.row) {
                    if b.low() > then as f64 + TIME_MARGIN {
                        out.push(Worse {
                            workload: w.clone(),
                            then: Some(then),
                            now: b.figure.estimate,
                        });
                    }
                }
            }
            None => {
                if let Some(x) = slower_estimate(u.id, r.row) {
                    out.push(Worse {
                        workload: w.clone(),
                        then: None,
                        now: x,
                    });
                }
            }
        }
    }
    out
}

/// Why a unit cannot be accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptRefusal {
    /// No current measured row.
    NotMeasured,
    /// Not surely slower than the C on any workload.
    NotSlower,
}

/// The entry accepting `u` as it is on `on`: for every workload where it
/// has a current measured row, the high end of its interval rounded up to a
/// whole percent, at least 2.
pub fn accept_entry(u: &UnitNow<'_>, on: &str) -> Result<Accepted, AcceptRefusal> {
    let mut high = BTreeMap::new();
    for r in u.rows.iter().filter(|r| r.current()) {
        if let Ok(b) = band(r.row) {
            let up = (b.high() - 1e-9).ceil().max(MIN_BUDGET_PERCENT as f64);
            let up = up.min(MAX_ACCEPTED_PERCENT as f64) as u32;
            high.insert(r.row.workload.clone(), up);
        }
    }
    let digest = u.digest().map(str::to_string);
    let (false, Some(crate_digest)) = (high.is_empty(), digest) else {
        return Err(AcceptRefusal::NotMeasured);
    };
    if u.surely_slower().is_empty() {
        return Err(AcceptRefusal::NotSlower);
    }
    Ok(Accepted {
        unit: u.id.to_string(),
        crate_digest,
        on: on.to_string(),
        high,
    })
}

// ---- The words ----------------------------------------------------------

/// A ratio `r` (1 + p/100) at one decimal, a whole number without it.
fn ratio_text(r: f64) -> String {
    let s = words::fmt_fixed(r, 1);
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// `p` percent slower as "N×".
fn ratio_words(p: f64) -> String {
    format!("{}×", ratio_text(1.0 + p / 100.0))
}

/// The budget as a phrase: `20 %`, or `3× as slow` over 100 %.
pub fn amount(percent: u32) -> String {
    if percent > 100 {
        format!("{} as slow", ratio_words(percent as f64))
    } else {
        format!("{percent} %")
    }
}

/// An end of the "N× as slow" form, never on the budget's line from the
/// wrong side (as [`words::end`] does in percent).
fn ratio_end(p: f64, budget: f64) -> String {
    let r = 1.0 + p / 100.0;
    let line = 1.0 + budget / 100.0;
    let near = words::fmt_fixed(r, 1);
    let shown: f64 = near.parse().unwrap_or(r);
    if (p > budget && shown <= line) || (p < budget && shown >= line) {
        words::fmt_fixed(words::away_from(r, line), 2)
    } else {
        near
    }
}

/// A figure as the reading lines give it, with the budget as the rounding
/// boundary: `19 %, 17–20 %`, `3.7× as slow, 3.4–4.0×`, `10 % faster,
/// 8.1–12 % less time`.
pub fn figure_words(f: &Figure, budget: f64) -> String {
    let one = |a: String, b: String, unit: &str| {
        if a == b {
            format!("{a}{unit}")
        } else {
            format!("{a}–{b}{unit}")
        }
    };
    if f.estimate >= 99.95 {
        return format!(
            "{}× as slow, {}",
            words::fmt_fixed(1.0 + f.estimate / 100.0, 1),
            one(ratio_end(f.low, budget), ratio_end(f.high, budget), "×")
        );
    }
    if f.high < 0.0 {
        return format!(
            "{} % faster, {} less time",
            words::pct(-f.estimate),
            one(words::end(-f.high, &[]), words::end(-f.low, &[]), " %")
        );
    }
    if f.low < 0.0 {
        return format!(
            "{} %, {} to {} %",
            words::pct(f.estimate),
            words::end(f.low, &[]),
            words::end(f.high, &[budget])
        );
    }
    format!(
        "{} %, {}",
        words::pct(f.estimate),
        one(
            words::end(f.low, &[budget]),
            words::end(f.high, &[budget]),
            " %"
        )
    )
}

/// A "slower" row's answer as the cockpit's Speed rows give it when the
/// program's reading against a budget of `budget` percent follows it, with
/// the budget as the rounding boundary as [`figure_words`] has it:
/// `slower 11 % (10.04–11 %)` where the row's own words say `slower 11 %
/// (10–11 %)`, so no number on the row sits on the budget from the wrong
/// side of the reading after it. The estimate keeps that rule too (a narrow
/// row shows it without its interval: `slower 10.30 %`), and the row's own
/// 2 % line stays a boundary of the ends. From 100 % slower, `2.4× as slow`
/// (its ends are the reading's to give). `estimate`, `low` and `high` are
/// in percent.
pub fn slower_row_words(estimate: f64, low: f64, high: f64, budget: f64) -> String {
    if estimate >= 99.95 {
        return format!("{}× as slow", ratio_end(estimate, budget));
    }
    let ends = [budget, TIME_MARGIN];
    let (a, b) = (words::end(low, &ends), words::end(high, &ends));
    let interval = if a == b {
        format!("({a} %)")
    } else {
        format!("({a}–{b} %)")
    };
    format!("slower {} % {interval}", words::end(estimate, &[budget]))
}

/// An estimate alone: `13 %`, or `3.7× as slow`.
pub fn estimate_words(x: f64) -> String {
    if x >= 99.95 {
        format!("{}× as slow", words::fmt_fixed(1.0 + x / 100.0, 1))
    } else {
        format!("{} %", words::pct(x))
    }
}

/// A whole accepted percent: `20 %`, or `3× as slow`.
fn whole_words(p: u32) -> String {
    amount(p)
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// The budget's line: `budget: up to 20 % slower than the C`, or `no speed
/// budget set — every slower piece is shown`.
pub fn budget_line(percent: Option<u32>) -> String {
    match percent {
        Some(p) if p > 100 => format!("budget: up to {} as slow as the C", ratio_words(p as f64)),
        Some(p) => format!("budget: up to {p} % slower than the C"),
        None => "no speed budget set — every slower piece is shown".into(),
    }
}

/// The command that measures `source` again (`tool`: the mapped tool open),
/// with `extra` flags.
fn measure_command(source: &Source, extra: &str, tool: Option<&str>) -> String {
    let run = match source {
        Source::OnePiece(id) => format!("perf run --unit {id}{extra}"),
        _ => format!("perf run --as-it-stands-only{extra}"),
    };
    crate::runtime_view::command_line(&run, tool)
}

/// The budget's line in the cockpit's Speed view, under its heading:
/// `Budget: up to 10 % slower than the C`, `Budget: up to 3× as slow as
/// the C`, or `Budget: not set` ([`budget_line`]'s short form).
pub fn budget_heading(percent: Option<u32>) -> String {
    match percent {
        Some(p) if p > 100 => format!("Budget: up to {} as slow as the C", ratio_words(p as f64)),
        Some(p) => format!("Budget: up to {p} % slower than the C"),
        None => "Budget: not set".into(),
    }
}

impl Reading {
    /// The reading at the end of a row in the cockpit: `over your budget`,
    /// `within your budget`, `not sure`; `None` when not judged (the row's
    /// own note says why).
    pub fn short(&self) -> Option<&'static str> {
        match self {
            Reading::Within => Some("within your budget"),
            Reading::Over => Some("over your budget"),
            Reading::NotSure => Some("not sure"),
            Reading::NotJudged(_) => None,
        }
    }
}

impl WorkloadReading {
    /// Over the budget only by pieces the person accepted: said, never
    /// raised.
    pub fn over_by_accepted(&self) -> bool {
        self.reading == Reading::Over
            && !self.costs.is_empty()
            && self.costs.iter().all(|c| c.accepted)
    }
}

/// One workload's reading without its next step ([`reading_line`] without
/// the command that measures again): `hc9-big: over your budget of 10 %
/// (19 %, 17–20 %) — u-lz4hc costs it`, `hc12-big: not sure it is within
/// your budget of 14 % (14 %, 13–15 %)`, `hc9-big: not judged against your
/// budget — out of date: …`. The cockpit's words, which name no command.
pub fn reading_words(r: &WorkloadReading, percent: u32) -> String {
    let b = percent as f64;
    let budget = amount(percent);
    let w = &r.workload;
    match (&r.reading, &r.band) {
        (Reading::Within, Some(band)) => {
            format!("{w}: within your budget ({})", reading_figure(r, band, b))
        }
        (Reading::Over, Some(band)) => format!(
            "{w}: over your budget of {budget} ({}) — {}",
            reading_figure(r, band, b),
            costs_words(&r.costs)
        ),
        (Reading::NotSure, Some(band)) => format!(
            "{w}: not sure it is within your budget of {budget} ({})",
            reading_figure(r, band, b)
        ),
        (Reading::NotJudged(why), _) => {
            format!("{w}: not judged against your budget — {}", why.words())
        }
        (_, None) => format!("{w}: not judged against your budget"),
    }
}

/// A reading's figure, with whose row it is and the pieces it leaves out.
fn reading_figure(r: &WorkloadReading, band: &Band, budget: f64) -> String {
    let mut f = figure_words(&band.figure, budget);
    if let Source::OnePiece(id) = &r.source {
        f.push_str(&format!("; {id} alone"));
    }
    if !r.left_out.is_empty() {
        f.push_str(&format!("; without {}", and_list(&r.left_out)));
    }
    f
}

/// One workload's line (`percent` is the budget): `hc9-big: over your
/// budget of 10 % (19 %, 17–20 %) — u-lz4hc costs it`.
pub fn reading_line(r: &WorkloadReading, percent: u32, tool: Option<&str>) -> String {
    let head = reading_words(r, percent);
    let w = &r.workload;
    match (&r.reading, &r.band) {
        (Reading::Within, Some(_)) | (Reading::Over, Some(_)) => head,
        (Reading::NotSure, Some(band)) => {
            let next = match band.slow_cores {
                Some((slow, of)) => format!(
                    "{slow} of the {of} runs ran mostly on the slower cores; measure again when \
                     the computer is quiet"
                ),
                None if band.runs < super::stats::MAX_RUNS as u32 => format!(
                    "measure again with 31 runs: {}",
                    measure_command(&r.source, &format!(" --workload {w} --runs 31"), tool)
                ),
                None => {
                    "31 runs could not tell either; measure again when the computer is quiet".into()
                }
            };
            format!("{head} — {next}")
        }
        (Reading::NotJudged(why), _) => {
            let next = match why {
                Unjudged::Outcome(o) if o == "behaves-differently" => {
                    format!(
                        "see {}",
                        crate::runtime_view::command_line("perf show", tool)
                    )
                }
                Unjudged::ShortRun | Unjudged::Outcome(_) if is_short(why) => {
                    "use a bigger input".into()
                }
                _ => match &r.source {
                    Source::OnePiece(id) => {
                        format!("measure {id}: {}", measure_command(&r.source, "", tool))
                    }
                    _ => format!(
                        "measure the program as it stands: {}",
                        measure_command(&r.source, "", tool)
                    ),
                },
            };
            format!("{head}; {next}")
        }
        // A reading with no band is never Within, Over or NotSure.
        (_, None) => head,
    }
}

fn is_short(why: &Unjudged) -> bool {
    matches!(why, Unjudged::ShortRun) || matches!(why, Unjudged::Outcome(o) if o == "too-short")
}

/// Who costs an over-budget workload, in words.
fn costs_words(costs: &[Cost]) -> String {
    if costs.is_empty() {
        return format!("no piece is slower alone — {TOGETHER}");
    }
    let not: Vec<String> = costs
        .iter()
        .filter(|c| !c.accepted)
        .map(|c| c.unit.clone())
        .collect();
    let yes: Vec<String> = costs
        .iter()
        .filter(|c| c.accepted)
        .map(|c| c.unit.clone())
        .collect();
    match (not.is_empty(), yes.is_empty()) {
        (true, _) if yes.len() == 1 => format!("by a piece you accepted ({})", yes[0]),
        (true, _) => format!("by pieces you accepted ({})", yes.join(", ")),
        (false, true) => format!(
            "{} cost{} it",
            and_list(&not),
            if not.len() == 1 { "s" } else { "" }
        ),
        (false, false) => format!(
            "{} cost{} it; you accepted {}",
            and_list(&not),
            if not.len() == 1 { "s" } else { "" },
            and_list(&yes)
        ),
    }
}

/// How a unit stands, without its id and without a next step: `slower
/// than the C (36 % on hc9-big)`, `costs your budget of 10 % (…)`, `over
/// your budget of 10 % on its own (…)`, `accepted as it is on 2026-12-01
/// (asked again above 5 % on hc12-big)`, `slower than when you accepted it on hc9-big
/// (19 % then, 31 % now)`, `its Rust changed since you accepted it`. With
/// `worst_only`, a raised unit names only the workload where it costs the
/// most (the cockpit's one-line form); else every one, as [`unit_line`].
pub fn standing_words(u: &UnitStanding, percent: Option<u32>, worst_only: bool) -> String {
    let on: Vec<&(String, f64)> = if worst_only {
        u.on.iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .into_iter()
            .collect()
    } else {
        u.on.iter().collect()
    };
    let on_list = on
        .iter()
        .map(|(w, x)| format!("{} on {w}", estimate_words(*x)))
        .collect::<Vec<_>>()
        .join(", ");
    match u.standing {
        Standing::Raised => match (u.raised_for, percent) {
            (Some(RaisedFor::CostsBudget), Some(p)) => {
                format!("costs your budget of {} ({on_list})", amount(p))
            }
            (Some(RaisedFor::OverAlone), Some(p)) => {
                format!("over your budget of {} on its own ({on_list})", amount(p))
            }
            _ => format!("slower than the C ({on_list})"),
        },
        Standing::Accepted => match &u.entry {
            Some(a) => format!(
                "accepted as it is on {} (asked again above {})",
                a.on,
                accepted_highs(a)
            ),
            None => "accepted as it is".into(),
        },
        Standing::SlowerThanAccepted => u
            .worse
            .iter()
            .map(|w| match w.then {
                Some(then) => format!(
                    "slower than when you accepted it on {} ({} then, {} now)",
                    w.workload,
                    whole_words(then),
                    estimate_words(w.now)
                ),
                None => format!(
                    "slower on {}, which you did not accept ({} now)",
                    w.workload,
                    estimate_words(w.now)
                ),
            })
            .collect::<Vec<_>>()
            .join("; "),
        Standing::Lapsed => "its Rust changed since you accepted it".into(),
    }
}

/// A unit's line: raised, accepted, worse than accepted, or lapsed.
pub fn unit_line(u: &UnitStanding, percent: Option<u32>) -> String {
    let id = &u.unit;
    let what = standing_words(u, percent, false);
    match u.standing {
        Standing::Raised => {
            format!("{id}: {what} and not accepted — make it faster, or accept it as it is")
        }
        Standing::Accepted | Standing::SlowerThanAccepted => format!("{id}: {what}"),
        Standing::Lapsed => {
            format!("{id}: {what} — measure it, then accept it again or make it faster")
        }
    }
}

/// What an entry records, per workload: `15 % on hc12-big, 37 % on
/// hc9-big` (`3× as slow` past 100 %).
pub fn accepted_highs(a: &Accepted) -> String {
    a.high
        .iter()
        .map(|(w, n)| format!("{} on {w}", whole_words(*n)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The next command when something is raised: `next: harness perf accept
/// u-lz4hc, or make it faster: harness migrate u-lz4hc --steer-speed`;
/// `None` when nothing is.
pub fn next_line(a: &Assessment, tool: Option<&str>) -> Option<String> {
    let u = a.raised().into_iter().next()?;
    let id = &u.unit;
    let cmd = |c: &str| crate::runtime_view::command_line(c, tool);
    let mut line = match u.standing {
        Standing::Lapsed => format!("next: {}", cmd(&format!("perf run --unit {id}"))),
        _ => format!(
            "next: {}, or make it faster: {}",
            cmd(&format!("perf accept {id}")),
            cmd(&format!("migrate {id} --steer-speed"))
        ),
    };
    if a.percent.is_none() {
        line.push_str(&format!(
            " — or say how much slower is acceptable: {}",
            cmd("perf budget <percent>")
        ));
    }
    Some(line)
}

/// `state status`'s line (after "status: "), or `None` when there is
/// nothing to say (no budget, nothing raised or accepted).
pub fn status_line(a: &Assessment, tool: Option<&str>) -> Option<String> {
    if !a.says_something() {
        return None;
    }
    let see = format!(
        "see {}",
        crate::runtime_view::command_line("perf show", tool)
    );
    if let Some(p) = a.percent {
        let worst = a
            .workloads
            .iter()
            .filter(|w| w.reading == Reading::Over)
            .filter_map(|w| w.band.as_ref().map(|b| (w, b.figure.estimate)))
            .max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((w, x)) = worst {
            // Over only by pieces the person accepted: said, not raised.
            let accepted = !w.costs.is_empty() && w.costs.iter().all(|c| c.accepted);
            return Some(format!(
                "speed: over your budget of {} ({} on {}){} — {see}",
                amount(p),
                estimate_words(x),
                w.workload,
                if accepted {
                    ", by pieces you accepted"
                } else {
                    ""
                }
            ));
        }
    }
    let raised = a.raised();
    if let Some(first) = raised.first() {
        let ids: Vec<String> = raised.iter().map(|u| u.unit.clone()).collect();
        let line = if raised.len() == 1 {
            match first.standing {
                Standing::Lapsed => {
                    format!("speed: {}'s Rust changed since you accepted it", first.unit)
                }
                Standing::SlowerThanAccepted => {
                    format!("speed: {} is slower than when you accepted it", first.unit)
                }
                _ => format!(
                    "speed: {} is slower than the C and not accepted",
                    first.unit
                ),
            }
        } else if raised.iter().all(|u| u.standing == Standing::Raised) {
            format!(
                "speed: {} are slower than the C and not accepted",
                and_list(&ids)
            )
        } else {
            format!(
                "speed: {} pieces need your choice ({})",
                ids.len(),
                ids.join(", ")
            )
        };
        return Some(format!("{line} — {see}"));
    }
    if let Some(p) = a.percent {
        let any = |f: fn(&Reading) -> bool| a.workloads.iter().any(|w| f(&w.reading));
        if any(|r| matches!(r, Reading::NotJudged(_))) {
            return Some(format!(
                "speed: not judged against your budget of {} — {see}",
                amount(p)
            ));
        }
        if any(|r| *r == Reading::NotSure) {
            return Some(format!(
                "speed: not sure it is within your budget of {} — {see}",
                amount(p)
            ));
        }
        if a.workloads.is_empty() {
            return Some(format!(
                "speed: your budget is {}; nothing measured yet",
                amount(p)
            ));
        }
        return Some(format!("speed: within your budget of {}", amount(p)));
    }
    let accepted: Vec<String> = a.units.iter().map(|u| u.unit.clone()).collect();
    Some(format!(
        "speed: {} accepted as {} — {see}",
        and_list(&accepted),
        if accepted.len() == 1 {
            "it is"
        } else {
            "they are"
        }
    ))
}

/// Every line `perf budget` prints (each after "perf: "): the budget's
/// line, each workload's reading, each raised or accepted unit, and the
/// next command when something is raised.
pub fn lines(a: &Assessment, tool: Option<&str>) -> Vec<String> {
    let mut out = vec![budget_line(a.percent)];
    if let Some(p) = a.percent {
        for w in &a.workloads {
            out.push(reading_line(w, p, tool));
        }
    }
    for u in &a.units {
        out.push(unit_line(u, a.percent));
    }
    if let Some(n) = next_line(a, tool) {
        out.push(n);
    }
    out
}

/// What `perf accept` prints of an entry it recorded.
pub fn accepted_words(a: &Accepted) -> String {
    format!(
        "accepted {} as it is (asked again above {}) — it will not be raised again unless its \
         Rust changes or it measures clearly worse (beyond the run-to-run noise)",
        a.unit,
        accepted_highs(a)
    )
}

#[cfg(test)]
mod tests;
