//! The start screen's screens before a plan and beside it: the begin
//! chain at work and where it stopped, the project's one thing to decide
//! (which program, how it is built) or to look at, how the program is run
//! once there is a plan, the chain going on from where the project stands,
//! and a tool's state none of the plan's screens names (its Next step, Space
//! doing what Space does on the tool's row).

use super::{fact, keys, stations, Counts, Screen, BEGIN_UNDER};
use crate::app::typed_ask::{run_words, Trial};
use crate::app::{App, Command, Focus, Mode};
use crate::menu::Action;
use crate::next::Advice;
use crate::project::{self, Group, State as MapState};
use crate::start::{Mood, Row, Start, State, StationState};
use crate::tree::Selection;
use harness_core::plan_run::Why;
use harness_core::text::safe_line;
use std::time::Instant;

/// The run question's heading.
const HOW_RUN: &str = "One thing to say: how your program is run";

/// Its line while this session has not tried the program: the trial is not
/// kept on disk.
const HOW_RUN_OFF: &str = "Its whole-program check is off until you say how it is run";

/// What the note on a program that printed the same for each sample ends in.
pub(super) const NOT_SHOWN: &str = "these runs do not show that it reads its input";

/// The keys while the begin chain works; no Esc once it was pressed (`stop`).
fn chain_keys(stop: bool) -> Vec<(String, String)> {
    let all = [
        ("Esc", "stop after this step"),
        ("d", "watch every step"),
        ("q", "quit"),
    ];
    keys(&all[usize::from(stop)..])
}

/// The keys of a screen that waits for the person.
fn waiting_keys() -> Vec<(String, String)> {
    keys(&[("d", "every step, by hand"), ("?", "help"), ("q", "quit")])
}

/// The Next step's words without the `Next: ` the View puts before them,
/// as the start screen says them ([`screen_words`]).
fn words(next: &Advice) -> String {
    let line = next.line();
    screen_words(line.strip_prefix("Next: ").unwrap_or(&line))
}

/// The cockpit's words as the start screen says them: without what only
/// names a key of the detail view — a parenthesis such as `(i says how)`
/// or `(c shows the changes afterwards)`, and a closing `; c for details`
/// — since those keys are not this screen's (Space leads to the row, where
/// they work).
pub(super) fn screen_words(text: &str) -> String {
    let mut out = text
        .strip_suffix("; c for details")
        .unwrap_or(text)
        .to_string();
    let mut from = 0;
    while let Some(at) = out[from..].find(" (").map(|i| i + from) {
        let inner = &out[at + 2..];
        let mut chars = inner.chars();
        let key = chars.next().filter(char::is_ascii_alphabetic);
        let names_a_key = key.is_some() && matches!(chars.next(), Some(' ') | Some(')'));
        match inner.find(')') {
            Some(end) if names_a_key => out.replace_range(at..at + 2 + end + 1, ""),
            _ => from = at + 2,
        }
    }
    out
}

