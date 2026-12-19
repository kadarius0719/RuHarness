//! The start screen's screens before a plan and beside it: the begin
//! chain at work and where it stopped, the project's one thing to decide
//! (which program, how it is built) or to look at, the chain going on from
//! where the project stands, and a tool's state none of the plan's screens
//! names (its Next step, Space doing what Space does on the tool's row).

use super::{fact, keys, stations, Counts, Screen, BEGIN_UNDER};
use crate::app::{App, Command, Focus, Mode};
use crate::menu::Action;
use crate::next::Advice;
use crate::project::{self, Group, State as MapState};
use crate::start::{Mood, Row, Start, State, StationState};
use crate::tree::Selection;
use std::time::Instant;

/// The keys while the begin chain works.
fn chain_keys() -> Vec<(String, String)> {
    keys(&[
        ("Esc", "stop after this step"),
        ("d", "watch every step"),
        ("q", "quit"),
    ])
}

/// The keys of a screen that waits for the person.
fn waiting_keys() -> Vec<(String, String)> {
    keys(&[("d", "every step, by hand"), ("?", "help"), ("q", "quit")])
}

/// The Next step's words without the `Next: ` the View puts before them.
fn words(next: &Advice) -> String {
    let line = next.line();
    line.strip_prefix("Next: ").unwrap_or(&line).to_string()
}

/// A screen before the plan: the tool's own name, the begin's line under
/// it, the check done and the read at `read`.
fn early(read: StationState, rows: Vec<Row>, action: Option<String>) -> Start {
    use StationState::{Ahead, Done};
    Start {
        name: None,
        under: BEGIN_UNDER.into(),
        stations: stations([Done, read, Ahead, Ahead, Ahead], None),
        at: 1.0,
        mood: Mood::Still,
        cells: Vec::new(),
        cells_line: String::new(),
        rows,
        action,
        note: None,
        keys: waiting_keys(),
        frame: 0,
        motion: true,
    }
}

impl App {
    /// The window's width the screen is drawn in (80 before a draw).
    pub(crate) fn start_width(&self) -> u16 {
        match self.layout.frame.width {
            0 => 80,
            w => w,
        }
    }

    /// The project view's screen, by its Next step.
    pub(super) fn start_project_screen(&self) -> Screen {
        let Some(next) = self.project_next() else {
            return Screen::Begin;
        };
        let nothing_mapped = self
            .project
            .as_ref()
            .is_some_and(|p| matches!(p.map, Ok(None)));
        match &next.action {
            Some(Action::Project(project::Act::Map)) if nothing_mapped => Screen::Begin,
            Some(Action::Project(project::Act::Map))
                if !matches!(next.at, Some(Selection::NotCompiled(_))) =>
            {
                Screen::GoOn(next)
            }
            // The project view's Next follows the cursor: here several
            // programs that could be taken are the person's choice, and
            // only the one there is goes on by itself.
            Some(Action::AcceptProgram { id, .. }) => match self.start_programs() {
                ids if ids.len() > 1 => Screen::Which(ids),
                ids if ids == [id.clone()] && self.start_can_accept(id) => Screen::GoOn(next),
                _ => Screen::OneThing(next),
            },
            Some(Action::OpenTool(_)) => Screen::GoOn(next),
            Some(Action::WriteBuildConfig) if self.build_dialog_wanted() => Screen::HowBuilt(next),
            None if next.text == crate::app::PICK_PROGRAM => {
                let ids = self.start_programs();
                if ids.is_empty() {
                    Screen::OneThing(next)
                } else {
                    Screen::Which(ids)
                }
            }
            _ => Screen::OneThing(next),
        }
    }

