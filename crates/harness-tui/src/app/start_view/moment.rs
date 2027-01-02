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
//!
//! The second belongs to an act. Where Space is refused ([`Refusal`]) there is
//! nothing to start by habit: nothing waits, and Space gets the refusal's
//! words. When that gives way to an act by itself, the second begins then.

use super::{Screen, NOTHING_HERE};
use crate::app::{Act, App, SpaceStep};
use crate::menu::{Action, Hold, Item};
use crate::next::Advice;
use crate::tree::Selection;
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
    /// Opens the line that says how the program is run.
    SayRun,
    /// Shows the one thing in the detail view.
    See,
}

/// What Space would do now: two equal offers are the same act on the same
/// things. There is none where Space is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Offer {
    /// The act.
    act: Does,
    /// What it is about: the pieces, the program, the step's words.
    of: Vec<String>,
}

/// Each way Space starts nothing on the start screen, and is told why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The screen is of something at work: Space says what it does.
    AtWork,
    /// A run would ask the chat, which cannot be used, and Space has no way to
    /// mend it.
    Chat,
    /// There is no step.
    NoStep,
    /// What keeps every writing act from starting.
    Held(Hold),
    /// A piece has a question open.
    Question,
    /// The program chosen cannot be accepted before something is said
    /// ([`App::accept_needs`]).
    Needs,
    /// The step's own item says why not.
    Item,
}

#[cfg(test)]
impl Refusal {
    /// They all, for the tests that go through them. A new one has to be given
    /// its place here.
    pub(crate) fn all() -> impl Iterator<Item = Refusal> {
        std::iter::successors(Some(Refusal::AtWork), |r| {
            Some(match r {
                Refusal::AtWork => Refusal::Chat,
                Refusal::Chat => Refusal::NoStep,
                Refusal::NoStep => Refusal::Held(Hold::Command),
                Refusal::Held(Hold::Command) => Refusal::Held(Hold::NoHarness),
                Refusal::Held(Hold::NoHarness) => Refusal::Held(Hold::LockUnread),
                Refusal::Held(Hold::LockUnread) => Refusal::Held(Hold::Elsewhere),
                Refusal::Held(Hold::Elsewhere) => Refusal::Question,
                Refusal::Question => Refusal::Needs,
                Refusal::Needs => Refusal::Item,
                Refusal::Item => return None,
            })
        })
    }
}

/// A [`Refusal`], and the words Space gets for it.
pub(super) struct Refused {
    pub by: Refusal,
    pub words: String,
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
    /// The key or click in hand took that answer away: what stood under it was
    /// not to be seen until now.
    hid: bool,
    /// The key in hand waited for an answer: what it changes comes after it.
    /// Until a frame has shown it.
    answered: bool,
    /// The person's key changed what Space does and left the begin chain on,
    /// which says in the same pass of the loop whether it has a step.
    hand: bool,
}

impl Moment {
    /// Whether an early Space's answer stood over the note until this key.
    pub(super) fn hid(&self) -> bool {
        self.hid
    }
}

impl App {
    /// What Space would do now; `None` where it is refused.
    fn start_offer(&self) -> Option<Offer> {
        self.start_act().ok()
    }

    /// What refuses Space now, and its words: [`App::start_space`] asks this
    /// before it does anything, so nothing is begun where it is refused.
    pub(super) fn start_refused(&self) -> Option<Refused> {
        self.start_act().err()
    }

