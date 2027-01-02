//! The Next step (docs/reviews/2026-10-18-cockpit-usability-critique.md,
//! pass 1): every View says, in one line, what to do now, and the Enter
//! menu opens on that action, first and highlighted, with the same line as
//! its reason. One rule per node, read from the state the View shows; never
//! model work started on its own — a model item is only recommended, and
//! still goes through the chat and its dialog.

use crate::app::{Act, App};
use crate::featmap;
use crate::files::{Cause, FileState, UnitState};
use crate::menu::Action;
use crate::model::DriverState;
use crate::tree::Selection;
use harness_core::perf::budget::{self, Assessment, Reading, Unjudged, WorkloadReading};
use harness_core::ruled_out::First;

/// The Next step of a piece whose answer the cockpit's own command judges
/// ([`App::answer_judged`]).
const ANSWER_JUDGED_NEXT: &str = "nothing to do — the answer to its question is being judged";

/// The Next step of a piece (or its try) whose question the cockpit's chat
/// is answering right now ([`App::chat_answering`]): nothing to do, with
/// [`App::stop_the_chat`] after it.
pub const CHAT_ANSWERING_NEXT: &str = "the chat is answering — nothing to do";

/// The key that stops the chat's reply, as a Next step says it. Not Esc: in the
/// chat that declines a request or holds an answer first.
pub const CHAT_STOP_NEXT: &str = "; Ctrl-C in the chat stops it";

/// The same once the question goes on only when the project can be read
/// ([`App::piece_waits_for_project`]).
pub const WAITS_FOR_PROJECT_NEXT: &str = "its question goes on once the project can be read";

/// The same between the person's stop of the run of the plan and its end
/// ([`App::piece_run_stops`]).
pub const RUN_STOPS_NEXT: &str = "nothing to do yet — the plan run is stopping";

/// The Next step of a piece (or its try) whose try a chat asked for and
/// left unanswered, when no chat answers it now (the cockpit was started
/// again, or the chat ended its reply first): the person has no answer to
/// write, so Space opens the try's Drop dialog.
pub const LEFT_BY_A_CHAT_NEXT: &str =
    "drop the try an earlier chat left unfinished, then ask again";

/// What to do now, in words, and the menu item that does it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Advice {
    /// The Next step, a sentence (the View's "Next: …" line).
    pub text: String,
    /// The item the menu puts first, when one does it.
    pub action: Option<Action>,
    /// Why that item, for the menu's "recommended:" line, when the text's
    /// lead would only repeat the item (the Project view's).
    pub reason: Option<String>,
    /// The row the step lives on, when it is not the row that shows the
    /// line: Space goes there first, then does that row's own step
    /// (docs/COCKPIT-WRAPPER-DESIGN.md §9.8).
    pub at: Option<Selection>,
    /// The step is a choice between acts of its row ("accept it as it is,
    /// or Make it faster"): Space opens the row's menu on the recommended
    /// item.
    pub choice: bool,
    /// Nothing to do on this row: [`App::advice`] names the tool's next
    /// step instead.
    pub idle: bool,
    /// The step needs the chat, which cannot run it now: the command that
    /// does it in a terminal, shown only on the row's `i` card (never on
    /// the Next line or in a menu).
    pub terminal: Option<String>,
    /// What the Next line leaves to the card: one more line the row's `i`
    /// card says under it (a file's full path, a command run elsewhere).
    pub card: Option<String>,
}

/// The words Space and a finished tool's rows say when the whole tool has
/// nothing left ([`App::tool_done`] adds the pieces that stay in C; fix 11
/// of the newcomer walk: "done as far as this version goes" said nothing
/// the person could check).
pub const TOOL_DONE: &str = "Nothing to do — every piece that can move is in Rust and checked";

/// The lead of the tool row's line once everything that can move is done.
pub const DONE_LEAD: &str = "Done as far as this version goes";

/// The lead of the finish line: every piece in Rust and checked, and the
/// Rust program written to its folder, nothing newer since.
pub const FINISHED_LEAD: &str = "Done ✓ — your program is in Rust";

/// The lead of the finish line while a check holds a write back
/// ([`harness_core::status::holds_the_write_back`]): the program was written by
/// the person all the same, and what the check found is said before where.
pub const HELD_LEAD: &str = "Done, but ";

/// What the Next line ends with when Space does its step.
pub const SPACE_SUFFIX: &str = " — press Space";

/// What it ends with while the chat has the keyboard: Space types there
/// (as built (e) of §9.8).
pub const SPACE_SUFFIX_CHAT: &str = " — Tab to the list, then Space";

/// What it ends with while the chat has the keyboard and its input holds
/// the request the step itself typed there: Enter is the key (cmark's
/// loading, 2026-12-08: the line sent the person back to the list for a
/// request that was already typed and waiting).
pub const SPACE_SUFFIX_SEND: &str = " — press Enter to send it";

impl Advice {
    /// The step lives on `sel`.
    pub fn at(mut self, sel: Selection) -> Self {
        self.at = Some(sel);
        self
    }

    /// The step is a choice between the row's acts: its menu.
    pub fn choice(mut self) -> Self {
        self.choice = true;
        self
    }

    /// Space has a step to do for it: an act, a menu or a row to go to.
    pub fn has_step(&self) -> bool {
        self.action.is_some() || self.at.is_some() || self.choice
    }

    /// The tool row's line once nothing is left.
    pub fn is_done(&self) -> bool {
        self.text.starts_with(DONE_LEAD)
            || self.text.starts_with(TOOL_DONE)
            || self.text.starts_with(FINISHED_LEAD)
            || self.text.starts_with(HELD_LEAD)
    }

    /// The View's line: "Next: " and the sentence, capitalised — not
    /// when it starts with a name ("u-lib's Rust…").
    pub fn line(&self) -> String {
        let first = self.text.split(' ').next().unwrap_or_default();
        let word = first.chars().all(|c| c.is_ascii_lowercase() || c == ',');
        let mut chars = self.text.chars();
        let text = match chars.next() {
            Some(c) if word => c.to_uppercase().chain(chars).collect(),
            _ => self.text.clone(),
        };
        format!("Next: {text}")
    }

    /// The same sentence without its "Next: ": what Space says of a step it
    /// cannot take.
    pub fn told(&self) -> String {
        self.line().replacen("Next: ", "", 1)
    }
}

fn advice(text: impl Into<String>, action: Option<Action>) -> Advice {
    Advice {
        text: text.into(),
        action,
        ..Advice::default()
    }
}

/// A row with nothing to do: [`App::advice`] names the tool's step.
fn idle(text: impl Into<String>) -> Advice {
    Advice {
        text: text.into(),
        idle: true,
        ..Advice::default()
    }
}

/// `text` with its first word lowercased when it is an ordinary word
/// ("Accept …" → "accept …"; a name such as "u-lib" stays).
fn lower_first(text: &str) -> String {
    let first = text.split(' ').next().unwrap_or_default();
    let mut chars = first.chars();
    let ordinary = chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_lowercase() || c == '-' || c == '\'');
    if !ordinary {
        return text.to_string();
    }
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_ascii_lowercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// `text` with its first letter capitalised ("it moves last …" → "It
/// moves last …").
fn capital_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The act that starts on a part that is out of date: its way out's first
/// command, or none where the person has to say which way.
pub fn part_action(part: &harness_core::cut::PartOutOfDate) -> Option<Action> {
    match (part.kept, part.scan_first) {
        (true, _) => None,
        (false, true) => Some(Action::Act(Act::Scan)),
        (false, false) => Some(Action::Act(Act::Plan)),
    }
}

/// The act that answers a cause, if a menu item does.
pub fn cause_action(cause: &Cause) -> Option<Action> {
    match cause {
        Cause::Contradiction
        | Cause::PromotionInterrupted { .. }
        | Cause::StaleVerdict
        | Cause::NotJudged { .. }
        | Cause::OnlyCutOff
        | Cause::CalleeChanged(_)
        | Cause::ExportsChanged { .. }
        | Cause::MadeElsewhere { .. } => Some(Action::Act(Act::Verify)),
        Cause::SourceChanged => Some(Action::Act(Act::Plan)),
        Cause::PartOutOfDate(part) => part_action(part),
        Cause::TestProgramCheck { measure: true, .. } => Some(Action::Act(Act::MeasureTestProgram)),
        Cause::ChangedOutside | Cause::NoEvidence | Cause::TestProgramCheck { .. } => None,
    }
}