    /// The programs the person picks from: those the map lists outside the
    /// folded groups that could be accepted (the libraries only when no
    /// program is there), else any it lists that could.
    pub(crate) fn start_programs(&self) -> Vec<String> {
        let Some(m) = self.project_map() else {
            return Vec::new();
        };
        let tools = self.project_tools();
        let can = |o: &&project::Offered| {
            o.acceptable()
                && !tools.contains(&o.id)
                && matches!(
                    o.state,
                    MapState::Linked | MapState::Compiles | MapState::Held
                )
        };
        let outside = |library: bool| -> Vec<String> {
            m.offered
                .iter()
                .filter(can)
                .filter(|o| o.group() == Group::Likely && (o.kind == "library") == library)
                .map(|o| o.id.clone())
                .collect()
        };
        let mut ids = outside(false);
        if ids.is_empty() {
            ids = outside(true);
        }
        if ids.is_empty() {
            ids = m.offered.iter().filter(can).map(|o| o.id.clone()).collect();
        }
        ids
    }

    /// The begin chain at work: where it is on the first two stations, the
    /// crab walking, the step on in the cockpit's own activity words.
    pub(super) fn start_chain_model(&self, now: Instant) -> Start {
        use StationState::{Ahead, Done, Here};
        let checking = self.start.chain.as_ref().is_some_and(|c| c.check)
            || (self.running
                && self
                    .run
                    .as_ref()
                    .is_some_and(|r| r.act == crate::app::Act::CheckUp));
        let (check, read, at) = if checking {
            (Here, Ahead, 0.0)
        } else {
            (Done, Here, 1.0)
        };
        let mut rows = Vec::new();
        let doing = self.start_activity(now).or_else(|| {
            self.run
                .as_ref()
                .filter(|_| self.running)
                .map(|r| r.narrator.label.clone())
        });
        let what = match (&doing, &self.setup) {
            (Some(d), _) => d.clone(),
            (None, Some(_)) => "opening what it found".to_string(),
            (None, None) => "reading what it found".to_string(),
        };
        rows.push(fact("Now", what, State::Plain));
        let stop = self.start.chain.as_ref().is_some_and(|c| c.stop);
        Start {
            name: None,
            under: BEGIN_UNDER.into(),
            stations: stations([check, read, Ahead, Ahead, Ahead], None),
            at,
            mood: Mood::Walking,
            cells: Vec::new(),
            cells_line: String::new(),
            rows,
            action: None,
            note: stop.then(|| "stopping after this step".to_string()),
            keys: chain_keys(),
            frame: 0,
            motion: true,
        }
    }

    /// The begin chain stopped at a step that failed: where, in the
    /// cockpit's own last line; Space opens the log.
    pub(super) fn start_stopped(&self) -> Start {
        use StationState::{Ahead, Done, Trouble};
        let failed = self.start.chain.as_ref().and_then(|c| c.failed.clone());
        let (at, station, line) =
            failed.map_or(("", 1, String::new()), |f| (f.at, f.station, f.words));
        let st = if station == 0 {
            [Trouble, Ahead, Ahead, Ahead, Ahead]
        } else {
            [Done, Trouble, Ahead, Ahead, Ahead]
        };
        let mut rows = vec![Row::Heading(format!("It stopped at: {at}"))];
        if !line.is_empty() {
            rows.push(Row::Text(line));
        }
        Start {
            name: None,
            under: BEGIN_UNDER.into(),
            stations: stations(st, None),
            at: station as f32,
            mood: Mood::Still,
            cells: Vec::new(),
            cells_line: String::new(),
            rows,
            action: Some("press Space to see what happened".into()),
            note: None,
            keys: waiting_keys(),
            frame: 0,
            motion: true,
        }
    }

    /// The chain can go on by itself from here: the project's Next step,
    /// and Space goes on.
    pub(super) fn start_go_on(&self, next: &Advice) -> Start {
        let rows = vec![
            fact(
                "Project",
                self.shown_path(&self.config.target, usize::MAX),
                State::Plain,
            ),
            Row::Gap,
            Row::Heading("Next".into()),
            Row::Text(words(next)),
        ];
        early(
            StationState::Here,
            rows,
            Some("press Space to go on".into()),
        )
    }