    /// What Space would do now, or what refuses it.
    fn start_act(&self) -> Result<Offer, Refused> {
        let screen = self.start_screen();
        let at_work = || Refused {
            by: Refusal::AtWork,
            // By the state at each frame ([`App::start_asked`]).
            words: String::new(),
        };
        if screen.is_busy() {
            return Err(at_work());
        }
        let no_step = |words: String| Refused {
            by: Refusal::NoStep,
            words,
        };
        let plain = |act: Does, of: Vec<String>| Ok(Offer { act, of });
        if self.unread().is_some() {
            return plain(Does::Read, Vec::new());
        }
        let guarded = |refused: Option<Refused>, act: Does, of: Vec<String>| match refused {
            Some(why) => Err(why),
            None => plain(act, of),
        };
        match screen {
            Screen::Running | Screen::Rechecking | Screen::Chain => Err(at_work()),
            Screen::Recheck(due) => guarded(self.start_run_refused(), Does::Check, due),
            Screen::Before(_) if self.start_chat_fix() => plain(Does::Fix, Vec::new()),
            Screen::Before(plan) => {
                if let Some(words) = self.start_chat_words() {
                    let by = Refusal::Chat;
                    return Err(Refused { by, words });
                }
                let act = match self.start_count().0 {
                    0 => Does::Start,
                    _ => Does::GoOnWithRun,
                };
                let pieces = plan.taken.iter().map(|t| t.id.clone()).collect();
                guarded(self.start_run_refused(), act, pieces)
            }
            Screen::NeedsYou(plan) => match self.start_opens(&plan) {
                Some(id) => plain(Does::Open, vec![id]),
                None => Err(no_step(NOTHING_HERE.into())),
            },
            Screen::End => match self.next_step().filter(Advice::has_step) {
                Some(next) => guarded(
                    self.start_step_refused(&next, true),
                    Does::Next,
                    vec![next.text],
                ),
                None => Err(no_step(self.start_end_words())),
            },
            Screen::Stopped => plain(Does::Log, Vec::new()),
            Screen::Begin => guarded(
                self.start_first_refused(Act::CheckUp, None),
                Does::Begin,
                Vec::new(),
            ),
            Screen::GoOn(next) => {
                let refused = match &next.action {
                    // It opens the tool, which no guard here refuses.
                    Some(Action::OpenTool(_)) => None,
                    Some(Action::AcceptProgram { id, .. }) => {
                        self.start_first_refused(Act::ProjectAccept, Some(id))
                    }
                    _ => self.start_first_refused(Act::ProjectMap, None),
                };
                guarded(refused, Does::GoOn, vec![next.text])
            }
            Screen::Which(ids) => {
                let chosen = self.start.choice.min(ids.len().saturating_sub(1));
                match ids.get(chosen) {
                    Some(id) => guarded(self.start_take_refused(id), Does::Take, vec![id.clone()]),
                    None => Err(no_step(NOTHING_HERE.into())),
                }
            }
            // The line is typed in the cockpit's own box; while a command runs
            // here it begins as the other first steps do, and waits.
            Screen::HowBuilt(next) => plain(Does::Say, vec![next.text]),
            Screen::HowRun(id) => guarded(self.start_say_run_refused(), Does::SayRun, vec![id]),
            Screen::OneThing(next) => plain(Does::See, vec![next.text]),
            Screen::Tool(next) => match next.filter(Advice::has_step) {
                Some(next) => guarded(
                    self.start_step_refused(&next, false),
                    Does::Next,
                    vec![next.text],
                ),
                None => Err(no_step(NOTHING_HERE.into())),
            },
        }
    }

    /// Refused by `hold`, in its words.
    fn start_held(&self, hold: Hold) -> Refused {
        Refused {
            by: Refusal::Held(hold),
            words: self.hold_words(hold),
        }
    }

    /// What refuses the run, and the check of the pieces made elsewhere.
    fn start_run_refused(&self) -> Option<Refused> {
        let by = Refusal::Question;
        self.hold()
            .map(|hold| self.start_held(hold))
            .or_else(|| (self.question_open_refusal()).map(|words| Refused { by, words }))
    }

    /// What refuses the first steps, whose next command is `act`. Not a command
    /// that runs here: they begin all the same, and wait for its end.
    fn start_first_refused(&self, act: Act, unit: Option<&str>) -> Option<Refused> {
        if self.running {
            return None;
        }
        let by = Refusal::Question;
        self.hold()
            .map(|hold| self.start_held(hold))
            .or_else(|| (self.question_guard(act, unit, false)).map(|words| Refused { by, words }))
    }

    /// What refuses the line that says how the program is run. A box opens, and
    /// its Enter runs a command: a command here keeps it closed, as it does in
    /// the detail view, and with no `harness` nothing could come of it. What may
    /// be over by the time the line is typed (a command elsewhere, a question
    /// open) is said there at Enter, and `Esc not now` stays within reach.
    fn start_say_run_refused(&self) -> Option<Refused> {
        self.hold()
            .filter(|hold| matches!(hold, Hold::Command | Hold::NoHarness))
            .map(|hold| self.start_held(hold))
    }

