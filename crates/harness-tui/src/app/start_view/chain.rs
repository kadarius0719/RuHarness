//! The begin chain: Space on the start screen of a project not read yet
//! runs, by itself, the check-up of this computer, the map, then the Accept
//! of the one program that can be accepted as it is; after the Accept the
//! existing set-up chain ([`super::super::setup`]) opens the tool, scans it
//! and makes its plan. On a tool not scanned yet it is the check-up, then
//! that set-up chain from its scan.
//!
//! Each step is started without a dialog, as the set-up chain starts a
//! scan: the command the menu would run ([`App::act_argv`] or the project
//! view's own argv), through the confirm's own gates
//! ([`App::confirm_gate`]), handed to the main loop once nothing runs, no
//! read is in hand and no dialog or menu is open ([`App::start_chain_step`]).
//! The person pressed Space on a screen that says what the steps are; the
//! log says each was allowed by that Space.
//!
//! A step that ends badly (any exit but 0, or a signal) stops the chain:
//! the screen says where, in the cockpit's own last line, and Space opens
//! the log. Esc stops it after the step in hand. `d` does not stop it. What
//! the chain cannot do by itself (several programs, how the project is
//! built, anything else the Next step asks) ends it: the screen then shows
//! that one thing, and Space there goes on.

use super::super::setup::Setup;
use super::super::{Act, App, Command, Mode};
use crate::menu::Action;
use crate::project::{self, Group, State};
use crate::tree::Selection;
use std::time::Instant;

/// The begin chain in hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    /// When Space started it: the commands started since are its own.
    pub since: Instant,
    /// The check-up of this computer is still to run.
    pub check: bool,
    /// The program the person took on the choice screen, to accept.
    pub take: Option<String>,
    /// The last command whose end was read (when it started).
    pub seen: Option<Instant>,
    /// The act of the last command that ended well.
    pub last_ok: Option<Act>,
    /// Esc: it stops after the step in hand.
    pub stop: bool,
    /// The act of the last command it handed to the loop.
    pub handed: Option<Act>,
    /// It asked for the tool to be opened (once: a tool that does not open
    /// ends it, the cockpit saying why).
    pub opened: bool,
    /// The step it stopped at, when one failed.
    pub failed: Option<Failed>,
}

/// The start screen's note when Esc stopped the chain.
const ESC_STOPPED: &str = "Stopped after the step in hand — Space goes on from here";

/// The same while the project cannot be read: the screen's own line says
/// what Space does then.
const ESC_STOPPED_UNREAD: &str = "Esc stopped the set-up after the step in hand";

/// Where the chain stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    /// The step, in words ("reading your C").
    pub at: &'static str,
    /// The station it stopped at: 0 the check, 1 the read.
    pub station: usize,
    /// The cockpit's own last line.
    pub words: String,
}

/// A step's words on the screen, and its station: what is being done.
pub fn step_words(act: Act) -> (&'static str, usize) {
    match act {
        Act::CheckUp => ("checking this computer", 0),
        Act::ProjectAccept => ("building your program", 1),
        Act::Plan => ("cutting it into pieces", 1),
        _ => ("reading your C", 1),
    }
}

impl App {
    /// The begin chain is on (not stopped at a failed step).
    pub fn start_chain_on(&self) -> bool {
        self.start
            .chain
            .as_ref()
            .is_some_and(|c| c.failed.is_none())
    }

    /// A command about to start was handed by the chain, or is the set-up
    /// chain's scan or plan while the chain waits on it: the log says
    /// Space on the start screen allowed it.
    pub(crate) fn start_chain_allowed(&self, p: &super::super::Pending) -> bool {
        self.start.chain.as_ref().is_some_and(|c| {
            c.failed.is_none()
                && (c.handed == Some(p.act)
                    || (self.setup.is_some() && matches!(p.act, Act::Scan | Act::Plan)))
        })
    }

    /// The chain is at work now: a command or a read in hand, the set-up
    /// chain going, or its next step about to start (nothing open over the
    /// screen). A dialog the chain waits on shows the screen it was opened
    /// from.
    pub(crate) fn start_chain_busy(&self) -> bool {
        self.start_chain_on()
            && (self.running
                || self.loading
                || self.load_request.is_some()
                || self.setup.is_some()
                || matches!(self.mode, Mode::Normal))
    }

    /// Start the begin chain: from the check-up when `check`, with the
    /// program `take` the person chose to accept.
    pub fn start_chain_begin(&mut self, check: bool, take: Option<String>) {
        self.start.note = None;
        self.start.chain = Some(Chain {
            since: Instant::now(),
            check,
            take,
            seen: None,
            last_ok: None,
            stop: false,
            handed: None,
            opened: false,
            failed: None,
        });
    }

