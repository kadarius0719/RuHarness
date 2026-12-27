//! The check-up of this computer after a plan run stopped for three pieces
//! in a row not moved: the run's stop said "something may be wrong with the
//! setup"; the cockpit now looks, with the command line's own check-up
//! (`harness doctor`, docs/SCHEMAS.md "`harness doctor`": it needs no
//! project, takes no lock, contacts nothing, changes nothing and takes a
//! moment), run as every command is — handed to the main loop once nothing
//! runs ([`App::checkup_step`]), its `doctor-check` events read as they come
//! ([`CheckUp::read`]), so the screen never waits for it.
//!
//! Once it has ended ([`App::checkup_ended`]) the stop's words say what it
//! found, wherever they are kept — the status line, the run's report and its
//! record: the first thing missing in plain words ("a problem with Rust",
//! and "and 2 more" when there are more), each one's own sentence with its
//! way out on the report; or, nothing missing, that this computer has what
//! a migration needs, then the advice as before (open the pieces and read
//! why). A check-up that cannot be run or read leaves the words as they
//! were. The command's name is never on screen: the details show each
//! check's own words.

use super::plan_run::{OPEN_THEM, SETUP_DOUBT};
use super::*;
use crate::events::Event;

/// Its name in the activity panel and the status line while it runs.
pub const LABEL: &str = "Check this computer";

/// The stop's words once nothing is missing.
pub const NOTHING_MISSING: &str = "this computer has what a migration needs";

/// What it does, in one line: its menu description and its dialog.
pub const ABOUT: &str = "Checks this computer has what a migration needs; changes nothing.";

/// The lead of each missing thing's line on the run's report.
pub const MISSING_LEAD: &str = "Missing on this computer: ";

/// What it is and does, for its card (it never has a dialog: the cockpit
/// runs it by itself).
pub fn card_lines() -> Vec<String> {
    vec![
        "Checks this computer for what a migration needs: a C compiler and its memory checks, \
         Rust, and the two working together."
            .into(),
        "Run by the cockpit when a plan run stopped after three pieces in a row; it contacts \
         nothing and changes nothing."
            .into(),
    ]
}

/// The check-up in hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckUp {
    /// Its command was handed to the loop to spawn.
    pub started: bool,
    /// The stop's line as it was said.
    pub line: String,
    /// The stop's sentence in it (what happened — the way out).
    pub sentence: String,
    /// Each missing thing's words, in the check-up's order, without its
    /// state word.
    pub missing: Vec<String>,
    /// The check-up's last event came: how many things are missing, as it
    /// counted them.
    pub done: Option<usize>,
}

impl CheckUp {
    /// The check-up of the stop said in `line`, whose sentence is
    /// `sentence`.
    pub fn new(line: String, sentence: String) -> CheckUp {
        CheckUp {
            started: false,
            line,
            sentence,
            missing: Vec::new(),
            done: None,
        }
    }

    /// Read one event of the check-up: a check kept, its own words returned
    /// for the details (`MISSING — Rust: cargo not found; install …`); the
    /// last event's count kept. Anything else shows nothing.
    pub fn read(&mut self, event: &Event) -> Option<String> {
        let Event::Other { k, line } = event else {
            return match event {
                Event::Error { message, .. } => Some(message.clone()),
                _ => None,
            };
        };
        let v: serde_json::Value = serde_json::from_str(line).ok()?;
        let words = v
            .get("words")
            .and_then(|w| w.as_str())
            .map(crate::display::line);
        match k.as_str() {
            "doctor-check" => {
                let words = words?;
                if v.get("state").and_then(|s| s.as_str()) == Some("MISSING") {
                    let what = words
                        .split_once(" — ")
                        .map_or(words.as_str(), |(_, w)| w)
                        .trim()
                        .to_string();
                    if !what.is_empty() {
                        self.missing.push(what);
                    }
                }
                Some(words)
            }
            "doctor" => {
                self.done = v
                    .get("missing")
                    .and_then(|m| m.as_u64())
                    .map(|m| m as usize);
                words
            }
            _ => None,
        }
    }

