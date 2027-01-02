//! The report of a plan run (docs/RUN-THE-PLAN-DESIGN.md, "Going on", step
//! (c)): the run's record, `<target>/migration/build/plan-run.json`, and the
//! card "The last plan run" drawn from it.
//!
//! The record is the cockpit's own account of its own run, beside its
//! diary: never the ledger, and never read as the truth about a piece. It
//! holds the last run only, written whole (a temporary file in the same
//! folder, then a rename; never through a link) when the run starts,
//! whenever a piece is decided, and when the run ends or stops. A write
//! that fails never disturbs the run: one diary line the first time, then
//! silence. It is read back when the cockpit starts and when a tool is
//! opened — the right schema, version and tool, at most [`MAX_BYTES`] — to
//! show the report and each not-moved piece's card line again. A record
//! with no end is a run the cockpit did not live to finish.

use super::plan_run::{
    named, spent_tail, totals_words, with_the_start_way, without_space_endings, without_the_write,
    PlanRun, RunChoice, Spent,
};
use super::*;
use crate::rust_program::Row as ProgramRow;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// The record's `schema`.
pub const SCHEMA: &str = "ruharness-plan-run";
/// The record's `version`.
pub const VERSION: u64 = 1;
/// The record's file name, under the ledger's `build/`.
pub const FILE: &str = harness_core::ledger::PLAN_RUN_FILE;
/// A record longer than this is not read.
pub const MAX_BYTES: u64 = 1 << 20;
/// The card's title.
pub const TITLE: &str = "The last plan run";
/// The tool row's menu item that opens the card.
pub const ITEM: &str = "The last run's report";
/// The card's first section, the one always shown.
pub const NEEDS_YOU: &str = "What needs you";
/// The card's first line while the project cannot be read
/// ([`super::unread`]): `g` works on the card, which `i` closes.
pub const UNREAD_HEAD: &str = "Cannot read the project: shown as last read. g reads again.";
/// The card's section of the pieces the run accepted.
pub const ACCEPTED: &str = "In Rust and accepted";
/// What the card says of the piece in hand when the run was stopped while the
/// project could not be read.
pub const NOT_KNOWN: &str = "what came of it was not known when the run was stopped";
/// The card's section of the pieces the run did not decide.
pub const NOT_REACHED: &str = "Not reached";

/// What became of one piece in the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// In Rust and accepted by the run.
    Accepted,
    /// Green, its Accept left to the person (or not begun).
    Green,
    /// Not moved, for its reason.
    NotMoved,
    /// Not decided: not reached, or in hand when the run ended.
    Waiting,
}

/// One piece of the run, in the run's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// The piece.
    pub id: String,
    /// What became of it.
    pub outcome: Outcome,
    /// Why it was not moved, in one plain sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Seconds of its chat's turns, when the run sent it a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secs: Option<f64>,
    /// Dollars of usage, when the chat said a figure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd: Option<f64>,
    /// It was in hand when the run was stopped while the project could not be
    /// read, so what came of it was not known (its outcome is
    /// [`Outcome::Waiting`]). A cockpit that does not know this lists it as
    /// not reached.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_known: bool,
}

/// How the run ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    /// When, on the wall clock (the diary's form).
    pub at: String,
    /// It stopped (false: it reached its end).
    pub stopped: bool,
    /// Its end line or stop line, as the status line and the diary got it.
    pub words: String,
    /// What its end said after its pieces once the program was finished —
    /// the real inputs, the program written — one sentence each; empty
    /// (and absent from the file) otherwise. A cockpit that does not know
    /// it ignores it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub end: Vec<String>,
}

/// The record of the last plan run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// [`SCHEMA`].
    pub schema: String,
    /// [`VERSION`].
    pub version: u64,
    /// The mapped tool's id; absent for a project without a map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// When the run started, on the wall clock (the diary's form).
    pub started: String,
    /// The person chose that the run accepts each green piece.
    pub accepting: bool,
    /// The pieces, in the run's order.
    pub pieces: Vec<Piece>,
    /// How it ended; absent while it is on (or when the cockpit ended
    /// while it was).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
}

