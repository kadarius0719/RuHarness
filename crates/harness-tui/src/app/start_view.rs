//! The start screen in the cockpit (DECISIONS 2026-12-18, "The start
//! screen: one screen, one Start, the cockpit behind it"): what it shows,
//! read from the same state the list and the cards read
//! ([`App::start_model`]); its keys; its motion; and its drawing over the
//! whole terminal ([`draw`]), every dialog, menu and card still opening over
//! it. It is not a [`Mode`]: it is a small state of its own
//! ([`StartScreen`]) with [`Mode::Normal`] underneath, so the set-up chain,
//! the plan run and the last run's report, which wait for `Mode::Normal`,
//! go on while it is up.
//!
//! An `App` opens on the detail view ([`StartScreen::default`] is down);
//! the program opens on the start screen unless the settings file says
//! `open = "steps"` or `--steps` is given.

use super::plan_run::{and_for_rust, totals_words, up_to_repairs, Consent};
use super::{App, Command, Focus, Mode, Purpose};
use crate::dialog::Choice;
use crate::files::UnitState;
use crate::menu::{self, Action};
use crate::next::Advice;
use crate::start::{self, Cell, Mood, Row, Start, State, Station, StationState};
use crate::tree::Selection;
use harness_core::plan_run::{RunPlan, Step, Why};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::Frame;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

pub mod chain;
pub mod moment;
pub mod notes;
pub mod recheck;
mod steps;

/// How often the frame counts up while something on the screen moves.
pub const FRAME_EVERY: Duration = Duration::from_millis(150);

/// How long without a key press, and with no run on, before the motion
/// rests (the screen stays as at a lit frame).
pub const REST_AFTER: Duration = Duration::from_secs(60);

/// The frame the screen rests at: the title lit, the action bold.
pub const REST_FRAME: u32 = start::SHINE_FRAMES + start::SHINE_FRAMES % 2;

/// The most pieces "Needs you first" names before "and N more".
const NEEDS_YOU_FIRST: usize = 3;

/// The most pieces the Needs you screen lists before "and N more".
const NEEDS_YOU_LISTED: usize = 6;

/// What Space says while a step runs.
const STEP_BY_STEP_ON: &str =
    "It is at work: Esc stops it after the step in hand, d shows every step";

/// The same while the run waits for a project that cannot be read.
const STEP_BY_STEP_WAITS: &str =
    "It waits until the project can be read: Esc stops it, d shows every step";

/// The same from the usage limit until the run goes on.
const STEP_BY_STEP_PAUSED: &str =
    "It is paused at your usage limit: Esc ends it, d shows every step";

/// The same once the person stopped it and a read is still on its way.
const STEP_BY_STEP_STOPS: &str =
    "It is stopping: a read of the project has to end first; d shows every step";

/// What the rows say of a run in that state.
const STOPS_WORDS: &str = "is stopping: a read of the project has to end first";

/// The title of the card `i` opens.
pub const PIECES_TITLE: &str = "The pieces";

/// The line under the begin screen's title.
const BEGIN_UNDER: &str = "your C program, moved to Rust piece by piece";

/// The begin screen's first sentence. The map compiles and links your C in
/// the sandbox and the Accept builds the program and tries it on sample
/// files there; both, and the scan and the plan after them, write under the
/// project's `migration/` folder. Your C files are not changed, but the
/// folder is: so "leave your C as it is", never "change nothing of yours".
pub const BEGIN_FIRST: &str = "First, two steps that ask no model and leave your C as it is:";

/// The begin screen's action: Space runs the begin chain.
pub const BEGIN_ACTION: &str = "press Space to begin";

/// Why the piece that holds `main` waits while nobody has said how the program
/// is run, and where the cockpit asks: `d` shows the detail view, whose tool
/// row has the run dialog in its menu.
pub const RUN_UNSAID: &str =
    "how the program is run is not said yet: d, then Enter on the tool's row, offers it";

/// Under "Who writes": nothing here knows whether the sign-in works before a
/// chat has started with it.
pub const SIGN_IN_CHECKED: &str = "its sign-in is checked when the chat starts";

/// Under "The run", on the screens where Space starts one: what a run started
/// here does with a piece (each is accepted as `y` in "Run the plan?" accepts
/// it), and what stops it.
pub const RUN_ACCEPTS: &str = "a piece that passes is accepted without asking you";

/// The line under it.
pub const RUN_STOPS_ON: &str = "Esc stops it after the step in hand";

/// What Space says where it has no step.
const NOTHING_HERE: &str = "Nothing here for Space to do — press d to go step by step";

/// The action while the chat has a trouble: Space opens its dialog.
pub const FIX_ACTION: &str = "press Space to see how to fix it";

/// The end screen's last fact: what the checks do not show.
pub const NOT_PROVED: &str = "anything your test programs and real inputs never ran";

/// The line under it.
pub const NOT_PROVED_MORE: &str =
    "nor whether the C itself is right; no person has reviewed the Rust";

/// The start screen's own state: everything it shows is read from the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartScreen {
    /// It is up (drawn over the whole terminal).
    pub up: bool,
    /// When it opened: the frame counts from here.
    pub opened: Instant,
    /// Motion is on (`motion = false` in the settings file, or
    /// `--no-motion`, turn it off).
    pub motion: bool,
    /// The choice highlighted, when the screen shows choices.
    pub choice: usize,
    /// The note under the action until the next key: what a guard said
    /// when Space did not start the run, or where the begin chain stopped
    /// on Esc.
    pub note: Option<String>,
    /// That note came by itself, with no key of the person's: an early Space's
    /// answer stands over it, and does not take it away.
    pub came: bool,
    /// Space was pressed while something was going, and no key since: the
    /// screen says what that is doing, in the words of the moment it is drawn
    /// ([`App::start_asked`]); nothing once it is over.
    pub asked: bool,
    /// The last frame drawn has something that moves (an action, a piece
    /// in hand, the crab walking).
    pub moves: bool,
    /// The begin chain Space started ([`chain`]), while it is on or where
    /// it stopped at a failed step.
    pub chain: Option<chain::Chain>,
    /// The re-check of pieces checked elsewhere that Space started
    /// ([`recheck`]), and how it ended.
    pub recheck: Option<recheck::Rechecked>,
    /// What Space does and whether it waits a moment, the screen having
    /// changed by itself ([`moment`]).
    pub moment: moment::Moment,
    /// The programs whose "How is … run?" was left with `Esc not now` over
    /// this screen: not asked again in this session, nothing written down.
    pub not_now: BTreeSet<String>,
}

impl Default for StartScreen {
    fn default() -> StartScreen {
        StartScreen {
            up: false,
            opened: Instant::now(),
            motion: true,
            choice: 0,
            note: None,
            came: false,
            asked: false,
            moves: false,
            chain: None,
            recheck: None,
            moment: moment::Moment::default(),
            not_now: BTreeSet::new(),
        }
    }
}

