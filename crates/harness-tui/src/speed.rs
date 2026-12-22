//! The cockpit's Speed (docs/PERF-DESIGN.md §3.11): the group's state, every
//! stored row's words — the same `harness-core` words the CLI prints — with
//! why it is out of date, the units ordered worst first, the View's header,
//! a unit's header line and the project summary's line. Built from the
//! snapshot alone: nothing here starts a process.

use crate::model::{short_id, ProvenanceView, Snapshot, UnitView};
use crate::perfread::InputNow;
use harness_core::perf::budget;
use harness_core::perf::currency::{self, Today};
use harness_core::perf::estimate::{self, Job};
use harness_core::perf::results::{self, Difference, Row, RowKind};
use harness_core::perf::words::{self as words, RowWords, Side};
use harness_core::perf::workloads::WorkloadsState;
use std::collections::BTreeMap;

/// The Speed group's state (its tree label, build note 28).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Group {
    /// No workloads file.
    NoFile,
    /// A file with no workload (the starter).
    NoWorkload,
    /// A file with an error, in its words.
    FileError(String),
    /// Workloads, nothing measured yet.
    NotYetRun,
    /// Only the C alone measured.
    COnly,
    /// `measured` of the `of` verified units have rows.
    Units {
        /// Units with rows.
        measured: usize,
        /// Units measurable now (at least `measured`).
        of: usize,
    },
}

/// Which side a row measures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideKey {
    /// The C alone.
    C,
    /// The program as it stands.
    AsItStands,
    /// A unit.
    Unit(String),
}

/// One stored row, worded.
#[derive(Debug, Clone)]
pub struct SpeedRow {
    /// Its workload.
    pub workload: String,
    /// Its outcome.
    pub outcome: String,
    /// Its words.
    pub words: RowWords,
    /// Why it is out of date; empty when current as far as the cockpit can
    /// tell (the computer and the compilers are not checked here).
    pub out_of_date: Vec<String>,
    /// The same reasons' tokens (`harness_core::perf::currency::REASONS`).
    pub out_of_date_tokens: Vec<&'static str>,
    /// The computer and compilers the row records, in words ("measured on
    /// Apple M3, 15.6 24G84, with rustc 1.94.1 and Apple clang …") — what
    /// the View's "see each row" points to; not checked here.
    pub measured_on: String,
    /// Where the outputs differed: the row's own (behaves-differently), or
    /// the one found before that a later measure did not clear.
    pub difference: Option<Difference>,
    /// `difference` is the one found before.
    pub found_before: bool,
    /// The stored row itself (its runs, metrics and numbers).
    pub row: Row,
}

impl SpeedRow {
    /// The unit's (or any held unit's) Rust changed since the row.
    fn rust_changed(&self) -> bool {
        self.out_of_date
            .iter()
            .any(|w| w.ends_with("'s Rust changed since"))
    }

    /// Measured with the same output as the C, and current.
    fn same_output_now(&self) -> bool {
        self.out_of_date.is_empty() && matches!(self.outcome.as_str(), "measured" | "too-short")
    }

    /// Why a difference may be old, in words (empty when it is the row's
    /// own and current).
    fn difference_age(&self) -> String {
        if self.rust_changed() {
            " — found before the piece's Rust changed — measure this piece again to check".into()
        } else if self.found_before {
            " — found before; the last measure ended another way — measure again to check".into()
        } else if !self.out_of_date.is_empty() {
            format!(
                " — found before ({}) — measure again to check",
                self.out_of_date.join(", ")
            )
        } else {
            String::new()
        }
    }
}

/// What a unit's Speed rows ask of the person (§3.11).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Advice {
    /// Each difference, a fact in words.
    pub differences: Vec<String>,
    /// The next step after a difference: "Compare the outputs; then …".
    pub next: Option<String>,
    /// How to change the unit's Rust, from where it came from.
    pub change: Option<String>,
}

/// How to change a unit's Rust, from its provenance (§3.11 *A slower row's
/// next step*, build notes 22 and 30): Modify the model's attempt and
/// Replace (and back); Hand edit the crate and Replace (and back) — a hand
/// edit alone is recorded, never accepted, so perf would time the same
/// crate —; or, for code the cockpit did not record, commit, edit, verify.
/// Each act named changes the crate perf measures (the unit's verified
/// crate). Without a provider Modify is greyed, in the cockpit's own words.
pub fn change_words(unit: &UnitView, has_provider: bool, ledger_rel: &str) -> String {
    let id = &unit.unit.id;
    if let Some(first) = unit.before_new_rust() {
        return format!("Its Rust stays as it is for now — {first} first");
    }
    let model_made = match &unit.provenance {
        ProvenanceView::Pipeline(a) | ProvenanceView::Steered(a) | ProvenanceView::Chat(a) => {
            Some(a.clone())
        }
        // Several attempts share the crate: the lowest id is named.
        ProvenanceView::Ambiguous(ids) => ids.iter().min().cloned(),
        _ => None,
    };
    if let Some(a) = model_made {
        let a = short_id(&a);
        let modify = format!(
            "Modify {a} with a note about speed (give these numbers), then Accept the new try \
             in place of the Rust in use, measure this piece again — and if it is not \
             faster, Go back to {a}"
        );
        return if has_provider {
            modify
        } else {
            format!(
                "Modify is greyed: {} — with one, {modify}",
                crate::model::NO_PROVIDER
            )
        };
    }
    let in_use = match &unit.provenance {
        ProvenanceView::Human { attempt, .. } => Some(short_id(attempt)),
        _ => None,
    };
    let hand_editable = unit
        .crate_dir
        .as_ref()
        .is_some_and(|d| d.join("src/logic.rs").is_file() && d.join("src/ffi.rs").is_file());
    if let Some(a) = in_use.filter(|_| hand_editable) {
        return format!(
            "Hand edit {id}'s Rust, then Accept the new try in place of the Rust in use and \
             measure this piece again — and if it is not faster, Go back to {a}"
        );
    }
    format!(
        "Commit the piece's Rust first (git) — replacing it deletes it; edit it in your editor, \
         then run {} in a terminal (the cockpit cannot Re-check code it did not record), then \
         measure again",
        harness_core::runtime_view::command_line_for(&format!("verify {id}"), ledger_rel)
    )
}

/// What a raised slower piece's View says when a model made its Rust
/// (docs/SPEED-BUDGET-DESIGN.md §4): its two choices, in one sentence. The
/// act's own card says what Make it faster does.
pub const FASTER_GUIDANCE: &str =
    "Make it faster — ask in chat, or Accept its speed as it is: both are on this piece's menu.";

/// How a slower piece's Rust is made faster when a model made it: the one
/// sentence [`FASTER_GUIDANCE`]. `None` for a hand edit or code no recorded
/// try made, and while no other Rust can be accepted: [`change_words`] says
/// their way. (Without a provider the act
/// is greyed on the menu, which says why.)
pub fn faster_words(unit: &UnitView) -> Option<String> {
    // A model's try made the Rust in use (harness-core's rule): the act
    // continues it.
    (matches!(unit.in_use, Some(Ok(_))) && unit.before_new_rust().is_none())
        .then(|| FASTER_GUIDANCE.to_string())
}

/// A unit's rows.
#[derive(Debug, Clone)]
pub struct UnitSpeed {
    /// The unit.
    pub id: String,
    /// Its rows, in the workloads file's order (as the C's and the program
    /// as it stands's).
    pub rows: Vec<SpeedRow>,
}

impl UnitSpeed {
    /// Its worst row: the worst of its current rows, else the worst of
    /// its out-of-date ones — what its header and the summary name, and
    /// what orders the pieces worst first.
    pub fn worst(&self) -> Option<&SpeedRow> {
        self.rows.iter().min_by(|a, b| {
            a.out_of_date
                .is_empty()
                .cmp(&b.out_of_date.is_empty())
                .reverse()
                .then(words::worst_first(&a.words, &b.words))
        })
    }
}