impl Record {
    /// The record of `run` as it stands, for `tool`, with its end if any.
    pub fn of(run: &PlanRun, tool: Option<String>, ended: Option<Ended>) -> Record {
        let pieces = run
            .pieces
            .iter()
            .map(|id| {
                let reason = run
                    .not_moved
                    .iter()
                    .rev()
                    .find(|(p, _)| p == id)
                    .map(|(_, why)| why.clone());
                let outcome = if run.accepted.contains(id) {
                    Outcome::Accepted
                } else if reason.is_some() {
                    Outcome::NotMoved
                } else if run.green.contains(id) {
                    Outcome::Green
                } else {
                    Outcome::Waiting
                };
                // Its figures when the run has any (a chat that said no
                // time and no usage leaves none).
                let spent = run
                    .spent
                    .iter()
                    .rev()
                    .find(|(p, _)| p == id)
                    .map(|s| s.1)
                    .filter(|s| !s.is_empty());
                Piece {
                    id: id.clone(),
                    outcome,
                    reason: reason.filter(|_| outcome == Outcome::NotMoved),
                    secs: spent.map(|s| s.secs),
                    usd: spent.and_then(|s| s.usd),
                    not_known: outcome == Outcome::Waiting && run.not_known.as_ref() == Some(id),
                }
            })
            .collect();
        Record {
            schema: SCHEMA.into(),
            version: VERSION,
            tool,
            started: run.started.clone(),
            accepting: run.choice == RunChoice::Accept,
            pieces,
            ended,
        }
    }

    /// The pieces not moved, each with its reason (the cards' lines).
    pub fn not_moved(&self) -> Vec<(String, String)> {
        self.pieces
            .iter()
            .filter(|p| p.outcome == Outcome::NotMoved)
            .map(|p| (p.id.clone(), p.reason.clone().unwrap_or_default()))
            .collect()
    }

    /// Each piece's time and usage, for those the run sent a message.
    pub fn spent(&self) -> Vec<(String, Spent)> {
        self.pieces
            .iter()
            .filter_map(|p| {
                let secs = p.secs?;
                Some((
                    p.id.clone(),
                    Spent {
                        secs: if secs.is_finite() { secs.max(0.0) } else { 0.0 },
                        usd: p.usd.filter(|d| d.is_finite()),
                    },
                ))
            })
            .collect()
    }

    /// The piece the run had in hand when it ended or was cut short: its
    /// first undecided one, else its last.
    fn in_hand(&self) -> Option<&str> {
        self.pieces
            .iter()
            .find(|p| p.outcome == Outcome::Waiting)
            .or(self.pieces.last())
            .map(|p| p.id.as_str())
    }
}

/// The record's path under `root`.
fn path_of(root: &Path) -> PathBuf {
    root.join(harness_core::ledger::MIGRATION_DIR)
        .join(runlog::BUILD_DIR)
        .join(FILE)
}