    /// What refuses program `id` ([`App::start_take`]): what its accept needs
    /// first, as [`App::accept`] itself asks it. Then the first steps accept it,
    /// or a box opens: of the files to choose from, or its Accept's. With no
    /// `harness` nothing could come of either; what may be over by the time a box
    /// is answered (a command here or elsewhere) is said there.
    fn start_take_refused(&self, id: &str) -> Option<Refused> {
        let needs = self.project_offered(id).and_then(|o| self.accept_needs(o));
        if let Some(words) = needs {
            let by = Refusal::Needs;
            return Some(Refused { by, words });
        }
        if self.start_can_accept(id) {
            return self.start_first_refused(Act::ProjectAccept, Some(id));
        }
        (self.config.harness.is_none()).then(|| self.start_held(Hold::NoHarness))
    }

    /// What refuses the Next step `next`: on the finished screen (`end`) the
    /// row's own item is taken as it is, and everything else goes as Space does
    /// from the tool's row.
    fn start_step_refused(&self, next: &Advice, end: bool) -> Option<Refused> {
        if end {
            if let SpaceStep::Item(it) = self.space_step(next) {
                return self.start_item_refused(&it);
            }
        }
        if self.running {
            return Some(self.start_held(Hold::Command));
        }
        let (step, last) = self.space_end(Selection::Project);
        let words = match step {
            SpaceStep::Item(it) => return self.start_item_refused(&it),
            SpaceStep::Go(_) | SpaceStep::Menu => return None,
            SpaceStep::Done => self.tool_done(),
            SpaceStep::Nothing if last.text.is_empty() => NOTHING_HERE.into(),
            SpaceStep::Nothing => last.told(),
        };
        Some(Refused {
            by: Refusal::NoStep,
            words: super::steps::screen_words(&words),
        })
    }

    /// What greys the item, with its label as the menu says it.
    fn start_item_refused(&self, it: &Item) -> Option<Refused> {
        let why = it.greyed.as_ref()?;
        let by = match self.hold() {
            Some(hold) => Refusal::Held(hold),
            None if self.question_open_refusal().as_ref() == Some(why) => Refusal::Question,
            None => Refusal::Item,
        };
        let words = format!("{}: {why}", it.label);
        Some(Refused { by, words })
    }

    /// A guard is up that refuses most of what Space starts: what the loop looks
    /// at between two frames, so that one comes when a guard does or goes.
    pub(super) fn start_guarded(&self) -> bool {
        self.start_run_refused().is_some()
    }

    /// Space waits: what it does has just changed by itself, and a frame has
    /// shown it.
    pub fn start_waits(&self) -> bool {
        self.start.up && self.start.moment.since.is_some()
    }

    /// The screen is drawn at `t`: when Space now does something, and it is not
    /// what the last frame showed, nor what a key left, the second begins.
    pub(crate) fn start_drawn(&mut self, t: Instant) {
        let mut offer = self.start_offer();
        if offer.is_some() && self.start.moment.known.as_ref() != Some(&offer) {
            // A command started elsewhere may refuse it meanwhile.
            self.refresh_holder();
            offer = self.start_offer();
        }
        let m = &mut self.start.moment;
        if m.known.as_ref() != Some(&offer) {
            m.since = offer.is_some().then_some(t);
            if m.early != offer {
                m.early = None;
            }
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
    /// so. [`App::now`] is its time, from which the second runs again. Not
    /// where Space is refused, also by a command started elsewhere since the
    /// last look: it gets the refusal's words.
    pub(super) fn start_too_early(&mut self) -> bool {
        self.refresh_holder();
        let offer = self.start_offer();
        let m = &mut self.start.moment;
        let settled = m.since.is_none() && m.known.as_ref() == Some(&offer);
        if settled || offer.is_none() {
            return false;
        }
        m.early = offer;
        // The lock may have said just now that the act is free: no key did that.
        m.answered = true;
        true
    }

    /// What is said of a Space that came too early, while Space would still do
    /// the same: what it does, as the bottom line says it. It has a place of its
    /// own on the screen ([`crate::start::Start::answer`]), which no note takes.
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
            Does::SayRun => "to say how it is run".into(),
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

    /// What refuses Space now, for the tests that go through them all.
    #[cfg(test)]
    pub(crate) fn start_refusal(&self) -> Option<Refusal> {
        self.start_refused().map(|r| r.by)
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

    /// The next key or click: what was said of an early Space goes.
    pub(in crate::app) fn start_early_seen(&mut self) {
        let m = &mut self.start.moment;
        m.hid = m.early.take().is_some();
    }
}