    /// Esc while the chain is on: it stops after the step in hand (at once
    /// when none is), the set-up chain with it.
    pub(crate) fn start_chain_esc(&mut self) {
        self.setup = None;
        let in_hand = self.running;
        match self.start.chain.as_mut() {
            Some(c) if in_hand => c.stop = true,
            _ => self.start_chain_stopped(false),
        }
    }

    /// The chain ended on Esc: the screen says so, and that Space goes on
    /// only when it does (while the project cannot be read it reads again).
    /// `came`: later than the key, when the step in hand was over.
    fn start_chain_stopped(&mut self, came: bool) {
        self.start.chain = None;
        let words = match self.unread() {
            None => ESC_STOPPED,
            Some(_) => ESC_STOPPED_UNREAD,
        };
        self.start.note = Some(words.into());
        self.start.came = came;
    }

    /// The first read that failed: no note of the start screen goes on
    /// naming Space for anything but reading again. That Esc stopped the
    /// set-up is still said; any other such note was of what Space did until
    /// now. What the trial of the person's flags saw goes too: it stands over
    /// why the project cannot be read.
    pub(crate) fn start_note_unread(&mut self) {
        let note = &mut self.start.note;
        if note.as_deref() == Some(ESC_STOPPED) {
            *note = Some(ESC_STOPPED_UNREAD.into());
        } else if note
            .as_deref()
            .is_some_and(|n| n.contains("Space") || n.ends_with(super::steps::NOT_SHOWN))
        {
            *note = None;
        }
    }

    /// The chain's next step once nothing runs: the command to spawn, else
    /// [`Command::None`]. The event loop calls it as it calls the set-up
    /// chain's step.
    pub fn start_chain_step(&mut self) -> Command {
        let command = self.start_chain_step_inner();
        self.start_chain_settled();
        command
    }

    fn start_chain_step_inner(&mut self) -> Command {
        let Some(mut c) = self.start.chain.clone().filter(|c| c.failed.is_none()) else {
            return Command::None;
        };
        if self.running
            || self.loading
            || self.load_request.is_some()
            || self.plan_run.is_some()
            || self.recheck_run.is_some()
        {
            return Command::None;
        }
        // A command of the chain's ended: a failure stops it there.
        if let Some(run) = self
            .run
            .as_ref()
            .filter(|r| r.started >= c.since && Some(r.started) != c.seen)
        {
            if let Some((code, signal)) = &run.status {
                c.seen = Some(run.started);
                if *code == Some(0) && signal.is_none() {
                    c.last_ok = Some(run.act);
                } else {
                    let (at, station) = step_words(run.act);
                    c.failed = Some(Failed {
                        at,
                        station,
                        // Without the detail view's keys: Space opens
                        // the log here.
                        words: super::steps::screen_words(self.last.as_deref().unwrap_or_default()),
                    });
                    self.setup = None;
                    self.start.chain = Some(c);
                    return Command::None;
                }
            }
        }
        // The read after its last step failed: it ends there. That it
        // stopped is said only when a step was left (the same ones as
        // below); else that the project cannot be read is all there is to
        // say, and the screen says it. One that Esc stopped says that, below.
        if self.unread().is_some() && !c.stop {
            let scan =
                self.next_step_as_read(true).and_then(|a| a.action) == Some(Action::Act(Act::Scan));
            let left = c.check
                || c.take.is_some()
                || self.setup.is_some()
                || (self.snapshot.units.is_empty() && scan && c.last_ok != Some(Act::Scan));
            self.start.chain = None;
            if left {
                self.setup_unread();
            }
            return Command::None;
        }
        if c.stop {
            self.start_chain_stopped(true);
            return Command::None;
        }
        // A dialog or a menu open holds it; the set-up chain works alone.
        if !matches!(self.mode, Mode::Normal) || self.setup.is_some() {
            self.start.chain = Some(c);
            return Command::None;
        }
        if c.check {
            c.check = false;
            let p = self
                .act_argv(Act::CheckUp, None, None, None)
                .and_then(|p| self.confirm_gate(&p).map(|()| p));
            return self.start_chain_spawn(c, Act::CheckUp, p);
        }
        // A program the person took.
        if let Some(id) = c.take.take() {
            let p = self.start_accept_pending(&id);
            return self.start_chain_spawn(c, Act::ProjectAccept, p);
        }
        if self.in_project_view() {
            let next = self.project_next();
            match next.as_ref().and_then(|a| a.action.clone()) {
                // The map (again), unless it just ran: a header missing
                // is the person's to add first.
                Some(Action::Project(project::Act::Map))
                    if c.last_ok != Some(Act::ProjectMap)
                        && !matches!(
                            next.as_ref().and_then(|a| a.at.as_ref()),
                            Some(Selection::NotCompiled(_))
                        ) =>
                {
                    let p = self.start_map_pending();
                    return self.start_chain_spawn(c, Act::ProjectMap, p);
                }
                // Only the one program there is: of several, the person
                // chooses.
                Some(Action::AcceptProgram { id, .. })
                    if c.last_ok != Some(Act::ProjectAccept)
                        && self.start_programs() == [id.clone()]
                        && self.start_can_accept(&id) =>
                {
                    let p = self.start_accept_pending(&id);
                    return self.start_chain_spawn(c, Act::ProjectAccept, p);
                }
                Some(Action::OpenTool(id)) if !c.opened => {
                    c.opened = true;
                    self.setup = Some(Setup::Open(id));
                    self.start.chain = Some(c);
                    return Command::None;
                }
                _ => {}
            }
        } else if self.snapshot.units.is_empty()
            && self.next_step().and_then(|a| a.action) == Some(Action::Act(Act::Scan))
            && c.last_ok != Some(Act::Scan)
        {
            self.setup = Some(Setup::Scan);
            self.start.chain = Some(c);
            return Command::None;
        }
        // Nothing more it does by itself: the screen shows what is next.
        self.start.chain = None;
        Command::None
    }