/// Write `rec` whole into `root`'s ledger: a temporary file beside it
/// (created new, owner-only, never through a link), then renamed over it.
/// A record that is not a plain file (a link, a hard-linked file, a folder)
/// is refused, as the diary refuses one.
pub fn write(root: &Path, rec: &Record) -> Result<(), String> {
    use std::fs::{remove_file, rename, symlink_metadata, OpenOptions};
    use std::io::ErrorKind::NotFound;
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt;
    let Some(dir) = runlog::build_dir(root)? else {
        return Err("the project has no migration folder".into());
    };
    let path = dir.join(FILE);
    match symlink_metadata(&path) {
        Err(e) if e.kind() == NotFound => {}
        Ok(m) if runlog::plain_file(&m) => {}
        Ok(_) => {
            return Err(format!(
                "migration/build/{FILE} is not a regular file (symlinks and hard links are \
                 refused)"
            ))
        }
        Err(e) => return Err(format!("migration/build/{FILE}: {e}")),
    }
    let json = serde_json::to_string(rec).map_err(|e| e.to_string())?;
    let mut text = harness_core::text::json_safe(&json);
    text.push('\n');
    let tmp = dir.join(format!(".{FILE}.{}.tmp", std::process::id()));
    // A leftover of a cockpit that died mid-write (or anything else in its
    // place) goes: removing a link removes the link, never what it names.
    match remove_file(&tmp) {
        Err(e) if e.kind() != NotFound => {
            return Err(format!("migration/build/{FILE}: a temporary file: {e}"))
        }
        _ => {}
    }
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        })
        .and_then(|()| rename(&tmp, &path));
    if let Err(e) = written {
        let _ = remove_file(&tmp);
        return Err(format!("migration/build/{FILE} could not be written: {e}"));
    }
    Ok(())
}

/// The record under `root` when it is `tool`'s: a regular file of at most
/// [`MAX_BYTES`] under real folders, JSON of [`SCHEMA`] and [`VERSION`];
/// anything else is no record.
pub fn read(root: &Path, tool: Option<&str>) -> Option<Record> {
    let migration = root.join(harness_core::ledger::MIGRATION_DIR);
    for dir in [migration.clone(), migration.join(runlog::BUILD_DIR)] {
        if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir()) {
            return None;
        }
    }
    let bytes = harness_core::ledger::read_regular(&path_of(root), MAX_BYTES).ok()?;
    let rec: Record = serde_json::from_slice(&bytes).ok()?;
    (rec.schema == SCHEMA && rec.version == VERSION && rec.tool.as_deref() == tool).then_some(rec)
}

/// `YYYY-MM-DDTHH:MM:SS[.mmm]Z` as seconds since the epoch.
fn parse_wall(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || !s.ends_with('Z') {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // Days from the civil date (proleptic Gregorian).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + sec)
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A wall-clock time of the record in words, as the pause line writes a
/// time: `13:00`, with the day when it is not today (`9 Dec 13:00`), in the
/// person's zone (`offset` seconds east of UTC; `UTC` said when it is not
/// known). The text as it is when it cannot be read.
pub(crate) fn clock_words(wall: &str, offset: Option<i32>, now: SystemTime) -> String {
    let Some(secs) = parse_wall(wall) else {
        return wall.to_string();
    };
    let off = i64::from(offset.unwrap_or(0));
    let local = secs + off;
    let now_secs = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let hm = {
        let mut t = runlog::hms(UNIX_EPOCH + Duration::from_secs(local.max(0) as u64), None);
        t.truncate(5);
        t
    };
    let zone = if offset.is_some() { "" } else { " UTC" };
    if local.div_euclid(86_400) == (now_secs + off).div_euclid(86_400) {
        return format!("{hm}{zone}");
    }
    let date = harness_core::ledger::rfc3339_utc(local.max(0) as u64);
    let month = date
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)))
        .copied()
        .unwrap_or("");
    let day = date
        .get(8..10)
        .and_then(|d| d.parse::<u32>().ok())
        .unwrap_or(0);
    format!("{day} {month} {hm}{zone}")
}

impl App {
    /// The run's record as it stands, written: when it starts and whenever
    /// a piece is decided.
    pub(super) fn plan_record_now(&mut self) {
        let Some(run) = self.plan_run.as_ref() else {
            return;
        };
        let rec = Record::of(run, self.config.tool.clone(), None);
        self.plan_record_save(rec);
    }

