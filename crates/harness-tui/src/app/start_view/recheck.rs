//! The start screen when pieces came with the folder checked on another
//! computer: before anything else, the judge checks them here. One screen
//! says so ("One thing first: check 4 pieces on this computer") and Space
//! runs the step-by-step view's own one re-check of them all, through its
//! item, its guards and its dialog closed as `y` would close it; while it
//! runs, the screen walks the pieces; when it ends, the screen is what is
//! true then, with the run's end line as its note, and a piece that failed
//! leads "Needs you" with why.

use super::{fact, keys, pieces, stations, Cell, Counts, Screen};
use crate::app::recheck_run::{self, Outcome};
use crate::app::{App, Command, Mode, Purpose};
use crate::dialog::Choice;
use crate::files::{Cause, UnitState};
use crate::menu::{self, Action};
use crate::start::{Mood, Row, Start, State, StationState};
use std::time::Instant;

/// A re-check Space on the start screen started, and how it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rechecked {
    /// Its end line, once it has ended.
    pub line: Option<String>,
    /// Each piece done, with its outcome.
    pub done: Vec<(String, Outcome)>,
    /// It stopped before every piece was done (Esc, a stopped command).
    pub stopped: bool,
    /// It was stopped while the project could not be read.
    pub unread: bool,
    /// It ended, and no key since.
    pub unseen: bool,
}

/// "it"/"them" for `n` pieces.
pub(super) fn it_them(n: usize) -> &'static str {
    if n == 1 {
        "it"
    } else {
        "them"
    }
}

/// The ids as the screens name a few, else how many.
fn named(ids: &[String]) -> String {
    if ids.len() <= 4 {
        harness_core::plan_run::named(ids)
    } else {
        pieces(ids.len())
    }
}

/// Why a piece failed its re-check, in the screen's words.
pub(super) fn failed_words(why: &str) -> String {
    if why == "its check was red" {
        "the judge said no when it checked it on this computer".into()
    } else {
        format!("not checked on this computer: {why}")
    }
}

impl App {
    /// The re-check from this screen ended, with `line`: kept for the
    /// screen (its note, the pieces that failed). Called where the run
    /// ends.
    pub(crate) fn start_recheck_ended(&mut self, run: &recheck_run::RecheckRun, line: &str) {
        if let Some(r) = self.start.recheck.as_mut() {
            r.line = Some(line.to_string());
            r.done = run.done.clone();
            r.stopped = run.done.len() < run.pieces.len();
            r.unread = self.last_load_error.is_some();
            r.unseen = true;
            // Whatever was said while it was on: how it ended is said now.
            self.start.note = None;
        }
    }

    /// A key since the re-check ended: its end line was there to be read.
    pub(super) fn start_recheck_seen(&mut self) {
        if let Some(r) = self.start.recheck.as_mut() {
            r.unseen = false;
        }
    }

    /// The re-check this screen started ended, and no key since: nothing is
    /// said over its end line (a read asked for before that fails after it).
    pub(crate) fn start_recheck_unseen(&self) -> bool {
        self.start.recheck.as_ref().is_some_and(|r| r.unseen)
    }

