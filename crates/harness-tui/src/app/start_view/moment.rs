//! A moment before Space acts on a screen that has just changed by itself.
//!
//! A run ends, a check stops, a read lands: what Space does on the start
//! screen is then another thing, and a Space pressed out of habit for the
//! screen before would start it. So for a second Space does nothing, and the
//! action's line is drawn as a dialog draws a button that waits. The second is
//! counted as a dialog counts its own (see [`crate::dialog`]): from the first
//! frame that showed the change, and from the last input; one pressed too
//! early is dropped, never kept, and starts the second again.
//!
//! A change the person's own key makes at once (`s`, a choice moved, a dialog
//! closed) is expected, and nothing waits. One that comes later than its key,
//! such as what Check again found, waits like any other.

use super::Screen;
use crate::app::App;
use crate::next::Advice;
use std::time::{Duration, Instant};

/// How long Space does nothing.
pub const MOMENT: Duration = Duration::from_secs(1);

/// The acts of Space on the start screen, one for each screen it has an
/// action on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    /// Reads the project again.
    Read,
    /// Starts the run, the first and a later one.
    Start,
    GoOnWithRun,
    /// Opens the dialog of the chat's trouble.
    Fix,
    /// Checks the pieces made elsewhere.
    Check,
    /// Opens the piece that needs the person.
    Open,
    /// The cockpit's Next step, on the finished screen and the tool's.
    Next,
    /// Opens the log of the step that failed.
    Log,
    /// Begins the first steps, and goes on with them.
    Begin,
    GoOn,
    /// Takes the program chosen.
    Take,
    /// Opens the line that says how the project is built.
    Say,
    /// Shows the one thing in the detail view.
    See,
}

/// What Space would do: two equal offers are the same act on the same things.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Offer {
    /// The act.
    act: Does,
    /// What it is about: the pieces, the program, the step's words.
    of: Vec<String>,
    /// A guard refuses it now (a command at work, a question open).
    refused: bool,
}

/// The wait's state, kept with the start screen's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moment {
    /// What Space did as the last frame showed it, or as the person's key left
    /// it; `None` before the first frame of a screen that opened by itself.
    known: Option<Option<Offer>>,
    /// Space waits: when a frame first showed what it does now.
    since: Option<Instant>,
    /// What a Space came too early for: said until the next key.
    early: Option<Offer>,
    /// The key in hand waited for an answer: what it changes comes after it.
    /// Until a frame has shown it.
    answered: bool,
    /// The person's key changed what Space does and left the begin chain on,
    /// which says in the same pass of the loop whether it has a step.
    hand: bool,
}

impl App {
    /// What Space would do now; `None` where it starts nothing: something is
    /// going, or there is no step.
    fn start_offer(&self) -> Option<Offer> {
        let screen = self.start_screen();
        if screen.is_busy() {
            return None;
        }
        let plain = |act: Does, of: Vec<String>| {
            Some(Offer {
                act,
                of,
                refused: false,
            })
        };
        if self.unread().is_some() {
            return plain(Does::Read, Vec::new());
        }
        let starts = |act: Does, of: Vec<String>| {
            Some(Offer {
                act,
                of,
                refused: self.start_refused(),
            })
        };
        let step = |next: Option<Advice>| -> Option<Offer> {
            starts(Does::Next, vec![next.filter(Advice::has_step)?.text])
        };
        match screen {
            Screen::Running | Screen::Rechecking | Screen::Chain => None,
            Screen::Recheck(due) => starts(Does::Check, due),
            Screen::Before(_) if self.start_chat_fix() => plain(Does::Fix, Vec::new()),
            Screen::Before(_) if self.chat_unavailable().is_some() => None,
            Screen::Before(plan) => {
                let act = match self.start_count().0 {
                    0 => Does::Start,
                    _ => Does::GoOnWithRun,
                };
                starts(act, plan.taken.iter().map(|t| t.id.clone()).collect())
            }
            Screen::NeedsYou(plan) => plain(Does::Open, vec![self.start_opens(&plan)?]),
            Screen::End => step(self.next_step()),
            Screen::Stopped => plain(Does::Log, Vec::new()),
            Screen::Begin => starts(Does::Begin, Vec::new()),
            Screen::GoOn(next) => starts(Does::GoOn, vec![next.text]),
            Screen::Which(ids) => {
                let chosen = self.start.choice.min(ids.len().saturating_sub(1));
                starts(Does::Take, vec![ids.get(chosen)?.clone()])
            }
            Screen::HowBuilt(next) => starts(Does::Say, vec![next.text]),
            Screen::OneThing(next) => plain(Does::See, vec![next.text]),
            Screen::Tool(next) => step(next),
        }
    }

    /// A guard refuses what Space would start: a command at work, no command
    /// to run, a question open.
    pub(super) fn start_refused(&self) -> bool {
        self.busy().is_some() || !self.open_questions().is_empty()
    }

    /// Space waits: what it does has just changed by itself, and a frame has
    /// shown it.
    pub fn start_waits(&self) -> bool {
        self.start.up && self.start.moment.since.is_some()
    }