/// Speed, built from a snapshot.
#[derive(Debug, Clone)]
pub struct SpeedModel {
    /// The group's state.
    pub group: Group,
    /// The C alone's rows, in workload order.
    pub c_rows: Vec<SpeedRow>,
    /// The program as it stands's rows, in workload order.
    pub program_rows: Vec<SpeedRow>,
    /// Units the program as it stands holds / leaves out (by its rows).
    pub held: Vec<String>,
    /// The verified units it left out, with their reasons.
    pub left_out: Vec<(String, String)>,
    /// Each measured unit, worst first.
    pub units: Vec<UnitSpeed>,
    /// Results files that could not be read, in words.
    pub errors: Vec<String>,
    /// The same files by name (`program.json`, `units/<id>.json`, or
    /// `units` for the folder) with the first line of why — for clients
    /// that list them apart (harness-mcp's `unreadable`).
    pub unreadable: Vec<(String, String)>,
    /// Whether the C alone's and the program as it stands's rows were
    /// judged against the C and the units held today: false without facts
    /// (the header says so), when those comparisons are skipped.
    pub program_checked: bool,
    /// Why perf refuses this plan whatever is measurable, in its words (a
    /// plan over [`results::MAX_UNITS`] units): `None` when it does not.
    pub plan_refused: Option<String>,
    /// Units no longer in the plan that still have a results file (the
    /// first names).
    pub orphans: Vec<String>,
    /// How many more such files there are.
    pub orphans_more: usize,
    /// The View's header lines (computers and compilers the rows record).
    pub header: Vec<String>,
    /// A perf run holds the lock now.
    pub measuring: bool,
    /// The units perf would measure now (verified or merged, no interrupted
    /// Accept, verdict green and fresh, the plan's `replaces` still the
    /// verdict's, a crate folder: [`left_out_today`]), in plan order.
    pub measurable: Vec<String>,
    /// Each workload's id and runs a side, in file order.
    pub workloads: Vec<(String, u32)>,
    /// The C's clock time on each workload, in seconds, from its stored
    /// C-alone row, else from the C's runs on another of its rows (for the
    /// estimate).
    pub c_clock: BTreeMap<String, f64>,
    /// Why perf cannot measure, in the words `perf run` refuses with (the
    /// workloads file's state, §3.1): `None` when it can.
    pub blocker: Option<String>,
    /// The ledger folder, root-relative (`migration`, or a tool's), in the
    /// words that name perf's files.
    pub ledger_rel: String,
    /// Each unit's Rust digest today (the snapshot's), for the budget's
    /// judging function (docs/SPEED-BUDGET-DESIGN.md §3).
    pub crates_now: BTreeMap<String, String>,
    /// The speed budget file: none is the normal state; or why it could not
    /// be read.
    pub budget: Result<budget::Budget, String>,
    /// The program against its budget, judged by harness-core's one
    /// function on these rows — what the chat's Speed read says too.
    /// `None` without a workloads file or when the budget file cannot be
    /// read.
    pub assessment: Option<budget::Assessment>,
}