/// The act of [`crate::model::UnitView::before_new_rust`]'s words.
fn before_new_rust_action(unit: &crate::model::UnitView) -> Option<Action> {
    match unit.comes_first()? {
        First::NewTestProgram => Some(Action::GenDriver),
        First::Measure => Some(Action::Act(Act::MeasureTestProgram)),
        First::Person => None,
    }
}

/// The Next line of a piece still C whose test program is out of date: a
/// new one only when measuring this one again would not do, since a model
/// writes a new one and none is asked for a measure. Why it does not count
/// is on the card.
fn stale_test_program(unit: &crate::model::UnitView) -> Advice {
    let first = unit.comes_first();
    let why = (unit.report.test_program_leaning.as_ref()).filter(|_| {
        // A new one says by itself what was wrong with the old.
        first != Some(First::NewTestProgram)
    });
    Advice {
        card: why.map(|l| {
            format!(
                "Its test program does not count today: {}.",
                harness_core::text::safe_line(&l.words())
            )
        }),
        ..match first {
            Some(First::Measure) => advice(
                "Measure its test program again — no model is asked",
                Some(Action::Act(Act::MeasureTestProgram)),
            ),
            Some(First::Person) => advice(
                "press i: its card says what to do about its test program",
                None,
            ),
            _ => advice(
                "Make the test program again — ask in chat",
                Some(Action::GenDriver),
            ),
        }
    }
}

/// The Next line of a piece whose try the command line started and left
/// waiting for the person's answer: the chat answers only its own tries, so
/// Space opens the try's Drop dialog — the way to ask again here; where the
/// answer goes and how to answer it there is on the `i` card (no file of
/// ours on the bottom line).
pub const COMMAND_LINE_WAITS_NEXT: &str = "a try started on the command line waits for an answer \
     you write (its card says where) — or drop it and ask again here";

/// The Next line of a piece in Rust whose check is out of date and that a
/// Re-check would not check now: why, and the way out, is the line under its
/// state ([`harness_core::allowed::stops_a_check`]).
const WAITS_FOR_YOU: &str =
    "its last check is out of date, and it waits for you before the next one (the line above)";

/// The Next line of a piece whose re-check is due
/// ([`UnitState::RecheckDue`]): the facts and its Re-check, in one line.
pub fn recheck_due_next(changed: &[String]) -> String {
    format!(
        "in Rust and accepted; its last check is out of date: {} — Re-check it",
        crate::files::callee_changed(changed)
    )
}

/// The Next line of the piece holding `main` while it cannot move
/// ([`UnitState::MovesLast`]): nothing to do on it yet, and how far off it
/// is — "it moves last — 3 pieces to go before it"; with every other piece
/// in Rust, the whole-program check that is not set up (its card says how).
pub fn moves_last_next(p: Option<&crate::model::ProgramStart>) -> String {
    match p.map_or(0, |p| p.still_c.len()) {
        0 if p.is_some_and(|p| p.check_off.is_some()) => {
            "it moves last — the whole-program check is not set up yet; its card says how".into()
        }
        0 => "it moves last".into(),
        1 => "it moves last — 1 piece to go before it".into(),
        n => format!("it moves last — {n} pieces to go before it"),
    }
}

pub use crate::files::acceptable;

impl App {
    /// The Next step of a node (the selection, usually): never a chat item
    /// while the chat is unavailable (docs/CHAT-PANE-DESIGN.md §1.6). While
    /// the project cannot be read, every row's is the one step, to read it
    /// again ([`crate::app::unread`]).
    pub fn advice(&self, sel: &Selection) -> Option<Advice> {
        if self.unread().is_some() {
            return self.next_step();
        }
        self.advice_as_read(sel)
    }

    /// [`App::advice`] by the project as last read, whether it can be read
    /// now or not: the step line stays drawn from it. Never a step to offer.
    pub(crate) fn advice_as_read(&self, sel: &Selection) -> Option<Advice> {
        let a = self.advice_of(sel).map(|a| self.unless_chat_down(a))?;
        if !a.idle {
            return Some(a);
        }
        let idle = self.idle_advice();
        // The piece holding main that cannot move yet: how far off it is
        // leads, then the tool's step, which Space takes.
        let moves_last = self
            .owning_unit(sel)
            .and_then(|u| self.files.units.get(u))
            .is_some_and(|i| i.state == UnitState::MovesLast);
        if !(moves_last && matches!(sel, Selection::Unit(_))) {
            return Some(idle);
        }
        // The tool's step is this very row (its judge to set up): the lead
        // alone says it.
        if idle.at.as_ref() == Some(sel) {
            return Some(advice(capital_first(&a.text), None));
        }
        // How far off it is, then the tool's step, which Space takes.
        if !idle.has_step() || idle.is_done() {
            return Some(idle);
        }
        Some(Advice {
            text: format!(
                "{}; next: {}",
                capital_first(&a.text),
                lower_first(&idle.text)
            ),
            ..idle
        })
    }

    /// Space does the step of the Next line `a` (its line then ends with
    /// " — press Space"): it has one, nothing runs (Space would only say
    /// a command is running), no plan run is on (Space says it runs), and
    /// the tool is not done.
    pub fn space_does(&self, a: &Advice) -> bool {
        a.has_step()
            && !self.running
            && self.plan_run.is_none()
            && self.recheck_run.is_none()
            && !a.is_done()
    }