    /// Several programs: which one to move, each in the project view's
    /// words, the arrows moving the choice.
    pub(super) fn start_which(&self, ids: &[String]) -> Start {
        let w = ids.iter().map(|i| i.chars().count()).max().unwrap_or(0);
        let chosen = self.start.choice.min(ids.len().saturating_sub(1));
        let mut rows = vec![Row::Heading("One thing to decide: which program?".into())];
        for (i, id) in ids.iter().enumerate() {
            let (_, said) = self.node_label(&Selection::Program(id.clone()));
            rows.push(Row::Choice {
                text: format!("{id:<w$}  {said}"),
                selected: i == chosen,
            });
        }
        rows.push(Row::Text("↑↓ to choose".into()));
        let action = ids
            .get(chosen)
            .map(|id| format!("press Space to take {id}"));
        early(StationState::Here, rows, action)
    }

    /// How the project is built must be said: the one-line dialog.
    pub(super) fn start_how_built(&self, next: &Advice) -> Start {
        // Its words only when they say more than the heading (the chat's
        // way to a proposal).
        let mut rows = vec![Row::Heading(
            "One thing to say: how your project is built".into(),
        )];
        let said = words(next);
        if said != crate::app::typed_ask::BUILD_STEP {
            rows.push(Row::Text(said));
        }
        early(
            StationState::Here,
            rows,
            Some("press Space to say how your project is built".into()),
        )
    }

    /// Anything else the project's Next step asks: its own words; Space
    /// shows the detail view on its row.
    pub(super) fn start_one_thing(&self, next: &Advice) -> Start {
        let rows = vec![
            Row::Heading("One thing needs you".into()),
            Row::Text(words(next)),
        ];
        early(
            StationState::Trouble,
            rows,
            Some("press Space to see it".into()),
        )
    }

    /// A tool's state none of the plan's screens names: the stations by
    /// what is done, the cells, its Next step; Space does what Space does
    /// on the tool's row.
    pub(super) fn start_tool(&self, next: Option<&Advice>) -> Start {
        use StationState::{Ahead, Done, Here};
        let plan = self.start_run_plan();
        let cells = self.start_cells(&plan);
        let (done, all) = self.start_count();
        let moved = all > 0 && done == all;
        let real = self.inputs_done_words().is_some();
        let written = matches!(self.rust_program_row(), crate::rust_program::Row::Written);
        let read = if all > 0 { Done } else { Here };
        let mv = match (all > 0, moved) {
            (_, true) => Done,
            (true, false) => Here,
            (false, _) => Ahead,
        };
        let rl = match (moved, real) {
            (false, _) => Ahead,
            (true, true) => Done,
            (true, false) => Here,
        };
        let wr = match (rl, written) {
            (Done, true) => Done,
            (Done, false) => Here,
            _ => Ahead,
        };
        let states = [Done, read, mv, rl, wr];
        let at = states.iter().position(|s| *s == Here).unwrap_or(4) as f32;
        let mut st = stations(states, (all > 0).then(|| format!("{done} of {all}")));
        if moved {
            st[2].label[0] = "moved".into();
        }
        let mut rows = vec![Row::Heading("Next".into())];
        if let Some(n) = next {
            rows.push(Row::Text(words(n)));
        }
        Start {
            name: self.start_name(),
            under: if all > 0 {
                format!("{done} of {all} in Rust")
            } else {
                "to Rust".into()
            },
            stations: st,
            at,
            mood: Mood::Still,
            cells_line: if cells.is_empty() {
                String::new()
            } else {
                Counts::of(&cells).line()
            },
            cells,
            rows,
            action: next.filter(|n| n.has_step()).map(|_| "press Space".into()),
            note: None,
            keys: waiting_keys(),
            frame: 0,
            motion: true,
        }
    }

    /// Space on a tool's screen: exactly what Space does on the tool's row
    /// in the detail view. What it opens (a dialog, a menu, a typed line)
    /// opens over the start screen; a step that only moves to a row shows
    /// the detail view there.
    pub(super) fn start_tool_space(&mut self) -> Command {
        self.start.up = false;
        self.focus = Focus::Files;
        self.select(Selection::Project);
        let command = self.space();
        let opened = !matches!(self.mode, Mode::Normal)
            || command != Command::None
            || self.plan_run.is_some()
            || self.recheck_run.is_some();
        self.start.up = opened;
        command
    }
}