    /// The stop's new sentence, when the check-up was read whole: the first
    /// thing missing, how many more, and that the report says how to fix
    /// them; else that nothing is missing, and the advice as before. `None`
    /// when it was not read (the words stay as they were).
    pub fn sentence_found(&self) -> Option<String> {
        let counted = self.done?;
        // Its own count and the checks it listed agree, or it is not read.
        if counted != self.missing.len() {
            return None;
        }
        let Some(first) = self.missing.first() else {
            return Some(self.sentence.replacen(
                &format!("{SETUP_DOUBT} — {OPEN_THEM}"),
                &format!("{NOTHING_MISSING} — {OPEN_THEM}"),
                1,
            ));
        };
        // The thing itself, before what was found of it ("Rust" of "Rust:
        // cargo not found; install Rust from …").
        let thing = first.split_once(": ").map_or(first.as_str(), |(t, _)| t);
        let more = match self.missing.len() - 1 {
            0 => String::new(),
            n => format!(", and {n} more"),
        };
        let how = if self.missing.len() == 1 {
            "the run's report says how to fix it"
        } else {
            "the run's report says how to fix them"
        };
        Some(self.sentence.replacen(
            &format!("{SETUP_DOUBT} — {OPEN_THEM}"),
            &format!("the check of this computer found a problem with {thing}{more} — {how}"),
            1,
        ))
    }
}

impl App {
    /// The check-up's step, once nothing runs: its command, handed to the
    /// loop to spawn (`None` while it runs or when there is none). A
    /// check-up that cannot start leaves the stop's words as they were.
    pub fn checkup_step(&mut self) -> Command {
        if self.running || self.plan_run.is_some() || self.recheck_run.is_some() {
            return Command::None;
        }
        if self.checkup.as_ref().is_none_or(|c| c.started) {
            return Command::None;
        }
        match self.act_argv(Act::CheckUp, None, None, None) {
            Ok(p) => {
                if let Some(c) = self.checkup.as_mut() {
                    c.started = true;
                }
                Command::Spawn(p)
            }
            Err(_) => {
                self.checkup = None;
                Command::None
            }
        }
    }

    /// The check-up has ended (`status`): the stop's words say what it
    /// found, on the status line, in the diary and in the run's report and
    /// record — each missing thing's own sentence on the report. Read only
    /// when it ended with its own answer (exit 0, or 1 for something
    /// missing) and its events add up; else the words stay as they were.
    pub(super) fn checkup_ended(&mut self, status: ExitStatus) {
        let Some(c) = self.checkup.take() else {
            return;
        };
        let answered = matches!(status.code(), Some(0 | 1));
        let line = match c.sentence_found().filter(|_| answered) {
            Some(s) => c.line.replacen(&c.sentence, &s, 1),
            None => c.line.clone(),
        };
        let found = line != c.line;
        // The report and its record: the stop's words, and each missing
        // thing's sentence under them.
        let rec = self
            .plan_report
            .clone()
            .filter(|r| r.ended.as_ref().is_some_and(|e| e.words == c.line));
        if let (Some(mut rec), true) = (rec, found) {
            if let Some(e) = rec.ended.as_mut() {
                e.words = line.clone();
                e.end = c
                    .missing
                    .iter()
                    .map(|m| format!("{MISSING_LEAD}{m}"))
                    .collect();
            }
            self.plan_record_save(rec);
            // The report open meanwhile (it opens by itself at the stop):
            // drawn again from the record, in its new words.
            if matches!(&self.mode, Mode::Explain { title, .. } if title == plan_report::TITLE) {
                self.open_plan_report();
            }
        }
        if found {
            self.runlog.push(
                runlog::Kind::Cockpit,
                None,
                match c.missing.len() {
                    0 => format!("the check of this computer: {NOTHING_MISSING}"),
                    n => format!(
                        "the check of this computer: {n} thing{} missing — {}",
                        if n == 1 { "" } else { "s" },
                        c.missing.join("; ")
                    ),
                },
                None,
                if c.missing.is_empty() {
                    runlog::Tone::Good
                } else {
                    runlog::Tone::Warn
                },
            );
        }
        // The status line is the stop's again (the check-up's own ending
        // would stand in its place), in its new words when it found any.
        self.last = Some(line.clone());
        self.last_stopped = true;
        self.last_bad = false;
        self.last_good = false;
        self.last_waiting = false;
        // What it found is in the middle of a long line: read on both rows.
        self.last_wraps = found;
        self.say(self.last_shown().map_or(line, Into::into));
    }
}