    /// The ending of a Next line Space does: ` — press Space` in the Files
    /// and View panes; while the chat has the keyboard, where Space types a
    /// space, ` — press Enter to send it` when the input holds the request
    /// the step typed for the selected row, else ` — Tab to the list, then
    /// Space`. While the project cannot be read the one step is to read it
    /// again, which sending that request does not do.
    pub fn space_suffix(&self) -> &'static str {
        if self.focus != crate::app::Focus::Chat {
            return SPACE_SUFFIX;
        }
        let typed = self.asks.offered.as_ref().is_some_and(|(text, row)| {
            *row == self.selection && self.chat.input.text.starts_with(text.as_str())
        });
        if typed && self.unread().is_none() {
            SPACE_SUFFIX_SEND
        } else {
            SPACE_SUFFIX_CHAT
        }
    }

    /// The finish line once the program is written and nothing is newer
    /// ([`App::finished_program_words`]); else [`TOOL_DONE`], then `; 2 stay
    /// in C (i on each says why)` when pieces stay in C (counted as the
    /// finished line counts them, [`App::pieces_that_stay_c`]), then what the
    /// checks of the whole program came to ([`App::checks_end_words`]), and
    /// `; written to ~/cmark-rust` when the program's folder is up to date.
    pub fn tool_done(&self) -> String {
        if let Some(words) = self.finished_program_words() {
            return words;
        }
        let done = match self.pieces_that_stay_c() {
            0 => TOOL_DONE.to_string(),
            1 => format!("{TOOL_DONE}; 1 stays in C (i on it says why)"),
            n => format!("{TOOL_DONE}; {n} stay in C (i on each says why)"),
        };
        crate::app::finished_line(
            &done,
            self.checks_end_words().as_deref(),
            self.rust_program_done_words().as_deref(),
        )
    }

    /// A row with nothing to do (docs/COCKPIT-WRAPPER-DESIGN.md §9.8): the
    /// tool's next step itself, naming its piece, which Space takes — from
    /// the row that step lives on; the tool done, its finish line. Never
    /// "nothing to do here" before a step (the cold walk of 2026-12-15: a
    /// finished piece read as if it owed an act).
    pub fn idle_advice(&self) -> Advice {
        let tool = self
            .next_step_as_read(true)
            .map(|t| self.unless_chat_down(t))
            .filter(|t| !t.is_done());
        let Some(tool) = tool else {
            return advice(self.tool_done(), None);
        };
        if !tool.has_step() {
            // The tool's line only reports (a command writing a piece's
            // records), or says a step the cockpit cannot take now (the
            // chat off): said as it is.
            return Advice {
                text: tool.text,
                terminal: tool.terminal,
                ..Advice::default()
            };
        }
        let at = tool.at.clone().or_else(|| match &tool.action {
            Some(Action::OpenUnit(id)) => Some(Selection::Unit(id.clone())),
            _ => Some(Selection::Project),
        });
        // The tool's act kept: the journey line names its stage; a menu
        // here recommends it only when it holds it.
        Advice {
            at,
            reason: None,
            ..tool
        }
    }

    /// The Next step the View pane shows while `sel` is selected — the
    /// line the `i` card ends with, computed here once so the two never
    /// disagree (the whole-journey check, item 12): the Project view's own
    /// Next step there, the row back to it on a tool's screen, else the
    /// selection's.
    pub fn pane_next(&self, sel: &Selection) -> Option<Advice> {
        if self.in_project_view() {
            // An accepted tool selected: Space opens the tool the person is
            // looking at (fix 12 of the newcomer walk).
            let tool = match sel {
                Selection::Tool(id) | Selection::Program(id) => self.project_tools().contains(id),
                _ => false,
            };
            if tool {
                self.project_row_advice(sel)
            } else {
                self.project_next()
            }
        } else if self.unread().is_some() {
            self.next_step()
        } else {
            self.pane_next_as_read(sel)
        }
    }

    /// [`App::pane_next`] on a tool's screen by the project as last read,
    /// whether it can be read now or not: what a card keeps of it. Never a
    /// step to offer.
    pub(crate) fn pane_next_as_read(&self, sel: &Selection) -> Option<Advice> {
        if *sel == Selection::ProjectHome {
            self.project_row_advice(sel)
        } else {
            self.advice_as_read(sel)
        }
    }

    /// `sel` is a finished piece's row (the piece, its try, its crate or
    /// one of its files): in Rust with nothing of its own to do, so its
    /// Next line is the tool's step — and its step line the tool row's.
    pub(crate) fn finished_piece_row(&self, sel: &Selection) -> bool {
        let Some(u) = self.owning_unit(sel) else {
            return false;
        };
        let done = self
            .snapshot
            .units
            .get(u)
            .zip(self.files.units.get(u))
            .and_then(|(unit, info)| crate::journey::unit_stage(unit, &info.state))
            == Some(9);
        done && self.advice_of(sel).is_some_and(|a| a.idle)
    }

    fn advice_of(&self, sel: &Selection) -> Option<Advice> {
        match sel {
            Selection::Project | Selection::Units => self.next_step_as_read(true),
            Selection::Dir(_) => Some(idle("nothing to do on a folder")),
            Selection::Unit(_) | Selection::Crate(_) => self
                .owning_unit(sel)
                .map(|u| self.unit_advice(u).unwrap_or_else(|| idle(""))),
            Selection::Attempt(_, id) => self
                .owning_unit(sel)
                .and_then(|u| self.attempt_advice(u, id)),
            Selection::File(path) | Selection::Function(path, _) => {
                // A part of a cut file is the plan's to write again: the
                // scan stops at one that is missing.
                if let Some(u) = self.snapshot.units.iter().position(|u| {
                    u.report.part_out_of_date.is_some() && u.unit.files.iter().any(|f| f == path)
                }) {
                    return Some(self.unit_advice(u).unwrap_or_else(|| idle("")));
                }
                match self.files.file(path).map(|f| &f.state) {
                    Some(FileState::Changed | FileState::New | FileState::Missing) => Some(advice(
                        "the scan does not reflect this file — Scan the project",
                        Some(Action::Act(Act::Scan)),
                    )),
                    Some(FileState::NotInPlan) => Some(advice(
                        "this file is in no piece yet — Refresh the plan",
                        Some(Action::Act(Act::Plan)),
                    )),
                    Some(FileState::Owned(_)) => self
                        .owning_unit(sel)
                        .map(|u| self.unit_advice(u).unwrap_or_else(|| idle(""))),
                    Some(_) => Some(idle("")),
                    None => None,
                }
            }
            Selection::Features => self.features_advice(),
            Selection::Feature(id) => self.fix_advice(sel).or_else(|| self.feature_advice(id)),
            Selection::Speed => self.fix_advice(sel).or_else(|| self.speed_advice()),
            Selection::Inputs => Some(self.inputs_advice()),
            Selection::RustProgram => Some(self.rust_program_advice()),
            Selection::MapProject
            | Selection::Program(_)
            | Selection::Tool(_)
            | Selection::NotCompiled(_)
            | Selection::ProjectHome
            | Selection::ProjectGroup(_) => self.project_row_advice(sel),
        }
    }

    /// A unit's Next step, from its state.
    pub fn unit_advice(&self, u: usize) -> Option<Advice> {
        let unit = self.snapshot.units.get(u)?;
        let state = &self.files.units.get(u)?.state;
        let id = unit.unit.id.as_str();
        // Its C uses what the rules cannot grant: no model act runs on it
        // (DECISIONS 2026-11-28). Why is the line above it on the card.
        if unit.cannot_move.is_some() && (state.before_rust() || *state == UnitState::Failing) {
            return Some(idle("nothing to do on it in this version"));
        }
        Some(match state {
            UnitState::Blocked => idle(format!(
                "set aside — {}",
                crate::files::set_aside_reason(&self.snapshot, id)
            )),
            UnitState::Busy(crate::files::Busy::Judging) => advice(ANSWER_JUDGED_NEXT, None),
            // A harness command is writing it: nowhere to go meanwhile.
            UnitState::Busy(_) => {
                advice("nothing to do — wait a few seconds for it to finish", None)
            }
            UnitState::Attention(cause) => advice(
                cause.words(&self.snapshot.ledger_rel()),
                cause_action(cause),
            ),
            // Its test program out of date since (a piece handed a stream
            // whose old test program the check now refuses): that first,
            // never Migrate, which the chat would refuse.
            UnitState::Failing if unit.driver == DriverState::Stale => stale_test_program(unit),
            UnitState::Failing => advice(
                "its last check was red — Show the checks to see why, then ask the chat to \
                 migrate it again",
                Some(Action::Migrate),
            ),
            // In Rust and accepted, its check out of date only because a
            // piece it is checked with changed: its own Re-check.
            UnitState::RecheckDue(_) if unit.stops_a_check.is_some() => idle(WAITS_FOR_YOU),
            UnitState::RecheckDue(changed) => {
                advice(recheck_due_next(changed), Some(Action::Act(Act::Verify)))
            }
            // What is in its way is the line above it on the card.
            UnitState::MovesLast => {
                // Every piece still C stays C (no test program can check
                // it): it waits for those, which do not move on their own.
                let stuck: Vec<&str> = unit
                    .program_start()
                    .map(|p| p.still_c.iter().map(String::as_str).collect())
                    .unwrap_or_default();
                let all_stay = !stuck.is_empty()
                    && stuck.iter().all(|id| {
                        self.snapshot
                            .units
                            .iter()
                            .position(|x| x.unit.id == *id)
                            .and_then(|i| self.files.units.get(i))
                            .is_some_and(|x| x.state == UnitState::NoTestPossible)
                    });
                if all_stay {
                    let ids: Vec<String> = stuck.iter().map(|s| s.to_string()).collect();
                    let (which, card) = if ids.len() == 1 {
                        ("stays", "its card says")
                    } else {
                        ("stay", "their cards say")
                    };
                    idle(format!(
                        "it moves last — it waits for {}, which {which} C for now ({card} why)",
                        crate::app::plan_run::named(&ids)
                    ))
                } else if let Some(tool) = unit
                    .program_start()
                    .filter(|p| p.still_c.is_empty() && p.check_off.is_some())
                    .and_then(|_| self.open_tool_run_off())
                {
                    // A tool the project map made: its dialog says how.
                    advice(
                        format!(
                            "{} — its judge, the whole-program check, is not set up yet",
                            crate::app::typed_ask::run_step(&tool)
                        ),
                        Some(Action::RunWith(tool)),
                    )
                } else {
                    idle(moves_last_next(unit.program_start()))
                }
            }
            // Asked for its test program, the model answered that none can
            // check it; asking again is in its menu, never the Next step.
            UnitState::NoTestPossible => {
                idle("nothing to do here — it stays in C; nothing else is affected")
            }
            UnitState::Waiting
            | UnitState::Kept
            | UnitState::ChatAnswering
            | UnitState::WaitsForProject
            | UnitState::RunStops => self.waiting_advice(unit),
            // The piece holding main, once it can move, takes the stage
            // words of a piece whose test program is ready: it has none.
            UnitState::RustGreen
            | UnitState::RustTried
            | UnitState::LastReady
            | UnitState::TestProgramReady
            | UnitState::TestProgramStale
            | UnitState::NoTestProgram => {
                // Not while the command would refuse it for its test program.
                if let Some(a) = acceptable(unit).filter(|_| unit.before_new_rust().is_none()) {
                    advice(
                        format!(
                            "try {} passed every check — look over its code, then Accept it",
                            crate::app::short_id(a)
                        ),
                        Some(Action::ChooseAttempt(id.to_string())),
                    )
                } else if let Some(aw) = self.awaiting.iter().find(|aw| {
                    unit.attempts
                        .iter()
                        .any(|a| aw.attempt.as_ref() == Some(&a.record.id))
                }) {
                    let a = aw.attempt.clone().unwrap_or_default();
                    advice(
                        format!(
                            "try {} waits for an answer — Resume",
                            crate::app::short_id(&a)
                        ),
                        None,
                    )
                    .at(Selection::Attempt(id.to_string(), a))
                } else if unit.driver == DriverState::Stale {
                    // The stage before its Rust (§9.4): never Migrate, which
                    // the CLI would refuse — also for a piece tried with a
                    // test program out of date since (a piece handed a
                    // stream whose test program could not make one).
                    stale_test_program(unit)
                } else if state.needs_test_program() {
                    advice(
                        "Make the test program — ask in chat",
                        Some(Action::GenDriver),
                    )
                } else if matches!(state, UnitState::RustTried) {
                    advice(
                        "tried, none accepted — ask the chat to migrate it again",
                        Some(Action::Migrate),
                    )
                } else {
                    advice(
                        "no Rust yet — ask the chat to migrate it (a model writes the Rust, the \
                         judge checks it, you accept it)",
                        Some(Action::Migrate),
                    )
                }
            }
            UnitState::Migrated(_) | UnitState::OriginUnknown => {
                // The path after Make it faster (docs/SPEED-BUDGET-DESIGN.md
                // §4): the green try waiting first, then the pieces that call
                // it, then its speed measured again.
                let callers = self.callers_to_recheck(id);
                if let Some(a) = unit.changed_try() {
                    advice(
                        format!(
                            "Accept the {} try {} — the judge found the same behaviour",
                            if harness_core::attempts::speed_note_by(&a.record) {
                                "faster"
                            } else {
                                "changed"
                            },
                            crate::app::short_id(&a.record.id)
                        ),
                        Some(Action::ChooseAttempt(id.to_string())),
                    )
                } else if self.callers_recheck_together(id) {
                    // The tool row's one Re-check of every piece behind
                    // takes them (and the features): named from here.
                    advice(
                        format!(
                            "Re-check the {} that call{} it",
                            crate::app::pieces_words(callers.len()),
                            if callers.len() == 1 { "s" } else { "" }
                        ),
                        Some(Action::Act(Act::RecheckBehind)),
                    )
                } else if let Some(first) = callers.first() {
                    // Space goes to the first of them, and re-checks it.
                    advice(
                        format!(
                            "Re-check the {} that call{} it",
                            crate::app::pieces_words(callers.len()),
                            if callers.len() == 1 { "s" } else { "" }
                        ),
                        Some(Action::OpenUnit(first.clone())),
                    )
                } else if self.behind_not_checkable().iter().any(|b| b == id) {
                    idle(WAITS_FOR_YOU)
                } else if self.features.recheck.iter().any(|r| r == id) {
                    advice(
                        "your features are not checked on it yet — Re-check with the judge",
                        Some(Action::Act(Act::Verify)),
                    )
                } else if let Some(w) = self
                    .speed
                    .comparable(&crate::speed::SideKey::Unit(id.to_string()))
                    .into_iter()
                    .next()
                {
                    advice(
                        format!(
                            "with its Rust the program behaves differently on {w} — Compare the \
                             outputs, then change its Rust as said below"
                        ),
                        Some(Action::CompareOutputs(
                            crate::speed::SideKey::Unit(id.to_string()),
                            w,
                        )),
                    )
                } else if !self
                    .speed
                    .advice(unit, !self.config.providers.is_empty())
                    .differences
                    .is_empty()
                {
                    self.change_rust_advice(unit)
                } else if unit.failed_speed_try().is_some() {
                    // The last round did not keep the behaviour: the Rust in
                    // use is fine; one more round, or accept it as it is.
                    advice(
                        format!(
                            "{} — Make it faster again, or accept its speed as it is",
                            crate::app::faster::FASTER_FAILED,
                        ),
                        Some(Action::MakeFaster),
                    )
                    .choice()
                } else if let Some(a) = self.standing_advice(id) {
                    a
                } else if self.speed_rust_changed(id) {
                    advice(
                        "Measure this piece's speed — its Rust changed",
                        Some(Action::Act(Act::Measure)),
                    )
                } else if self.speed.unit(id).is_none()
                    && !matches!(self.speed.group, crate::speed::Group::NoFile)
                {
                    advice(
                        "in Rust and checked — Measure this piece's speed to compare it with the C",
                        Some(Action::Act(Act::Measure)),
                    )
                } else {
                    idle("in Rust and checked — nothing to do")
                }
            }
            UnitState::Other(_) => idle(""),
        })
    }

    /// The Next step of a piece in Rust whose program behaves differently
    /// on a workload whose outputs were not kept (nothing to Compare): the
    /// cockpit's own way to change its Rust, on the try in use — as the
    /// card's words below it say ([`crate::speed::change_words`]): Modify a
    /// model's Rust with a note, Hand edit the person's own. A Rust whose
    /// making is not recorded has no way here (the card says the command
    /// line's): the line only says so.
    fn change_rust_advice(&self, unit: &crate::model::UnitView) -> Advice {
        use crate::model::ProvenanceView as P;
        let id = &unit.unit.id;
        const LEAD: &str = "with its Rust the program behaves differently on a workload";
        if let Some(first) = unit.before_new_rust() {
            return advice(
                format!("{LEAD} — {first} before its Rust is changed"),
                before_new_rust_action(unit),
            );
        }
        let model_made = match &unit.provenance {
            P::Pipeline(a) | P::Steered(a) | P::Chat(a) => Some(a.clone()),
            P::Ambiguous(ids) => ids.iter().min().cloned(),
            _ => None,
        };
        if let Some(a) = model_made.filter(|a| unit.attempt(a).is_some()) {
            return advice(
                format!(
                    "{LEAD} — Modify {} with a note to change its Rust",
                    crate::app::short_id(&a)
                ),
                Some(Action::Modify),
            )
            .at(Selection::Attempt(id.clone(), a));
        }
        let human = match &unit.provenance {
            P::Human { attempt, .. } => Some(attempt.clone()),
            _ => None,
        };
        let editable = unit
            .crate_dir
            .as_ref()
            .is_some_and(|d| d.join("src/logic.rs").is_file() && d.join("src/ffi.rs").is_file());
        if let Some(a) = human.filter(|a| editable && unit.attempt(a).is_some()) {
            return advice(
                format!("{LEAD} — Hand edit its Rust to change it"),
                Some(Action::HandEdit),
            )
            .at(Selection::Attempt(id.clone(), a));
        }
        advice(format!("{LEAD} — change its Rust as said below"), None)
    }

    /// The try of a unit left waiting on a hand-off, and the answer file it
    /// waits for — read from the try's own record
    /// ([`harness_core::waiting`]), never "the newest request without a
    /// response": a stray request file names nothing. The last one written
    /// (by the order the records say) when several wait (a test program's hand-off waits
    /// under driver-traces/, the whole-journey check, item 7).
    pub fn pending_answer<'u>(
        &self,
        unit: &'u crate::model::UnitView,
    ) -> Option<(&'u harness_core::waiting::WaitingTry, std::path::PathBuf)> {
        unit.held_up_by()
            .filter_map(|w| w.response_path().map(|p| (w, p)))
            .max_by_key(|(w, _)| (w.record.step, w.record.id.clone()))
    }

    /// A waiting piece's Next step (while the chat answers it, that it
    /// does and how to stop it) — its row, its tries' rows and their
    /// cards say the same (the whole-journey check, items 6 and 7): a try of
    /// this session's is resumed; one the command line left names its
    /// answer file and the command to run again (`gen-driver` for a test
    /// program's, `migrate` for its Rust's).
    pub fn waiting_advice(&self, unit: &crate::model::UnitView) -> Advice {
        if self.piece_waits_for_project(&unit.unit.id) {
            return advice(WAITS_FOR_PROJECT_NEXT, None);
        }
        if self.piece_run_stops(&unit.unit.id) {
            return advice(RUN_STOPS_NEXT, None);
        }
        // The chat answers it now: nothing is the person's, no file named.
        if self.chat_answering(&unit.unit.id) {
            let stop = self.stop_the_chat(CHAT_STOP_NEXT);
            return advice(format!("{CHAT_ANSWERING_NEXT}{stop}"), None);
        }
        if self.answer_judged(&unit.unit.id) {
            return advice(ANSWER_JUDGED_NEXT, None);
        }
        // A try at its Rust cannot go on while its test program judges none;
        // one at the test program is what is asked for.
        if unit.held_up_by().all(|w| !w.is_driver()) {
            if let Some(why) = unit.no_new_rust() {
                let at = Selection::Unit(unit.unit.id.clone());
                let first = advice(why, before_new_rust_action(unit)).at(at);
                // An answer that is kept needs one command more, which would
                // refuse now: the card says both, in order.
                let kept = unit.waiting.iter().find(|w| w.not_judged.is_some());
                let words = unit.report.test_program_leaning.as_ref();
                return match kept.zip(words) {
                    Some((kept, words)) => Advice {
                        card: Some(format!(
                            "Its Rust is kept, not judged yet, and its test program does not \
                             count today: {}. After that, for its Rust: {}.",
                            harness_core::text::safe_line(&words.words()),
                            match words.comes_first(harness_core::allowed::in_rust(&unit.unit)) {
                                First::NewTestProgram => kept.clone().after_a_new_test_program(),
                                _ => kept.clone(),
                            }
                            .kept_way(self.config.tool.as_deref(), " in a terminal")
                        )),
                        ..first
                    },
                    None => first,
                };
            }
        }
        let ours = |id: &str| {
            unit.attempts.iter().any(|a| a.record.id == id)
                || unit.driver_attempts.iter().any(|a| a.id == id)
        };
        if let Some(aw) = self
            .awaiting
            .iter()
            .find(|aw| aw.attempt.as_deref().is_some_and(ours))
        {
            let driver = unit
                .driver_attempts
                .iter()
                .any(|a| aw.attempt.as_ref() == Some(&a.id));
            let words = crate::app::waiting_words(
                &crate::app::short_file(&aw.path),
                if driver {
                    "Make the test program again"
                } else {
                    "choose Resume"
                },
            );
            // Its try's Resume: Space goes to the try. A test program's
            // hand-off is answered in the file, then asked again: Space
            // asks again, on this piece (its menu's Make the test program).
            return match aw.attempt.clone().filter(|_| !driver) {
                Some(a) => advice(words, Some(Action::ChooseAttempt(a.clone())))
                    .at(Selection::Attempt(unit.unit.id.clone(), a)),
                None => {
                    advice(words, Some(Action::GenDriver)).at(Selection::Unit(unit.unit.id.clone()))
                }
            };
        }
        match self.pending_answer(unit) {
            // A try an earlier chat asked for and left: no chat answers it
            // now and the person has no answer to write, so the way on is
            // its Drop dialog — the piece's own Next step asks again after.
            Some((w, _)) if w.record.requester.is_some() => {
                advice(LEFT_BY_A_CHAT_NEXT, Some(Action::Act(Act::DropTry)))
            }
            // The command line's try: its answer is the person's (the chat
            // answers only its own tries) — written in its file, then the
            // same command run again there, which the `i` card says; or the
            // try dropped (its confirmation dialog) and asked again here.
            Some((w, path)) => {
                let shown = path.strip_prefix(&self.config.target).unwrap_or(&path);
                Advice {
                    card: Some(format!(
                        "Its answer goes in {}: write it there, then run the same {} command \
                         again in the terminal where it was started.",
                        shown.display(),
                        if w.is_driver() {
                            "gen-driver"
                        } else {
                            "migrate"
                        }
                    )),
                    ..advice(
                        COMMAND_LINE_WAITS_NEXT.to_string(),
                        Some(Action::Act(Act::DropTry)),
                    )
                }
            }
            // Nothing to answer: its Rust is kept until the judge can judge
            // it, and the card says what stands in the way.
            None if unit.waiting.iter().any(|w| w.not_judged.is_some()) => {
                let kept = unit.waiting.iter().find(|w| w.not_judged.is_some());
                let why = kept.and_then(|w| w.not_judged.as_deref());
                let way = kept
                    .map(|w| w.kept_way(self.config.tool.as_deref(), " in a terminal"))
                    .unwrap_or_default();
                let first = match kept.and_then(|w| w.beyond) {
                    None => "`i` says what stands in the way; once that is done, ",
                    Some(_) => "",
                };
                Advice {
                    card: why.map(|w| harness_core::text::safe_line(&w.replace('\n', " "))),
                    ..advice(
                        format!("its Rust is kept, not judged yet: {first}{way}"),
                        None,
                    )
                }
            }
            // Its model answered and nobody judged it: its run was cut short
            // while it did, unless it is still at it elsewhere. Dropping it
            // would throw away an answer that was paid for.
            None if unit.waiting.iter().any(|w| w.unjudged) => {
                let open = unit.waiting.iter().find(|w| w.unjudged);
                let (short, way) = open.map_or_else(Default::default, |w| {
                    let tool = self.config.tool.as_deref();
                    (crate::app::short_id(&w.record.id), w.goes_on_with(tool))
                });
                let at = match open.filter(|w| unit.attempt(&w.record.id).is_some()) {
                    Some(w) => Selection::Attempt(unit.unit.id.clone(), w.record.id.clone()),
                    None => Selection::Unit(unit.unit.id.clone()),
                };
                advice(
                    format!(
                        "try {short} has an answer nobody judged yet — unless it still runs \
                         elsewhere, `{way}` in a terminal judges it, and {}",
                        harness_core::waiting::KEPT_ASKS_ONLY
                    ),
                    None,
                )
                .at(at)
            }
            // No hand-off found: the try may still be running elsewhere.
            // Space goes to it, where its menu offers what can be done
            // (drop it; Retry, when it may be asked again).
            None => {
                let open = unit.waiting.iter().find(|w| w.request.is_none());
                match open.filter(|w| !w.is_driver() && unit.attempt(&w.record.id).is_some()) {
                    Some(w) => advice(
                        format!(
                            "try {} has not finished — it may still be running elsewhere; its \
                             menu offers to drop it",
                            crate::app::short_id(&w.record.id)
                        ),
                        None,
                    )
                    .at(Selection::Attempt(
                        unit.unit.id.clone(),
                        w.record.id.clone(),
                    ))
                    .choice(),
                    // A test program's try has no row: the piece's menu
                    // offers to drop it.
                    _ if !unit.waiting.is_empty() => advice(
                        "a try has not finished — it may still be running elsewhere; the \
                         piece's menu offers to drop it",
                        None,
                    )
                    .at(Selection::Unit(unit.unit.id.clone()))
                    .choice(),
                    _ => advice(
                        "a try has not finished — it may still be running elsewhere",
                        None,
                    ),
                }
            }
        }
    }

    /// An attempt's Next step.
    fn attempt_advice(&self, u: usize, id: &str) -> Option<Advice> {
        let unit = self.snapshot.units.get(u)?;
        let a = unit.attempt(id)?;
        let r = &a.record;
        // Its acts are refused while the piece's test program judges no
        // other Rust: what comes first, on the piece's row. The Rust in use
        // has nothing to do for that.
        if !r.promoted || unit.earlier_rust(a) {
            if let Some(why) = unit.no_new_rust() {
                let at = Selection::Unit(unit.unit.id.clone());
                return Some(advice(why, before_new_rust_action(unit)).at(at));
            }
        }
        if let Some(aw) = self
            .awaiting
            .iter()
            .find(|aw| aw.attempt.as_deref() == Some(id))
        {
            return Some(advice(
                crate::app::waiting_words(&aw.path.display().to_string(), "choose Resume"),
                Some(Action::Act(Act::Resume)),
            ));
        }
        // The piece's step is to change this Rust (Modify it, or Hand edit
        // it): the same line here, where Space takes it.
        if let Some(step) = self.unit_advice(u).filter(|s| {
            s.at.as_ref() == Some(&Selection::Attempt(unit.unit.id.clone(), id.to_string()))
                && matches!(s.action, Some(Action::Modify | Action::HandEdit))
        }) {
            return Some(step);
        }
        if r.promoted && unit.earlier_rust(a) {
            return Some(idle(format!(
                "an earlier Rust of this piece — nothing to do; Go back to {} puts it in use \
                 again",
                crate::app::short_id(id)
            )));
        }
        if r.promoted {
            return Some(idle("this is the Rust the piece uses — nothing to do"));
        }
        // A speed try that did not keep the behaviour: the Rust in use is
        // unchanged (docs/SPEED-BUDGET-DESIGN.md §4).
        if unit.failed_speed_try().is_some_and(|f| f.record.id == id) {
            return Some(
                advice(
                    format!(
                        "{} — Make it faster again, or accept its speed as it is",
                        crate::app::faster::FASTER_FAILED
                    ),
                    Some(Action::MakeFaster),
                )
                .choice(),
            );
        }
        if r.outcome == "green" && unit.changed_try().is_some_and(|c| c.record.id == id) {
            return Some(advice(
                format!(
                    "the judge found the same behaviour — look over its code below, then Accept \
                     the {} try",
                    if harness_core::attempts::speed_note_by(r) {
                        "faster"
                    } else {
                        "changed"
                    }
                ),
                Some(Action::Act(Act::Accept)),
            ));
        }
        Some(match r.outcome.as_str() {
            "green" => advice(
                format!(
                    "every check passed — look over its code below, then Accept {}",
                    crate::app::short_id(&r.id)
                ),
                Some(Action::Act(Act::Accept)),
            ),
            "in-progress" => match unit.left(&r.id) {
                Some(words) => advice(words.to_string(), None),
                None => self.waiting_advice(unit),
            },
            // Cut short: a hand-off is asked again by whoever asked (no
            // setting helps, and a try cut in its first answer has no Rust
            // for Modify to start from); else its card says what to do, then
            // the same request again.
            "truncated"
                if !a.is_human()
                    && !harness_core::config::harness_calls_the_model(&r.provider_kind) =>
            {
                let (way, action) = self.asks_again(r);
                let step = advice(format!("{} — {way}", crate::app::CUT_SHORT_WORDS), action);
                // The piece's own act, at the piece.
                match step.action {
                    Some(Action::Migrate) => step.at(Selection::Unit(unit.unit.id.clone())),
                    _ => step,
                }
            }
            "truncated" if !a.is_human() => advice(
                format!(
                    "{} — its card (i) says what to do; then Retry it",
                    crate::app::CUT_SHORT_WORDS
                ),
                Some(Action::Act(Act::Retry)),
            ),
            _ if a.is_human() => advice(
                "your hand edit did not pass — Show the checks, then Hand edit again",
                Some(Action::HandEdit),
            ),
            _ => advice(
                "it did not pass — Show the checks, then Modify it with a note, or Retry",
                Some(Action::Modify),
            ),
        })
    }

    /// The Features group's Next step (docs/FEATURES-DESIGN.md §8.5).
    fn features_advice(&self) -> Option<Advice> {
        let model = &self.features;
        if self.snapshot.facts.is_none() {
            return Some(
                advice(
                    "nothing is scanned yet — Scan the project first",
                    Some(Action::Act(Act::Scan)),
                )
                .at(Selection::Project),
            );
        }
        if model.no_single_main {
            return Some(idle(""));
        }
        Some(match &model.group {
            featmap::Group::NoFile => self
                .proposal_advice(crate::app::features_edit::DraftKind::Features)
                .unwrap_or_else(|| {
                    advice(
                        "no features yet — Write your features file",
                        Some(Action::EditFeatures),
                    )
                }),
            featmap::Group::Invalid(_) => advice(
                "the features file has an error — Edit the features file",
                Some(Action::EditFeatures),
            ),
            featmap::Group::Valid if model.features.is_empty() => advice(
                "no features in the file yet — Edit the features file",
                Some(Action::EditFeatures),
            ),
            featmap::Group::Valid if !model.map.current() => advice(
                match model.map {
                    featmap::MapStatus::OutOfDate(_) => {
                        "the map is out of date — Map the features again"
                    }
                    _ => "not mapped yet — Map the features, so each says which pieces it runs",
                },
                Some(Action::Act(Act::MapFeatures)),
            ),
            // Every piece behind, in one Re-check (`verify --behind`).
            featmap::Group::Valid if !self.behind_pieces().is_empty() => advice(
                crate::app::recheck_behind_next(self.behind_pieces().len()),
                Some(Action::Act(Act::RecheckBehind)),
            ),
            featmap::Group::Valid => match self.features_recheck().next() {
                Some(u) => advice(
                    format!("Re-check {u} — your features are not checked on it"),
                    Some(Action::Act(Act::Verify)),
                )
                .at(Selection::Unit(u.clone())),
                None => idle("nothing to do — choose a feature to see which pieces it runs"),
            },
        })
    }

    /// A feature's Next step, from its state (§8.2).
    fn feature_advice(&self, id: &str) -> Option<Advice> {
        use featmap::FeatureState as S;
        let f = self.features.feature(id)?;
        // The piece a sentence about "the pieces below" leads to.
        let failing = f
            .units
            .iter()
            .find(|r| matches!(r.result, featmap::UnitResult::Failed(_)))
            .map(|r| r.unit.clone())
            .or_else(|| f.also_fails.first().cloned());
        let in_c = f.units.iter().find(|r| !r.has_rust).map(|r| r.unit.clone());
        let to = |a: Advice, unit: Option<String>| match unit {
            Some(u) => a.at(Selection::Unit(u)),
            None => a,
        };
        Some(match &f.state {
            S::Failing => to(
                advice(
                    "open the failing piece below and Show its checks",
                    failing.is_some().then_some(Action::ShowChecks),
                ),
                failing,
            ),
            S::ScenarioCannotRun => advice(
                "change or remove the scenario that cannot run (Edit the features file)",
                Some(Action::EditFeatures),
            ),
            S::NeedsRecheck => to(
                advice(
                    format!(
                        "open {} below, then Re-check — your features are not checked on {} yet",
                        f.recheck.join(", "),
                        if f.recheck.len() == 1 { "it" } else { "them" }
                    ),
                    Some(Action::Act(Act::Verify)),
                ),
                f.recheck.first().cloned(),
            ),
            S::NotMapped => advice(
                "not mapped yet — Map the features",
                Some(Action::Act(Act::MapFeatures)),
            ),
            S::MapOutOfDate => advice(
                "the map is out of date — Map the features again",
                Some(Action::Act(Act::MapFeatures)),
            ),
            S::MapIncomplete => idle("see the scenario flagged below"),
            S::ReachesNoUnit => idle("nothing to do — or add a scenario that reaches a piece"),
            S::AllMigrated | S::HoldsSoFar { .. } => {
                idle("nothing to do — it keeps being checked as more pieces move to Rust")
            }
            // Space goes to the first of them still in C, and does its step.
            S::AllC => match in_c {
                Some(u) => advice(
                    "migrate one of its pieces below; every Re-check then checks this feature",
                    None,
                )
                .at(Selection::Unit(u)),
                None => idle(""),
            },
            S::SeeUnits => idle("see its pieces below"),
        })
    }

    /// Speed's Next step (docs/PERF-DESIGN.md §3.11).
    fn speed_advice(&self) -> Option<Advice> {
        use crate::speed::{Group, SideKey};
        let model = &self.speed;
        // While a measurement runs: what is happening and how far it is,
        // in the count the tree's Speed row gives.
        if model.measuring {
            // Started here: what is being measured, said (fix 10 of the
            // newcomer walk: "8 of 8 pieces measured" while only the
            // program ran).
            if let Some(p) = self
                .run
                .as_ref()
                .filter(|_| self.running)
                .map(|r| &r.pending)
            {
                let what = match (p.act, p.unit.as_deref()) {
                    (Act::MeasureProgram, _) => Some("the program as it stands".to_string()),
                    (Act::MeasureC, _) => Some("the C alone".to_string()),
                    (Act::Measure | Act::MeasureMore, Some(u)) => Some(format!("{u}'s speed")),
                    (Act::MeasureMore, None) => Some("the program as it stands".to_string()),
                    _ => None,
                };
                if let Some(what) = what {
                    return Some(advice(
                        format!("Measuring {what} — its rows appear as each finishes"),
                        None,
                    ));
                }
            }
            let so_far = match &model.group {
                Group::Units { measured, of } => Some(format!(
                    "{measured} of {of} piece{} measured",
                    if *of == 1 { "" } else { "s" }
                )),
                Group::COnly => Some("only the C measured so far".into()),
                Group::NotYetRun => Some(String::new()),
                _ => None,
            };
            if let Some(so_far) = so_far {
                let sep = if so_far.is_empty() { "" } else { "; " };
                return Some(advice(
                    format!("measuring speed — {so_far}{sep}rows appear as each finishes"),
                    None,
                ));
            }
        }
        Some(match &model.group {
            Group::NoFile => self
                .proposal_advice(crate::app::features_edit::DraftKind::Workloads)
                .unwrap_or_else(|| {
                    advice(
                        "no workloads file yet — Write your workloads file",
                        Some(Action::EditWorkloads),
                    )
                }),
            Group::NoWorkload => advice(
                "no workload yet — Edit the workloads file",
                Some(Action::EditWorkloads),
            ),
            Group::FileError(_) => advice(
                "the workloads file has an error — Edit the workloads file",
                Some(Action::EditWorkloads),
            ),
            Group::NotYetRun => advice(
                "nothing measured yet — Measure speed",
                Some(Action::Act(Act::Measure)),
            ),
            Group::COnly => match busy_c(model) {
                Some(a) => a,
                None => {
                    idle("only the C is measured: a piece is measured once its Rust is verified")
                }
            },
            Group::Units { .. } => {
                if let Some(w) = model.comparable(&SideKey::AsItStands).into_iter().next() {
                    advice(
                        "the program as it stands behaves differently — Compare the outputs",
                        Some(Action::CompareOutputs(SideKey::AsItStands, w)),
                    )
                } else if let Some(a) = self.over_budget_advice(false) {
                    a
                } else if !model.more_runs(&SideKey::AsItStands).is_empty() {
                    advice(
                        "some rows cannot tell yet — Measure the program as it stands again with 31 runs",
                        Some(Action::Act(Act::MeasureMore)),
                    )
                } else if let Some(a) = self.not_sure_advice(false) {
                    a
                } else if let Some(a) = self.not_judged_advice(false) {
                    a
                } else if let Some(a) = self.program_changed_advice() {
                    a
                } else if let Some(a) = busy_c(model) {
                    a
                } else if let Some(a) = self.raised_advice() {
                    a
                } else if let Some(a) = self.set_budget_advice(false) {
                    a
                } else {
                    match self.over_by_accepted() {
                        Some(words) => idle(format!("{words} — nothing to do")),
                        None => idle("nothing to do — Measure speed again after a change"),
                    }
                }
            }
        })
    }
}