    /// The pieces that failed the re-check this screen started, once it
    /// ended with every piece done: they lead "Needs you".
    pub(super) fn start_recheck_failed(&self) -> Vec<(String, String)> {
        match &self.start.recheck {
            Some(r) if r.line.is_some() && !r.stopped => r
                .done
                .iter()
                .filter_map(|(id, o)| match o {
                    Outcome::Failed(why) => Some((id.clone(), failed_words(why))),
                    Outcome::NotJudged => Some((id.clone(), recheck_run::NO_VERDICT.into())),
                    Outcome::Passed => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The end line of the re-check this screen started, once it ended.
    pub(super) fn start_recheck_line(&self) -> Option<String> {
        self.start.recheck.as_ref().and_then(|r| r.line.clone())
    }

    /// A read is good: the end line of a re-check stopped while the project
    /// could not be read says why it could not be then, no longer why it cannot
    /// be the next time ([`App::start_recheck_unread`]).
    pub(crate) fn start_recheck_read(&mut self) {
        if let Some(r) = self.start.recheck.as_mut() {
            r.unread = false;
        }
    }

    /// The same line of one stopped while the project could not be read, for
    /// as long as it cannot be: it says why, and what is not known.
    pub(super) fn start_recheck_unread(&self) -> Option<String> {
        self.unread()?;
        let r = self.start.recheck.as_ref().filter(|r| r.unread)?;
        r.line.clone()
    }

    /// Which screen, when a re-check is due or on; `None` otherwise.
    pub(super) fn start_recheck_screen(&self) -> Option<Screen> {
        if self.recheck_run.is_some() {
            return Some(Screen::Rechecking);
        }
        if !self.start_recheck_failed().is_empty() {
            return Some(Screen::NeedsYou(self.start_run_plan()));
        }
        let due = self.made_elsewhere_pieces();
        (!due.is_empty()).then_some(Screen::Recheck(due))
    }

    /// The cells while pieces wait for (or are in) their re-check here:
    /// those pieces `□`, the one in hand `▣`, the rest as they are; and the
    /// line under them, the pieces to check first.
    fn start_recheck_cells(&self, due: &[String], in_hand: Option<&str>) -> (Vec<Cell>, String) {
        let plan = self.start_run_plan();
        let order = self.snapshot.execution_order();
        let base = self.start_cells(&plan);
        let mut cells = Vec::new();
        let mut rest = Vec::new();
        for (cell, i) in base.into_iter().zip(order) {
            let id = self.snapshot.units.get(i).map(|u| u.unit.id.as_str());
            let cell = match id {
                Some(id) if Some(id) == in_hand => Cell::InHand,
                Some(id) if due.iter().any(|d| d == id) => Cell::ToGo,
                _ => {
                    rest.push(cell);
                    cell
                }
            };
            cells.push(cell);
        }
        let to_check = due.len() + usize::from(in_hand.is_some());
        let mut line = format!("{to_check} to check on this computer");
        let others = Counts::of(&rest).line();
        if !others.is_empty() {
            line = format!("{line} · {others}");
        }
        (cells, line)
    }

    /// The stations while pieces wait for their check here: the read
    /// done, the crab at "move".
    fn start_recheck_stations(&self) -> ([crate::start::Station; 5], f32) {
        use StationState::{Ahead, Done, Here};
        let (done, all) = self.start_count();
        (
            stations(
                [Done, Done, Here, Ahead, Ahead],
                Some(format!("{done} of {all}")),
            ),
            2.0 + done as f32 / all.max(1) as f32,
        )
    }

    /// A. Pieces checked elsewhere: that check here comes first.
    pub(super) fn start_recheck(&self, due: &[String]) -> Start {
        let n = due.len();
        let (cells, cells_line) = self.start_recheck_cells(due, None);
        let (st, at) = self.start_recheck_stations();
        let (their, they) = if n == 1 {
            ("its", "it")
        } else {
            ("their", "each")
        };
        let rows = vec![
            Row::Heading(format!(
                "One thing first: check {} on this computer",
                pieces(n)
            )),
            fact("Pieces", named(due), State::Attention),
            Row::More(format!(
                "came with this folder; {their} last check was made elsewhere, not here"
            )),
            fact(
                "The check",
                format!(
                    "the judge builds {they} and compares it with your C here; no model is asked"
                ),
                State::Plain,
            ),
        ];
        Start {
            name: self.start_name(),
            under: "to Rust".into(),
            stations: st,
            at,
            mood: Mood::Still,
            cells,
            cells_line,
            rows,
            action: Some(format!("press Space to check {}", it_them(n))),
            note: None,
            keys: keys(&[
                ("i", "the pieces"),
                ("d", "every step, by hand"),
                ("?", "help"),
                ("q", "quit"),
            ]),
            frame: 0,
            motion: true,
            waits: false,
            said: false,
        }
    }

    /// The re-check on: which piece, the last one's outcome, Esc.
    pub(super) fn start_rechecking(&self, now: Instant) -> Start {
        let Some(run) = self.recheck_run.as_ref() else {
            return self.start_recheck(&[]);
        };
        let (waits, stops) = (self.run_stands(), self.run_stops());
        let n = run.pieces.len();
        let in_hand = run.piece();
        let left: Vec<String> = run
            .pieces
            .iter()
            .skip(run.at + 1)
            .map(|(id, _)| id.clone())
            .collect();
        let (cells, cells_line) = self.start_recheck_cells(&left, in_hand);
        let (st, at) = self.start_recheck_stations();
        let mut rows = Vec::new();
        if let Some(id) = in_hand {
            let mut words = format!("piece {} of {n}: {id}", (run.at + 1).min(n));
            if stops {
                words = format!("the re-check {}", super::STOPS_WORDS);
            } else if waits {
                words.push_str(" waits until the project can be read");
            }
            rows.push(fact("Now", words, State::Plain));
        }
        if let Some((id, o)) = run.done.last() {
            let (words, state) = match o {
                Outcome::Passed => (format!("{id} is checked on this computer"), State::Good),
                Outcome::Failed(why) => (format!("{id}: {}", failed_words(why)), State::Attention),
                Outcome::NotJudged => (
                    format!("{id}: {}", recheck_run::NO_VERDICT),
                    State::Attention,
                ),
            };
            rows.push(fact("Last", words, state));
        }
        let note = if stops {
            None
        } else if run.stopping() {
            Some("stopping after this piece".to_string())
        } else {
            self.start_activity(now)
        };
        Start {
            name: self.start_name(),
            under: "to Rust".into(),
            stations: st,
            at,
            mood: if waits { Mood::Still } else { Mood::Walking },
            cells,
            cells_line,
            rows,
            action: None,
            note,
            keys: keys(
                &[
                    (
                        "Esc",
                        if waits {
                            "stop the re-check"
                        } else {
                            "stop after this piece"
                        },
                    ),
                    ("d", "watch every step"),
                    ("q", "quit"),
                ][usize::from(run.stopping())..],
            ),
            frame: 0,
            motion: true,
            waits: false,
            said: run.stopping() && !stops,
        }
    }

    /// Space on A: the step-by-step view's own re-check of them all, as
    /// its item and its dialog do it — the item's guards, the dialog
    /// opened by the item and closed with Run, as `y` closes it (the
    /// screen has said what happens). A refusal is the note.
    pub(super) fn start_recheck_run(&mut self, due: &[String]) -> Command {
        let before = self.notice.clone();
        let mut it = menu::item(
            recheck_run::recheck_here_words(due.len()),
            Action::RecheckHere,
            None,
        );
        it.greyed = self.busy().or_else(|| self.question_open_refusal());
        if let Some(why) = it.greyed {
            self.start.note = Some(why);
            return Command::None;
        }
        let mut command = self.choose(&it);
        if matches!(&self.mode, Mode::Dialog(c) if matches!(c.purpose, Purpose::RecheckHere(_))) {
            if let Mode::Dialog(confirm) = std::mem::replace(&mut self.mode, Mode::Normal) {
                command = self.close_dialog(*confirm, Choice::Run);
            }
        }
        if self.recheck_run.is_some() {
            self.start.recheck = Some(Rechecked::default());
        } else if self.notice != before {
            self.start.note = self.notice.as_ref().map(|n| n.text.clone());
        }
        command
    }

    /// The piece states that only wait for this re-check (left off the
    /// lists of what needs the person: the re-check is offered first).
    pub(super) fn start_only_recheck(&self, id: &str) -> bool {
        matches!(
            self.start_state_of(id),
            Some(UnitState::Attention(Cause::MadeElsewhere { .. }))
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::files::{Cause, UnitState};

    /// "Before you start" does not list a piece that only waits for its
    /// check here among what needs the person; any other piece that needs
    /// the person still is.
    #[test]
    fn needs_you_first_leaves_out_a_piece_only_due_its_check_here() {
        let mut app = crate::app::tests::app_of("targets/zopfli", "start-recheck-before");
        let order = app.snapshot.execution_order();
        let (a, b) = (order[0], order[1]);
        let id_a = app.snapshot.units[a].unit.id.clone();
        let id_b = app.snapshot.units[b].unit.id.clone();
        app.files.units[a].state =
            UnitState::Attention(Cause::MadeElsewhere { unit: id_a.clone() });
        app.files.units[b].state = UnitState::Failing;
        let plan = app.start_run_plan();
        assert!(!plan.taken.is_empty());
        let rows = format!("{:?}", app.start_before(&plan).rows);
        assert!(rows.contains("Needs you first"), "{rows}");
        // Listed as a fact of its own ("u-hash: …"), or not at all.
        assert!(rows.contains(&format!("value: \"{id_b}: ")), "{rows}");
        assert!(!rows.contains(&format!("value: \"{id_a}: ")), "{rows}");
    }
}