    /// The record of `run`, which ended (`stopped`, or reached its end)
    /// with `words` — its end's sentences `end` among them — written.
    pub(super) fn plan_record_ended(
        &mut self,
        run: &PlanRun,
        stopped: bool,
        words: &str,
        end: &[String],
    ) {
        let ended = Ended {
            at: runlog::rfc3339_ms(self.runlog.wall_now()),
            stopped,
            words: words.to_string(),
            end: end.to_vec(),
        };
        let rec = Record::of(run, self.config.tool.clone(), Some(ended));
        self.plan_record_save(rec);
    }

    /// Keep `rec` as the last run's and write it; a write that fails is
    /// said in the diary once, and never stops anything.
    pub(super) fn plan_record_save(&mut self, rec: Record) {
        let result = write(&self.config.target, &rec);
        self.plan_report = Some(rec);
        if let Err(why) = result {
            if !self.plan_record_failed {
                self.plan_record_failed = true;
                self.runlog.push(
                    runlog::Kind::Cockpit,
                    None,
                    format!(
                        "the plan run's record could not be written: {why} — its report is kept \
                         in this session only"
                    ),
                    None,
                    runlog::Tone::Warn,
                );
            }
        }
    }

    /// The last run's record of the open tool, read (the cockpit's start, a
    /// tool opened): each not-moved piece's card says its line again.
    pub(super) fn plan_report_load(&mut self) {
        let Some(rec) = read(&self.config.target, self.config.tool.as_deref()) else {
            return;
        };
        self.last_not_moved = rec.not_moved();
        self.last_not_known = (rec.pieces.iter())
            .find(|p| p.not_known)
            .map(|p| p.id.clone());
        self.last_spent = rec.spent();
        self.plan_report = Some(rec);
    }

    /// A record with no end: the cockpit ended while its run was on. Said
    /// in the diary once per session, at the start or when its tool opens.
    pub(super) fn plan_report_notice(&mut self) {
        if self.plan_report_noticed {
            return;
        }
        let Some(rec) = self.plan_report.as_ref().filter(|r| r.ended.is_none()) else {
            return;
        };
        let piece = rec.in_hand().unwrap_or_default().to_string();
        self.plan_report_noticed = true;
        self.runlog.push(
            runlog::Kind::Notice,
            Some(&piece).filter(|p| !p.is_empty()).map(String::as_str),
            format!(
                "The last plan run was cut short at {piece}: the cockpit ended while it ran — \
                 Enter on the tool row has its report"
            ),
            None,
            runlog::Tone::Notice,
        );
    }

    /// The card's lines as things stand now, when there is a record.
    pub(super) fn plan_report_card(&mut self) -> Option<Vec<String>> {
        let offset = self.runlog.offset();
        let now = self.runlog.wall_now();
        self.plan_report
            .as_ref()
            .map(|r| self.plan_report_lines(r, offset, now))
    }

    /// The card "The last plan run", when there is a record.
    pub fn open_plan_report(&mut self) {
        let Some(lines) = self.plan_report_card() else {
            return;
        };
        self.mode = Mode::Explain {
            title: TITLE.into(),
            lines,
            scroll: 0,
            back: None,
        };
    }

    /// The card opens by itself at the end of a run the person did not
    /// end — unless something else holds the keys: a dialog, a menu or a
    /// card open, or the person typing in the chat.
    pub(super) fn plan_report_by_itself(&mut self) {
        let typing = self.focus == Focus::Chat && !self.chat.input.text.is_empty();
        if self.mode == Mode::Normal && !typing {
            self.open_plan_report();
        }
    }

    /// Piece `id` has accepted Rust now.
    fn accepted_now(&self, id: &str) -> bool {
        self.snapshot.unit(id).is_some_and(|u| {
            matches!(
                u.unit.status,
                harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
            )
        })
    }