    /// The screen is drawn at `t`: when what Space does is not what the last
    /// frame showed, nor what a key left, the second begins.
    pub(crate) fn start_drawn(&mut self, t: Instant) {
        let offer = self.start_offer();
        let m = &mut self.start.moment;
        if m.known.as_ref() != Some(&offer) {
            m.since = offer.is_some().then_some(t);
            m.known = Some(offer);
        }
        m.answered = false;
        m.hand = false;
    }

    /// The begin chain's step is over ([`App::start_chain_step`]). When the
    /// person's key of this same pass left the chain on and it ends here, what
    /// the screen offers now is what that key left: a box that Space opened,
    /// closed again, is the screen from before it. Nothing waits.
    pub(super) fn start_chain_settled(&mut self) {
        if std::mem::take(&mut self.start.moment.hand) && !self.start_chain_on() {
            self.start.moment.known = Some(self.start_offer());
        }
    }

    /// The event loop's check after a draw, as a dialog's: the second is over
    /// once it has passed since that frame and since the last input, with no
    /// input `pending`.
    pub(crate) fn start_arm(&mut self, now: Instant, pending: bool) {
        let last = self.now;
        let m = &mut self.start.moment;
        let over = m
            .since
            .is_some_and(|s| now.saturating_duration_since(s.max(last)) >= MOMENT);
        if over && !pending {
            m.since = None;
        }
    }

    /// Before a key or the mouse is handled: whether what it changes on the
    /// start screen is the person's doing, for [`App::start_by_hand`]. Not when
    /// the screen had changed by itself and Space still waits: its second runs
    /// on.
    pub(crate) fn start_at_hand(&self) -> Option<bool> {
        let m = &self.start.moment;
        if !self.start.up {
            return Some(true);
        }
        let settled = m.since.is_none() && m.known == Some(self.start_offer());
        settled.then_some(false)
    }

    /// The key or the click is handled: the screen it opened, or what it changed
    /// on the one that was up, is known, and nothing waits.
    pub(crate) fn start_by_hand(&mut self, at_hand: Option<bool>) {
        let Some(opened) = at_hand else {
            return;
        };
        if !self.start.up || self.start.moment.answered {
            return;
        }
        let offer = Some(self.start_offer());
        if opened || self.start.moment.known != offer {
            self.start.moment = Moment {
                known: offer,
                hand: self.start_chain_on(),
                ..Moment::default()
            };
        }
    }

    /// The key in hand waited for an answer from outside (Check again): what
    /// Space does by it is new to the person.
    pub(crate) fn start_answered(&mut self) {
        self.start.moment.answered = true;
    }

    /// Space, or a click on the action, came too early: it is dropped and said
    /// so. [`App::now`] is its time, from which the second runs again.
    pub(super) fn start_too_early(&mut self) -> bool {
        let offer = self.start_offer();
        let m = &mut self.start.moment;
        let settled = m.since.is_none() && m.known.as_ref() == Some(&offer);
        if settled || offer.is_none() {
            return false;
        }
        m.early = offer;
        true
    }

    /// What is said of a Space that came too early, while Space would still do
    /// the same: what it does, as the bottom line says it.
    pub(super) fn start_early_words(&self) -> Option<String> {
        let early = self.start.moment.early.as_ref()?;
        if self.start_offer().as_ref() != Some(early) {
            return None;
        }
        let of = || early.of.first().map_or("", String::as_str);
        let does = match early.act {
            Does::Read => "to read the project again".into(),
            Does::Start => "to start the run".into(),
            Does::GoOnWithRun => "to go on with the run".into(),
            Does::Fix => "to see how to fix it".into(),
            Does::Check => format!("to check {}", super::recheck::it_them(early.of.len())),
            Does::Open => format!("to open {}", of()),
            Does::Next => "for the next step".into(),
            Does::Log => "to see what happened".into(),
            Does::Begin => "to begin".into(),
            Does::GoOn => "to go on".into(),
            Does::Take => format!("to take {}", of()),
            Does::Say => "to say how your project is built".into(),
            Does::See => "to see it".into(),
        };
        Some(format!(
            "One moment: the screen has just changed. Press Space again {does}"
        ))
    }

    /// The act by its name here, for the tests that go through them all.
    #[cfg(test)]
    pub(crate) fn start_does(&self) -> Option<String> {
        self.start_offer().map(|o| format!("{:?}", o.act))
    }

    /// The way out of a chat that cannot be used, for a card over the start
    /// screen: its Space, or, where Space does something else first, the detail
    /// view's menu. `None` while the detail view is under the card.
    pub(in crate::app) fn start_chat_way(&self) -> Option<&'static str> {
        if !self.start.up {
            return None;
        }
        Some(match self.start_offer().map(|o| o.act) {
            Some(Does::Fix) => "Space on the start screen shows how to fix it",
            _ => {
                "d on the start screen shows every step, and the tool row's menu there has \
                 Check the chat's connection"
            }
        })
    }

    /// The next key: what was said of an early Space goes.
    pub(super) fn start_early_seen(&mut self) {
        self.start.moment.early = None;
    }
}