impl SpeedModel {
    /// Everything stored, with today's currency, for the budget's judging
    /// function: the rows of the workloads in the file, at most one per
    /// workload. Without facts the C (and the units the program as it
    /// stands holds) are not judged: no row reads as current against the
    /// budget then. The one construction the cockpit and the chat's Speed
    /// read share, so the two never disagree.
    pub fn program_now(&self) -> budget::ProgramNow<'_> {
        budget::ProgramNow {
            workloads: self.workloads.iter().map(|(id, _)| id.as_str()).collect(),
            as_it_stands: self.known(&self.program_rows),
            units: self
                .units
                .iter()
                .map(|u| budget::UnitNow {
                    id: &u.id,
                    rows: self.known(&u.rows),
                    crate_now: self.crates_now.get(&u.id).map(String::as_str),
                })
                .collect(),
            measurable: (self.program_checked && self.plan_refused.is_none())
                .then_some(self.measurable.as_slice()),
        }
    }

    /// `rows` of the workloads in the file, with their reasons to be out of
    /// date (and, without facts, that the C is not checked).
    fn known<'a>(&self, rows: &'a [SpeedRow]) -> Vec<budget::RowNow<'a>> {
        rows.iter()
            .filter(|r| self.workloads.iter().any(|(id, _)| *id == r.workload))
            .map(|r| {
                let mut out_of_date = r.out_of_date.clone();
                if !self.program_checked {
                    out_of_date.push("the C not checked (not scanned)".into());
                }
                budget::RowNow {
                    row: &r.row,
                    out_of_date,
                }
            })
            .collect()
    }

    /// How unit `id` stands against the budget, when it is raised or
    /// accepted.
    pub fn standing(&self, id: &str) -> Option<&budget::UnitStanding> {
        self.assessment
            .as_ref()?
            .units
            .iter()
            .find(|u| u.unit == id)
    }

    /// The program's reading on `workload` when `side`'s row is the one it
    /// rests on (the program as it stands's, or the one piece measured).
    pub fn reading_of(&self, side: &SideKey, workload: &str) -> Option<&budget::WorkloadReading> {
        let a = self.assessment.as_ref()?;
        a.workloads.iter().find(|w| {
            w.workload == workload
                && match (&w.source, side) {
                    (budget::Source::AsItStands, SideKey::AsItStands) => true,
                    (budget::Source::OnePiece(one), SideKey::Unit(id)) => one == id,
                    _ => false,
                }
        })
    }

    /// The acceptance `perf accept` would record for unit `id` now, or why
    /// it would refuse (the same function, on the same rows).
    pub fn accept_preview(&self, id: &str) -> Result<budget::Accepted, budget::AcceptRefusal> {
        let p = self.program_now();
        let u = p
            .units
            .iter()
            .find(|u| u.id == id)
            .ok_or(budget::AcceptRefusal::NotMeasured)?;
        budget::accept_entry(u, "")
    }

    /// The program as it stands's largest current "slower" figure, with its
    /// workload: the budget picker's context line (fix 15 of the newcomer
    /// walk). `None` when it is measured slower nowhere today.
    pub fn program_slowest(&self) -> Option<(String, f64)> {
        self.program_rows
            .iter()
            .filter(|r| r.out_of_date.is_empty() && r.words.answer == "slower")
            .filter_map(|r| r.words.shift.map(|(x, _, _)| (r.workload.clone(), x)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Where unit `id` is surely slower than the C today, with its own
    /// estimate, the largest first (the Accept dialog's `Today:` line).
    pub fn slower_today(&self, id: &str) -> Vec<(String, f64)> {
        let p = self.program_now();
        let mut on = p
            .units
            .iter()
            .find(|u| u.id == id)
            .map(|u| u.surely_slower())
            .unwrap_or_default();
        on.sort_by(|a, b| b.1.total_cmp(&a.1));
        on
    }

    /// The workloads where the program is not sure against the budget and
    /// 31 runs could tell (fewer runs so far, not timed on the slower
    /// cores), with the side whose row it is — the budget's own ask for
    /// more runs.
    pub fn budget_more_runs(&self) -> Option<(SideKey, Vec<String>)> {
        let a = self.assessment.as_ref()?;
        let mut side = None;
        let mut out = Vec::new();
        for w in &a.workloads {
            let Some(band) = w.band.as_ref() else {
                continue;
            };
            if w.reading != budget::Reading::NotSure
                || band.slow_cores.is_some()
                || band.runs >= harness_core::perf::stats::MAX_RUNS as u32
            {
                continue;
            }
            let s = match &w.source {
                budget::Source::AsItStands => SideKey::AsItStands,
                budget::Source::OnePiece(id) => SideKey::Unit(id.clone()),
                budget::Source::Missing => continue,
            };
            if side.as_ref().is_some_and(|x| *x != s) {
                continue;
            }
            side = Some(s);
            out.push(w.workload.clone());
        }
        side.map(|s| (s, out))
    }

    /// The workloads `side`'s Measure again with 31 runs measures: those
    /// its rows ask for ([`Self::more_runs`]), and those the budget is not
    /// sure about on that side, in file order.
    pub fn runs_again(&self, side: &SideKey) -> Vec<String> {
        let mine = self.more_runs(side);
        let budget = self
            .budget_more_runs()
            .filter(|(s, _)| s == side)
            .map(|(_, w)| w)
            .unwrap_or_default();
        self.workloads
            .iter()
            .map(|(id, _)| id)
            .filter(|id| mine.contains(id) || budget.contains(id))
            .cloned()
            .collect()
    }

    /// The tree's label, at most 19 columns (§3.11, build note 28).
    pub fn label(&self) -> String {
        match &self.group {
            Group::NoFile => "Speed — not set up".into(),
            Group::NoWorkload => "Speed (no workload)".into(),
            Group::FileError(_) => "Speed (file error)".into(),
            Group::NotYetRun => "Speed (not yet run)".into(),
            Group::COnly => "Speed (C only)".into(),
            Group::Units { measured, of } => format!("Speed ({measured} of {of})"),
        }
    }

    /// The workloads whose `side` rows ask to be measured again with 31
    /// runs (could not tell, "probably", a close call), in file order.
    pub fn more_runs(&self, side: &SideKey) -> Vec<String> {
        let rows: &[SpeedRow] = match side {
            SideKey::C => &[],
            SideKey::AsItStands => &self.program_rows,
            SideKey::Unit(id) => self.unit(id).map_or(&[][..], |u| &u.rows),
        };
        self.workloads
            .iter()
            .map(|(id, _)| id)
            .filter(|id| {
                rows.iter()
                    .any(|r| r.workload == **id && r.words.offers_more_runs)
            })
            .cloned()
            .collect()
    }

    /// The workloads whose C-alone row was measured on a busy computer (its
    /// words carry the mark), in the rows' order.
    pub fn busy_c(&self) -> Vec<String> {
        self.c_rows
            .iter()
            .filter(|r| r.words.busy.is_some())
            .map(|r| r.workload.clone())
            .collect()
    }

    /// What a perf command over `only` (all workloads when `None`) at
    /// `runs` (each workload's own when `None`) measures, for its estimate.
    pub fn job(
        &self,
        only: Option<&[String]>,
        runs: Option<u32>,
        c_alone: bool,
        rows: u32,
        crates: u32,
        links: u32,
    ) -> Job {
        Job {
            workloads: self
                .workloads
                .iter()
                .filter(|(id, _)| only.is_none_or(|o| o.contains(id)))
                .map(|(id, n)| (runs.unwrap_or(*n), self.c_clock.get(id).copied()))
                .collect(),
            c_alone,
            rows,
            crates,
            links,
        }
    }

    /// What `unit`'s rows ask of the person: each difference as a fact
    /// and its next step, or a slower row's next step; and how to change
    /// the unit's Rust. `has_provider`: a model can Modify.
    pub fn advice(&self, unit: &UnitView, has_provider: bool) -> Advice {
        let id = &unit.unit.id;
        let mut advice = Advice::default();
        let Some(u) = self.unit(id) else {
            return advice;
        };
        for r in &u.rows {
            let Some(d) = &r.difference else {
                continue;
            };
            advice.differences.push(format!(
                "With {id}'s Rust the program {} on {} — verify does not run this workload{}",
                words::difference_words(d),
                r.workload,
                r.difference_age()
            ));
        }
        if !advice.differences.is_empty() {
            advice.next = Some(
                "Compare the outputs; then change the piece's Rust (below) and measure this piece \
                 again"
                    .into(),
            );
            advice.change = Some(change_words(unit, has_provider, &self.ledger_rel));
        } else if u
            .rows
            .iter()
            .any(|r| r.out_of_date.is_empty() && r.words.answer == "slower")
        {
            // A slower row: a model's Rust is made faster by the act
            // (docs/SPEED-BUDGET-DESIGN.md §4); a hand edit's as before. The
            // View says it only while the piece is raised and nothing waits.
            advice.change = Some(
                faster_words(unit)
                    .unwrap_or_else(|| change_words(unit, has_provider, &self.ledger_rel)),
            );
        }
        advice
    }

    /// The workloads on which `side`'s rows hold a difference whose outputs
    /// were kept, in the rows' order.
    pub fn comparable(&self, side: &SideKey) -> Vec<String> {
        let rows: &[SpeedRow] = match side {
            SideKey::C => &[],
            SideKey::AsItStands => &self.program_rows,
            SideKey::Unit(id) => self.unit(id).map_or(&[][..], |u| &u.rows),
        };
        rows.iter()
            .filter(|r| r.difference.as_ref().is_some_and(|d| !d.kept.is_empty()))
            .map(|r| r.workload.clone())
            .collect()
    }

    /// The row of `side` on `workload`.
    pub fn row(&self, side: &SideKey, workload: &str) -> Option<&SpeedRow> {
        let rows: &[SpeedRow] = match side {
            SideKey::C => &self.c_rows,
            SideKey::AsItStands => &self.program_rows,
            SideKey::Unit(id) => self.unit(id).map_or(&[][..], |u| &u.rows),
        };
        rows.iter().find(|r| r.workload == workload)
    }

    /// The program as it stands's differences, each a fact for its heading
    /// and the summary, with what tells which unit it is: "no unit's Rust
    /// differs alone" only when every held unit's own row on that workload
    /// is current and measured the same; else the commands that would
    /// measure the missing ones.
    pub fn program_differences(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for r in &self.program_rows {
            let Some(d) = &r.difference else {
                continue;
            };
            let fact = format!(
                "With the program as it stands ({}) the program {} on {}{}",
                self.held.join(", "),
                words::difference_words(d),
                r.workload,
                r.difference_age()
            );
            let missing: Vec<&String> = self
                .held
                .iter()
                .filter(|id| {
                    !self
                        .row(&SideKey::Unit((*id).clone()), &r.workload)
                        .is_some_and(SpeedRow::same_output_now)
                })
                .collect();
            let which = if missing.is_empty() {
                format!(
                    "no piece's Rust differs alone — {}",
                    harness_core::perf::budget::TOGETHER
                )
            } else {
                format!(
                    "to find which piece, measure each alone: {}",
                    missing
                        .iter()
                        .map(|id| {
                            harness_core::runtime_view::command_line_for(
                                &format!("perf run --unit {id} --workload {}", r.workload),
                                &self.ledger_rel,
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("; ")
                )
            };
            out.push((fact, which));
        }
        out
    }

    /// A unit's rows.
    pub fn unit(&self, id: &str) -> Option<&UnitSpeed> {
        self.units.iter().find(|u| u.id == id)
    }

    /// A unit's header (§3.11, build note 16): `Speed: <short> on
    /// <workload>` — the short form without its interval or "· parallel" —
    /// and, on its own line, the interval (whether or not the 26-column
    /// short form had room for it), "parallel" when the row uses several
    /// cores, "k of n workloads" and "out of date" — each within 54 columns.
    pub fn unit_header(&self, id: &str) -> Option<(String, String)> {
        let u = self.unit(id)?;
        let worst = u.worst()?;
        let short = worst.words.short.as_str();
        let short = short.strip_suffix(" · parallel").unwrap_or(short);
        let (head, _) = split_interval(short);
        let first = format!("Speed: {head} on {}", worst.workload);
        let n = u.rows.len();
        let alike = u
            .rows
            .iter()
            .filter(|r| r.words.answer == worst.words.answer)
            .count();
        let mut second: Vec<String> = Vec::new();
        if let Some(i) = headline_interval(&worst.words) {
            second.push(i.to_string());
        }
        if is_parallel(&worst.words) {
            second.push("parallel".into());
        }
        second.push(format!(
            "{alike} of {n} workload{}",
            if n == 1 { "" } else { "s" }
        ));
        if !worst.out_of_date.is_empty() {
            second.push("out of date".into());
        }
        Some((cut(&first, 54), cut(&second.join(" · "), 54)))
    }

    /// The project summary's line (§3.11), or `None` without a workloads
    /// file.
    pub fn summary_line(&self) -> Option<String> {
        match &self.group {
            Group::NoFile => None,
            Group::NoWorkload => Some("Speed: add a workload — see Speed".into()),
            Group::FileError(_) => {
                Some("Speed: the workloads file has an error — see Speed".into())
            }
            Group::NotYetRun => Some("Speed: not measured yet — see Speed".into()),
            Group::COnly => Some("Speed: only the C measured so far — see Speed".into()),
            Group::Units { measured, of } => {
                let mut counts: Vec<(&'static str, usize)> = Vec::new();
                let mut bump = |key: &'static str| match counts.iter_mut().find(|(k, _)| *k == key)
                {
                    Some((_, n)) => *n += 1,
                    None => counts.push((key, 1)),
                };
                let mut stale = 0;
                for u in &self.units {
                    let Some(worst) = u.worst() else {
                        continue;
                    };
                    bump(summary_kind(worst.words.answer));
                    if u.rows.iter().any(|r| is_parallel(&r.words)) {
                        bump("parallel");
                    }
                    if u.rows.iter().any(|r| !r.out_of_date.is_empty()) {
                        stale += 1;
                    }
                }
                let mut text = format!(
                    "Speed: {measured} of {of} piece{} measured",
                    if *of == 1 { "" } else { "s" }
                );
                if !counts.is_empty() {
                    text.push_str(" — ");
                    let parts: Vec<String> = counts
                        .iter()
                        .map(|(k, n)| match (*k, *n) {
                            ("behaves differently", n) if n > 1 => {
                                format!("{n} behave differently")
                            }
                            (k, n) => format!("{n} {k}"),
                        })
                        .collect();
                    text.push_str(&parts.join(", "));
                }
                if stale > 0 {
                    text.push_str(&format!(" · {stale} out of date"));
                }
                text.push_str(" — see Speed");
                Some(text)
            }
        }
    }
}

/// What the Speed View says of a row during a measurement the cockpit
/// started, and after it until the next one starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowMark {
    /// Nothing: the row as stored.
    None,
    /// The run will measure it again and has not reached it yet: it is
    /// from before.
    Earlier,
    /// The run is measuring it now, with the progress its lines give
    /// ("timed run 5 of 30"), when they give one.
    Measuring(Option<String>),
    /// The run replaced it, and the row before was comparable and read
    /// otherwise: what it said ("slower 63 %").
    Was(String),
}

/// Which row a running measurement is on, from its progress lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InProgress {
    /// The side it measures.
    pub side: SideKey,
    /// The workload.
    pub workload: String,
    /// How far it is ("timed run 5 of 30"), when the line says.
    pub progress: Option<String>,
}

impl InProgress {
    /// From one of `perf run`'s progress lines: `perf: <who> on <workload>
    /// — timed run 5 of 30…` (also `— checking it ends the same way
    /// twice…`, and `— C, <who>, C…`, its first runs, which give no
    /// progress), where `<who>` is "the C", "the program as it stands" or a
    /// piece's id. `None` for every other line (the answer once a row is
    /// done, a build, "keep the computer quiet", …): those do not move it.
    pub fn of_message(text: &str) -> Option<InProgress> {
        let rest = text.strip_prefix("perf: ")?;
        let (left, what) = rest.split_once(" — ")?;
        let (who, workload) = left.rsplit_once(" on ")?;
        let plain = |s: &str| !s.is_empty() && !s.contains(char::is_whitespace);
        if !plain(workload) {
            return None;
        }
        let side = match who {
            "the C" => SideKey::C,
            "the program as it stands" => SideKey::AsItStands,
            id if plain(id) => SideKey::Unit(id.to_string()),
            _ => return None,
        };
        let what = what.trim_end_matches('…').trim_end();
        let progress = if what.starts_with("timed run ")
            || what.starts_with("checking it ends the same way twice")
        {
            Some(what.to_string())
        } else if what.starts_with("C, ") && what.ends_with(", C") {
            None
        } else {
            return None;
        };
        Some(InProgress {
            side,
            workload: workload.to_string(),
            progress,
        })
    }
}

/// A measurement the cockpit started: the rows it will measure again, as
/// they were when it started. Kept in the cockpit's memory only (the
/// stored files keep one row per side and workload, never the one before)
/// until the next measurement starts or the cockpit closes.
#[derive(Debug, Clone)]
pub struct Rerun {
    /// The ledger it measures (a tool's rows are not another's).
    pub ledger_rel: String,
    /// Every side and workload it will measure.
    pub planned: Vec<(SideKey, String)>,
    /// The rows those had when it started.
    pub earlier: Vec<(SideKey, SpeedRow)>,
    /// It has not ended yet.
    pub running: bool,
}

impl Rerun {
    /// A measurement of `sides` on `workloads` (every workload of the file
    /// when `None`), the rows `model` holds now kept as the earlier ones.
    pub fn new(model: &SpeedModel, sides: &[SideKey], workloads: Option<&[String]>) -> Rerun {
        let mut planned = Vec::new();
        let mut earlier = Vec::new();
        for side in sides {
            for (w, _) in &model.workloads {
                if workloads.is_some_and(|only| !only.contains(w)) {
                    continue;
                }
                if planned.iter().any(|(s, x)| s == side && x == w) {
                    continue;
                }
                planned.push((side.clone(), w.clone()));
                if let Some(row) = model.row(side, w) {
                    earlier.push((side.clone(), row.clone()));
                }
            }
        }
        Rerun {
            ledger_rel: model.ledger_rel.clone(),
            planned,
            earlier,
            running: true,
        }
    }

    /// What `side`'s stored `row` says now, in `model`, while the run is on
    /// `now` (when it is running and its lines said where it is).
    pub fn mark(
        &self,
        model: &SpeedModel,
        side: &SideKey,
        row: &SpeedRow,
        now: Option<&InProgress>,
    ) -> RowMark {
        if model.ledger_rel != self.ledger_rel
            || !self
                .planned
                .iter()
                .any(|(s, w)| s == side && *w == row.workload)
        {
            return RowMark::None;
        }
        let Some(before) = self
            .earlier
            .iter()
            .find(|(s, r)| s == side && r.workload == row.workload)
            .map(|(_, r)| r)
        else {
            // A row the run made where there was none: nothing to compare.
            return RowMark::None;
        };
        if before.row != row.row {
            return was(before, row).map_or(RowMark::None, RowMark::Was);
        }
        if !self.running {
            return RowMark::None;
        }
        match now {
            Some(n) if n.side == *side && n.workload == row.workload => {
                RowMark::Measuring(n.progress.clone())
            }
            _ => RowMark::Earlier,
        }
    }
}

/// An answer's short form as a `was` gives it: without its interval nor
/// "· parallel"; every can't-tell kind as "can't tell".
fn was_words(w: &RowWords) -> String {
    if w.answer.starts_with("cant-tell") {
        return "can't tell".into();
    }
    let short = w.short.as_str();
    let short = short.strip_suffix(" · parallel").unwrap_or(short);
    split_interval(short).0.to_string()
}

/// What `before` said, when `after` replaced it and the two compare: the
/// row before was measured and recorded the same workload, the same C and
/// the same computer (only the Rust differs) — `None` otherwise, or when
/// both read the same.
fn was(before: &SpeedRow, after: &SpeedRow) -> Option<String> {
    let (b, a) = (&before.row.inputs, &after.row.inputs);
    let comparable = before.row.outcome == "measured"
        && b.workload == a.workload
        && b.program == a.program
        && b.computer == a.computer;
    if !comparable {
        return None;
    }
    let (then, now) = (was_words(&before.words), was_words(&after.words));
    (then != now).then_some(then)
}

/// The summary's word for a unit's worst answer.
fn summary_kind(answer: &str) -> &'static str {
    match answer {
        "slower" => "slower",
        "probably-slower" => "probably slower",
        "close-call-slower" | "close-call-faster" => "close call",
        "about-as-fast" => "about as fast",
        "probably-faster" => "probably faster",
        "faster" => "faster",
        "behaves-differently" => "behaves differently",
        "no-clear-difference" => "no clear difference",
        "too-short" | "cant-tell-short-run" => "too short",
        a if a.starts_with("cant-tell") => "can't tell",
        _ => "not measured",
    }
}

/// A row that "uses several cores".
pub fn is_parallel(w: &RowWords) -> bool {
    w.details
        .iter()
        .any(|d| d.starts_with("uses several cores"))
}

/// The computer and compilers `row` records, in words (each value through
/// `safe_line`): what tells rows from different computers apart.
fn measured_on(row: &Row) -> String {
    let safe = |s: &str| harness_core::text::safe_line(s).to_string();
    let c = &row.inputs.computer;
    let mut compilers = Vec::new();
    if let Some(r) = &row.inputs.compilers.rustc {
        compilers.push(safe(r.split(" (").next().unwrap_or(r)));
    }
    compilers.push(safe(&row.inputs.compilers.cc));
    format!(
        "measured on {}, {} {}, with {}",
        safe(&c.cpu),
        safe(&c.os),
        safe(&c.build),
        compilers.join(" and ")
    )
}

/// The interval a time answer's headline gives — `(4.1–8.3 %)`, or
/// `(3.6–3.8×)` at 2× and more — the same text the words made; `None` for
/// an answer without one (about as fast, no clear difference, can't tell).
fn headline_interval(w: &RowWords) -> Option<&str> {
    if !matches!(
        w.answer,
        "slower"
            | "faster"
            | "probably-slower"
            | "probably-faster"
            | "close-call-slower"
            | "close-call-faster"
    ) {
        return None;
    }
    let start = w.headline.find(" (")? + 1;
    let len = w.headline[start..].find(')')? + 1;
    Some(&w.headline[start..start + len])
}

/// A short form split into its words and its parenthesised interval
/// (`slower 6.2 % (4.1–8.3 %)` → `slower 6.2 %`, `(4.1–8.3 %)`).
pub fn split_interval(short: &str) -> (&str, Option<&str>) {
    match short.rfind(" (") {
        Some(i) if short.ends_with(')') => (&short[..i], Some(&short[i + 1..])),
        _ => (short, None),
    }
}

fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let mut s: String = text.chars().take(width.saturating_sub(1)).collect();
    s.push('…');
    s
}

/// Why perf would leave a verified or merged unit out today, as its
/// `left_out` reason — §3.2's selection, every condition perf's own
/// checks (build note 24): an interrupted Accept, a verdict not green and
/// fresh, the plan's `replaces` no longer the verdict's, no crate folder.
/// `None`: perf would measure it. Built from what the snapshot holds:
/// nothing more is read.
pub fn left_out_today(u: &UnitView) -> Option<&'static str> {
    if u.report.promotion_interrupted.is_some() {
        return Some("accept-interrupted");
    }
    if !u.report.fresh_green() {
        return Some("not-fresh");
    }
    match &u.verdict {
        Some(v) if v.inputs.replaces != u.unit.oracle_param_list("replaces") => {
            return Some("replaces-changed")
        }
        Some(_) => {}
        None => return Some("not-fresh"),
    }
    if u.crate_dir.is_none() {
        return Some("not-fresh");
    }
    None
}

/// Build Speed from `snapshot`.
pub fn build(snapshot: &Snapshot) -> SpeedModel {
    let perf = &snapshot.perf;
    let perf_dir = harness_core::perf::perf_dir(&snapshot.ledger());
    let mut model = SpeedModel {
        group: Group::NoFile,
        c_rows: Vec::new(),
        program_rows: Vec::new(),
        held: Vec::new(),
        left_out: Vec::new(),
        units: Vec::new(),
        errors: perf.errors.clone(),
        unreadable: perf
            .errors
            .iter()
            .map(|e| {
                let at = perf_dir.join(results::UNITS_DIR);
                (results::UNITS_DIR.to_string(), reason_only(e, &at))
            })
            .collect(),
        program_checked: snapshot.facts_state.is_some(),
        plan_refused: None,
        orphans: perf.orphans.clone(),
        orphans_more: perf.orphans_more,
        header: Vec::new(),
        measuring: perf.measuring,
        measurable: Vec::new(),
        workloads: Vec::new(),
        c_clock: BTreeMap::new(),
        blocker: None,
        ledger_rel: snapshot.ledger_rel(),
        crates_now: perf.crates.clone(),
        budget: perf.budget.clone(),
        assessment: None,
    };
    let workloads = match &perf.workloads {
        Ok(WorkloadsState::Ready(w)) => w,
        Ok(state) => {
            model.blocker = state.cockpit_blocker(&model.ledger_rel);
            model.group = match state {
                WorkloadsState::NoWorkload => Group::NoWorkload,
                WorkloadsState::Invalid(e) => Group::FileError(e.to_string()),
                _ => Group::NoFile,
            };
            return model;
        }
        // A file perf cannot load at all: its error, as `perf run` prints it.
        Err(e) => {
            model.blocker = Some(e.clone());
            model.group = Group::FileError(e.clone());
            return model;
        }
    };
    let order = |id: &str| {
        workloads
            .workloads
            .iter()
            .position(|w| w.id == id)
            .unwrap_or(usize::MAX)
    };
    let input_of = |id: &str| workloads.get(id).and_then(|w| w.input.clone());
    let program_name = snapshot.program_name.clone();
    let crate_digest = |id: &str| perf.crates.get(id).cloned();
    let measurable: Vec<String> = snapshot
        .units
        .iter()
        .filter(|u| {
            matches!(
                u.unit.status,
                harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
            )
        })
        .filter(|u| left_out_today(u).is_none())
        .map(|u| u.unit.id.clone())
        .collect();
    // perf refuses a plan over its slots by name, before it selects
    // anything (§3.2): then no unit is measurable, in those words.
    if perf.plan_units.len() > results::MAX_UNITS {
        model.plan_refused = Some(format!(
            "perf measures a plan of at most {} units — this plan has {}",
            results::MAX_UNITS,
            perf.plan_units.len()
        ));
    } else {
        model.measurable = measurable.clone();
    }
    // Without facts the snapshot holds no unit at all: which units the
    // program as it stands holds today is not known, so those rules are
    // skipped (`None`) — never "left out now" for every held unit — and the
    // header says they are not checked, with the C.
    let units_known = snapshot.facts_state.is_some();
    let ledger_rel = snapshot.ledger_rel();
    let tool = harness_core::runtime_view::tool_of(&ledger_rel).map(str::to_string);
    model.workloads = workloads
        .workloads
        .iter()
        .map(|w| (w.id.clone(), w.runs))
        .collect();
    let word =
        |row: &Row, side: Side<'_>, kind: RowKind, replaces: Option<Vec<String>>| -> SpeedRow {
            let input = input_of(&row.workload);
            let words = words::words(
                row,
                &words::Context {
                    side,
                    workload: &row.workload,
                    input: input.as_deref(),
                    tool: tool.as_deref(),
                },
            );
            let today_workload = match perf.inputs.get(&row.workload) {
                Some(InputNow::Digest(d)) => Some(d.clone()),
                Some(InputNow::WhileMeasuring) | Some(InputNow::TooLarge) => {
                    Some(row.inputs.workload.clone())
                }
                _ => None,
            };
            // Without facts the C cannot be hashed here: only that one
            // comparison is skipped (the header says so) — the workload, the
            // recipe, the launcher and the Rust are still judged.
            let program_today = perf.program_now.as_deref().unwrap_or(&row.inputs.program);
            let today = Today {
                workload: today_workload.as_deref(),
                program: program_today,
                crate_digest: &crate_digest,
                replaces: replaces.as_deref(),
                program_name: &program_name,
                measurable: units_known.then_some(measurable.as_slice()),
                computer: None,
                compilers: None,
            };
            let mut why: Vec<currency::Reason> = currency::reasons(row, kind, &today);
            let reason = |token: &'static str, words: String| currency::Reason { token, words };
            match perf.inputs.get(&row.workload) {
                Some(InputNow::WhileMeasuring) => {
                    why.push(reason("measuring", "can't check while measuring".into()))
                }
                Some(InputNow::TooLarge) => why.push(reason(
                    "too-large",
                    "can't check: inputs too large to hash here".into(),
                )),
                Some(InputNow::Unusable(unusable)) => {
                    if let Some(input) = &input {
                        why.retain(|r| r.token != "workload-gone");
                        why.push(reason("input-unusable", unusable.words(input)));
                    }
                }
                _ => {}
            }
            let out_of_date_tokens = why.iter().map(|r| r.token).collect();
            let out_of_date = why.into_iter().map(|r| r.words).collect();
            SpeedRow {
                workload: row.workload.clone(),
                outcome: row.outcome.clone(),
                words,
                out_of_date,
                out_of_date_tokens,
                measured_on: measured_on(row),
                difference: row
                    .first_difference
                    .clone()
                    .or_else(|| row.found_before.clone()),
                found_before: row.first_difference.is_none() && row.found_before.is_some(),
                row: row.clone(),
            }
        };
    let mut computers: Vec<String> = Vec::new();
    let mut compilers: Vec<String> = Vec::new();
    let mut runs: Vec<u32> = Vec::new();
    let mut note = |row: &Row| {
        let c = harness_core::text::safe_line(&row.inputs.computer.cpu).to_string();
        if !computers.contains(&c) {
            computers.push(c);
        }
        if let Some(r) = &row.inputs.compilers.rustc {
            let v = r.split_whitespace().nth(1).unwrap_or(r).to_string();
            if !compilers.contains(&v) {
                compilers.push(v);
            }
        }
        if let Some(n) = row.runs {
            if !runs.contains(&n) {
                runs.push(n);
            }
        }
    };
    match &perf.program {
        Ok(Some(p)) => {
            for r in &p.c_alone {
                note(r);
                if let Some(c) = estimate::c_clock(r) {
                    model.c_clock.insert(r.workload.clone(), c);
                }
                model.c_rows.push(word(r, Side::C, RowKind::CAlone, None));
            }
            for r in &p.as_it_stands {
                note(r);
                model
                    .program_rows
                    .push(word(r, Side::AsItStands, RowKind::AsItStands, None));
                for u in r.inputs.units.iter().flatten() {
                    if !model.held.contains(&u.id) {
                        model.held.push(u.id.clone());
                    }
                }
                for l in r.inputs.left_out.iter().flatten() {
                    if !model.left_out.iter().any(|(id, _)| *id == l.id) {
                        model.left_out.push((l.id.clone(), l.reason.clone()));
                    }
                }
            }
        }
        Ok(None) => {}
        Err(e) => {
            model.errors.push(format!(
                "program.json cannot be read: {}",
                harness_core::text::safe_line(e)
            ));
            model.unreadable.push((
                results::PROGRAM_FILE.to_string(),
                reason_only(e, &results::program_path(&perf_dir)),
            ));
        }
    }
    model.c_rows.sort_by_key(|r| order(&r.workload));
    model.program_rows.sort_by_key(|r| order(&r.workload));
    // Every plan unit perf's files were read for — also without facts, when
    // the snapshot holds no unit: its rows are shown, judged on all but
    // what needs the plan's unit today (its `replaces`, skipped then).
    for (id, file) in perf
        .plan_units
        .iter()
        .filter_map(|id| perf.units.get(id).map(|f| (id, f)))
    {
        match file {
            Ok(file) => {
                let replaces = snapshot
                    .unit(id)
                    .map(|u| u.unit.oracle_param_list("replaces"));
                let mut rows: Vec<SpeedRow> = file
                    .rows
                    .iter()
                    .map(|r| {
                        note(r);
                        word(r, Side::Unit(id), RowKind::Unit, replaces.clone())
                    })
                    .collect();
                // In the workloads file's order, as every other group: a
                // person reads down a column.
                rows.sort_by_key(|r| order(&r.workload));
                if !rows.is_empty() {
                    model.units.push(UnitSpeed {
                        id: id.clone(),
                        rows,
                    });
                }
            }
            Err(e) => {
                model.errors.push(format!(
                    "{id}'s results cannot be read: {}",
                    harness_core::text::safe_line(e)
                ));
                model.unreadable.push((
                    format!("{}/{id}.json", results::UNITS_DIR),
                    reason_only(e, &results::unit_path(&perf_dir, id)),
                ));
            }
        }
    }
    // A workload with no C-alone row (only units measured so far) takes the
    // C's time from the C's runs on its other rows, as the CLI's 31-run
    // words do (§6: "from its last stored rows"); one with a C-alone row
    // takes the least of them all (fix 3 of the newcomer walk).
    more_c_clocks(
        &mut model.c_clock,
        model
            .program_rows
            .iter()
            .chain(model.units.iter().flat_map(|u| &u.rows))
            .map(|r| &r.row),
    );
    model.units.sort_by(|a, b| match (a.worst(), b.worst()) {
        (Some(x), Some(y)) => words::worst_first(&x.words, &y.words),
        _ => std::cmp::Ordering::Equal,
    });
    model.group = if model.units.is_empty() && model.program_rows.is_empty() {
        if model.c_rows.is_empty() {
            Group::NotYetRun
        } else {
            Group::COnly
        }
    } else {
        // Measured: a unit with a row perf timed or ran (not only set-up
        // rows, which say "not measured"); of: those measurable today and
        // every unit with rows.
        let measured = model
            .units
            .iter()
            .filter(|u| u.rows.iter().any(|r| !results::is_set_up(&r.outcome)))
            .count();
        let of = model
            .units
            .iter()
            .filter(|u| !measurable.contains(&u.id))
            .count()
            + measurable.len();
        Group::Units { measured, of }
    };
    let on = match computers.len() {
        0 => String::new(),
        1 => format!("measured on {}", computers[0]),
        n => format!("measured on {n} kinds of computer"),
    };
    let with = match compilers.len() {
        0 => String::new(),
        1 => format!(" with rustc {}", compilers[0]),
        n => format!(" with {n} compilers"),
    };
    // Rows from different computers or compilers: each row names its own
    // (its details), said once.
    let with = if computers.len() > 1 || compilers.len() > 1 {
        format!("{with} — see each row")
    } else {
        with
    };
    let each = match runs.as_slice() {
        [n] => format!(" · {n} runs each"),
        _ => String::new(),
    };
    if !on.is_empty() {
        model.header.push(format!(
            "{on}{with} · built the way the judge builds them{each} · compares what the program \
             prints and how it ends"
        ));
        if perf.program_now.is_none() {
            // The program as it stands' rows also lose the rules about the
            // units they hold (`units_known`): said in the same line. Scan
            // is the cockpit's own act: no command on screen.
            model.header.push(if model.program_rows.is_empty() {
                "the C is not checked here: not scanned — Scan the project".to_string()
            } else {
                "the C and the pieces the program as it stands holds are not checked here: not \
                 scanned — Scan the project"
                    .to_string()
            });
        }
    }
    // The program against its budget, from the rows just built.
    model.assessment = match &model.budget {
        Ok(b) => Some(budget::assess(&model.program_now(), b)),
        Err(_) => None,
    };
    model
}

