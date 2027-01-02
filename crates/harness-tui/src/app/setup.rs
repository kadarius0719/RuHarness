//! The set-up after an Accept (the cold walks of 2026-12-14: a newcomer
//! pressed Space, Space, y, Space, y for steps that cost nothing, use no
//! model and ask no decision). When an Accept the person confirmed in the
//! cockpit ends well, the cockpit opens the new tool and runs its scan and
//! then its plan by itself, each said as it runs (the usual running line),
//! and lands on the tool's screen with the plan made. A scan or a plan that
//! fails stops the chain there, shown as any failed step is. Each step runs
//! only while it is the tool's own Next step, so a tool accepted again that
//! is already scanned and planned is only opened.
//!
//! The program's run ("Say how <program> is run", when its whole-program
//! check stayed off) never blocks the chain: it is offered as the tool's
//! Next step once the plan is made ([`App::run_ask_advice`]).

use super::{notice, Act, App, Command, Mode};
use crate::menu::Action;
use crate::next::Advice;

/// Where the set-up after an Accept stands: the step to take next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setup {
    /// Open the tool just accepted (from the Project view).
    Open(String),
    /// Scan it, when that is its Next step.
    Scan,
    /// Make its plan, when that is its Next step.
    Plan,
    /// Its plan is being made: the chain ends with it.
    Planning,
}

/// What the accept's dialog says of the chain, one plain line.
pub const ACCEPT_THEN: &str =
    "Then it reads the program's files and makes its plan, by itself (no model).";

impl App {
    /// An Accept the person confirmed in the cockpit ended well for tool
    /// `id`: the set-up chain starts — the tool opened first from the
    /// Project view, else (an accept again from the tool's own screen) its
    /// scan and plan when they are its Next steps.
    pub(crate) fn setup_after_accept(&mut self, id: &str) {
        self.setup = if self.in_project_view() {
            Some(Setup::Open(id.to_string()))
        } else if self.config.tool.as_deref() == Some(id) {
            Some(Setup::Scan)
        } else {
            None
        };
        // Its whole-program check left off: how it is run is offered once
        // the plan is made.
        self.ask_run = (self.setup.is_some() && self.run_with_off(id)).then(|| id.to_string());
    }

    /// The chain's next step, when nothing else holds the screen: the
    /// command to run (the tool to open, or the scan or the plan to
    /// spawn), else [`Command::None`]. The event loop calls it while no
    /// command runs.
    pub fn setup_step(&mut self) -> Command {
        let Some(step) = self.setup.clone() else {
            return Command::None;
        };
        // One thing at a time: a command running, or a read in hand (the
        // tool's Next is read from what it shows).
        if self.running || self.load_request.is_some() || self.loading || self.plan_run.is_some() {
            return Command::None;
        }
        // The read after a step failed: what comes next is not known, so the
        // set-up ends there and says so.
        if self.unread().is_some() {
            // Accepted again with its plan made: no step is known to be left,
            // so on the start screen why it cannot be read is all there is to
            // say, and nothing stands over it.
            if self.start.up && step == Setup::Scan && !self.snapshot.units.is_empty() {
                self.setup = None;
                return Command::None;
            }
            self.setup_unread();
            return Command::None;
        }
        // A dialog or a menu the person opened holds what would change
        // the screen under it.
        let normal = matches!(self.mode, Mode::Normal);
        let act = match step {
            Setup::Open(_) if !normal => return Command::None,
            Setup::Open(id) => {
                self.setup = Some(Setup::Scan);
                return Command::OpenTool(id);
            }
            Setup::Scan => Act::Scan,
            Setup::Plan => Act::Plan,
            // The plan's exit ends the chain (`setup_ended`).
            Setup::Planning => return Command::None,
        };
        // Only while it is the tool's own Next step. A step not needed is
        // passed at once, the plan's after the scan's, whatever is open:
        // the Next line is right as soon as the read is in (the checker's
        // walk of 2026-12-15: an accept again from the tool's screen left
        // the line on the step before it until the details were closed).
        let next = self.next_step().and_then(|a| a.action);
        if next != Some(Action::Act(act)) {
            self.setup = match step {
                Setup::Scan => Some(Setup::Plan),
                _ => None,
            };
            return self.setup_step();
        }
        if !normal {
            return Command::None;
        }
        match self
            .act_argv(act, None, None, None)
            .and_then(|p| self.confirm_gate(&p).map(|()| p))
        {
            Ok(p) => {
                self.setup = Some(match step {
                    Setup::Scan => Setup::Plan,
                    _ => Setup::Planning,
                });
                Command::Spawn(p)
            }
            Err(why) => {
                self.setup = None;
                self.notice = notice(format!("{}: {why}", act.label()));
                Command::None
            }
        }
    }

    /// A command of the chain ended: a failure stops the chain there (its
    /// failure is shown as any failed step's), the plan ends it.
    pub(crate) fn setup_ended(&mut self, act: Act, ok: bool) {
        match (&self.setup, act) {
            (Some(Setup::Plan), Act::Scan) if !ok => self.setup = None,
            (Some(Setup::Planning), Act::Plan) => self.setup = None,
            _ => {}
        }
    }

    /// The tool's Next step right after the chain, when its program's
    /// whole-program check stayed off: "Say how t-x is run", until its
    /// dialog is closed with nothing changed (while it is open, the line
    /// behind it still names it).
    pub(crate) fn run_ask_advice(&self) -> Option<Advice> {
        let id = self.ask_run.as_ref()?;
        if self.setup.is_some() || self.config.tool.as_ref() != Some(id) || !self.run_with_off(id) {
            return None;
        }
        // On with flags the person typed that gave it nothing to compare,
        // or off: each said as it is.
        let why = if self.tool_run(id).is_some_and(|r| r.flags.is_some()) {
            "its whole-program check compares nothing yet"
        } else {
            "its whole-program check is off until you do"
        };
        Some(Advice {
            text: format!("{} — {why}", super::typed_ask::run_step(id)),
            action: Some(Action::RunWith(id.clone())),
            ..Advice::default()
        })
    }
}