/// The workload the program is most over its budget on, not only by
/// accepted pieces, and its estimate.
fn worst_over(a: &Assessment) -> Option<(&WorkloadReading, f64)> {
    a.workloads
        .iter()
        .filter(|w| w.reading == Reading::Over && !w.over_by_accepted())
        .filter_map(|w| w.band.as_ref().map(|b| (w, b.figure.estimate)))
        .max_by(|x, y| x.1.total_cmp(&y.1))
}

/// The tool row's form of a Speed row's Next step: said as Speed's, and
/// Space goes to the Speed row to do it; a jump to a piece stays an item
/// of the tool row's own menu.
fn on_speed_row(mut a: Advice, tool_row: bool) -> Advice {
    if tool_row && !matches!(a.action, Some(Action::OpenUnit(_))) {
        a.text = format!("Speed: {}", a.text);
        a.at = Some(Selection::Speed);
    }
    a
}

/// `a`, `a and b`, `a, b and c`.
fn and_words(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => one.to_string(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

impl App {
    /// The program over its budget, the pieces that cost it not accepted
    /// (docs/SPEED-BUDGET-DESIGN.md §2): its worst workload, the budget and
    /// who costs it, with the way to the first of them. `tool_row`: the
    /// tool row's words.
    pub fn over_budget_advice(&self, tool_row: bool) -> Option<Advice> {
        let a = self.speed.assessment.as_ref()?;
        let p = a.percent?;
        let (w, x) = worst_over(a)?;
        let how = if x >= 99.95 {
            format!(
                "{} the C",
                budget::estimate_words(x).replace(" as slow", " as slow as")
            )
        } else {
            format!("{} slower than the C", budget::estimate_words(x))
        };
        let head = format!(
            "the program is {how} on {} — over your budget of {}",
            w.workload,
            budget::amount(p)
        );
        let not: Vec<&str> = w
            .costs
            .iter()
            .filter(|c| !c.accepted)
            .map(|c| c.unit.as_str())
            .collect();
        Some(match not.as_slice() {
            // No piece to open: the budget is the one thing to change, among
            // Speed's acts.
            [] => on_speed_row(
                advice(
                    format!("{head}; no piece is slower alone — {}", budget::TOGETHER),
                    Some(Action::BudgetPicker),
                )
                .choice(),
                tool_row,
            ),
            [one] => advice(
                format!("{head}; {one} costs it"),
                Some(Action::OpenUnit(one.to_string())),
            ),
            [first, ..] => advice(
                format!("{head}; {} cost it", and_words(&not)),
                Some(Action::OpenUnit(first.to_string())),
            ),
        })
    }

    /// Over the budget only by pieces the person accepted: said in the
    /// ordinary words, never raised.
    pub fn over_by_accepted(&self) -> Option<String> {
        let a = self.speed.assessment.as_ref()?;
        let p = a.percent?;
        let w = a.workloads.iter().find(|w| w.over_by_accepted())?;
        let ids: Vec<&str> = w.costs.iter().map(|c| c.unit.as_str()).collect();
        Some(match ids.as_slice() {
            [one] => format!(
                "over your budget of {} by a piece you accepted ({one})",
                budget::amount(p)
            ),
            _ => format!(
                "over your budget of {} by pieces you accepted ({})",
                budget::amount(p),
                ids.join(", ")
            ),
        })
    }

    /// Not sure the program is within its budget on a workload: measure
    /// again with 31 runs (the program as it stands, or the one piece whose
    /// row is the program's), or when the computer is quiet.
    pub fn not_sure_advice(&self, tool_row: bool) -> Option<Advice> {
        use crate::speed::SideKey;
        let a = self.speed.assessment.as_ref()?;
        let p = a.percent?;
        let w = a.workloads.iter().find(|w| w.reading == Reading::NotSure)?;
        let head = format!(
            "not sure the program is within your budget of {} on {}",
            budget::amount(p),
            w.workload
        );
        let next = match self.speed.budget_more_runs() {
            Some((SideKey::Unit(id), _)) => advice(
                format!("{head} — Measure {id}'s speed again with 31 runs"),
                Some(Action::Act(Act::MeasureMore)),
            ),
            Some((_, _)) => advice(
                format!("{head} — Measure the program as it stands again with 31 runs"),
                Some(Action::Act(Act::MeasureMore)),
            ),
            None => advice(
                format!("{head} — measure again when the computer is quiet"),
                Some(Action::Act(Act::Measure)),
            ),
        };
        Some(on_speed_row(next, tool_row))
    }

    /// The program not judged against its budget on a workload, for a
    /// reason a measurement settles (out of date, not measured, too few
    /// runs, the slower cores): measure it. A short run or another outcome
    /// is not: its row says why.
    pub fn not_judged_advice(&self, tool_row: bool) -> Option<Advice> {
        let a = self.speed.assessment.as_ref()?;
        a.percent?;
        a.workloads.iter().find(|w| match &w.reading {
            Reading::NotJudged(why) => !matches!(why, Unjudged::ShortRun | Unjudged::Outcome(_)),
            _ => false,
        })?;
        let next = if self.speed.measurable.len() >= 2 {
            advice(
                "not judged against your budget — Measure the program as it stands",
                Some(Action::Act(Act::MeasureProgram)),
            )
        } else {
            advice(
                "not judged against your budget — Measure speed",
                Some(Action::Act(Act::Measure)),
            )
        };
        Some(on_speed_row(next, tool_row))
    }

    /// A piece raised against the budget (or, with none, slower than the
    /// C) and not accepted, or whose acceptance no longer holds: open it.
    pub fn raised_advice(&self) -> Option<Advice> {
        let a = self.speed.assessment.as_ref()?;
        let u = a.raised().into_iter().next()?;
        let id = &u.unit;
        let text = match u.standing {
            budget::Standing::Lapsed => {
                format!("{id}'s Rust changed since you accepted it — measure it")
            }
            budget::Standing::SlowerThanAccepted => {
                format!("{id} is slower than when you accepted it")
            }
            _ => match (u.raised_for, a.percent) {
                (Some(budget::RaisedFor::OverAlone), Some(p)) => format!(
                    "{id} is over your budget of {} on its own — make it faster or accept it",
                    budget::amount(p)
                ),
                _ => format!("{id}'s Rust is slower than the C — make it faster or accept it"),
            },
        };
        Some(advice(text, Some(Action::OpenUnit(id.clone()))))
    }

    /// No budget set while a piece is slower than the C and accepted
    /// (nothing is raised by then): say how much slower is acceptable.
    pub fn set_budget_advice(&self, tool_row: bool) -> Option<Advice> {
        let a = self.speed.assessment.as_ref()?;
        if a.percent.is_some() || a.units.is_empty() {
            return None;
        }
        Some(on_speed_row(
            advice(
                "Say how much slower is acceptable — Set the speed budget",
                Some(Action::BudgetPicker),
            ),
            tool_row,
        ))
    }

    /// A piece's own Next step from its speed against the budget: raised —
    /// accept it as it is, or change it (the words below); slower than when
    /// accepted — the same; its Rust changed since — measure it. `None`
    /// when it is accepted and still as accepted, or not raised at all.
    pub fn standing_advice(&self, id: &str) -> Option<Advice> {
        let percent = self.speed.assessment.as_ref()?.percent;
        let s = self.speed.standing(id)?;
        let words = budget::standing_words(s, percent, true);
        Some(match s.standing {
            budget::Standing::Accepted => return None,
            budget::Standing::Raised => {
                let what = match s.raised_for {
                    Some(budget::RaisedFor::Slower) | None => {
                        words.replacen("slower than the C", "its Rust is slower than the C", 1)
                    }
                    _ => format!("it {words}"),
                };
                advice(
                    format!("{what} — accept it as it is, or {}", self.change_way(id)),
                    Some(Action::Act(Act::AcceptSpeed)),
                )
                .choice()
            }
            budget::Standing::SlowerThanAccepted => advice(
                format!(
                    "{words} — accept it again as it is, or {}",
                    self.change_way(id)
                ),
                Some(Action::Act(Act::AcceptSpeed)),
            )
            .choice(),
            budget::Standing::Lapsed => advice(
                format!("{words} — Measure this piece's speed, then accept it again or change it"),
                Some(Action::Act(Act::Measure)),
            ),
        })
    }

    /// How a raised piece's Rust is changed, in a Next line: Make it faster
    /// where the act is offered (a model made its Rust); else the way the
    /// View says below (a hand edit, code the harness did not record).
    fn change_way(&self, id: &str) -> String {
        if let Some(first) = self.snapshot.unit(id).and_then(|u| u.before_new_rust()) {
            return format!("{first} before you change it");
        }
        // A model's try made the Rust in use, and the act is offered.
        let offered = self.snapshot.unit(id).is_some_and(|u| {
            matches!(u.in_use, Some(Ok(_)))
                && self.faster(u) != crate::app::faster::Faster::NotOffered
        });
        if offered {
            "Make it faster — ask in chat".into()
        } else {
            "change it as said below".into()
        }
    }

    /// The pieces that call piece `id` whose check is out of date only
    /// because a piece they call changed, `id` among them — right after its
    /// Rust was replaced (docs/SPEED-BUDGET-DESIGN.md §4), in plan order.
    pub fn callers_to_recheck(&self, id: &str) -> Vec<String> {
        self.snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .filter(|(_, i)| {
                matches!(&i.state,
                    UnitState::Attention(Cause::CalleeChanged(changed))
                    | UnitState::RecheckDue(changed)
                    if changed.iter().any(|c| c == id))
            })
            .map(|(u, _)| u.unit.id.clone())
            .collect()
    }

    /// The pieces that call piece `id` and need a re-check because of it
    /// are all among those the one Re-check of every piece behind takes
    /// (`harness verify --behind`, the tool row's): then that act is the
    /// piece's way to them. A caller it does not take (one with no Rust
    /// accepted) is opened and re-checked on its own.
    pub fn callers_recheck_together(&self, id: &str) -> bool {
        let callers = self.callers_to_recheck(id);
        let behind = self.behind_pieces();
        !callers.is_empty() && callers.iter().all(|c| behind.contains(c))
    }

    /// Piece `id`'s Speed rows are out of date because its own Rust changed.
    pub fn speed_rust_changed(&self, id: &str) -> bool {
        let mine = format!("{id}'s Rust changed since");
        self.speed
            .unit(id)
            .is_some_and(|u| u.rows.iter().any(|r| r.out_of_date.contains(&mine)))
    }

    /// The program as it stands's rows out of date because a piece's Rust
    /// changed, with no budget set (with one, "not judged against your
    /// budget" already asks): measure it again.
    pub fn program_changed_advice(&self) -> Option<Advice> {
        if self
            .speed
            .assessment
            .as_ref()
            .is_some_and(|a| a.percent.is_some())
        {
            return None;
        }
        let mut changed: Vec<&str> = Vec::new();
        for w in self.speed.program_rows.iter().flat_map(|r| &r.out_of_date) {
            if let Some(id) = w.strip_suffix("'s Rust changed since") {
                if !changed.contains(&id) {
                    changed.push(id);
                }
            }
        }
        if changed.is_empty() {
            return None;
        }
        // Which piece changed, named (fix 9 of the newcomer walk: "a
        // piece's Rust changed" read as a change the person had not made).
        let why = match changed.as_slice() {
            [one] => format!("it was last measured before {one}'s Rust changed"),
            [a, b] => format!("it was last measured before {a}'s and {b}'s Rust changed"),
            _ => "it was last measured before its pieces changed".to_string(),
        };
        Some(if self.speed.measurable.len() >= 2 {
            advice(
                format!("Measure the program as it stands — {why}"),
                Some(Action::Act(Act::MeasureProgram)),
            )
        } else {
            advice(
                format!("Measure speed — {why}"),
                Some(Action::Act(Act::Measure)),
            )
        })
    }

    /// The tool row's Speed line, once everything that can move is in
    /// Rust (docs/COCKPIT-WRAPPER-DESIGN.md §9.8): the Speed row's own step,
    /// in its order of urgency, said as Speed's; none when the Speed row has
    /// nothing to do or only reports (a measurement running).
    pub fn speed_tool_advice(&self) -> Option<Advice> {
        let a = self.speed_advice()?;
        if a.idle || !a.has_step() {
            return None;
        }
        Some(on_speed_row(a, true))
    }

    /// The tool row's line once every piece is in Rust, from the speed
    /// measurements: only a difference in what the program does (the
    /// program as it stands, or a piece's Rust, behaving differently on a
    /// workload) — the rest of Speed is an extra that keeps its rows.
    pub fn difference_tool_advice(&self) -> Option<Advice> {
        let differs = |a: &Advice| {
            matches!(a.action, Some(Action::CompareOutputs(..)))
                || a.text.contains("behaves differently")
        };
        if let Some(a) = self.speed_tool_advice().filter(differs) {
            return Some(a);
        }
        self.snapshot
            .execution_order()
            .into_iter()
            .filter(|&i| {
                self.files.units.get(i).is_some_and(|info| {
                    matches!(
                        info.state,
                        UnitState::Migrated(_) | UnitState::OriginUnknown
                    )
                })
            })
            .find_map(|i| {
                let id = self.snapshot.units.get(i)?.unit.id.clone();
                let a = self.unit_advice(i).filter(differs)?;
                let at = a.at.clone().or(Some(Selection::Unit(id.clone())));
                Some(Advice {
                    text: format!("{id}: {}", a.text),
                    at,
                    ..a
                })
            })
    }

    /// The tool row's line for a piece in Rust whose own line asks
    /// something (docs/COCKPIT-WRAPPER-DESIGN.md §9.8): its Rust changed
    /// since its speed was measured first, when `changed`; else any step of
    /// its own (behaves differently, a failed faster try, its speed to
    /// accept or measure). The first such piece in plan order, its line
    /// named for it; Space goes to it.
    pub fn piece_tool_advice(&self, changed: bool) -> Option<Advice> {
        self.snapshot
            .execution_order()
            .into_iter()
            .filter_map(|i| Some((i, self.snapshot.units.get(i)?, self.files.units.get(i)?)))
            .filter(|(_, _, info)| {
                matches!(
                    info.state,
                    UnitState::Migrated(_) | UnitState::OriginUnknown
                )
            })
            .find_map(|(i, u, _)| {
                let id = u.unit.id.as_str();
                if changed {
                    return self.speed_rust_changed(id).then(|| {
                        advice(
                            format!("Measure {id}'s speed — its Rust changed"),
                            Some(Action::Act(Act::Measure)),
                        )
                        .at(Selection::Unit(id.to_string()))
                    });
                }
                let a = self.unit_advice(i).filter(|a| !a.idle && a.has_step())?;
                let mut a = Advice {
                    text: format!("{id}: {}", a.text),
                    ..a
                };
                if a.at.is_none() && !matches!(a.action, Some(Action::OpenUnit(_))) {
                    a.at = Some(Selection::Unit(id.to_string()));
                }
                Some(a)
            })
    }
}

/// Speed's Next step when the C's time on some workloads was measured on a
/// busy computer (their rows carry the mark): those workloads named, and
/// the way out. `None` when no C row carries it.
fn busy_c(model: &crate::speed::SpeedModel) -> Option<Advice> {
    let busy = model.busy_c();
    if busy.is_empty() {
        return None;
    }
    Some(advice(
        format!(
            "the C's time on {} was measured on a busy computer — Measure the C again",
            busy.join(", ")
        ),
        Some(Action::Act(Act::MeasureC)),
    ))
}