/// What the start screen reads of the plan run in hand that only the run's
/// own module can see (filled by [`App::plan_run_peek`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunPeek {
    /// It waits for the usage limit's reset.
    pub paused: bool,
    /// The end's step in hand: its act and its words.
    pub finishing: Option<(super::Act, &'static str)>,
    /// The last re-check is in hand.
    pub rechecking: bool,
    /// The run's own Accept is in hand.
    pub accepting: bool,
    /// When the current piece's message went.
    pub sent_at: Option<Instant>,
    /// The current piece's step in the cockpit's words.
    pub step: Option<&'static str>,
    /// While paused: the status line's forms, the fullest first.
    pub pause_lines: Vec<String>,
}

/// Which screen the state calls for.
#[derive(Debug, Clone, PartialEq)]
enum Screen {
    /// A plan run is on.
    Running,
    /// Pieces checked elsewhere: their check here comes first.
    Recheck(Vec<String>),
    /// That check is on.
    Rechecking,
    /// The begin chain is on.
    Chain,
    /// The begin chain stopped at a step that failed.
    Stopped,
    /// The program is finished and written.
    End,
    /// A plan, and a run would take at least one piece.
    Before(RunPlan),
    /// Pieces left, and a run would take none.
    NeedsYou(RunPlan),
    /// Nothing read yet: Space runs the begin chain from the check-up.
    Begin,
    /// The begin chain can go on by itself from here (the map made again,
    /// the one program's Accept, the tool opened): its Next step.
    GoOn(Advice),
    /// Several programs could be the one to move.
    Which(Vec<String>),
    /// How the project is built must be said: the one-line dialog.
    HowBuilt(Advice),
    /// How the program of this tool is run must be said: the one-line
    /// dialog.
    HowRun(String),
    /// Anything else the project's Next step asks.
    OneThing(Advice),
    /// A tool's state none of the above names: its Next step.
    Tool(Option<Advice>),
}

impl Screen {
    /// Something is going (a run, a re-check, the set-up): the screen has no
    /// action, and Space starts nothing.
    fn is_busy(&self) -> bool {
        matches!(self, Screen::Running | Screen::Rechecking | Screen::Chain)
    }
}

/// What a piece left out of a run is, for the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Left {
    /// The person must act first.
    NeedsYou,
    /// It waits on other pieces (the program's start).
    Waits,
    /// It stays C for this run.
    StaysC,
}

/// What `why` leaves a piece at. `asks`: how the program is run can be said in
/// the cockpit ([`App::run_dialog_tool`]), so a piece that waits only for that
/// is the person's; a project set up by hand has a file to change instead.
fn left_kind(why: &Why, asks: bool) -> Left {
    match why {
        Why::CheckOff(_) if asks => Left::NeedsYou,
        Why::Failing
        | Why::GreenWaits(_)
        | Why::NeedsAttention(_)
        | Why::Waiting
        | Why::Kept { .. } => Left::NeedsYou,
        Why::MovesLast(_) => Left::Waits,
        Why::StaysC
        | Why::SetAside(_)
        | Why::NoPiece(_)
        | Why::Busy
        | Why::CannotMove(_)
        | Why::CheckOff(_) => Left::StaysC,
    }
}

fn s(t: &str) -> String {
    t.to_string()
}

fn fact(label: &str, value: impl Into<String>, state: State) -> Row {
    Row::Fact {
        label: s(label),
        value: value.into(),
        state,
    }
}

fn keys(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, d)| (s(k), s(d))).collect()
}

/// `n piece`/`n pieces`.
fn pieces(n: usize) -> String {
    if n == 1 {
        "1 piece".into()
    } else {
        format!("{n} pieces")
    }
}

/// The five stations, each in `states`, the third's second label `count`.
fn stations(states: [StationState; 5], count: Option<String>) -> [Station; 5] {
    let labels = [
        ("check", "this computer"),
        ("read", "your C"),
        ("move", "the pieces"),
        ("real", "inputs"),
        ("write", "it out"),
    ];
    let mut i = 0;
    let mut out = states.map(|state| {
        let (a, b) = labels[i];
        i += 1;
        Station {
            label: [s(a), s(b)],
            state,
        }
    });
    if let Some(c) = count {
        out[2].label[1] = c;
    }
    out
}

/// The cells' counts: in Rust, needing the person, to go (in hand
/// included), staying C.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// In Rust and accepted.
    pub done: usize,
    /// Needing the person.
    pub needs: usize,
    /// Still to move (the piece in hand included).
    pub to_go: usize,
    /// Staying C.
    pub stay: usize,
}

impl Counts {
    fn of(cells: &[Cell]) -> Counts {
        let mut c = Counts::default();
        for cell in cells {
            match cell {
                Cell::Done => c.done += 1,
                Cell::NeedsYou => c.needs += 1,
                Cell::ToGo | Cell::InHand => c.to_go += 1,
                Cell::StaysC => c.stay += 1,
            }
        }
        c
    }

    /// `7 in Rust · 1 needs you · 11 to go`: a part that is zero is left
    /// out.
    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        if self.done > 0 {
            parts.push(format!("{} in Rust", self.done));
        }
        match self.needs {
            0 => {}
            1 => parts.push("1 needs you".into()),
            n => parts.push(format!("{n} need you")),
        }
        if self.to_go > 0 {
            parts.push(format!("{} to go", self.to_go));
        }
        match self.stay {
            0 => {}
            1 => parts.push("1 stays C".into()),
            n => parts.push(format!("{n} stay C")),
        }
        parts.join(" · ")
    }
}

/// A duration in the run's words, rounded to the minute: `about 1 h 10
/// min`.
fn about(secs: f64) -> String {
    App::plan_run_time_words(secs)
}

impl App {
    /// Open the start screen at `now` (the frame counts from here).
    pub fn start_open(&mut self, now: Instant) {
        self.start.up = true;
        self.start.opened = now;
        self.start.choice = 0;
        self.start.note = None;
        self.start.asked = false;
        self.start.moves = false;
        self.start.moment = moment::Moment::default();
        // Where a chain stopped is said once: opened again, the screen is
        // the state's.
        if self
            .start
            .chain
            .as_ref()
            .is_some_and(|c| c.failed.is_some())
        {
            self.start.chain = None;
        }
        // The keys are the screen's: never the chat's typing.
        if self.focus == Focus::Chat {
            self.focus = Focus::Files;
        }
    }

    /// Show the detail view (today's cockpit).
    pub fn start_close(&mut self) {
        self.start.up = false;
        self.start.note = None;
        self.start.asked = false;
        // How a re-check ended is said once; one still on is kept.
        if self
            .start
            .recheck
            .as_ref()
            .is_some_and(|r| r.line.is_some())
        {
            self.start.recheck = None;
        }
    }

    /// The screen's clock: the frame's, never before the last input's.
    fn start_clock(&self) -> Instant {
        self.frame_now.map_or(self.now, |f| f.max(self.now))
    }

    /// The motion rests at `t`: a minute without a key press, and no run
    /// on.
    fn start_resting(&self, t: Instant) -> bool {
        self.plan_run.is_none()
            && self.recheck_run.is_none()
            && !self.running
            && !self.start_chain_on()
            && t.saturating_duration_since(self.now.max(self.start.opened)) >= REST_AFTER
    }