/// The first line of an error's words.
fn first_line(e: &str) -> String {
    e.lines().next().unwrap_or_default().to_string()
}

/// The first line of why the file at `path` could not be read, without
/// the "results file: <path>: " head the reader puts first (nor a bare
/// "<path>: ", nor the "<path> " before a too-new file's words): the file
/// is named apart, so a deep path never crowds the reason out of a capped
/// field.
fn reason_only(e: &str, path: &std::path::Path) -> String {
    let line = first_line(e);
    let rest = line.strip_prefix("results file: ").unwrap_or(&line);
    let at = path.display().to_string();
    match rest.strip_prefix(at.as_str()) {
        Some(why) => why
            .strip_prefix(": ")
            .or_else(|| why.strip_prefix(' '))
            .unwrap_or(why)
            .to_string(),
        None => rest.to_string(),
    }
}

/// Each workload's C clock time from `rows` whose C runs give one: the
/// least of them and the one `c_clock` holds
/// ([`estimate::least_clock`]: a C-alone row measured on a busy computer
/// reads longer than the C's runs interleaved with a later row).
fn more_c_clocks<'a>(c_clock: &mut BTreeMap<String, f64>, rows: impl Iterator<Item = &'a Row>) {
    for r in rows {
        if let Some(c) = estimate::c_clock(r) {
            let least = estimate::least_clock(c_clock.get(&r.workload).copied(), c);
            c_clock.insert(r.workload.clone(), least);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workload_without_a_c_alone_row_takes_the_cs_time_from_its_other_rows() {
        // A unit's row on big-text, its C runs at 1.3 s of clock time; no
        // row at all on many-small.
        let row: Row = serde_json::from_value(serde_json::json!({
            "workload": "big-text",
            "outcome": "measured",
            "inputs": {
                "workload": "x", "program": "x", "program_name": "tool",
                "recipe": "r", "launcher": "l",
                "computer": {"os": "15.6", "build": "b", "arch": "arm64", "cpu": "Apple M3",
                             "two_kinds": true, "fast_cores": 8},
                "compilers": {"cc": "cc"}
            },
            "c": (0..5).map(|_| serde_json::json!({"wall_us": 1_300_000, "end": "exit 0"}))
                .collect::<Vec<_>>()
        }))
        .expect("a row");
        let mut c_clock = BTreeMap::new();
        more_c_clocks(&mut c_clock, [&row].into_iter());
        assert_eq!(c_clock.get("big-text"), Some(&1.3));
        assert_eq!(c_clock.get("many-small"), None);
        // A C-alone row's longer time (measured on a busy computer) gives
        // way to the C's runs interleaved with a later row (fix 3).
        let mut c_clock = BTreeMap::from([("big-text".to_string(), 2.0)]);
        more_c_clocks(&mut c_clock, [&row].into_iter());
        assert_eq!(c_clock.get("big-text"), Some(&1.3));
        // A shorter one is kept.
        let mut c_clock = BTreeMap::from([("big-text".to_string(), 1.0)]);
        more_c_clocks(&mut c_clock, [&row].into_iter());
        assert_eq!(c_clock.get("big-text"), Some(&1.0));
        // So a unit's dialog, and its 31-run one, give seconds, not runs.
        let job = Job {
            workloads: vec![(31, Some(1.3))],
            c_alone: false,
            rows: 1,
            crates: 1,
            links: 1,
        };
        assert_eq!(job.estimate(), estimate::Estimate::Seconds(109));
    }

    /// The program as it stands' rows without facts (§3.9): the snapshot
    /// holds no unit then, so which units it holds today is not known — no
    /// held unit is said to be left out, and the header says those units
    /// are not checked, with the C. With facts the rule still holds: u001
    /// set to pending is left out now.
    #[test]
    fn without_facts_the_held_units_are_not_checked_never_left_out() {
        let target = crate::testutil::scratch_target("targets/zopfli", "speed-no-facts");
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&target));
        std::fs::create_dir_all(target.join("bench")).unwrap();
        std::fs::write(target.join("bench/big.txt"), "big ".repeat(1000)).unwrap();
        std::fs::create_dir_all(&perf).unwrap();
        std::fs::write(
            perf.join("workloads.toml"),
            "schema_version = 1\n\
             [[workload]]\nid = \"big-text\"\nargs = [\"-c\", \"{input}\"]\ninput = \"bench/big.txt\"\n",
        )
        .unwrap();
        let fake = format!("blake3:{}", "f".repeat(64));
        let runs = || {
            (0..5)
                .map(|_| serde_json::json!({"wall_us": 1_300_000, "end": "exit 0"}))
                .collect::<Vec<_>>()
        };
        let row: Row = serde_json::from_value(serde_json::json!({
            "workload": "big-text",
            "outcome": "measured",
            "inputs": {
                "workload": fake, "program": fake, "program_name": "zopfli",
                "units": [{"id": "u001-katajainen", "crate": fake}],
                "recipe": harness_core::perf::PERF_RECIPE,
                "launcher": harness_core::perf::PERF_LAUNCHER,
                "computer": {"os": "15.6", "build": "b", "arch": "arm64", "cpu": "Apple M3",
                             "two_kinds": true, "fast_cores": 8},
                "compilers": {"cc": "cc", "rustc": "rustc 1.94.1"}
            },
            "runs": 5,
            "short": false,
            "platform_metrics": "macos-v6-cycles",
            "c": runs(),
            "other": runs()
        }))
        .expect("a row");
        let program = results::ProgramResults {
            as_it_stands: vec![row],
            ..results::ProgramResults::default()
        };
        results::write_program(&results::program_path(&perf), &program).unwrap();
        let plan = target.join("migration/plan.toml");
        let text = std::fs::read_to_string(&plan).unwrap();
        let held = "id = \"u001-katajainen\"\nstatus = \"verified\"";
        assert!(text.contains(held), "the fixture's u001 is verified");
        std::fs::write(
            &plan,
            text.replacen(held, "id = \"u001-katajainen\"\nstatus = \"pending\"", 1),
        )
        .unwrap();
        let left_out = "u001-katajainen is left out now";
        let read = |target: &std::path::Path| build(&Snapshot::load(target).expect("loads"));
        // With facts: u001, pending, is left out now; the header is quiet.
        let with = read(&target);
        assert!(
            with.program_rows[0]
                .out_of_date
                .iter()
                .any(|w| w == left_out),
            "{:?}",
            with.program_rows[0].out_of_date
        );
        assert!(
            !with.header.iter().any(|h| h.contains("not checked here:")),
            "{:?}",
            with.header
        );
        // Without facts: not judged, and said so in the one header line.
        std::fs::remove_file(target.join("migration/facts.jsonl")).unwrap();
        let without = read(&target);
        assert!(
            !without.program_rows[0]
                .out_of_date
                .iter()
                .any(|w| w.contains("left out now")),
            "{:?}",
            without.program_rows[0].out_of_date
        );
        assert_eq!(
            without
                .header
                .iter()
                .filter(|h| h.contains("not checked here:"))
                .collect::<Vec<_>>(),
            [
                "the C and the pieces the program as it stands holds are not checked here: not \
                 scanned — Scan the project"
            ]
        );
        let _ = std::fs::remove_dir_all(&target);
    }

    /// Five runs of 1.3 s of clock time, each exiting 0.
    fn five_runs() -> Vec<serde_json::Value> {
        (0..5)
            .map(|_| serde_json::json!({"wall_us": 1_300_000, "end": "exit 0"}))
            .collect()
    }

    /// A row's inputs on one workload; `rustc` for a row with Rust in it.
    fn inputs(rustc: bool) -> serde_json::Value {
        let fake = format!("blake3:{}", "f".repeat(64));
        let mut compilers = serde_json::json!({"cc": "cc"});
        if rustc {
            compilers["rustc"] = "rustc 1.94.1".into();
        }
        serde_json::json!({
            "workload": fake, "program": fake, "program_name": "zopfli",
            "recipe": harness_core::perf::PERF_RECIPE,
            "launcher": harness_core::perf::PERF_LAUNCHER,
            "computer": {"os": "15.6", "build": "b", "arch": "arm64", "cpu": "Apple M3",
                         "two_kinds": true, "fast_cores": 8},
            "compilers": compilers
        })
    }

    /// u001's measured row on big-text (its Rust's digest made up).
    fn unit_row() -> Row {
        let mut i = inputs(true);
        i["crates"] = serde_json::json!([{"id": "u001-katajainen",
                                          "digest": format!("blake3:{}", "f".repeat(64))}]);
        i["replaces"] = serde_json::json!(["src/zopfli/katajainen.c"]);
        serde_json::from_value(serde_json::json!({
            "workload": "big-text", "outcome": "measured", "inputs": i, "runs": 5,
            "short": false, "platform_metrics": "macos-v6-cycles", "std": true,
            "c": five_runs(), "other": five_runs()
        }))
        .expect("a piece row")
    }

    /// zopfli with one workload (big-text) and the rows asked for stored:
    /// a C-alone row, an as-it-stands row holding u001.
    fn probe_target(tag: &str, c_alone: bool, as_it_stands: bool) -> std::path::PathBuf {
        let target = crate::testutil::scratch_target("targets/zopfli", tag);
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&target));
        std::fs::create_dir_all(target.join("bench")).unwrap();
        std::fs::write(target.join("bench/big.txt"), "big ".repeat(1000)).unwrap();
        std::fs::create_dir_all(&perf).unwrap();
        std::fs::write(
            perf.join("workloads.toml"),
            "schema_version = 1\n\
             [[workload]]\nid = \"big-text\"\nargs = [\"-c\", \"{input}\"]\ninput = \"bench/big.txt\"\n",
        )
        .unwrap();
        let c_row: Row = serde_json::from_value(serde_json::json!({
            "workload": "big-text", "outcome": "baseline", "inputs": inputs(false), "runs": 5,
            "short": false, "platform_metrics": "macos-v6-cycles", "c": five_runs()
        }))
        .expect("a C row");
        let mut i = inputs(true);
        i["units"] = serde_json::json!([{"id": "u001-katajainen",
                                         "crate": format!("blake3:{}", "f".repeat(64))}]);
        let row: Row = serde_json::from_value(serde_json::json!({
            "workload": "big-text", "outcome": "measured", "inputs": i, "runs": 5,
            "short": false, "platform_metrics": "macos-v6-cycles",
            "c": five_runs(), "other": five_runs()
        }))
        .expect("a row");
        let program = results::ProgramResults {
            c_alone: if c_alone { vec![c_row] } else { vec![] },
            as_it_stands: if as_it_stands { vec![row] } else { vec![] },
            ..results::ProgramResults::default()
        };
        results::write_program(&results::program_path(&perf), &program).unwrap();
        target
    }

    /// With only C-alone rows stored and no facts, the header names the C
    /// alone — no row holds units.
    #[test]
    fn without_facts_and_only_the_c_alone_the_header_names_the_c_alone() {
        let t = probe_target("speed-c-only-no-facts", true, false);
        std::fs::remove_file(t.join("migration/facts.jsonl")).unwrap();
        let m = build(&Snapshot::load(&t).expect("loads"));
        let _ = std::fs::remove_dir_all(&t);
        assert_eq!(
            m.header
                .iter()
                .filter(|h| h.contains("not checked here:"))
                .collect::<Vec<_>>(),
            ["the C is not checked here: not scanned — Scan the project"]
        );
        assert!(!m.program_checked);
    }

    /// Without facts the snapshot holds no unit, yet a plan unit's stored
    /// rows are shown (its Rust still judged) and a results file that
    /// cannot be read is reported — a unit's, and program.json.
    #[test]
    fn without_facts_the_units_rows_and_unreadable_files_are_shown() {
        let t = probe_target("speed-units-no-facts", true, false);
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&t));
        let mut file = results::UnitResults::new("u001-katajainen");
        file.rows = vec![unit_row()];
        results::write_unit(&results::unit_path(&perf, "u001-katajainen"), &file).unwrap();
        std::fs::remove_file(t.join("migration/facts.jsonl")).unwrap();
        let snapshot = Snapshot::load(&t).expect("loads");
        assert!(
            snapshot.units.is_empty(),
            "no facts: no piece in the snapshot"
        );
        let m = build(&snapshot);
        assert_eq!(
            m.units.iter().map(|u| u.id.as_str()).collect::<Vec<_>>(),
            ["u001-katajainen"],
            "{:?}",
            m.errors
        );
        assert_eq!(m.group, Group::Units { measured: 1, of: 1 });
        assert!(
            m.units[0].rows[0]
                .out_of_date
                .iter()
                .any(|w| w.contains("Rust changed")),
            "its Rust is still judged: {:?}",
            m.units[0].rows[0].out_of_date
        );
        assert!(
            m.errors.is_empty() && m.unreadable.is_empty(),
            "{:?}",
            m.errors
        );
        // A junk unit file, then a junk program.json: each reported.
        std::fs::write(results::unit_path(&perf, "u001-katajainen"), "junk").unwrap();
        let m = build(&Snapshot::load(&t).expect("loads"));
        assert!(m.units.is_empty());
        assert_eq!(m.errors.len(), 1, "{:?}", m.errors);
        assert!(
            m.errors[0].starts_with("u001-katajainen's results cannot be read: "),
            "{:?}",
            m.errors
        );
        assert_eq!(
            m.unreadable
                .iter()
                .map(|(f, _)| f.as_str())
                .collect::<Vec<_>>(),
            ["units/u001-katajainen.json"]
        );
        std::fs::write(results::program_path(&perf), "junk").unwrap();
        let m = build(&Snapshot::load(&t).expect("loads"));
        let _ = std::fs::remove_dir_all(&t);
        assert!(
            m.errors
                .iter()
                .any(|e| e.starts_with("program.json cannot be read: ")),
            "{:?}",
            m.errors
        );
        assert_eq!(
            m.unreadable
                .iter()
                .map(|(f, _)| f.as_str())
                .collect::<Vec<_>>(),
            ["program.json", "units/u001-katajainen.json"]
        );
        assert!(m.unreadable.iter().all(|(_, why)| !why.contains('\n')));
    }

    /// A plan over perf's 999 slots: perf refuses it by name before it
    /// selects anything, so nothing is measurable and the model says why.
    #[test]
    fn a_plan_over_999_units_is_refused_in_perfs_words() {
        let t = probe_target("speed-1000-units", true, false);
        let plan = t.join("migration/plan.toml");
        let mut text = std::fs::read_to_string(&plan).unwrap();
        let have = text.matches("[[unit]]").count();
        for i in 0..(1000 - have) {
            text.push_str(&format!(
                "\n[[unit]]\nid = \"u-pad-{i:04}\"\nstatus = \"pending\"\nfiles = []\n"
            ));
        }
        std::fs::write(&plan, text).unwrap();
        // Without facts (the plan's size is known all the same), and quick.
        std::fs::remove_file(t.join("migration/facts.jsonl")).unwrap();
        let m = build(&Snapshot::load(&t).expect("loads"));
        let _ = std::fs::remove_dir_all(&t);
        assert_eq!(
            m.plan_refused.as_deref(),
            Some("perf measures a plan of at most 999 units — this plan has 1000")
        );
        assert!(m.measurable.is_empty());
    }

    /// A plan of exactly 999 units is perf's limit, not over it: nothing is
    /// refused (the count is `>`, never `>=`).
    #[test]
    fn a_plan_of_999_units_is_not_refused() {
        let t = probe_target("speed-999-units", true, false);
        let plan = t.join("migration/plan.toml");
        let mut text = std::fs::read_to_string(&plan).unwrap();
        let have = text.matches("[[unit]]").count();
        for i in 0..(999 - have) {
            text.push_str(&format!(
                "\n[[unit]]\nid = \"u-pad-{i:04}\"\nstatus = \"pending\"\nfiles = []\n"
            ));
        }
        std::fs::write(&plan, text).unwrap();
        std::fs::remove_file(t.join("migration/facts.jsonl")).unwrap();
        let m = build(&Snapshot::load(&t).expect("loads"));
        let _ = std::fs::remove_dir_all(&t);
        assert_eq!(m.plan_refused, None);
    }

    /// The units folder a file: named `units` among the unreadable, its
    /// error's first line; and the unit files that do not read are named in
    /// plan order, not by name.
    #[test]
    fn the_units_folder_and_unit_files_are_named_in_plan_order() {
        let t = probe_target("speed-unreadable-order", true, false);
        let perf = harness_core::perf::perf_dir(&harness_core::ledger::Ledger::new(&t));
        let plan = t.join("migration/plan.toml");
        let mut text = std::fs::read_to_string(&plan).unwrap();
        std::fs::create_dir_all(perf.join(results::UNITS_DIR)).unwrap();
        for id in ["u-junk-b", "u-junk-a"] {
            text.push_str(&format!(
                "\n[[unit]]\nid = \"{id}\"\nstatus = \"pending\"\nfiles = []\n"
            ));
            std::fs::write(results::unit_path(&perf, id), "junk").unwrap();
        }
        std::fs::write(&plan, text).unwrap();
        let m = build(&Snapshot::load(&t).expect("loads"));
        assert_eq!(
            m.unreadable
                .iter()
                .map(|(f, _)| f.as_str())
                .collect::<Vec<_>>(),
            ["units/u-junk-b.json", "units/u-junk-a.json"]
        );
        std::fs::remove_dir_all(perf.join(results::UNITS_DIR)).unwrap();
        std::fs::write(perf.join(results::UNITS_DIR), "a file").unwrap();
        let m = build(&Snapshot::load(&t).expect("loads"));
        let _ = std::fs::remove_dir_all(&t);
        assert_eq!(m.unreadable.len(), 1, "{:?}", m.unreadable);
        assert_eq!(m.unreadable[0].0, "units");
        assert!(
            m.unreadable[0]
                .1
                .ends_with("must be a directory (a link is refused)"),
            "{:?}",
            m.unreadable
        );
    }

    /// perf's progress lines as a real run printed them (lz4,
    /// 2026-11-29): which row each is on, and the lines that move nothing.
    #[test]
    fn the_progress_lines_name_the_row_in_progress() {
        let on = |t: &str| InProgress::of_message(t);
        assert_eq!(
            on("perf: u-lorem on hc12-big — timed run 5 of 30…"),
            Some(InProgress {
                side: SideKey::Unit("u-lorem".into()),
                workload: "hc12-big".into(),
                progress: Some("timed run 5 of 30".into()),
            })
        );
        assert_eq!(
            on("perf: the C on hc12-big — checking it ends the same way twice…"),
            Some(InProgress {
                side: SideKey::C,
                workload: "hc12-big".into(),
                progress: Some("checking it ends the same way twice".into()),
            })
        );
        assert_eq!(
            on("perf: the program as it stands on hc9-big — C, it, C…"),
            Some(InProgress {
                side: SideKey::AsItStands,
                workload: "hc9-big".into(),
                progress: None,
            })
        );
        assert_eq!(
            on("perf: u-lz4 on hc12-big — C, u-lz4, C…").map(|p| p.side),
            Some(SideKey::Unit("u-lz4".into()))
        );
        for other in [
            "perf: u-lorem on hc12-big — about as fast as the C (within 2 %)",
            "perf: keep the computer quiet while it measures",
            "perf: u-lorem — building its Rust…",
            "perf: the program as it stands — u-lorem, u-lz4",
            "perf: building the C program…",
            "perf: u-lorem on hc12-big — the earlier result is kept, with this try beside it",
            "verify: u-lorem (1 of 3)",
            "perf: some thing on hc12-big — timed run 1 of 5…",
        ] {
            assert_eq!(on(other), None, "{other}");
        }
        // The warning before a measurement on a busy computer moves nothing
        // either (its "(load about 18 on 8 cores)" holds an " on ").
        for load in [8.0, 18.0, 123.4] {
            let busy = harness_core::perf::words::busy_now_message(Some(load), 8)
                .expect("busy at that load");
            let line = format!("perf: {busy}");
            assert_eq!(on(&line), None, "{line}");
        }
    }

    /// A `was` only when the row before was measured on the same workload,
    /// C and computer, and read otherwise; its words without the interval.
    #[test]
    fn was_compares_only_rows_that_differ_in_their_rust() {
        let speed_row = |outcome: &str, answer: &'static str, short: &str| {
            let mut row = unit_row();
            row.outcome = outcome.into();
            SpeedRow {
                workload: row.workload.clone(),
                outcome: outcome.into(),
                words: RowWords {
                    headline: String::new(),
                    details: Vec::new(),
                    short: short.into(),
                    rank: (0, 0.0),
                    answer,
                    shift: None,
                    offers_more_runs: false,
                    numbers: Vec::new(),
                    wide: short.into(),
                    busy: None,
                },
                out_of_date: Vec::new(),
                out_of_date_tokens: Vec::new(),
                measured_on: String::new(),
                difference: None,
                found_before: false,
                row,
            }
        };
        let before = speed_row("measured", "slower", "slower 63 % (62–64 %)");
        let after = speed_row("measured", "slower", "slower 32 % (31–33 %)");
        assert_eq!(was(&before, &after).as_deref(), Some("slower 63 %"));
        let fast = speed_row("measured", "about-as-fast", "about as fast · parallel");
        assert_eq!(was(&fast, &after).as_deref(), Some("about as fast"));
        let cant = speed_row("measured", "cant-tell-estimate", "can't tell: ±3.4 %");
        assert_eq!(was(&cant, &after).as_deref(), Some("can't tell"));
        // The same short answer: no `was`.
        let same = speed_row("measured", "slower", "slower 32 % (30–34 %)");
        assert_eq!(was(&same, &after), None);
        // Another workload, another C, another computer, a row not measured.
        for change in 0..4 {
            let mut b = before.clone();
            match change {
                0 => b.row.inputs.workload = "blake3:other".into(),
                1 => b.row.inputs.program = "blake3:other".into(),
                2 => b.row.inputs.computer.cpu = "Apple M1".into(),
                _ => b.row.outcome = "too-short".into(),
            }
            assert_eq!(was(&b, &after), None, "change {change}");
        }
    }

    #[test]
    fn the_labels_fit_19_columns() {
        let m = |group: Group| SpeedModel {
            group,
            c_rows: Vec::new(),
            program_rows: Vec::new(),
            held: Vec::new(),
            left_out: Vec::new(),
            units: Vec::new(),
            errors: Vec::new(),
            unreadable: Vec::new(),
            program_checked: true,
            plan_refused: None,
            orphans: Vec::new(),
            orphans_more: 0,
            header: Vec::new(),
            measuring: false,
            measurable: Vec::new(),
            workloads: Vec::new(),
            c_clock: BTreeMap::new(),
            blocker: None,
            ledger_rel: "migration".into(),
            crates_now: BTreeMap::new(),
            budget: Ok(Default::default()),
            assessment: None,
        };
        for g in [
            Group::NoFile,
            Group::NoWorkload,
            Group::FileError("x".into()),
            Group::NotYetRun,
            Group::COnly,
            Group::Units {
                measured: 999,
                of: 999,
            },
        ] {
            let label = m(g).label();
            assert!(label.chars().count() <= 19, "{label}");
        }
        assert_eq!(
            m(Group::Units { measured: 2, of: 3 }).label(),
            "Speed (2 of 3)"
        );
    }

    /// The full words now end with both CPU times (and "about as fast" with
    /// its small difference): the interval the unit's header takes from
    /// them, the short form's split, the summary's word and the parallel
    /// check still find what they found before.
    #[test]
    fn the_parsers_still_read_the_words_with_both_times() {
        let w = |answer: &'static str, headline: &str, short: &str| RowWords {
            headline: headline.into(),
            details: vec!["uses several cores: the words compare total CPU work".into()],
            short: short.into(),
            rank: (4, 0.0),
            answer,
            shift: None,
            offers_more_runs: false,
            numbers: vec!["CPU 3.13 s".into(), "7.10 MB".into()],
            wide: short.into(),
            busy: None,
        };
        for (answer, headline, short, interval) in [
            (
                "slower",
                "slower by 35 % (34–36 %): CPU 3.13 s against 2.32 s",
                "slower 35 % (34–36 %)",
                Some("(34–36 %)"),
            ),
            (
                "slower",
                "3.7× as slow (3.4–4.0×): CPU 1.16 s against 0.31 s",
                "3.7× as slow",
                Some("(3.4–4.0×)"),
            ),
            (
                "faster",
                "faster: takes 12 % less time (10–14 %): CPU 2.04 s against 2.32 s",
                "faster 12 % (10–14 %)",
                Some("(10–14 %)"),
            ),
            (
                "probably-slower",
                "probably slower, by about 3.1 % (0.5–5.5 %) — not clearly past the 2 % line: \
                 CPU 0.32 s against 0.31 s",
                "probably slower ≈3.1 %",
                Some("(0.5–5.5 %)"),
            ),
            (
                "close-call-faster",
                "about 2.3 % faster (0.6–3.4 %) — too close to the 2 % line to call: CPU 0.31 s \
                 against 0.31 s",
                "close call: ≈2.3 % faster",
                Some("(0.6–3.4 %)"),
            ),
            (
                "about-as-fast",
                "about as fast as the C (within 2 %): CPU 2.31 s against 2.32 s, 0.4 % less time",
                "about as fast",
                None,
            ),
        ] {
            let words = w(answer, headline, short);
            assert_eq!(headline_interval(&words), interval, "{headline}");
            assert!(is_parallel(&words));
        }
        assert_eq!(
            split_interval("slower 35 % (34–36 %)"),
            ("slower 35 %", Some("(34–36 %)"))
        );
        assert_eq!(split_interval("about as fast"), ("about as fast", None));
        assert_eq!(summary_kind("about-as-fast"), "about as fast");
        assert_eq!(summary_kind("slower"), "slower");
    }
}
