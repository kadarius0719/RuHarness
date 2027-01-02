//! The row under the action: everything that wants it, and which one gets it.
//!
//! What an early Space is told is not among them: it has a place of its own
//! ([`crate::start::Start::answer`]), drawn before whatever is said here.

use super::Screen;
use crate::app::App;
use crate::start;
use std::time::Instant;

/// Each thing that is said under the action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteBy {
    /// A request of the chat's waits for its answer.
    Chat,
    /// The run is paused at the usage limit.
    Pause,
    /// Esc was pressed: what is going stops after the step in hand.
    Stopping,
    /// The step in hand, in its own words.
    Step,
    /// What the last key or read came to: a refusal, where Esc stopped.
    Told,
    /// What Space says of what is going.
    Going,
    /// How the re-check from this screen ended when the project could not be
    /// read, for as long as it cannot be: why, and what is not known.
    EndedUnread,
    /// Why the project cannot be read.
    Unread,
    /// How the re-check from this screen ended.
    Ended,
}

impl NoteBy {
    /// They all, the one that gets the row first. A new one has to be given its
    /// place here.
    pub(crate) fn all() -> impl Iterator<Item = NoteBy> {
        std::iter::successors(Some(NoteBy::Chat), |by| {
            Some(match by {
                NoteBy::Chat => NoteBy::Pause,
                NoteBy::Pause => NoteBy::Stopping,
                NoteBy::Stopping => NoteBy::Step,
                NoteBy::Step => NoteBy::Told,
                NoteBy::Told => NoteBy::Going,
                NoteBy::Going => NoteBy::EndedUnread,
                NoteBy::EndedUnread => NoteBy::Unread,
                NoteBy::Unread => NoteBy::Ended,
                NoteBy::Ended => return None,
            })
        })
    }

    /// It answers the key just pressed, as a running step's own words do not:
    /// when rows run out it stays and the body's go.
    pub(super) fn answers(self) -> bool {
        matches!(self, NoteBy::Stopping | NoteBy::Told | NoteBy::Going)
    }
}

impl App {
    /// What stands under the action of `screen` at `now`, and whose it is.
    pub(super) fn start_note(&self, screen: &Screen, now: Instant) -> Option<(NoteBy, String)> {
        NoteBy::all().find_map(|by| Some((by, self.start_says(by, screen, now)?)))
    }

    /// What `by` has to say now, if anything.
    fn start_says(&self, by: NoteBy, screen: &Screen, now: Instant) -> Option<String> {
        match by {
            // A request of the chat's is answered in the chat pane: said here
            // with the way to it, as the status row says it outside the chat.
            NoteBy::Chat => {
                let r = self.asks.shown()?;
                Some(format!("The chat asks: {} — d shows it", r.words))
            }
            // The fullest of the pause's sentences that fits in two lines of
            // the window.
            NoteBy::Pause => {
                let peek = self.plan_run_peek().filter(|p| p.paused)?;
                let w = self.start_width();
                let fits = |l: &&String| start::note_fits(l, w, 2);
                let lines = &peek.pause_lines;
                lines.iter().find(fits).or(lines.last()).cloned()
            }
            NoteBy::Stopping => match screen {
                Screen::Running if self.run_ends() && !self.run_stops() => {
                    Some("stopping after this step".into())
                }
                Screen::Rechecking if !self.run_stops() => {
                    let stopping = self.recheck_run.as_ref().is_some_and(|r| r.stopping());
                    stopping.then(|| "stopping after this piece".into())
                }
                Screen::Chain => {
                    let stop = self.start.chain.as_ref().is_some_and(|c| c.stop);
                    stop.then(|| "stopping after this step".into())
                }
                _ => None,
            },
            NoteBy::Step => match screen {
                Screen::Running => self.start_activity(now),
                Screen::Rechecking if !self.run_stops() => self.start_activity(now),
                _ => None,
            },
            NoteBy::Told => self.start.note.clone(),
            NoteBy::Going => self.start_asked(screen).map(str::to_string),
            NoteBy::EndedUnread => self.start_recheck_unread(),
            NoteBy::Unread => self.unread_line().filter(|_| !screen.is_busy()),
            NoteBy::Ended => self.start_recheck_line(),
        }
    }

    /// Whose note stands there now, for the tests that go through them all.
    #[cfg(test)]
    pub(crate) fn start_note_by(&self, now: Instant) -> Option<NoteBy> {
        self.start_note(&self.start_screen(), now).map(|(by, _)| by)
    }
}