    /// The animation's frame at `t`: counted every [`FRAME_EVERY`] from
    /// the opening; [`REST_FRAME`] once resting; 0 with motion off.
    pub fn start_frame(&self, t: Instant) -> u32 {
        if !self.start.motion {
            return 0;
        }
        if self.start_resting(t) {
            return REST_FRAME;
        }
        let ms = t.saturating_duration_since(self.start.opened).as_millis();
        u32::try_from(ms / FRAME_EVERY.as_millis()).unwrap_or(u32::MAX)
    }

    /// Something on the screen moves at `t`: it is up, motion is on and
    /// not resting, and the title still lights up or the last frame had
    /// something that moves.
    pub fn start_moving(&self, t: Instant) -> bool {
        self.start.up
            && self.start.motion
            && !self.start_resting(t)
            && (self.start_frame(t) < start::SHINE_FRAMES || self.start.moves)
    }

    /// What the pacer compares for the start screen at `t`: the frame while
    /// something moves, the minutes of the piece in hand while a run is
    /// on (its "Now" row counts them), and whether Space waits and whether a
    /// guard is up that refuses what it starts (the end of a command started
    /// elsewhere is seen by no change the loop reports).
    pub fn start_face(&self, t: Instant) -> (Option<u32>, Option<u64>, (bool, bool)) {
        if !self.start.up {
            return (None, None, (false, false));
        }
        let frame = self.start_moving(t).then(|| self.start_frame(t));
        let minutes = self
            .plan_run_peek()
            .and_then(|p| p.sent_at)
            .map(|at| t.saturating_duration_since(at).as_secs() / 60);
        (frame, minutes, (self.start_waits(), self.start_guarded()))
    }

    /// What a run would do now, by the one rule
    /// ([`harness_core::plan_run::plan_run`]), as [`App::plan_run_pieces`]
    /// reads it.
    pub(crate) fn start_run_plan(&self) -> RunPlan {
        let pieces: Vec<harness_core::plan_run::Piece> = self
            .snapshot
            .execution_order()
            .into_iter()
            .filter_map(|i| {
                let u = self.snapshot.units.get(i)?;
                let s = &self.files.units.get(i)?.state;
                Some(crate::files::run_piece(u, s))
            })
            .collect();
        harness_core::plan_run::plan_run(&pieces, None)
    }

    /// Which screen the state calls for.
    fn start_screen(&self) -> Screen {
        if self.plan_run.is_some() {
            return Screen::Running;
        }
        if self
            .start
            .chain
            .as_ref()
            .is_some_and(|c| c.failed.is_some())
        {
            return Screen::Stopped;
        }
        if self.start_chain_busy() {
            return Screen::Chain;
        }
        if self.in_project_view() {
            return self.start_project_screen();
        }
        if self.snapshot.units.is_empty() {
            // Which screen stays as last read while the project cannot be
            // read; the step it says is then to read it again.
            let last = self.next_step_as_read(true);
            return match last.as_ref().and_then(|a| a.action.as_ref()) {
                Some(Action::Act(super::Act::Scan)) => Screen::Begin,
                _ => Screen::Tool(self.next_step()),
            };
        }
        // How the program is run, before anything is checked or moved: its
        // whole-program check judges each piece too.
        if self.recheck_run.is_none() {
            if let Some(id) = self.start_run_unsaid() {
                return Screen::HowRun(id);
            }
        }
        // Pieces checked elsewhere: their check here first, before
        // what moves, what needs you, the Next step and the end.
        if let Some(screen) = self.start_recheck_screen() {
            return screen;
        }
        let recheck_due = self
            .files
            .units
            .iter()
            .any(|i| matches!(i.state, UnitState::RecheckDue(_)));
        if !recheck_due
            && self.snapshot.rust_program.still_there().is_some()
            && matches!(
                self.rust_program_row(),
                crate::rust_program::Row::Written | crate::rust_program::Row::Changed
            )
        {
            return Screen::End;
        }
        let plan = self.start_run_plan();
        if !plan.taken.is_empty() {
            return Screen::Before(plan);
        }
        if (self.snapshot.units.iter().zip(&self.files.units))
            .any(|(u, i)| u.is_piece() && !i.state.in_rust())
        {
            return Screen::NeedsYou(plan);
        }
        Screen::Tool(self.next_step())
    }

    /// A piece's state, by its id.
    fn start_state_of(&self, id: &str) -> Option<&UnitState> {
        let i = self.snapshot.units.iter().position(|u| u.unit.id == id)?;
        self.files.units.get(i).map(|i| &i.state)
    }

    /// Why a run leaves `id` out, in plain words, without the command
    /// [`Why::words`] appends.
    pub(crate) fn start_reason(&self, id: &str, why: &Why) -> String {
        match why {
            Why::Failing => "the judge said no at its last check".into(),
            Why::GreenWaits(_) => "a try passed and waits for your Accept".into(),
            Why::Waiting => "a try waits for your answer".into(),
            Why::Kept { .. } => {
                "its Rust is kept, not judged yet — press i on it: its card says what to do".into()
            }
            Why::NeedsAttention(_) => match self.start_state_of(id) {
                Some(UnitState::Attention(cause)) => format!("needs attention: {}", cause.short()),
                _ => why.words(id, None),
            },
            Why::CheckOff(_) if self.run_dialog_tool().is_some() => RUN_UNSAID.into(),
            other => other.words(id, None),
        }
    }

    /// The cells, one per piece in the plan's order, by what each is now
    /// and what `plan` would do with it; none for a unit that is no piece
    /// any more.
    fn start_cells(&self, plan: &RunPlan) -> Vec<Cell> {
        let run = self.plan_run.as_ref();
        let asks = self.run_dialog_tool().is_some();
        self.snapshot
            .execution_order()
            .into_iter()
            .filter_map(|i| {
                let u = self.snapshot.units.get(i).filter(|u| u.is_piece())?;
                let id = u.unit.id.as_str();
                let state = &self.files.units.get(i)?.state;
                if state.in_rust() {
                    return Some(Cell::Done);
                }
                if let Some(run) = run {
                    if run.piece() == Some(id) {
                        return Some(Cell::InHand);
                    }
                    if run.not_moved.iter().any(|(p, _)| p == id) {
                        return Some(Cell::NeedsYou);
                    }
                }
                if matches!(state, UnitState::Failing | UnitState::Attention(_)) {
                    return Some(Cell::NeedsYou);
                }
                Some(match plan.left_out.iter().find(|l| l.id == id) {
                    Some(l) => match left_kind(&l.why, asks) {
                        Left::NeedsYou => Cell::NeedsYou,
                        Left::StaysC => Cell::StaysC,
                        Left::Waits => Cell::ToGo,
                    },
                    None => Cell::ToGo,
                })
            })
            .collect()
    }