    /// The card's lines (the view lays them out: the head line, each
    /// section's heading and its indented rows, a blank line between).
    pub fn plan_report_lines(
        &self,
        rec: &Record,
        offset: Option<i32>,
        now: SystemTime,
    ) -> Vec<String> {
        let when = |w: &str| clock_words(w, offset, now);
        let started = when(&rec.started);
        let spent = rec.spent();
        let tail = |id: &str| {
            spent
                .iter()
                .find(|(p, _)| p == id)
                .map_or_else(String::new, |(_, s)| spent_tail(s))
        };
        let unread = self.unread().is_some();
        let program = self.rust_program_row();
        let to_write = matches!(program, ProgramRow::ToWrite | ProgramRow::Changed);
        let held = self.snapshot.held_back();
        // While the project cannot be read, without what Space does at other
        // times; and the way to a write that is held back only while one is.
        let said = |words: &str| {
            let words = match self.start_chat_way() {
                Some(way) => with_the_start_way(words, way),
                None => words.to_string(),
            };
            match (unread, to_write && !held.is_empty()) {
                (true, _) => without_space_endings(&words),
                (false, true) => words,
                (false, false) => without_the_write(&words),
            }
        };
        let head = match &rec.ended {
            Some(e) if e.stopped => format!(
                "{} — {started} to {}.",
                said(&e.words).trim_end().trim_end_matches('.'),
                when(&e.at)
            ),
            Some(e) => match totals_words(&spent) {
                Some(t) => format!("Done in {t} — {started} to {}.", when(&e.at)),
                None => format!("Done — {started} to {}.", when(&e.at)),
            },
            None => format!(
                "Cut short at {}: the cockpit ended while the run was on — started {started}.",
                rec.in_hand().unwrap_or_default()
            ),
        };
        let mut lines = Vec::new();
        // The card covers the screen's own standing line.
        if unread {
            lines.push(UNREAD_HEAD.into());
            lines.push(String::new());
        }
        lines.push(head);
        // What its end said of the finished program, under the head.
        if let Some(e) = &rec.ended {
            lines.extend(e.end.iter().map(|w| said(w)));
        }
        // The run ended before the write, and what held it back still stands,
        // whether or not the person has written the program since.
        let stands = !unread
            && !held.is_empty()
            && (rec.ended.iter().flat_map(|e| &e.end))
                .any(|w| w.contains(crate::app::plan_run::finish::WRITE_ALL_THE_SAME));
        // The cockpit runs none of the project's own tests.
        if stands && crate::own_tests::finding(&held).is_some() && self.snapshot.own_tests.can_run {
            lines.push(format!(
                "`{}`, in a terminal, runs the project's own tests again.",
                self.snapshot.hint("own-tests run")
            ));
        }
        lines.push(String::new());
        // What needs you: the piece of which it was not known what came of
        // it, the green pieces waiting for an Accept, then the pieces not
        // moved — each with what its card says to do now.
        let mut needs: Vec<(&str, &str)> = Vec::new();
        let mut since: Vec<String> = Vec::new();
        let mut known_since = None;
        if let Some(p) = rec.pieces.iter().find(|p| p.not_known) {
            if self.accepted_now(&p.id) {
                known_since = Some(p.id.as_str());
            } else {
                needs.push((&p.id, NOT_KNOWN));
            }
        }
        for want in [Outcome::Green, Outcome::NotMoved] {
            for p in rec.pieces.iter().filter(|p| p.outcome == want) {
                if self.accepted_now(&p.id) {
                    since.push(p.id.clone());
                } else if want == Outcome::Green {
                    needs.push((&p.id, "green — waiting for your Accept"));
                } else {
                    needs.push((&p.id, p.reason.as_deref().unwrap_or_default()));
                }
            }
        }
        if needs.is_empty() {
            lines.push(NEEDS_YOU.into());
            lines.push(if unread {
                "  The project cannot be read: put that right, then press g.".into()
            } else if stands && to_write {
                "  Every piece the run reached is in Rust and accepted; whether to write the \
                 program is yours to decide."
                    .into()
            } else if stands && program == ProgramRow::Written {
                "  Every piece the run reached is in Rust and accepted, and the program is written."
                    .into()
            } else {
                "  Nothing needs you: every piece the run reached is in Rust and accepted.".into()
            });
        } else {
            lines.push(format!("{NEEDS_YOU} ({})", needs.len()));
            for (id, why) in needs {
                lines.push(format!("  {id} — {why}{}", tail(id)));
                if let Some(next) = self.pane_next(&Selection::Unit(id.to_string())) {
                    lines.push(format!("    {}", next.line()));
                }
            }
        }
        if !since.is_empty() {
            lines.push(format!(
                "  Since the run: {} {} accepted.",
                named(&since),
                if since.len() == 1 { "was" } else { "were" }
            ));
        }
        if let Some(id) = known_since {
            lines.push(format!("  {id} is in Rust and accepted; {NOT_KNOWN}."));
        }
        let accepted: Vec<&Piece> = rec
            .pieces
            .iter()
            .filter(|p| p.outcome == Outcome::Accepted)
            .collect();
        if !accepted.is_empty() {
            let theirs: Vec<(String, Spent)> = spent
                .iter()
                .filter(|(id, _)| accepted.iter().any(|p| &p.id == id))
                .cloned()
                .collect();
            lines.push(String::new());
            lines.push(match totals_words(&theirs) {
                Some(t) => format!("{ACCEPTED} ({}) — {t}", accepted.len()),
                None => format!("{ACCEPTED} ({})", accepted.len()),
            });
            let list: Vec<String> = accepted
                .iter()
                .map(|p| format!("{}{}", p.id, tail(&p.id)))
                .collect();
            lines.push(format!("  {}", list.join(", ")));
        }
        let waiting: Vec<&str> = rec
            .pieces
            .iter()
            .filter(|p| p.outcome == Outcome::Waiting && !p.not_known)
            .map(|p| p.id.as_str())
            .collect();
        if !waiting.is_empty() {
            lines.push(String::new());
            lines.push(format!("{NOT_REACHED} ({})", waiting.len()));
            lines.push(format!("  {}", waiting.join(", ")));
        }
        // Over the start screen, while the chat cannot be used, Space starts no
        // run: its way is in the head.
        let no_run = self.start.up && self.chat_unavailable().is_some();
        if !unread && !no_run && !self.plan_run_pieces().is_empty() {
            lines.push(String::new());
            lines.push("Space on the tool row starts a new run over what is left.".into());
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_clock_reads_back_as_the_diary_wrote_it() {
        let t = UNIX_EPOCH + Duration::from_millis(1_762_535_553_418);
        let s = runlog::rfc3339_ms(t);
        assert_eq!(parse_wall(&s), Some(1_762_535_553));
        assert_eq!(parse_wall("2026-12-09T13:00:00Z"), Some(1_796_821_200));
        for bad in [
            "",
            "yesterday",
            "2026-13-09T13:00:00Z",
            "2026-12-09 13:00:00Z",
        ] {
            assert_eq!(parse_wall(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_time_today_is_its_clock_and_another_days_has_the_day() {
        let at = "2026-12-09T13:00:00.000Z";
        let today = UNIX_EPOCH + Duration::from_secs(1_796_821_200 + 3600);
        assert_eq!(clock_words(at, Some(0), today), "13:00");
        assert_eq!(clock_words(at, Some(3600), today), "14:00");
        assert_eq!(clock_words(at, None, today), "13:00 UTC");
        let next_day = today + Duration::from_secs(86_400);
        assert_eq!(clock_words(at, Some(0), next_day), "9 Dec 13:00");
        // The day is the person's: past their midnight, 13:00 UTC was
        // yesterday there.
        assert_eq!(clock_words(at, Some(12 * 3600), today), "01:00");
        assert_eq!(clock_words(at, Some(-14 * 3600), today), "8 Dec 23:00");
        assert_eq!(clock_words("not a time", Some(0), today), "not a time");
    }
}