/// `text` in at most `max` columns, cut in its middle with `…`: a path
/// keeps its first folders and its file.
fn cut_middle(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max {
        return text.to_string();
    }
    let keep = max.saturating_sub(1);
    let head = keep / 2;
    let tail = keep - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(n - tail).collect();
    format!("{start}…{end}")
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
        answer: None,
        keys: waiting_keys(),
        frame: 0,
        motion: true,
        waits: false,
        said: false,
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

    /// Why program `o` cannot be taken here while nothing says how the project
    /// is built, and the ways on: this screen has no menu, so the one to the
    /// item that asks it, and a program of the list that needs no answer.
    pub(crate) fn start_needs_stated(&self, o: &project::Offered) -> String {
        let way = format!(
            "{} waits until you say how the project is built: press d, then Enter, and choose {}",
            safe_line(&o.id),
            self.build_config_label()
        );
        let builds = self.project_map().and_then(|m| {
            (self.start_programs().into_iter())
                .find(|id| m.get(id).is_some_and(|o| self.builds_as_it_is(m, o)))
        });
        match builds {
            Some(id) => format!("{way}. Or take {}, which builds as it is", safe_line(&id)),
            None => way,
        }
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
        // The step in this screen's own words ("reading your C"), then what
        // the step itself last said; its first "Starting…" says nothing new.
        let doing = self
            .run
            .as_ref()
            .filter(|_| self.running)
            .map(|r| {
                let words = super::chain::step_words(r.act).0;
                match r.narrator.step() {
                    "" | "Starting…" => words.to_string(),
                    step => format!("{words}: {step}"),
                }
            })
            .or_else(|| self.start_activity(now));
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
            note: None,
            answer: None,
            keys: chain_keys(stop),
            frame: 0,
            motion: true,
            waits: false,
            said: false,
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
            answer: None,
            keys: waiting_keys(),
            frame: 0,
            motion: true,
            waits: false,
            said: false,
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

    /// Several programs: which one to move, each with the file that holds
    /// its `main`, how many C files it has and its state in plain words,
    /// the arrows moving the choice.
    pub(super) fn start_which(&self, ids: &[String]) -> Start {
        let chosen = self.start.choice.min(ids.len().saturating_sub(1));
        let map = self.project_map();
        // Each: its id, its `main`'s file, its file count (what the map
        // records of them; a library has no `main`), its state.
        let mut parts: Vec<[String; 4]> = ids
            .iter()
            .map(|id| {
                let o = map.and_then(|m| m.get(id));
                let main = o
                    .filter(|o| o.kind != "library")
                    .map(|o| o.path.clone())
                    .unwrap_or_default();
                let files = match o.and_then(|o| o.files) {
                    Some(1) => "1 file".to_string(),
                    Some(n) => format!("{n} files"),
                    None => String::new(),
                };
                // "links" is the map's word: on this screen, "builds".
                let state = match o.map(|o| o.state) {
                    Some(MapState::Linked) => "builds".to_string(),
                    _ => self.node_label(&Selection::Program(id.clone())).1,
                };
                [id.clone(), main, files, state]
            })
            .collect();
        let widest = |k: usize| {
            parts
                .iter()
                .map(|p| p[k].chars().count())
                .max()
                .unwrap_or(0)
        };
        let (id_w, files_w, state_w) = (widest(0), widest(2), widest(3));
        // The body's room at this window's width, less the marker, the id,
        // the file count, the state and the gaps: the rest is the path's,
        // which is cut in its middle (never the id or the state).
        let w = usize::from(self.start_width());
        let room = w - w.saturating_sub(usize::from(crate::start::FULL_WIDTH)) / 2;
        let path_room = room
            .saturating_sub(2 + id_w + 2 + 3 + files_w + 2 + state_w + 1)
            .max(8);
        for p in &mut parts {
            p[1] = cut_middle(&p[1], path_room);
        }
        let mids: Vec<String> = parts
            .iter()
            .map(|p| match (p[1].is_empty(), p[2].is_empty()) {
                (false, false) => format!("{} · {}", p[1], p[2]),
                (true, _) => p[2].clone(),
                (false, true) => p[1].clone(),
            })
            .collect();
        let mid_w = mids.iter().map(|m| m.chars().count()).max().unwrap_or(0);
        let mut rows = vec![Row::Heading("One thing to decide: which program?".into())];
        for (i, (p, mid)) in parts.iter().zip(&mids).enumerate() {
            let (id, state) = (&p[0], &p[3]);
            rows.push(Row::Choice {
                text: format!("{id:<id_w$}  {mid:<mid_w$}  {state}"),
                selected: i == chosen,
            });
        }
        // The others stay in the project view, each to be accepted later.
        rows.push(Row::Text(
            "↑↓ to choose · the others can follow later, from every step (d)".into(),
        ));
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

    /// The open tool, while how its program is run must be said on this
    /// screen: a program the project map made (another has no dialog) whose
    /// whole-program check is off, or on with flags of the person's that this
    /// session's trial saw give it nothing to compare
    /// ([`App::run_with_off`]); not once it was left with `Esc not now`, nor
    /// when the piece holding `main` is in Rust or cannot move for a reason
    /// of its own.
    pub(super) fn start_run_unsaid(&self) -> Option<String> {
        let id = self.run_dialog_tool()?;
        if self.start.not_now.contains(&id) || !self.run_with_off(&id) {
            return None;
        }
        let mut units = self.snapshot.units.iter();
        let main = &units.find(|u| u.program_start().is_some())?.unit.id;
        let plan = self.start_run_plan();
        let moves = plan.taken.iter().any(|t| &t.id == main);
        let waits = plan
            .left_out
            .iter()
            .any(|l| &l.id == main && matches!(l.why, Why::CheckOff(_) | Why::MovesLast(_)));
        (moves || waits).then_some(id)
    }

    /// How the program is run must be said: the form of
    /// [`App::start_how_built`], over what the plan already says; its line is
    /// what the trial saw, when this session made it.
    pub(super) fn start_how_run(&self, id: &str) -> Start {
        use StationState::{Ahead, Done, Here};
        let cells = self.start_cells(&self.start_run_plan());
        let (done, all) = self.start_count();
        let line = self
            .trial_that_stands(id)
            .map_or_else(|| HOW_RUN_OFF.to_string(), Trial::start_line);
        Start {
            name: self.start_name(),
            under: "to Rust".into(),
            stations: stations(
                [Done, Done, Here, Ahead, Ahead],
                Some(format!("{done} of {all}")),
            ),
            at: 2.0 + done as f32 / all.max(1) as f32,
            mood: Mood::Still,
            cells_line: Counts::of(&cells).line(),
            cells,
            rows: vec![Row::Heading(HOW_RUN.into()), Row::Text(line)],
            action: Some("press Space to say how it is run".into()),
            note: None,
            answer: None,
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

    /// `Esc not now` in the dialog of program `id` opened over this screen:
    /// it goes on to what it shows otherwise, for this session. In the detail
    /// view the same key says nothing about this screen.
    pub(crate) fn start_run_not_now(&mut self, id: &str) {
        if self.start.up {
            // One that showed how it is run already (said in another terminal)
            // left nothing unanswered.
            if self.run_with_off(id) {
                self.start.not_now.insert(id.to_string());
            }
            // It waited only for this dialog's Enter.
            self.start.chain = None;
        }
    }

    /// An accept of `id` ended well and its trial is known: flags the person
    /// typed are asked about again when they gave the check nothing to
    /// compare; when the program printed the same whatever the file, that is
    /// said once, under this screen's action (one that opens later drops it). It
    /// comes with the accept's end, later than the key that started that.
    pub(crate) fn start_trial_seen(&mut self, id: &str) {
        let Some(t) = self.trial(id).filter(|t| t.by_person) else {
            return;
        };
        let same = t.same_as_typed().then(|| {
            format!(
                "Run with {}, your program printed the same for each of the three sample files: \
                 {NOT_SHOWN}",
                run_words(&t.flags)
            )
        });
        self.start.not_now.remove(id);
        // Why the project cannot be read comes first.
        if same.is_some() && self.unread().is_none() {
            self.start.note = same;
            self.start.came = true;
        }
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
        // A check that compared nothing is behind the program, and not done.
        let nothing = (self.snapshot.inputs.fresh())
            .is_some_and(|r| harness_core::inputs_check::nothing_compared(r).is_some());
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
            (true, false) if nothing => Ahead,
            (true, false) => Here,
        };
        let wr = match (moved && (real || nothing), written) {
            (true, true) => Done,
            (true, false) => Here,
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
            answer: None,
            keys: waiting_keys(),
            frame: 0,
            motion: true,
            waits: false,
            said: false,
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

#[cfg(test)]
mod tests {
    use super::{cut_middle, screen_words};

    /// A parenthesis that names a detail view's key goes, with `; c for
    /// details`; any other parenthesis stays.
    #[test]
    fn the_detail_views_keys_are_not_said_here() {
        assert_eq!(
            screen_words(
                "Add a.h to the project — its own build makes it (i says how), then Map \
                 the project again"
            ),
            "Add a.h to the project — its own build makes it, then Map the project again"
        );
        assert_eq!(
            screen_words("Every piece is done; 2 stay in C (i on each says why)"),
            "Every piece is done; 2 stay in C"
        );
        assert_eq!(
            screen_words("Map the project — failed (exit 1) (0 s); c for details"),
            "Map the project — failed (exit 1) (0 s)"
        );
        assert_eq!(
            screen_words("Written to ~/x-rust (its own folder)"),
            "Written to ~/x-rust (its own folder)"
        );
    }

    /// A path too long is cut in its middle, its file kept.
    #[test]
    fn a_long_path_is_cut_in_its_middle() {
        assert_eq!(cut_middle("src/a.c", 10), "src/a.c");
        let cut = cut_middle("src/very/deep/folders/of/tools/lzg.c", 15);
        assert_eq!(cut.chars().count(), 15);
        assert!(cut.starts_with("src/") && cut.ends_with("lzg.c") && cut.contains('…'));
    }
}