    /// The program's name for the title: the name it is (or will be)
    /// written as, else the tool's, else the project folder's.
    fn start_name(&self) -> Option<String> {
        self.write_defaults()
            .name
            .or_else(|| self.config.tool.clone())
            .or_else(|| {
                self.config
                    .target
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
    }

    /// What the start screen shows at `now`: a pure reading of the app's
    /// state (the run, the plan, the pieces, the chat, the records).
    pub fn start_model(&self, now: Instant) -> Start {
        let frame = self.start_frame(now);
        let screen = self.start_screen();
        let mut out = match &screen {
            Screen::Running => self.start_running(now),
            Screen::End => self.start_end(),
            Screen::Before(plan) => self.start_before(plan),
            Screen::NeedsYou(plan) => self.start_needs_you(plan),
            Screen::Begin => self.start_begin(),
            Screen::Chain => self.start_chain_model(now),
            Screen::Stopped => self.start_stopped(),
            Screen::GoOn(next) => self.start_go_on(next),
            Screen::Which(ids) => self.start_which(ids),
            Screen::HowBuilt(next) => self.start_how_built(next),
            Screen::HowRun(id) => self.start_how_run(id),
            Screen::OneThing(next) => self.start_one_thing(next),
            Screen::Tool(next) => self.start_tool(next.as_ref()),
            Screen::Recheck(due) => self.start_recheck(due),
            Screen::Rechecking => self.start_rechecking(),
        };
        // The one place that fills the row under the action.
        if let Some((by, words)) = self.start_note(&screen, now) {
            out.note = Some(words);
            out.said = by.answers();
        }
        out.answer = self.start_early_words();
        if self.unread().is_some() {
            self.start_say_unread(&mut out, screen.is_busy());
        }
        out.waits = out.action.is_some() && self.start_waits();
        out.frame = frame;
        out.motion = self.start.motion;
        out
    }

    /// What Space says of what is going, when it was pressed: by the state it
    /// is in now, never the one it was in then. A run that is stopping after
    /// the step in hand has a note of its own, which stands before this.
    fn start_asked(&self, screen: &Screen) -> Option<&'static str> {
        if !self.start.asked || !screen.is_busy() {
            return None;
        }
        Some(if self.run_stops() {
            STEP_BY_STEP_STOPS
        } else if self.run_stands() {
            STEP_BY_STEP_WAITS
        } else if self.plan_run_at_limit() {
            STEP_BY_STEP_PAUSED
        } else {
            STEP_BY_STEP_ON
        })
    }

    /// While the project cannot be read the screen stays as last read, and
    /// says so: where the action was, since Space then reads the project
    /// again and nothing else starts from here; on a screen of something
    /// already going, which has no action, as the first line of its body.
    fn start_say_unread(&self, out: &mut Start, busy: bool) {
        if busy {
            let value = "cannot be read: shown as last read. i says why, g reads again.";
            out.rows.insert(0, fact("Project", value, State::Attention));
            return;
        }
        let lead = super::unread::CANNOT_READ;
        let forms = [
            format!("{lead}: shown as last read. i says why, Space reads again."),
            format!("{lead}. i says why, Space reads again."),
            format!("{lead}: Space reads again."),
        ];
        // The marker and its two spaces before it.
        let room = usize::from(self.start_width()).saturating_sub(3);
        let whole = forms.iter().find(|t| t.chars().count() <= room);
        out.action = Some(whole.unwrap_or(&forms[2]).clone());
        // `i` says why first, then what it says at other times: its own
        // name, where the screen gives it one.
        if !out.keys.iter().any(|(k, _)| k == "i") {
            out.keys.insert(0, (s("i"), s("why")));
        }
    }

    /// "N of M": the pieces in Rust and accepted, of all the plan's.
    fn start_count(&self) -> (usize, usize) {
        let done = self
            .files
            .units
            .iter()
            .filter(|i| i.state.in_rust())
            .count();
        (done, self.snapshot.piece_count())
    }

    /// The real inputs' station once the program is past it: done only when
    /// their check counts as done ([`App::inputs_done_words`]).
    fn start_real_passed(&self) -> StationState {
        match self.snapshot.inputs.row() {
            crate::inputs::Row::Agree => StationState::Done,
            crate::inputs::Row::Differ | crate::inputs::Row::NoLink => StationState::Trouble,
            _ => StationState::Ahead,
        }
    }

    /// a. A plan run is on.
    fn start_running(&self, now: Instant) -> Start {
        let peek = self.plan_run_peek().unwrap_or_default();
        let plan = self.start_run_plan();
        let cells = self.start_cells(&plan);
        let (done, all) = self.start_count();
        let count = Some(format!("{done} of {all}"));
        use StationState::{Ahead, Done, Here};
        let (states, at) = match peek.finishing {
            // Past the real inputs: checked, or not a check that can run here.
            Some((super::Act::WriteProgram, _)) => {
                ([Done, Done, Done, self.start_real_passed(), Here], 4.0)
            }
            Some(_) => ([Done, Done, Done, Here, Ahead], 3.0),
            None => {
                let (ended, n) = self
                    .plan_run
                    .as_ref()
                    .map_or((0, 1), |r| (r.at, r.pieces.len().max(1)));
                (
                    [Done, Done, Here, Ahead, Ahead],
                    2.0 + ended as f32 / n as f32,
                )
            }
        };
        let mut rows = Vec::new();
        let (waits, stops) = (self.run_stands(), self.run_stops());
        if let Some(run) = self.plan_run.as_ref() {
            // Now: the piece and its step, and the time in it; while the run
            // waits for the project, that it does.
            let now_words = match (peek.finishing, run.piece()) {
                _ if stops => format!("the run {STOPS_WORDS}"),
                (None, Some(id)) if waits && self.piece_waits_for_project(id) => {
                    format!("{id} waits until the project can be read")
                }
                // Its pause is said below, whole.
                _ if waits && peek.paused => {
                    "the run waits for your usage limit's reset, and until the project can be read"
                        .into()
                }
                _ if waits => "the run waits until the project can be read".into(),
                (Some((_, words)), _) => s(words),
                _ if peek.rechecking => "the last re-check".into(),
                (None, Some(id)) if peek.accepting => format!("{id}: accepting it"),
                (None, Some(id)) => {
                    let step = peek.step.unwrap_or("its test program");
                    match peek.sent_at {
                        Some(at) => format!(
                            "{id}: {step} ({})",
                            about(now.saturating_duration_since(at).as_secs_f64())
                        ),
                        None => format!("{id}: {step}"),
                    }
                }
                (None, None) => String::new(),
            };
            if !now_words.is_empty() {
                rows.push(fact("Now", now_words, State::Plain));
            }
            // Last: the piece that ended last, and how.
            if let Some(id) = run.at.checked_sub(1).and_then(|i| run.pieces.get(i)) {
                let how = if run.accepted.contains(id) {
                    format!("{id} is in Rust and accepted")
                } else if let Some((_, why)) = run.not_moved.iter().rev().find(|(p, _)| p == id) {
                    format!("{id} was not moved: {why}")
                } else if run.green.contains(id) {
                    format!("{id} went green and waits for your Accept")
                } else {
                    format!("{id} is left for later: it moves last")
                };
                rows.push(fact("Last", how, State::Plain));
            }
            if let Some(t) = totals_words(&run.spent) {
                rows.push(fact("So far", t, State::Plain));
            }
            // To go: once two pieces have ended, the mean time of those
            // ended, times the pieces left.
            let ended = &run.pieces[..run.at.min(run.pieces.len())];
            let secs: Vec<f64> = ended
                .iter()
                .filter_map(|id| {
                    run.spent
                        .iter()
                        .rev()
                        .find(|(p, _)| p == id)
                        .map(|(_, s)| s.secs)
                })
                .collect();
            let left = run.pieces.len().saturating_sub(run.at);
            let paced = peek.finishing.is_none() && !waits;
            if ended.len() >= 2 && !secs.is_empty() && left > 0 && paced {
                let mean = secs.iter().sum::<f64>() / secs.len() as f64;
                rows.push(fact(
                    "To go",
                    format!("about {} at this pace", about(mean * left as f64)),
                    State::Plain,
                ));
            }
        }
        let counts = Counts::of(&cells);
        Start {
            name: self.start_name(),
            under: "to Rust".into(),
            stations: stations(states, count),
            at,
            mood: if peek.paused {
                Mood::Asleep
            } else if waits {
                Mood::Still
            } else {
                Mood::Walking
            },
            cells,
            cells_line: counts.line(),
            rows,
            action: None,
            note: None,
            answer: None,
            keys: keys(
                &[
                    (
                        "Esc",
                        if waits || self.plan_run_at_limit() {
                            "stop the run"
                        } else {
                            "stop after this step"
                        },
                    ),
                    ("d", "watch every step"),
                    ("q", "quit"),
                ][usize::from(self.run_ends())..],
            ),
            frame: 0,
            motion: true,
            waits: false,
            said: false,
        }
    }

    /// What the activity line says now: the running command, else the
    /// chat's heartbeat, else why a command waits on the chat.
    fn start_activity(&self, now: Instant) -> Option<String> {
        if self.running {
            if let Some(run) = &self.run {
                return Some(format!("{}: {}", run.narrator.label, run.narrator.step()));
            }
        }
        crate::view::chat_heartbeat(self).or_else(|| self.chat_waits_why(now).map(str::to_string))
    }

    /// b. No run on, and the program is finished and written.
    fn start_end(&self) -> Start {
        let plan = self.start_run_plan();
        let cells = self.start_cells(&plan);
        let (done, all) = self.start_count();
        // Written, whatever the real inputs came to.
        let mut states = [StationState::Done; 5];
        states[3] = self.start_real_passed();
        let mut st = stations(states, Some(format!("{done} of {all}")));
        st[2].label[0] = "moved".into();
        st[4].label = ["written".into(), String::new()];
        let mut rows = vec![
            Row::Heading("Done".into()),
            fact(
                "Pieces",
                format!("{done} of {all}, each checked against your C"),
                State::Good,
            ),
        ];
        if let Some(words) = self.inputs_done_words() {
            rows.push(fact("Real inputs", words, State::Good));
        }
        // What holds a write back, beside "Done": the person wrote it all the
        // same.
        for held in self.snapshot.held_back() {
            use harness_core::status::HeldBack;
            rows.push(match held {
                HeldBack::NothingCompared(nothing) => {
                    fact("Real inputs", nothing, State::Attention)
                }
                HeldBack::OwnTests(found) => fact("Own tests", found, State::Attention),
            });
        }
        if let Some(t) = self
            .plan_report
            .as_ref()
            .and_then(|r| totals_words(&r.spent()))
        {
            rows.push(fact("Took", t, State::Plain));
        }
        if let Some(r) = self.snapshot.rust_program.still_there() {
            rows.push(fact(
                start::WRITTEN_TO,
                format!(
                    "{}: build it there with {}",
                    self.shown_path(std::path::Path::new(&r.to), usize::MAX),
                    crate::rust_program::BUILD_THERE
                ),
                State::Plain,
            ));
        }
        // What the checks do not show.
        rows.push(fact("Not proved", NOT_PROVED, State::Dim));
        rows.push(Row::More(NOT_PROVED_MORE.into()));
        // An action only when the cockpit's own Next step has one (writing
        // it again after a change, the differences on real inputs to read),
        // in its words.
        let action = self
            .next_step()
            .filter(crate::next::Advice::has_step)
            .map(|a| format!("{}{}", a.line(), crate::next::SPACE_SUFFIX));
        Start {
            name: self.start_name(),
            under: "is in Rust ✓".into(),
            stations: st,
            at: 4.0,
            mood: match self.snapshot.held_back().is_empty() {
                true => Mood::Glad,
                false => Mood::Still,
            },
            cells,
            cells_line: format!("{done} of {all} pieces in Rust"),
            rows,
            action,
            note: None,
            answer: None,
            keys: keys(&[
                ("d", "every piece and its checks"),
                ("?", "help"),
                ("q", "quit"),
            ]),
            frame: 0,
            motion: true,
            waits: false,
            said: false,
        }
    }

    /// The chat has a trouble whose dialog says how to fix it.
    fn start_chat_fix(&self) -> bool {
        self.chat_on && self.chat.problem.is_some()
    }

    /// c. No run on, a plan, and a run would take at least one piece.
    fn start_before(&self, plan: &RunPlan) -> Start {
        let cells = self.start_cells(plan);
        let (done, all) = self.start_count();
        let files: std::collections::BTreeSet<&str> = self
            .snapshot
            .units
            .iter()
            .flat_map(|u| u.unit.files.iter().map(String::as_str))
            .collect();
        let mut rows = vec![
            Row::Heading(
                if done > 0 {
                    "Go on"
                } else {
                    "Before you start"
                }
                .into(),
            ),
            fact(
                "Your C",
                format!(
                    "{} file{}, cut into {}",
                    files.len(),
                    if files.len() == 1 { "" } else { "s" },
                    pieces(all)
                ),
                State::Plain,
            ),
        ];
        // Moves: how many the run takes, the one holding main named last.
        let start_taken = plan
            .taken
            .iter()
            .any(|t| matches!(t.step, Step::Start { .. }));
        let others = plan.taken.len() - usize::from(start_taken);
        let moves = match (others, start_taken) {
            (0, true) => "the one that holds main".to_string(),
            (n, true) => format!("{}, then the one that holds main, last", pieces(n)),
            (n, false) => pieces(n),
        };
        rows.push(fact("Moves", moves, State::Plain));
        // What Space starts, exactly where it starts it: not while the
        // project cannot be read, when Space reads it again.
        let cannot = self.chat_unavailable();
        if cannot.is_none() && self.unread().is_none() {
            rows.push(fact("The run", RUN_ACCEPTS, State::Plain));
            rows.push(Row::More(RUN_STOPS_ON.into()));
        }
        let asks = self.run_dialog_tool().is_some();
        let stays: Vec<_> = plan
            .left_out
            .iter()
            .filter(|l| left_kind(&l.why, asks) != Left::NeedsYou)
            .collect();
        if let Some(first) = stays.first() {
            rows.push(fact("Stays as C", pieces(stays.len()), State::Plain));
            rows.push(Row::More(format!(
                "{}: {}",
                first.id,
                self.start_reason(&first.id, &first.why)
            )));
        }
        // A piece that only waits for its check on this computer is not
        // the person's: that check is offered first, on its own screen.
        let mut needs: Vec<_> = plan
            .left_out
            .iter()
            .filter(|l| {
                left_kind(&l.why, asks) == Left::NeedsYou && !self.start_only_recheck(&l.id)
            })
            .collect();
        // The one that waits for the person's word stands first, never behind
        // "and N more": last in the plan's order, it holds `main`.
        needs.sort_by_key(|l| !matches!(l.why, Why::CheckOff(_)));
        for (i, l) in needs.iter().take(NEEDS_YOU_FIRST).enumerate() {
            rows.push(fact(
                if i == 0 { "Needs you first" } else { "" },
                format!("{}: {}", l.id, self.start_reason(&l.id, &l.why)),
                State::Attention,
            ));
        }
        if needs.len() > NEEDS_YOU_FIRST {
            rows.push(Row::More(format!(
                "and {} more: i shows them",
                needs.len() - NEEDS_YOU_FIRST
            )));
        }
        // Who writes: Claude Code's chat, or why it cannot. No tick: whether
        // its sign-in works, nothing here has checked.
        match &cannot {
            None => {
                rows.push(fact(
                    "Who writes",
                    format!("Claude Code, with {}", self.chat.sign_in),
                    State::Plain,
                ));
                rows.push(Row::More(SIGN_IN_CHECKED.into()));
            }
            Some(_) if !self.chat_on => {
                // The cockpit's own words, its way out on the line under.
                let words = crate::app::faster::CHAT_OFF_WAY;
                let (what, way) = words.split_once(" — ").unwrap_or((words, ""));
                rows.push(fact("Who writes", what, State::Attention));
                if !way.is_empty() {
                    rows.push(Row::More(way.into()));
                }
            }
            Some(why) => {
                let (what, way) = match (&self.chat.problem, self.chat_helper_missing()) {
                    // The way out is its dialog, which Space opens.
                    (Some(p), _) => (p.title().to_string(), None),
                    (None, Some((what, way))) => (what.to_string(), Some(way)),
                    (None, None) => (why.clone(), None),
                };
                rows.push(fact("Who writes", what, State::Attention));
                rows.extend(way.map(|way| Row::More(way.into())));
            }
        }
        // Written to: only when the run would write it.
        let taken: Vec<String> = plan.taken.iter().map(|t| t.id.clone()).collect();
        if let Consent::Named { folder, .. } = self.plan_run_consent(&taken) {
            rows.push(fact(
                start::WRITTEN_TO,
                format!(
                    "{} (its own folder; your C stays as it is)",
                    self.shown_path(&folder, usize::MAX)
                ),
                State::Plain,
            ));
        }
        let measured = self.start_measured();
        let not_yet = matches!(
            measured,
            Row::Fact {
                state: State::Dim,
                ..
            }
        );
        rows.push(measured);
        if not_yet {
            rows.extend(self.start_repairs_words().into_iter().map(Row::More));
        }
        let action = if self.start_chat_fix() {
            Some(FIX_ACTION.to_string())
        } else {
            cannot.is_none().then(|| {
                if done > 0 {
                    "press Space to go on with the run".to_string()
                } else {
                    "press Space to start the run".to_string()
                }
            })
        };
        Start {
            name: self.start_name(),
            under: "to Rust".into(),
            stations: stations(
                [
                    StationState::Done,
                    StationState::Done,
                    StationState::Here,
                    StationState::Ahead,
                    StationState::Ahead,
                ],
                Some(format!("{done} of {all}")),
            ),
            at: 2.0 + done as f32 / all.max(1) as f32,
            mood: Mood::Still,
            cells_line: if cells.iter().all(|c| *c == Cell::ToGo) {
                format!("{}, in the plan's order", pieces(cells.len()))
            } else {
                Counts::of(&cells).line()
            },
            cells,
            rows,
            action,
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

    /// How often a model is asked, at most: a try, then the repairs the
    /// project's settings allow, as "Run the plan?" says them. A piece whose
    /// test program is there already is asked for no other, nor is the one
    /// that holds the program's start.
    fn start_repairs_words(&self) -> Vec<String> {
        let driver = self.driver_repairs;
        let rust = self.migrate_turns.saturating_sub(1);
        let writes = "A model writes the Rust, and test programs where needed";
        if driver == rust {
            vec![format!(
                "{writes}: one try each, and {}.",
                up_to_repairs(rust)
            )]
        } else {
            vec![
                format!("{writes}."),
                format!(
                    "One try each, and {} for a test program, {} for the Rust.",
                    up_to_repairs(driver),
                    and_for_rust(rust)
                ),
            ]
        }
    }

    /// "Time, cost": from this tool's last plan run record when it holds
    /// pieces that were accepted, else not measured yet.
    fn start_measured(&self) -> Row {
        let accepted: Vec<&super::plan_report::Piece> = self
            .plan_report
            .as_ref()
            .map(|r| {
                r.pieces
                    .iter()
                    .filter(|p| {
                        p.outcome == super::plan_report::Outcome::Accepted
                            && p.secs.is_some_and(f64::is_finite)
                    })
                    .collect()
            })
            .unwrap_or_default();
        if accepted.is_empty() {
            return fact(
                "Time, cost",
                "not measured yet: the first pieces will tell",
                State::Dim,
            );
        }
        let n = accepted.len() as f64;
        let secs = accepted.iter().filter_map(|p| p.secs).sum::<f64>() / n;
        let usd: Vec<f64> = accepted
            .iter()
            .filter_map(|p| p.usd.filter(|d| d.is_finite()))
            .collect();
        let cost = if usd.is_empty() {
            String::new()
        } else {
            format!(" and ${:.2}", usd.iter().sum::<f64>() / usd.len() as f64)
        };
        fact(
            "Time, cost",
            format!(
                "about {}{cost} a piece so far ({} measured)",
                about(secs),
                accepted.len()
            ),
            State::Plain,
        )
    }

    /// d. No run on, pieces left, and a run would take none.
    fn start_needs_you(&self, plan: &RunPlan) -> Start {
        let cells = self.start_cells(plan);
        let (done, all) = self.start_count();
        let asks = self.run_dialog_tool().is_some();
        let mut listed: Vec<(&str, String, State)> = Vec::new();
        for l in &plan.left_out {
            let (words, state) = match (left_kind(&l.why, asks), &l.why) {
                (Left::NeedsYou, why) => (self.start_reason(&l.id, why), State::Attention),
                (Left::Waits, Why::MovesLast(still)) => (
                    format!("waits for {}", harness_core::plan_run::named(still)),
                    State::Dim,
                ),
                (_, why) => (self.start_reason(&l.id, why), State::Dim),
            };
            listed.push((l.id.as_str(), words, state));
        }
        // The pieces that need the person first; before them, a piece that
        // failed the re-check this screen started, with why.
        listed.sort_by_key(|(_, _, st)| *st != State::Attention);
        let failed = self.start_recheck_failed();
        for (id, words) in failed.iter().rev() {
            listed.retain(|(l, _, _)| l != id);
            listed.insert(0, (id.as_str(), words.clone(), State::Attention));
        }
        let mut rows = vec![Row::Heading("Needs you".into())];
        for (id, words, state) in listed.iter().take(NEEDS_YOU_LISTED) {
            rows.push(fact(id, words.clone(), *state));
        }
        if listed.len() > NEEDS_YOU_LISTED {
            rows.push(Row::More(format!(
                "and {} more: i shows them",
                listed.len() - NEEDS_YOU_LISTED
            )));
        }
        let first = listed.first().map(|(id, _, _)| id.to_string());
        Start {
            name: self.start_name(),
            under: format!("{done} of {all} in Rust"),
            stations: stations(
                [
                    StationState::Done,
                    StationState::Done,
                    StationState::Trouble,
                    StationState::Ahead,
                    StationState::Ahead,
                ],
                Some(format!("{done} of {all}")),
            ),
            at: 2.0 + done as f32 / all.max(1) as f32,
            mood: Mood::Still,
            cells_line: Counts::of(&cells).line(),
            cells,
            rows,
            action: first.map(|id| format!("press Space to open {id}")),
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

    /// e. Anything else: the begin screen, Space shows every step.
    fn start_begin(&self) -> Start {
        let mut rows = vec![fact(
            "Project",
            self.shown_path(&self.config.target, usize::MAX),
            State::Plain,
        )];
        rows.push(Row::Gap);
        rows.extend([
            Row::Text(BEGIN_FIRST.into()),
            Row::Step {
                n: 1,
                name: "Check this computer".into(),
                what: "a C compiler, cargo, a sandbox".into(),
            },
            Row::Step {
                n: 2,
                name: "Read your C".into(),
                what: "what it builds, cut into pieces".into(),
            },
            Row::Text("Then you see what moving it takes, and you decide.".into()),
        ]);
        Start {
            name: None,
            under: BEGIN_UNDER.into(),
            stations: stations(
                [
                    StationState::Here,
                    StationState::Ahead,
                    StationState::Ahead,
                    StationState::Ahead,
                    StationState::Ahead,
                ],
                None,
            ),
            at: 0.0,
            mood: Mood::Still,
            cells: Vec::new(),
            cells_line: String::new(),
            rows,
            action: Some(BEGIN_ACTION.into()),
            note: None,
            answer: None,
            keys: keys(&[("d", "every step, by hand"), ("?", "help"), ("q", "quit")]),
            frame: 0,
            motion: true,
            waits: false,
            said: false,
        }
    }

    /// The pieces' card: every piece, in the plan's order, with what a run
    /// would do with it and, for a piece it leaves, why.
    pub(crate) fn start_pieces_card(&self) -> Vec<String> {
        if self.snapshot.units.is_empty() {
            return vec!["It is not cut into pieces yet.".into()];
        }
        let plan = self.start_run_plan();
        let mut lines = vec!["What a run would do with each piece, in the plan's order:".into()];
        for i in self.snapshot.execution_order() {
            let (Some(u), Some(info)) = (self.snapshot.units.get(i), self.files.units.get(i))
            else {
                continue;
            };
            let id = u.unit.id.as_str();
            let what = if info.state.in_rust() {
                "in Rust and accepted".to_string()
            } else if let Some(t) = plan.taken.iter().find(|t| t.id == id) {
                match t.step {
                    Step::TestProgram { .. } => {
                        "a run makes its test program, then its Rust".into()
                    }
                    Step::Measure { .. } => {
                        "a run measures its test program again, then makes its Rust".into()
                    }
                    Step::Rust { .. } => "a run makes its Rust".into(),
                    Step::Start { .. } => {
                        "a run makes its Rust, last: it holds the program's start".into()
                    }
                }
            } else if let Some(l) =
                (plan.left_out.iter().chain(&plan.no_pieces)).find(|l| l.id == id)
            {
                format!("left as it is: {}", self.start_reason(id, &l.why))
            } else {
                info.state.word()
            };
            lines.push(format!("{id} — {what}"));
        }
        lines
    }

    /// A key while the start screen is up and nothing is open over it.
    pub(crate) fn start_key(&mut self, key: KeyEvent, ctrl_c: bool, plain: bool) -> Command {
        if plain && !ctrl_c && key.code == KeyCode::Char(' ') {
            return self.start_space();
        }
        // One that an early Space's answer hid until now is there to be read.
        self.start_notes_seen(self.start.moment.hid());
        if ctrl_c {
            return self.quit();
        }
        if !plain {
            return Command::None;
        }
        match key.code {
            // While the project cannot be read: read it again.
            KeyCode::Char('g') if self.unread().is_some() => return Command::Reload,
            KeyCode::Char('d') => self.start_close(),
            KeyCode::Char('q') | KeyCode::Char('Q') => return self.quit(),
            KeyCode::Char('?') | KeyCode::F(1) => self.mode = Mode::Help { scroll: 0 },
            KeyCode::Char('L') => self.open_log(),
            KeyCode::Char('i') => {
                // While the project cannot be read, why comes first.
                let mut lines = self.unread_part().unwrap_or_default();
                lines.extend(self.start_pieces_card());
                self.mode = Mode::Explain {
                    title: PIECES_TITLE.into(),
                    lines,
                    scroll: 0,
                    back: None,
                }
            }
            // Esc as in the detail view: a run stops after the step in hand.
            KeyCode::Esc if self.plan_run.is_some() || self.recheck_run.is_some() => {
                return self.normal_key(key, false, true);
            }
            // The begin chain too.
            KeyCode::Esc if self.start_chain_on() => self.start_chain_esc(),
            KeyCode::Up | KeyCode::Down => {
                let n = self
                    .start_model(self.start_clock())
                    .rows
                    .iter()
                    .filter(|r| matches!(r, Row::Choice { .. }))
                    .count();
                if n > 0 {
                    self.start.choice = if key.code == KeyCode::Up {
                        self.start.choice.saturating_sub(1)
                    } else {
                        (self.start.choice + 1).min(n - 1)
                    };
                }
            }
            _ => {}
        }
        Command::None
    }

    /// A key, or a click on the action: what was said of the ones before goes.
    /// A note that came by itself stays when it was not to be read (`hidden`).
    fn start_notes_seen(&mut self, hidden: bool) {
        if !(hidden && self.start.came) {
            self.start.note = None;
            self.start.came = false;
        }
        self.start.asked = false;
        self.start_recheck_seen();
    }

    /// Space, or a click on the action: the action shown, if any. Never
    /// silent: when nothing happens, the note says why and the way out
    /// (what the detail view would have said in its notice line, which is
    /// not on this screen). One that comes a moment after what it does changed
    /// by itself does nothing ([`moment`]), and one that is refused begins
    /// nothing.
    pub(crate) fn start_space(&mut self) -> Command {
        let early = self.start_too_early();
        self.start_notes_seen(early);
        if early {
            return Command::None;
        }
        if let Some(refused) = self.start_refused() {
            match refused.by {
                moment::Refusal::AtWork => self.start.asked = true,
                _ => self.start.note = Some(refused.words),
            }
            return Command::None;
        }
        let before = self.notice.clone();
        let command = self.start_space_inner();
        let nothing = command == Command::None
            && self.start.up
            && matches!(self.mode, Mode::Normal)
            && self.start.note.is_none();
        if nothing && self.notice != before {
            self.start.note = self.notice.as_ref().map(|n| n.text.clone());
        }
        command
    }

    /// Why a run cannot ask the chat, when the chat's own dialog is no way out:
    /// the way the "Who writes" row says, in one line.
    fn start_chat_words(&self) -> Option<String> {
        let why = self.chat_unavailable()?;
        let way = if self.chat_on {
            self.chat_helper_missing()
                .map_or(why, |(what, way)| format!("{what}: {way}"))
        } else {
            crate::app::faster::CHAT_OFF_WAY.to_string()
        };
        let mut way = format!("{way}, or press d to go step by step");
        if let Some(c) = way.get_mut(..1) {
            c.make_ascii_uppercase();
        }
        Some(way)
    }

    /// What Space says on the finished screen when no step is left.
    fn start_end_words(&self) -> String {
        let held = self.snapshot.held_back();
        if held.is_empty() {
            return "Nothing is left to do: the program is in Rust and written — d shows every \
                    piece and its checks"
                .into();
        }
        format!(
            "The program is in Rust and written, but {} — d shows every piece and its checks",
            crate::own_tests::reasons(&held)
        )
    }

    /// [`App::start_space`]'s work, screen by screen, once nothing refuses it.
    fn start_space_inner(&mut self) -> Command {
        // While the project cannot be read, Space reads it again and
        // nothing else starts from here.
        if self.unread().is_some() {
            return Command::Reload;
        }
        match self.start_screen() {
            // Refused: it is at work.
            Screen::Running | Screen::Rechecking | Screen::Chain => Command::None,
            Screen::Recheck(due) => self.start_recheck_run(&due),
            Screen::Before(_) if self.start_chat_fix() => {
                self.open_dialog(Purpose::Connection);
                Command::None
            }
            Screen::Before(_) => self.start_run(),
            Screen::NeedsYou(plan) => {
                let first = self.start_opens(&plan);
                self.start_close();
                if let Some(id) = first {
                    self.focus = Focus::Files;
                    self.jump(Selection::Unit(id));
                }
                Command::None
            }
            Screen::End => {
                match self.next_step().map(|next| self.space_step(&next)) {
                    Some(super::SpaceStep::Item(it)) => self.choose(&it),
                    // A step on another row: the tool row's Space goes there.
                    _ => {
                        self.start_close();
                        self.focus = Focus::Files;
                        self.select(Selection::Project);
                        self.space()
                    }
                }
            }
            Screen::Stopped => {
                self.open_log();
                Command::None
            }
            // From the check-up on a project not read yet; from where the
            // project stands otherwise.
            Screen::Begin => {
                self.start_chain_begin(true, None);
                Command::None
            }
            Screen::GoOn(_) => {
                self.start_chain_begin(false, None);
                Command::None
            }
            // Never empty (the screen is shown only with a program to
            // take); the choice is held inside the list.
            Screen::Which(ids) => match ids
                .get(self.start.choice.min(ids.len().saturating_sub(1)))
                .cloned()
            {
                Some(id) => self.start_take(id),
                None => Command::None,
            },
            Screen::HowBuilt(_) => {
                // The chain goes on once the dialog has mapped. While a command
                // runs it waits for that, and the box stays closed.
                self.start_chain_begin(false, None);
                match self.running {
                    true => Command::None,
                    false => self.open_build_step(),
                }
            }
            Screen::HowRun(id) => {
                // Its Enter accepts the program again: the chain shows that
                // at work, and where it stopped if it fails.
                self.start_chain_begin(false, None);
                let command = self.open_run_with(&id);
                self.start_opened_nothing();
                command
            }
            Screen::OneThing(next) => {
                self.start_close();
                if let Some(at) = next.at {
                    self.focus = Focus::Files;
                    self.jump(at);
                }
                Command::None
            }
            Screen::Tool(_) => self.start_tool_space(),
        }
    }

    /// The piece Space opens on "Needs you": the first that failed its check
    /// here, else the first that needs the person, else the first left out.
    fn start_opens(&self, plan: &RunPlan) -> Option<String> {
        let failed = self.start_recheck_failed().into_iter().next();
        let asks = self.run_dialog_tool().is_some();
        failed.map(|(id, _)| id).or_else(|| {
            plan.left_out
                .iter()
                .find(|l| left_kind(&l.why, asks) == Left::NeedsYou)
                .or(plan.left_out.first())
                .map(|l| l.id.clone())
        })
    }

    /// Start the plan run exactly as `y` in "Run the plan?" does: the tool
    /// row's item (its guards were asked before, [`App::start_space`]), its
    /// dialog's own guards, then the dialog closed with Run — so the same checks
    /// run, the run accepts each green piece, and the folder it may write to is
    /// the one its dialog's words name (here on the screen). A guard's refusal
    /// is the note, and nothing starts.
    fn start_run(&mut self) -> Command {
        let before = self.notice.clone();
        let mut it = menu::item(super::plan_run::ITEM, Action::RunPlan, None);
        it.model = true;
        let mut command = self.choose(&it);
        if matches!(&self.mode, Mode::Dialog(c) if matches!(c.purpose, Purpose::RunPlan(_))) {
            if let Mode::Dialog(confirm) = std::mem::replace(&mut self.mode, Mode::Normal) {
                command = self.close_dialog(*confirm, Choice::Run);
            }
        }
        if self.plan_run.is_none() && self.notice != before {
            self.start.note = self.notice.as_ref().map(|n| n.text.clone());
        }
        command
    }
}

/// Draw the start screen over the whole of `area` (no panes, no bars) and
/// record its one clickable region: the action's line, which does what
/// Space does.
pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let t = app.start_clock();
    app.start_drawn(t);
    let model = app.start_model(t);
    app.start.moves = model.action.is_some()
        || model.cells.contains(&Cell::InHand)
        || model.mood == Mood::Walking;
    let buf = frame.buffer_mut();
    start::draw(&model, area, buf);
    if model.action.is_none() {
        return;
    }
    // The action's line: the row whose first mark is the action's `▶`.
    for y in area.top()..area.bottom() {
        let Some(x) = (area.left()..area.right()).find(|x| buf[(*x, y)].symbol() == "▶") else {
            continue;
        };
        let end = (x..area.right())
            .rev()
            .find(|x| !buf[(*x, y)].symbol().trim().is_empty())
            .unwrap_or(x);
        app.hits
            .push((Rect::new(x, y, end - x + 1, 1), super::Hit::Next));
        break;
    }
}