    /// Hand `p` (for `act`) to the loop, or stop the chain at that step
    /// with the refusal's words.
    fn start_chain_spawn(
        &mut self,
        mut c: Chain,
        act: Act,
        p: Result<super::super::Pending, String>,
    ) -> Command {
        match p {
            Ok(p) => {
                c.handed = Some(act);
                self.start.chain = Some(c);
                Command::Spawn(p)
            }
            Err(why) => {
                let (at, station) = step_words(act);
                c.failed = Some(Failed {
                    at,
                    station,
                    words: format!("{}: {why}", act.label()),
                });
                self.start.chain = Some(c);
                Command::None
            }
        }
    }

    /// The map, as the project view's Map runs it.
    fn start_map_pending(&mut self) -> Result<super::super::Pending, String> {
        let words = project::argv(
            project::Act::Map,
            &self.config.target,
            self.project_map(),
            "",
            &[],
            None,
        );
        let p = self.project_pending(Act::ProjectMap, "Map the project".into(), None, words)?;
        self.confirm_gate(&p).map(|()| p)
    }

    /// Program `id`'s Accept, as the project view's Accept runs it (no
    /// choice held, no run name).
    fn start_accept_pending(&mut self, id: &str) -> Result<super::super::Pending, String> {
        let words = project::argv(
            project::Act::Accept,
            &self.config.target,
            self.project_map(),
            id,
            &[],
            None,
        );
        let p = self.project_pending(
            Act::ProjectAccept,
            format!("Accept {id}"),
            Some(id.to_string()),
            words,
        )?;
        self.confirm_gate(&p).map(|()| p)
    }

    /// Program `id` can be accepted by the chain, with no decision to make:
    /// a program the map lists outside the folded groups, not accepted yet,
    /// that links, either as it builds (nothing says how the project is
    /// built, and it linked with no settings) or with the build said; no
    /// question open.
    pub(crate) fn start_can_accept(&self, id: &str) -> bool {
        let Some(m) = self.project_map() else {
            return false;
        };
        let Some(o) = m.get(id) else {
            return false;
        };
        o.group() == Group::Likely
            && o.acceptable()
            && o.state == State::Linked
            && !self.project_tools().contains(&o.id)
            && (self.builds_as_it_is(m, o) || !m.unstated())
            && self
                .question_guard(Act::ProjectAccept, Some(id), false)
                .is_none()
    }

    /// Space on a program chosen: the chain accepts it when it can; else
    /// its Accept opens as the menu opens it (the file to keep asked, then
    /// its dialog) over the screen, and the set-up after it goes on as
    /// after any Accept you confirm.
    pub(crate) fn start_take(&mut self, id: String) -> Command {
        self.select(Selection::Program(id.clone()));
        if self.start_can_accept(&id) {
            self.start_chain_begin(false, Some(id));
        } else {
            self.start_chain_begin(false, None);
            self.start_accept(&id, false);
        }
        Command::None
    }
}
