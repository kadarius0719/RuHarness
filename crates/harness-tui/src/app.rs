//! The cockpit's state and key handling (docs/COCKPIT-WRAPPER-DESIGN.md;
//! the engine of docs/TUI-DESIGN.md §2–§4 holds).
//!
//! One navigator — a tree of the target's C files and units, keyed by
//! [`Selection`] — one View showing the selection, and an always-visible
//! activity panel. [`App::on_key`] never performs an act: it returns a
//! [`Command`] for the event loop, and every act, quit and cancel goes
//! through an ARMED dialog ([`crate::dialog`]) that shows its exact argv —
//! there is no automatic spawn. The ledger is read on the loader thread
//! (the preflight first): after a spawned command is reaped, on `g`, and on
//! the 2 s tick while a command runs or a hand-off is outstanding.
//!
//! The chat (docs/CHAT-PANE-DESIGN.md) is a third pane: its requests are
//! the cockpit's own acts, confirmed in the same armed dialog ([`asks`]).

pub mod accept;
mod adopt_offer;
pub mod asks;
pub mod both_programs_acts;
pub mod budget_acts;
pub mod checkup;
mod connect;
pub mod faster;
pub mod features_edit;
pub mod fix;
pub mod inputs_acts;
pub mod plan_report;
pub mod plan_run;
mod project_view;
pub mod propose;
pub mod recheck_run;
pub mod revision;
pub mod rust_program_acts;
pub mod setup;
pub mod speed_acts;
pub mod start_view;
pub mod typed_ask;
pub mod unread;

pub use project_view::{
    OpenNow, ProjectState, ACCEPT_AS_IT_BUILDS, AS_IT_BUILDS, AS_IT_BUILDS_WRITES, PICK_PROGRAM,
};

use crate::chat::{self, Chat};
use crate::dialog::{Choice, Dialog, Kind, Outcome};
use crate::events::{Event, EVENTS_SCHEMA, EVENTS_SCHEMA_VERSION};
use crate::featmap;
use crate::files::{self, FileState, Files, TreeWalk, UnitState};
use crate::handedit;
use crate::highlight::{Highlighter, Lang, Pieces};
use crate::load::Read;
use crate::menu::{self, Action, Item};
use crate::model::{AttemptView, AuthorshipView, ProvenanceView, Snapshot, UnitView};
use crate::narrate::{Ending, Narrator};
use crate::pairs::{CSide, FunctionPair, RustNote, SourceSpan};
use crate::runlog::{self, RunLog};
use crate::spawn::ChildMsg;
use crate::tree::{self, Expansion, Row, Selection};
use harness_core::attempts::{AttemptRecord, HUMAN_KIND};
use harness_core::ledger::{Holder, Ledger};
use harness_core::verdict::Verdict;
use ratatui::crossterm::event::{
    Event as TermEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::{Duration, Instant};

/// The hand-off provider (a profile name or an adapter kind): its answers
/// are written by whoever answers the request file.
pub const EXTERNAL_PROVIDER: &str = "external";

/// A dialog's warning when its act runs without the sandbox: always in the
/// dialog itself, never only on its card.
pub const UNSANDBOXED_WORDS: &str = "--allow-unsandboxed: runs code WITHOUT the sandbox.";
/// Longest steer note accepted (the CLI's limit).
pub const MAX_NOTE_BYTES: usize = 2000;
/// Longest hand-edit note accepted (the CLI's limit).
pub const MAX_EDIT_NOTE_BYTES: usize = 400;
/// Run-panel lines kept.
const MAX_RUN_LINES: usize = 2000;
/// The details' scroll that opens them on the last command's heading,
/// once the drawing knows where it is (the set-up chain stopped there).
pub const DETAILS_AT_LAST_HEADING: usize = usize::MAX / 4;
/// A notice clears on the next key or after this long.
pub const NOTICE_TTL: Duration = Duration::from_secs(8);
/// Largest file the View shows as C source; the rest is cut with a note.
pub const MAX_SOURCE_VIEW_BYTES: u64 = 1024 * 1024;
/// Two presses on the same row within this long are a double click
/// (docs/COCKPIT-WRAPPER-DESIGN.md §7), timed by the cockpit.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How recent a mouse event keeps the mouse "in use" ([`App::mouse_busy`]).
pub const MOUSE_BUSY: Duration = Duration::from_millis(500);

/// What a drag (a press and a release two cells apart, not on what it
/// pressed) shows:
/// selecting text belongs to the terminal (§7). Terminal.app has no key
/// that lets a drag through; ⌘R turns its mouse reporting off (review
/// USE-B-16).
pub const DRAG_HINT: &str = "To select text, hold Shift (most terminals) or Option (iTerm2); in \
                             Terminal, ⌘R — or turn the mouse off: m in Help (?)";

/// How long input read now may have waited in the queue (§7: double clicks
/// are timed by the cockpit; review PROC-B-5). The event loop reports each
/// poll: one that found nothing saw the queue empty when it returned; one
/// that returned an event saw it empty when it began only if a zero-time
/// poll just before proved it (a poll that merely took a while may have
/// been slow itself — review N2-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueClock {
    empty_at: Instant,
}

impl QueueClock {
    /// The queue empty at `now`.
    pub fn new(now: Instant) -> QueueClock {
        QueueClock { empty_at: now }
    }

    /// A poll began at `began` — the queue proved `empty` then, or not —
    /// and returned `ready` at `now`. An event that came during the wait
    /// is charged the wait (at most the poll's timeout: a double click's
    /// window is stricter by up to that, the settle never looser).
    pub fn polled(&mut self, began: Instant, empty: bool, ready: bool, now: Instant) {
        if !ready {
            self.empty_at = now;
        } else if empty {
            self.empty_at = began;
        }
    }

    /// How long an event read at `now` may have waited in the queue.
    pub fn late(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.empty_at)
    }
}

/// Wide or stacked pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    /// Side by side when the View is wide enough, stacked below.
    Auto,
    /// Always side by side.
    Split,
    /// Always stacked (C, then Rust, per pair).
    Stacked,
}

/// How the cockpit was started.
#[derive(Debug, Clone)]
pub struct Config {
    /// The target root (canonical), passed to every spawn as `--target=`.
    pub target: PathBuf,
    /// The `harness` binary every act spawns; `None` = read-only.
    pub harness: Option<PathBuf>,
    /// Pass `--allow-unsandboxed` to acts that run code.
    pub allow_unsandboxed: bool,
    /// Pair layout.
    pub layout: LayoutMode,
    /// The provider profiles a model act may use (`--provider`, repeatable;
    /// default `external` only). Modify passes the first; Retry runs only
    /// for a record whose provider is listed. The target's `harness.toml`
    /// never chooses the provider (docs/COCKPIT-WRAPPER-DESIGN.md §4.3).
    pub providers: Vec<String>,
    /// The mapped tool opened (`--tool`, or the project's only tool), passed
    /// to every spawn as `--tool=` after `--target=`; `None` for a
    /// folder-form target (docs/PROJECT-MAP-DESIGN.md §3.7).
    pub tool: Option<String>,
}

impl Config {
    /// The target's ledger: `migration/`, or the tool's
    /// `migration/tools/<id>/`.
    pub fn ledger(&self) -> Ledger {
        match &self.tool {
            None => Ledger::new(&self.target),
            Some(id) => Ledger::at(
                &self.target,
                harness_core::config::tool_dir(&self.target, id),
            ),
        }
    }

    /// The target's `harness.toml`: the root's, or the tool's.
    pub fn config_file(&self) -> PathBuf {
        match &self.tool {
            None => self.target.join(harness_core::config::CONFIG_FILE),
            Some(id) => harness_core::config::tool_dir(&self.target, id)
                .join(harness_core::config::CONFIG_FILE),
        }
    }

    /// The target's parsed `harness.toml`.
    pub fn target_config(&self) -> Result<harness_core::TargetConfig, harness_core::Error> {
        harness_core::TargetConfig::load_file(&self.config_file(), &self.target)
    }
}

/// The focused pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The file tree.
    Files,
    /// The View.
    View,
    /// The chat.
    Chat,
}

/// An act: every write is a spawned `harness --json …`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// `scan`: rewrites the facts.
    Scan,
    /// `plan`: reconciles the plan.
    Plan,
    /// `detect`: rewrites the observer findings.
    Detect,
    /// `verify <unit>`: Re-check with the judge.
    Verify,
    /// `verify --behind`: Re-check, one after the other, every piece in
    /// Rust not yet checked on the program as it stands.
    RecheckBehind,
    /// `gen-driver <unit> --measure-again`: the test program a piece in Rust
    /// was accepted by, measured again where it lives; no model asked.
    MeasureTestProgram,
    /// `a`: promote a green attempt.
    Accept,
    /// `m`: a steer attempt seeded from an attempt.
    Modify,
    /// `e`: a labelled hand edit.
    HandEdit,
    /// `r`: the attempt's own run shape, `--retry`.
    Retry,
    /// `R`: the stored argv of the run that ended awaiting.
    Resume,
    /// The chat's Migrate: a fresh attempt labelled `requester: chat`
    /// (docs/CHAT-PANE-DESIGN.md §3.1).
    Migrate,
    /// The chat's Make the test program: `gen-driver <unit>
    /// --requester=chat`, a driver attempt labelled `chat`
    /// (docs/COCKPIT-WRAPPER-DESIGN.md §9.4).
    GenDriver,
    /// The chat's answer to a hand-off: the attempt resumed with it on the
    /// command's stdin (§3.4).
    Continue,
    /// `features map`: which functions each of the person's scenarios runs
    /// (docs/FEATURES-DESIGN.md §5).
    MapFeatures,
    /// `features save`: the person's edited features file, its text on the
    /// command's stdin (§7.2).
    SaveFeatures,
    /// `perf save`: the person's edited workloads file, likewise
    /// (docs/PERF-DESIGN.md §3.11).
    SaveWorkloads,
    /// `perf run`: the C alone, each measurable unit and the program as it
    /// stands — or, with a unit, only that unit (§3.11).
    Measure,
    /// `perf run --as-it-stands-only`.
    MeasureProgram,
    /// `perf run --runs 31` on the workloads whose rows ask for it — a
    /// unit's, or (without one) the program as it stands's.
    MeasureMore,
    /// `perf run --c-only` on the workloads whose C-alone row was measured
    /// on a busy computer: the C alone again, no Rust built.
    MeasureC,
    /// `project map` (the Project view, docs/PROJECT-MAP-DESIGN.md §3.7).
    ProjectMap,
    /// `project ask`.
    ProjectAsk,
    /// `project accept <id>`.
    ProjectAccept,
    /// `drop-try <unit> --attempt=<id>`: a try waiting on a hand-off nobody
    /// answers, set aside (the old kickoff in docs/history/, "Guards while
    /// a question is open", task 2).
    DropTry,
    /// `perf budget <N|none>`: the speed budget set (or removed), from its
    /// picker (docs/SPEED-BUDGET-DESIGN.md §3).
    SetBudget,
    /// `perf accept <unit>`: a piece's speed accepted as it is.
    AcceptSpeed,
    /// `perf accept <unit> --undo`: that acceptance removed.
    UnacceptSpeed,
    /// The chat's Make it faster: `migrate <unit> --no-promote
    /// --from=<try in use> --steer-speed --requester=chat`, a steer try
    /// whose note the harness writes from the Speed rows
    /// (docs/SPEED-BUDGET-DESIGN.md §4).
    MakeFaster,
    /// The chat's revision: `migrate <unit> --no-promote --from=<try in
    /// use> --steer-worth-knowing --requester=chat`, a steer try whose note
    /// the harness writes from what is worth knowing of the Rust in use.
    Revise,
    /// `inputs check`: the all-C program and the program with every
    /// accepted piece's Rust in it, run on many real files and compared
    /// (docs/topics/judge.md "Many real inputs"); changes no piece.
    CheckInputs,
    /// `export --to <folder> --name <name>`: the finished program, built
    /// and compared with the C program, written to a folder of its own
    /// outside the project (docs/SCHEMAS.md "`harness export`").
    WriteProgram,
    /// `build --to <folder>`: the all-C program and the program as it
    /// stands, each built into a folder of the person's with every Rust
    /// piece as a static library, for their project's own tests
    /// (docs/topics/own-tests.md); compiles and links only.
    BuildPrograms,
    /// `doctor`: the check-up of this computer, run by the cockpit when a
    /// plan run stops after three pieces in a row were not moved
    /// ([`checkup`]); it needs no project and changes nothing.
    CheckUp,
}

impl Act {
    /// Every act, for the checks that each has its words.
    pub const ALL: [Act; 34] = [
        Act::Scan,
        Act::Plan,
        Act::Detect,
        Act::Verify,
        Act::RecheckBehind,
        Act::MeasureTestProgram,
        Act::Accept,
        Act::Modify,
        Act::HandEdit,
        Act::Retry,
        Act::Resume,
        Act::Migrate,
        Act::GenDriver,
        Act::Continue,
        Act::MapFeatures,
        Act::SaveFeatures,
        Act::SaveWorkloads,
        Act::Measure,
        Act::MeasureProgram,
        Act::MeasureMore,
        Act::MeasureC,
        Act::ProjectMap,
        Act::ProjectAsk,
        Act::ProjectAccept,
        Act::DropTry,
        Act::SetBudget,
        Act::AcceptSpeed,
        Act::UnacceptSpeed,
        Act::MakeFaster,
        Act::Revise,
        Act::CheckInputs,
        Act::WriteProgram,
        Act::BuildPrograms,
        Act::CheckUp,
    ];

    /// Its name in the activity panel.
    pub fn label(self) -> &'static str {
        match self {
            Act::Scan => "Scan the project",
            Act::Plan => "Refresh the plan",
            Act::Detect => "Find risky patterns",
            Act::Verify => "Re-check with the judge",
            Act::RecheckBehind => "Re-check the pieces not yet checked",
            Act::MeasureTestProgram => "Measure its test program again",
            Act::Accept => "Accept",
            Act::Modify => "Modify",
            Act::HandEdit => "Hand edit",
            Act::Retry => "Retry",
            Act::Resume => "Resume",
            Act::Migrate => "Migrate",
            Act::GenDriver => "Make the test program",
            Act::Continue => "Continue",
            Act::MapFeatures => "Map the features",
            Act::SaveFeatures => "Save the features file",
            Act::SaveWorkloads => "Save the workloads file",
            Act::Measure => "Measure speed",
            Act::MeasureProgram => "Measure the program as it stands",
            Act::MeasureMore => "Measure speed again with 31 runs",
            Act::MeasureC => "Measure the C again",
            Act::ProjectMap => "Map the project",
            Act::ProjectAsk => "Ask in chat",
            Act::ProjectAccept => "Accept a program",
            Act::DropTry => "Drop the waiting try",
            Act::SetBudget => "Set the speed budget",
            Act::AcceptSpeed => "Accept its speed as it is",
            Act::UnacceptSpeed => "Stop accepting its speed",
            Act::MakeFaster => "Make it faster",
            Act::Revise => "Ask for a revision",
            Act::CheckInputs => "Check on real inputs",
            Act::WriteProgram => "Write the Rust program to a folder",
            Act::BuildPrograms => crate::both_programs::ITEM,
            Act::CheckUp => checkup::LABEL,
        }
    }

    /// What it does, in one plain line of at most 76 characters: the line
    /// under an open menu while its item is highlighted (§9.8, point 4).
    /// No command names.
    pub fn about(self) -> &'static str {
        match self {
            Act::Scan => "Reads the program's C files again and records what it finds.",
            Act::Plan => "Cuts the C into pieces that move to Rust one at a time; changes no code.",
            Act::Detect => "Looks for risky patterns in the C and lists them; changes no code.",
            Act::Verify => {
                "Runs the judge again: builds this piece's Rust and compares it with the C."
            }
            Act::RecheckBehind => {
                "Runs the judge on each piece in Rust not yet checked with the others."
            }
            Act::MeasureTestProgram => {
                "Counts the small bugs its test program catches now; asks no model."
            }
            Act::Accept => "Makes this try the piece's Rust; the judge checks it once more first.",
            Act::Modify => "Asks a model for a new try from this one, with a note you write.",
            Act::HandEdit => {
                "Opens this Rust in your editor; your edit becomes a new try to check."
            }
            Act::Retry => "Asks a model for a new try, the same way this one was asked.",
            Act::Resume => "Continues this try with the answer you wrote to its question.",
            Act::Migrate => {
                "Asks a model to write this piece's Rust; you accept it after the checks."
            }
            Act::GenDriver => "Asks a model for a small C program that tests this piece.",
            Act::Continue => "Continues the try with the chat's answer to its question.",
            Act::MapFeatures => "Finds which pieces each of your features runs; changes no code.",
            Act::SaveFeatures => "Saves your features file; it is checked first.",
            Act::SaveWorkloads => "Saves your workloads file; it is checked first.",
            Act::Measure => "Times the C against the Rust on your workloads; changes no code.",
            Act::MeasureProgram => {
                "Times the program with every accepted piece in Rust against the C."
            }
            Act::MeasureMore => "Measures again with 31 runs where the last runs could not tell.",
            Act::MeasureC => "Times the C alone again, where it was measured on a busy computer.",
            Act::ProjectMap => "Finds the programs your project builds and the files each needs.",
            Act::ProjectAsk => "Asks a model; its answer is advice, and you still decide.",
            Act::ProjectAccept => "Makes this program a tool you can scan, plan and move to Rust.",
            Act::DropTry => {
                "Sets the waiting try aside, so the piece no longer waits for an answer."
            }
            Act::SetBudget => "Sets how much slower than the C the Rust may be.",
            Act::AcceptSpeed => {
                "Records today's figures; it is not asked about again unless it gets worse."
            }
            Act::UnacceptSpeed => {
                "Removes that acceptance: a slower piece asks for a decision again."
            }
            Act::MakeFaster => "Asks a model for a faster try, from the numbers Speed measured.",
            Act::Revise => {
                "Asks a model for a try that changes what the judge cannot see, memory aside."
            }
            Act::CheckInputs => {
                "Compares the program in C and as it stands on real files; changes no piece."
            }
            Act::WriteProgram => {
                "Writes the finished program to a folder of its own, once it matches the C."
            }
            Act::BuildPrograms => crate::both_programs::ABOUT,
            Act::CheckUp => checkup::ABOUT,
        }
    }

    /// Its accelerator.
    pub fn accel(self) -> Option<&'static str> {
        match self {
            Act::Accept => Some("a"),
            Act::Modify => Some("m"),
            Act::HandEdit => Some("e"),
            Act::Retry => Some("r"),
            Act::Resume => Some("R"),
            Act::Scan
            | Act::Plan
            | Act::Detect
            | Act::Verify
            | Act::RecheckBehind
            | Act::MeasureTestProgram
            | Act::Migrate
            | Act::GenDriver
            | Act::Continue
            | Act::MapFeatures
            | Act::SaveFeatures
            | Act::SaveWorkloads
            | Act::Measure
            | Act::MeasureProgram
            | Act::MeasureMore
            | Act::MeasureC
            | Act::ProjectMap
            | Act::ProjectAsk
            | Act::ProjectAccept
            | Act::DropTry
            | Act::SetBudget
            | Act::AcceptSpeed
            | Act::UnacceptSpeed
            | Act::MakeFaster
            | Act::Revise
            | Act::CheckInputs
            | Act::WriteProgram
            | Act::BuildPrograms
            | Act::CheckUp => None,
        }
    }

    /// It calls a model.
    pub fn model(self) -> bool {
        matches!(
            self,
            Act::Modify
                | Act::Retry
                | Act::Resume
                | Act::Migrate
                | Act::GenDriver
                | Act::Continue
                | Act::ProjectAsk
                | Act::MakeFaster
                | Act::Revise
        )
    }

    /// One of the Project view's `harness project …` acts: its output is
    /// the command line's words, not the event stream.
    pub fn project(self) -> Option<crate::project::Act> {
        match self {
            Act::ProjectMap => Some(crate::project::Act::Map),
            Act::ProjectAsk => Some(crate::project::Act::Ask),
            Act::ProjectAccept => Some(crate::project::Act::Accept),
            _ => None,
        }
    }
}

/// The first line of a menu Space opened because the next step is a
/// choice between acts (fix 14 of the newcomer walk).
pub const SPACE_CHOICE: &str = "Two ways to go on — choose one:";

/// The same, when the menu offers more (or fewer) than two.
pub const SPACE_CHOICES: &str = "More than one way to go on — choose one:";

/// What going back to an earlier Rust of a piece costs (its dialog).
pub const GO_BACK_COSTS: &str = "It costs: every check runs again on it, the pieces that call it \
                                  need a re-check after, and its speed is measured again.";

/// A command waiting for its dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// Which act.
    pub act: Act,
    /// The exact argv, the resolved binary first.
    pub argv: Vec<OsString>,
    /// The act in words, for the activity panel ("Re-check u-lib").
    pub label: String,
    /// The unit it acts on, when it is unit-wide.
    pub unit: Option<String>,
    /// The attempt it acts on, when there is one.
    pub attempt: Option<String>,
    /// A hand edit's temp dir, removed once the override recorded it.
    pub cleanup: Option<PathBuf>,
    /// A resume: the attempt its first `turn-start` must name.
    pub expect_attempt: Option<String>,
    /// Modify: the note, remembered for its attempt whatever happens.
    pub note: Option<String>,
    /// Re-check: the unit crate's content hash the View showed when the
    /// dialog opened — confirm refuses unless the crate on disk still has it
    /// ("unchanged since shown"; captured once, never updated by a load).
    pub shown_digest: Option<String>,
    /// An act the chat asked for (docs/CHAT-PANE-DESIGN.md §3): its request,
    /// answered with the outcome.
    pub chat: Option<Box<asks::ChatTag>>,
    /// Text the command reads on its stdin (the features Edit's save).
    pub stdin: Option<String>,
    /// An accept: what the person said and saw of it. Its box and `t` go back
    /// with it to where accepts are made ([`accept`]).
    pub accept: Option<Box<accept::Ask>>,
}

impl Pending {
    /// The act its words are those of: the chat's "make the test program" of
    /// a piece whose test program is only measured again is that measure.
    fn shown_as(&self) -> Act {
        match self.act == Act::GenDriver && self.argv.iter().any(|a| a == "--measure-again") {
            true => Act::MeasureTestProgram,
            false => self.act,
        }
    }
}

/// What the event loop must do after a key.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Nothing.
    None,
    /// Leave (a running command runs on to completion).
    Quit,
    /// Interrupt the running command, wait ≤ 1 s, leave.
    CancelAndQuit,
    /// Spawn a confirmed act. Never a `project accept`.
    Spawn(Pending),
    /// Spawn a `project accept`.
    Accept(accept::Accepting),
    /// `/bin/kill -INT` the running command's group.
    Cancel,
    /// Re-read the ledger.
    Reload,
    /// Suspend, run the editor over a copy of `crate_dir`'s two files.
    Edit {
        /// The unit.
        unit: String,
        /// The crate whose `src/logic.rs` + `src/ffi.rs` are edited.
        crate_dir: PathBuf,
    },
    /// Remove a temp dir nobody needs any more.
    Cleanup(PathBuf),
    /// Suspend, run the editor on the features draft
    /// (docs/FEATURES-DESIGN.md §7.2).
    EditFeatures {
        /// The draft file.
        file: PathBuf,
        /// The line to open at, when the editor takes `+N`.
        line: Option<u32>,
    },
    /// Read the project's accepted tool and open it (the Project view's
    /// "Open tool" row, docs/PROJECT-MAP-DESIGN.md §3.7).
    OpenTool(String),
}

/// What a plan that ended well changed, in one plain sentence (the cold
/// walk on cJSON, 2026-12-14: a git command and a file of ours were on
/// screen): `changed` pieces of the `total` the plan now has; `c` shows the
/// lines.
pub fn plan_notice_words(changed: usize, total: usize) -> String {
    let pieces = |n: usize| format!("{n} piece{}", if n == 1 { "" } else { "s" });
    if changed == 0 {
        "The plan did not change".into()
    } else if changed >= total {
        format!("The plan has {} now — c shows what changed", pieces(total))
    } else {
        format!(
            "The plan changed {} of its {} — c shows what changed",
            changed,
            pieces(total)
        )
    }
}

/// Why a read of the ledger was asked for (the requests fold, the strongest
/// reason winning).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LoadWhy {
    /// The 2 s tick while a command runs or a hand-off is outstanding.
    Tick,
    /// A spawned command was reaped: the pairs are re-read too.
    Reaped,
    /// `g`: the pairs are re-read, and the outcome is said.
    Key,
    /// `g` and a command's end, in one request not yet started.
    KeyAtEnd,
}

impl LoadWhy {
    /// The reason of one request made for `self` and for `other`.
    fn and(self, other: LoadWhy) -> LoadWhy {
        match (self.min(other), self.max(other)) {
            (LoadWhy::Reaped, LoadWhy::Key) => LoadWhy::KeyAtEnd,
            (_, strongest) => strongest,
        }
    }

    /// The person asked for it.
    fn by_key(self) -> bool {
        self >= LoadWhy::Key
    }
}

/// A read finished: which reason to apply it with, or `None` when it must
/// be dropped. `asked` holds the reasons of the reads asked for, by their
/// request number; the requests up to `seq` are answered by this read (the
/// loader folds them). A read is dropped when a LATER read was asked for
/// after a command was reaped or on `g` (review PROC-1): it started before
/// that command ended, and applying it would undo what the command did
/// (a hand-off just posed, the lock just released); its reasons carry over
/// to that later read.
pub fn fold_loaded(asked: &mut Vec<(u64, LoadWhy)>, seq: u64) -> Option<LoadWhy> {
    let why = asked
        .iter()
        .filter(|(s, _)| *s <= seq)
        .map(|(_, w)| *w)
        .max()
        .unwrap_or(LoadWhy::Tick);
    asked.retain(|(s, _)| *s > seq);
    match asked.iter_mut().find(|(_, w)| *w >= LoadWhy::Reaped) {
        Some((_, later)) => {
            *later = (*later).max(why);
            None
        }
        None => Some(why),
    }
}

/// Start the read the app asked for ([`App::read_to_start`]), and hand it the
/// one that finished: the requests in flight fold (the loader answers the
/// latest), so each finished read carries the strongest reason asked for up to
/// it, and one that a later read supersedes is dropped ([`fold_loaded`]).
/// Whether a finished read was handed to the app (the screen may differ; a
/// read starting or ending shows in `app.loading`, the frame's face).
pub fn pump_loads(
    app: &mut App,
    loader: &mut crate::load::Loader,
    whys: &mut Vec<(u64, LoadWhy)>,
) -> bool {
    if let Some(why) = app.read_to_start() {
        let seq = loader.request(&app.config.target);
        whys.push((seq, why));
    }
    let mut applied = false;
    if let Some(loaded) = loader.poll() {
        if let Some(why) = fold_loaded(whys, loaded.seq) {
            app.on_loaded(loaded.result, why);
            applied = true;
        }
    }
    app.loading = loader.loading();
    applied
}

/// What a dialog is for.
#[derive(Debug, Clone, PartialEq, Eq)]
// Held only inside the boxed `Confirm` of `Mode::Dialog`: its size costs
// nothing where it lives.
#[allow(clippy::large_enum_variant)]
pub enum Purpose {
    /// An act (or a hand edit's override).
    Act(Pending),
    /// Quit while a command runs.
    Quit,
    /// Cancel the running command.
    Cancel,
    /// End the chat's conversation (docs/CHAT-PANE-DESIGN.md §5.4).
    NewChat,
    /// Open the features draft in the editor (docs/FEATURES-DESIGN.md §7.2).
    OpenEditor,
    /// A features draft that does not validate.
    EditAgain,
    /// A save refused because the features file changed meanwhile.
    FeaturesChanged,
    /// The adoption question, offered again after a command was refused
    /// because the folder's results were made elsewhere.
    Adopt,
    /// The chat's connection walk-through (docs/CHAT-PANE-DESIGN.md §1.6):
    /// Claude Code not installed, not signed in, or stopped.
    Connection,
    /// Open a tool or go back to the Project view while the chat holds a
    /// conversation (§9.1): the conversation ends and a new chat starts
    /// there — asked, never refused (the person's loop, 2026-10-19).
    Switch(Action),
    /// Run the plan (docs/RUN-THE-PLAN-DESIGN.md): the pieces it takes, as
    /// the dialog names them.
    RunPlan(Vec<String>),
    /// Re-check on this computer every piece whose last check was made
    /// elsewhere: the pieces, as the dialog names them.
    RecheckHere(Vec<String>),
}

/// An open dialog: its words and its latch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    /// The latch and the buttons.
    pub dialog: Dialog,
    /// A question naming the object.
    pub title: String,
    /// What it writes and changes, in words (untrusted values filtered by
    /// the view).
    pub body: Vec<String>,
    /// What it is for.
    pub purpose: Purpose,
}

/// The open menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    /// The row it was opened on.
    pub on: Selection,
    /// Its items.
    pub items: Vec<Item>,
    /// The focused item.
    pub focus: usize,
    /// The full reason of a greyed item `Enter` was pressed on.
    pub footer: Option<String>,
    /// Why the first item is recommended (the View's Next step), when it
    /// is: shown beside it.
    pub reason: Option<String>,
    /// The menu's own title, when it is not the selection's name (Accept's
    /// picker: "Accept t-unlzg").
    pub title: Option<String>,
    /// Lines above the items (Accept's picker: its question, the model's
    /// advice).
    pub note: Vec<String>,
}

/// An overlay or prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// The panes.
    Normal,
    /// `?`.
    Help {
        /// First row shown.
        scroll: usize,
    },
    /// `v`: the checks, one selected.
    Verdict {
        /// Selected check: its position in the overlay's order
        /// (`view::check_groups`), not in the record's.
        selected: usize,
        /// First row of the overlay shown (a long detail scrolls).
        scroll: usize,
        /// After ↑↓ (or on opening): the next drawing scrolls the selected
        /// check and its detail's first row into view.
        follow: bool,
    },
    /// `d`: the Rust diff.
    Diff {
        /// First line shown.
        scroll: usize,
        /// The unified diff, raw lines.
        lines: Vec<String>,
        /// What is compared.
        title: String,
    },
    /// `m`: typing the steer note.
    Note {
        /// The note so far.
        input: String,
        /// The unit.
        unit: String,
        /// The attempt it seeds from.
        attempt: String,
    },
    /// After a changed hand edit: typing its optional note.
    EditNote {
        /// The note so far (empty = none).
        input: String,
        /// The unit.
        unit: String,
        /// The staged DIR (`<tmp>/stage`).
        stage: PathBuf,
        /// The temp dir to remove afterwards.
        tmp: PathBuf,
    },
    /// `Enter`: the action menu.
    Menu(Menu),
    /// `i`, or What is this?: the card of the selected row — or, from a
    /// dialog, of its act (docs/COCKPIT-WRAPPER-DESIGN.md §9.5).
    Explain {
        /// The row's (or the act's) name.
        title: String,
        /// Its lines.
        lines: Vec<String>,
        /// First row shown.
        scroll: usize,
        /// The dialog it was opened from: Esc or `i` goes back to it.
        back: Option<Box<Mode>>,
    },
    /// An armed confirmation.
    Dialog(Box<Confirm>),
    /// `c`: the activity details (today's run panel).
    Details {
        /// First row shown.
        scroll: usize,
    },
    /// `L` (`Ctrl-L` in the chat): the run log over the whole panes area
    /// (docs/RUN-LOG-DESIGN.md §3).
    Log {
        /// First row shown (the draw keeps it in range).
        scroll: usize,
        /// Following the newest row.
        follow: bool,
        /// The raw lines shown under the rows.
        raw: bool,
    },
    /// Write the Rust program: typing its folder or its name, over its
    /// dialog (Enter keeps, Esc cancels the edit; both go back to it).
    ProgramField {
        /// Which value.
        field: rust_program_acts::Field,
        /// The value so far.
        input: String,
        /// Why the last Enter did not keep it (a name cargo does not take).
        problem: Option<String>,
    },
    /// A small dialog of one typed line: how the project is built
    /// ([`typed_ask`]).
    Typed(Box<typed_ask::Typed>),
    /// Accept under a run name of the person's: typing it.
    RunName {
        /// The name so far.
        input: String,
        /// The program or library accepted.
        id: String,
        /// What was said of it so far.
        ask: Box<accept::Ask>,
    },
}

/// One line of the run panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunLine {
    /// How to colour it.
    pub tone: Tone,
    /// Raw text (display-filtered when rendered).
    pub text: String,
}

/// Run-panel line colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Ordinary.
    Plain,
    /// Something passed / went green.
    Good,
    /// Something failed / went red.
    Bad,
    /// Worth a look.
    Warn,
    /// Background (stderr, the argv).
    Dim,
}

/// The last (or current) spawned command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPanel {
    /// The argv as spawned.
    pub argv: Vec<OsString>,
    /// Event lines.
    pub lines: Vec<RunLine>,
    /// Set once reaped.
    pub exit: Option<String>,
    /// Saw the `result` event.
    pub saw_result: bool,
    /// A resume: the attempt its first `turn-start` must name.
    pub expect_attempt: Option<String>,
    /// The act that spawned it.
    pub act: Act,
    /// It emitted its `attempt` event (for `override`: the edit is stored).
    pub recorded: bool,
    /// A hand edit's temp dir, decided on when the command is over.
    pub cleanup: Option<PathBuf>,
    /// The plain-language narration.
    pub narrator: Narrator,
    /// When it started.
    pub started: Instant,
    /// `plan`'s change lines, for the summary notice.
    pub plan_changes: usize,
    /// The command as it was confirmed (Try again offers it again, whole).
    pub pending: Pending,
    /// What it reported, for the chat's outcome.
    pub collect: asks::Collected,
    /// The run log's serial at its start ([`RunLog::serial`]): its rows
    /// are the ones from here on (a pause for the chat folds them).
    pub log_from: usize,
    /// Once reaped: its exit code and the name of the signal that ended
    /// it, if one did.
    pub status: Option<(Option<i32>, Option<String>)>,
    /// A project accept's `whole-program-trial` event, as printed.
    pub trial_event: Option<String>,
    /// The command line's sentence when a model's answer was cut short at
    /// its reply limit (the setting, the file, a value to try), without its
    /// command's name: kept for the try its `attempt` event names next.
    pub cut_short: Option<String>,
}

/// An `external` hand-off waiting for its response file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Awaiting {
    /// The awaited attempt (none for triage).
    pub attempt: Option<String>,
    /// The response file.
    pub path: PathBuf,
    /// The argv of the run that ended awaiting (re-spawned by Resume).
    pub argv: Vec<OsString>,
    /// Its label.
    pub label: String,
    /// The CLI's human hint (text only).
    pub resume_hint: String,
    /// The response file exists, is non-empty and parses as a JSON object.
    pub response_present: bool,
}

/// A staged hand edit the ledger has not recorded yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptEdit {
    /// The unit.
    pub unit: String,
    /// The staged DIR (`<tmp>/stage`).
    pub stage: PathBuf,
    /// The temp dir holding it (`<tmp>/edit` is the edited copy).
    pub tmp: PathBuf,
    /// The note typed for it so far.
    pub note: String,
}

/// One line of a side of a pair, ready for the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeLine {
    /// Source: its 1-based line number and highlighted raw pieces.
    Code {
        /// Line number in its file.
        number: usize,
        /// The highlighted raw text.
        pieces: Pieces,
    },
    /// A separator between the shim and its logic function.
    Link(String),
    /// Why there is no code.
    Note(String),
}

/// One pair, highlighted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairView {
    /// The plan symbol.
    pub symbol: String,
    /// The C side's heading.
    pub c_title: String,
    /// The Rust side's heading.
    pub rust_title: String,
    /// The C side.
    pub c: Vec<CodeLine>,
    /// The Rust side (shim, link, logic).
    pub rust: Vec<CodeLine>,
}

/// What the last draw laid out (the view writes it; keys read it).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// First row of each pair in the View.
    pub pair_rows: Vec<usize>,
    /// Rows the View has in total.
    pub total_rows: usize,
    /// Rows visible at once in the View.
    pub page: usize,
    /// Rows visible at once in the tree.
    pub tree_page: usize,
    /// The tree's width inside its frame (the Project view's headings wrap
    /// to it).
    pub tree_width: usize,
    /// Below 80 columns: one pane at a time.
    pub single_pane: bool,
    /// The whole frame: mouse events outside it are ignored (§7).
    pub frame: Rect,
}

/// How many rows away Space goes at most in one press (a guard against a
/// loop between rows that point at each other).
pub const SPACE_HOPS: usize = 3;

/// What Space does for a Next line on the selected row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceStep {
    /// Go to this row (a jump), then do its own step.
    Go(Selection),
    /// Open the row's menu on the recommended item: a choice between acts.
    Menu,
    /// The row's menu item that does it: what choosing it does.
    Item(Box<Item>),
    /// The whole tool has nothing left.
    Done,
    /// The line only reports (a command running, an answer awaited).
    Nothing,
}

/// What a click at a spot means (§7): the view records each clickable
/// region as it draws; the last one recorded at a spot is on top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    /// The View's "Next: …" line: a click there is Space
    /// (docs/COCKPIT-WRAPPER-DESIGN.md §9.8).
    Next,
    /// A tree row's node.
    Row(Selection),
    /// A tree row's ▸/▾ marker: a click folds or opens it (review USE-B-1).
    Fold(Selection),
    /// A link row in the View (an index into [`App::links`]).
    Link(usize),
    /// A unit's "C source" heading in its View: a click opens or folds
    /// the code.
    Code,
    /// A pane.
    Pane(Focus),
    /// A menu item.
    MenuItem(usize),
    /// A dialog button drawn whole (never one the frame cut).
    Button(usize),
    /// A hint-bar entry: the key it stands for (the open overlay's keys, or
    /// the focused pane's).
    Hint(&'static str),
    /// An activity-row button (`[Cancel x]`, `[Details c]`, `[Try again
    /// t]`): its key, in the panes only — under a dialog or a note it does
    /// nothing, under a menu or overlay it is outside it (review SAFE-B-1).
    Activity(&'static str),
    /// A key of the chat pane — its request line's and waiting line's
    /// buttons, its title's `[×]` `[?]` `[New]` `[Stop]`, the tab strip,
    /// its hint bar — answered on the release like a key, never across a
    /// change in what the chat's `Enter` or `Esc` mean
    /// (docs/CHAT-PANE-DESIGN.md §5.5).
    Chat(&'static str),
    /// Inside the menu or the dialog (a click there does nothing).
    Dialog,
    /// Inside another overlay: help, the checks, the diff, the details, a
    /// note (a click there does nothing).
    Overlay,
}

/// A press that may begin a double click, or that ended a gesture.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Press {
    at: Instant,
    /// How long it may have waited in the input queue.
    late: Duration,
    rect: Rect,
    hit: Option<Hit>,
    /// Quick presses inside this are part of its gesture and swallowed: its
    /// region after a double click or a click on ▸; the whole frame after a
    /// press or release that opened or closed a menu, dialog or overlay.
    swallow: Option<Rect>,
}

/// A press on a key, a button or a menu item: it acts when the button comes
/// up on it, in the same screen and dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    rect: Rect,
    hit: Hit,
    /// A dialog button whose press was allowed (always, for the rest).
    ok: bool,
    /// The screen it was pressed in.
    mode: std::mem::Discriminant<Mode>,
    /// The dialog it was pressed in, by when that opened.
    dialog: Option<Instant>,
    /// What the chat's `Enter` and `Esc` meant when it was pressed.
    meaning: u64,
}

/// Where the left button went down.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Down {
    /// Its cell: a release two cells or more away is a drag (a slip of one
    /// is a click — review USE-B-10).
    cell: (u16, u16),
    /// The press itself said something (the drag hint never covers it).
    said: bool,
}

/// A transient notice (activity row 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Its words (untrusted parts filtered by the view).
    pub text: String,
    /// When it was posted (it clears after [`NOTICE_TTL`]).
    pub at: Instant,
}

/// The View's C source of a file no unit owns (or a header).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceView {
    /// Repo-relative path.
    pub path: String,
    /// Highlighted lines.
    pub lines: Vec<CodeLine>,
    /// What was cut, or why nothing is shown.
    pub note: Option<String>,
}

/// The last command paused for the chat's answer (docs/RUN-LOG-DESIGN.md
/// §4): the status row shows the chat's clocks until the chat's next
/// command starts or a new chat begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatPause {
    /// When the command paused.
    pub since: Instant,
    /// The turn the chat answers.
    pub turn: Option<u64>,
    /// The piece it is about.
    pub piece: Option<String>,
    /// The "still waiting" rows logged so far, one per
    /// [`STILL_WAITING_EVERY`] of the wait ([`App::log_waits`]).
    pub logged: u32,
    /// When the chat was told of the question: how the command ended was
    /// handed to it, or went with a later message. `None` until then: its
    /// time has not begun.
    pub told: Option<Instant>,
    /// How long since then the cockpit kept a request of the chat's without
    /// answering it, whatever for: no time of the chat's
    /// ([`App::chat_clock_seen`]).
    pub kept: Duration,
    /// Since when it keeps one now: the chat's time stands still.
    pub kept_since: Option<Instant>,
    /// The answers that reached the cockpit, by their request, each with the
    /// chat's time then; the one that is taken says how long the chat took.
    pub answers: Vec<(String, Option<Duration>)>,
}

/// How often one continuous wait on the chat is written into the run log
/// ("still waiting for the chat's answer to turn 1 — 5 min, …").
pub const STILL_WAITING_EVERY: Duration = Duration::from_secs(5 * 60);

/// How long the status row shows a person's command that ended while a
/// pause for the chat stayed open, before it says the chat's heartbeat
/// again (`Ready. Last: …` is read, then the wait is said).
pub const LAST_SHOWN_FOR: Duration = Duration::from_secs(5);

/// The cockpit.
#[derive(Debug)]
pub struct App {
    /// How it was started.
    pub config: Config,
    /// The ledger, as last read.
    pub snapshot: Snapshot,
    /// The source tree, as last walked.
    pub walk: TreeWalk,
    /// The states of files, functions and units.
    pub files: Files,
    /// The person's features as the cockpit shows them
    /// (docs/FEATURES-DESIGN.md §8.1).
    pub features: featmap::FeatureModel,
    /// The C-vs-Rust speed as the cockpit shows it
    /// (docs/PERF-DESIGN.md §3.11).
    pub speed: crate::speed::SpeedModel,
    /// The last measurement started here: the rows it measures again, as
    /// they were before it (kept until the next one starts).
    pub speed_rerun: Option<crate::speed::Rerun>,
    /// What is selected.
    pub selection: Selection,
    /// Which nodes are folded or opened.
    pub expansion: Expansion,
    /// The flattened tree.
    pub rows: Vec<Row>,
    /// Where a jump came from (`Esc`/`Backspace` go back).
    pub back: Vec<Selection>,
    /// The focused pane.
    pub focus: Focus,
    /// First tree row shown.
    pub tree_offset: usize,
    /// First View row shown.
    pub scroll: usize,
    /// First View column shown (code lines).
    pub hscroll: usize,
    /// A unit's View shows its code below its summary (folded until `→`,
    /// `Enter` in the View, or a click on its heading; folded again when
    /// the selection changes).
    pub code_open: bool,
    /// The View's links (the project summary's and a directory's files, the
    /// units), as the last draw laid them out.
    pub links: Vec<Selection>,
    /// The focused link in the View: none until the user moves to one, so
    /// `Enter` there opens the menu as the Next step says (review USE-13).
    pub link: Option<usize>,
    /// Overlay, menu or dialog.
    pub mode: Mode,
    /// A transient notice.
    pub notice: Option<Notice>,
    /// After `plan`: one summary line, kept until the next key press or
    /// mouse move (then the hint line has its row back), a screen change or
    /// the next command.
    pub plan_notice: Option<String>,
    /// The last (or current) spawned command.
    pub run: Option<RunPanel>,
    /// The commands of the set-up after an Accept before [`App::run`]
    /// (the Accept, then its scan), oldest first: the details show them
    /// with it, each under its own heading. Emptied when a command outside
    /// the set-up starts.
    pub chain_runs: Vec<RunPanel>,
    /// A command is running.
    pub running: bool,
    /// The idle line: "Last: …".
    pub last: Option<String>,
    /// The last command paused on a hand-off: the idle line is a state that
    /// wants the person (the attention role), never a failure.
    pub last_waiting: bool,
    /// The last command was a Re-check of the pieces behind that stopped
    /// at one: its "Last: …" wants a look, as a pause does.
    pub last_stopped: bool,
    /// The last command was a real-inputs check that found a run that
    /// differs: a result, drawn in the failing colour as a state, never a
    /// failed command.
    pub last_bad: bool,
    /// The folder and name typed into Write the Rust program's dialog,
    /// while it is open (or its field is): `None` means the defaults.
    pub write_draft: Option<rust_program_acts::Draft>,
    /// The folder typed into Build both programs' dialog, while it is open
    /// (or its field is): `None` means the proposal.
    pub build_folder: Option<PathBuf>,
    /// What the trials of the accepts this session ran showed, by program
    /// (read from their own lines; not kept on disk).
    pub trials: BTreeMap<String, typed_ask::TrialSeen>,
    /// The last command wrote the Rust program to its folder, or built
    /// both programs into theirs: its "Last: …" is said in the good colour.
    pub last_good: bool,
    /// The last command wrote the Rust program or built both programs: its
    /// "Last: …" goes on over the second status row when it does not fit
    /// the first, so a refusal (its way out at its end) reads whole.
    pub last_wraps: bool,
    /// The person's home folder (`HOME`), for paths said with `~`.
    pub home: Option<PathBuf>,
    /// A Project view act that paused on a hand-off: the act to run again
    /// and the words the Next step says.
    pub project_waiting: Option<(crate::project::Act, String)>,
    /// `t`: the command to offer again after a `locked` refusal or a failed
    /// start.
    pub try_again: Option<Pending>,
    /// The outstanding `external` hand-offs this cockpit posed.
    pub awaiting: Vec<Awaiting>,
    /// The command line's sentence for each try whose model's answer was
    /// cut short at its reply limit, by the try's id, as said when it ended
    /// in this session ([`RunPanel::cut_short`]): its card says it.
    pub cut_short: BTreeMap<String, String>,
    /// The pairs the View shows, highlighted.
    pub pairs: Vec<PairView>,
    /// The unit crate's content hash the pairs were built from.
    pub pairs_digest: Option<String>,
    /// The unit whose crate the pairs show (none for an attempt's crate or
    /// C source).
    pub pairs_unit: Option<String>,
    /// The target's effective migrate model, as the last read found it
    /// (named in the model acts' dialogs).
    pub migrate_model: String,
    /// A migration's model turns at most, as the last read found it.
    pub migrate_turns: u32,
    /// A test program's repairs at most, as the last read found it.
    pub driver_repairs: u32,
    /// The plan run in hand, if any (docs/RUN-THE-PLAN-DESIGN.md).
    pub plan_run: Option<plan_run::PlanRun>,
    /// The re-check of every piece made elsewhere, while it runs
    /// ([`recheck_run`]).
    pub recheck_run: Option<recheck_run::RecheckRun>,
    /// The check-up of this computer after a plan run stopped for three
    /// pieces in a row, until its words are said ([`checkup`]).
    pub checkup: Option<checkup::CheckUp>,
    /// The set-up after an Accept, while it goes on: the tool opened, its
    /// scan, its plan ([`setup`]).
    pub setup: Option<setup::Setup>,
    /// The tool whose program's run is offered as the Next step once the
    /// set-up made its plan (its whole-program check stayed off), until
    /// its dialog is opened.
    pub ask_run: Option<String>,
    /// The last plan run's pieces not moved, each with its reason (in
    /// memory: each one's card says why until a new run starts).
    pub last_not_moved: Vec<(String, String)>,
    /// The last plan run's time and usage per piece it sent a message for
    /// ([`plan_run::PlanRun::spent`], in memory like `last_not_moved`).
    pub last_spent: Vec<(String, plan_run::Spent)>,
    /// The piece the last plan run had in hand when it was stopped while the
    /// project could not be read, if what came of it was not known.
    pub last_not_known: Option<String>,
    /// The last plan run's record of the open tool (docs/RUN-THE-PLAN-DESIGN.md,
    /// "Going on", step (c)): read from its file at the start and when a
    /// tool opens, kept current while a run writes it. The report's card is
    /// drawn from it.
    pub plan_report: Option<plan_report::Record>,
    /// Writing the run's record failed once this run (said once).
    pub plan_record_failed: bool,
    /// The diary was told this session that the last run was cut short.
    pub plan_report_noticed: bool,
    /// The C source the View shows (a file no unit owns, a header, an
    /// internal function's file).
    pub source: Option<SourceView>,
    /// The widest code line the View holds, in columns (tabs as 8):
    /// horizontal scroll stops there (review USE-14).
    pub code_cols: usize,
    /// What the last draw laid out.
    pub layout: Layout,
    /// Clickable regions of the last frame.
    pub hits: Vec<(ratatui::layout::Rect, Hit)>,
    /// The mouse is on (docs/COCKPIT-WRAPPER-DESIGN.md §7): the event loop
    /// keeps the terminal's mouse modes in step with it. `--no-mouse` starts
    /// with it off; Help turns it on and off.
    pub mouse: bool,
    /// The colours the screen is drawn in (`--theme`, cockpit.toml; docs/COCKPIT-WRAPPER-DESIGN.md §9.2).
    pub palette: crate::theme::Palette,
    /// Which theme is on and why (the help's first page says it;
    /// docs/COCKPIT-WRAPPER-DESIGN.md §9.7).
    pub theme_chosen: crate::theme::Chosen,
    /// `files_width` in cockpit.toml: the Files / Project pane's width, fixed
    /// (docs/COCKPIT-WRAPPER-DESIGN.md §9.4); none: it follows its rows.
    pub files_width: Option<u16>,
    /// The `harness` every act runs is the cockpit's own build (the one
    /// next to its binary): only then does a Measure dialog say for certain
    /// whether perf's launcher cache is current (docs/PERF-DESIGN.md §3.11).
    pub harness_own_build: bool,
    /// Whether the computer is busy now, asked by every Measure dialog: the
    /// warning it opens with, `None` when quiet (docs/PERF-DESIGN.md, as
    /// built 2026-11-30). [`harness_oracle::perf_busy_now_words`] outside
    /// tests; in this crate's tests a quiet stand-in, so no test reads the
    /// machine's real load.
    pub busy_probe: fn() -> Option<String>,
    /// The tree keeps the selected row in view; the wheel lets it go until
    /// the next key in the tree or click on it.
    pub tree_follow: bool,
    /// A View list keeps its chosen link in view; the wheel lets it go
    /// (review USE-B-12).
    pub view_follow: bool,
    /// Every staged hand edit not yet recorded, oldest first; never removed
    /// unless the override recorded it or the user discarded it.
    pub kept_edits: Vec<KeptEdit>,
    /// The person's features draft, kept until saved or discarded.
    pub features_draft: Option<features_edit::Draft>,
    /// The workloads draft, likewise (docs/PERF-DESIGN.md §3.11).
    pub workloads_draft: Option<features_edit::Draft>,
    /// The build configuration draft, likewise (the Project view's Write
    /// the build configuration).
    pub config_draft: Option<features_edit::Draft>,
    /// Which draft the open editor dialog, the editor and its return are
    /// about.
    pub editing: features_edit::DraftKind,
    /// Earlier features drafts (their private dirs) kept when the person
    /// chose to edit the file as it is now (§7.2 step 5): named on quit,
    /// never removed here.
    pub kept_drafts: Vec<PathBuf>,
    /// A command failed and the folder is refused as made elsewhere: the
    /// refusal's words; the menus offer Adopt this folder until it is.
    pub not_adopted: Option<String>,
    /// Temp dirs kept only for what an editor left in them.
    pub leftovers: Vec<PathBuf>,
    /// Modify's last note per attempt (cancelled, declined or refused).
    pub notes: BTreeMap<String, String>,
    /// The writer lock's live holder, as last read.
    pub holder: Option<Holder>,
    /// Why the writer lock could not be read, when it could not (busy).
    pub holder_error: Option<String>,
    /// A read of the ledger the event loop should start.
    pub load_request: Option<LoadWhy>,
    /// A read is under way (set by the event loop).
    pub loading: bool,
    /// A command ended, and the read after its end has not said yet what came
    /// of it ([`App::chat_after_read`]).
    end_to_read: bool,
    /// The open diff wrapped at `.0` columns (a view cache).
    pub diff_rows: Option<(usize, Vec<ratatui::text::Line<'static>>)>,
    /// The time of the last input, as the event loop reported it.
    pub now: Instant,
    /// The chat (docs/CHAT-PANE-DESIGN.md).
    pub chat: Chat,
    /// The chat pane exists (`--no-chat` removes it; off in [`App::new`]).
    pub chat_on: bool,
    /// From [`crate::view::CHAT_COLUMN_FROM`] columns: the chat's own column
    /// is open (its `[×]` closes it; the conversation is kept).
    pub chat_column: bool,
    /// The chat's requests, hand-offs and permissions.
    pub asks: asks::Asks,
    /// Input was pending right after the last event was read (the loop sets
    /// it): the event is part of a burst.
    pub input_pending: bool,
    /// The folder is a project (no root `harness.toml`): its map, its
    /// tools, and whether the Project view is shown (docs/PROJECT-MAP-
    /// DESIGN.md §3.7). `None` for a folder-form target.
    pub project: Option<ProjectState>,
    /// The run log: the file and this session's events
    /// (docs/RUN-LOG-DESIGN.md).
    pub runlog: RunLog,
    /// The last command paused for the chat's answer (§4 of the log's
    /// design): the status row's heartbeat.
    pub chat_pause: Option<ChatPause>,
    /// Since when what a run or the chat does next waits for the project
    /// ([`App::project_wait_seen`]).
    project_wait: Option<unread::ProjectWait>,
    /// When the last command ended: a person's command that ended while a
    /// pause for the chat stayed open has its `Last:` on the status row
    /// for [`LAST_SHOWN_FOR`], then the chat's heartbeat comes back.
    pub last_ended: Option<Instant>,
    /// The clock of the frame being drawn, set by the event loop each pass
    /// ([`App::set_frame_clock`]); `now` alone is the last input's time and
    /// stands still while nobody types. `None` in tests: `now` is the clock.
    pub frame_now: Option<Instant>,
    /// The notice row's text as last logged (a change is a `notice` row).
    last_logged_notice: Option<String>,
    last_load_error: Option<String>,
    /// When the notice that is true only while the project cannot be read
    /// was posted ([`unread`]): a good read takes that one away.
    unread_notice: Option<Instant>,
    pairs_key: Option<String>,
    pending_bracket: Option<char>,
    highlighter: Highlighter,
    run_awaiting: Option<Awaiting>,
    plan_before: Option<usize>,
    last_press: Option<Press>,
    held: Option<Held>,
    down: Option<Down>,
    last_mouse: Option<Instant>,
    /// The selection has moved since the start: the first screen's how-to
    /// (`Ready — ↑↓ …`) gives way to the selected row's sentence
    /// (docs/COCKPIT-WRAPPER-DESIGN.md §9.5).
    pub moved: bool,
    /// Counts every rebuild of [`App::rows`] (the tree's widest row is
    /// cached against it; a frame that rebuilt the rows is drawn again).
    pub rows_gen: u64,
    /// The widest tree row's need in columns, as last computed: for
    /// [`App::rows_gen`] and whether the Project view was shown
    /// (`crate::view::files_width`).
    pub rows_need: Option<(u64, bool, usize)>,
    /// The next frame is due only because a clock on screen moved (set by
    /// the event loop): nothing a row's words depend on changed since the
    /// last frame, so the cached widest row stands. False everywhere else —
    /// every other frame measures the rows again.
    pub labels_steady: bool,
    /// The start screen ([`start_view`]): down in an `App` made here.
    pub start: start_view::StartScreen,
}

fn os(s: impl Into<OsString>) -> OsString {
    s.into()
}

/// The argv `pending` is spawned with: as confirmed. `Err` for a `project
/// accept`, which starts only as an [`accept::Accepting`]: one kept from
/// before would go by what was read before.
pub fn spawn_argv(pending: &Pending) -> Result<Vec<OsString>, String> {
    match pending.act {
        Act::ProjectAccept => Err("an accept starts only by what was just read".into()),
        _ => Ok(pending.argv.clone()),
    }
}

/// A POSIX-shell-quoted rendering of an argv, for display only.
pub fn shell_line(argv: &[OsString]) -> String {
    argv.iter()
        .map(|a| {
            let s = a.to_string_lossy();
            let safe = !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
            if safe {
                s.into_owned()
            } else {
                format!("'{}'", s.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// An argv as a dialog shows it behind its command key
/// ([`crate::dialog::COMMAND_KEY`]): each path under `home` written with
/// `~` (`--target=~/code/cmark`), and the project's path written as its
/// folder's name when `title` already names the project (`project`: its
/// path and that name), then quoted as [`shell_line`] does.
pub fn shown_command(
    argv: &[OsString],
    home: Option<&Path>,
    project: Option<(&Path, &str)>,
) -> String {
    let path = |value: &str| -> String {
        if let Some((root, name)) = project {
            if Path::new(value) == root {
                return name.to_string();
            }
        }
        crate::rust_program::tilde(value, home)
    };
    argv.iter()
        .map(|a| {
            let s = a.to_string_lossy();
            let s = match s.split_once('=') {
                Some((flag, value)) if flag.starts_with("--") && value.starts_with('/') => {
                    format!("{flag}={}", path(value))
                }
                _ if s.starts_with('/') => path(&s),
                _ => s.into_owned(),
            };
            // `~` is shown bare: the line is read, not pasted.
            let safe = !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-~".contains(c));
            if safe {
                s
            } else {
                format!("'{}'", s.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether the awaited response file is there to resume from: a regular
/// file within the ledger cap, read as the CLI reads it
/// ([`harness_core::ledger::read_regular`]: never through a symlink, never
/// a FIFO, a device or a huge file on the UI thread), non-empty, that parses
/// as a JSON object.
pub fn response_present(path: &Path) -> bool {
    harness_core::ledger::read_regular(path, crate::preflight::MAX_LEDGER_FILE_BYTES).is_ok_and(
        |bytes| {
            !bytes.is_empty()
                && serde_json::from_slice::<serde_json::Value>(&bytes).is_ok_and(|v| v.is_object())
        },
    )
}

/// An unseeded attempt of the `external` provider no chat asked for: its
/// retry would pose a BLIND hand-off, which only the audited protocol may
/// answer (SAFE-3) — harness-core's one predicate
/// (docs/CHAT-PANE-DESIGN.md §4.2).
pub fn blind(r: &AttemptRecord) -> bool {
    harness_core::attempts::blind(r)
}

/// The digest of `unit`'s crate at `dir` as it is now, by the rule the
/// snapshot's [`crate::model::UnitView::crate_digest`] and every try's
/// record use ([`harness_core::program::crate_digest_of`]): the piece
/// holding `main` leaves out the two files the harness writes fresh before
/// every build, so their rewrite never reads as a change.
fn crate_digest_now(unit: &harness_core::plan::Unit, dir: &Path) -> Result<String, String> {
    harness_core::program::crate_digest_of(unit, dir)
        .map_err(|e| format!("its Rust could not be read: {e}"))
}

/// The finished tool's words when every piece, the program's start too, is
/// in Rust: the program is built by cargo alone.
pub const ALL_IN_RUST_WORDS: &str =
    "Done — every piece is in Rust; the program builds with cargo alone";

/// The finished tool's line: its words, then `inputs`, what the checks of the
/// whole program came to ("; 831 real-input runs agree with the C",
/// [`App::checks_end_words`]), then where the program was written when that
/// folder is up to date ("; written to ~/cmark-rust").
pub fn finished_line(done: &str, inputs: Option<&str>, written: Option<&str>) -> String {
    let mut line = done.to_string();
    for words in [inputs, written].into_iter().flatten() {
        line.push_str("; ");
        line.push_str(words);
    }
    line
}

/// The words [`finished_line`] drops first when the line does not fit.
pub const CARGO_ALONE_WORDS: &str = "; the program builds with cargo alone";

/// [`finished_line`] shortened until `fits` takes it: first without "the
/// program builds with cargo alone", then with the folder (after "written
/// to ", or the finish line's ", in ") cut in the middle, down to 12
/// characters; the shortest form when even that does not fit.
pub fn finished_line_in(line: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(line) {
        return line.to_string();
    }
    let shorter = line.replacen(CARGO_ALONE_WORDS, "", 1);
    if fits(&shorter) {
        return shorter;
    }
    // The finish line names its folder after ", in ".
    let lead = if shorter.starts_with(crate::next::FINISHED_LEAD) {
        ", in "
    } else {
        "; written to "
    };
    let Some(at) = shorter.rfind(lead) else {
        return shorter;
    };
    let (head, path) = shorter.split_at(at + lead.len());
    let mut room = path.chars().count();
    loop {
        let cut = format!("{head}{}", crate::rust_program::cut_middle(path, room));
        if fits(&cut) || room <= 12 {
            return cut;
        }
        room -= 1;
    }
}

impl App {
    /// Every piece of the plan is accepted in Rust and green, the one
    /// holding the program's `main` among them, and none is set aside (a
    /// unit that is no piece of the program apart): the program is built by
    /// cargo alone (as `harness state status` says it,
    /// [`harness_core::status::program_line`]).
    pub fn builds_with_cargo_alone(&self) -> bool {
        self.snapshot
            .units
            .iter()
            .any(|u| u.program_start().is_some())
            && !self.files.units.is_empty()
            && (self.snapshot.units.iter().zip(&self.files.units))
                .all(|(u, i)| i.state.in_rust() || !u.is_piece())
    }
}

/// Whether the try's turns are answered in files beside its questions, and so
/// found again by the same question. A model connected directly is called
/// for each turn anew.
fn is_hand_off(w: &harness_core::waiting::WaitingTry) -> bool {
    w.record.provider_kind == harness_core::attempts::EXTERNAL_KIND
}

/// What becomes of the turns of a try once it is dropped, when it is asked
/// again.
fn dropped_turns_words(w: &harness_core::waiting::WaitingTry) -> String {
    if is_hand_off(w) {
        return "Its answered turns stay: the same question, asked again the way this try was (in \
                the chat or on the command line), replays them at no cost."
            .into();
    }
    let kept = match w.not_judged {
        Some(_) => " The answer it keeps is not judged once it is dropped.",
        None => "",
    };
    format!(
        "Its answered turns stay on file, and are not used again: {} is connected directly, so \
         asked again, every turn is a new call.{kept}",
        harness_core::text::safe_line(&w.record.model)
    )
}

/// Why Retry refuses `r` under `providers`, if it does: a hand edit, an
/// unfinished attempt, a half-seeded record (CHK-13), a blind hand-off
/// (SAFE-3), a provider not on the list (SAFE-12).
pub fn retry_refusal(r: &AttemptRecord, providers: &[String]) -> Option<String> {
    if r.provider_kind == HUMAN_KIND {
        return Some("a hand edit has no run to retry".into());
    }
    if r.outcome == "in-progress" {
        return Some(format!("try {} is not finished", short_id(&r.id)));
    }
    if r.seeded_from.is_some() != r.steer_note.is_some() {
        return Some(format!(
            "try {} records only half of a note (its seed or its note): inconsistent, \
             not retried",
            short_id(&r.id)
        ));
    }
    if blind(r) {
        return Some(format!(
            "try {} waits for an answer only the audited protocol gives \
             (targets/tractor/handoff-tools) retries it",
            short_id(&r.id)
        ));
    }
    // A chat asked for it and answers its turns: its retry is the chat's to
    // ask for (docs/CHAT-PANE-DESIGN.md §3.4; §R4 CS-1).
    if r.requester.is_some()
        && (r.provider == EXTERNAL_PROVIDER || r.provider_kind == EXTERNAL_PROVIDER)
    {
        // harness-mcp retries only a steer attempt: an unseeded one is
        // steered from instead (§R5 S-NEW-3).
        return Some(format!(
            "try {} was asked for in chat and the chat answers its turns — ask the chat \
             {}",
            short_id(&r.id),
            if r.seeded_from.is_some() {
                "to retry it"
            } else if r.outcome == "truncated" {
                // Its answer was cut short: no Rust to start a note from.
                "to migrate the piece again"
            } else {
                "for a try changed with a note from it"
            }
        ));
    }
    if !providers.contains(&r.provider) {
        return Some(format!(
            "provider `{}` is not allowed — start with `--provider {}`",
            r.provider, r.provider
        ));
    }
    None
}

/// A run panel line's tone, for the log.
fn log_tone(t: Tone) -> runlog::Tone {
    match t {
        Tone::Plain => runlog::Tone::Plain,
        Tone::Good => runlog::Tone::Good,
        Tone::Bad => runlog::Tone::Bad,
        Tone::Warn => runlog::Tone::Warn,
        Tone::Dim => runlog::Tone::Dim,
    }
}

/// A chat pane line's tone, for the log.
fn chat_tone(t: chat::transcript::Tone) -> runlog::Tone {
    use chat::transcript::Tone as T;
    match t {
        T::You => runlog::Tone::You,
        T::Claude => runlog::Tone::Plain,
        T::Dim => runlog::Tone::Dim,
        T::Warn => runlog::Tone::Warn,
        T::Good => runlog::Tone::Good,
        T::Bad => runlog::Tone::Bad,
        T::Cockpit => runlog::Tone::Cockpit,
    }
}

fn notice(text: impl Into<String>) -> Option<Notice> {
    Some(Notice {
        text: text.into(),
        at: Instant::now(),
    })
}

impl App {
    /// A cockpit over what the first read found.
    pub fn new(config: Config, read: Read) -> App {
        let exe = std::env::current_exe().ok();
        let mut app = App::new_from(config, read, exe.as_deref());
        app.plan_report_notice();
        app
    }

    /// [`App::new`] for the cockpit binary at `exe` (`None`: not known):
    /// the `harness` the acts run is its own build when it is the one next
    /// to `exe` ([`speed_acts::same_build`]).
    pub(crate) fn new_from(config: Config, read: Read, exe: Option<&Path>) -> App {
        let files = files::build(&read.snapshot, &read.walk);
        let features = featmap::build(&read.snapshot, &files, &read.map, read.map_now.as_ref());
        let speed = crate::speed::build(&read.snapshot);
        let target = config.target.clone();
        let runlog = RunLog::open(&config.target, std::process::id());
        let holder = read.holder;
        let migrate_model = read.migrate_model;
        let migrate_turns = read.migrate_turns;
        let driver_repairs = read.driver_repairs;
        let harness_own_build = match (config.harness.as_deref(), exe) {
            (Some(harness), Some(exe)) => speed_acts::same_build(harness, exe),
            _ => false,
        };
        let mut app = App {
            config,
            snapshot: read.snapshot,
            walk: read.walk,
            files,
            features,
            speed,
            speed_rerun: None,
            selection: Selection::Project,
            expansion: Expansion::default(),
            rows: Vec::new(),
            back: Vec::new(),
            focus: Focus::Files,
            tree_offset: 0,
            scroll: 0,
            hscroll: 0,
            code_open: false,
            links: Vec::new(),
            link: None,
            mode: Mode::Normal,
            notice: None,
            plan_notice: None,
            run: None,
            chain_runs: Vec::new(),
            running: false,
            last: None,
            try_again: None,
            awaiting: Vec::new(),
            cut_short: BTreeMap::new(),
            pairs: Vec::new(),
            pairs_digest: None,
            pairs_unit: None,
            migrate_model,
            migrate_turns,
            driver_repairs,
            plan_run: None,
            recheck_run: None,
            checkup: None,
            setup: None,
            ask_run: None,
            last_not_moved: Vec::new(),
            last_spent: Vec::new(),
            last_not_known: None,
            plan_report: None,
            plan_record_failed: false,
            plan_report_noticed: false,
            source: None,
            code_cols: 0,
            layout: Layout::default(),
            hits: Vec::new(),
            mouse: true,
            palette: crate::theme::Palette::default(),
            theme_chosen: crate::theme::Chosen::default(),
            files_width: None,
            last_waiting: false,
            last_stopped: false,
            last_bad: false,
            write_draft: None,
            build_folder: None,
            trials: BTreeMap::new(),
            last_good: false,
            last_wraps: false,
            home: std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(PathBuf::from),
            project_waiting: None,
            harness_own_build,
            busy_probe: if cfg!(test) {
                || None
            } else {
                harness_oracle::perf_busy_now_words
            },
            tree_follow: true,
            view_follow: true,
            kept_edits: Vec::new(),
            features_draft: None,
            workloads_draft: None,
            config_draft: None,
            editing: features_edit::DraftKind::Features,
            kept_drafts: Vec::new(),
            not_adopted: None,
            leftovers: Vec::new(),
            notes: BTreeMap::new(),
            holder,
            holder_error: None,
            load_request: None,
            loading: false,
            end_to_read: false,
            diff_rows: None,
            now: Instant::now(),
            chat: Chat::new(
                Err("the chat is off".into()),
                &[],
                None,
                target,
                chat::runtime::Procs::default(),
            ),
            chat_on: false,
            chat_column: false,
            asks: asks::Asks::default(),
            input_pending: false,
            project: None,
            runlog,
            chat_pause: None,
            project_wait: None,
            last_ended: None,
            frame_now: None,
            last_logged_notice: None,
            last_load_error: None,
            unread_notice: None,
            pairs_key: None,
            pending_bracket: None,
            highlighter: Highlighter::new(),
            run_awaiting: None,
            plan_before: None,
            last_press: None,
            held: None,
            down: None,
            last_mouse: None,
            moved: false,
            rows_gen: 0,
            rows_need: None,
            labels_steady: false,
            start: start_view::StartScreen::default(),
        };
        app.plan_report_load();
        app.rebuild_rows();
        app.refresh_view(true);
        app
    }

    /// Post a transient notice (activity row 2).
    pub fn say(&mut self, text: impl Into<String>) {
        self.notice = notice(text);
    }

    // ----- the selection -------------------------------------------------

    /// The unit the selection belongs to.
    pub fn unit_view(&self) -> Option<&UnitView> {
        self.owning_unit(&self.selection)
            .and_then(|u| self.snapshot.units.get(u))
    }

    /// The selected attempt, when an attempt is selected.
    pub fn shown_attempt(&self) -> Option<&AttemptView> {
        match &self.selection {
            Selection::Attempt(_, id) => self.unit_view()?.attempt(id),
            _ => None,
        }
    }

    /// The crate the View's pairs read: an attempt's, else the unit crate.
    pub fn shown_crate(&self) -> Option<PathBuf> {
        match &self.selection {
            Selection::Attempt(..) => self.shown_attempt()?.crate_dir().map(Path::to_path_buf),
            _ => self.unit_view()?.crate_dir.clone(),
        }
    }

    /// The verdict of what is shown: an attempt's, else the unit's latest.
    pub fn shown_verdict(&self) -> Option<&Verdict> {
        match &self.selection {
            Selection::Attempt(..) => self.shown_attempt()?.verdict.as_ref(),
            _ => self.unit_view()?.verdict.as_ref(),
        }
    }

    /// A unit's View with its code still folded under its summary.
    pub fn code_folded(&self) -> bool {
        matches!(self.selection, Selection::Unit(_))
            && !self.code_open
            && self.unit_view().is_some()
    }

    /// The selected row, when it is shown.
    pub fn cursor(&self) -> Option<usize> {
        tree::row_of(&self.rows, &self.selection)
    }

    /// Flatten the tree again, its default folds taken from the snapshot
    /// and the tree's height as last drawn.
    pub(crate) fn rebuild_rows(&mut self) {
        self.rows_gen = self.rows_gen.wrapping_add(1);
        if self.in_project_view() {
            // A group starts open only when the map found no likely
            // program; one the person opened or folded stays so.
            let defaults = tree::Defaults {
                project_open: self.project_open_group(),
                ..self.expansion.defaults()
            };
            if self.expansion.set_defaults(defaults) {
                let sel = self.selection.clone();
                self.reveal_project_row(&sel);
            }
            self.rows = self.project_rows();
            return;
        }
        let changed = self.expansion.set_defaults(tree::defaults(
            &self.snapshot,
            &self.files,
            &self.features,
            self.layout.tree_page,
        ));
        // A new default never folds the selection away.
        if changed {
            tree::reveal(&mut self.expansion, &self.selection);
        }
        self.rows = tree::rows(
            &self.snapshot,
            &self.files,
            &self.features,
            &self.walk,
            &self.expansion,
        );
        // A project's tool: the row back to the Project view comes first.
        if self.project.is_some() {
            self.rows.insert(
                0,
                Row {
                    depth: 0,
                    kind: tree::RowKind::Node(Selection::ProjectHome),
                    expandable: false,
                    open: false,
                },
            );
        }
    }

    /// Select `sel` (revealing it), re-reading the View when it changed.
    pub fn select(&mut self, sel: Selection) {
        if sel == self.selection {
            return;
        }
        tree::reveal(&mut self.expansion, &sel);
        if self.in_project_view() {
            self.reveal_project_row(&sel);
        }
        self.selection = sel;
        self.moved = true;
        // "Open the tool you just accepted" lasts until the selection
        // moves: then the rules fall through to what still waits.
        if let Some(p) = self.project.as_mut() {
            p.just_accepted = None;
        }
        self.tree_follow = true;
        self.rebuild_rows();
        self.scroll = 0;
        self.hscroll = 0;
        self.code_open = false;
        self.link = None;
        self.refresh_view(false);
        // A function's source opens at the function (review USE-4) — on
        // selection only: a re-read keeps where the user scrolled (NEW-7).
        if let (Selection::Function(p, name), Some(_)) = (&self.selection, &self.source) {
            let line = self
                .files
                .file(p)
                .and_then(|f| f.functions.iter().find(|x| &x.name == name))
                .map_or(1, |x| x.line as usize);
            self.scroll = line.saturating_sub(1);
        }
    }

    /// A jump: the current selection goes onto the back stack.
    pub fn jump(&mut self, sel: Selection) {
        if sel != self.selection {
            self.back.push(self.selection.clone());
            self.select(sel);
        }
    }

    fn go_back(&mut self) -> bool {
        while let Some(prev) = self.back.pop() {
            if tree::exists(&self.snapshot, &self.files, &self.features, &prev) {
                self.select(prev);
                return true;
            }
        }
        false
    }

    fn move_rows(&mut self, by: isize) {
        self.moved = true;
        let selectable: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.selection().is_some())
            .map(|(i, _)| i)
            .collect();
        if selectable.is_empty() {
            return;
        }
        let here = self.cursor().unwrap_or(0);
        let at = selectable.partition_point(|i| *i < here);
        let target = (at as isize + by).clamp(0, selectable.len() as isize - 1) as usize;
        if let Some(sel) = self.rows[selectable[target]].selection().cloned() {
            self.select(sel);
        }
    }

    fn set_open(&mut self, sel: &Selection, open: bool) {
        self.expansion.set(sel, open);
        self.rebuild_rows();
    }

    fn next_unit(&mut self, forward: bool) {
        let n = self.snapshot.units.len();
        if n == 0 {
            return;
        }
        let here = self.owning_unit(&self.selection);
        let next = match (here, forward) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(u), true) => (u + 1).min(n - 1),
            (Some(u), false) => u.saturating_sub(1),
        };
        let id = self.snapshot.units[next].unit.id.clone();
        self.select(Selection::Unit(id));
    }

    // ----- reading -------------------------------------------------------

    /// Ask the event loop for a read of the ledger (folded with any request
    /// not yet started).
    pub fn request_load(&mut self, why: LoadWhy) {
        // The Project view reads its map itself, at once (it is small and
        // read whole); the 2 s tick reads nothing there.
        if self.in_project_view() {
            if why >= LoadWhy::Reaped {
                self.reload_project();
            }
            if why.by_key() {
                self.notice = notice("re-read");
            }
            return;
        }
        self.load_request = Some(self.load_request.map_or(why, |w| w.and(why)));
    }

    /// Re-read the ledger now, on this thread (the preflight, the snapshot,
    /// the walk): what a test does in place of the loader.
    pub fn reload(&mut self, pairs: bool) -> bool {
        self.load_request = None;
        let result = crate::load::read_tool(&self.config.target, self.config.tool.as_deref());
        self.on_loaded(result, if pairs { LoadWhy::Key } else { LoadWhy::Tick })
    }

    /// Serve the pending load request now, on this thread (tests).
    pub fn load_now(&mut self) -> bool {
        match self.load_request.take() {
            Some(why) => {
                let result =
                    crate::load::read_tool(&self.config.target, self.config.tool.as_deref());
                self.on_loaded(result, why)
            }
            None => false,
        }
    }

    /// A read finished: the selection is kept by key (a vanished node
    /// gives way to its parent); after a reaped command or `g` the shown
    /// crate is re-read too; the awaited responses are looked for. A failed
    /// read keeps the last snapshot and says why — once, until the reason
    /// changes (`g` always says it); that the project cannot be read stays
    /// on screen until a read succeeds ([`unread`]). `false` when it failed.
    pub fn on_loaded(&mut self, result: Result<Read, String>, why: LoadWhy) -> bool {
        // A tool's read that lands once the Project view is back is dropped:
        // opening the tool again reads it afresh.
        if self.in_project_view() {
            return true;
        }
        let read = match result {
            Ok(read) => read,
            Err(e) => {
                let asked = why.by_key();
                let new = self.last_load_error.as_deref() != Some(e.as_str());
                if self.last_load_error.replace(e.clone()).is_none() {
                    self.start_note_unread();
                }
                self.read_failed(&e, asked || new, asked);
                self.writers_now();
                self.project_wait_seen(self.screen_now());
                // A run that is on waits: what its end came to is kept, for
                // the chat too.
                self.run_read_landed();
                if why >= LoadWhy::Reaped && self.run_waits() {
                    self.run_read_failed();
                } else if why >= LoadWhy::Reaped {
                    self.chat_after_read(Some(&e));
                }
                self.cards_after_read();
                return false;
            }
        };
        self.read_is_good();
        self.project_wait_seen(self.screen_now());
        self.snapshot = read.snapshot;
        self.walk = read.walk;
        self.holder = read.holder;
        self.holder_error = None;
        if let Some(now) = read.now {
            self.takes(*now);
        }
        self.typed_moved();
        self.migrate_model = read.migrate_model;
        self.migrate_turns = read.migrate_turns;
        self.driver_repairs = read.driver_repairs;
        self.files = files::build(&self.snapshot, &self.walk);
        self.sync_chat_answering();
        self.features = featmap::build(
            &self.snapshot,
            &self.files,
            &read.map,
            read.map_now.as_ref(),
        );
        self.speed = crate::speed::build(&self.snapshot);
        self.selection =
            tree::surviving(&self.snapshot, &self.files, &self.features, &self.selection);
        // A finished (or vanished) attempt no longer awaits anything.
        let units = &self.snapshot.units;
        self.awaiting.retain(|aw| match &aw.attempt {
            Some(id) => units.iter().any(|u| {
                u.attempt(id)
                    .is_some_and(|a| a.record.outcome == "in-progress")
            }),
            None => true,
        });
        self.rebuild_rows();
        // The read after a command's end, or the first good one after that
        // read failed while a run waited for it.
        let reaped = why >= LoadWhy::Reaped || self.asks.reaped_unread;
        self.refresh_view(reaped);
        self.check_response();
        if let Some(n) = self.plan_before.take() {
            self.plan_notice = Some(plan_notice_words(n, self.snapshot.piece_count()));
        }
        if why.by_key() {
            self.notice = notice("re-read");
        }
        if reaped {
            self.inputs_last_in_full();
            self.chat_after_read(None);
        }
        self.chat_asks_later();
        self.cards_after_read();
        true
    }

    /// Read the writer lock's live holder now (the menu opens with it, a
    /// dialog confirms with it).
    pub fn refresh_holder(&mut self) {
        match harness_core::status::live_holder(&self.config.ledger()) {
            Ok(holder) => {
                self.holder = holder;
                self.holder_error = None;
            }
            // Fail closed: a lock file that cannot be read is not "free"
            // (review SAFE-10).
            Err(e) => {
                self.holder = None;
                self.holder_error = Some(e.to_string());
            }
        }
    }

    /// The key of what the View shows, as far as the snapshot tells: a
    /// change re-reads it (Accept never promotes unseen code; an outside C
    /// edit shows the stale label, an outside Rust edit the new code).
    fn view_key(&self) -> String {
        let unit = self.unit_view();
        let stale = unit.map_or_else(String::new, |u| {
            let stale: &[String] = self
                .snapshot
                .facts_state
                .as_ref()
                .map_or(&[], |s| &s.stale_paths);
            u.unit
                .files
                .iter()
                .filter(|f| stale.contains(f))
                .cloned()
                .collect::<Vec<_>>()
                .join(",")
        });
        let crate_part = match self.shown_attempt() {
            Some(a) => {
                let r = &a.record;
                format!("{}|{}|{}", r.outcome, r.turns.len(), r.candidate_digest)
            }
            None => unit.map_or_else(String::new, |u| {
                format!(
                    "{}|{:?}|{}|{:?}",
                    u.report.status, u.crate_digest, u.report.source_fresh, u.provenance
                )
            }),
        };
        format!("{:?}|{stale}|{crate_part}", self.selection)
    }

    /// Recompute what the View shows when the selection or its inputs
    /// changed (or `force`).
    pub fn refresh_view(&mut self, force: bool) {
        let key = self.view_key();
        if !force && self.pairs_key.as_ref() == Some(&key) {
            return;
        }
        self.build_view(key);
        let lines = self
            .source
            .iter()
            .flat_map(|s| s.lines.iter())
            .chain(self.pairs.iter().flat_map(|p| p.c.iter().chain(&p.rust)));
        self.code_cols = lines.map(code_width).max().unwrap_or(0);
        self.hscroll = self.hscroll.min(self.code_cols);
    }

    fn build_view(&mut self, key: String) {
        self.pairs_key = Some(key);
        self.pairs.clear();
        self.pairs_digest = None;
        self.pairs_unit = None;
        self.source = None;
        let sel = self.selection.clone();
        // C source: a file no unit owns, a header, an internal function.
        let source_of = match &sel {
            Selection::File(p) => {
                // An owned file with no function in its unit (a header) has
                // no pairs to show: its source (review NEW-10).
                let pairs = self.files.file(p).is_some_and(|f| {
                    matches!(f.state, FileState::Owned(_)) && f.functions.iter().any(|x| x.in_unit)
                });
                (!pairs).then(|| p.clone())
            }
            Selection::Function(p, name) => {
                let public = self
                    .files
                    .file(p)
                    .is_some_and(|f| f.functions.iter().any(|x| &x.name == name && x.in_unit));
                (!public).then(|| p.clone())
            }
            _ => None,
        };
        if let Some(path) = source_of {
            self.source = Some(self.read_source(&path));
            return;
        }
        let Some(u) = self.owning_unit(&sel) else {
            return;
        };
        let unit = &self.snapshot.units[u];
        let crate_dir = self.shown_crate();
        let mut raw = self.snapshot.pairs(unit, crate_dir.as_deref());
        match &sel {
            Selection::File(p) => {
                let names: Vec<String> = self
                    .files
                    .file(p)
                    .map(|f| {
                        f.functions
                            .iter()
                            .filter(|x| x.in_unit)
                            .map(|x| x.name.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                raw.retain(|pair| names.contains(&pair.symbol));
            }
            Selection::Function(_, name) => raw.retain(|pair| &pair.symbol == name),
            _ => {}
        }
        if !matches!(sel, Selection::Attempt(..)) {
            self.pairs_digest = unit.crate_digest.clone();
            self.pairs_unit = Some(unit.unit.id.clone());
        }
        let crate_name = crate_dir
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "its Rust".into());
        let scan = self.snapshot.hint("scan");
        self.pairs = raw
            .iter()
            .map(|p| pair_view(&mut self.highlighter, p, &crate_name, &scan))
            .collect();
        self.scroll = self.scroll.min(self.layout.total_rows);
    }

    /// A file's C source for the View: display-filtered by the view,
    /// highlighted, at most [`MAX_SOURCE_VIEW_BYTES`], a regular file only.
    fn read_source(&mut self, path: &str) -> SourceView {
        let full = self.config.target.join(path);
        let mut view = SourceView {
            path: path.to_string(),
            lines: Vec::new(),
            note: None,
        };
        let meta = match std::fs::metadata(&full) {
            Ok(m) => m,
            Err(e) => {
                view.note = Some(format!("{path}: {e}"));
                return view;
            }
        };
        if !meta.is_file() {
            view.note = Some(format!("{path} is not a regular file; not shown"));
            return view;
        }
        use std::io::Read as _;
        let mut bytes = Vec::new();
        let read = std::fs::File::open(&full)
            .and_then(|f| f.take(MAX_SOURCE_VIEW_BYTES).read_to_end(&mut bytes));
        if let Err(e) = read {
            view.note = Some(format!("{path}: {e}"));
            return view;
        }
        if meta.len() > MAX_SOURCE_VIEW_BYTES {
            view.note = Some(format!(
                "cut at {} KiB of {} KiB",
                MAX_SOURCE_VIEW_BYTES / 1024,
                meta.len() / 1024
            ));
        }
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        view.lines = self
            .highlighter
            .lines(Lang::C, &lines)
            .into_iter()
            .enumerate()
            .map(|(i, pieces)| CodeLine::Code {
                number: i + 1,
                pieces,
            })
            .collect();
        view
    }

    // ----- the running command ------------------------------------------

    /// Feed one message of the running command.
    pub fn on_child_msg(&mut self, msg: ChildMsg) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        let piece = run.pending.unit.clone();
        // The line as printed rides with the first row this message puts
        // in the log (docs/RUN-LOG-DESIGN.md §2).
        let mut raw: Option<String> = match &msg {
            ChildMsg::Event { line, .. } | ChildMsg::Stderr(line) => {
                Some(line.clone()).filter(|l| !l.is_empty())
            }
            ChildMsg::Eof(_) => None,
        };
        let log = &mut self.runlog;
        let mut push = |run: &mut RunPanel, tone: Tone, text: String| {
            log.push(
                runlog::Kind::Command,
                piece.as_deref(),
                text.clone(),
                raw.take().as_deref(),
                log_tone(tone),
            );
            run.lines.push(RunLine { tone, text });
            if run.lines.len() > MAX_RUN_LINES {
                run.lines.drain(..run.lines.len() - MAX_RUN_LINES);
            }
        };
        let ev = match msg {
            ChildMsg::Stderr(line) => {
                push(run, Tone::Dim, line);
                return;
            }
            ChildMsg::Eof(_) => return,
            // A `harness project …` command prints the command line's own
            // words: each line as it is, its last one the step. An accept
            // runs with events (its trial is read from them, never from
            // its sentences): its messages are those same lines, its trial
            // is kept for the run dialog, and the rest is not shown (its
            // error is on its stderr too).
            // The check-up: its checks kept for the stop's words, each
            // shown in the details by its own words (no command's name).
            ChildMsg::Event { event, .. } if run.act == Act::CheckUp => {
                if matches!(event, Event::Result { .. }) {
                    run.saw_result = true;
                }
                if let Some(c) = self.checkup.as_mut() {
                    if let Some(words) = c.read(&event) {
                        push(run, Tone::Plain, words);
                    }
                }
                return;
            }
            ChildMsg::Event { event, .. } if run.act.project().is_some() => {
                let line = match event {
                    Event::NotJson { line } => line,
                    Event::Message { text } => text,
                    Event::Other { k, line } => {
                        if k == "whole-program-trial" {
                            run.trial_event = Some(line);
                        }
                        return;
                    }
                    _ => return,
                };
                run.narrator
                    .on_event(&Event::NotJson { line: line.clone() });
                push(run, Tone::Plain, line);
                return;
            }
            ChildMsg::Event { event, .. } => event,
        };
        let step_before = run.narrator.step().to_string();
        run.narrator.on_event(&ev);
        run.collect.on_event(&ev);
        // A perf row written: read it now, so the Speed View shows the new
        // row (and what it was) without waiting for the next tick.
        let row_written = matches!(ev, Event::PerfRow { .. });
        match ev {
            Event::Header {
                schema,
                schema_version,
                ..
            } => {
                if schema != EVENTS_SCHEMA || schema_version > EVENTS_SCHEMA_VERSION {
                    push(
                        run,
                        Tone::Warn,
                        format!(
                            "events schema {schema} v{schema_version} is newer than this \
                             cockpit knows (v{EVENTS_SCHEMA_VERSION}); reading what it can"
                        ),
                    );
                }
            }
            Event::Message { text } => {
                // Only a change line counts: never the summary, the order
                // or the next step (`plan changed 5 units` was said of a
                // plan of 4 — the whole-journey check, item 4).
                if run.act == Act::Plan
                    && text.starts_with("plan: ")
                    && !text.starts_with("plan: no changes")
                    && !text.starts_with("plan: execution order")
                    && !text.starts_with("plan: next, ")
                {
                    run.plan_changes += 1;
                }
                // A model's answer cut short: the sentence that says what
                // to do, kept for its try.
                if let Some((_, rest)) = text
                    .split_once(": ")
                    .filter(|(_, rest)| rest.starts_with(harness_core::config::REPLY_CUT_SHORT))
                {
                    let mut c = rest.chars();
                    run.cut_short = c
                        .next()
                        .map(|f| f.to_uppercase().chain(c).collect::<String>());
                }
                push(run, Tone::Plain, text)
            }
            Event::TurnStart {
                attempt,
                index,
                kind,
                ..
            } => {
                if let Some(expected) = run.expect_attempt.take() {
                    if expected != attempt {
                        push(
                            run,
                            Tone::Warn,
                            format!(
                                "resumed run is on try {attempt}, not the awaited \
                                 {expected} — shown, not chased"
                            ),
                        );
                    }
                }
                push(
                    run,
                    Tone::Plain,
                    format!("turn {index} {kind} → …  ({attempt})"),
                );
            }
            Event::TurnEnd {
                index,
                kind,
                result,
                ..
            } => {
                let tone = if result == "green" {
                    Tone::Good
                } else {
                    Tone::Bad
                };
                push(run, tone, format!("turn {index} {kind} → {result}"));
            }
            Event::PerfRow {
                side,
                unit,
                workload,
                outcome,
                words,
            } => {
                let who = match (side.as_str(), unit) {
                    ("unit", Some(u)) => u,
                    ("program", _) => "the program as it stands".into(),
                    _ => "the C".into(),
                };
                let tone = if outcome == "behaves-differently" {
                    Tone::Bad
                } else {
                    Tone::Plain
                };
                push(run, tone, format!("{who} on {workload} — {words}"));
            }
            Event::Check {
                name,
                passed,
                detail,
                ..
            } => {
                let first = detail.lines().next().unwrap_or("");
                let (tone, mark) = if passed {
                    (Tone::Good, "✓")
                } else {
                    (Tone::Bad, "✗")
                };
                push(run, tone, format!("[check] {name} {mark} {first}"));
            }
            Event::Verdict { green, path, .. } => push(
                run,
                if green { Tone::Good } else { Tone::Bad },
                format!("check {} → {path}", if green { "GREEN" } else { "RED" }),
            ),
            Event::Attempt {
                id,
                outcome,
                promotion,
                ..
            } => {
                // `override` emits it only once the human attempt is
                // stored: the edit is in the ledger now.
                run.recorded = true;
                // The cut-short sentence said before it is this try's.
                if let Some(c) = &run.cut_short {
                    self.cut_short.insert(id.clone(), c.clone());
                }
                push(
                    run,
                    if outcome == "green" {
                        Tone::Good
                    } else {
                        Tone::Bad
                    },
                    format!("try {id} {outcome} ({promotion})"),
                )
            }
            Event::Promote {
                attempt, result, ..
            } => push(
                run,
                if result == "verified" {
                    Tone::Good
                } else {
                    Tone::Bad
                },
                format!("promote {attempt}: {result}"),
            ),
            Event::Awaiting {
                attempt,
                path,
                resume,
                request_key,
                ..
            } => {
                push(run, Tone::Warn, format!("awaiting response: {path}"));
                push(run, Tone::Dim, format!("  hint: {resume}"));
                // A run for the chat: its hand-off is the chat's to answer,
                // never the person's list (docs/CHAT-PANE-DESIGN.md §3.4).
                if run.argv.iter().any(|a| a == "--requester=chat") {
                    let tag = run.pending.chat.as_deref().cloned();
                    let turn = run.collect.turn;
                    let unit = run.pending.unit.clone().unwrap_or_default();
                    let label = run.narrator.label.clone();
                    self.chat_hand_off(attempt, request_key, tag, turn, unit, label);
                    return;
                }
                // Only a steer attempt's hand-off is this cockpit's to resume:
                // a blind one belongs to the audited protocol (SAFE-12).
                let steer = run
                    .argv
                    .iter()
                    .any(|a| a.to_string_lossy().starts_with("--steer="));
                if !steer {
                    return;
                }
                self.run_awaiting = Some(Awaiting {
                    attempt,
                    path: PathBuf::from(path),
                    argv: run.argv.clone(),
                    label: run.narrator.label.clone(),
                    resume_hint: resume,
                    response_present: false,
                });
            }
            Event::Error {
                kind,
                message,
                holder,
            } => {
                // A hand-off's pause is not an error (its words stay, plain).
                if kind == "awaiting" {
                    push(run, Tone::Dim, format!("awaiting: {message}"));
                } else {
                    push(run, Tone::Bad, format!("error ({kind}): {message}"));
                }
                if let Some(h) = holder {
                    push(
                        run,
                        Tone::Dim,
                        format!(
                            "  held by pid {} `{}` since {}",
                            h.pid.map_or("?".into(), |p| p.to_string()),
                            h.command,
                            h.started
                        ),
                    );
                }
            }
            Event::Result { exit, signal } => {
                run.saw_result = true;
                push(
                    run,
                    Tone::Dim,
                    match signal {
                        Some(sig) => format!("result: exit {exit} ({sig})"),
                        None => format!("result: exit {exit}"),
                    },
                );
            }
            Event::Other { k, line } => push(run, Tone::Dim, format!("[{k}] {line}")),
            Event::NotJson { line } => push(run, Tone::Warn, format!("? {line}")),
        }
        // An event that put no line on the screen but moved the narration
        // (a header the cockpit knows is silent): its step is its row.
        if let Some(raw) = raw.take() {
            let step = run.narrator.step();
            if step != step_before {
                self.runlog.push(
                    runlog::Kind::Command,
                    piece.as_deref(),
                    step.to_string(),
                    Some(&raw),
                    runlog::Tone::Dim,
                );
            }
        }
        if row_written {
            self.request_load(LoadWhy::Tick);
        }
    }

    /// A confirmed act was spawned.
    pub fn on_spawned(&mut self, pending: &Pending) {
        self.running = true;
        self.run_awaiting = None;
        self.try_again = None;
        self.plan_notice = None;
        if let Some(rerun) = self.rerun_of(pending) {
            self.speed_rerun = Some(rerun);
        }
        // The set-up after an Accept keeps what came before it in the
        // details: the Accept's words (what its trial found) and its scan's.
        let chain = self.setup.is_some() && matches!(pending.act, Act::Scan | Act::Plan);
        match self.run.take() {
            Some(before) if chain => self.chain_runs.push(before),
            _ if chain => {}
            _ => self.chain_runs.clear(),
        }
        self.run = Some(RunPanel {
            argv: pending.argv.clone(),
            lines: Vec::new(),
            exit: None,
            saw_result: false,
            expect_attempt: pending.expect_attempt.clone(),
            act: pending.act,
            recorded: false,
            cleanup: pending.cleanup.clone(),
            narrator: Narrator::new(&pending.label, &pending.argv),
            started: Instant::now(),
            plan_changes: 0,
            pending: pending.clone(),
            collect: asks::Collected::default(),
            log_from: self.runlog.serial(),
            status: None,
            trial_event: None,
            cut_short: None,
        });
        self.notice = None;
        // Who allowed it (docs/RUN-LOG-DESIGN.md §2): a dialog's button, or
        // the chat's continuation permission.
        let allowed = if pending.chat.as_ref().is_some_and(|t| t.permitted) {
            "allowed by the chat's continuation permission"
        } else if self.plan_run_spawns(pending) {
            "allowed by the plan run you confirmed"
        } else if self.start_chain_allowed(pending) {
            "allowed by Space on the start screen"
        } else if self.setup.is_some() && matches!(pending.act, Act::Scan | Act::Plan) {
            "allowed by the Accept you confirmed"
        } else if pending.act == Act::CheckUp {
            "by the cockpit, after the plan run stopped; it changes nothing"
        } else {
            "allowed by you"
        };
        self.runlog.push(
            runlog::Kind::Command,
            pending.unit.as_deref(),
            format!("{} — started ({allowed})", pending.label),
            Some(&shell_line(&pending.argv)),
            runlog::Tone::Plain,
        );
        self.end_chat_pause_for(pending);
        self.chat_spawned(pending);
    }

    /// The confirmed act could not be started (a hand edit stays kept):
    /// `t` offers it again.
    pub fn on_spawn_failed(&mut self, pending: Pending, why: &str) {
        // A chat act is answered, never offered again here: the chat asks
        // again (docs/CHAT-PANE-DESIGN.md §3.3).
        if let Some(tag) = pending.chat.as_deref() {
            self.chat_start_failed(tag, why);
            return;
        }
        // The plan run's own Accept or Re-check: the run stops, saying why
        // (the person's Accept stays on the try's row).
        if self.plan_run_spawns(&pending) {
            self.plan_run_spawn_failed(why);
            return;
        }
        // A piece's re-check of the run of them: said, and the run goes on.
        if self.recheck_spawn_failed(&pending, why) {
            return;
        }
        // A features save is not offered again with its text as it was: the
        // draft may move on; Continue saves what it holds (fix check N6).
        if let Some(kind) = features_edit::DraftKind::of_act(pending.act) {
            self.notice = notice(format!(
                "could not start the save: {why}; your {} draft is kept — the menu offers {}",
                kind.noun(),
                kind.continue_words()
            ));
            return;
        }
        self.notice = notice(if pending.act == Act::HandEdit {
            format!("could not start the command: {why}; the hand edit is kept — E offers it again")
        } else {
            format!("could not start the command: {why} — t tries again")
        });
        self.try_again = Some(pending);
    }

    /// The paths of every kept hand edit and editor leftover, for the exit
    /// message (and the signal path's mirror).
    pub fn kept_paths(&self) -> Vec<PathBuf> {
        self.kept_edits
            .iter()
            .map(|k| k.tmp.join("edit"))
            .chain(self.leftovers.iter().map(|t| t.join("edit")))
            // A features draft is its private dir: an editor's recovery
            // file (nano's .save, vim's swap) lands beside the draft (N3).
            .chain(self.features_draft.iter().map(|d| d.tmp.clone()))
            .chain(self.workloads_draft.iter().map(|d| d.tmp.clone()))
            .chain(self.config_draft.iter().map(|d| d.tmp.clone()))
            .chain(self.kept_drafts.iter().cloned())
            .collect()
    }

    fn forget_edit(&mut self, tmp: &Path) {
        self.kept_edits.retain(|k| k.tmp != tmp);
        // Its Try again would offer an edit that is gone (review NEW-8).
        if self
            .try_again
            .as_ref()
            .is_some_and(|p| p.cleanup.as_deref() == Some(tmp))
        {
            self.try_again = None;
        }
    }

    /// The spawned command is over (both pipes at EOF, reaped): say how it
    /// ended, and ask for a read of the ledger. Returns the hand-edit temp
    /// dir to remove — only when the override RECORDED the edit.
    pub fn on_child_exit(&mut self, status: ExitStatus) -> Option<PathBuf> {
        use std::os::unix::process::ExitStatusExt;
        self.running = false;
        if let Some(rerun) = self.speed_rerun.as_mut() {
            rerun.running = false;
        }
        // A Cancel dialog of the command that ended has nothing left to
        // stop: it closes, and its "Stop it" can never land on a later one
        // (review SAF-3).
        // Timed from now, not the last input: a press right after it is
        // swallowed, and a waiting Continue waits its quiet second first
        // (fix check N5).
        if matches!(&self.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel) {
            if let Mode::Dialog(c) = &self.mode {
                let title = c.title.clone();
                let piece = self.run.as_ref().and_then(|r| r.pending.unit.clone());
                self.runlog.push(
                    runlog::Kind::Dialog,
                    piece.as_deref(),
                    format!("{title} — the command ended"),
                    None,
                    runlog::Tone::Label,
                );
            }
            let kind = self.mode_kind();
            self.mode = Mode::Normal;
            let now = Instant::now();
            self.note_mode_change(kind, now);
            self.asks.last_press = Some(now);
            self.notice = notice("the command ended; nothing to stop");
        }
        let signal = status.signal().map(signal_name);
        let mut failed = false;
        if let Some(run) = self.run.as_mut() {
            // A run is never "done" when it failed (the newcomer's ten
            // minutes, finding 2): its exit and its first error line, here
            // and in the details.
            let problem = first_error_line(&run.lines);
            let with = |head: String| match &problem {
                Some(line) => format!("{head}: {line}"),
                None => head,
            };
            // A hand-off's pause (exit 1 with `awaiting response: <file>`,
            // or the `awaiting` event under --json) is the harness waiting
            // on purpose, never a failure.
            // A chat's run is the chat's to answer: its own words.
            let waiting = match (status.code(), &signal) {
                (Some(1), None) if run.pending.chat.is_none() => run
                    .narrator
                    .awaited_path()
                    .map(str::to_string)
                    .or_else(|| awaiting_file(&run.lines))
                    .map(|file| {
                        let again = match run.act.project() {
                            Some(_) => format!("run {} again", run.act.label()),
                            None => "choose Resume".to_string(),
                        };
                        waiting_words(&file, &again)
                    }),
                _ => None,
            };
            self.last_waiting = waiting.is_some();
            if run.act.project().is_some() {
                self.project_waiting = run.act.project().zip(waiting.clone());
            }
            // The details end a pause in one plain line, never "failed".
            let paused = match (status.code(), &signal) {
                (Some(1), None) => run
                    .narrator
                    .awaited_path()
                    .map(str::to_string)
                    .or_else(|| awaiting_file(&run.lines))
                    .map(|file| match &run.pending.chat {
                        Some(_) => format!(
                            "paused: waiting for the chat's answer to turn {} (the reply goes \
                             to {file})",
                            run.collect.turn.map_or("?".into(), |t| t.to_string())
                        ),
                        // The person's own hand-off: what to do with it too.
                        None => format!(
                            "paused: {}",
                            waiting
                                .clone()
                                .unwrap_or_else(|| format!("waiting for your answer — {file}"))
                        ),
                    }),
                _ => None,
            };
            let text = match (status.code(), &signal) {
                (_, Some(sig)) => format!("interrupted ({sig})"),
                _ if paused.is_some() => paused.clone().unwrap_or_default(),
                _ if waiting.is_some() => waiting.clone().unwrap_or_default(),
                (Some(code), _) if !run.saw_result && run.act.project().is_none() => {
                    format!("exited without result (exit {code})")
                }
                (Some(0), _) if problem.is_some() => with("done, with a problem".into()),
                (Some(0), _) => "exit 0".into(),
                // A real-inputs check that found a difference: its result,
                // never "failed" (a red check is no failed command).
                (Some(code), _) if run.narrator.inputs_differ(Some(code), None) => {
                    let c = run
                        .narrator
                        .inputs_counts()
                        .unwrap_or(crate::narrate::InputsCounts {
                            runs: 0,
                            identical: 0,
                            different: 0,
                            linked: true,
                        });
                    format!(
                        "exit {code}: {} — a result, not a failure",
                        crate::inputs::ending_words(c.runs, c.identical, c.different, c.linked)
                    )
                }
                // A write of the Rust program that did not match the C (or
                // did not build): nothing written, a result as well.
                (Some(code), _) if run.narrator.export_red(Some(code), None) => format!(
                    "exit {code}: {} — a result, not a failure",
                    run.narrator
                        .export_words(Some(code), None)
                        .unwrap_or_default()
                ),
                (Some(code), _) => with(format!("failed (exit {code})")),
                (None, None) => "ended".into(),
            };
            failed = waiting.is_none()
                && paused.is_none()
                && !run.narrator.red_result(status.code(), signal.as_deref())
                && (status.code() != Some(0) || problem.is_some());
            // The log's row: the exit as Details shows it, with the
            // duration; the raw exit beside it (docs/RUN-LOG-DESIGN.md §2).
            let took = crate::narrate::elapsed_words(run.started.elapsed());
            let exit_raw = match (&signal, status.code()) {
                (Some(sig), _) => format!("signal {sig}"),
                (None, Some(code)) => format!("exit {code}"),
                (None, None) => "ended".to_string(),
            };
            let exit_tone = if paused.is_some() {
                runlog::Tone::Notice
            } else if text == "exit 0" {
                runlog::Tone::Good
            } else {
                runlog::Tone::Warn
            };
            // A pause for the chat is one plain row: the harness's own lines
            // of it (the file it waits on, the command to run again, its
            // `error: awaiting …` and `exit 1`) go under the raw toggle,
            // and the exit row says the wait (docs/RUN-LOG-DESIGN.md §B,
            // 2026-11-27). The file keeps every line as it was.
            let chat_paused = paused.is_some() && run.pending.chat.is_some();
            let awaited = chat_paused
                .then(|| {
                    run.narrator
                        .awaited_path()
                        .map(str::to_string)
                        .or_else(|| awaiting_file(&run.lines))
                })
                .flatten();
            if let Some(file) = &awaited {
                fold_chat_pause(&mut self.runlog, run.log_from, file);
            }
            let (words, raw) = match &awaited {
                Some(_) => (
                    format!(
                        "waiting for the chat's answer to {}",
                        run.collect
                            .turn
                            .map_or_else(|| "its turn".to_string(), |t| format!("turn {t}"))
                    ),
                    format!("{exit_raw} · {text} ({took})"),
                ),
                None => (format!("{text} ({took})"), exit_raw),
            };
            self.runlog.push(
                runlog::Kind::Command,
                run.pending.unit.as_deref(),
                words,
                Some(&raw),
                exit_tone,
            );
            let ended = self.now.max(Instant::now());
            if chat_paused {
                self.chat_pause = Some(ChatPause {
                    since: ended,
                    turn: run.collect.turn,
                    piece: run.pending.unit.clone(),
                    logged: 0,
                    told: None,
                    kept: Duration::ZERO,
                    kept_since: None,
                    answers: Vec::new(),
                });
            }
            self.last_ended = Some(ended);
            run.exit = Some(text);
            run.status = Some((status.code(), signal.clone()));
            self.last = Some(run.narrator.last(
                status.code(),
                signal.as_deref(),
                run.started.elapsed(),
            ));
            self.last_stopped = run.narrator.sweep_stopped(status.code(), signal.as_deref());
            self.last_bad = run.narrator.red_result(status.code(), signal.as_deref());
            self.last_good = run.narrator.export_done(status.code(), signal.as_deref())
                || run.narrator.build_done(status.code(), signal.as_deref());
            self.last_wraps = matches!(run.pending.act, Act::WriteProgram | Act::BuildPrograms);
            if let Some(w) = &waiting {
                self.last = Some(format!("{} — {w}", run.narrator.label));
            } else if run.cut_short.is_some() && signal.is_none() {
                // A model's answer cut short: said in plain words; what to
                // do is on the card.
                self.last = Some(format!(
                    "{} — {CUT_SHORT_WORDS}; the piece's card (i) says what to do ({})",
                    run.narrator.label,
                    crate::narrate::elapsed_words(run.started.elapsed())
                ));
                // Read whole, on both rows: its way out is at its end.
                self.last_wraps = true;
            }
            // A project act's outcome is its exit and its words.
            if run.act.project().is_some() {
                let took = crate::narrate::elapsed_words(run.started.elapsed());
                let label = &run.narrator.label;
                self.last = Some(match (status.code(), &signal) {
                    _ if waiting.is_some() => {
                        format!("{label} — {}", waiting.clone().unwrap_or_default())
                    }
                    (_, Some(sig)) => format!("{label} — stopped ({sig}) ({took})"),
                    (Some(0), _) if problem.is_some() => format!(
                        "{label} — {} ({took}); c for details",
                        with("done, with a problem".into())
                    ),
                    (Some(0), _) => format!("{label} — done ({took}); c for details"),
                    (Some(code), _) => format!(
                        "{label} — {} ({took}); c for details",
                        with(format!("failed (exit {code})"))
                    ),
                    (None, None) => format!("{label} — ended ({took})"),
                });
            }
            let ending = run.narrator.ending(status.code(), signal.as_deref());
            // A chat act is never offered again here: the chat asks again
            // (docs/CHAT-PANE-DESIGN.md §3.3).
            // Nor a features save: its text and --expect are the draft's as
            // it was; the draft moves on, and Continue offers the save again
            // from what it holds (fix check P1).
            if ending == Ending::Locked
                && run.pending.chat.is_none()
                && features_edit::DraftKind::of_act(run.act).is_none()
            {
                // The same command, whole: its unit, attempt, note and hand
                // edit (review USE-2/ENG-1/SAFE-4). Its dialog re-checks
                // everything again at confirm.
                let mut again = run.pending.clone();
                again.cleanup = run.cleanup.clone();
                self.try_again = Some(again);
            }
            if run.act == Act::Plan && ending == Ending::Done {
                self.plan_before = Some(run.plan_changes);
            }
            // A dropped try is nobody's hand-off any more, the chat's
            // included.
            if run.act == Act::DropTry && ending == Ending::Done {
                if let Some(id) = &run.pending.attempt {
                    self.asks.table.remove(id);
                }
            }
            // A try accepted: the cursor goes back to its piece's row, where
            // the next step is (the checker's walk of 2026-12-15 was left on
            // the try's row after a changed try was accepted).
            if run.act == Act::Accept && ending == Ending::Done {
                if let Selection::Attempt(u, _) = &self.selection {
                    self.selection = Selection::Unit(u.clone());
                }
            }
        }
        // The set-up after an Accept: a failed scan stops it there, the
        // plan ends it.
        if let Some(act) = self.run.as_ref().map(|r| r.act) {
            self.setup_ended(act, status.success() && !failed);
        }
        if let Some(aw) = self.run_awaiting.take() {
            // One entry per awaited attempt.
            self.awaiting.retain(|o| o.attempt != aw.attempt);
            self.awaiting.push(aw);
        }
        self.chat_reaped(status);
        let mut remove = None;
        // The features Edit's save: saved → its draft goes; refused → kept.
        if let Some((kind, saved)) = self.run.as_ref().and_then(|r| {
            features_edit::DraftKind::of_act(r.act)
                .map(|k| (k, r.pending.stdin.clone().unwrap_or_default()))
        }) {
            remove = self.features_save_ended(kind, status.success(), &saved);
        }
        if let Some(run) = self.run.as_mut() {
            if let (Act::HandEdit, Some(tmp)) = (run.act, run.cleanup.take()) {
                if run.recorded {
                    self.kept_edits.retain(|k| k.tmp != tmp);
                    if let Some(t) = self.try_again.as_mut() {
                        t.cleanup = None;
                    }
                    remove = Some(tmp);
                } else {
                    run.lines.push(RunLine {
                        tone: Tone::Warn,
                        text: format!(
                            "the override recorded nothing; the hand edit is kept in {} — E \
                             offers it again",
                            tmp.join("edit").display()
                        ),
                    });
                }
            }
        }
        // The first steps' Accept is answered, a warning beside it or not.
        if (self.run.as_ref())
            .is_some_and(|r| r.act == Act::ProjectAccept && r.pending.chat.is_none())
            && status.success()
        {
            self.start_accepted();
        }
        // An Accept that succeeded: the new tool is the Next step and the
        // row selected (the newcomer's ten minutes, finding 5).
        let accepted = self
            .run
            .as_ref()
            .filter(|r| r.act == Act::ProjectAccept && status.success() && !failed)
            .and_then(|r| r.pending.unit.clone());
        // The tool is as that accept left it: before the read that follows,
        // which may fail.
        if let (Some(id), Some(p)) = (&accepted, self.project.as_mut()) {
            p.just_accepted = Some(id.clone());
            p.takes_tool(id, project_view::ToolNow::read(&self.config.target, id));
        }
        // What its trial found, kept for the run dialog, and said in its
        // ending words: on and how it is run, or off and why.
        if let (Some(id), Some(run)) = (&accepted, self.run.as_ref()) {
            let trial = run
                .trial_event
                .as_deref()
                .and_then(|line| typed_ask::Trial::from_event(id, line));
            let ending = self.accept_ending(id, trial.as_ref());
            self.trial_seen(id, trial);
            self.start_trial_seen(id);
            if let (Some(end), Some(last)) = (ending, self.last.as_mut()) {
                if let Some(head) = last.strip_suffix("; c for details") {
                    *last = format!("{head}: {end}; c for details");
                }
            }
        }
        self.end_to_read = true;
        self.request_load(LoadWhy::Reaped);
        // Confirmed in the cockpit (never a chat's): the tool's scan and
        // plan follow by themselves.
        let by_person = self.run.as_ref().is_some_and(|r| r.pending.chat.is_none());
        if let Some(id) = accepted.as_ref().filter(|_| by_person) {
            self.setup_after_accept(id);
        }
        if let Some(id) = accepted {
            // An accepted program's row is its tool's row.
            if let Some(sel) = [Selection::Program(id.clone()), Selection::Tool(id)]
                .into_iter()
                .find(|sel| crate::tree::row_of(&self.rows, sel).is_some())
            {
                self.selection = sel;
            }
        }
        // The check-up after a plan run stopped: the stop's words say
        // what it found (a thing missing is no failed command).
        if self.run.as_ref().is_some_and(|r| r.act == Act::CheckUp) {
            self.checkup_ended(status);
            return remove;
        }
        if failed {
            self.offer_adoption_after_failure();
        }
        remove
    }

    fn check_response(&mut self) {
        for aw in &mut self.awaiting {
            aw.response_present = response_present(&aw.path);
        }
    }

    /// The 2 s watcher: while a command runs or a hand-off is outstanding,
    /// ask for a read (on the loader), and while a run (or a request of the
    /// chat's that came to it) waits for a project that cannot be read. It
    /// starts no command.
    pub fn tick(&mut self) {
        // The writer lock is held elsewhere, or could not be read, and the start
        // screen is up: whether that is over, which no read here would say.
        let locked = self.holder.is_some() || self.holder_error.is_some();
        if self.start.up && !self.running && locked {
            self.refresh_holder();
        }
        // What waits for the project (a run, a request of the chat) is read
        // for by one read at a time: reads never pile up, however long each
        // takes. None more for a run that is stopping: the one on its way
        // ends it.
        let waits = self.run_waits() || (!self.asks.later.is_empty() && self.unread().is_some());
        let reading = self.load_request.is_some() || self.loading;
        if waits && (reading || self.run_stops()) {
            return;
        }
        if self.running || !self.awaiting.is_empty() {
            self.request_load(LoadWhy::Tick);
        }
        // Chat hand-offs held after a read that failed: keep reading — the
        // gates of the chat's next request refuse until one lands
        // (docs/CHAT-PANE-DESIGN.md §3.3).
        if !self.asks.table.is_empty() && self.last_load_error.is_some() {
            self.request_load(LoadWhy::Tick);
        }
        if waits {
            self.request_load(LoadWhy::Tick);
        }
    }

    // ----- the argv of every act ------------------------------------------

    fn harness_argv(&self, rest: &[OsString]) -> Result<Vec<OsString>, String> {
        let harness = self
            .config
            .harness
            .as_ref()
            .ok_or("no `harness` binary found (PATH, or --harness <path>): read-only")?;
        let mut argv = vec![harness.clone().into_os_string(), os("--json")];
        let target = self.target_arg();
        for arg in rest {
            argv.push(arg.clone());
            // The tool travels with the target, attached, right after it.
            if *arg == target {
                if let Some(tool) = &self.config.tool {
                    argv.push(os(format!("--tool={tool}")));
                }
            }
        }
        Ok(argv)
    }

    fn target_arg(&self) -> OsString {
        let mut arg = os("--target=");
        arg.push(&self.config.target);
        arg
    }

    fn with_sandbox_flag(&self, mut argv: Vec<OsString>) -> Vec<OsString> {
        if self.config.allow_unsandboxed {
            argv.push(os("--allow-unsandboxed"));
        }
        argv
    }

    /// The argv of an act on the project, a unit (by id) or one of its
    /// attempts, or why it is not available — the ONE argv builder: the
    /// menu, the accelerators and the dialogs all use it, and no tree path
    /// ever enters it.
    pub fn act_argv(
        &self,
        act: Act,
        unit: Option<&str>,
        attempt: Option<&str>,
        note: Option<&str>,
    ) -> Result<Pending, String> {
        if self.running {
            return Err("a command is running (x cancels it)".into());
        }
        // A question open (`confirm_gate` applies the same guard again).
        if let Some(why) = self.question_guard(act, unit, false) {
            return Err(why);
        }
        self.act_argv_unchecked(act, unit, attempt, note)
    }

    /// [`App::act_argv`] without its running-command gate: a chat's request
    /// waits for the running command (docs/CHAT-PANE-DESIGN.md §3.2) —
    /// Review and confirm keep one command at a time.
    pub(crate) fn act_argv_unchecked(
        &self,
        act: Act,
        unit: Option<&str>,
        attempt: Option<&str>,
        note: Option<&str>,
    ) -> Result<Pending, String> {
        // Ids reach the argv as positionals: plain path segments only.
        for id in [unit, attempt].into_iter().flatten() {
            if !harness_core::plan::is_clean_segment(id) {
                return Err(format!("{id:?} is not a plain id; not passed to a command"));
            }
        }
        // As the command itself would refuse it, in its words. Not what takes
        // something back: a waiting try, or an accepted speed.
        if !matches!(act, Act::DropTry | Act::UnacceptSpeed) {
            if let Some(why) = unit.and_then(|id| self.no_piece_refusal(id)) {
                return Err(why);
            }
        }
        let find_unit = || -> Result<&UnitView, String> {
            let id = unit.ok_or("no piece")?;
            self.snapshot
                .unit(id)
                .ok_or_else(|| format!("piece {id} is gone"))
        };
        let find_attempt = || -> Result<(&UnitView, &AttemptView), String> {
            let u = find_unit()?;
            let id = attempt.ok_or("select a try first")?;
            // The cockpit's own callers name a try it listed: missing now,
            // it was removed since. (A chat's try it never had is refused
            // before this, with the piece's tries named.)
            u.attempt(id)
                .map(|a| (u, a))
                .ok_or_else(|| format!("try {id} is gone"))
        };
        let pending = |argv, label: String, unit: Option<&str>, attempt: Option<&str>| Pending {
            stdin: None,
            accept: None,
            act,
            argv,
            label,
            unit: unit.map(str::to_string),
            attempt: attempt.map(str::to_string),
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        };
        match act {
            // The Project view builds its own (`app::project_view`).
            Act::ProjectMap | Act::ProjectAsk | Act::ProjectAccept => {
                Err("a project act is built by the project view".into())
            }
            Act::Scan | Act::Plan | Act::Detect => {
                let sub = match act {
                    Act::Scan => "scan",
                    Act::Plan => "plan",
                    _ => "detect",
                };
                let argv = self.harness_argv(&[os(sub), self.target_arg()])?;
                let label = if act == Act::Plan {
                    self.plan_label().to_string()
                } else {
                    act.label().to_string()
                };
                Ok(pending(argv, label, None, None))
            }
            Act::SaveFeatures => Err("saved from the features Edit only".into()),
            Act::SaveWorkloads => Err("saved from the workloads Edit only".into()),
            Act::Measure | Act::MeasureProgram | Act::MeasureMore | Act::MeasureC => {
                let (argv, label) = self.measure_argv(act, unit)?;
                Ok(pending(argv, label, unit, None))
            }
            Act::SetBudget | Act::AcceptSpeed | Act::UnacceptSpeed => {
                let (argv, label) = self.budget_argv(act, unit, note)?;
                Ok(pending(argv, label, unit, None))
            }
            Act::MapFeatures => {
                let argv = self.with_sandbox_flag(self.harness_argv(&[
                    os("features"),
                    os("map"),
                    self.target_arg(),
                ])?);
                Ok(pending(argv, act.label().to_string(), None, None))
            }
            Act::CheckInputs => {
                if let Some(why) = self.inputs_not_yet() {
                    return Err(why);
                }
                let argv = self.with_sandbox_flag(self.harness_argv(&[
                    os("inputs"),
                    os("check"),
                    self.target_arg(),
                ])?);
                Ok(pending(argv, act.label().to_string(), None, None))
            }
            Act::WriteProgram => Ok(pending(
                self.write_argv()?,
                crate::rust_program::RUN_LABEL.to_string(),
                None,
                None,
            )),
            Act::BuildPrograms => Ok(pending(
                self.build_argv()?,
                crate::both_programs::RUN_LABEL.to_string(),
                None,
                None,
            )),
            // It needs no project: no target.
            Act::CheckUp => Ok(pending(
                self.harness_argv(&[os("doctor")])?,
                checkup::LABEL.to_string(),
                None,
                None,
            )),
            Act::RecheckBehind => {
                let n = self.behind_pieces().len();
                if n == 0 {
                    return Err("every piece in Rust is checked on the program as it stands".into());
                }
                let argv = self.with_sandbox_flag(self.harness_argv(&[
                    os("verify"),
                    os("--behind"),
                    self.target_arg(),
                ])?);
                Ok(pending(
                    argv,
                    format!("Re-check {}", pieces_words(n)),
                    None,
                    None,
                ))
            }
            Act::MeasureTestProgram => {
                let u = find_unit()?;
                let argv = self.with_sandbox_flag(self.harness_argv(&[
                    os("gen-driver"),
                    os(&u.unit.id),
                    os("--measure-again"),
                    self.target_arg(),
                ])?);
                Ok(pending(
                    argv,
                    format!("Measure {}'s test program", u.unit.id),
                    Some(&u.unit.id),
                    None,
                ))
            }
            Act::Verify => {
                let u = find_unit()?;
                if let Some(why) = &u.stops_a_check {
                    return Err(why.clone());
                }
                let argv = self.with_sandbox_flag(self.harness_argv(&[
                    os("verify"),
                    os(&u.unit.id),
                    self.target_arg(),
                ])?);
                Ok(pending(
                    argv,
                    format!("Re-check {}", u.unit.id),
                    Some(&u.unit.id),
                    None,
                ))
            }
            Act::Accept => {
                let (u, a) = find_attempt()?;
                let r = &a.record;
                if r.outcome != "green" || a.last_result() != "green" {
                    return Err(format!(
                        "try {} is {} — only a green try can be accepted",
                        short_id(&r.id),
                        r.outcome
                    ));
                }
                if !a.bound {
                    return Err(format!(
                        "try {} was made for an older version of its C or plan — a new try is needed",
                        short_id(&r.id)
                    ));
                }
                if let Some(why) = &a.waits_for_a_yes {
                    return Err(format!("try {} cannot be accepted: {why}", short_id(&r.id)));
                }
                if let Some(why) = u.no_new_rust() {
                    return Err(why);
                }
                let replace =
                    r.promoted || matches!(u.report.status.as_str(), "verified" | "merged");
                let mut rest = vec![os("promote"), os(&u.unit.id), os(&r.id), self.target_arg()];
                if replace {
                    rest.push(os("--replace"));
                }
                // The label the person chose (fix 19 of the newcomer walk):
                // an earlier Rust is gone back to, not accepted.
                let label = if u.earlier_rust(a) {
                    format!("Go back to {}", short_id(&r.id))
                } else {
                    format!("Accept {} as {}'s Rust", short_id(&r.id), u.unit.id)
                };
                Ok(pending(
                    self.with_sandbox_flag(self.harness_argv(&rest)?),
                    label,
                    Some(&u.unit.id),
                    Some(&r.id),
                ))
            }
            Act::Modify => {
                let (u, a) = find_attempt()?;
                let r = &a.record;
                // A piece that stays C: `harness migrate` refuses it.
                if let Some(why) = &u.cannot_move {
                    return Err(why.clone());
                }
                if let Some(why) = u.no_new_rust() {
                    return Err(why);
                }
                if r.outcome == "in-progress" {
                    return Err(format!("try {} is not finished", short_id(&r.id)));
                }
                if !a.bound {
                    return Err(format!(
                        "try {} was made for an older version of its C or plan — it cannot be changed with a \
                         note",
                        short_id(&r.id)
                    ));
                }
                if a.candidate.is_none() || a.verdict.is_none() {
                    return Err(format!(
                        "try {} has no Rust and check to revise",
                        short_id(&r.id)
                    ));
                }
                let note = note.ok_or("no note")?;
                let provider = self
                    .config
                    .providers
                    .first()
                    .ok_or(crate::model::NO_PROVIDER)?;
                let mut from = os("--from=");
                from.push(&r.id);
                let mut steer = os("--steer=");
                steer.push(note);
                // The model the dialog names is the one that runs: pinned
                // from the last read, never re-chosen by a harness.toml edited
                // meanwhile (review NEW-3).
                let rest = vec![
                    os("migrate"),
                    os(&u.unit.id),
                    self.target_arg(),
                    os("--no-promote"),
                    os(format!("--provider={provider}")),
                    os(format!("--model={}", self.migrate_model)),
                    from,
                    steer,
                ];
                let mut p = pending(
                    self.with_sandbox_flag(self.harness_argv(&rest)?),
                    format!("Modify {}", short_id(&r.id)),
                    Some(&u.unit.id),
                    Some(&r.id),
                );
                p.note = Some(note.to_string());
                Ok(p)
            }
            Act::Retry => {
                let (u, a) = find_attempt()?;
                let r = &a.record;
                if let Some(why) = &u.cannot_move {
                    return Err(why.clone());
                }
                if let Some(why) = u.no_new_rust() {
                    return Err(why);
                }
                if let Some(why) = retry_refusal(r, &self.config.providers) {
                    return Err(why);
                }
                let rest = self.retry_rest(&u.unit.id, r);
                Ok(pending(
                    self.with_sandbox_flag(self.harness_argv(&rest)?),
                    format!("Retry {}", short_id(&r.id)),
                    Some(&u.unit.id),
                    Some(&r.id),
                ))
            }
            Act::Resume => {
                let id = attempt.ok_or("select the paused try first")?;
                let aw = self
                    .awaiting
                    .iter()
                    .find(|aw| aw.attempt.as_deref() == Some(id))
                    .ok_or_else(|| {
                        format!("try {id} is not waiting for an answer this cockpit asked for")
                    })?;
                let in_progress = self.snapshot.units.iter().any(|u| {
                    u.attempt(id)
                        .is_some_and(|a| a.record.outcome == "in-progress")
                });
                if !in_progress {
                    return Err(format!("try {id} is no longer in progress"));
                }
                // A test program's own try goes on: it is what is asked for.
                if let Some(why) = (self.snapshot.units.iter())
                    .find(|u| u.attempt(id).is_some())
                    .and_then(|u| u.no_new_rust())
                {
                    return Err(why);
                }
                if !response_present(&aw.path) {
                    return Err(format!(
                        "no response yet at {} (it must be a JSON object)",
                        aw.path.display()
                    ));
                }
                let mut p = pending(
                    aw.argv.clone(),
                    format!("Resume {}", short_id(id)),
                    unit,
                    Some(id),
                );
                p.expect_attempt = Some(id.to_string());
                Ok(p)
            }
            // The harness sets the try aside; the cockpit writes nothing.
            Act::DropTry => {
                let u = find_unit()?;
                let id = attempt.ok_or("select the waiting try first")?;
                if !u.waiting.iter().any(|w| w.record.id == id) {
                    return Err(format!("try {} is not waiting", short_id(id)));
                }
                let rest = vec![
                    os("drop-try"),
                    os(&u.unit.id),
                    os(format!("--attempt={id}")),
                    self.target_arg(),
                ];
                Ok(pending(
                    self.harness_argv(&rest)?,
                    format!("Drop try {} of {}", short_id(id), u.unit.id),
                    Some(&u.unit.id),
                    Some(id),
                ))
            }
            Act::HandEdit => Err("the hand edit is prepared by the editor flow".into()),
            Act::MakeFaster => self.faster_argv(find_unit()?, attempt),
            Act::Revise => self.revise_argv(find_unit()?, attempt),
            Act::Migrate | Act::GenDriver | Act::Continue => {
                Err("only the chat asks for this act".into())
            }
        }
    }

    /// Why nothing is run on `unit`: it is no piece of the program
    /// ([`UnitView::no_piece_refusal`]). Every act on a piece asks this, the
    /// chat's own too.
    pub(crate) fn no_piece_refusal(&self, unit: &str) -> Option<String> {
        self.snapshot.unit(unit)?.no_piece_refusal.clone()
    }

    /// A record's own run shape — `migrate <unit> --target=… --no-promote
    /// --retry` with its provider, model, seed and note, and its label:
    /// without the label the CLI would derive another attempt's id (§R4
    /// CS-1).
    pub(crate) fn retry_rest(&self, unit: &str, r: &AttemptRecord) -> Vec<OsString> {
        let mut rest = vec![
            os("migrate"),
            os(unit),
            self.target_arg(),
            os("--no-promote"),
            os("--retry"),
            os(format!("--provider={}", r.provider)),
            os(format!("--model={}", r.model)),
        ];
        if let (Some(seed), Some(note)) = (&r.seeded_from, &r.steer_note) {
            rest.push(os(format!("--from={seed}")));
            rest.push(os(format!("--steer={note}")));
        }
        if let Some(requester) = &r.requester {
            rest.push(os(format!("--requester={requester}")));
        }
        rest
    }

    /// The override argv for a staged hand edit in `stage`, with its note
    /// attached as ONE element (`--note=<text>`: a note may start with `-`).
    pub fn hand_edit_argv(
        &self,
        unit: &str,
        stage: &Path,
        tmp: PathBuf,
        note: Option<&str>,
    ) -> Result<Pending, String> {
        let mut rest = vec![
            os("override"),
            os(unit),
            stage.as_os_str().to_owned(),
            self.target_arg(),
        ];
        if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
            let mut arg = os("--note=");
            arg.push(note);
            rest.push(arg);
        }
        Ok(Pending {
            stdin: None,
            accept: None,
            act: Act::HandEdit,
            argv: self.with_sandbox_flag(self.harness_argv(&rest)?),
            label: format!("Record the hand edit of {unit}"),
            unit: Some(unit.to_string()),
            attempt: None,
            cleanup: Some(tmp),
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        })
    }

    /// The unit and crate a hand edit of the selection would edit.
    pub fn hand_edit_target(&self) -> Result<(String, PathBuf), String> {
        if self.running {
            return Err("a command is running".into());
        }
        self.harness_argv(&[])?;
        let unit = self.unit_view().ok_or("no piece")?;
        if self.chat_answering(&unit.unit.id) {
            return Err(self.chat_has_piece());
        }
        if let Some(why) = &unit.no_piece_refusal {
            return Err(why.clone());
        }
        if let Some(why) = unit.no_new_rust() {
            return Err(why);
        }
        let dir = self
            .shown_crate()
            .ok_or("nothing to edit: it has no Rust yet")?;
        if !handedit::editable(&dir) {
            return Err(
                "its Rust is not in the two files a hand edit changes (src/logic.rs and src/ffi.rs)".into(),
            );
        }
        // The unit crate: a hand edit of code the harness does not know
        // would record all of it as a human's (review SAFE-9). From the last
        // read here (the menu is built on every key: no hashing); the crate
        // is re-checked on disk when the edit starts (`hand_edit_fresh`).
        if !matches!(self.selection, Selection::Attempt(..)) {
            if let Some(e) = &self.last_load_error {
                return Err(format!(
                    "the project could not be read ({}) — nothing is edited until it reads",
                    self.reason_line(e)
                ));
            }
            let known = self
                .snapshot
                .units
                .iter()
                .position(|u| u.unit.id == unit.unit.id)
                .and_then(|i| self.files.units.get(i))
                .is_some_and(|i| i.known_code);
            if !known {
                return Err(format!(
                    "{}'s Rust holds code the harness does not know — record it with `harness \
                     override` or restore it first (see Help)",
                    unit.unit.id
                ));
            }
        }
        Ok((unit.unit.id.clone(), dir))
    }

    /// The unit crate as it is NOW, before a hand edit copies it: it passes
    /// the preflight's crate checks (regular files within the cap, no link —
    /// never a hash of a FIFO on the UI thread, review N2-1), and its content
    /// hash is still the one the last read judged known.
    pub fn hand_edit_fresh(&self, dir: &Path) -> Result<(), String> {
        if matches!(self.selection, Selection::Attempt(..)) {
            return Ok(());
        }
        crate::preflight::check_crate(dir)
            .map_err(|why| format!("its Rust cannot be read safely: {why}"))?;
        let unit = self.unit_view().ok_or("no piece")?;
        let now = crate_digest_now(&unit.unit, dir)?;
        if unit.crate_digest.as_deref() != Some(now.as_str()) {
            return Err("its Rust changed on disk since the cockpit read it — press g".into());
        }
        Ok(())
    }

    /// Whether `d` can compare `a` with the provenance attempt.
    pub fn diff_available(&self, unit: &UnitView, a: &AttemptView) -> bool {
        unit.provenance.attempt().is_some_and(|p| {
            p != a.record.id && unit.attempt(p).is_some_and(|b| b.crate_dir().is_some())
        }) && a.crate_dir().is_some()
    }

    fn diff(&self) -> Result<Mode, String> {
        let unit = self.unit_view().ok_or("no piece")?;
        let shown = self.shown_attempt().ok_or("select a try to compare")?;
        let base_id = unit
            .provenance
            .attempt()
            .ok_or("no single try is recorded as the source of the Rust in use")?;
        let base = unit
            .attempt(base_id)
            .and_then(AttemptView::crate_dir)
            .ok_or_else(|| format!("try {base_id} has no Rust"))?;
        let this = shown
            .crate_dir()
            .ok_or_else(|| format!("try {} has no Rust", shown.record.id))?;
        let mut lines = diff_crates((base, base_id), (this, &shown.record.id));
        if lines.is_empty() {
            lines.push("the Rust sources are identical".into());
        }
        Ok(Mode::Diff {
            scroll: 0,
            lines,
            title: format!("{} vs provenance {base_id}", shown.record.id),
        })
    }

    // ----- dialogs ---------------------------------------------------------

    /// Make the test program's dialog (§9.4): what the chat writes, what the
    /// judge does with it, what is written.
    fn gen_driver_words(&self, p: &Pending, unit: &str) -> (String, Vec<String>) {
        let model = p
            .argv
            .iter()
            .find_map(|a| {
                a.to_string_lossy()
                    .strip_prefix("--model=")
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let calls = self.driver_calls(unit);
        let mut body = vec![
            format!(
                "The chat writes a small C program that calls {calls} with chosen inputs and \
                 prints what comes back. The judge runs it against the C to check it works, then \
                 keeps it as the piece's test program."
            ),
            format!(
                "It writes: the driver under {}/units/{unit}/ and the plan's entry for it.",
                self.snapshot.ledger_rel()
            ),
            format!("A model call: model {model} (the chat's — it answers the model's questions). Can take minutes."),
        ];
        if p.argv.iter().any(|a| a == "--promote") {
            body.insert(
                2,
                "Its test program is out of date: the new one replaces it once it passes.".into(),
            );
        }
        if let Some(tag) = &p.chat {
            asks::chat_words(tag, &mut body, self.migrate_turns);
        }
        (format!("Make {unit}'s test program?"), body)
    }

    /// The words of an act's dialog (§9.5, "in one breath"): its question,
    /// and at most three lines before the command — what happens, what it
    /// writes, and the chat's line or the cost when they apply. The rest is
    /// on the act's card ([`App::act_words`], `i`).
    pub fn dialog_words(&self, p: &Pending) -> (String, Vec<String>) {
        let (title, full) = self.act_words(p);
        let mut short = self.short_words(p, &full);
        if p.argv.iter().any(|a| a == "--allow-unsandboxed") {
            short.retain(|l| l != UNSANDBOXED_WORDS);
            short.truncate(2);
            short.push(UNSANDBOXED_WORDS.into());
        }
        short.truncate(3);
        (title, short)
    }

    /// How strong `unit`'s test program is could not be measured
    /// ([`crate::files::UnitInfo::not_measured`]).
    fn not_measured(&self, unit: &str) -> bool {
        (self.snapshot.units.iter().zip(&self.files.units))
            .any(|(u, i)| i.not_measured && u.unit.id == unit)
    }

    /// The dialog's lines of an act, from its card's (`full`).
    fn short_words(&self, p: &Pending, full: &[String]) -> Vec<String> {
        let unit = p.unit.as_deref().unwrap_or("the piece");
        let attempt = p.attempt.clone().unwrap_or_default();
        let ledger = self.snapshot.ledger_rel();
        let arg = |flag: &str| {
            p.argv
                .iter()
                .find_map(|a| a.to_string_lossy().strip_prefix(flag).map(str::to_string))
        };
        // The third line: the chat's, or the cost of a model call.
        let model_line = || match &p.chat {
            Some(tag) => asks::chat_line(tag, self.migrate_turns),
            None => match (arg("--provider="), arg("--model=")) {
                (Some(pr), Some(m)) => {
                    format!("A model call: provider {pr}, model {m}. Can take minutes.")
                }
                (_, Some(m)) => format!("A model call: model {m}. Can take minutes."),
                _ => "A model call, as the paused run's. Can take minutes.".to_string(),
            },
        };
        match p.shown_as() {
            Act::ProjectMap | Act::ProjectAsk | Act::SaveFeatures | Act::SaveWorkloads => {
                full.to_vec()
            }
            // What, each decision in words (one line), what it writes; how
            // long it takes is on its card.
            Act::ProjectAccept => {
                let mut v = vec![full.first().cloned().unwrap_or_default()];
                if full.len() > 3 {
                    v.push(full[1..full.len() - 2].join(" "));
                }
                v.push(full.last().cloned().unwrap_or_default());
                v
            }
            Act::Measure | Act::MeasureProgram | Act::MeasureMore | Act::MeasureC => {
                // A busy computer's warning opens the card; the dialog keeps
                // it first, then what runs and how long — unless perf will
                // refuse anyway, which then says so instead.
                let busy = full
                    .first()
                    .filter(|l| l.starts_with(harness_core::perf::words::BUSY_NOW_OPENING));
                let rest = &full[busy.map_or(0, |_| 1)..];
                let refuse = full.iter().find(|l| l.starts_with("perf will refuse"));
                let mut v: Vec<String> = rest.iter().take(2).cloned().collect();
                match (busy, refuse) {
                    (Some(b), None) => v.insert(0, b.clone()),
                    _ => v.push(refuse.cloned().unwrap_or_else(|| {
                        format!("Writes: {ledger}/perf/; it only measures, nothing else changes.")
                    })),
                }
                v
            }
            Act::DropTry | Act::SetBudget | Act::AcceptSpeed | Act::UnacceptSpeed => full.to_vec(),
            Act::Scan => vec![self.scan_words(), format!("Writes: {ledger}/facts.jsonl.")],
            // No "again" the first time (the whole-journey check, item 11).
            Act::Plan if !self.plan_made() => vec![
                "Cuts the C into pieces: functions that call each other move together, and the piece holding main moves last."
                    .into(),
                format!("Writes: {ledger}/plan.toml."),
            ],
            Act::Plan => vec![
                "Cuts the C into pieces again, as it is now; a changed piece needs its check \
                 again."
                    .into(),
                format!("Writes: {ledger}/plan.toml (c shows the changes afterwards)."),
            ],
            Act::Detect => vec![
                "Looks for risky patterns in the C, worth a look before it moves.".into(),
                format!("Writes: its findings, under {ledger}/."),
            ],
            Act::MapFeatures => vec![
                "Runs your scenarios on a copy of the C and notes which functions each runs."
                    .into(),
                format!("Writes: {ledger}/features/map.json; your C is not changed."),
            ],
            // Three lines at most: what is run and on what in one, the
            // comparison with what it writes in the last.
            Act::WriteProgram => self.write_dialog_lines(p),
            Act::BuildPrograms => self.build_dialog_lines(p),
            Act::CheckUp => vec![checkup::ABOUT.into()],
            Act::CheckInputs => vec![
                full.first().cloned().unwrap_or_default(),
                format!(
                    "Runs both on up to {} files (built-in samples, your own inputs, then the \
                     project's files) and compares everything they print and write.",
                    harness_core::inputs_check::thousands(
                        harness_core::inputs_check::MAX_INPUTS as u64
                    )
                ),
                full.last().cloned().unwrap_or_default(),
            ],
            Act::RecheckBehind => vec![
                full.first().cloned().unwrap_or_default(),
                "Writes: each piece's check and its status in the plan; changes no code.".into(),
            ]
            .into_iter()
            .chain(self.passes_over_words())
            .collect(),
            Act::MeasureTestProgram => vec![
                full.first().cloned().unwrap_or_default(),
                "Writes: the record of that check; asks no model and changes no code.".into(),
            ]
            .into_iter()
            .chain(self.not_measured(unit).then(|| {
                "If a bug can be planted now and it does not pass, its check stops counting.".into()
            }))
            .collect(),
            Act::Verify => vec![
                full.first().cloned().unwrap_or_default(),
                format!(
                    "Writes: the judge's check of {unit} and its status in the plan; changes no \
                     code."
                ),
            ],
            Act::Accept if self.going_back(p) => vec![
                format!(
                    "Makes this earlier Rust {unit}'s Rust again; the judge checks it once more."
                ),
                GO_BACK_COSTS.into(),
                format!(
                    "Writes: {unit}'s Rust and its check; if the judge does not pass it, the Rust \
                      it has now is put back."
                ),
            ],
            Act::Accept => vec![
                format!("Makes this try {unit}'s Rust and runs the judge on it once more."),
                format!(
                    "Writes: {unit}'s Rust and its check; if the judge does not pass it, the Rust \
                     it had is put back."
                ),
            ],
            Act::GenDriver => vec![
                format!(
                    "The chat writes a small C program that calls {}; the judge checks it against \
                     the C, then keeps it{}.",
                    self.driver_calls(unit),
                    if p.argv.iter().any(|a| a == "--promote") {
                        " in place of the out-of-date one"
                    } else {
                        ""
                    }
                ),
                format!(
                    "Writes: the test program under {ledger}/units/{unit}/ and the plan's entry."
                ),
                model_line(),
            ],
            Act::Migrate | Act::Retry | Act::Modify | Act::Resume | Act::Continue => {
                let what = match p.act {
                    Act::Migrate => {
                        format!(
                            "Asks a model for {unit}'s Rust: a new try, never accepted by itself."
                        )
                    }
                    Act::Retry => format!(
                        "Runs try {attempt} again as it was asked: a new try of {unit}, never \
                         accepted by itself."
                    ),
                    Act::Modify => format!(
                        "A new try of {unit} from {attempt}, changed with {} note: {}",
                        if p.chat.is_some() {
                            "the chat's"
                        } else {
                            "your"
                        },
                        p.note.as_deref().unwrap_or_default()
                    ),
                    Act::Resume => format!(
                        "Resumes try {attempt} of {unit} with the answer to its question; never \
                         accepts it."
                    ),
                    _ => full
                        .iter()
                        .find(|l| l.starts_with("Files the chat's answer"))
                        .cloned()
                        .unwrap_or_default(),
                };
                let writes = match p.act {
                    Act::Resume | Act::Continue => {
                        format!("Writes: the try's next turn, under {ledger}/units/{unit}/.")
                    }
                    _ => format!("Writes: a new try under {ledger}/units/{unit}/attempts/."),
                };
                vec![what, writes, model_line()]
            }
            Act::HandEdit => vec![
                format!(
                    "Records your edit as a try of {unit}, checked by the judge; never accepts it."
                ),
                "The edit is staged as exactly src/logic.rs + src/ffi.rs; Keep for later keeps it \
                 (E offers it again)."
                    .into(),
            ],
            Act::MakeFaster => vec![
                full.iter()
                    .find(|l| l.starts_with("A new try of"))
                    .cloned()
                    .unwrap_or_default(),
                format!("Writes: a new try under {ledger}/units/{unit}/attempts/."),
                model_line(),
            ],
            // A revision's says too that the Rust in use stays until the new
            // try is accepted (three lines all the same).
            Act::Revise => vec![
                full.iter()
                    .find(|l| l.starts_with("A new try of"))
                    .cloned()
                    .unwrap_or_default(),
                format!(
                    "Writes: a new try under {ledger}/units/{unit}/attempts/. The Rust in use \
                     stays as it is until you accept the new try."
                ),
                model_line(),
            ],
        }
    }

    /// The waiting try `p` is about, when it still waits.
    fn waiting_try(&self, p: &Pending) -> Option<&harness_core::waiting::WaitingTry> {
        let unit = self.snapshot.unit(p.unit.as_deref()?)?;
        let id = p.attempt.as_deref()?;
        unit.waiting.iter().find(|w| w.record.id == id)
    }

    /// Drop the waiting try's dialog: which piece, which try, how old, how
    /// many turns and what it cost when the record says, and what happens
    /// to it — set aside, not deleted.
    fn drop_try_words(&self, p: &Pending) -> (String, Vec<String>) {
        let unit = p.unit.as_deref().unwrap_or("the piece");
        let id = p.attempt.as_deref().unwrap_or_default();
        let w = self.waiting_try(p);
        let what = if w.is_some_and(|w| w.is_driver()) {
            "test program"
        } else {
            "Rust"
        };
        let mut facts = Vec::new();
        if let Some(age) = w.and_then(|w| w.written).and_then(|t| t.elapsed().ok()) {
            facts.push(format!("asked {} ago", age_words(age)));
        }
        let turns = w.map_or(0, |w| w.record.turns.len());
        facts.push(match turns {
            0 => "no turn answered yet".into(),
            1 => "1 turn answered".into(),
            n => format!("{n} turns answered"),
        });
        if let Some(t) = w.and_then(|w| w.tokens()) {
            facts.push(format!("{t} tokens spent"));
        }
        (
            format!("Drop {unit}'s waiting try?"),
            vec![
                format!(
                    "Try {id} of {unit}'s {what} waits for an answer: {}.",
                    facts.join(", ")
                ),
                format!(
                    "It is set aside, not deleted: its record and its question move to {}/units/\
                     {unit}/dropped/, and {unit} no longer waits.",
                    self.snapshot.ledger_rel()
                ),
            ]
            .into_iter()
            .chain(w.map(dropped_turns_words))
            .collect(),
        )
    }

    /// What Make the test program's driver calls, in words.
    fn driver_calls(&self, unit: &str) -> String {
        let symbols: Vec<String> = self
            .snapshot
            .unit(unit)
            .map(|u| u.unit.symbols.clone())
            .unwrap_or_default();
        match symbols.len() {
            0 => "the piece's functions".to_string(),
            1..=4 => {
                let (last, rest) = symbols.split_last().expect("not empty");
                if rest.is_empty() {
                    last.clone()
                } else {
                    format!("{} and {last}", rest.join(", "))
                }
            }
            n => format!("its {n} functions ({}, …)", symbols[..3].join(", ")),
        }
    }

    /// The words of an act's card (`i` in its dialog): a question naming
    /// the object, and every file it writes and what changes (§5.1), at
    /// length.
    pub fn act_words(&self, p: &Pending) -> (String, Vec<String>) {
        let unit = p.unit.as_deref().unwrap_or("the piece");
        // The full id stays in the dialog's command line (SAFE-13: a short
        // id may name two attempts); its title names the try by its short
        // id, as every other place on screen (fix 19 of the newcomer walk).
        let attempt = p.attempt.clone().unwrap_or_default();
        let named = short_id(&attempt);
        let routing = || self.migrate_model.clone();
        let (title, mut body) = match p.shown_as() {
            Act::ProjectMap | Act::ProjectAsk | Act::ProjectAccept => {
                return self.project_dialog_words(p);
            }
            Act::SaveFeatures => self.save_features_words(p),
            Act::SaveWorkloads => self.save_workloads_words(p),
            Act::DropTry => self.drop_try_words(p),
            Act::SetBudget | Act::AcceptSpeed | Act::UnacceptSpeed => self.budget_words(p),
            Act::Measure | Act::MeasureProgram | Act::MeasureMore | Act::MeasureC => self
                .measure_words(
                    p,
                    harness_oracle::perf_launcher_cache,
                    self.busy_probe,
                    speed_acts::LAUNCHER_WAIT,
                ),
            Act::Scan => {
                (
                    "Scan the project?".to_string(),
                    vec![
                        format!(
                            "{} (in {}/facts.jsonl).",
                            self.scan_words().trim_end_matches('.'),
                            self.snapshot.ledger_rel()
                        ),
                        "A changed file means its checks must run again.".into(),
                    ]
                    .into_iter()
                    // §8.5: the map is built from the facts.
                    .chain(self.has_scenarios().then(|| {
                        "A change in the C makes the features map out of date.".to_string()
                    }))
                    .collect(),
                )
            }
            Act::Plan if !self.plan_made() => (
                "Make the plan?".into(),
                vec![
                    format!(
                        "Cuts the C into pieces in {}/plan.toml: functions that call each other \
                         move together, and the piece holding main moves last.",
                        self.snapshot.ledger_rel()
                    ),
                    "Each piece then goes: a test program, its Rust, your Accept.".into(),
                    "Read the pieces afterwards in the tree, under Pieces.".into(),
                ],
            ),
            // The changes are named once: the dialog's line says c (the
            // whole-journey check, item 18).
            Act::Plan => (
                "Refresh the plan?".into(),
                vec![
                    format!(
                        "Cuts the C into pieces again in {}/plan.toml: a piece whose C changed \
                         is taken as it is now (a done piece then needs its check again), new \
                         code gets pieces, and pieces whose files are gone are set aside.",
                        self.snapshot.ledger_rel()
                    ),
                    if self.in_git() {
                        format!(
                            "Writes: {}/plan.toml; look over the changes afterwards with `git \
                             diff {}/plan.toml`, or c.",
                            self.snapshot.ledger_rel(),
                            self.snapshot.ledger_rel()
                        )
                    } else {
                        format!(
                            "Writes: {}/plan.toml; look over the changes afterwards with c.",
                            self.snapshot.ledger_rel()
                        )
                    },
                ],
            ),
            Act::Detect => (
                "Find risky patterns in the C?".into(),
                vec![
                    "Runs the detectors over the C and writes their findings again: patterns \
                     worth a look before a piece moves to Rust."
                        .into(),
                    format!(
                        "Writes: the findings, under {}/; it changes no code.",
                        self.snapshot.ledger_rel()
                    ),
                ],
            ),
            Act::MapFeatures => {
                let n = match &self.snapshot.features {
                    harness_core::features::FeatureSnapshot::Valid { features, .. } => {
                        features.scenarios.len()
                    }
                    _ => 0,
                };
                (
                    "Map the features?".to_string(),
                    vec![
                        format!(
                            "Builds the C program twice in a scratch copy under \
                             {}/build/.features — once as it is, once with a note at the \
                             start of every function; your C is not changed.",
                            self.snapshot.ledger_rel()
                        ),
                        format!(
                            "Runs each of your {n} scenario{} three times and records which \
                             functions each ran in {}/features/map.json.",
                            if n == 1 { "" } else { "s" },
                            self.snapshot.ledger_rel()
                        ),
                        "It changes no check result and no code.".into(),
                    ],
                )
            }
            Act::CheckInputs => (
                "Check the whole program on real inputs?".to_string(),
                self.inputs_dialog_lines(),
            ),
            Act::WriteProgram => (
                crate::rust_program::DIALOG_TITLE.to_string(),
                self.write_card_lines(p),
            ),
            Act::BuildPrograms => (
                crate::both_programs::DIALOG_TITLE.to_string(),
                self.build_card_lines(),
            ),
            Act::CheckUp => (format!("{}?", checkup::LABEL), vec![checkup::ABOUT.into()]),
            Act::RecheckBehind => {
                let behind = self.behind_pieces();
                let mut lines = vec![
                    format!(
                        "Runs the judge on {}, one after the other, as Re-check does on \
                             each: its checks, then your features on the program as it stands.",
                        behind.join(", ")
                    ),
                    "Stops at the first piece that does not pass; the ones after it are \
                         left as they are."
                        .into(),
                    "Writes: each piece's check and its status in the plan; changes no code."
                        .into(),
                ];
                lines.extend(self.passes_over_words());
                (
                    format!("{}?", crate::menu::recheck_behind_label(behind.len())),
                    lines,
                )
            }
            Act::MeasureTestProgram => (
                format!("Measure {unit}'s test program again?"),
                vec![
                    format!(
                        "Runs {unit}'s test program on the C, then on copies of it with one small \
                         bug planted in each{}; it can take a few minutes.",
                        if self.config.allow_unsandboxed {
                            ""
                        } else {
                            ", all in the sandbox"
                        }
                    ),
                    if self.not_measured(unit) {
                        "If the harness still cannot plant a bug in its code, it says so and \
                         nothing changes. If it can and the test program does not pass, its \
                         check stops counting, and the piece's card says what to do."
                            .into()
                    } else {
                        "If it passes, its check counts again. If it does not, the piece's card \
                         says what to do."
                            .into()
                    },
                    "Writes the record of that check; asks no model and changes no code.".into(),
                ],
            ),
            Act::Verify => (
                format!("Re-check {unit} with the judge?"),
                vec![
                    if self.config.allow_unsandboxed {
                        format!("Builds {unit}'s Rust and runs it against the C.")
                    } else {
                        format!("Builds {unit}'s Rust and runs it against the C in the sandbox.")
                    },
                    format!(
                        "Writes the record of its check and {unit}'s status in the plan: green → \
                         verified; red → a verified piece becomes \"in progress\" (a merged one \
                         keeps its status)."
                    ),
                    "Changes no code. Its Rust is unchanged since the cockpit last showed it."
                        .into(),
                ]
                .into_iter()
                .chain(self.features_sentence())
                // §8.4: the Re-check dialog repeats the unit's features line.
                .chain(
                    p.unit
                        .as_deref()
                        .and_then(|u| crate::view::unit_features_line(self, u)),
                )
                .collect(),
            ),
            Act::Accept if self.going_back(p) => (
                format!("Go back to {named}?"),
                vec![
                    format!(
                        "Makes this earlier Rust {unit}'s Rust again and runs the judge on it once \
                          more (it writes {unit}'s Rust, the judge's check and {unit}'s status in \
                          the plan)."
                    ),
                    GO_BACK_COSTS.into(),
                    "If the judge does not pass it there, the Rust it has now is put back.".into(),
                ],
            ),
            Act::Accept => {
                let replace = p.argv.iter().any(|a| a == "--replace");
                (
                    if replace {
                        format!("Accept {named} in place of the Rust in use?")
                    } else {
                        format!("Accept {named} as {unit}'s Rust?")
                    },
                    vec![
                        format!(
                            "Makes this try {unit}'s Rust and runs the judge on it once more \
                             (it writes {unit}'s Rust, the judge's check and {unit}'s status in \
                             the plan; c shows them afterwards)."
                        ),
                        "If the judge does not pass it there, the Rust it had is put back.".into(),
                    ]
                    .into_iter()
                    // §8.4: which features run the unit, without marks —
                    // the attempt's own verdict is what Accept judges.
                    .chain(p.unit.as_deref().and_then(|u| self.features_running(u)))
                    .collect(),
                )
            }
            Act::GenDriver => self.gen_driver_words(p, unit),
            Act::MakeFaster | Act::Revise => {
                let arg = |flag: &str| {
                    p.argv
                        .iter()
                        .find_map(|a| a.to_string_lossy().strip_prefix(flag).map(str::to_string))
                };
                let provider = arg("--provider=").unwrap_or_default();
                let model = arg("--model=").unwrap_or_default();
                let model = if p.chat.is_some() && provider == EXTERNAL_PROVIDER {
                    format!("{model} (the chat's — it answers the model's questions)")
                } else {
                    format!("{model} (the target's migrate routing)")
                };
                let model = format!("A model call: provider {provider}, model {model}.");
                let (title, mut body) = if p.act == Act::Revise {
                    self.revise_dialog(p, model)
                } else {
                    self.faster_dialog(p, model)
                };
                if let Some(tag) = &p.chat {
                    asks::chat_words(tag, &mut body, self.migrate_turns);
                }
                (title, body)
            }
            Act::Modify | Act::Retry | Act::Resume | Act::Migrate | Act::Continue => {
                let provider = p.argv.iter().find_map(|a| {
                    a.to_string_lossy()
                        .strip_prefix("--provider=")
                        .map(str::to_string)
                });
                let model = p.argv.iter().find_map(|a| {
                    a.to_string_lossy()
                        .strip_prefix("--model=")
                        .map(str::to_string)
                });
                let (provider, model) = match p.act {
                    Act::Retry => (
                        format!("{} (from the try's record)", provider.unwrap_or_default()),
                        format!("{} (from the try's record)", model.unwrap_or_default()),
                    ),
                    // The chat's acts name the model that answers.
                    _ if p.chat.is_some() && provider.as_deref() == Some(EXTERNAL_PROVIDER) => (
                        provider.unwrap_or_default(),
                        format!(
                            "{} (the chat's — it answers the model's questions)",
                            model.unwrap_or_default()
                        ),
                    ),
                    // Modify pins the target's migrate model as last read.
                    Act::Modify | Act::Migrate => (
                        provider.unwrap_or_default(),
                        format!(
                            "{} (the target's migrate routing)",
                            model.unwrap_or_else(routing)
                        ),
                    ),
                    _ => (
                        provider.unwrap_or_else(|| "as the paused run".into()),
                        model.unwrap_or_else(|| "as the paused run".into()),
                    ),
                };
                let title = match p.act {
                    Act::Modify if p.chat.is_some() => format!("Modify {named} with its note?"),
                    Act::Modify => format!("Modify {named} with your note?"),
                    Act::Retry => format!("Retry {named}?"),
                    Act::Migrate => format!("Migrate {unit}?"),
                    Act::Continue => format!("Continue {named} with the chat's answer?"),
                    _ => format!("Resume {named} with the answer to its question?"),
                };
                let mut body = vec![
                    format!("A model call: provider {provider}, model {model}."),
                    format!("Records a new try of {unit}; never accepts it. Can take minutes."),
                ];
                if p.act == Act::Continue {
                    body[1] = if p
                        .attempt
                        .as_deref()
                        .is_some_and(harness_core::attempts::is_driver_attempt)
                    {
                        format!(
                            "Files the chat's answer to the request it read and resumes the making \
                             of {unit}'s test program; the judge checks it against the C before \
                             it is kept. Can take minutes."
                        )
                    } else {
                        format!(
                            "Files the chat's answer to the request it read and resumes the \
                             try of {unit}; never accepts it. Can take minutes."
                        )
                    };
                }
                // The person's own Modify on the hand-off provider is
                // answered by hand, as ever (§3.4).
                if p.act == Act::Modify
                    && p.chat.is_none()
                    && self.chat_on
                    && p.argv.iter().any(|a| a == "--provider=external")
                {
                    body.push(
                        "Its question is answered by hand — see Help — or ask the chat to modify \
                         this try instead."
                            .into(),
                    );
                }
                if p.act == Act::Modify {
                    if let Some(n) = &p.note {
                        body.push(if p.chat.is_some() {
                            format!("The chat's note: {n}")
                        } else {
                            format!("Your note: {n}")
                        });
                    }
                }
                // §8.5: every judged turn runs the person's features too.
                match &self.snapshot.features {
                    harness_core::features::FeatureSnapshot::Invalid(_) => body.push(
                        "Your features file has an error: its judged turns will not check your \
                         features."
                            .into(),
                    ),
                    harness_core::features::FeatureSnapshot::Valid { features, .. }
                        if !features.scenarios.is_empty() =>
                    {
                        let n = features.scenarios.len();
                        body.push(format!(
                            "Each judged turn also runs your {n} feature scenario{}.",
                            if n == 1 { "" } else { "s" }
                        ));
                    }
                    _ => {}
                }
                if let Some(tag) = &p.chat {
                    asks::chat_words(tag, &mut body, self.migrate_turns);
                }
                (title, body)
            }
            Act::HandEdit => (
                format!("Record your hand edit of {unit}?"),
                vec![
                    "Records your own try, checked by the judge; never accepts it.".into(),
                    "The edit is staged as exactly src/logic.rs + src/ffi.rs. Keep for later \
                     keeps it (E offers it again); Discard removes it."
                        .into(),
                ],
            ),
        };
        if p.argv.iter().any(|a| a == "--allow-unsandboxed") {
            body.push(UNSANDBOXED_WORDS.into());
        }
        let title = match &p.chat {
            Some(_) => format!("The chat asks: {title}"),
            None => title,
        };
        (title, body)
    }

    fn open_dialog(&mut self, purpose: Purpose) {
        if purpose == Purpose::Adopt {
            self.ask_adopt();
            return;
        }
        let (kind, title, body) = match &purpose {
            Purpose::Adopt => return,
            Purpose::Act(p) => {
                let (title, body) = self.dialog_words(p);
                let kind = match p.act {
                    Act::HandEdit => Kind::Override,
                    Act::WriteProgram => Kind::Export,
                    Act::BuildPrograms => Kind::BuildTo,
                    _ => Kind::Act,
                };
                (kind, title, body)
            }
            // The chat answers a piece's question: quitting loses its work.
            Purpose::Quit if !self.running && self.chat_answering_now().is_some() => (
                Kind::QuitIdle,
                self.chat_busy_title("Quit while the chat is answering?"),
                self.chat_answering_body("Quitting stops it")
                    .into_iter()
                    .collect(),
            ),
            // Nothing running: a click, or a conversation to lose, asks.
            Purpose::Quit if !self.running => (
                Kind::QuitIdle,
                "Quit the cockpit?".into(),
                if self.chat.has_conversation() {
                    vec!["Quit? The chat's conversation is not kept.".into()]
                } else {
                    // Every kind of draft the way out names (main's
                    // `announce_kept_edits`).
                    vec![
                        "Nothing is running. Hand edits not recorded and drafts not saved \
                          (features, workloads, build configuration) are named on the way out."
                            .to_string(),
                    ]
                },
            ),
            Purpose::Quit => (Kind::Quit, "Quit while a command runs?".into(), {
                let mut body = vec![
                    "A command is running.".to_string(),
                    "Quit, let it finish: it runs on to its end on its own.".into(),
                    "Stop it and quit: it is interrupted (SIGINT) first.".into(),
                ];
                if let Some(lost) = self.chat_answering_body("Quitting stops it") {
                    body.push(lost);
                } else if self.chat.has_conversation() {
                    body.push("The chat's conversation is not kept.".into());
                }
                body
            }),
            Purpose::NewChat => match self.chat_answering_body("A new chat stops it") {
                Some(lost) => (
                    Kind::NewChat,
                    self.chat_busy_title("Start a new chat while this one is answering?"),
                    vec![lost],
                ),
                None => (
                    Kind::NewChat,
                    "Start a new chat?".into(),
                    vec!["The chat forgets this conversation.".into()],
                ),
            },
            // Leaving for another screen ends the chat: while it answers, the
            // confirm is the chat's closing.
            Purpose::Switch(action) if self.chat_answering_now().is_some() => {
                let there = match action {
                    Action::OpenTool(id) => format!("Opening tool {id}"),
                    _ => "Going back to the project view".into(),
                };
                (
                    Kind::Switch,
                    self.chat_busy_title("Close the chat while it is answering?"),
                    self.chat_answering_body(&format!("{there} closes the chat, which stops it"))
                        .into_iter()
                        .collect(),
                )
            }
            Purpose::Switch(action) => {
                let (title, there) = match action {
                    Action::OpenTool(id) => (format!("Open tool {id}?"), "the tool"),
                    _ => ("Back to the project view?".into(), "the project view"),
                };
                (
                    Kind::Switch,
                    title,
                    vec![
                        format!(
                            "The chat holds a conversation, and a chat follows one screen: it \
                             ends here and a new one starts for {there}."
                        ),
                        "The conversation is not kept; nothing else is lost.".into(),
                    ],
                )
            }
            Purpose::Connection => {
                let Some(p) = self.chat.problem.clone() else {
                    return;
                };
                (Kind::Connection, p.title().to_string(), p.body())
            }
            Purpose::RunPlan(pieces) => (
                Kind::RunPlan,
                plan_run::TITLE.to_string(),
                self.plan_run_body(pieces),
            ),
            Purpose::RecheckHere(pieces) => (
                Kind::Act,
                recheck_run::recheck_here_title(pieces.len()),
                self.recheck_here_body(pieces),
            ),
            Purpose::OpenEditor | Purpose::EditAgain | Purpose::FeaturesChanged => (
                Kind::OpenEditor,
                format!("Open the {} file?", self.editing.noun()),
                // Never the command alone (the owner's rule, 2026-12-15):
                // what happens, in words; the command is behind its key.
                vec![format!(
                    "Opens a private copy of your {} file in your editor; when you come back, \
                     the cockpit checks it and asks before saving it.",
                    self.editing.noun()
                )],
            ),
            Purpose::Cancel => (
                Kind::Cancel,
                "Stop the running command?".into(),
                vec![
                    "It is interrupted (SIGINT to its process group) and cleans up; what it \
                     finished stays recorded."
                        .into(),
                ],
            ),
        };
        // A confirm that ends the plan run says so (docs/RUN-THE-PLAN-DESIGN.md).
        let mut body = body;
        if self.plan_run.is_some()
            && matches!(
                purpose,
                Purpose::Quit | Purpose::NewChat | Purpose::Switch(_)
            )
        {
            body.push("The plan run stops.".into());
        }
        let mut dialog = Dialog::new(kind, self.now);
        // Accept's button says what it does (fix pass, item 10) — a
        // program's Accept too (the whole-journey check, item 18).
        if let Purpose::Act(p) = &purpose {
            if matches!(p.act, Act::Accept | Act::ProjectAccept) {
                // Going back to an earlier Rust says so (fix 19 of the
                // newcomer walk: the menu said Go back, the button Accept).
                let label = if self.going_back(p) {
                    "Go back"
                } else {
                    "Accept"
                };
                if let Some(b) = dialog.buttons.get_mut(1) {
                    b.label = label.into();
                }
            }
        }
        // Dropping a try: the safe choice keeps it.
        if matches!(&purpose, Purpose::Act(p) if p.act == Act::DropTry) {
            if let [safe, go, ..] = dialog.buttons.as_mut_slice() {
                safe.label = "Keep it".into();
                go.label = "Drop it".into();
            }
        }
        // A confirm that would stop the chat while it answers: the safe
        // button keeps it running, the other says it goes on anyway.
        let anyway = match &purpose {
            Purpose::Quit if !self.running => Some("Quit anyway"),
            Purpose::NewChat => Some("Start a new chat anyway"),
            Purpose::Switch(_) => Some("Close it and go on"),
            _ => None,
        };
        if let Some(anyway) = anyway.filter(|_| self.chat_answering_now().is_some()) {
            if let [safe, go, ..] = dialog.buttons.as_mut_slice() {
                safe.label = "Keep it running".into();
                go.label = anyway.into();
            }
        }
        // The walk-through opens from the chat too, and its Check again
        // keeps its letter: it runs nothing but the check (and the person's
        // own last message again); typed-ahead keys before it arms are still
        // dropped.
        dialog.chat_rules = self.focus == Focus::Chat && kind != Kind::Connection;
        self.mode = Mode::Dialog(Box::new(Confirm {
            dialog,
            title,
            body,
            purpose,
        }));
    }

    /// Open an act's dialog (nothing runs yet). A Re-check captures the
    /// crate digest the View shows now: confirm compares the disk with it.
    pub fn ask(&mut self, mut pending: Pending) {
        if pending.act == Act::Verify && pending.shown_digest.is_none() {
            pending.shown_digest = match (&pending.unit, &self.pairs_unit) {
                (Some(u), Some(shown)) if u == shown => self.pairs_digest.clone(),
                _ => None,
            };
            // Nothing shown, nothing to re-check (review NEW-2/NEW-8): say
            // so now rather than refuse at confirm with a false reason.
            if pending.shown_digest.is_none() {
                let unit = pending.unit.as_deref().unwrap_or("the piece");
                self.notice = notice(format!(
                    "{}: open {unit} (or its Rust) first — the cockpit re-checks only code it \
                     shows",
                    pending.label
                ));
                return;
            }
        }
        self.open_dialog(Purpose::Act(pending));
    }

    /// The event loop's check after a draw: arm the open dialog when drawn
    /// whole, quiet for 300 ms, with no input `pending`; and the start
    /// screen's Space, once its second is over ([`start_view::moment`]).
    pub fn arm(&mut self, now: Instant, pending: bool) {
        if let Mode::Dialog(c) = &mut self.mode {
            c.dialog.arm(now, pending);
        }
        self.start_arm(now, pending);
    }

    /// A dialog waits to be armed, or the start screen's Space waits (the loop
    /// polls for pending input then).
    pub fn dialog_waiting(&self) -> bool {
        self.start_waits() || matches!(&self.mode, Mode::Dialog(c) if c.dialog.waiting())
    }

    /// An input event was read at `now` (the dialog's quiet time restarts).
    pub fn on_input(&mut self, now: Instant) {
        self.now = now;
        if let Mode::Dialog(c) = &mut self.mode {
            c.dialog.input(now);
        }
    }

    /// The cockpit's own gates, again at confirm time on a FRESH read (§4.3):
    /// the preflight first (every read below is then of a regular file within
    /// its cap, and the crate holds no link — review SAFE-2), the lock
    /// holder; Re-check only on the crate the plan names NOW, known code,
    /// unchanged since the dialog opened; Retry's refusals and Resume's
    /// conditions on the record as it is now.
    fn confirm_gate(&mut self, p: &Pending) -> Result<(), String> {
        // While the plan runs, the person's own acts wait (the run's pass
        // `act_gate` itself, docs/RUN-THE-PLAN-DESIGN.md).
        if self.plan_run.is_some() {
            return Err(self.plan_running().into());
        }
        if self.recheck_run.is_some() {
            return Err(self.recheck_running().into());
        }
        self.act_gate(p)
    }

    /// [`App::confirm_gate`]'s gates, whoever confirmed: the plan run's
    /// confirmed asks pass these, the person's Run all of them.
    fn act_gate(&mut self, p: &Pending) -> Result<(), String> {
        self.refresh_holder();
        if self.running {
            return Err("a command is running (one at a time)".into());
        }
        if let Some(why) = self.busy() {
            return Err(why);
        }
        // Every act's start comes through here (the menu, a key, a Next
        // step, a dialog opened earlier, the chat's reviewed requests; the
        // chat's permitted Continue is the answer itself): a question open
        // refuses again, on the state as it is now.
        if let Some(why) = self.question_guard(p.act, p.unit.as_deref(), p.chat.is_some()) {
            return Err(why);
        }
        let target = self.config.target.clone();
        // The confirms below read the ledger and hash a crate: the preflight
        // first, so each read is of a regular file within its cap and the
        // crate holds no link (review SAFE-2). The other acts read nothing
        // here — a broken file never refuses the Scan that could repair it
        // (review NEW-6).
        if matches!(
            p.act,
            Act::Verify | Act::RecheckBehind | Act::Accept | Act::Retry | Act::Resume
        ) || p.chat.is_some()
        {
            crate::preflight::preflight_tool(&target, self.config.tool.as_deref()).map_err(
                |why| {
                    let why = self.reason_line(&why);
                    format!("the project cannot be read safely: {why}")
                },
            )?;
        }
        if let Some(tag) = &p.chat {
            return self.chat_gate(p, tag);
        }
        let ledger = self.config.ledger();
        let record = |unit: &str, attempt: &str| {
            let dir = harness_core::attempts::attempt_dir(&ledger, unit, attempt);
            AttemptRecord::load(&dir).map_err(|e| format!("try {attempt} could not be read: {e}"))
        };
        match p.act {
            // Each piece's Rust is code the harness knows, as Re-check asks
            // of one piece, checked on the crate as it is now.
            Act::RecheckBehind => {
                for id in self.behind_pieces() {
                    let Some((unit, dir)) = self
                        .snapshot
                        .unit(&id)
                        .and_then(|u| Some((&u.unit, u.crate_dir.clone()?)))
                    else {
                        return Err(format!("{id} has no Rust — press g and look again"));
                    };
                    let now = harness_core::program::crate_digest_of(unit, &dir)
                        .map_err(|e| format!("{id}'s Rust could not be read: {e}"))?;
                    self.known_now(&id, &dir, &now)
                        .map_err(|why| format!("{id}: {why}"))?;
                }
                Ok(())
            }
            Act::Verify => {
                let id = p.unit.as_deref().ok_or("no piece")?;
                // The crate `verify` will judge: the one the plan names now.
                let plan = harness_core::plan::Plan::load(&ledger.plan_path())
                    .map_err(|e| format!("the plan could not be read: {e}"))?;
                let (unit, dir) = plan
                    .units
                    .iter()
                    .find(|u| u.id == id)
                    .and_then(|u| Some((u, u.oracle_param_str("rust_crate")?)))
                    .map(|(u, name)| (u, ledger.unit_dir(id).join(name)))
                    .ok_or_else(|| format!("{id} has no Rust in the plan"))?;
                let shown = self.snapshot.unit(id).and_then(|u| u.crate_dir.clone());
                if shown.as_deref() != Some(dir.as_path()) {
                    return Err(format!(
                        "the plan now names another Rust folder for {id} — press g and look again"
                    ));
                }
                let now = crate_digest_now(unit, &dir)?;
                if p.shown_digest.as_deref() != Some(now.as_str()) {
                    return Err(
                        "its Rust changed on disk since the cockpit showed it — press g and \
                         look again"
                            .into(),
                    );
                }
                self.known_now(id, &dir, &now)
            }
            // Accept replaces the unit crate: never code the harness does
            // not know, checked on the crate as it is now (review SAFE-8).
            Act::Accept => {
                let id = p.unit.as_deref().ok_or("no piece")?;
                // The crate promote will replace: the one the plan names now,
                // as it is on disk now — not the last read's (review N2-2).
                let plan = harness_core::plan::Plan::load(&ledger.plan_path())
                    .map_err(|e| format!("the plan could not be read: {e}"))?;
                let Some((unit, dir)) = plan
                    .units
                    .iter()
                    .find(|u| u.id == id)
                    .and_then(|u| Some((u, u.oracle_param_str("rust_crate")?)))
                    .map(|(u, name)| (u, ledger.unit_dir(id).join(name)))
                else {
                    return Ok(());
                };
                if !dir.join("Cargo.toml").is_file() {
                    return Ok(());
                }
                let now = crate_digest_now(unit, &dir)?;
                self.known_now(id, &dir, &now).map_err(|_| {
                    format!(
                        "{id}'s Rust holds code the harness does not know — Accept would \
                         replace it; record it with `harness override` or restore it first (see \
                         Help)"
                    )
                })
            }
            Act::Retry => {
                let (Some(u), Some(a)) = (p.unit.as_deref(), p.attempt.as_deref()) else {
                    return Err("no try".into());
                };
                match retry_refusal(&record(u, a)?, &self.config.providers) {
                    Some(why) => Err(why),
                    None => Ok(()),
                }
            }
            Act::Resume => {
                let (Some(u), Some(a)) = (p.unit.as_deref(), p.attempt.as_deref()) else {
                    return Err("no try".into());
                };
                let r = record(u, a)?;
                if r.outcome != "in-progress" {
                    return Err(format!("try {a} is no longer in progress"));
                }
                // Only a steer attempt's hand-off: a blind one is the audited
                // protocol's (SAFE-12).
                if r.seeded_from.is_none() || r.steer_note.is_none() {
                    return Err(format!(
                        "try {a} is not a try changed with a note: its question is the audited \
                         protocol's to answer"
                    ));
                }
                let aw = self
                    .awaiting
                    .iter()
                    .find(|aw| aw.attempt.as_deref() == Some(a))
                    .ok_or_else(|| format!("try {a} is not waiting on this cockpit"))?;
                if !response_present(&aw.path) {
                    return Err(format!("no response yet at {}", aw.path.display()));
                }
                Ok(())
            }
            // Still waiting, on the record as it is now.
            Act::DropTry => {
                let (Some(u), Some(a)) = (p.unit.as_deref(), p.attempt.as_deref()) else {
                    return Err("no try".into());
                };
                let dir = if harness_core::attempts::is_driver_attempt(a) {
                    harness_core::attempts::driver_attempt_dir(&ledger, u, a)
                } else {
                    harness_core::attempts::attempt_dir(&ledger, u, a)
                };
                let r = AttemptRecord::load(&dir)
                    .map_err(|_| format!("try {} is no longer waiting — press g", short_id(a)))?;
                if r.outcome != "in-progress" {
                    return Err(format!(
                        "try {} is no longer waiting — press g",
                        short_id(a)
                    ));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The pieces in Rust not yet checked on the program as it stands, in
    /// plan order: the ones `harness verify --behind` re-checks, by its own
    /// rule ([`harness_core::status::needs_recheck`]): your features not yet
    /// checked on it, or a piece it is checked with changed since. Without
    /// those the command passes over ([`Self::behind_not_checkable`]).
    pub fn behind_pieces(&self) -> Vec<String> {
        self.behind_where(false)
    }

    /// The pieces behind that a Re-check would not check now: each waits for
    /// something of the person's, which its card says
    /// ([`harness_core::allowed::stops_a_check`]).
    pub fn behind_not_checkable(&self) -> Vec<String> {
        self.behind_where(true)
    }

    /// The Re-check of every piece behind, on the pieces it passes over.
    fn passes_over_words(&self) -> Option<String> {
        let ids = self.behind_not_checkable();
        let cards = match ids.len() {
            0 => return None,
            1 => "its card says what it waits for",
            _ => "their cards say what they wait for",
        };
        Some(format!("Passes over {}: {cards}.", ids.join(", ")))
    }

    /// The pieces your features are not checked on that a Re-check would
    /// check now.
    pub fn features_recheck(&self) -> impl Iterator<Item = &String> {
        let takes = |id: &str| (self.snapshot.unit(id)).is_none_or(|u| u.stops_a_check.is_none());
        self.features.recheck.iter().filter(move |id| takes(id))
    }

    fn behind_where(&self, stopped: bool) -> Vec<String> {
        let ledger = self.snapshot.ledger();
        self.snapshot
            .units
            .iter()
            .filter(|u| u.stops_a_check.is_some() == stopped)
            .filter(|u| harness_core::status::needs_recheck(&ledger, &u.unit, &u.report))
            .map(|u| u.unit.id.clone())
            .collect()
    }

    /// Whether the unit crate at `dir`, whose content hash is `now`, is code
    /// the harness knows — read fresh: a recorded attempt's candidate, or
    /// what the oracle last judged (§4.3).
    fn known_now(&self, id: &str, dir: &Path, now: &str) -> Result<(), String> {
        let ledger = self.config.ledger();
        // The last read's digests pick the candidates; each is confirmed
        // fresh (review N2-6: never every record parsed on the UI thread).
        let recorded = self.snapshot.unit(id).is_some_and(|unit| {
            unit.attempts
                .iter()
                .filter(|a| a.record.candidate_digest == now)
                .any(|a| {
                    let fresh = AttemptRecord::load(&harness_core::attempts::attempt_dir(
                        &ledger,
                        id,
                        &a.record.id,
                    ));
                    fresh.is_ok_and(|r| r.candidate_digest == now)
                })
        });
        let judged = Verdict::load(&ledger.verdict_latest_path(id))
            .ok()
            .zip(harness_core::hash::unit_crate_file_set_hash(&self.config.target, dir).ok())
            .is_some_and(|(v, set)| !v.inputs.rust_crate.is_empty() && v.inputs.rust_crate == set);
        if recorded || judged {
            Ok(())
        } else {
            Err(
                "its Rust differs from every recorded try and from what the judge last \
                 checked — restore it, or record it with `harness override` (see Help)"
                    .into(),
            )
        }
    }

    fn close_dialog(&mut self, confirm: Confirm, choice: Choice) -> Command {
        if confirm.purpose == Purpose::Adopt {
            // Its row after the adoption: adopting deletes the log's
            // folder, and the log opens again after it (the log's design §1).
            self.close_adopt_dialog(choice);
            self.log_dialog(&confirm, choice);
            return Command::None;
        }
        self.log_dialog(&confirm, choice);
        if matches!(
            confirm.purpose,
            Purpose::OpenEditor | Purpose::EditAgain | Purpose::FeaturesChanged
        ) {
            return self.close_features_dialog(confirm.purpose, choice);
        }
        if let Purpose::Act(p) = &confirm.purpose {
            if p.chat.is_some() {
                return self.close_chat_dialog(confirm, choice);
            }
            if p.act == Act::WriteProgram {
                if let Some(command) = self.close_write_dialog(p, choice) {
                    return command;
                }
            }
            if p.act == Act::BuildPrograms {
                if let Some(command) = self.close_build_dialog(choice) {
                    return command;
                }
            }
        }
        match (confirm.purpose, choice) {
            (
                Purpose::Act(Pending {
                    accept: Some(ask), ..
                }),
                Choice::Run | Choice::Record,
            ) => self.accept_said(*ask),
            (Purpose::Act(p), Choice::Run | Choice::Record) => match self.confirm_gate(&p) {
                Ok(()) => Command::Spawn(p),
                // A Re-check offered again whose crate changed: it can never
                // confirm — the offer goes (review N2-5).
                Err(why) if p.act == Act::Verify && self.try_again.as_ref() == Some(&p) => {
                    self.try_again = None;
                    self.notice = notice(format!(
                        "{}: {why}; choose Re-check from the menu again",
                        p.label
                    ));
                    Command::None
                }
                Err(why) => {
                    self.notice = notice(format!("{}: {why}", p.label));
                    if let Some((kind, d)) = features_edit::DraftKind::of_act(p.act)
                        .and_then(|k| self.draft(k).map(|d| (k, d)))
                    {
                        self.notice = notice(format!(
                            "{}: {why}; your {} draft is kept in {} — the menu offers {}",
                            p.label,
                            kind.noun(),
                            d.file.display(),
                            kind.continue_words()
                        ));
                    } else if let Some(tmp) = &p.cleanup {
                        self.notice = notice(format!(
                            "{}: {why}; the hand edit is kept in {} — E offers it again",
                            p.label,
                            tmp.join("edit").display()
                        ));
                    }
                    Command::None
                }
            },
            (Purpose::Act(p), Choice::Discard) => {
                let tmp = p.cleanup.clone().unwrap_or_default();
                self.forget_edit(&tmp);
                self.notice = notice("hand edit discarded");
                Command::Cleanup(tmp)
            }
            (Purpose::Act(p), _) if features_edit::DraftKind::of_act(p.act).is_some() => {
                let kind = features_edit::DraftKind::of_act(p.act).unwrap_or_default();
                self.notice = notice(match self.draft(kind) {
                    Some(d) => format!(
                        "{}: not run; your {} draft is kept in {} — the menu offers {}",
                        p.label,
                        kind.noun(),
                        d.file.display(),
                        kind.continue_words()
                    ),
                    None => format!("{}: not run", p.label),
                });
                Command::None
            }
            (Purpose::Act(p), _) => {
                self.notice = notice(match p.cleanup {
                    Some(_) => format!(
                        "{}: not run; the hand edit is kept — E offers it again",
                        p.label
                    ),
                    None => format!("{}: not run", p.label),
                });
                Command::None
            }
            (Purpose::Quit, Choice::QuitLeave) => {
                self.plan_run_stop(plan_run::Stop::Quit);
                self.recheck_run_cancel(true);
                Command::Quit
            }
            (Purpose::Quit, Choice::QuitStop) => {
                self.plan_run_stop(plan_run::Stop::Quit);
                self.recheck_run_cancel(true);
                Command::CancelAndQuit
            }
            (Purpose::Cancel, Choice::Stop) => {
                self.plan_run_stop(plan_run::Stop::Cancelled);
                self.recheck_run_cancel(false);
                self.chat_cancelled();
                Command::Cancel
            }
            (Purpose::NewChat, Choice::NewChat) => {
                self.plan_run_stop(plan_run::Stop::NewChat);
                self.chat_new_chat();
                Command::None
            }
            (Purpose::RunPlan(pieces), Choice::Run) => {
                self.plan_run_start(pieces, plan_run::RunChoice::Accept);
                // It writes outside the project only where its dialog said.
                self.plan_run_consent_shown(&confirm.body);
                Command::None
            }
            (Purpose::RunPlan(pieces), Choice::RunLeave) => {
                self.plan_run_start(pieces, plan_run::RunChoice::LeaveAccepting);
                Command::None
            }
            (Purpose::RunPlan(_), _) => {
                self.notice = notice("Run the plan: not run");
                Command::None
            }
            (Purpose::RecheckHere(pieces), Choice::Run) => {
                self.recheck_here_start(pieces);
                Command::None
            }
            (Purpose::RecheckHere(pieces), _) => {
                self.notice = notice(format!(
                    "{}: not run",
                    recheck_run::recheck_here_words(pieces.len())
                ));
                Command::None
            }
            (Purpose::Switch(action), Choice::NewChat) => match action.clone() {
                Action::OpenTool(id) => {
                    self.plan_run_stop(plan_run::Stop::LeftScreen);
                    self.chat_new_chat();
                    Command::OpenTool(id)
                }
                _ => {
                    self.leave_tool(true);
                    Command::None
                }
            },
            (Purpose::Switch(_), _) => Command::None,
            (Purpose::Connection, Choice::CheckAgain) => {
                self.chat_check_again();
                Command::None
            }
            (Purpose::Connection, _) => {
                if let Some(p) = &self.chat.problem {
                    self.notice = notice(format!(
                        "{} — the chat's items wait; choose Check the chat's connection when it \
                         is fixed",
                        p.title()
                    ));
                }
                Command::None
            }
            (Purpose::Quit | Purpose::Cancel | Purpose::NewChat, _) => Command::None,
            (
                Purpose::OpenEditor
                | Purpose::EditAgain
                | Purpose::FeaturesChanged
                | Purpose::Adopt,
                _,
            ) => Command::None,
        }
    }

    // ----- the run log -------------------------------------------------------

    /// A dialog answered (docs/RUN-LOG-DESIGN.md §2): its title and the
    /// button's label.
    fn log_dialog(&mut self, confirm: &Confirm, choice: Choice) {
        let label = confirm
            .dialog
            .buttons
            .iter()
            .find(|b| b.choice == choice)
            .map_or_else(|| "closed".to_string(), |b| b.label.to_string());
        let piece = match &confirm.purpose {
            Purpose::Act(p) => p.unit.clone(),
            _ => None,
        };
        self.runlog.push(
            runlog::Kind::Dialog,
            piece.as_deref(),
            format!("{} — {label}", confirm.title),
            None,
            runlog::Tone::Label,
        );
    }

    /// Each loop pass (docs/RUN-LOG-DESIGN.md §2, §7): the chat pane's new
    /// lines with the chat's piece, the permissions' rows, the notice row's
    /// text when it changed, and a write of the file that failed (said
    /// once).
    pub fn log_pass(&mut self) {
        let piece = self.asks.last_piece.clone();
        for l in std::mem::take(&mut self.chat.transcript.log) {
            self.runlog.push(
                runlog::Kind::Chat,
                piece.as_deref(),
                l.words,
                l.raw.as_deref(),
                chat_tone(l.tone),
            );
        }
        for (attempt, words, raw) in std::mem::take(&mut self.asks.pending_log) {
            let of = attempt
                .as_deref()
                .and_then(|a| self.asks.table.get(a).map(|h| h.unit.clone()))
                .or_else(|| piece.clone());
            self.runlog.push(
                runlog::Kind::Chat,
                of.as_deref(),
                words,
                raw.as_deref(),
                runlog::Tone::Dim,
            );
        }
        if let Some(words) = self.runlog.poll() {
            self.notice = notice(words);
        }
        let now_text = self.notice.as_ref().map(|n| n.text.clone());
        if let Some(text) = now_text
            .as_ref()
            .filter(|t| Some(*t) != self.last_logged_notice.as_ref())
        {
            self.runlog.push(
                runlog::Kind::Notice,
                piece.as_deref(),
                text.clone(),
                None,
                runlog::Tone::Notice,
            );
        }
        self.last_logged_notice = now_text;
    }

    /// The event loop's clock for this pass (the heartbeat, the Log view's
    /// live row and the "still waiting" rows tick with it).
    pub fn set_frame_clock(&mut self, now: Instant) {
        self.frame_now = Some(now);
    }

    /// The time the screen says: the frame's clock, never before the last
    /// input's.
    pub fn screen_now(&self) -> Instant {
        self.frame_now.map_or(self.now, |f| f.max(self.now))
    }

    /// A command starts: the pause for the chat ends when it is the chat's
    /// next command, or the person's own on the paused piece (they took
    /// it over). A person's command on another piece leaves it open: the
    /// chat is still answering, and the status row says so again once that
    /// command ends. The chat's answer going on is a row of its own: "the
    /// chat answered turn 1 after 14 min 42 s": the time it had the question
    /// ([`App::chat_took`]) when that answer came.
    fn end_chat_pause_for(&mut self, pending: &Pending) {
        let Some(p) = &self.chat_pause else {
            return;
        };
        let same_piece = p.piece.is_some() && p.piece == pending.unit;
        let Some(tag) = pending.chat.as_deref() else {
            if same_piece {
                self.chat_pause = None;
            }
            return;
        };
        if tag.answer.is_some() && same_piece {
            let turn = p
                .turn
                .map_or_else(|| "its turn".to_string(), |t| format!("turn {t}"));
            let came = (p.answers.iter()).find(|(id, _)| *id == tag.request_id);
            // No time is said that is not known: a chat stopped before it was
            // told can still find the question by itself.
            let after = came
                .and_then(|(_, took)| *took)
                .map_or_else(String::new, |took| {
                    format!(" after {}", crate::narrate::elapsed_words(took))
                });
            self.runlog.push(
                runlog::Kind::Chat,
                pending.unit.as_deref(),
                format!("the chat answered {turn}{after}"),
                None,
                runlog::Tone::Notice,
            );
        }
        self.chat_pause = None;
    }

    /// The chat that a command paused for is ended, or replaced by a new one,
    /// and that command did not go on: the status row says that of it, where its
    /// words are the last.
    pub(super) fn chat_pause_over(&mut self) {
        self.chat_pause = None;
        if let Some(over) = self.last.as_deref().and_then(crate::narrate::pause_over) {
            self.last = Some(over);
        }
    }

    /// Each loop pass at `now`: one continuous wait on the chat is written
    /// into the run log every [`STILL_WAITING_EVERY`] — "still waiting for
    /// the chat's answer to turn 1 — 5 min, heard 2 s ago" — from the
    /// heartbeat's clocks (how long the chat has had the question, Claude Code
    /// last heard from). Never more often: a pass that comes late writes the
    /// mark it reached, once. Only while the chat lives and owes the answer,
    /// and nothing of the chat's waits for the cockpit or the person, nor a run
    /// for the project: that wait has its own two rows
    /// ([`App::project_wait_seen`]).
    pub fn log_waits(&mut self, now: Instant) {
        self.project_wait_seen(now);
        self.chat_clock_seen(now);
        if !self.chat.alive() || self.asks.shown().is_some() || self.project_waits() {
            return;
        }
        // The cockpit has something of the chat's to answer first, its answer
        // perhaps; or a run's chat ended its reply without one, and the run
        // goes on by that at its next step.
        if !self.chat.held.is_empty() || (self.plan_run.is_some() && !self.chat.turn) {
            return;
        }
        let heard = self.chat.heard_ago(now);
        let every = STILL_WAITING_EVERY.as_secs();
        let took = (self.chat_pause.as_ref())
            .and_then(|p| self.chat_took(p, now))
            .map(|took| took.as_secs());
        let (Some(p), Some(took)) = (self.chat_pause.as_mut(), took) else {
            return;
        };
        let marks = u32::try_from(took / every).unwrap_or(u32::MAX);
        if marks <= p.logged {
            return;
        }
        p.logged = marks;
        let turn = p
            .turn
            .map_or_else(|| "its turn".to_string(), |t| format!("turn {t}"));
        let words = format!(
            "still waiting for the chat's answer to {turn} — {} min, heard {} ago",
            u64::from(marks) * every / 60,
            crate::narrate::elapsed_words(heard)
        );
        let piece = p.piece.clone();
        self.runlog.push(
            runlog::Kind::Chat,
            piece.as_deref(),
            words,
            None,
            runlog::Tone::Notice,
        );
    }

    /// `L` / `Ctrl-L`: the Log view, following the newest row.
    pub fn open_log(&mut self) {
        self.mode = Mode::Log {
            scroll: 0,
            follow: true,
            raw: false,
        };
    }

    /// The cockpit ends by `q`: said in the log, and the file closed.
    pub fn log_end(&mut self) {
        self.log_pass();
        self.runlog.push(
            runlog::Kind::Cockpit,
            None,
            "cockpit ended",
            None,
            runlog::Tone::Dim,
        );
        self.runlog.close();
    }

    // ----- the menu ----------------------------------------------------------

    /// `Enter`: the selection's menu, opened with a fresh check of the lock
    /// holder, its recommended item first and focused, with its reason.
    pub fn open_menu(&mut self) -> Command {
        self.refresh_holder();
        if self.in_project_view() || self.selection == Selection::ProjectHome {
            return self.open_project_menu();
        }
        let (mut items, reason) = self.menu_now();
        items.push(menu::explain_item());
        self.mode = Mode::Menu(Menu {
            on: self.selection.clone(),
            items,
            focus: 0,
            footer: None,
            reason,
            title: None,
            note: Vec::new(),
        });
        Command::None
    }

    /// The items of the selection's menu as it would open now, the recommended
    /// one first, and why it is.
    pub(crate) fn menu_now(&self) -> (Vec<Item>, Option<String>) {
        let project = self.in_project_view() || self.selection == Selection::ProjectHome;
        let (mut items, advice) = match project {
            true => (
                self.project_menu_items(),
                self.project_row_advice(&self.selection),
            ),
            false => (self.menu_items(), self.advice(&self.selection)),
        };
        let reason = menu::recommend(&mut items, advice.as_ref());
        (items, reason)
    }

    /// Act on a menu item (or an accelerator's item). When the item is the
    /// Next line's own step and it typed its request into the chat's empty
    /// input, that is remembered with the row ([`asks::Asks::offered`]):
    /// the Next line then says Enter sends it. The row's own step as last
    /// read, so that it is remembered too while the project cannot be read:
    /// the line says it once it can be.
    pub(crate) fn choose(&mut self, it: &Item) -> Command {
        let draft = !self.chat.input.is_empty();
        let command = self.choose_item(it);
        if !draft
            && self.focus == Focus::Chat
            && !self.chat.input.is_empty()
            && (self.advice_as_read(&self.selection).and_then(|a| a.action)).as_ref()
                == Some(&it.action)
        {
            self.asks.offered = Some((self.chat.input.text.clone(), self.selection.clone()));
        }
        command
    }

    /// What [`App::choose`] does for the item.
    fn choose_item(&mut self, it: &Item) -> Command {
        if let Some(why) = &it.greyed {
            self.notice = notice(format!("{}: {why}", it.label));
            return Command::None;
        }
        match &it.action {
            Action::Open => {
                self.focus = Focus::View;
                Command::None
            }
            Action::Fold => {
                let sel = self.selection.clone();
                let open = !self.expansion.is_open(&sel);
                self.set_open(&sel, open);
                Command::None
            }
            Action::Reread => Command::Reload,
            Action::Act(_) => {
                if let Some(p) = &it.pending {
                    self.ask(p.clone());
                }
                Command::None
            }
            Action::OpenUnit(id) => {
                self.jump(Selection::Unit(id.clone()));
                Command::None
            }
            Action::ChooseAttempt(id) => {
                let unit = Selection::Unit(id.clone());
                self.expansion.set(&unit, true);
                // The menu's rule exactly (review ENG-5/NEW-4): the faster
                // or changed try waiting first.
                let first = self
                    .snapshot
                    .unit(id)
                    .and_then(|u| crate::menu::accept_order(u).first().map(|a| a.to_string()));
                match first {
                    Some(a) => self.jump(Selection::Attempt(id.clone(), a)),
                    None => self.jump(unit),
                }
                self.notice = notice("look over its code, then Enter and Accept (or a)");
                Command::None
            }
            Action::ShowChecks => {
                if let Some(v) = self.shown_verdict().filter(|v| !v.checks.is_empty()) {
                    // A red record opens on its first failed check.
                    self.mode = Mode::Verdict {
                        selected: crate::view::first_check_shown(self, v),
                        scroll: 0,
                        follow: true,
                    };
                } else {
                    self.notice = notice("no check for what is shown");
                }
                Command::None
            }
            Action::Compare => {
                match self.diff() {
                    Ok(mode) => {
                        self.diff_rows = None;
                        self.mode = mode;
                    }
                    Err(why) => self.notice = notice(why),
                }
                Command::None
            }
            Action::HandEdit => match self
                .hand_edit_target()
                .and_then(|(unit, dir)| self.hand_edit_fresh(&dir).map(|()| (unit, dir)))
            {
                Ok((unit, crate_dir)) => Command::Edit { unit, crate_dir },
                Err(why) => {
                    self.notice = notice(why);
                    Command::None
                }
            },
            Action::Modify => {
                if let (Some(u), Some(a)) = (
                    self.unit_view().map(|u| u.unit.id.clone()),
                    self.shown_attempt().map(|a| a.record.id.clone()),
                ) {
                    let input = self.notes.get(&a).cloned().unwrap_or_default();
                    self.mode = Mode::Note {
                        input,
                        unit: u,
                        attempt: a,
                    };
                }
                Command::None
            }
            Action::ContinueKept => {
                if let Some(k) = self.kept_edits.last().cloned() {
                    self.mode = Mode::EditNote {
                        input: k.note,
                        unit: k.unit,
                        stage: k.stage,
                        tmp: k.tmp,
                    };
                }
                Command::None
            }
            Action::DiscardKept => {
                if let Some(k) = self.kept_edits.last().cloned() {
                    match self.hand_edit_argv(&k.unit, &k.stage, k.tmp.clone(), Some(&k.note)) {
                        Ok(p) => {
                            self.ask(p);
                            if let Mode::Dialog(c) = &mut self.mode {
                                c.title = format!(
                                    "Your kept hand edit of {}: keep it, record it, or discard it?",
                                    k.unit
                                );
                            }
                        }
                        Err(why) => {
                            self.notice = notice(format!(
                                "{why}; the hand edit is kept in {}",
                                k.tmp.join("edit").display()
                            ))
                        }
                    }
                }
                Command::None
            }
            Action::Cancel => {
                if self.running {
                    self.open_dialog(Purpose::Cancel);
                }
                Command::None
            }
            Action::Migrate => {
                if self.chat_connected() {
                    self.chat_migrate_item();
                }
                Command::None
            }
            Action::GenDriver => {
                if self.chat_connected() {
                    self.chat_gen_driver_item();
                }
                Command::None
            }
            Action::MakeFaster => {
                if self.chat_connected() {
                    self.chat_faster_item();
                }
                Command::None
            }
            Action::Revise => {
                if self.chat_connected() {
                    self.chat_revise_item();
                }
                Command::None
            }
            Action::AskChat => {
                if self.chat_connected() {
                    self.move_focus(Focus::Chat);
                }
                Command::None
            }
            Action::AskInChat { build } => {
                if self.chat_connected() {
                    self.chat_ask_project(*build);
                }
                Command::None
            }
            Action::CheckChat => {
                self.open_dialog(Purpose::Connection);
                Command::None
            }
            Action::EditFeatures => self.start_features_edit(),
            Action::DiscardFeaturesDraft => self.ask_discard_features_draft(),
            Action::CompareOutputs(side, workload) => {
                match self.compare_outputs(side, workload) {
                    Ok(mode) => {
                        self.diff_rows = None;
                        self.mode = mode;
                    }
                    Err(why) => self.notice = notice(why),
                }
                Command::None
            }
            Action::Project(act) => {
                self.ask_project(*act);
                Command::None
            }
            Action::AcceptProgram { id, run_name } => self.start_accept(id, *run_name),
            Action::Keep(row) => self.keep_chosen(row),
            Action::OpenTool(id) => match self.switch_refusal() {
                Some(why) => {
                    self.notice = notice(format!("Open tool {id}: {why}"));
                    Command::None
                }
                None if self.chat.has_conversation() => {
                    self.open_dialog(Purpose::Switch(Action::OpenTool(id.clone())));
                    Command::None
                }
                None => Command::OpenTool(id.clone()),
            },
            // A menu opened before the read that failed still holds it.
            Action::RunPlan if self.refused_unread() => Command::None,
            Action::RunPlan => {
                // The connection checked as a send checks it: before the
                // chat starts, and while a problem stands.
                let connected =
                    (self.chat.alive() && self.chat.problem.is_none()) || self.chat_connected();
                if let Some(why) = self.chat_unavailable().filter(|_| connected) {
                    self.notice = notice(format!("Run the plan: {why}"));
                } else if connected {
                    let pieces = self.plan_run_pieces();
                    if pieces.is_empty() {
                        self.notice = notice(
                            "Run the plan: no piece waits for its Rust — each has its Rust or a \
                             green try waiting for your Accept",
                        );
                    } else {
                        self.open_dialog(Purpose::RunPlan(pieces));
                    }
                }
                Command::None
            }
            Action::RecheckHere => {
                self.ask_recheck_here();
                Command::None
            }
            Action::BackToProject => {
                match self.switch_refusal() {
                    Some(why) => self.notice = notice(format!("Back to the project view: {why}")),
                    None if self.chat.has_conversation() => {
                        self.open_dialog(Purpose::Switch(Action::BackToProject))
                    }
                    // No conversation to lose: nothing is asked, and a run
                    // of the plan that has sent nothing yet stops as well.
                    None => self.leave_tool(false),
                }
                Command::None
            }
            Action::EditWorkloads => self.start_edit(features_edit::DraftKind::Workloads),
            Action::DiscardWorkloadsDraft => {
                self.ask_discard_draft(features_edit::DraftKind::Workloads)
            }
            Action::WriteBuildConfig => self.open_build_step(),
            Action::RunWith(id) => self.open_run_with(id),
            Action::DiscardBuildConfigDraft => {
                self.ask_discard_draft(features_edit::DraftKind::BuildConfig)
            }
            Action::Adopt => {
                self.ask_adopt();
                Command::None
            }
            Action::Explain => {
                self.open_explain(None);
                Command::None
            }
            Action::Propose { workloads } => {
                if self.chat_connected() {
                    self.chat_ask_proposal(*workloads);
                }
                Command::None
            }
            Action::EditFromProposal { workloads } => {
                self.start_edit_from_proposal(if *workloads {
                    features_edit::DraftKind::Workloads
                } else {
                    features_edit::DraftKind::Features
                })
            }
            Action::FixFile { .. } => {
                if self.chat_connected() {
                    self.chat_ask_fix();
                }
                Command::None
            }
            Action::BudgetPicker => {
                self.open_budget_picker();
                Command::None
            }
            Action::Budget(choice) => self.budget_chosen(it, *choice),
            Action::ExplainBudget => {
                self.explain_budget();
                Command::None
            }
            Action::PlanReport => {
                self.open_plan_report();
                Command::None
            }
        }
    }

    /// `i`: the card of the selected row (§9.5); Esc or `i` goes back to
    /// `back`, else to the panes.
    pub fn open_explain(&mut self, back: Option<Box<Mode>>) {
        let e = crate::explain::explain(self, &self.selection);
        self.mode = Mode::Explain {
            title: e.title,
            lines: e.card,
            scroll: 0,
            back,
        };
    }

    /// `p` accepts an earlier Rust of its piece again (Go back to …).
    fn going_back(&self, p: &Pending) -> bool {
        p.act == Act::Accept
            && p.unit
                .as_deref()
                .and_then(|u| self.snapshot.unit(u))
                .zip(p.attempt.as_deref())
                .is_some_and(|(u, a)| u.attempt(a).is_some_and(|at| u.earlier_rust(at)))
    }

    /// What an act's card says beyond its dialog, for an act whose dialog
    /// already says all its words: Map the project at length.
    fn act_more(&self, p: &Pending) -> Vec<String> {
        match p.act {
            Act::ProjectMap => vec![
                crate::view::project_pane::MAPPING_WORDS.to_string(),
                "A program it finds is offered, never taken: Accept makes one a tool you can \
                 open, scan, plan and move piece by piece."
                    .into(),
                "Map again whenever the build configuration or the project's files change; \
                 the map says when it is out of date."
                    .into(),
            ],
            Act::ProjectAsk => vec![
                "The model reads what the map recorded — the files, the functions they define, \
                 the build — and answers in a reply file; nothing is built."
                    .into(),
                "Its answer is advice: the card shows it beside each decision, with its why; \
                 you still pick the file when you accept."
                    .into(),
                "Asked in the chat, the chat answers; asked here, the command stops at the \
                 hand-off and says where the answer goes."
                    .into(),
            ],
            Act::SaveFeatures | Act::SaveWorkloads => vec![
                "Your draft becomes the file only now: the cockpit checked it when you left the \
                 editor, and the command checks it again before it writes."
                    .into(),
                "It refuses when the file changed since you started the draft: nothing of yours \
                 is overwritten."
                    .into(),
            ],
            Act::DropTry => vec![
                "A try waits when it stopped to ask a model and the answer never came. A piece \
                 that needs the answer to go on reads \"waiting for your answer\" until someone \
                 gives it."
                    .into(),
                "Dropping it is the way out when nobody will: the harness moves the try aside, \
                 so Scan, Refresh the plan and a new try are free again. Its record, its turns \
                 and the question stay readable in the dropped/ folder."
                    .into(),
                match self.waiting_try(p).map(is_hand_off) {
                    Some(true) => {
                        "Asking again later the same way (in the chat or on the command line) \
                         poses the same question if nothing changed (the turns already answered \
                         are replayed, at no cost), or a new one if the C or the plan changed \
                         since."
                    }
                    _ => {
                        "Asking again later is a try from the start: every turn is a new call to \
                         the model."
                    }
                }
                .into(),
            ],
            Act::SetBudget | Act::AcceptSpeed | Act::UnacceptSpeed => self.budget_card(p.act),
            Act::MakeFaster => self.faster_card(),
            Act::Revise => self.revise_card(p.unit.as_deref()),
            Act::CheckUp => checkup::card_lines(),
            _ => vec!["The dialog says all this act does.".into()],
        }
    }

    /// A plan was made: its units, or a plan with none (review ENG-3) —
    /// not the note that no plan exists yet.
    pub fn plan_made(&self) -> bool {
        // Before a scan the note says so, not "no plan": the plan file is
        // what tells.
        !self.snapshot.units.is_empty()
            || (self.snapshot.note.as_deref()
                != Some(crate::model::no_plan(&self.snapshot.ledger_rel()).as_str())
                && self.snapshot.ledger().plan_path().is_file())
    }

    /// The plan act's words: "Make the plan" the first time, then "Refresh
    /// the plan" (the whole-journey check, item 11).
    pub fn plan_label(&self) -> &'static str {
        if self.plan_made() {
            Act::Plan.label()
        } else {
            "Make the plan"
        }
    }

    /// What a scan does, in one sentence: no "again" before the first.
    fn scan_words(&self) -> String {
        let what = match self.snapshot.target.source_dir() {
            Some(_) => "every C file",
            None => "the tool's C files",
        };
        if self.snapshot.facts.is_none() {
            format!("Reads {what} and notes their functions and who calls whom.")
        } else {
            format!("Reads {what} again and notes what changed.")
        }
    }

    /// `i` in a dialog: the card of its act — what it does at length, what
    /// it reads and writes, how long it takes.
    pub fn act_card(&self, c: &Confirm) -> (String, Vec<String>) {
        match &c.purpose {
            Purpose::Act(p) => self.act_explained(p),
            // The build configuration's dialog keeps three lines; its card
            // holds the rest (the whole-journey check, item 11).
            Purpose::OpenEditor if self.editing == features_edit::DraftKind::BuildConfig => {
                let editor = features_edit::editor_name(&self.features_editor());
                let new = self
                    .draft(features_edit::DraftKind::BuildConfig)
                    .is_some_and(|d| d.expect == "none");
                (
                    c.title.clone(),
                    features_edit::build_config_card(&editor, new),
                )
            }
            Purpose::Adopt => {
                let file = harness_core::adopt::adoption_file()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|e| e.to_string());
                (
                    c.title.clone(),
                    crate::adoption::card_words(&file, self.not_adopted.as_deref()),
                )
            }
            _ => (c.title.clone(), c.body.clone()),
        }
    }

    /// The editor a draft dialog opens, as a command: the line a careful
    /// person checks (the whole-journey check, item 11).
    pub fn editor_command(&self) -> Option<String> {
        let d = self.draft(self.editing)?;
        // What runs, as a person would type it: the editor on the draft
        // (the cockpit runs it through `sh -c` so an EDITOR with words in
        // it works).
        let mut argv = features_edit::editor_argv(&self.features_editor(), &d.file, d.error_line);
        let file = argv.split_off(3);
        Some(format!("{} {}", self.features_editor(), shell_line(&file)))
    }

    /// The command an open dialog runs, as it shows it behind its command
    /// key ([`crate::dialog::COMMAND_KEY`]): an act's argv
    /// ([`shown_command`]), an editor's command line; `None` for a dialog
    /// that runs no command of its own.
    pub fn dialog_command(&self, c: &Confirm) -> Option<String> {
        match &c.purpose {
            Purpose::Act(p) => {
                let root = self.config.target.as_path();
                let name = root.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let named = !name.is_empty() && c.title.contains(name);
                Some(shown_command(
                    &p.argv,
                    self.home(),
                    named.then_some((root, name)),
                ))
            }
            Purpose::OpenEditor | Purpose::EditAgain => self
                .editor_command()
                .map(|line| crate::rust_program::tilde(&line, self.home())),
            Purpose::RecheckHere(pieces) => self.recheck_here_command(pieces),
            _ => None,
        }
    }

    /// An act's card: its words in full, what the dialog leaves out
    /// included.
    pub fn act_explained(&self, p: &Pending) -> (String, Vec<String>) {
        let (title, short) = self.dialog_words(p);
        let (_, mut card) = self.act_words(p);
        // A card that would say only what the dialog says says the rest
        // (the whole-journey check, item 18): the dialog's lines go.
        // Make it faster's card says what the dialog cannot: what the model
        // is told, what guards it, what it costs, what comes after.
        if card.iter().all(|l| short.contains(l)) || matches!(p.act, Act::MakeFaster | Act::Revise)
        {
            card = self.act_more(p);
        }
        // The full words, and what the dialog says that they do not: where
        // it writes, when they never name it.
        if !card.iter().any(|l| l.contains("rites")) {
            card.extend(short.into_iter().filter(|l| l.starts_with("Writes:")));
        }
        (title, card)
    }

    /// Close the card: back to the dialog it was opened from — its latch
    /// starting again, so nothing typed at the card presses a button — or
    /// to the panes.
    pub fn close_explain(&mut self, back: Option<Box<Mode>>) {
        self.mode = match back.map(|b| *b) {
            Some(Mode::Dialog(mut c)) => {
                let mut fresh = Dialog::new(c.dialog.kind, self.now);
                fresh.buttons = std::mem::take(&mut c.dialog.buttons);
                fresh.chat_rules = c.dialog.chat_rules;
                fresh.scroll = c.dialog.scroll;
                c.dialog = fresh;
                Mode::Dialog(c)
            }
            Some(other) => other,
            None => Mode::Normal,
        };
    }

    /// The accelerator `key`: the selection's menu item bound to it.
    fn accelerator(&mut self, key: &str) -> Command {
        self.refresh_holder();
        let items = self.menu_items();
        match items.iter().find(|i| i.accel == Some(key)) {
            Some(it) => {
                let it = it.clone();
                self.choose(&it)
            }
            None => {
                self.notice = notice(format!("{key}: nothing to do for the selection"));
                Command::None
            }
        }
    }

    // ----- Space: the next step -----------------------------------------------

    /// Space, or a click on the Next line (docs/COCKPIT-WRAPPER-DESIGN.md
    /// §9.8): the step of the Next line on screen, so the person never has
    /// to know where an act lives. An act of the selected row opens its own
    /// dialog (what its menu item does); a choice between the row's acts
    /// opens its menu on the recommended item; a step that lives on another
    /// row selects that row as a jump (Backspace comes back) and does that row's
    /// own step, in the same press — at most [`SPACE_HOPS`] rows away, then
    /// it stops on the row reached. Nothing runs without its dialog.
    pub fn space(&mut self) -> Command {
        // On the start screen (a click on its action): its action.
        if self.start.up {
            return self.start_space();
        }
        if self.plan_run.is_some() {
            self.notice = notice(self.plan_running());
            return Command::None;
        }
        if self.recheck_run.is_some() {
            self.notice = notice(self.recheck_running());
            return Command::None;
        }
        if self.running {
            self.notice = notice("a command is running (one at a time)");
            return Command::None;
        }
        self.refresh_holder();
        let mut next = self.pane_next(&self.selection.clone());
        let mut hops = 0;
        loop {
            let Some(a) = next else {
                self.notice = notice(self.tool_done());
                return Command::None;
            };
            match self.space_step(&a) {
                SpaceStep::Go(sel) => {
                    if hops == SPACE_HOPS
                        || !tree::exists(&self.snapshot, &self.files, &self.features, &sel)
                    {
                        return Command::None;
                    }
                    hops += 1;
                    self.jump(sel);
                    // As a followed link: the row reached is shown selected,
                    // and Esc there comes back along the jump.
                    if self.focus == Focus::View {
                        self.focus = Focus::Files;
                    }
                    self.tree_follow = true;
                    // The row reached: its own step.
                    let here = self.selection.clone();
                    // The real-inputs differences are read there: Space
                    // shows them and goes no further.
                    if here == Selection::Inputs && a.action.is_none() {
                        return Command::None;
                    }
                    next = self.space_next_on(&here);
                }
                SpaceStep::Menu => {
                    let command = self.open_menu();
                    // Space opened a choice: said first (fix 14 of the
                    // newcomer walk), so a menu is not a surprise.
                    if let Mode::Menu(m) = &mut self.mode {
                        let ways = m
                            .items
                            .iter()
                            .filter(|i| i.greyed.is_none() && i.action != Action::Explain)
                            .count();
                        m.note.insert(
                            0,
                            if ways == 2 {
                                SPACE_CHOICE.into()
                            } else {
                                SPACE_CHOICES.into()
                            },
                        );
                    }
                    return command;
                }
                SpaceStep::Item(it) => return self.choose(&it),
                SpaceStep::Done => {
                    self.notice = notice(self.tool_done());
                    return Command::None;
                }
                // The line itself is said: a step the cockpit cannot take
                // now says why in its own words (the chat off), and the
                // Project view's "pick the program to move" is what Space
                // can only say.
                SpaceStep::Nothing if !a.text.is_empty() => {
                    self.notice = notice(a.told());
                    return Command::None;
                }
                SpaceStep::Nothing => {
                    self.notice = notice("nothing to do now — the Next line says why");
                    return Command::None;
                }
            }
        }
    }

    /// What Space does for the Next line `a` on the selected row.
    pub fn space_step(&self, a: &crate::next::Advice) -> SpaceStep {
        self.space_step_on(a, &self.selection)
    }

    /// Where Space ends from row `sel`, by the steps [`App::space`] takes and
    /// moving nothing: a row it stops on, or what it does on the last one; and
    /// that row's Next step.
    pub(crate) fn space_end(&self, mut sel: Selection) -> (SpaceStep, crate::next::Advice) {
        let mut next = self.pane_next(&sel);
        let mut hops = 0;
        loop {
            let Some(a) = next else {
                return (SpaceStep::Done, crate::next::Advice::default());
            };
            let to = match self.space_step_on(&a, &sel) {
                SpaceStep::Go(to) => to,
                end => return (end, a),
            };
            let there = tree::exists(&self.snapshot, &self.files, &self.features, &to);
            let shown = to == Selection::Inputs && a.action.is_none();
            if hops == SPACE_HOPS || !there || shown {
                return (SpaceStep::Go(to), a);
            }
            hops += 1;
            next = self.space_next_on(&to);
            sel = to;
        }
    }

    /// The Next step of a row that Space went to.
    fn space_next_on(&self, sel: &Selection) -> Option<crate::next::Advice> {
        if self.in_project_view() {
            self.project_row_advice(sel)
        } else {
            self.pane_next(sel)
        }
    }

    /// [`App::space_step`] on row `sel`, selected or not.
    fn space_step_on(&self, a: &crate::next::Advice, sel: &Selection) -> SpaceStep {
        if let Some(at) = a.at.as_ref().filter(|at| *at != sel) {
            return SpaceStep::Go(at.clone());
        }
        // Reading the project again is every row's (the row back to the
        // project view has no such item in its menu).
        if a.action == Some(Action::Reread) {
            return SpaceStep::Item(Box::new(menu::reread_item()));
        }
        if a.is_done() {
            return SpaceStep::Done;
        }
        match &a.action {
            Some(Action::OpenUnit(id)) if *sel != Selection::Unit(id.clone()) => {
                return SpaceStep::Go(Selection::Unit(id.clone()));
            }
            // The try to accept, as the menu item opens it: the faster or
            // changed try waiting first.
            Some(Action::ChooseAttempt(id)) => {
                if let Some(u) = self.snapshot.unit(id) {
                    return SpaceStep::Go(match crate::menu::accept_order(u).first() {
                        Some(a) => Selection::Attempt(id.clone(), a.to_string()),
                        None => Selection::Unit(id.clone()),
                    });
                }
            }
            _ => {}
        }
        let Some(want) = &a.action else {
            return if a.choice {
                SpaceStep::Menu
            } else {
                SpaceStep::Nothing
            };
        };
        let items = if self.in_project_view() || *sel == Selection::ProjectHome {
            self.project_menu_items_on(sel)
        } else {
            self.menu_items_on(sel)
        };
        match items.into_iter().find(|i| &i.action == want) {
            Some(it) if a.choice && it.greyed.is_none() => SpaceStep::Menu,
            Some(it) => SpaceStep::Item(Box::new(it)),
            // The act is not this row's: the row it belongs to (a piece's
            // for its Rust, file or function; the tool row's for the rest).
            None => match self.home_row(sel) {
                Some(home) => SpaceStep::Go(home),
                None if a.choice => SpaceStep::Menu,
                None => SpaceStep::Nothing,
            },
        }
    }

    /// The row whose menu holds the acts a row only shows: its piece's,
    /// else the tool row's (a piece's own row leads there too: Scan and the
    /// plan are the tool row's).
    fn home_row(&self, sel: &Selection) -> Option<Selection> {
        match sel {
            Selection::Unit(_) => Some(Selection::Project),
            Selection::Project
            | Selection::MapProject
            | Selection::Program(_)
            | Selection::Tool(_)
            | Selection::NotCompiled(_)
            | Selection::ProjectHome
            | Selection::ProjectGroup(_) => None,
            Selection::Crate(_)
            | Selection::Attempt(..)
            | Selection::File(_)
            | Selection::Function(..) => Some(
                self.owning_unit(sel)
                    .and_then(|u| self.snapshot.units.get(u))
                    .map_or(Selection::Project, |u| Selection::Unit(u.unit.id.clone())),
            ),
            Selection::Dir(_)
            | Selection::Units
            | Selection::Features
            | Selection::Feature(_)
            | Selection::Speed
            | Selection::Inputs
            | Selection::RustProgram => Some(Selection::Project),
        }
    }

    // ----- the project summary --------------------------------------------

    /// Where the details open: at the end of the last command's words;
    /// after the set-up chain, at its top (the Accept's words first), or,
    /// when the chain stopped at a failure, on the failed step's heading
    /// ([`DETAILS_AT_LAST_HEADING`]).
    pub fn details_start(&self) -> usize {
        if self.chain_runs.is_empty() {
            return usize::MAX / 2;
        }
        let failed = self.run.as_ref().is_some_and(|r| {
            r.status
                .as_ref()
                .is_some_and(|(code, signal)| *code != Some(0) || signal.is_some())
        });
        if failed {
            DETAILS_AT_LAST_HEADING
        } else {
            0
        }
    }

    /// The project's Next step, stated as a fact (§3), and the menu item it
    /// points to — model work only ever recommended, never started.
    pub fn next_step(&self) -> Option<crate::next::Advice> {
        self.next_step_from(true)
    }

    /// The tool's Next step past how its program is run: the step the
    /// tool row's menu opens a piece for even while the Next line names
    /// the run's dialog.
    pub fn next_step_past_run(&self) -> Option<crate::next::Advice> {
        self.next_step_from(false)
    }

    /// [`App::next_step`], with the run's dialog after the set-up
    /// ([`App::run_ask_advice`]) only when `run_ask`. While the project
    /// cannot be read there is one step, to read it again.
    fn next_step_from(&self, run_ask: bool) -> Option<crate::next::Advice> {
        if self.plan_run.is_none() && self.recheck_run.is_none() {
            if let Some(again) = self.read_again_advice() {
                return Some(again);
            }
        }
        self.next_step_as_read(run_ask)
    }

    /// The tool's Next step by the project as last read, whether it can be
    /// read now or not: what the drawings that stay as last read go by (the
    /// step line, which start screen it is). Never a step to offer.
    pub(crate) fn next_step_as_read(&self, run_ask: bool) -> Option<crate::next::Advice> {
        use crate::next::Advice;
        let say = |text: String, action: Option<Action>| {
            Some(Advice {
                text,
                action,
                ..Advice::default()
            })
        };
        // While the plan runs, its line is the step.
        if self.plan_run.is_some() {
            return say(plan_run::capitalized(self.plan_running()), None);
        }
        // While the pieces are re-checked, likewise.
        if self.recheck_run.is_some() {
            return say(plan_run::capitalized(self.recheck_running()), None);
        }
        // The stale paths hold the missing files too (review ENG-6).
        let Some(since) = self.snapshot.since_scan() else {
            return say(
                "Nothing is scanned yet — Scan the project".into(),
                Some(Action::Act(Act::Scan)),
            );
        };
        // Before the scan: a scan stops at a part that is missing, and the
        // part's own way out names the scan where it is needed.
        if let Some((u, part)) = (self.snapshot.units.iter())
            .filter(|u| u.report.status != "blocked")
            .find_map(|u| Some((u, u.report.part_out_of_date.as_ref()?)))
        {
            return say(
                format!("{}: {}", u.unit.id, part.words()),
                crate::next::part_action(part),
            );
        }
        if since.total() > 0 {
            // A file the scan never saw is never called changed.
            let (n, what) = match (since.changed, since.new) {
                (n, 0) => (n, "changed since the scan"),
                (0, n) => (n, "not scanned yet"),
                (c, n) => (c + n, "changed or new since the scan"),
            };
            return say(
                format!(
                    "{n} file{} {what} — Scan the project again",
                    if n == 1 { "" } else { "s" }
                ),
                Some(Action::Act(Act::Scan)),
            );
        }
        // Only a missing plan: a plan with no units is a plan (review ENG-3).
        if !self.plan_made() {
            return Some(Advice {
                text: "Make the plan".into(),
                action: Some(Action::Act(Act::Plan)),
                // The menu's "recommended:" line says why, not the item again.
                reason: Some("no plan yet".into()),
                ..Advice::default()
            });
        }
        // Right after the set-up made the plan: how the program is run, when
        // its whole-program check stayed off (it never held the set-up up).
        if let Some(a) = self.run_ask_advice().filter(|_| run_ask) {
            return Some(a);
        }
        // A harness command is writing a piece's records right now: said,
        // and nowhere to go until it is done (a few seconds).
        if let Some((u, b)) =
            self.snapshot
                .units
                .iter()
                .zip(&self.files.units)
                .find_map(|(u, i)| match &i.state {
                    UnitState::Busy(b) => Some((u, b)),
                    _ => None,
                })
        {
            return say(b.next(&u.unit.id), None);
        }
        // A blocked unit's files left: refreshing the plan never makes it
        // fresh, so it is no next step.
        if let Some(u) = self
            .snapshot
            .units
            .iter()
            .find(|u| !u.report.source_fresh && u.report.status != "blocked")
        {
            return say(
                format!(
                    "{}'s C changed since it was planned — scan, refresh the plan, then review \
                     its diff",
                    u.unit.id
                ),
                Some(Action::Act(Act::Plan)),
            );
        }
        let states: Vec<(&str, &UnitState)> = self
            .snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .map(|(u, i)| (u.unit.id.as_str(), &i.state))
            .collect();
        // Two or more pieces whose last check was made elsewhere:
        // all of them re-checked here in one go (one piece keeps its own
        // line below, naming it).
        let here = self.recheck_here_offered();
        if here > 0 {
            return say(
                recheck_run::recheck_here_words(here),
                Some(Action::RecheckHere),
            );
        }
        // A unit that needs attention: its cause and what to do, on it.
        for (id, s) in &states {
            if let UnitState::Attention(cause) = s {
                return say(
                    format!("{id} needs attention: {}", cause.short()),
                    Some(Action::OpenUnit(id.to_string())),
                );
            }
        }
        if let Some((id, _)) = states.iter().find(|(_, s)| **s == UnitState::Failing) {
            return say(
                format!("{id} is failing: its last check was red"),
                Some(Action::OpenUnit(id.to_string())),
            );
        }
        // A plan run offered re-checks every piece behind at its end, so
        // no Re-check step comes before its offer (after a run's stop Space
        // starts a new one); the Re-check stays in the tool row's menu.
        let run_pieces = self.plan_run_offered();
        // Pieces in Rust whose check is out of date only because a piece
        // they are checked with changed: each is behind
        // ([`harness_core::status::needs_recheck`]), so the one Re-check of
        // every piece behind takes them all.
        let due: Vec<&str> = states
            .iter()
            .filter(|(_, s)| matches!(s, UnitState::RecheckDue(_)))
            .map(|(id, _)| *id)
            .collect();
        let behind = self.behind_pieces().len();
        if let (Some(first), 0, 1..) = (due.first(), run_pieces, behind) {
            let facts = match due.len() {
                1 => format!("{first} is in Rust with a check that is out of date"),
                n => format!("{n} pieces are in Rust with a check that is out of date"),
            };
            return say(
                format!("{facts} — {}", recheck_behind_next(behind)),
                Some(Action::Act(Act::RecheckBehind)),
            );
        }
        // 5. The person's features, not mapped (or the map out of date).
        let scenarios = match &self.snapshot.features {
            harness_core::features::FeatureSnapshot::Valid { features, .. } => {
                features.scenarios.len()
            }
            _ => 0,
        };
        if scenarios > 0 && !self.features.map.current() && !self.features.no_single_main {
            return say(
                "Map the features".into(),
                Some(Action::Act(Act::MapFeatures)),
            );
        }
        // 6. Pieces with Rust whose verdict does not cover the features on
        // the program as it stands: all of them in one Re-check
        // (`verify --behind`), once no plan run is offered (its end
        // re-checks them); else a unit the F3 rule names that it would not
        // pick (review C3), opened.
        if behind > 0 && run_pieces == 0 {
            return say(
                recheck_behind_next(behind),
                Some(Action::Act(Act::RecheckBehind)),
            );
        }
        if let Some(u) = self.features_recheck().next() {
            return say(
                format!("Re-check {u} — your features are not checked on it"),
                Some(Action::OpenUnit(u.clone())),
            );
        }
        // A GREEN attempt waiting for the person, on a unit with no Rust
        // accepted yet (on a verified one it would be a Replace) — once no
        // plan run is offered: after a run's stop Space starts a new one.
        let no_rust = |s: &UnitState| s.before_rust();
        if let Some(u) = self
            .snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .find(|(u, i)| no_rust(&i.state) && crate::next::acceptable(u).is_some())
            .map(|(u, _)| u)
            .filter(|_| run_pieces == 0)
        {
            return say(
                format!("{} has a GREEN try waiting for you — Accept it", u.unit.id),
                Some(Action::OpenUnit(u.unit.id.clone())),
            );
        }
        // A green try waiting over a piece's Rust in use (the round after
        // Make it faster, docs/SPEED-BUDGET-DESIGN.md §4): accept it.
        if let Some((u, a)) = self
            .snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .filter(|(_, i)| matches!(i.state, UnitState::Migrated(_) | UnitState::OriginUnknown))
            .find_map(|(u, _)| u.changed_try().map(|a| (u, a)))
        {
            return say(
                format!(
                    "Accept {}'s {} try {} — the judge found the same behaviour",
                    u.unit.id,
                    if harness_core::attempts::speed_note_by(&a.record) {
                        "faster"
                    } else {
                        "changed"
                    },
                    short_id(&a.record.id)
                ),
                Some(Action::OpenUnit(u.unit.id.clone())),
            );
        }
        // The round after Make it faster goes on (docs/COCKPIT-WRAPPER-DESIGN.md
        // §9.8): accepted and re-checked, the piece whose Rust changed since
        // its speed was measured is measured again, before a new piece moves
        // — only while one is left to move: once every piece is in Rust the
        // line leads to the finish alone, and speed stays on its rows.
        if states.iter().any(|(_, s)| s.before_rust()) {
            if let Some(a) = self.piece_tool_advice(true) {
                return Some(a);
            }
        }
        // Units with no Rust yet that can move: the first, in the plan's
        // execution order (leaves first), so the program gains its Rust
        // bottom-up; the piece holding main moves last, once every other
        // piece is in Rust (it is one of them only then), and a piece no
        // test program can check stays C (not one of them).
        let in_order: Vec<(&str, &UnitState)> = self
            .snapshot
            .execution_order()
            .into_iter()
            .filter_map(|i| states.get(i).copied())
            .collect();
        // A piece whose attempt waits for an answer: answer it, before any
        // new attempt (fix pass, item 3).
        if let Some((id, _)) = states.iter().find(|(_, s)| **s == UnitState::Waiting) {
            return say(
                format!("{id} waits for your answer"),
                Some(Action::OpenUnit(id.to_string())),
            );
        }
        // One the chat answers now is not the person's, but no new try
        // starts beside it either: said, with the way to look.
        if let Some((id, _)) = states.iter().find(|(_, s)| **s == UnitState::ChatAnswering) {
            return say(
                format!(
                    "the chat is answering {id}'s question — nothing to do{}",
                    self.stop_the_chat(crate::next::CHAT_STOP_NEXT)
                ),
                Some(Action::OpenUnit(id.to_string())),
            );
        }
        if let Some((id, _)) = (states.iter()).find(|(_, s)| **s == UnitState::WaitsForProject) {
            return say(
                format!("{id}'s question goes on once the project can be read"),
                Some(Action::OpenUnit(id.to_string())),
            );
        }
        let movable = |(_, s): &&(&str, &UnitState)| no_rust(s);
        // Nothing else to move: a piece whose answer is kept, not judged.
        if !in_order.iter().any(|p| movable(&p)) {
            if let Some((id, _)) = in_order.iter().find(|(_, s)| **s == UnitState::Kept) {
                return say(
                    format!("{id}'s Rust is kept, not judged yet"),
                    Some(Action::OpenUnit(id.to_string())),
                );
            }
        }
        // The one count about moving: the pieces that can move are the
        // denominator (the whole-journey check, item 4).
        let (pieces, done, _) = crate::explain::piece_counts(self);
        // Which piece it is, of those that can move: the line says what
        // Space does, the count after it (the cold walk on cJSON,
        // 2026-12-14: "Its one piece that can move is not in Rust yet —
        // open u-cJSON" led with a fact).
        let which = match (pieces, done) {
            (0 | 1, _) => "the one piece that can move".to_string(),
            (m, 0) => format!("the first of the {m} pieces that can move"),
            (m, d) if d + 1 == m => format!("the last piece to move ({d} of {m} in Rust)"),
            (m, d) => format!("the next piece to move ({d} of {m} in Rust)"),
        };
        // With the chat on, every piece that can move in one go
        // (docs/RUN-THE-PLAN-DESIGN.md); a piece's own row keeps its steps.
        if run_pieces > 0 {
            return say(plan_run::next_words(run_pieces), Some(Action::RunPlan));
        }
        // A unit with its test program moves first; with none ready, the
        // first unit is opened for its test program (§9.4). One line, the
        // verb — key form (fix pass, item 6).
        if let Some((id, _)) = in_order
            .iter()
            .filter(movable)
            .find(|(_, s)| !s.needs_test_program())
        {
            return say(
                format!("Migrate {id}, {which} — the chat writes its Rust"),
                Some(Action::Migrate),
            );
        }
        if let Some((id, _)) = in_order.iter().find(movable) {
            return say(
                format!("Open {id}, {which}"),
                Some(Action::OpenUnit(id.to_string())),
            );
        }
        // A piece behind that no Re-check takes: what it waits for is the
        // person's to give, and its card says it. After every step that
        // does not hang on it.
        if let Some(id) = self.behind_not_checkable().first() {
            return say(
                format!("{id} is in Rust and waits for you before it can be checked again"),
                Some(Action::OpenUnit(id.clone())),
            );
        }
        // Everything that can move is in Rust and green: what a person
        // sees, then speed.
        let in_rust =
            |s: &UnitState| matches!(s, UnitState::Migrated(_) | UnitState::OriginUnknown);
        if !states.iter().any(|(_, s)| in_rust(s))
            || !states
                .iter()
                .all(|(_, s)| in_rust(s) || s.stays_c() || **s == UnitState::Blocked)
        {
            return None;
        }
        // One line, `verb — key` (2026-10-20): why one stays C is the
        // Units row's hint and card, not this line.
        let stay = self.pieces_that_stay_c();
        // Every other piece in Rust, the program's start waiting only for
        // its judge: the way to set it up is on its card.
        if let Some((u, _)) = self
            .snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .find(|(u, i)| {
                i.state == UnitState::MovesLast
                    && u.program_start()
                        .is_some_and(|p| p.still_c.is_empty() && p.check_off.is_some())
            })
        {
            // A tool the project map made: its dialog says how.
            if let Some(tool) = self.open_tool_run_off() {
                return say(
                    format!(
                        "{} — {} can move now, but its judge, the whole-program check, is not \
                         set up",
                        typed_ask::run_step(&tool),
                        u.unit.id
                    ),
                    Some(Action::RunWith(tool)),
                );
            }
            return say(
                format!(
                    "{} can move now, but its judge, the whole-program check, is not set up — \
                     open it to see how",
                    u.unit.id
                ),
                Some(Action::OpenUnit(u.unit.id.clone())),
            );
        }
        // Every piece in Rust and checked: the line leads only to the finish
        // (the cold walk of 2026-12-15). Features and Speed are extras: they
        // keep their rows and menus and are never the step here — but a
        // measurement that found the program behaving differently is about
        // what it does, not its speed, and is said first.
        if let Some(a) = self.difference_tool_advice() {
            return Some(a);
        }
        // The whole program on real inputs (docs/topics/judge.md "Many
        // real inputs"), when there is a check to run or its differences to
        // read; then the finished program written to a folder (docs/
        // SCHEMAS.md "`harness export`"), or written again after a change;
        // never for an unfinished program. A check that compared nothing comes
        // to the same again: the step after it is the write, which says so.
        if let Some(a) = self
            .inputs_tool_advice()
            .or_else(|| self.rust_program_tool_advice())
        {
            return Some(a);
        }
        // Written, and nothing newer: the finish line, an end, not a step.
        if let Some(words) = self.finished_program_words() {
            return say(words, None);
        }
        let done = self.finished_words(stay);
        // Up to date and the runs agreed, written and up to date: the
        // finished tool says so too.
        say(
            finished_line(
                &done,
                self.checks_end_words().as_deref(),
                self.rust_program_done_words().as_deref(),
            ),
            None,
        )
    }

    /// How many pieces of the program stay C: those that cannot move, and one
    /// set aside too, while it is a piece of the program. Once every piece
    /// that can move is in Rust, these are all that are not: what every line
    /// of a tool with nothing left counts ([`App::finished_words`],
    /// [`App::tool_done`]).
    pub(crate) fn pieces_that_stay_c(&self) -> usize {
        (self.snapshot.units.iter().zip(&self.files.units))
            .filter(|(u, info)| {
                u.is_piece() && (info.state.stays_c() || info.state == UnitState::Blocked)
            })
            .count()
    }

    /// The finished tool's words with `stay` pieces staying C: the
    /// program built by cargo alone when every piece, the program's start
    /// too, is in Rust; else as far as this version goes, the pieces that
    /// stay C counted (the start among them while it cannot move).
    pub fn finished_words(&self, stay: usize) -> String {
        match stay {
            0 if self.builds_with_cargo_alone() => ALL_IN_RUST_WORDS.to_string(),
            0 => "Done as far as this version goes — every piece is in Rust".to_string(),
            1 => "Done as far as this version goes — 1 piece stays C".into(),
            n => format!("Done as far as this version goes — {n} pieces stay C"),
        }
    }

    // ----- keys ---------------------------------------------------------------

    /// A bracketed paste: text for a note being typed (line breaks become
    /// spaces), ignored anywhere else — a paste never answers a dialog.
    pub fn on_paste(&mut self, text: &str) {
        // Keyboard input: a held press is dropped (review N-C1-1), and two
        // presses around it are no double click.
        self.held = None;
        self.down = None;
        self.last_press = None;
        if self.focus == Focus::Chat && self.chat_on && matches!(self.mode, Mode::Normal) {
            let now = self.now;
            self.chat_paste(text, now);
            return;
        }
        let clean: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let (dropped, max) = match &mut self.mode {
            Mode::Note { input, .. } => {
                (push_bounded(input, &clean, MAX_NOTE_BYTES), MAX_NOTE_BYTES)
            }
            Mode::EditNote { input, .. } => (
                push_bounded(input, &clean, MAX_EDIT_NOTE_BYTES),
                MAX_EDIT_NOTE_BYTES,
            ),
            Mode::RunName { input, .. } => (
                push_bounded(input, &clean, crate::project::MAX_RUN_NAME),
                crate::project::MAX_RUN_NAME,
            ),
            Mode::ProgramField { input, .. } => (
                push_bounded(input, &clean, crate::rust_program::MAX_FOLDER_BYTES),
                crate::rust_program::MAX_FOLDER_BYTES,
            ),
            Mode::Typed(t) => {
                t.problem = None;
                t.moved = false;
                (
                    push_bounded(&mut t.input, &clean, typed_ask::MAX_INPUT),
                    typed_ask::MAX_INPUT,
                )
            }
            _ => {
                self.notice = notice("paste ignored outside a note");
                return;
            }
        };
        if dropped > 0 {
            self.notice = notice(format!(
                "the paste did not fit: {dropped} bytes dropped (a note is at most {max} bytes)"
            ));
        }
    }

    fn stash_note(&mut self, tmp: &Path, note: String) {
        if let Some(k) = self.kept_edits.iter_mut().find(|k| k.tmp == tmp) {
            k.note = note;
        }
    }

    /// Handle one key press read at `now`.
    pub fn on_key(&mut self, key: KeyEvent, now: Instant) -> Command {
        // A key between two presses: they are no double click (review
        // ENG-B-7). A key while a press is held drops it: its release never
        // answers what the key opened meanwhile (reviews N-C1-1, N-C2-1,
        // N-C3-1).
        self.last_press = None;
        self.held = None;
        self.down = None;
        // Keys within 5 ms of each other are one burst (a paste without
        // bracketed paste, a key repeat — docs/CHAT-PANE-DESIGN.md §3.2).
        self.asks.key_read(now, self.input_pending);
        // The typing guard: the chat's typing never reaches the panes.
        if self.guarded(key) {
            return Command::None;
        }
        let panes = |mode: &Mode| matches!(mode, Mode::Normal | Mode::Details { .. });
        let was_panes = panes(&self.mode);
        let command = self.key_event(key, now);
        // A key in the panes (the details pass most keys to them) follows
        // again: the tree its selection when the focus is (or moved) there,
        // a list its chosen link in the View — never a key into or out of
        // an overlay (reviews USE-B-13, N-C3-3, N2-7).
        if was_panes && panes(&self.mode) {
            match self.focus {
                Focus::Files => self.tree_follow = true,
                Focus::View => self.view_follow = true,
                Focus::Chat => {}
            }
        }
        command
    }

    /// A key, from the keyboard or pressed by a click.
    fn key_event(&mut self, key: KeyEvent, now: Instant) -> Command {
        self.now = now;
        // A notice clears on the next key (a new one may replace it) — not
        // on text typed into the chat (docs/CHAT-PANE-DESIGN.md §5.4).
        let typing = self.focus == Focus::Chat
            && matches!(self.mode, Mode::Normal)
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && matches!(
                key.code,
                KeyCode::Char(_)
                    | KeyCode::Backspace
                    | KeyCode::Delete
                    | KeyCode::Left
                    | KeyCode::Right
            );
        if !typing && self.notice.as_ref().is_some_and(|n| n.at < now) {
            self.notice = None;
        }
        // The plan's summary yields its row to the hint line at the first
        // key, as `Last:` does (`c` still shows the run's lines).
        self.plan_notice = None;
        self.start_early_seen();
        let at_hand = self.start_at_hand();
        let command = self.on_key_inner(key, now);
        self.start_by_hand(at_hand);
        command
    }

    /// One input event, read at `now` — the event loop's step, here so it
    /// is tested (review TEST-B-3). Every input read restarts an open
    /// dialog's quiet time: a key, a paste, a resize, the mouse. `late`:
    /// how long it may have waited in the queue ([`QueueClock`]).
    pub fn on_event(&mut self, event: TermEvent, now: Instant, late: Duration) -> Command {
        self.on_input(now);
        match event {
            TermEvent::Key(key) if key.kind == KeyEventKind::Press => self.on_key(key, now),
            TermEvent::Mouse(mouse) => {
                let at_hand = self.start_at_hand();
                let command = self.on_mouse(mouse, now, late);
                self.start_by_hand(at_hand);
                command
            }
            TermEvent::Paste(text) => {
                self.on_paste(&text);
                Command::None
            }
            _ => Command::None,
        }
    }

    // ----- the mouse (§7) --------------------------------------------------------

    /// One mouse event, read at `now`; `late`: how long it may have waited
    /// in the input queue (every window below allows for it). Every gesture
    /// ends in what a key does, through the same paths. Rows, links, panes
    /// and ▸ answer the press; keys, buttons and menu items answer the
    /// release on the same spot, in the same screen (review SAFE-B-6: a
    /// press dragged off does nothing, and the release is read before a
    /// click hands the terminal over — PROC-B-1). A dialog's button answers
    /// a click a second after the dialog opened ([`crate::dialog::CLICK_SETTLE`]),
    /// and any but the safe one only once a frame showed it armed.
    pub fn on_mouse(&mut self, ev: MouseEvent, now: Instant, late: Duration) -> Command {
        self.now = now;
        self.last_mouse = Some(now);
        // A mouse move or click: the plan's summary yields to the hint
        // line, as at a key.
        if self.mouse {
            self.plan_notice = None;
        }
        // A click is no key of a burst: the keys it presses (a hint's
        // `Enter`) are the person's own (fix check N10).
        self.asks.burst = false;
        let frame = self.layout.frame;
        // Ctrl or Alt held: never an answer, as with keys (review SAFE-B-5)
        // — likely an attempt to select text the terminal did not take.
        let modified = ev
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if !self.mouse || modified || !frame.contains(Position::new(ev.column, ev.row)) {
            self.down = None;
            self.held = None;
            return Command::None;
        }
        let at = (ev.column, ev.row);
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.notice.as_ref().is_some_and(|n| n.at < now) {
                    self.notice = None;
                }
                let said = self.notice.clone();
                self.start_early_seen();
                self.held = None;
                self.asks.last_press = Some(now);
                // A click ends the typing guard — unless it took the focus
                // out of the chat (docs/CHAT-PANE-DESIGN.md §5.4).
                let was_chat = self.focus == Focus::Chat;
                self.asks.guard = false;
                let command = self.press(at, now, late);
                if was_chat && self.focus != Focus::Chat {
                    self.asks.leaving_chat(now, !self.chat.input.is_empty());
                }
                self.down = Some(Down {
                    cell: at,
                    said: self.notice != said,
                });
                command
            }
            MouseEventKind::Up(MouseButton::Left) => self.release(at, now),
            MouseEventKind::ScrollUp => self.wheel(at, -1, now),
            MouseEventKind::ScrollDown => self.wheel(at, 1, now),
            MouseEventKind::ScrollLeft => self.wheel_sideways(at, -1),
            MouseEventKind::ScrollRight => self.wheel_sideways(at, 1),
            _ => Command::None,
        }
    }

    /// The region of the last frame at `at`: the one recorded last (on top).
    fn hit_at(&self, (x, y): (u16, u16)) -> Option<(Rect, Hit)> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(Position::new(x, y)))
            .cloned()
    }

    /// The pane at `at`, whatever is drawn over it.
    fn pane_at(&self, (x, y): (u16, u16)) -> Option<Focus> {
        self.hits.iter().rev().find_map(|(r, h)| match h {
            Hit::Pane(f) if r.contains(Position::new(x, y)) => Some(*f),
            _ => None,
        })
    }

    /// Which kind of screen is up: a press that changes it ended a gesture.
    fn mode_kind(&self) -> std::mem::Discriminant<Mode> {
        std::mem::discriminant(&self.mode)
    }

    /// The open dialog, by when it opened (its identity for a held press).
    fn dialog_opened(&self) -> Option<Instant> {
        match &self.mode {
            Mode::Dialog(c) => Some(c.dialog.opened),
            _ => None,
        }
    }

    /// Reports may still come until [`MOUSE_BUSY`] after `now` (the loop
    /// stopped reading for a while — waiting for a stopped command — with
    /// the mouse on): the exit reads them away (review N2-1).
    pub fn mouse_may_report(&mut self, now: Instant) {
        if self.mouse {
            self.last_mouse = Some(now);
        }
    }

    /// The mouse is on and in use at `now` — a press down, or an event in
    /// the last [`MOUSE_BUSY`]: its last reports may still be on their way
    /// (the loop reads them away before the editor or the shell gets the
    /// terminal; a key-driven quit or edit loses no typed-ahead key —
    /// review N-C3-5).
    pub fn mouse_busy(&self, now: Instant) -> bool {
        self.mouse
            && (self.down.is_some()
                || self
                    .last_mouse
                    .is_some_and(|t| now.saturating_duration_since(t) <= MOUSE_BUSY))
    }

    fn press(&mut self, at: (u16, u16), now: Instant, late: Duration) -> Command {
        let found = self.hit_at(at);
        let spot = Position::new(at.0, at.1);
        // The press before, when this one may have come within the window
        // of it (it may have waited `late` in the queue — review N-C2-2).
        let before = self
            .last_press
            .take()
            .filter(|p| now.saturating_duration_since(p.at) <= DOUBLE_CLICK + late);
        // A quick press inside what a press just did is part of that gesture
        // and swallowed: any press right after one that opened or closed a
        // menu, dialog or overlay (the whole frame: the second press of a
        // double click that opened a dialog never lands on it — SAFE-B-2,
        // USE-B-3); the third press of a triple click; the second on a ▸.
        // The window runs from the gesture: a swallowed press never extends
        // it (reviews N-C1-3, N-C3-2), and repeated clicks on a key that
        // opens nothing (PgDn, `]f`, Tab) all count.
        if before
            .as_ref()
            .is_some_and(|p| p.swallow.is_some_and(|r| r.contains(spot)))
        {
            self.last_press = before;
            return Command::None;
        }
        // A double click: two presses on the same row or link of the frame,
        // the first known to have come within the window (its read time
        // plus how long it may have waited).
        let double = before.is_some_and(|p| {
            found.as_ref().is_some_and(|(rect, hit)| {
                matches!(hit, Hit::Row(_) | Hit::Link(_))
                    && p.rect == *rect
                    && p.hit.as_ref() == Some(hit)
                    && now.saturating_duration_since(p.at) + p.late <= DOUBLE_CLICK
            })
        });
        let kind = self.mode_kind();
        let command = self.press_on(found.clone(), now, late, double);
        let (rect, hit) = match found {
            Some((rect, hit)) => (rect, Some(hit)),
            None => (Rect::new(at.0, at.1, 1, 1), None),
        };
        // A key, a button or a menu item sets none here: its release acts,
        // and one that opens or closes something swallows the frame then
        // ([`App::note_mode_change`]); a press a dialog refused never
        // swallows the next, allowed one (review PROC-B-2).
        let swallow = if self.mode_kind() != kind {
            Some(self.layout.frame)
        } else if double || matches!(hit, Some(Hit::Fold(_))) {
            Some(rect)
        } else {
            None
        };
        self.last_press = Some(Press {
            at: now,
            late,
            rect,
            hit,
            swallow,
        });
        command
    }

    /// What a press does, by what is up (§7).
    fn press_on(
        &mut self,
        found: Option<(Rect, Hit)>,
        now: Instant,
        late: Duration,
        double: bool,
    ) -> Command {
        let hold = |app: &mut App, rect: Rect, hit: Hit, ok: bool| {
            app.held = Some(Held {
                rect,
                hit,
                ok,
                mode: app.mode_kind(),
                dialog: app.dialog_opened(),
                meaning: app.asks.meaning,
            });
            Command::None
        };
        match &mut self.mode {
            // A button is pressed on its release, if the press was allowed;
            // the dialog's own hint-bar keys answer as keys; any other click
            // in or outside the dialog does nothing (§7, USE-11) — the
            // activity row's buttons included (SAFE-B-1).
            Mode::Dialog(c) => match found {
                Some((rect, Hit::Button(i))) => {
                    let ok = c.dialog.press_button(i, now, late);
                    hold(self, rect, Hit::Button(i), ok)
                }
                // Its `Enter` presses the focused button: a click there is a
                // click on it (review N2-4) — the safe one at any time, as
                // the key.
                Some((rect, hit @ Hit::Hint("Enter"))) => {
                    let focus = c.dialog.focus;
                    let ok = focus == 0 || c.dialog.press_button(focus, now, late);
                    hold(self, rect, hit, ok)
                }
                Some((rect, hit @ Hit::Hint(_))) => hold(self, rect, hit, true),
                _ => Command::None,
            },
            // An item is chosen as `Enter` chooses it (on the release); a
            // click outside the menu closes it — the activity row too.
            Mode::Menu(_) => match found {
                Some((rect, hit @ (Hit::MenuItem(_) | Hit::Hint(_)))) => {
                    hold(self, rect, hit, true)
                }
                Some((_, Hit::Dialog)) => Command::None,
                _ => {
                    self.mode = Mode::Normal;
                    Command::None
                }
            },
            // The card: its keys answer; a click outside closes it, back to
            // the dialog it came from.
            Mode::Explain { back, .. } => match found {
                Some((rect, hit @ Hit::Hint(_))) => hold(self, rect, hit, true),
                Some((_, Hit::Overlay)) => Command::None,
                _ => {
                    let back = back.take();
                    self.close_explain(back);
                    Command::None
                }
            },
            // Read-only overlays: their keys answer; a click outside closes
            // them.
            Mode::Help { .. } | Mode::Verdict { .. } | Mode::Diff { .. } => match found {
                Some((rect, hit @ Hit::Hint(_))) => hold(self, rect, hit, true),
                Some((_, Hit::Overlay)) => Command::None,
                _ => {
                    self.mode = Mode::Normal;
                    Command::None
                }
            },
            // A note being typed: its keys answer; a click never closes it
            // nor types into it (SAFE-B-8).
            Mode::Note { .. }
            | Mode::EditNote { .. }
            | Mode::RunName { .. }
            | Mode::Typed(_)
            | Mode::ProgramField { .. } => match found {
                Some((rect, hit @ Hit::Hint(_))) => hold(self, rect, hit, true),
                _ => Command::None,
            },
            // The log covers the panes: only the status rows' keys answer
            // (docs/RUN-LOG-DESIGN.md §3).
            Mode::Log { .. } => match found {
                Some((rect, hit @ (Hit::Hint(_) | Hit::Activity(_)))) => {
                    hold(self, rect, hit, true)
                }
                _ => Command::None,
            },
            // The details sit over the panes' lower half: the panes above
            // answer as they do without them.
            Mode::Details { .. } if matches!(found, Some((_, Hit::Overlay))) => Command::None,
            Mode::Details { .. } | Mode::Normal => match found {
                Some((
                    rect,
                    hit @ (Hit::Hint(_) | Hit::Activity(_) | Hit::Chat(_) | Hit::Next),
                )) => hold(self, rect, hit, true),
                Some((_, Hit::Fold(sel))) => {
                    self.focus = Focus::Files;
                    self.select(sel.clone());
                    let open = !self.expansion.is_open(&sel);
                    self.set_open(&sel, open);
                    Command::None
                }
                other => self.pane_click(other.map(|(_, h)| h), double, now),
            },
        }
    }

    /// The left button came up at `at`: a held key, button or menu item is
    /// pressed when it comes up on it (in the frame as it is now); a press
    /// that came up elsewhere was a drag — selecting text belongs to the
    /// terminal (§7).
    fn release(&mut self, at: (u16, u16), now: Instant) -> Command {
        let spot = Position::new(at.0, at.1);
        let here = self.hit_at(at).map(|(_, h)| h);
        // Released on what was pressed — the same spot, the same screen, the
        // same dialog (a dialog opened meanwhile is never answered by a
        // press made before it: reviews N-C1-1, N-C2-1, N-C3-1).
        let (kind, dialog) = (self.mode_kind(), self.dialog_opened());
        let meaning = self.asks.meaning;
        let held = self.held.take().filter(|h| {
            h.rect.contains(spot)
                && here.as_ref() == Some(&h.hit)
                && h.mode == kind
                && h.dialog == dialog
                && h.meaning == meaning
        });
        if let Some(down) = self.down.take() {
            // A click on a key or button that slipped is no drag (N-C2-3).
            let far = down.cell.0.abs_diff(at.0).max(down.cell.1.abs_diff(at.1)) >= 2;
            if far && !down.said && held.is_none() {
                self.notice = notice(DRAG_HINT);
            }
        }
        let Some(held) = held.filter(|h| h.ok) else {
            return Command::None;
        };
        let kind = self.mode_kind();
        let command = match held.hit {
            Hit::Button(i) => match &self.mode {
                Mode::Dialog(c) => match c.dialog.release_button(i) {
                    Outcome::Close(choice) => match std::mem::replace(&mut self.mode, Mode::Normal)
                    {
                        Mode::Dialog(confirm) => self.close_dialog(*confirm, choice),
                        other => {
                            self.mode = other;
                            Command::None
                        }
                    },
                    Outcome::Stay => Command::None,
                },
                _ => Command::None,
            },
            Hit::MenuItem(i) => {
                if let Mode::Menu(m) = &mut self.mode {
                    if i < m.items.len() {
                        m.focus = i;
                        m.footer = None;
                        return self.release_changed(kind, now, KeyEvent::from(KeyCode::Enter));
                    }
                }
                Command::None
            }
            // The chat's own hints only on the panes' screen: under a dialog
            // or an overlay the hint bar is that overlay's, and presses its
            // keys (review SAF-4 / USE-2) — but the activity line's buttons
            // stay the chat's under the details opened from it, and so does
            // the details' `Ctrl-X cancel` (fix check N2).
            Hit::Activity(k)
                if self.focus == Focus::Chat
                    && matches!(self.mode, Mode::Normal | Mode::Details { .. }) =>
            {
                self.press_chat_hint(k, now)
            }
            Hit::Hint(k)
                if self.focus == Focus::Chat
                    && (matches!(self.mode, Mode::Normal)
                        || (matches!(self.mode, Mode::Details { .. }) && k == "Ctrl-X")) =>
            {
                self.press_chat_hint(k, now)
            }
            Hit::Hint(k) | Hit::Activity(k) => self.press_hint(k, now),
            Hit::Chat(k) => self.press_chat(k, now),
            // The Next line, clicked: Space, from whichever pane has the
            // keys.
            Hit::Next if matches!(self.mode, Mode::Normal) => self.space(),
            _ => Command::None,
        };
        self.note_mode_change(kind, now);
        command
    }

    /// A key pressed by a release, then [`App::note_mode_change`].
    fn release_changed(
        &mut self,
        kind: std::mem::Discriminant<Mode>,
        now: Instant,
        key: KeyEvent,
    ) -> Command {
        let command = self.key_event(key, now);
        self.note_mode_change(kind, now);
        command
    }

    /// A release opened or closed a menu, dialog or overlay: quick presses
    /// anywhere right after it are part of its gesture (review SAFE-B-2).
    fn note_mode_change(&mut self, kind: std::mem::Discriminant<Mode>, now: Instant) {
        if self.mode_kind() != kind {
            let frame = self.layout.frame;
            match &mut self.last_press {
                Some(p) => {
                    p.at = now;
                    p.swallow = Some(frame);
                }
                None => {
                    self.last_press = Some(Press {
                        at: now,
                        late: Duration::ZERO,
                        rect: frame,
                        hit: None,
                        swallow: Some(frame),
                    })
                }
            }
        }
    }

    /// A click in the panes: focus the pane, select the row (a double click
    /// is `Enter` on it).
    fn pane_click(&mut self, hit: Option<Hit>, double: bool, now: Instant) -> Command {
        match hit {
            Some(Hit::Row(sel)) => {
                self.move_focus(Focus::Files);
                self.tree_follow = true;
                self.select(sel);
            }
            Some(Hit::Link(i)) if i < self.links.len() => {
                self.move_focus(Focus::View);
                self.view_follow = true;
                self.link = Some(i);
            }
            Some(Hit::Pane(f)) => {
                self.move_focus(f);
                return Command::None;
            }
            // A unit's code heading opens or folds its code.
            Some(Hit::Code) => {
                self.move_focus(Focus::View);
                self.code_open = !self.code_open;
                return Command::None;
            }
            _ => return Command::None,
        }
        if double {
            self.key_event(KeyEvent::from(KeyCode::Enter), now)
        } else {
            Command::None
        }
    }

    /// A click on a hint-bar entry or an activity button: its key (or keys),
    /// through the key path — so everything a key needs (an armed dialog) a
    /// click needs too. Quit is asked first, even with nothing running
    /// (§7 "Quit opens the quit dialog"; review SAFE-B-4): a slip onto it,
    /// or a hint bar that shifted, never ends the session. `←→` folds or
    /// opens the selection in the tree; `↑↓` says what does move.
    fn press_hint(&mut self, k: &str, now: Instant) -> Command {
        let keys: &[KeyCode] = match k {
            "q" if matches!(
                self.mode,
                Mode::Normal | Mode::Details { .. } | Mode::Log { .. }
            ) =>
            {
                self.open_dialog(Purpose::Quit);
                return Command::None;
            }
            "←→" if self.focus == Focus::Files && matches!(self.mode, Mode::Normal) => {
                let sel = self.selection.clone();
                let expandable = self
                    .cursor()
                    .and_then(|i| self.rows.get(i))
                    .is_some_and(|r| r.expandable);
                if expandable {
                    let open = !self.expansion.is_open(&sel);
                    self.set_open(&sel, open);
                }
                return Command::None;
            }
            "↑↓" | "←→" => {
                self.notice = notice(match self.mode {
                    Mode::Menu(_) => "click an item, or turn the wheel; ↑↓ are keys",
                    Mode::Dialog(_) if k == "←→" => {
                        "←→ are keys: they move between the buttons — or click one"
                    }
                    Mode::Dialog(_)
                    | Mode::Help { .. }
                    | Mode::Diff { .. }
                    | Mode::Explain { .. } => "turn the wheel to scroll; ↑↓ are keys",
                    Mode::Verdict { .. } => "turn the wheel for the next check; ↑↓ are keys",
                    _ => "click a row, or turn the wheel; ↑↓ ←→ are keys",
                });
                return Command::None;
            }
            "Enter" => &[KeyCode::Enter],
            "Space" => &[KeyCode::Char(' ')],
            "Esc" | "c/Esc" | "any other key" | "i/Esc" => &[KeyCode::Esc],
            "i" => &[KeyCode::Char('i')],
            "Tab" => &[KeyCode::Tab],
            "PgDn" => &[KeyCode::PageDown],
            "]f" => &[KeyCode::Char(']'), KeyCode::Char('f')],
            "c" => &[KeyCode::Char('c')],
            "g" => &[KeyCode::Char('g')],
            "?" => &[KeyCode::Char('?')],
            "q" => &[KeyCode::Char('q')],
            "x" => &[KeyCode::Char('x')],
            "t" => &[KeyCode::Char('t')],
            "m" => &[KeyCode::Char('m')],
            _ => &[],
        };
        let mut command = Command::None;
        for code in keys {
            command = self.key_event(KeyEvent::from(*code), now);
        }
        command
    }

    /// The wheel (`by` rows up or down): an open menu or dialog, or another
    /// overlay, scrolls; else the pane under the pointer. It never moves the
    /// focus, and never lets the tree follow the selection again (review
    /// ENG-B-4).
    fn wheel(&mut self, at: (u16, u16), by: isize, now: Instant) -> Command {
        let key = KeyEvent::from(if by < 0 { KeyCode::Up } else { KeyCode::Down });
        let over_overlay = self.hit_at(at).map(|(_, h)| h) == Some(Hit::Overlay);
        let repeat = match &mut self.mode {
            Mode::Menu(m) => {
                // Clamped: the wheel never wraps from the last item to the
                // first as `↓` does.
                let last = m.items.len().saturating_sub(1) as isize;
                m.focus = (m.focus as isize + by).clamp(0, last) as usize;
                m.footer = None;
                return Command::None;
            }
            Mode::Note { .. }
            | Mode::EditNote { .. }
            | Mode::RunName { .. }
            | Mode::Typed(_)
            | Mode::ProgramField { .. } => return Command::None,
            Mode::Details { .. } if !over_overlay => {
                self.scroll_pane(at, by);
                return Command::None;
            }
            Mode::Normal => {
                self.scroll_pane(at, by);
                return Command::None;
            }
            Mode::Verdict { .. } => 1,
            Mode::Dialog(_)
            | Mode::Help { .. }
            | Mode::Diff { .. }
            | Mode::Details { .. }
            | Mode::Log { .. }
            | Mode::Explain { .. } => 3,
        };
        let mut command = Command::None;
        for _ in 0..repeat {
            command = self.key_event(key, now);
        }
        command
    }

    /// Scroll the pane at `at` by three rows a notch, the selection (and a
    /// chosen link) kept where it is.
    fn scroll_pane(&mut self, at: (u16, u16), by: isize) {
        match self.pane_at(at) {
            Some(Focus::Files) => {
                self.tree_follow = false;
                let last = self.rows.len().saturating_sub(self.layout.tree_page) as isize;
                self.tree_offset = (self.tree_offset as isize + 3 * by).clamp(0, last) as usize;
            }
            Some(Focus::View) => {
                self.view_follow = false;
                let last = self.max_scroll() as isize;
                self.scroll = (self.scroll as isize + 3 * by).clamp(0, last) as usize;
            }
            Some(Focus::Chat) => self.scroll_chat(3 * by),
            None => {}
        }
    }

    /// The sideways wheel over the View's code (never past its widest line).
    fn wheel_sideways(&mut self, at: (u16, u16), by: isize) -> Command {
        let over_view = matches!(self.mode, Mode::Normal | Mode::Details { .. })
            && self.hit_at(at).map(|(_, h)| h) != Some(Hit::Overlay)
            && self.pane_at(at) == Some(Focus::View);
        if over_view {
            let room = self.code_cols.saturating_sub(8) as isize;
            self.hscroll = (self.hscroll as isize + 8 * by).clamp(0, room.max(0)) as usize;
        }
        Command::None
    }

    /// Clear a notice older than [`NOTICE_TTL`], and what was said of a run
    /// that does it no longer ([`App::run_words_now`]).
    pub fn expire_notice(&mut self, now: Instant) {
        self.run_words_now();
        if self
            .notice
            .as_ref()
            .is_some_and(|n| now.saturating_duration_since(n.at) >= NOTICE_TTL)
        {
            self.notice = None;
        }
    }

    fn on_key_inner(&mut self, key: KeyEvent, now: Instant) -> Command {
        let ctrl_c =
            key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        // A key with Ctrl or Alt is never text, never an answer.
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Normal => {}
            // `i`: the act's card; Esc or `i` comes back (§9.5).
            Mode::Dialog(confirm) if key.code == KeyCode::Char('i') && plain => {
                let (title, lines) = self.act_card(&confirm);
                self.mode = Mode::Explain {
                    title,
                    lines,
                    scroll: 0,
                    back: Some(Box::new(Mode::Dialog(confirm))),
                };
                return Command::None;
            }
            // The command key: the dialog's command shown, or hidden again.
            Mode::Dialog(mut confirm)
                if key.code == KeyCode::Char(crate::dialog::COMMAND_KEY)
                    && plain
                    && self.dialog_command(&confirm).is_some() =>
            {
                confirm.dialog.toggle_command(now);
                self.mode = Mode::Dialog(confirm);
                return Command::None;
            }
            Mode::Explain {
                title,
                lines,
                scroll,
                back,
            } => {
                let scroll = match key.code {
                    KeyCode::Up | KeyCode::Char('k') => scroll.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => scroll.saturating_add(1),
                    KeyCode::PageUp => scroll.saturating_sub(10),
                    KeyCode::PageDown | KeyCode::Char(' ') => scroll.saturating_add(10),
                    // While the project cannot be read, `g` reads it again
                    // from a card too. The last run's report stays, drawn
                    // again from that read; any other card closes.
                    KeyCode::Char('g') if plain && self.unread().is_some() => {
                        if title == plan_report::TITLE {
                            self.mode = Mode::Explain {
                                title,
                                lines,
                                scroll,
                                back,
                            };
                        } else {
                            self.close_explain(back);
                        }
                        return Command::Reload;
                    }
                    // Any other key closes it.
                    _ => {
                        self.close_explain(back);
                        return Command::None;
                    }
                };
                self.mode = Mode::Explain {
                    title,
                    lines,
                    scroll,
                    back,
                };
                return Command::None;
            }
            Mode::Dialog(mut confirm) => {
                return match confirm.dialog.on_key_in(key, now, self.asks.burst) {
                    Outcome::Stay => {
                        self.mode = Mode::Dialog(confirm);
                        Command::None
                    }
                    Outcome::Close(choice) => self.close_dialog(*confirm, choice),
                };
            }
            Mode::Menu(mut m) => {
                let n = m.items.len();
                match key.code {
                    KeyCode::Esc => return Command::None,
                    _ if ctrl_c => return Command::None,
                    KeyCode::Up | KeyCode::Char('k') if n > 0 => {
                        m.focus = (m.focus + n - 1) % n;
                        m.footer = None;
                    }
                    KeyCode::Down | KeyCode::Char('j') if n > 0 => {
                        m.focus = (m.focus + 1) % n;
                        m.footer = None;
                    }
                    KeyCode::Home => m.focus = 0,
                    KeyCode::End => m.focus = n.saturating_sub(1),
                    KeyCode::Enter => {
                        if let Some(it) = m.items.get(m.focus).cloned() {
                            if let Some(why) = &it.greyed {
                                m.footer = Some(why.clone());
                            } else {
                                return self.choose(&it);
                            }
                        }
                    }
                    // `i` (What is this?) on an act: that act's card, not
                    // the row's (fix 18 of the newcomer walk); Esc comes
                    // back to the menu.
                    KeyCode::Char('i') if plain => {
                        let focused = m.items.get(m.focus).cloned();
                        let card = match &focused {
                            Some(it) => match &it.pending {
                                Some(p) => Some(self.act_explained(p)),
                                // Greyed, it has no act ready; its card all
                                // the same.
                                None if it.action == Action::MakeFaster => {
                                    Some((it.label.clone(), self.faster_card()))
                                }
                                None if it.action == Action::Revise => {
                                    let unit = self
                                        .owning_unit(&self.selection)
                                        .and_then(|u| self.snapshot.units.get(u))
                                        .map(|u| u.unit.id.as_str());
                                    Some((it.label.clone(), self.revise_card(unit)))
                                }
                                None => None,
                            },
                            None => None,
                        };
                        match card {
                            Some((title, lines)) => {
                                self.mode = Mode::Explain {
                                    title,
                                    lines,
                                    scroll: 0,
                                    back: Some(Box::new(Mode::Menu(m))),
                                };
                            }
                            // Not an act: the row's card, as before.
                            None => self.open_explain(None),
                        }
                        return Command::None;
                    }
                    KeyCode::Char(c) if plain => {
                        let s = c.to_string();
                        if let Some(it) = m
                            .items
                            .iter()
                            .find(|i| i.accel == Some(s.as_str()))
                            .cloned()
                        {
                            if let Some(why) = &it.greyed {
                                m.footer = Some(why.clone());
                            } else {
                                return self.choose(&it);
                            }
                        }
                    }
                    _ => {}
                }
                self.mode = Mode::Menu(m);
                return Command::None;
            }
            // The log keeps its own keys and passes through only what must
            // keep working while it is open: cancel and quit
            // (docs/RUN-LOG-DESIGN.md §3). Every other key is swallowed with
            // a word — `r` is raw here, never Retry.
            Mode::Log {
                scroll,
                follow,
                raw,
            } => {
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let page = usize::from(self.layout.frame.height.saturating_sub(5)).max(1);
                let keep = Mode::Log {
                    scroll,
                    follow,
                    raw,
                };
                let (scroll, follow) = match key.code {
                    KeyCode::Up => (scroll.saturating_sub(1), false),
                    KeyCode::Down => (scroll.saturating_add(1), follow),
                    KeyCode::PageUp => (scroll.saturating_sub(page), false),
                    KeyCode::PageDown => (scroll.saturating_add(page), follow),
                    KeyCode::Home => (0, false),
                    KeyCode::End => (usize::MAX / 2, true),
                    KeyCode::Esc => return Command::None,
                    KeyCode::Char('L') if plain => return Command::None,
                    KeyCode::Char('r') if plain => {
                        self.mode = Mode::Log {
                            scroll,
                            follow,
                            raw: !raw,
                        };
                        return Command::None;
                    }
                    KeyCode::Char('x') if plain || ctrl => {
                        self.mode = keep;
                        if self.running {
                            self.open_dialog(Purpose::Cancel);
                        } else {
                            self.notice = notice("nothing is running");
                        }
                        return Command::None;
                    }
                    KeyCode::Char('q') if plain => {
                        self.mode = keep;
                        return self.quit();
                    }
                    _ if ctrl_c => {
                        self.mode = keep;
                        return self.quit();
                    }
                    _ => {
                        self.notice = notice("the log is open — Esc closes it");
                        self.mode = keep;
                        return Command::None;
                    }
                };
                self.mode = Mode::Log {
                    scroll,
                    follow,
                    raw,
                };
                return Command::None;
            }
            // Opened from the chat, the details keep the chat's rule —
            // letters are never the panes' accelerators (review USE-1): the
            // scroll keys scroll, Esc closes, Ctrl-X cancels, the rest is
            // dropped with a word.
            Mode::Details { scroll } if self.focus == Focus::Chat => {
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                self.mode = match key.code {
                    KeyCode::Up => Mode::Details {
                        scroll: scroll.saturating_sub(1),
                    },
                    KeyCode::Down => Mode::Details {
                        scroll: scroll.saturating_add(1),
                    },
                    KeyCode::PageUp => Mode::Details {
                        scroll: scroll.saturating_sub(10),
                    },
                    KeyCode::PageDown => Mode::Details {
                        scroll: scroll.saturating_add(10),
                    },
                    KeyCode::Home => Mode::Details { scroll: 0 },
                    KeyCode::End => Mode::Details {
                        scroll: usize::MAX / 2,
                    },
                    KeyCode::Esc => Mode::Normal,
                    KeyCode::Char('x') if ctrl && self.running => {
                        self.mode = Mode::Details { scroll };
                        self.open_dialog(Purpose::Cancel);
                        return Command::None;
                    }
                    _ => {
                        self.notice = notice("the details are open — Esc closes them");
                        Mode::Details { scroll }
                    }
                };
                return Command::None;
            }
            Mode::Details { scroll } => {
                self.mode = match key.code {
                    KeyCode::Up | KeyCode::Char('k') => Mode::Details {
                        scroll: scroll.saturating_sub(1),
                    },
                    KeyCode::Down | KeyCode::Char('j') => Mode::Details {
                        scroll: scroll.saturating_add(1),
                    },
                    KeyCode::PageUp => Mode::Details {
                        scroll: scroll.saturating_sub(10),
                    },
                    KeyCode::PageDown | KeyCode::Char(' ') => Mode::Details {
                        scroll: scroll.saturating_add(10),
                    },
                    KeyCode::Home => Mode::Details { scroll: 0 },
                    KeyCode::End => Mode::Details {
                        scroll: usize::MAX / 2,
                    },
                    KeyCode::Esc | KeyCode::Char('c') => Mode::Normal,
                    _ => {
                        // Other keys act as in the panes (x cancels, q quits).
                        self.mode = Mode::Details { scroll };
                        let command = self.normal_key(key, ctrl_c, plain);
                        if matches!(self.mode, Mode::Normal) {
                            self.mode = Mode::Details { scroll };
                        }
                        return command;
                    }
                };
                return Command::None;
            }
            // The other cards, likewise: closed, and the project read again.
            Mode::Help { .. } | Mode::Verdict { .. } | Mode::Diff { .. }
                if key.code == KeyCode::Char('g') && plain && self.unread().is_some() =>
            {
                return Command::Reload;
            }
            Mode::Help { scroll } if key.code == KeyCode::Char('m') && plain => {
                self.mouse = !self.mouse;
                self.notice = notice(if self.mouse {
                    "Mouse on: click, double-click, the wheel"
                } else {
                    "Mouse off: the terminal selects text as usual; m in Help (?) turns it on"
                });
                self.mode = Mode::Help { scroll };
                return Command::None;
            }
            Mode::Help { scroll } => {
                self.mode = match key.code {
                    KeyCode::Char('j') | KeyCode::Down => Mode::Help {
                        scroll: scroll.saturating_add(1),
                    },
                    KeyCode::Char('k') | KeyCode::Up => Mode::Help {
                        scroll: scroll.saturating_sub(1),
                    },
                    KeyCode::PageDown | KeyCode::Char(' ') => Mode::Help {
                        scroll: scroll.saturating_add(10),
                    },
                    KeyCode::PageUp => Mode::Help {
                        scroll: scroll.saturating_sub(10),
                    },
                    _ => Mode::Normal,
                };
                return Command::None;
            }
            Mode::Verdict {
                selected,
                scroll,
                follow,
            } => {
                // The overlay's order, as it draws it.
                let n = self
                    .shown_verdict()
                    .map_or(0, |v| crate::view::check_groups(self, v).order().len());
                self.mode = match key.code {
                    KeyCode::Char('j') | KeyCode::Down => Mode::Verdict {
                        selected: (selected + 1).min(n.saturating_sub(1)),
                        scroll,
                        follow: true,
                    },
                    KeyCode::Char('k') | KeyCode::Up => Mode::Verdict {
                        selected: selected.saturating_sub(1),
                        scroll,
                        follow: true,
                    },
                    KeyCode::PageDown | KeyCode::Char(' ') => Mode::Verdict {
                        selected,
                        scroll: scroll.saturating_add(10),
                        follow: false,
                    },
                    KeyCode::PageUp => Mode::Verdict {
                        selected,
                        scroll: scroll.saturating_sub(10),
                        follow: false,
                    },
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('v') | KeyCode::Enter => {
                        Mode::Normal
                    }
                    _ if ctrl_c => Mode::Normal,
                    _ => Mode::Verdict {
                        selected,
                        scroll,
                        follow,
                    },
                };
                return Command::None;
            }
            Mode::Diff {
                scroll,
                lines,
                title,
            } => {
                let scroll = match key.code {
                    KeyCode::Char('j') | KeyCode::Down => scroll.saturating_add(1),
                    KeyCode::Char('k') | KeyCode::Up => scroll.saturating_sub(1),
                    KeyCode::PageDown | KeyCode::Char(' ') => scroll.saturating_add(20),
                    KeyCode::PageUp => scroll.saturating_sub(20),
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('d') => return Command::None,
                    _ if ctrl_c => return Command::None,
                    _ => scroll,
                };
                self.mode = Mode::Diff {
                    scroll,
                    lines,
                    title,
                };
                return Command::None;
            }
            Mode::Note {
                mut input,
                unit,
                attempt,
            } => {
                let keep = |app: &mut App, input: String, unit: String, attempt: String| {
                    app.mode = Mode::Note {
                        input,
                        unit,
                        attempt,
                    };
                };
                match key.code {
                    KeyCode::Esc => {
                        self.notes.insert(attempt, input);
                        self.notice = notice("Modify cancelled; your note is kept for next time");
                    }
                    _ if ctrl_c => {
                        self.notes.insert(attempt, input);
                        self.notice = notice("Modify cancelled; your note is kept for next time");
                    }
                    KeyCode::Enter => {
                        self.notes.insert(attempt.clone(), input.clone());
                        if input.trim().is_empty() {
                            self.notice = notice("an empty note changes nothing");
                            keep(self, input, unit, attempt);
                        } else if let Some(why) = note_problem(&input, MAX_NOTE_BYTES) {
                            // The CLI would refuse it: say so here, keep typing.
                            self.notice = notice(why);
                            keep(self, input, unit, attempt);
                        } else {
                            match self.act_argv(
                                Act::Modify,
                                Some(&unit),
                                Some(&attempt),
                                Some(&input),
                            ) {
                                Ok(p) => self.ask(p),
                                Err(why) => self.notice = notice(why),
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        keep(self, input, unit, attempt);
                    }
                    KeyCode::Char(c) if plain && !c.is_control() => {
                        if input.len() + c.len_utf8() <= MAX_NOTE_BYTES {
                            input.push(c);
                        } else {
                            self.notice =
                                notice(format!("a note is at most {MAX_NOTE_BYTES} bytes"));
                        }
                        keep(self, input, unit, attempt);
                    }
                    _ => keep(self, input, unit, attempt),
                }
                return Command::None;
            }
            Mode::ProgramField {
                field,
                input,
                problem,
            } => {
                return self.on_program_field_key(key, field, input, problem);
            }
            Mode::Typed(t) => return self.on_typed_key(key, *t, now),
            Mode::RunName { mut input, id, ask } => {
                match key.code {
                    KeyCode::Esc => self.notice = notice(format!("Accept {id}: not run")),
                    _ if ctrl_c => self.notice = notice(format!("Accept {id}: not run")),
                    KeyCode::Enter if input.is_empty() || crate::project::is_run_name(&input) => {
                        return self.accept_said(ask.named(input));
                    }
                    KeyCode::Enter => {
                        let why = format!(
                            "a run name is letters, digits, `.`, `_` and `-`, at most {} \
                             characters, not starting with `-` or `.`",
                            crate::project::MAX_RUN_NAME
                        );
                        let what = format!("Accept {id}");
                        self.mode = Mode::RunName { input, id, ask };
                        self.say_refused(&what, why);
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        self.mode = Mode::RunName { input, id, ask };
                    }
                    KeyCode::Char(c) if plain && !c.is_control() => {
                        if input.len() < crate::project::MAX_RUN_NAME {
                            input.push(c);
                        }
                        self.mode = Mode::RunName { input, id, ask };
                    }
                    _ => self.mode = Mode::RunName { input, id, ask },
                }
                return Command::None;
            }
            Mode::EditNote {
                mut input,
                unit,
                stage,
                tmp,
            } => {
                match key.code {
                    KeyCode::Esc => {
                        self.stash_note(&tmp, input);
                        self.notice = notice("hand edit kept — E offers it again");
                        return Command::None;
                    }
                    _ if ctrl_c => {
                        self.stash_note(&tmp, input);
                        self.notice = notice("hand edit kept — E offers it again");
                        return Command::None;
                    }
                    KeyCode::Enter
                        if !input.trim().is_empty()
                            && note_problem(&input, MAX_EDIT_NOTE_BYTES).is_some() =>
                    {
                        self.notice = note_problem(&input, MAX_EDIT_NOTE_BYTES).and_then(notice);
                    }
                    KeyCode::Enter => {
                        self.stash_note(&tmp, input.clone());
                        match self.hand_edit_argv(&unit, &stage, tmp.clone(), Some(&input)) {
                            Ok(p) => {
                                self.ask(p);
                                return Command::None;
                            }
                            Err(why) => {
                                self.notice = notice(format!(
                                    "{why}; the hand edit is kept in {}",
                                    tmp.join("edit").display()
                                ));
                                return Command::None;
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::Char(c) if plain && !c.is_control() => {
                        if input.len() + c.len_utf8() <= MAX_EDIT_NOTE_BYTES {
                            input.push(c);
                        } else {
                            self.notice = notice(format!(
                                "a hand-edit note is at most {MAX_EDIT_NOTE_BYTES} bytes"
                            ));
                        }
                    }
                    _ => {}
                }
                self.mode = Mode::EditNote {
                    input,
                    unit,
                    stage,
                    tmp,
                };
                return Command::None;
            }
        }
        // The start screen's own keys while nothing is open over it.
        if self.start.up {
            return self.start_key(key, ctrl_c, plain);
        }
        if self.focus == Focus::Chat && self.chat_on {
            return self.chat_key(key, now);
        }
        self.normal_key(key, ctrl_c, plain)
    }

    fn quit(&mut self) -> Command {
        // A conversation is lost on the way out: asked, even with nothing
        // running (docs/CHAT-PANE-DESIGN.md §5.4).
        if self.running || self.chat.has_conversation() {
            self.open_dialog(Purpose::Quit);
            Command::None
        } else {
            // A plan run between two pieces ends with its record.
            self.plan_run_stop(plan_run::Stop::Quit);
            self.recheck_run_cancel(true);
            Command::Quit
        }
    }

    fn normal_key(&mut self, key: KeyEvent, ctrl_c: bool, plain: bool) -> Command {
        if let Some(open) = self.pending_bracket.take() {
            if key.code == KeyCode::Char('f') {
                self.scroll_to_pair(open == ']');
                return Command::None;
            }
        }
        if ctrl_c {
            return self.quit();
        }
        if !plain {
            return Command::None;
        }
        // The plan run's Esc: it stops after the step in hand.
        if key.code == KeyCode::Esc && self.plan_run.is_some() {
            self.plan_run_esc();
            return Command::None;
        }
        // The re-check's: after the piece in hand.
        if key.code == KeyCode::Esc && self.recheck_run.is_some() {
            self.recheck_run_esc();
            return Command::None;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return self.quit(),
            KeyCode::Char('?') | KeyCode::F(1) => self.mode = Mode::Help { scroll: 0 },
            KeyCode::Char('i') => self.open_explain(None),
            KeyCode::Char('c') => {
                self.mode = Mode::Details {
                    scroll: self.details_start(),
                }
            }
            KeyCode::Char('L') => self.open_log(),
            KeyCode::Char('s') if matches!(self.mode, Mode::Normal) => self.start_open(self.now),
            KeyCode::Char('g') => return Command::Reload,
            KeyCode::Char('t') => match self.try_again.clone() {
                Some(p) if !self.running => return self.try_it_again(p),
                Some(_) => self.notice = notice("a command is running (one at a time)"),
                None => self.notice = notice("nothing to try again"),
            },
            KeyCode::Tab | KeyCode::BackTab => {
                let next = self.next_focus(key.code == KeyCode::Tab);
                self.move_focus(next);
            }
            KeyCode::Char(']') => self.pending_bracket = Some(']'),
            KeyCode::Char('[') => self.pending_bracket = Some('['),
            KeyCode::Char('J') => self.next_unit(true),
            KeyCode::Char('K') => self.next_unit(false),
            // The next step, whatever it is (§9.8); the chat types it.
            KeyCode::Char(' ') if self.focus != Focus::Chat => return self.space(),
            KeyCode::Enter
                if self.focus == Focus::View
                    && self.link.and_then(|l| self.links.get(l)).is_some() =>
            {
                if let Some(sel) = self.link.and_then(|l| self.links.get(l)).cloned() {
                    self.jump(sel);
                    self.focus = Focus::Files;
                }
            }
            // Enter on a unit's folded code heading (the View's one row to
            // act on) opens the code.
            KeyCode::Enter if self.focus == Focus::View && self.code_folded() => {
                self.code_open = true;
            }
            // A Project view group's one act: Enter opens or folds it, as →
            // and ← do.
            KeyCode::Enter if matches!(self.selection, Selection::ProjectGroup(_)) => {
                let sel = self.selection.clone();
                let open = !self.expansion.is_open(&sel);
                self.set_open(&sel, open);
            }
            KeyCode::Enter => return self.open_menu(),
            KeyCode::Char('x') => {
                if self.running {
                    self.open_dialog(Purpose::Cancel);
                } else {
                    self.notice = notice("nothing is running");
                }
            }
            // The kept hand edit, from anywhere (review USE-11).
            KeyCode::Char('E') => match self.kept_edits.last().cloned() {
                None => self.notice = notice("no kept hand edit"),
                Some(_) if self.running => {
                    self.notice = notice("a command is running (one at a time)")
                }
                Some(k) => {
                    self.mode = Mode::EditNote {
                        input: k.note,
                        unit: k.unit,
                        stage: k.stage,
                        tmp: k.tmp,
                    }
                }
            },
            KeyCode::Char(c @ ('a' | 'm' | 'e' | 'r' | 'R' | 'd' | 'v')) => {
                return self.accelerator(&c.to_string());
            }
            KeyCode::Backspace => {
                if !self.go_back() {
                    self.notice = notice("nothing to go back to");
                }
            }
            _ => match self.focus {
                Focus::Files => self.tree_key(key.code),
                Focus::View => self.view_key_press(key.code),
                Focus::Chat => {}
            },
        }
        Command::None
    }

    fn tree_key(&mut self, code: KeyCode) {
        let page = self.layout.tree_page.max(1) as isize;
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.move_rows(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_rows(1),
            KeyCode::PageUp => self.move_rows(-page),
            KeyCode::PageDown => self.move_rows(page),
            KeyCode::Home => self.move_rows(isize::MIN / 2),
            KeyCode::End => self.move_rows(isize::MAX / 2),
            KeyCode::Left => {
                let sel = self.selection.clone();
                let row = self.cursor().and_then(|i| self.rows.get(i)).cloned();
                match row {
                    Some(r) if r.open => self.set_open(&sel, false),
                    _ => {
                        // A Project view row in a group goes up to the
                        // group's row, as a piece goes up to Pieces.
                        let group = self
                            .project_group_of(&sel)
                            .filter(|g| {
                                self.in_project_view() && *g != crate::project::Group::Likely
                            })
                            .map(Selection::ProjectGroup);
                        if let Some(p) = sel.parent().or(group) {
                            self.select(p);
                        }
                    }
                }
            }
            KeyCode::Right => {
                let sel = self.selection.clone();
                let row = self.cursor().and_then(|i| self.rows.get(i)).cloned();
                match row {
                    Some(r) if r.expandable && !r.open => self.set_open(&sel, true),
                    // Into the View; a unit's code opens on the way.
                    _ => {
                        self.focus = Focus::View;
                        if self.code_folded() {
                            self.code_open = true;
                        }
                    }
                }
            }
            KeyCode::Esc => {
                if !self.go_back() {
                    self.notice = None;
                }
            }
            _ => {}
        }
    }

    fn max_scroll(&self) -> usize {
        self.layout.total_rows.saturating_sub(1)
    }

    fn view_key_press(&mut self, code: KeyCode) {
        let page = self.layout.page.max(1);
        if !self.links.is_empty() {
            let last = self.links.len() - 1;
            let at = self.link;
            match code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.link = Some(at.map_or(0, |l| l.saturating_sub(1)))
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.link = Some(at.map_or(0, |l| (l + 1).min(last)))
                }
                KeyCode::PageUp => self.link = Some(at.map_or(0, |l| l.saturating_sub(page))),
                KeyCode::PageDown => self.link = Some(at.map_or(0, |l| (l + page).min(last))),
                KeyCode::Home => self.link = Some(0),
                KeyCode::End => self.link = Some(last),
                KeyCode::Left | KeyCode::Esc => {
                    self.link = None;
                    self.focus = Focus::Files;
                }
                _ => {}
            }
            return;
        }
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll = (self.scroll + 1).min(self.max_scroll())
            }
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(page),
            // Space is the next step (§9.8): PgDn pages.
            KeyCode::PageDown => self.scroll = (self.scroll + page).min(self.max_scroll()),
            KeyCode::Home => self.scroll = 0,
            KeyCode::End => self.scroll = self.max_scroll(),
            KeyCode::Left => {
                if self.hscroll == 0 {
                    self.focus = Focus::Files;
                } else {
                    self.hscroll = self.hscroll.saturating_sub(8);
                }
            }
            KeyCode::Right if self.code_folded() => self.code_open = true,
            // Never past the longest code line (review USE-14).
            KeyCode::Right => {
                let room = self.code_cols.saturating_sub(8);
                self.hscroll = (self.hscroll + 8).min(room);
            }
            KeyCode::Esc => self.focus = Focus::Files,
            _ => {}
        }
    }

    fn scroll_to_pair(&mut self, forward: bool) {
        let rows = &self.layout.pair_rows;
        let target = if forward {
            rows.iter().copied().find(|r| *r > self.scroll)
        } else {
            rows.iter().copied().rev().find(|r| *r < self.scroll)
        };
        if let Some(row) = target {
            self.scroll = row;
        }
    }

    // ----- the hand edit -------------------------------------------------------

    /// Keep a staged hand edit without asking for it now (an editor that
    /// exited non-zero after saving): `E` offers it.
    pub fn keep_edit(&mut self, unit: String, stage: PathBuf, tmp: PathBuf) {
        self.forget_edit(&tmp);
        self.kept_edits.push(KeptEdit {
            unit,
            stage,
            tmp,
            note: String::new(),
        });
    }

    /// A changed hand edit is staged in `stage`: it is kept, and its
    /// optional note asked for.
    pub fn edit_staged(&mut self, unit: String, stage: PathBuf, tmp: PathBuf) {
        self.keep_edit(unit.clone(), stage.clone(), tmp.clone());
        self.mode = Mode::EditNote {
            input: String::new(),
            unit,
            stage,
            tmp,
        };
    }

    /// What a judged run will do with the person's features, for the dialogs
    /// (docs/FEATURES-DESIGN.md §8.5): nothing without a file.
    /// The features file is valid and holds a scenario.
    fn has_scenarios(&self) -> bool {
        matches!(
            &self.snapshot.features,
            harness_core::features::FeatureSnapshot::Valid { features, .. }
                if !features.scenarios.is_empty()
        )
    }

    /// Which of the person's features run `unit`, by name — from a current,
    /// complete map only, without results (the Accept dialog, §8.4).
    fn features_running(&self, unit: &str) -> Option<String> {
        let model = &self.features;
        if !model.complete {
            return None;
        }
        let uf = model.by_unit.get(unit)?;
        if uf.outside {
            return None;
        }
        let names: Vec<String> = uf
            .running
            .iter()
            .filter_map(|(fid, _)| model.feature(fid))
            .map(|f| crate::display::line(&f.name))
            .collect();
        Some(if names.is_empty() {
            "None of your features runs this piece's functions.".into()
        } else {
            format!("Your features that run it: {}.", names.join(", "))
        })
    }

    fn features_sentence(&self) -> Option<String> {
        use harness_core::features::FeatureSnapshot;
        match &self.snapshot.features {
            FeatureSnapshot::None => None,
            FeatureSnapshot::Invalid(_) => Some(
                "Your features file has an error: this run will not check your features.".into(),
            ),
            FeatureSnapshot::Valid { features, .. } if features.scenarios.is_empty() => None,
            FeatureSnapshot::Valid { features, .. } => {
                let n = features.scenarios.len();
                let mut text = format!(
                    "It also runs your {n} feature scenario{} on the whole program.",
                    if n == 1 { "" } else { "s" }
                );
                let cannot: Vec<String> = self
                    .features
                    .features
                    .iter()
                    .flat_map(|f| {
                        f.scenarios.iter().filter_map(move |s| {
                            let unstable = s
                                .record
                                .as_ref()
                                .is_some_and(|r| !r.stable || !r.end.starts_with("exit "));
                            (s.skipped.is_some_and(|r| r.is_c_side()) || unstable)
                                .then(|| format!("{}/{}", f.id, s.id))
                        })
                    })
                    .collect();
                if !cannot.is_empty() {
                    text.push_str(&format!(
                        " {} cannot run and will be skipped: {}.",
                        cannot.len(),
                        cannot.join(", ")
                    ));
                }
                Some(text)
            }
        }
    }

    /// An accepted tool's word on its row: its progress, read cheaply from
    /// its plan and tries ("2/4 in Rust", "not scanned yet", "done").
    fn tool_word(&self, id: &str) -> String {
        self.project
            .as_ref()
            .and_then(|p| p.progress.get(id))
            .map_or_else(|| "accepted".into(), |p| p.row_word())
    }

    /// The glyph and word of the node `sel` (for rows, titles and tests).
    pub fn node_label(&self, sel: &Selection) -> (&'static str, String) {
        match sel {
            Selection::MapProject | Selection::ProjectHome | Selection::ProjectGroup(_) => {
                ("", String::new())
            }
            Selection::NotCompiled(_) => ("✗", "did not compile".into()),
            // A tool the map does not name.
            // An accepted tool's row carries its progress (2026-10-20).
            Selection::Tool(id) => ("✓", self.tool_word(id)),
            Selection::Program(id) => match self.project_offered(id) {
                Some(_) if self.project_tools().contains(id) => ("✓", self.tool_word(id)),
                Some(o) => (o.state.glyph(), o.state.words().into()),
                None => ("", String::new()),
            },
            Selection::Project | Selection::Dir(_) | Selection::Units => ("", String::new()),
            Selection::Features => match &self.features.group {
                featmap::Group::Invalid(_) => ("⚠", "error".into()),
                _ => ("", String::new()),
            },
            Selection::Speed => match &self.speed.group {
                crate::speed::Group::FileError(_) => ("⚠", "error".into()),
                _ if self.speed.measuring => ("", "measuring".into()),
                _ => ("", String::new()),
            },
            // Its label says its state (`Inputs — all agree`).
            Selection::Inputs | Selection::RustProgram => ("", String::new()),
            Selection::Feature(id) => match self.features.feature(id) {
                Some(f) => (
                    f.state.glyph(),
                    match &f.also {
                        Some(also) => format!("{} · {also}", f.state.word()),
                        None => f.state.word(),
                    },
                ),
                None => ("", String::new()),
            },
            Selection::File(p) => match self.files.file(p) {
                Some(f) => files::file_label(&self.files, &f.state),
                None => ("", String::new()),
            },
            Selection::Function(p, name) => {
                let Some(f) = self.files.file(p) else {
                    return ("", String::new());
                };
                let in_unit = f.functions.iter().any(|x| &x.name == name && x.in_unit);
                match (in_unit, f.owner.and_then(|u| self.files.units.get(u))) {
                    // It takes its unit's state (§2.3), whatever its file's.
                    (true, Some(info)) => info.label(),
                    _ => ("", "internal".into()),
                }
            }
            Selection::Unit(id) => {
                match self.snapshot.units.iter().position(|u| &u.unit.id == id) {
                    Some(u) => self.files.units[u].label(),
                    None => ("", String::new()),
                }
            }
            Selection::Crate(id) => match self.snapshot.unit(id) {
                Some(u) => (
                    "",
                    if u.crate_dir.is_some() {
                        provenance_words(u)
                    } else {
                        "no Rust yet".into()
                    },
                ),
                None => ("", String::new()),
            },
            Selection::Attempt(u, a) => match self.snapshot.unit(u).and_then(|x| x.attempt(a)) {
                Some(at) => {
                    let unit = self.snapshot.unit(u).expect("found above");
                    // This cockpit's hand-off, or one the command line left
                    // with its answer file waiting (the whole-journey
                    // check, item 6).
                    let waiting = self
                        .awaiting
                        .iter()
                        .any(|aw| aw.attempt.as_deref() == Some(a.as_str()))
                        || unit
                            .waiting
                            .iter()
                            .any(|w| w.record.id == *a && w.request.is_some());
                    let mut word = at.record.outcome.replace('-', " ");
                    if waiting {
                        word = "waiting for your answer".into();
                    }
                    // The chat's own try: the chat's while it answers, the
                    // person's again once its turn is over.
                    if at.record.outcome == "in-progress"
                        && self.asks.table.contains_key(a.as_str())
                    {
                        word = self
                            .chat_word(u)
                            .unwrap_or("waiting for your answer")
                            .into();
                    }
                    let tags = attempt_tags(unit, at);
                    if !tags.is_empty() {
                        word = format!("{word} {}", tags.join(" "));
                    }
                    ("", word)
                }
                None => ("", String::new()),
            },
        }
    }
}

/// A code line's width in columns, tabs taken as 8.
fn code_width(line: &CodeLine) -> usize {
    match line {
        CodeLine::Code { pieces, .. } => {
            pieces
                .iter()
                .map(|(_, t)| {
                    t.chars()
                        .map(|c| if c == '\t' { 8 } else { 1 })
                        .sum::<usize>()
                })
                .sum::<usize>()
                + 8
        }
        CodeLine::Link(_) | CodeLine::Note(_) => 0,
    }
}

/// The Rust of a try asked for with the chat's label (`requester: chat`):
/// the record says which try and which model answered, not where (a chat
/// in the cockpit, or the command line with the label — the cold walk of
/// 2026-12-15 saw "written by a model in the chat" on Rust the command
/// line made with the chat off): `from try a-1cd0, written by
/// claude-fable-5-2`, or `from try a-1cd0` when no model is recorded.
pub fn chat_try_words(unit: &UnitView, id: &str) -> String {
    let model = unit
        .attempt(id)
        .map(|a| harness_core::text::safe_line(a.record.model.trim()))
        .filter(|m| !m.is_empty());
    match model {
        Some(m) => format!("from try {}, written by {m}", short_id(id)),
        None => format!("from try {}", short_id(id)),
    }
}

/// A unit crate's provenance in words.
pub fn provenance_words(unit: &UnitView) -> String {
    match &unit.provenance {
        ProvenanceView::None if matches!(unit.report.status.as_str(), "verified" | "merged") => {
            "origin not recorded".into()
        }
        ProvenanceView::None => "no try produced it".into(),
        ProvenanceView::Pipeline(id) => format!("from try {}", short_id(id)),
        ProvenanceView::Ambiguous(ids) => format!("from one of {} tries alike", ids.len()),
        // Where it came from, said here rather than on the tree's row (fix
        // 7 of the newcomer walk).
        ProvenanceView::Steered(id) if unit.made_faster() => {
            format!("from try {}, made in a speed round", short_id(id))
        }
        ProvenanceView::Steered(id) => format!("from try {}, changed with a note", short_id(id)),
        ProvenanceView::Chat(id) => chat_try_words(unit, id),
        ProvenanceView::Human { attempt, origin } if attempt == origin => {
            format!("from try {}, edited by hand", short_id(origin))
        }
        ProvenanceView::Human { attempt, origin } => format!(
            "from try {}, edited by hand (its hand edit {} changed with a note)",
            short_id(attempt),
            short_id(origin)
        ),
    }
}

/// Why the CLI would refuse `note` (harness_llm::validate_note's rules,
/// checked before the prompt closes so a note it refuses is never spawned):
/// over `max` bytes, a control character, or a line that looks like a
/// prompt section header (`[WORDS]`). The CLI stays the authority.
pub fn note_problem(note: &str, max: usize) -> Option<String> {
    if note.len() > max {
        return Some(format!("the note is longer than {max} bytes"));
    }
    if note.chars().any(char::is_control) {
        return Some("the note contains a control character".into());
    }
    let header = note.lines().any(|line| {
        let t = line.trim();
        t.len() >= 3
            && t.starts_with('[')
            && t.ends_with(']')
            && t[1..t.len() - 1]
                .chars()
                .all(|c| c.is_ascii_uppercase() || c == ' ' || c == '_')
    });
    header.then(|| "the note looks like a prompt section header ([WORDS]); reword it".into())
}

/// Append `text` to `input`, stopping (on a char boundary) at `max` bytes;
/// returns how many bytes of `text` did not fit.
fn push_bounded(input: &mut String, text: &str, max: usize) -> usize {
    for (i, c) in text.char_indices() {
        if input.len() + c.len_utf8() > max {
            return text.len() - i;
        }
        input.push(c);
    }
    0
}

/// Most diff lines kept for the overlay.
const MAX_DIFF_LINES: usize = 20_000;

/// The unified diff of the `.rs` files of two crates (every file of either
/// side), bounded as a WHOLE: one 500 ms deadline for every file, and at
/// most [`MAX_DIFF_LINES`] lines — whatever is cut is said.
fn diff_crates((base, base_id): (&Path, &str), (this, this_id): (&Path, &str)) -> Vec<String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let files: std::collections::BTreeSet<String> = rust_files(base)
        .into_iter()
        .chain(rust_files(this))
        .collect();
    let mut lines = Vec::new();
    let total = files.len();
    for (done, rel) in files.into_iter().enumerate() {
        if std::time::Instant::now() >= deadline || lines.len() >= MAX_DIFF_LINES {
            lines.truncate(MAX_DIFF_LINES);
            lines.push(format!(
                "… the diff stops here: {} of {total} files not compared (time or size budget)",
                total - done
            ));
            break;
        }
        let (old, new) = match (read_small(&base.join(&rel)), read_small(&this.join(&rel))) {
            (Ok(o), Ok(n)) => (o, n),
            (Err(why), _) => {
                lines.push(format!("{base_id} {rel}: {why}"));
                continue;
            }
            (_, Err(why)) => {
                lines.push(format!("{this_id} {rel}: {why}"));
                continue;
            }
        };
        if old == new {
            continue;
        }
        // Myers on ledger text, on the UI thread: bounded in time.
        let diff = similar::TextDiff::configure()
            .deadline(deadline)
            .diff_lines(&old, &new);
        let text = diff
            .unified_diff()
            .context_radius(3)
            .header(&format!("{base_id} {rel}"), &format!("{this_id} {rel}"))
            .to_string();
        let room = MAX_DIFF_LINES.saturating_sub(lines.len());
        lines.extend(text.lines().take(room).map(str::to_string));
    }
    lines
}

/// Largest file the diff reads.
const MAX_DIFF_FILE_BYTES: u64 = 1024 * 1024;

/// A crate file for the diff: `""` when absent (the side does not have
/// it), refused when not a regular file or over [`MAX_DIFF_FILE_BYTES`].
fn read_small(path: &Path) -> Result<String, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
        Ok(m) if !m.file_type().is_file() => Err("not a regular file".into()),
        Ok(m) if m.len() > MAX_DIFF_FILE_BYTES => Err(format!(
            "larger than {MAX_DIFF_FILE_BYTES} bytes; not diffed"
        )),
        Ok(_) => std::fs::read(path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| e.to_string()),
    }
}

/// `.rs` files under `crate_dir/src`, crate-relative, sorted.
fn rust_files(crate_dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let rel = format!("{rel}/{name}");
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() => walk(&path, &rel, out),
                Ok(m) if m.is_file() && name.ends_with(".rs") && out.len() < 256 => out.push(rel),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&crate_dir.join("src"), "src", &mut out);
    out.sort();
    out
}

/// A command paused for the chat's answer on `file`: the rows of it from
/// `from` on that are the harness saying that pause in its own words go
/// under the raw toggle ([`runlog::Event::raw_only`]) — the file it waits
/// on (`awaiting response: <file>`, from the stream and from stderr), the
/// command to run again (`  hint: …`, the row the cockpit writes right
/// after the awaiting event's), the `<cmd>: external provider mode — …`
/// line naming the file's folder, `error: awaiting response: <file>`,
/// `awaiting: awaiting response: <file>` and `result: exit 1`. Only a line
/// recognised whole as one of these folds; anything else stays in the
/// plain view (a real error, a failed check).
pub fn fold_chat_pause(log: &mut RunLog, from: usize, file: &str) {
    let said = format!("awaiting response: {file}");
    let folder = Path::new(file)
        .parent()
        .map(|p| p.display().to_string())
        .filter(|p| !p.is_empty());
    let provider_line = |w: &str| {
        let Some((cmd, rest)) = w.split_once(": external provider mode — ") else {
            return false;
        };
        let named = !cmd.is_empty()
            && cmd
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '-' || c == ' ');
        named
            && folder
                .as_deref()
                .is_some_and(|f| rest.contains(&format!("{f} ")) || rest.ends_with(f))
    };
    let mut after_awaiting = false;
    for e in log.since_mut(from) {
        let w = e.words.as_str();
        let fold = w == said
            || w.strip_prefix("error: ").is_some_and(|r| r == said)
            || w.strip_prefix("Error: ").is_some_and(|r| r == said)
            || w.strip_prefix("awaiting: ").is_some_and(|r| r == said)
            || (after_awaiting && w.starts_with("  hint: "))
            || w == "result: exit 1"
            || provider_line(w);
        // The awaiting event's row comes from the stream (its raw is the
        // event record); the hint the cockpit writes is the row after it.
        after_awaiting = w == said
            && e.raw
                .as_deref()
                .is_some_and(|r| r.starts_with("{\"k\":\"awaiting\""));
        if fold {
            e.raw_only = true;
        }
    }
}

/// The file a hand-off waits on, from the command's own words: its
/// `Error: awaiting response: <file>` line, whole.
pub fn awaiting_file(lines: &[RunLine]) -> Option<String> {
    lines.iter().filter(|l| l.tone == Tone::Dim).find_map(|l| {
        let t = l.text.trim();
        let rest = ["Error: ", "error: "]
            .iter()
            .find_map(|p| t.strip_prefix(p))?;
        let file = rest.strip_prefix("awaiting response: ")?.trim();
        (!file.is_empty()).then(|| harness_core::text::safe_line(file))
    })
}

impl App {
    /// The one fact every place that names a waiting piece reads: the
    /// piece `unit`'s open hand-off is being answered by the cockpit's chat
    /// right now, so nothing is the person's to do.
    ///
    /// Read from the chat's state: the chat hand-off table
    /// ([`asks::Asks::table`]) holds a try of this piece, posed by the live
    /// chat's generation, and that chat is in a turn (`chat.turn`) that no
    /// Stop is ending, with no request of the chat's waiting for the
    /// person's review. A turn that ended (or was stopped) with the
    /// question still open, a chat that ended, and a try the command line
    /// started are all the person's again: false — the safe side.
    pub fn chat_answering(&self, unit: &str) -> bool {
        self.chat_on
            && self.chat.alive()
            && self.chat.turn
            && !self.chat.stopping()
            && self.asks.requests.is_empty()
            && self
                .asks
                .table
                .values()
                .any(|h| h.unit == unit && h.gen == self.chat.gen)
    }

    /// Whether the chat open now asked the question the try `attempt` of
    /// `unit` waits on, and can still answer it: its reply may have ended, or
    /// been stopped, with the question open.
    pub fn chat_can_answer(&self, unit: &str, attempt: &str) -> bool {
        self.chat_on
            && self.chat.alive()
            && (self.asks.table.get(attempt))
                .is_some_and(|h| h.unit == unit && h.gen == self.chat.gen)
    }

    /// The first piece (in plan order) whose question the chat is answering
    /// now, and for how long ([`App::chat_took`]): `None` where that is not
    /// known, as while its answer is judged (the turn's own time holds every
    /// command before the question too).
    pub fn chat_answering_now(&self) -> Option<(String, Option<Duration>)> {
        let id = self
            .snapshot
            .units
            .iter()
            .map(|u| &u.unit.id)
            .find(|id| self.chat_answering(id))?;
        let now = self.screen_now().max(Instant::now());
        let took = self
            .chat_pause
            .as_ref()
            .filter(|p| p.piece.as_deref() == Some(id.as_str()))
            .and_then(|p| self.chat_took(p, now));
        Some((id.clone(), took))
    }

    /// The words of a confirm that would stop the chat while it answers a
    /// piece's question (quit, a new chat, leaving for another screen):
    /// what is lost, and that the question stays open. `stops` says how
    /// the act stops the chat ("Quitting stops it").
    fn chat_answering_body(&self, stops: &str) -> Option<String> {
        let (id, took) = self.chat_answering_now()?;
        if self.chat_held() {
            return Some(format!(
                "{} {id}'s question. {stops} and its work so far is lost; the question stays open.",
                unread::CHAT_WAITS_WITH
            ));
        }
        let took = match took.map(|t| t.as_secs()) {
            None => String::new(),
            Some(s @ 0..=59) => format!(" ({s} s so far)"),
            Some(s) => format!(" ({} min so far)", s / 60),
        };
        Some(format!(
            "{} {id}'s question{took}. {stops} and its work so far is lost; the question stays \
             open.",
            unread::CHAT_ANSWERS_WITH
        ))
    }

    /// Set each waiting piece's state from [`App::chat_answering`]:
    /// `Waiting` becomes `ChatAnswering` while the chat answers it, or
    /// `WaitsForProject` while a run waits for the project
    /// ([`App::piece_waits_for_project`]), `RunStops` while the run that has it
    /// in hand is stopping ([`App::piece_run_stops`]) or `Busy` while its
    /// answer is judged ([`App::answer_judged`]), and back once none is so
    /// (the ledger's read only ever says `Waiting`).
    /// Run after every read and before every frame. Whether a state changed.
    pub fn sync_chat_answering(&mut self) -> bool {
        let mut changed = false;
        for (u, unit) in self.snapshot.units.iter().enumerate() {
            let id = &unit.unit.id;
            let now = if self.piece_waits_for_project(id) {
                UnitState::WaitsForProject
            } else if self.piece_run_stops(id) {
                UnitState::RunStops
            } else if self.chat_answering(id) {
                UnitState::ChatAnswering
            } else if self.answer_judged(id) {
                UnitState::Busy(files::Busy::Judging)
            } else {
                UnitState::Waiting
            };
            let Some(info) = self.files.units.get_mut(u) else {
                continue;
            };
            let waiting = matches!(
                info.state,
                UnitState::Waiting
                    | UnitState::ChatAnswering
                    | UnitState::WaitsForProject
                    | UnitState::RunStops
                    | UnitState::Busy(files::Busy::Judging)
            );
            if waiting && info.state != now {
                info.state = now;
                changed = true;
            }
        }
        changed
    }

    /// The project is in a git checkout (its folder or one above holds
    /// `.git`): a `git diff` is a way to look at a change.
    pub fn in_git(&self) -> bool {
        self.config
            .target
            .ancestors()
            .any(|d| d.join(".git").exists())
    }
}

/// A file's path as one line can hold it: its last three parts.
pub fn short_file(path: &std::path::Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.len() <= 3 {
        return path.display().to_string();
    }
    format!("…/{}", parts[parts.len() - 3..].join("/"))
}

/// What a try whose model's answer was cut short says, in plain words, where
/// a line names it (its row's gloss, the bottom line, a plan run's reason);
/// its card says what to do ([`App::cut_short_card`]). No limit is named:
/// an answer the chat or a person wrote has none.
pub const CUT_SHORT_WORDS: &str = "the model's answer was cut short";

impl App {
    /// The command line's own sentence on `attempt`, whose model's answer was
    /// cut short, when this session kept it. Not for a hand-off: the
    /// command it names is a terminal's, and its card says what the cockpit
    /// does ([`App::cut_short_card`]).
    pub fn cut_short_said(
        &self,
        attempt: &harness_core::attempts::AttemptRecord,
    ) -> Option<&String> {
        self.cut_short
            .get(&attempt.id)
            .filter(|_| harness_core::config::harness_calls_the_model(&attempt.provider_kind))
    }

    /// The card's line of `attempt`, whose model's answer was cut short:
    /// the command line's own sentence when this session kept it (what to do
    /// and where), else where the setting is (`driver`: a test program's
    /// try). For a hand-off no limit was real
    /// ([`harness_core::config::harness_calls_the_model`]): the words the
    /// command line says too, with the cockpit's own way to ask again
    /// ([`App::asks_again`]).
    pub fn cut_short_card(
        &self,
        attempt: &harness_core::attempts::AttemptRecord,
        driver: bool,
    ) -> String {
        if let Some(said) = self.cut_short_said(attempt) {
            return said.clone();
        }
        if !harness_core::config::harness_calls_the_model(&attempt.provider_kind) {
            let ledger = self.snapshot.ledger();
            let (way, _) = self.asks_again(attempt);
            let today = self.of_today(attempt);
            let words = harness_core::cut_short::hand_off_words(&ledger, attempt, &way, today);
            let mut first = words.chars();
            return first
                .next()
                .map(|f| format!("{}{}.", f.to_uppercase(), first.as_str()))
                .unwrap_or_default();
        }
        let file = self.config.config_file();
        let file = file.strip_prefix(&self.config.target).unwrap_or(&file);
        format!(
            "Its length limit is the setting max_tokens under [llm] (or [llm.{}], for this stage \
             alone) in {}: raise it, then ask again.",
            if driver { "driver" } else { "migrate" },
            file.display()
        )
    }

    /// Whether an answer of `attempt` can be judged today: it was asked about
    /// the piece's C as it is now, and, when it began from an earlier try at
    /// the Rust, about its test program too
    /// ([`harness_core::waiting::beyond`]).
    fn of_today(&self, attempt: &harness_core::attempts::AttemptRecord) -> bool {
        self.snapshot.unit(&attempt.unit).is_some_and(|u| {
            let bound = |a: &crate::model::AttemptView| a.record.id == attempt.id && a.bound;
            let from_another = attempt.stage.is_none() && attempt.seeded_from.is_some();
            u.unit.source_hash == attempt.unit_source
                && (!from_another || u.attempts.iter().any(bound))
        })
    }

    /// The one way to ask the question of `attempt` again, a hand-off whose
    /// answer was cut short, as a clause, and the act that does it: whoever
    /// asked asks again, with `--retry`, which puts the cut answer aside and
    /// touches no other piece. The chat's own try goes through the chat; the
    /// command line's, which only its audited protocol answers, through a
    /// terminal ([`blind`]).
    pub(crate) fn asks_again(
        &self,
        attempt: &harness_core::attempts::AttemptRecord,
    ) -> (String, Option<Action>) {
        let driver = attempt.stage.is_some();
        match &attempt.requester {
            Some(_) if driver => (
                "ask the chat to make the test program again".into(),
                Some(Action::GenDriver),
            ),
            Some(_) if attempt.seeded_from.is_some() => {
                ("ask the chat to retry it".into(), Some(Action::AskChat))
            }
            Some(_) => (
                "ask the chat to migrate the piece again".into(),
                Some(Action::Migrate),
            ),
            None if driver || blind(attempt) => {
                let tool = self.config.tool.as_deref();
                let asked = harness_core::cut_short::last_answer(&self.snapshot.ledger(), attempt);
                let request = asked.as_ref().map(|(_, request, _)| request);
                let again = harness_core::waiting::ask_again(attempt, request, tool);
                (format!("run `{again}` in a terminal"), None)
            }
            None => ("Retry it".into(), Some(Action::Act(Act::Retry))),
        }
    }
}

/// What a hand-off's pause says, on the status line, in the details and as
/// the Next step: the harness waits for the person's answer in `file`;
/// `again` is how to go on once it is written.
pub fn waiting_words(file: &str, again: &str) -> String {
    format!(
        "waiting for your answer: {file} — write the reply there, then {again} (or answer it \
         in the chat)"
    )
}

/// The first error a command printed on its error stream (`Error: …`, or a
/// `harness: …` warning), one line, without its prefix, at most 160
/// characters — what the status line and the details name when the command
/// failed or ended with a problem.
pub fn first_error_line(lines: &[RunLine]) -> Option<String> {
    lines.iter().filter(|l| l.tone == Tone::Dim).find_map(|l| {
        let t = l.text.trim();
        ["Error: ", "error: ", "harness: "]
            .iter()
            .find_map(|p| t.strip_prefix(p))
            .map(|rest| {
                let line = harness_core::text::safe_line(rest.trim());
                match line.char_indices().nth(160) {
                    Some((at, _)) => format!("{}…", &line[..at]),
                    None => line,
                }
            })
    })
}

fn signal_name(sig: i32) -> String {
    match sig {
        1 => "SIGHUP".into(),
        2 => "SIGINT".into(),
        9 => "SIGKILL".into(),
        15 => "SIGTERM".into(),
        n => format!("signal {n}"),
    }
}

fn code_lines(highlighter: &mut Highlighter, lang: Lang, span: &SourceSpan) -> Vec<CodeLine> {
    highlighter
        .lines(lang, &span.lines)
        .into_iter()
        .enumerate()
        .map(|(i, pieces)| CodeLine::Code {
            number: span.first_line + i,
            pieces,
        })
        .collect()
}

/// `scan` is the scan command as the hint spells it for the open target.
fn pair_view(
    highlighter: &mut Highlighter,
    p: &FunctionPair,
    crate_name: &str,
    scan: &str,
) -> PairView {
    let short = p.symbol.rsplit("::").next().unwrap_or(&p.symbol);
    let (c_title, c) = match &p.c {
        CSide::Source(span) => (
            // The file's own name: the View's title names its path, and a
            // cut heading keeps the line number (review USE-8).
            format!(
                "{} ({}:{})",
                span.name,
                span.file.rsplit('/').next().unwrap_or(&span.file),
                span.first_line
            ),
            code_lines(highlighter, Lang::C, span),
        ),
        CSide::StaleFacts { file } => (
            short.to_string(),
            vec![CodeLine::Note(format!(
                "the scan predates {file} — run `{scan}`"
            ))],
        ),
        CSide::NotInFacts => (
            short.to_string(),
            vec![CodeLine::Note("not in the scan".into())],
        ),
    };
    let mut rust = Vec::new();
    let mut rust_title = short.to_string();
    if let Some(shim) = &p.rust.shim {
        rust_title = format!("{} ({}:{})", shim.name, shim.file, shim.first_line);
        rust.extend(code_lines(highlighter, Lang::Rust, shim));
    }
    if let Some(logic) = &p.rust.logic {
        if p.rust.shim.is_some() {
            rust.push(CodeLine::Link(format!(
                "→ {} ({}:{})",
                logic.name, logic.file, logic.first_line
            )));
        } else {
            rust_title = format!("{} ({}:{})", logic.name, logic.file, logic.first_line);
        }
        rust.extend(code_lines(highlighter, Lang::Rust, logic));
    }
    match p.rust.note {
        Some(RustNote::NoCrate) => rust.push(CodeLine::Note("no Rust yet".into())),
        Some(RustNote::NotFound) => rust.push(CodeLine::Note(format!("not found in {crate_name}"))),
        Some(RustNote::LogicNotIdentified) => {
            rust.push(CodeLine::Note("logic fn not identified".into()))
        }
        None => {}
    }
    PairView {
        symbol: p.symbol.clone(),
        c_title,
        rust_title,
        c,
        rust,
    }
}

/// The tag of the try a piece's Rust in use came from.
pub const IN_USE: &str = "in use";

/// An attempt's tags: provenance, supersession, lineage.
pub fn attempt_tags(unit: &UnitView, a: &AttemptView) -> Vec<String> {
    let mut tags = Vec::new();
    let id = a.record.id.as_str();
    match &unit.provenance {
        // In words (fix pass, item 10): the try the unit's Rust came from,
        // `in use` whatever made it (fix 8 of the newcomer walk) — the
        // tags after it say how it was made.
        ProvenanceView::Pipeline(p)
        | ProvenanceView::Steered(p)
        | ProvenanceView::Chat(p)
        | ProvenanceView::Human { attempt: p, .. }
            if p == id =>
        {
            tags.push(IN_USE.into())
        }
        ProvenanceView::None
        | ProvenanceView::Pipeline(_)
        | ProvenanceView::Steered(_)
        | ProvenanceView::Chat(_)
        | ProvenanceView::Human { .. }
        | ProvenanceView::Ambiguous(_) => {}
    }
    if a.superseded_by.is_some() {
        tags.push("superseded".into());
    }
    if a.record.provider_kind == HUMAN_KIND {
        tags.push("human".into());
    }
    if a.record.requester.is_some() {
        tags.push("asked in chat".into());
    }
    if let Some(seed) = &a.record.seeded_from {
        // A try the harness's speed note steered: said in the screen's
        // words (docs/SPEED-BUDGET-DESIGN.md §4).
        // Fix 7 of the newcomer walk: `faster try ← a-2743` read as a
        // state; where it came from, in words.
        if harness_core::attempts::speed_note_by(&a.record) {
            tags.push(format!("from {}, a speed round", short_id(seed)));
        } else {
            tags.push(format!("from {}, with a note", short_id(seed)));
        }
    }
    if let (Some(_), AuthorshipView::Human(origin)) = (&a.record.seeded_from, &a.authorship) {
        tags.push(format!("(hand edit {})", short_id(origin)));
    }
    if a.older_plan {
        tags.push("of an older plan".into());
    } else if !a.bound {
        tags.push("of older C".into());
    }
    tags
}

pub use crate::model::short_id;

/// "1 piece", "3 pieces".
pub(crate) fn pieces_words(n: usize) -> String {
    format!("{n} piece{}", if n == 1 { "" } else { "s" })
}

/// How long ago, in words: "under a minute", "5 min", "3 h", "2 days".
pub(crate) fn age_words(age: Duration) -> String {
    let s = age.as_secs();
    match s {
        0..=59 => "under a minute".into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86_399 => format!("{} h", s / 3600),
        86_400..=172_799 => "1 day".into(),
        _ => format!("{} days", s / 86_400),
    }
}

/// The Next step when `n` pieces are behind the program as it stands.
pub(crate) fn recheck_behind_next(n: usize) -> String {
    crate::menu::recheck_behind_label(n)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testutil::{scratch_target, READ_SCALEFACTORS};
    use harness_core::attempts;
    use std::os::unix::process::ExitStatusExt;

    pub(crate) const PROVENANCE: &str = "a-13c941dfff95";
    pub(crate) const SUPERSEDED: &str = "a-28d8ddc411f9";
    pub(crate) const RED: &str = "a-d2e5513cdfa6";
    pub(crate) const HARNESS: &str = "/opt/ruharness/bin/harness";
    pub(crate) const LIB_C: &str = "test_case/src/lib.c";

    pub(crate) fn app_of(rel: &str, tag: &str) -> App {
        let target = scratch_target(rel, tag);
        let read = crate::load::read(&target).unwrap();
        App::new(
            Config {
                target,
                tool: None,
                harness: Some(PathBuf::from(HARNESS)),
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            read,
        )
    }

    pub(crate) fn app(tag: &str) -> App {
        app_of(READ_SCALEFACTORS, tag)
    }

    /// The piece holding `main`: its crate's digest leaves out the two
    /// files the harness writes fresh before every build (`Cargo.toml`,
    /// `src/main.rs`), so their rewrite is no change — a hand edit and the
    /// gates compare as the snapshot did — while a change to the model's
    /// own code (`src/logic.rs`) is one.
    #[test]
    fn the_starts_digest_ignores_what_the_harness_writes_fresh() {
        let mut app = app_of("targets/zopfli", "start-digest");
        let m = app
            .snapshot
            .units
            .iter()
            .position(|u| u.unit.id == "u-zopfli_bin")
            .unwrap();
        let unit = app.snapshot.units[m].unit.clone();
        assert!(unit.holds_main());
        let dir = app.config.target.join("rust/u_zopfli_bin_rs");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let write = |rel: &str, body: &str| std::fs::write(dir.join(rel), body).unwrap();
        write("Cargo.toml", "[package]\nname = \"u_zopfli_bin_rs\"\n");
        write("src/main.rs", "fn main() { logic::run() }\n");
        write("src/logic.rs", "pub fn run() {}\n");
        write("src/ffi.rs", "// the C library's calls\n");
        let before = crate_digest_now(&unit, &dir).unwrap();
        app.snapshot.units[m].crate_digest = Some(before.clone());
        app.select(Selection::Unit("u-zopfli_bin".into()));
        assert_eq!(app.hand_edit_fresh(&dir), Ok(()));
        // The harness writes its two files again (other paths, other order).
        write(
            "Cargo.toml",
            "[package]\nname = \"u_zopfli_bin_rs\"\n[dependencies]\nu_cache_rs = { path = \"../u_cache_rs\" }\n",
        );
        write("src/main.rs", "mod logic;\nfn main() { logic::run() }\n");
        assert_eq!(crate_digest_now(&unit, &dir).unwrap(), before);
        assert_eq!(app.hand_edit_fresh(&dir), Ok(()));
        // The model's own code changed: a change.
        write("src/logic.rs", "pub fn run() { println!(\"hi\") }\n");
        assert_ne!(crate_digest_now(&unit, &dir).unwrap(), before);
        let err = app.hand_edit_fresh(&dir).unwrap_err();
        assert!(err.contains("changed on disk"), "{err}");
        // Any other piece's digest still counts every file.
        let other = app
            .snapshot
            .units
            .iter()
            .find(|u| !u.unit.holds_main())
            .unwrap();
        let all = crate_digest_now(&other.unit, &dir).unwrap();
        write("Cargo.toml", "[package]\nname = \"other\"\n");
        assert_ne!(crate_digest_now(&other.unit, &dir).unwrap(), all);
    }

    /// [`app_of`] on a copy without the person's features.
    pub(crate) fn app_of_without_features(rel: &str, tag: &str) -> App {
        app_of_path(&crate::testutil::scratch_target_without_features(rel, tag))
    }

    /// An app over the target already at `target` (re-read).
    pub(crate) fn app_of_path(target: &Path) -> App {
        let read = crate::load::read(target).unwrap();
        App::new(
            Config {
                target: target.to_path_buf(),
                tool: None,
                harness: Some(PathBuf::from(HARNESS)),
                allow_unsandboxed: false,
                layout: LayoutMode::Auto,
                providers: vec!["external".into()],
            },
            read,
        )
    }

    /// The start screen, when it is up, drawn and then left alone for the
    /// second Space waits after it changed by itself
    /// ([`start_view::moment`]): what the tests' keys and clicks come after, so
    /// each is the press of a person who saw the screen. The tests of the wait
    /// itself press without it.
    pub(crate) fn a_moment_later(app: &mut App) {
        if app.start.up {
            let t = app.frame_now.map_or(app.now, |f| f.max(app.now));
            app.start_drawn(t);
            app.start_arm(t + start_view::moment::MOMENT, false);
            assert!(!app.start_waits());
        }
    }

    pub(crate) fn key(app: &mut App, c: char) -> Command {
        a_moment_later(app);
        app.on_key(KeyEvent::from(KeyCode::Char(c)), Instant::now())
    }

    pub(crate) fn code(app: &mut App, code: KeyCode) -> Command {
        a_moment_later(app);
        app.on_key(KeyEvent::from(code), Instant::now())
    }

    pub(crate) fn attempt(app: &mut App, id: &str) {
        app.select(Selection::Attempt("u-lib".into(), id.into()));
    }

    pub(crate) fn strs(argv: &[OsString]) -> Vec<String> {
        argv.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    /// What the event loop does once the dialog was drawn whole, quiet, with
    /// no input pending.
    pub(crate) fn arm(app: &mut App) {
        if let Mode::Dialog(c) = &mut app.mode {
            c.dialog.seen = true;
            c.dialog.armed = true;
        }
    }

    pub(crate) fn dialog_argv(app: &App) -> Vec<String> {
        match &app.mode {
            Mode::Dialog(c) => match &c.purpose {
                Purpose::Act(p) => strs(&p.argv),
                other => panic!("not an act: {other:?}"),
            },
            other => panic!("no dialog: {other:?} (notice {:?})", app.notice),
        }
    }

    fn said(app: &App) -> String {
        app.notice
            .as_ref()
            .map(|n| n.text.clone())
            .unwrap_or_default()
    }

    fn record(app: &mut App, id: &str, f: impl FnOnce(&mut AttemptRecord)) {
        let ledger = Ledger::new(&app.config.target);
        let dir = attempts::attempt_dir(&ledger, "u-lib", id);
        let mut rec = AttemptRecord::load(&dir).unwrap();
        f(&mut rec);
        rec.store(&dir).unwrap();
        assert!(app.reload(true));
    }

    /// §9.5, "dialogs in one breath": every act's dialog holds at most three
    /// lines before its command — asked by the person or by the chat, in the
    /// sandbox or not (the warning then always in the dialog) — and its
    /// card (`i`) holds at least as much.
    #[test]
    fn every_acts_dialog_is_three_lines_at_most() {
        let app = app("short-dialogs");
        let all = [
            Act::Scan,
            Act::Plan,
            Act::Detect,
            Act::Verify,
            Act::RecheckBehind,
            Act::MeasureTestProgram,
            Act::Accept,
            Act::Modify,
            Act::HandEdit,
            Act::Retry,
            Act::Resume,
            Act::Migrate,
            Act::GenDriver,
            Act::Continue,
            Act::MapFeatures,
            Act::SaveFeatures,
            Act::SaveWorkloads,
            Act::Measure,
            Act::MeasureProgram,
            Act::MeasureMore,
            Act::MeasureC,
            Act::ProjectMap,
            Act::ProjectAsk,
            Act::ProjectAccept,
            Act::DropTry,
            Act::SetBudget,
            Act::AcceptSpeed,
            Act::UnacceptSpeed,
            Act::MakeFaster,
            Act::Revise,
            Act::CheckInputs,
            Act::WriteProgram,
            Act::BuildPrograms,
            Act::CheckUp,
        ];
        // Every act is listed (a new one must be added here).
        for act in all {
            match act {
                Act::Scan
                | Act::Plan
                | Act::Detect
                | Act::Verify
                | Act::RecheckBehind
                | Act::MeasureTestProgram
                | Act::Accept
                | Act::Modify
                | Act::HandEdit
                | Act::Retry
                | Act::Resume
                | Act::Migrate
                | Act::GenDriver
                | Act::Continue
                | Act::MapFeatures
                | Act::SaveFeatures
                | Act::SaveWorkloads
                | Act::Measure
                | Act::MeasureProgram
                | Act::MeasureMore
                | Act::MeasureC
                | Act::ProjectMap
                | Act::ProjectAsk
                | Act::ProjectAccept
                | Act::DropTry
                | Act::SetBudget
                | Act::AcceptSpeed
                | Act::UnacceptSpeed
                | Act::MakeFaster
                | Act::Revise
                | Act::CheckInputs
                | Act::WriteProgram
                | Act::BuildPrograms
                | Act::CheckUp => {}
            }
        }
        for act in all {
            for (chat, unsandboxed) in [(false, false), (true, false), (false, true)] {
                let mut argv: Vec<OsString> = [HARNESS, "--json", "x", "u-lib"]
                    .map(OsString::from)
                    .to_vec();
                argv.push("--provider=external".into());
                argv.push("--model=claude-x".into());
                if unsandboxed {
                    argv.push("--allow-unsandboxed".into());
                }
                let mut p = pending(argv, act);
                p.attempt = Some(PROVENANCE.into());
                p.note = Some("keep the wrapping add".into());
                if chat {
                    p.chat = Some(Box::new(asks::ChatTag {
                        gen: 1,
                        request_id: "r".into(),
                        tool: "harness_migrate".into(),
                        model: "claude-x".into(),
                        grant: true,
                        answer: None,
                        key: None,
                        permitted: false,
                        attempt: None,
                        epoch: 0,
                    }));
                }
                let (title, body) = app.dialog_words(&p);
                assert!(
                    body.len() <= 3,
                    "{act:?} (chat {chat}, unsandboxed {unsandboxed}): {title}\n{body:#?}"
                );
                if unsandboxed && act.project().is_none() {
                    assert_eq!(body.last().map(String::as_str), Some(UNSANDBOXED_WORDS));
                }
                if chat && act.model() && act != Act::Continue && act.project().is_none() {
                    assert!(
                        body.iter()
                            .any(|l| l.starts_with("Asked in chat by claude-x")),
                        "{act:?}: {body:#?}"
                    );
                }
                let (card_title, card) = app.act_explained(&p);
                assert_eq!(card_title, title);
                assert!(card.len() >= body.len(), "{act:?}: {card:#?}");
            }
        }
    }

    /// §9.5: `i` opens the selected row's card, in the tree, the View and a
    /// menu (its last item, What is this?); Esc or `i` closes it. In a
    /// dialog `i` opens the act's card, and closing it goes back to the
    /// dialog with its latch starting again — nothing typed at the card
    /// presses a button.
    #[test]
    fn i_explains_the_row_and_the_act() {
        let mut app = app("explain-keys");
        app.select(Selection::Unit("u-lib".into()));
        let want = crate::explain::explain(&app, &app.selection);
        for focus in [Focus::Files, Focus::View] {
            app.focus = focus;
            key(&mut app, 'i');
            let Mode::Explain {
                title, lines, back, ..
            } = &app.mode
            else {
                panic!("no card: {:?}", app.mode)
            };
            assert_eq!(title, "u-lib");
            assert_eq!(lines, &want.card);
            assert!(back.is_none());
            let closer = if focus == Focus::Files { 'i' } else { 'x' };
            key(&mut app, closer);
            assert_eq!(app.mode, Mode::Normal);
        }
        app.focus = Focus::Files;
        // The menu's last item, on the tool's screen; its accelerator is i.
        app.open_menu();
        let Mode::Menu(m) = &app.mode else { panic!() };
        let last = m.items.last().unwrap();
        assert_eq!(
            (last.label.as_str(), last.accel),
            ("What is this?", Some("i"))
        );
        code(&mut app, KeyCode::End);
        code(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Explain { .. }), "{:?}", app.mode);
        code(&mut app, KeyCode::Esc);
        app.open_menu();
        key(&mut app, 'i');
        assert!(matches!(app.mode, Mode::Explain { .. }), "{:?}", app.mode);
        code(&mut app, KeyCode::Esc);
        // In a dialog: the act's card, then back to the dialog, unarmed.
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        arm(&mut app);
        let Mode::Dialog(c) = &app.mode else {
            panic!("no dialog: {:?}", app.mode)
        };
        let dialog_title = c.title.clone();
        key(&mut app, 'i');
        let Mode::Explain { title, back, .. } = &app.mode else {
            panic!("no card: {:?}", app.mode)
        };
        assert_eq!(title, &dialog_title);
        assert!(matches!(back.as_deref(), Some(Mode::Dialog(_))));
        key(&mut app, 'i');
        let Mode::Dialog(c) = &app.mode else {
            panic!("not back in the dialog: {:?}", app.mode)
        };
        assert_eq!(c.title, dialog_title);
        assert!(!c.dialog.armed && c.dialog.focus == 0);
        // Unarmed again: `y` is dropped.
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(matches!(app.mode, Mode::Dialog(_)));
    }

    /// §4, §5: an act shows its exact argv in an armed dialog; Run spawns
    /// exactly that; the safe button spawns nothing.
    #[test]
    fn acts_show_their_exact_argv_in_an_armed_dialog() {
        let mut app = app("acts");
        let root = app.config.target.display().to_string();
        attempt(&mut app, PROVENANCE);
        // Accept on a verified unit replaces.
        assert_eq!(key(&mut app, 'a'), Command::None);
        let argv = dialog_argv(&app);
        assert_eq!(
            argv,
            [
                HARNESS,
                "--json",
                "promote",
                "u-lib",
                PROVENANCE,
                &format!("--target={root}"),
                "--replace"
            ]
        );
        let Mode::Dialog(c) = &app.mode else {
            unreachable!()
        };
        assert_eq!(c.title, "Accept a-13c9 in place of the Rust in use?");
        // Unarmed, `y` is dropped.
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(matches!(app.mode, Mode::Dialog(_)));
        arm(&mut app);
        let Command::Spawn(p) = key(&mut app, 'y') else {
            panic!("y must spawn once armed: {:?}", app.notice);
        };
        assert_eq!(strs(&p.argv), argv);
        assert_eq!(app.mode, Mode::Normal);
        // Modify: a note that starts with `-` travels attached; the provider
        // is the cockpit's.
        key(&mut app, 'm');
        app.on_paste("- keep the wrapping add");
        code(&mut app, KeyCode::Enter);
        assert_eq!(
            dialog_argv(&app),
            [
                HARNESS,
                "--json",
                "migrate",
                "u-lib",
                &format!("--target={root}"),
                "--no-promote",
                "--provider=external",
                "--model=claude-sonnet-5",
                &format!("--from={PROVENANCE}"),
                "--steer=- keep the wrapping add"
            ]
        );
        assert_eq!(
            code(&mut app, KeyCode::Esc),
            Command::None,
            "Esc spawns nothing"
        );
        assert_eq!(app.mode, Mode::Normal);
        // With --allow-unsandboxed the acts that run code pass it on, and
        // the dialog says so in words.
        app.config.allow_unsandboxed = true;
        key(&mut app, 'a');
        assert_eq!(
            dialog_argv(&app).last().map(String::as_str),
            Some("--allow-unsandboxed")
        );
        let Mode::Dialog(c) = &app.mode else {
            unreachable!()
        };
        assert!(c.body.iter().any(|b| b.contains("WITHOUT the sandbox")));
        code(&mut app, KeyCode::Esc);
        // Read-only without a harness binary: greyed, said.
        app.config.harness = None;
        key(&mut app, 'a');
        assert_eq!(app.mode, Mode::Normal);
        assert!(said(&app).contains("read-only"), "{}", said(&app));
    }

    /// The project-wide acts and Re-check: their argv carries no tree path.
    #[test]
    fn project_and_unit_acts_have_their_argv() {
        let app = app("projacts");
        let root = app.config.target.display().to_string();
        for (act, sub) in [
            (Act::Scan, "scan"),
            (Act::Plan, "plan"),
            (Act::Detect, "detect"),
        ] {
            let p = app.act_argv(act, None, None, None).unwrap();
            assert_eq!(
                strs(&p.argv),
                [HARNESS, "--json", sub, &format!("--target={root}")]
            );
        }
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        assert_eq!(
            strs(&p.argv),
            [
                HARNESS,
                "--json",
                "verify",
                "u-lib",
                &format!("--target={root}")
            ]
        );
        assert_eq!(p.label, "Re-check u-lib");
    }

    /// Accelerators act on the selection; what does not apply says so.
    #[test]
    fn accelerators_act_on_the_selection() {
        let mut app = app("accel");
        // The project: no attempt to accept.
        assert_eq!(key(&mut app, 'a'), Command::None);
        assert!(said(&app).contains("nothing to do"), "{}", said(&app));
        // A red attempt: Accept does not apply; Modify does.
        attempt(&mut app, RED);
        key(&mut app, 'a');
        assert_eq!(app.mode, Mode::Normal);
        assert!(said(&app).contains("nothing to do"));
        key(&mut app, 'm');
        assert!(matches!(app.mode, Mode::Note { .. }));
        code(&mut app, KeyCode::Esc);
        // Retry is never offered for a blind external attempt.
        key(&mut app, 'r');
        assert!(said(&app).contains("nothing to do"), "{}", said(&app));
        // x with nothing running, R with nothing awaiting.
        key(&mut app, 'x');
        assert!(said(&app).contains("nothing is running"));
        key(&mut app, 'R');
        assert!(said(&app).contains("nothing to do"));
        // While a command runs, no act starts; x opens the cancel dialog.
        app.running = true;
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        assert!(
            said(&app).contains("a command is running"),
            "{}",
            said(&app)
        );
        assert_eq!(key(&mut app, 'x'), Command::None);
        assert!(matches!(&app.mode, Mode::Dialog(c) if c.purpose == Purpose::Cancel));
        arm(&mut app);
        assert_eq!(key(&mut app, 'x'), Command::Cancel);
    }

    /// SAFE-11: `Q` is `q`; while a command runs both open the quit dialog,
    /// which acts only once armed; `Ctrl-C` too.
    #[test]
    fn quit_goes_through_an_armed_dialog_while_a_command_runs() {
        let mut app = app("quitarm");
        app.running = true;
        for c in ['q', 'Q'] {
            assert_eq!(key(&mut app, c), Command::None, "{c}");
            assert!(matches!(&app.mode, Mode::Dialog(d) if d.purpose == Purpose::Quit));
            for k in ['q', 'Q', 'x'] {
                assert_eq!(key(&mut app, k), Command::None, "{k} unarmed");
            }
            code(&mut app, KeyCode::Esc);
        }
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(app.on_key(ctrl_c, Instant::now()), Command::None);
        arm(&mut app);
        assert_eq!(key(&mut app, 'q'), Command::Quit);
        key(&mut app, 'q');
        arm(&mut app);
        assert_eq!(key(&mut app, 'x'), Command::CancelAndQuit);
        app.running = false;
        assert_eq!(key(&mut app, 'Q'), Command::Quit);
        assert_eq!(app.on_key(ctrl_c, Instant::now()), Command::Quit);
    }

    /// Mutation-checked rule, through the whole app: a held `Enter` on a
    /// tree row opens the menu, chooses the recommended item, opens its
    /// dialog — and never runs it.
    #[test]
    fn a_held_enter_never_runs_anything() {
        let mut app = app("heldenter");
        // The recommended item of a stale project is Scan.
        app.select(Selection::Project);
        let lib = app.config.target.join(LIB_C);
        let text = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{text}\n")).unwrap();
        assert!(app.reload(true));
        let t0 = Instant::now();
        let mut t = t0;
        let mut spawned = false;
        for i in 0..200 {
            t += if i == 1 {
                Duration::from_millis(600)
            } else {
                Duration::from_millis(30)
            };
            app.on_input(t);
            if let Command::Spawn(_) = app.on_key(KeyEvent::from(KeyCode::Enter), t) {
                spawned = true;
            }
            // The loop draws and tries to arm between reads.
            if let Mode::Dialog(c) = &mut app.mode {
                c.dialog.seen = true;
            }
            app.arm(t + Duration::from_millis(29), false);
        }
        assert!(!spawned);
    }

    /// SAFE-3, SAFE-12, CHK-13: Retry is never offered for a blind attempt,
    /// refuses a half-seeded record and a provider not on the list — in the
    /// menu, and again at confirm on a fresh read.
    #[test]
    fn retry_refuses_blind_half_seeded_and_unlisted_providers() {
        let mut app = app("retryrules");
        let root = app.config.target.display().to_string();
        attempt(&mut app, PROVENANCE);
        let retry = |app: &App| {
            app.menu_items()
                .into_iter()
                .find(|i| i.action == Action::Act(Act::Retry))
        };
        assert!(retry(&app).is_none(), "never offered for a blind hand-off");
        // A profile of the external kind under another name: blind too.
        record(&mut app, PROVENANCE, |r| r.provider = "handoff".into());
        app.config.providers.push("handoff".into());
        assert!(retry(&app).is_none());
        // Half seeded: greyed, never retried unseeded.
        for (seed, note) in [(Some("a-000000000000"), None), (None, Some("- use iter()"))] {
            record(&mut app, PROVENANCE, |r| {
                r.provider = "external".into();
                r.seeded_from = seed.map(String::from);
                r.steer_note = note.map(String::from);
            });
            let it = retry(&app).expect("offered, greyed");
            assert!(it.greyed.as_deref().unwrap().contains("half"), "{it:?}");
            key(&mut app, 'r');
            assert_eq!(app.mode, Mode::Normal);
        }
        // A steer attempt of a listed provider: its own run shape.
        record(&mut app, PROVENANCE, |r| {
            r.seeded_from = Some("a-000000000000".into());
            r.steer_note = Some("- use iter()".into());
        });
        key(&mut app, 'r');
        let model = app.shown_attempt().unwrap().record.model.clone();
        assert_eq!(
            dialog_argv(&app),
            [
                HARNESS,
                "--json",
                "migrate",
                "u-lib",
                &format!("--target={root}"),
                "--no-promote",
                "--retry",
                "--provider=external",
                &format!("--model={model}"),
                "--from=a-000000000000",
                "--steer=- use iter()",
            ]
        );
        // The record changes under the open dialog: refused at confirm.
        let ledger = Ledger::new(&app.config.target);
        let dir = attempts::attempt_dir(&ledger, "u-lib", PROVENANCE);
        let mut rec = AttemptRecord::load(&dir).unwrap();
        rec.steer_note = None;
        rec.store(&dir).unwrap();
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(said(&app).contains("half"), "{}", said(&app));
        // A provider not on the list: greyed, naming the flag.
        record(&mut app, PROVENANCE, |r| {
            r.steer_note = Some("- use iter()".into());
            r.provider = "anthropic-live".into();
            r.provider_kind = "anthropic".into();
        });
        let it = retry(&app).unwrap();
        assert!(it
            .greyed
            .unwrap()
            .contains("start with `--provider anthropic-live`"));
        // An unseeded attempt of a listed live provider is a human's retry.
        app.config.providers.push("anthropic-live".into());
        record(&mut app, PROVENANCE, |r| {
            r.seeded_from = None;
            r.steer_note = None;
        });
        key(&mut app, 'r');
        assert!(dialog_argv(&app).contains(&"--provider=anthropic-live".to_string()));
    }

    /// §R4 CS-1/CS-13 (CE-14): Retry of an attempt a chat asked for — an
    /// `external` one is the chat's (greyed, in the menu and at `r`); a live
    /// one keeps its label on its run shape (without it the CLI would derive
    /// another attempt's id); its tags say "asked in chat".
    #[test]
    fn retry_of_a_chat_attempt_is_the_chats_or_keeps_its_label() {
        let mut app = app("retrychat");
        attempt(&mut app, PROVENANCE);
        let retry = |app: &App| {
            app.menu_items()
                .into_iter()
                .find(|i| i.action == Action::Act(Act::Retry))
        };
        record(&mut app, PROVENANCE, |r| {
            r.provider = "external".into();
            r.provider_kind = "external".into();
            r.seeded_from = Some("a-000000000000".into());
            r.steer_note = Some("- use iter()".into());
            r.requester = Some("chat".into());
            r.schema_version = attempts::ATTEMPT_SCHEMA_VERSION_LABELLED;
        });
        let it = retry(&app).expect("offered, greyed");
        assert!(
            it.greyed.as_deref().unwrap().contains("ask the chat"),
            "{it:?}"
        );
        key(&mut app, 'r');
        assert_eq!(app.mode, Mode::Normal, "nothing armed");
        let tags = attempt_tags(app.unit_view().unwrap(), app.shown_attempt().unwrap());
        assert!(tags.iter().any(|t| t == "asked in chat"), "{tags:?}");
        // Unseeded and asked in chat: not blind, still the chat's — as a
        // steer attempt (harness-mcp retries only steer attempts).
        record(&mut app, PROVENANCE, |r| {
            r.seeded_from = None;
            r.steer_note = None;
        });
        assert!(retry(&app)
            .expect("offered, greyed")
            .greyed
            .unwrap()
            .contains("ask the chat for a try changed with a note from it"));
        // A live provider's: its own run shape, label included.
        app.config.providers.push("anthropic-live".into());
        record(&mut app, PROVENANCE, |r| {
            r.provider = "anthropic-live".into();
            r.provider_kind = "anthropic".into();
        });
        key(&mut app, 'r');
        let argv = dialog_argv(&app);
        assert_eq!(
            argv.last().map(String::as_str),
            Some("--requester=chat"),
            "{argv:?}"
        );
        assert!(argv.contains(&"--retry".to_string()));
    }

    /// CHK-1: Modify passes the first listed provider; its dialog names the
    /// provider and the target's model in words; the note is remembered per
    /// attempt, whatever happens to the dialog.
    #[test]
    fn modify_passes_the_listed_provider_and_remembers_the_note() {
        let mut app = app("modprov");
        app.config.providers = vec!["local".into(), "external".into()];
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'm');
        app.on_paste("tighten the loop");
        code(&mut app, KeyCode::Enter);
        let argv = dialog_argv(&app);
        assert_eq!(
            argv.iter()
                .filter(|a| a.starts_with("--provider"))
                .collect::<Vec<_>>(),
            ["--provider=local"]
        );
        let Mode::Dialog(c) = &app.mode else {
            unreachable!()
        };
        assert!(
            c.body.iter().any(|l| l.contains("provider local")),
            "{:?}",
            c.body
        );
        // The model's routing is said on the act's card (`i`, §9.5).
        let (_, card) = app.act_card(c);
        assert!(
            card.iter().any(|l| l.contains("migrate routing")),
            "{card:?}"
        );
        code(&mut app, KeyCode::Esc);
        key(&mut app, 'm');
        assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "tighten the loop"));
        code(&mut app, KeyCode::Esc);
        key(&mut app, 'm');
        assert!(matches!(&app.mode, Mode::Note { input, .. } if input == "tighten the loop"));
    }

    /// §4.3, §6.3: Re-check runs only on code the harness knows, unchanged
    /// since the cockpit showed it — checked again at confirm.
    #[test]
    fn recheck_needs_known_code_unchanged_since_shown() {
        let mut app = app("recheck");
        app.select(Selection::Unit("u-lib".into()));
        let recheck = |app: &App| {
            app.menu_items()
                .into_iter()
                .find(|i| i.action == Action::Act(Act::Verify))
                .unwrap()
        };
        assert_eq!(recheck(&app).greyed, None);
        app.open_menu();
        let Mode::Menu(m) = &app.mode else { panic!() };
        let i = m
            .items
            .iter()
            .position(|i| i.action == Action::Act(Act::Verify))
            .unwrap();
        for _ in 0..i {
            code(&mut app, KeyCode::Down);
        }
        if let Mode::Menu(m) = &mut app.mode {
            m.focus = i;
        }
        code(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.notice);
        // The crate changes on disk after it was shown: refused at confirm.
        let logic = app.snapshot.units[0]
            .crate_dir
            .clone()
            .unwrap()
            .join("src/logic.rs");
        let text = std::fs::read_to_string(&logic).unwrap();
        std::fs::write(&logic, format!("{text}\n// later\n")).unwrap();
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(
            said(&app).contains("changed on disk since the cockpit showed it"),
            "{}",
            said(&app)
        );
        // Re-read: now it is unknown code — greyed with the reason.
        assert!(app.reload(true));
        let it = recheck(&app);
        assert!(it
            .greyed
            .unwrap()
            .contains("differs from every recorded try"));
        // Put back: known again.
        std::fs::write(&logic, text).unwrap();
        assert!(app.reload(true));
        assert_eq!(recheck(&app).greyed, None);
    }

    /// The idle quit dialog names every kind of draft the way out names —
    /// the workloads draft too (PERF-DESIGN §3.1: the features Edit flow,
    /// generalised).
    #[test]
    fn the_idle_quit_dialog_names_every_kind_of_draft() {
        let mut app = app("quit-drafts");
        app.open_dialog(Purpose::Quit);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert_eq!(c.dialog.kind, crate::dialog::Kind::QuitIdle);
        assert_eq!(
            c.body,
            [
                "Nothing is running. Hand edits not recorded and drafts not saved (features, \
              workloads, build configuration) are named on the way out."
            ]
        );
    }

    /// CHK-7: a live holder of the writer lock greys every spawning item,
    /// read when the menu opens; and it refuses at confirm.
    #[test]
    fn a_live_holder_greys_the_acts_and_refuses_at_confirm() {
        let mut app = app("busy");
        let lock = Ledger::new(&app.config.target).lock_path();
        let holder = format!(
            "{{\"pid\":{},\"command\":\"verify u-lib\",\"started\":\"2026-09-25T00:00:00Z\"}}\n",
            std::process::id()
        );
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        assert!(matches!(app.mode, Mode::Dialog(_)));
        std::fs::write(&lock, &holder).unwrap();
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(
            said(&app).contains("busy: re-checking u-lib — wait for it to finish")
                && !said(&app).contains('`')
                && !said(&app).contains("verify"),
            "{}",
            said(&app)
        );
        app.open_menu();
        let Mode::Menu(m) = &app.mode else { panic!() };
        let accept = m
            .items
            .iter()
            .find(|i| i.action == Action::Act(Act::Accept))
            .unwrap();
        assert_eq!(
            accept.greyed.as_deref(),
            Some("busy: re-checking u-lib — wait for it to finish")
        );
        std::fs::remove_file(&lock).unwrap();
        code(&mut app, KeyCode::Esc);
        app.open_menu();
        let Mode::Menu(m) = &app.mode else { panic!() };
        let accept = m
            .items
            .iter()
            .find(|i| i.action == Action::Act(Act::Accept))
            .unwrap();
        assert_eq!(accept.greyed, None, "re-read when the menu opens");
    }

    fn in_progress_attempt(app: &App, id: &str) {
        let ledger = Ledger::new(&app.config.target);
        let seed = &app.snapshot.units[0].attempt(PROVENANCE).unwrap().record;
        let record = AttemptRecord {
            id: id.into(),
            outcome: "in-progress".into(),
            turns: vec![],
            candidate_digest: String::new(),
            promoted: false,
            seeded_from: Some(PROVENANCE.into()),
            steer_note: Some("- a note".into()),
            ..seed.clone()
        };
        let dir = attempts::attempt_dir(&ledger, "u-lib", id);
        std::fs::create_dir_all(&dir).unwrap();
        record.store(&dir).unwrap();
    }

    fn pending(argv: Vec<OsString>, act: Act) -> Pending {
        Pending {
            stdin: None,
            accept: None,
            act,
            argv,
            label: act.label().into(),
            unit: Some("u-lib".into()),
            attempt: None,
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        }
    }

    /// §4 Resume: the watcher only marks "response present" (it never
    /// spawns); Resume re-spawns the STORED argv of this cockpit's hand-off;
    /// it stays available after a failed resume; a finished attempt ends it.
    #[test]
    fn resume_is_gated_on_state_and_survives_a_failed_resume() {
        let mut app = app("resume");
        let awaited = "a-000000000abc";
        in_progress_attempt(&app, awaited);
        app.reload(true);
        let response = app.config.target.join("response.json");
        let argv: Vec<OsString> = [
            HARNESS,
            "--json",
            "migrate",
            "u-lib",
            "--no-promote",
            "--steer=x",
        ]
        .map(OsString::from)
        .to_vec();
        app.on_spawned(&pending(argv.clone(), Act::Modify));
        app.on_child_msg(ChildMsg::event(Event::Awaiting {
            attempt: Some(awaited.into()),
            path: response.display().to_string(),
            resume: "harness migrate u-lib …".into(),
            args: None,
            request_key: None,
        }));
        assert!(app
            .run
            .as_ref()
            .unwrap()
            .narrator
            .step()
            .starts_with("Paused: waiting"));
        app.on_child_exit(ExitStatus::from_raw(1 << 8));
        app.load_now();
        assert_eq!(app.awaiting.len(), 1);
        // A pause, never a failure: the status line and the details say
        // whose answer and where.
        let waits = format!("waiting for your answer: {}", response.display());
        let last = app.last.clone().unwrap_or_default();
        assert!(
            last.contains(&waits)
                && last.contains("then choose Resume")
                && !last.contains("failed"),
            "{last}"
        );
        assert!(app.last_waiting);
        let exit = app
            .run
            .as_ref()
            .and_then(|r| r.exit.clone())
            .unwrap_or_default();
        assert!(exit.starts_with(&format!("paused: {waits}")), "{exit}");
        attempt(&mut app, awaited);
        assert_eq!(
            app.node_label(&app.selection.clone()).1,
            "waiting for your answer from a-13c9, with a note"
        );
        // No response yet, then a torn one: not resumable; the tick spawns
        // nothing either way.
        let resume = |app: &App| {
            app.menu_items()
                .into_iter()
                .find(|i| i.action == Action::Act(Act::Resume))
                .unwrap()
        };
        assert!(resume(&app).greyed.unwrap().contains("no response yet"));
        std::fs::write(&response, "{\"text\": ").unwrap();
        app.tick();
        app.load_now();
        assert!(!app.awaiting[0].response_present);
        // A symlink to a good response: refused, as the CLI refuses it
        // (§R5 F3).
        let elsewhere = response.with_extension("elsewhere");
        std::fs::write(&elsewhere, "{\"text\": \"x\"}").unwrap();
        std::fs::remove_file(&response).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &response).unwrap();
        app.tick();
        app.load_now();
        assert!(!app.awaiting[0].response_present);
        std::fs::remove_file(&response).unwrap();
        std::fs::write(&response, "{\"text\": \"x\"}").unwrap();
        app.tick();
        app.load_now();
        assert!(app.awaiting[0].response_present);
        assert_eq!(app.mode, Mode::Normal, "the watcher never spawns or asks");
        key(&mut app, 'R');
        arm(&mut app);
        let Command::Spawn(p) = key(&mut app, 'y') else {
            panic!("R must ask, then spawn: {:?}", app.notice);
        };
        assert_eq!(p.argv, argv);
        assert_eq!(p.expect_attempt.as_deref(), Some(awaited));
        // The resumed run fails without a new hand-off: Resume stays.
        app.on_spawned(&p);
        app.on_child_msg(ChildMsg::event(Event::TurnStart {
            unit: "u-lib".into(),
            attempt: "a-ffffffffffff".into(),
            index: 1,
            kind: "repair".into(),
        }));
        assert!(app
            .run
            .as_ref()
            .unwrap()
            .lines
            .iter()
            .any(|l| l.text.contains("not the awaited")));
        app.on_child_exit(ExitStatus::from_raw(1 << 8));
        app.load_now();
        key(&mut app, 'R');
        assert!(matches!(app.mode, Mode::Dialog(_)), "{:?}", app.notice);
        code(&mut app, KeyCode::Esc);
        // The attempt finished (another answerer resumed it): gone.
        let ledger = Ledger::new(&app.config.target);
        let dir = attempts::attempt_dir(&ledger, "u-lib", awaited);
        let mut rec = AttemptRecord::load(&dir).unwrap();
        rec.outcome = "red".into();
        rec.store(&dir).unwrap();
        app.tick();
        app.load_now();
        assert!(app.awaiting.is_empty());
    }

    /// §4: the ledger is re-read after the command is REAPED — never on its
    /// `result` event — and on the loader, not the UI thread.
    #[test]
    fn the_ledger_is_reread_after_reaping_not_on_result() {
        let mut app = app("reap");
        let late = "a-0000000000ff";
        let p = pending(vec![OsString::from(HARNESS)], Act::Retry);
        app.on_spawned(&p);
        in_progress_attempt(&app, late);
        app.on_child_msg(ChildMsg::event(Event::Result {
            exit: 130,
            signal: Some("SIGINT".into()),
        }));
        assert!(
            app.snapshot.units[0].attempt(late).is_none(),
            "re-read on `result`"
        );
        app.on_child_exit(ExitStatus::from_raw(2));
        assert!(
            app.snapshot.units[0].attempt(late).is_none(),
            "read on the UI thread"
        );
        assert_eq!(app.load_request, Some(LoadWhy::Reaped));
        app.load_now();
        assert!(app.snapshot.units[0].attempt(late).is_some());
        assert_eq!(
            app.run.as_ref().unwrap().exit.as_deref(),
            Some("interrupted (SIGINT)")
        );
        assert!(
            app.last.as_deref().unwrap().contains("Stopped (SIGINT)"),
            "{:?}",
            app.last
        );
        app.on_spawned(&p);
        app.on_child_exit(ExitStatus::from_raw(3 << 8));
        assert_eq!(
            app.run.as_ref().unwrap().exit.as_deref(),
            Some("exited without result (exit 3)")
        );
    }

    /// A mapped tool (docs/PROJECT-MAP-DESIGN.md §3.7): every act carries
    /// `--tool=<id>` right after `--target=`, and the cockpit's ledger paths
    /// are the tool's.
    #[test]
    fn a_tools_acts_carry_its_id_after_the_target() {
        let mut app = app("tool-argv");
        let root = app.config.target.display().to_string();
        app.config.tool = Some("t-lib".into());
        let p = app.act_argv(Act::Scan, None, None, None).unwrap();
        assert_eq!(
            strs(&p.argv),
            [
                HARNESS,
                "--json",
                "scan",
                &format!("--target={root}"),
                "--tool=t-lib"
            ]
        );
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        let argv = strs(&p.argv);
        let at = argv
            .iter()
            .position(|a| a.starts_with("--target="))
            .unwrap();
        assert_eq!(argv[at + 1], "--tool=t-lib", "{argv:?}");
        assert_eq!(
            app.config.ledger().dir(),
            app.config.target.join("migration/tools/t-lib")
        );
        assert_eq!(
            app.config.config_file(),
            app.config.target.join("migration/tools/t-lib/harness.toml")
        );
    }

    /// §6.1: a `locked` refusal offers Try again (`t`), which opens the same
    /// dialog with the same argv; a failed start does too.
    #[test]
    fn a_locked_refusal_offers_try_again() {
        let mut app = app("tryagain");
        let p = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.on_spawned(&p);
        app.on_child_msg(ChildMsg::event(Event::Error {
            kind: harness_core::error::ERROR_KIND_LOCKED.into(),
            message: "ledger is locked".into(),
            holder: Some(crate::events::Holder {
                pid: Some(1),
                command: "verify u-lib".into(),
                started: String::new(),
            }),
        }));
        app.on_child_exit(ExitStatus::from_raw(1 << 8));
        assert!(app
            .last
            .as_deref()
            .unwrap()
            .starts_with("Scan the project — Refused"));
        key(&mut app, 't');
        assert_eq!(dialog_argv(&app), strs(&p.argv));
        code(&mut app, KeyCode::Esc);
        app.try_again = None;
        app.on_spawn_failed(p.clone(), "no such file");
        key(&mut app, 't');
        assert_eq!(dialog_argv(&app), strs(&p.argv));
    }

    /// §2.2, §8: the tree moves by rows, folds and opens, goes to the parent
    /// and into the View; a jump pushes the back stack; J/K move by unit.
    #[test]
    fn navigation_moves_folds_jumps_and_goes_back() {
        let mut app = app("nav");
        assert_eq!(app.selection, Selection::Project);
        // The sections first: Units, its unit, Features, Speed; then the
        // source folder, folded (the project has units).
        let order: Vec<Selection> = app
            .rows
            .iter()
            .filter_map(|r| r.selection().cloned())
            .collect();
        assert_eq!(
            order,
            [
                Selection::Project,
                Selection::Units,
                Selection::Unit("u-lib".into()),
                Selection::Features,
                Selection::Speed,
                Selection::Inputs,
                Selection::RustProgram,
                Selection::Dir("test_case".into()),
            ]
        );
        code(&mut app, KeyCode::Down);
        assert_eq!(app.selection, Selection::Units);
        code(&mut app, KeyCode::End);
        assert_eq!(app.selection, Selection::Dir("test_case".into()));
        assert!(!app.expansion.is_open(&Selection::Dir("test_case".into())));
        // → opens a folded node, ← folds it, ← again goes to the parent.
        code(&mut app, KeyCode::Right);
        assert!(app.expansion.is_open(&Selection::Dir("test_case".into())));
        code(&mut app, KeyCode::Left);
        assert!(!app.expansion.is_open(&Selection::Dir("test_case".into())));
        code(&mut app, KeyCode::Left);
        assert_eq!(app.selection, Selection::Project);
        code(&mut app, KeyCode::End);
        code(&mut app, KeyCode::Right);
        assert!(app.expansion.is_open(&Selection::Dir("test_case".into())));
        // Down to lib.c, → opens it (its functions), → again into the View.
        while app.selection != Selection::File(LIB_C.into()) {
            code(&mut app, KeyCode::Down);
        }
        code(&mut app, KeyCode::Right);
        assert!(app.rows.iter().any(|r| r.selection()
            == Some(&Selection::Function(
                LIB_C.into(),
                "read_scalefactors".into()
            ))));
        code(&mut app, KeyCode::Right);
        assert_eq!(app.focus, Focus::View);
        // ← at column 0 returns to Files.
        code(&mut app, KeyCode::Left);
        assert_eq!(app.focus, Focus::Files);
        // A jump from the menu: Open unit, then Esc goes back.
        app.open_menu();
        let Mode::Menu(m) = &app.mode else { panic!() };
        let i = m
            .items
            .iter()
            .position(|i| matches!(i.action, Action::OpenUnit(_)))
            .unwrap();
        if let Mode::Menu(m) = &mut app.mode {
            m.focus = i;
        }
        code(&mut app, KeyCode::Enter);
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        code(&mut app, KeyCode::Esc);
        assert_eq!(app.selection, Selection::File(LIB_C.into()));
        // J/K stay within the units.
        key(&mut app, 'J');
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        key(&mut app, 'K');
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
        // Help, and the details.
        key(&mut app, '?');
        assert_eq!(app.mode, Mode::Help { scroll: 0 });
        key(&mut app, 'j');
        assert_eq!(app.mode, Mode::Help { scroll: 1 });
        key(&mut app, 'z');
        assert_eq!(app.mode, Mode::Normal);
        key(&mut app, 'c');
        assert!(matches!(app.mode, Mode::Details { .. }));
        key(&mut app, 'c');
        assert_eq!(app.mode, Mode::Normal);
    }

    /// A reload keeps the selection by key; a vanished node gives way to its
    /// parent.
    #[test]
    fn a_reload_keeps_the_selection_or_moves_to_the_parent() {
        let mut app = app("keepsel");
        attempt(&mut app, PROVENANCE);
        in_progress_attempt(&app, "a-000000000001");
        assert!(app.reload(false));
        assert_eq!(
            app.selection,
            Selection::Attempt("u-lib".into(), PROVENANCE.into())
        );
        let ledger = Ledger::new(&app.config.target);
        std::fs::remove_dir_all(attempts::attempt_dir(&ledger, "u-lib", PROVENANCE)).unwrap();
        assert!(app.reload(false));
        assert_eq!(app.selection, Selection::Unit("u-lib".into()));
    }

    /// Review STATE-2, ENG-3, §13 Freshness: the pairs follow what they show
    /// — an attempt's new candidate on the tick, an outside Rust edit to the
    /// unit crate, and an outside C edit shows the stale label.
    #[test]
    fn the_view_follows_outside_edits() {
        let mut app = app("fresh");
        app.select(Selection::Unit("u-lib".into()));
        let crate_dir = app.snapshot.units[0].crate_dir.clone().unwrap();
        let ffi = crate_dir.join("src/ffi.rs");
        let text = std::fs::read_to_string(&ffi).unwrap();
        std::fs::write(
            &ffi,
            text.replacen(
                "fn read_scalefactors(",
                "fn read_scalefactors( // outside",
                1,
            ),
        )
        .unwrap();
        app.running = true;
        app.tick();
        app.load_now();
        let has = |app: &App, needle: &str| {
            app.pairs.iter().any(|p| {
                p.rust.iter().chain(&p.c).any(|l| match l {
                    CodeLine::Code { pieces, .. } => pieces.iter().any(|(_, t)| t.contains(needle)),
                    CodeLine::Note(t) | CodeLine::Link(t) => t.contains(needle),
                })
            })
        };
        assert!(
            has(&app, "// outside"),
            "an outside Rust edit shows the new code"
        );
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("/* moved */\n{c}")).unwrap();
        app.tick();
        app.load_now();
        assert!(
            has(&app, "the scan predates test_case/src/lib.c"),
            "an outside C edit shows the stale label"
        );
        // The shown attempt's candidate changes on disk (a judged turn).
        attempt(&mut app, PROVENANCE);
        let ledger = Ledger::new(&app.config.target);
        let dir = attempts::attempt_dir(&ledger, "u-lib", PROVENANCE);
        let cand = dir.join("candidate/src/ffi.rs");
        let t = std::fs::read_to_string(&cand).unwrap();
        std::fs::write(
            &cand,
            t.replacen(
                "fn read_scalefactors(",
                "fn read_scalefactors( // judged",
                1,
            ),
        )
        .unwrap();
        let mut rec = AttemptRecord::load(&dir).unwrap();
        rec.candidate_digest = "blake3:changed".into();
        rec.store(&dir).unwrap();
        app.tick();
        app.load_now();
        assert!(has(&app, "// judged"));
    }

    /// §3: a file no unit owns shows its C source; an owned file its pairs
    /// and its internal functions; a public function one pair; an internal
    /// function its file's C.
    #[test]
    fn the_view_shows_the_selection() {
        let mut app = app("viewsel");
        app.select(Selection::File(LIB_C.into()));
        assert_eq!(app.pairs.len(), 1);
        assert!(app.source.is_none());
        app.select(Selection::File("test_case/include/lib.h".into()));
        assert!(app.pairs.is_empty());
        let src = app.source.as_ref().unwrap();
        assert!(!src.lines.is_empty());
        app.select(Selection::Function(
            LIB_C.into(),
            "read_scalefactors".into(),
        ));
        assert_eq!(app.pairs.len(), 1);
        app.select(Selection::Function(
            LIB_C.into(),
            "test_case/src/lib.c::get_bits".into(),
        ));
        assert!(app.source.is_some());
        app.select(Selection::Attempt("u-lib".into(), RED.into()));
        assert_eq!(app.pairs.len(), 1);
        assert!(
            app.pairs_digest.is_none(),
            "a try's crate is not the piece crate"
        );
    }

    /// The card says who wrote a piece's Rust only as its try's record
    /// says it: the model it names, or nothing ("written by a model in the
    /// chat" was said of every chat try, the cold walk of 2026-12-15).
    #[test]
    fn who_wrote_the_rust_is_what_the_record_says() {
        let mut app = app("who-wrote");
        let u = &mut app.snapshot.units[0];
        u.provenance = ProvenanceView::Chat(PROVENANCE.into());
        let short = short_id(PROVENANCE);
        let a = u
            .attempts
            .iter_mut()
            .find(|a| a.record.id == PROVENANCE)
            .expect("the fixture's try");
        a.record.model = "claude-opus-5-5".into();
        assert_eq!(
            provenance_words(&app.snapshot.units[0]),
            format!("from try {short}, written by claude-opus-5-5")
        );
        let id = app.snapshot.units[0].unit.id.clone();
        let card = crate::explain::explain(&app, &Selection::Unit(id.clone())).card;
        assert!(
            card.iter()
                .any(|l| l.contains(&format!("from try {short}, written by claude-opus-5-5"))),
            "{card:#?}"
        );
        assert!(!card.join(" ").contains("a model in the chat"), "{card:#?}");
        // No model recorded: the try alone.
        let a = app.snapshot.units[0]
            .attempts
            .iter_mut()
            .find(|a| a.record.id == PROVENANCE)
            .unwrap();
        a.record.model = String::new();
        assert_eq!(
            provenance_words(&app.snapshot.units[0]),
            format!("from try {short}")
        );
    }

    /// §3 Next step: stated as a fact, first match wins; never model work.
    #[test]
    fn the_next_step_is_a_fact() {
        let mut app = app("next");
        // Every unit in Rust and green (this case has no program's start,
        // so nothing to write): the tool is done; Features and Speed are
        // extras, never the step (the cold walk of 2026-12-15).
        let all_green = app.next_step().unwrap();
        assert_eq!(
            all_green.text,
            "Done as far as this version goes — every piece is in Rust"
        );
        let speed = app.speed.group.clone();
        app.speed.group = crate::speed::Group::NotYetRun;
        assert_eq!(app.next_step().unwrap().text, all_green.text);
        app.speed.group = speed;
        assert_eq!(all_green.action, None);
        assert_eq!(all_green.at, None);
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        app.reload(true);
        let next = app.next_step().unwrap();
        assert_eq!(
            next.text,
            "1 file changed since the scan — Scan the project again"
        );
        assert_eq!(next.action, Some(Action::Act(Act::Scan)));
        std::fs::remove_file(app.config.target.join("migration/plan.toml")).unwrap();
        std::fs::write(&lib, c).unwrap();
        app.reload(true);
        assert_eq!(
            app.next_step().unwrap().action,
            Some(Action::Act(Act::Plan))
        );
        std::fs::remove_file(app.config.target.join("migration/facts.jsonl")).unwrap();
        app.reload(true);
        assert_eq!(
            app.next_step().unwrap().action,
            Some(Action::Act(Act::Scan))
        );
        // The project menu opens with it first, focused, with its reason.
        app.open_menu();
        let Mode::Menu(m) = &app.mode else { panic!() };
        assert_eq!(m.focus, 0);
        assert_eq!(m.items[0].action, Action::Act(Act::Scan));
        assert_eq!(m.reason.as_deref(), Some("Nothing is scanned yet"));
    }

    /// §4 `e`, §R2 5: after a changed edit the optional note is asked for,
    /// and travels attached; Keep for later keeps the edit (E offers it
    /// again, with its note); only an armed Discard removes it.
    #[test]
    fn a_staged_hand_edit_asks_for_its_note_then_its_dialog() {
        let mut app = app("handedit");
        let root = app.config.target.display().to_string();
        let (stage, tmp) = (PathBuf::from("/tmp/h/stage"), PathBuf::from("/tmp/h"));
        app.edit_staged("u-lib".into(), stage.clone(), tmp.clone());
        app.on_paste("-by hand");
        code(&mut app, KeyCode::Enter);
        assert_eq!(
            dialog_argv(&app),
            [
                HARNESS,
                "--json",
                "override",
                "u-lib",
                "/tmp/h/stage",
                &format!("--target={root}"),
                "--note=-by hand"
            ]
        );
        let Mode::Dialog(c) = &app.mode else {
            unreachable!()
        };
        assert_eq!(c.dialog.kind, crate::dialog::Kind::Override);
        assert_eq!(c.dialog.buttons[0].label, "Keep for later");
        // Keep for later (Esc): kept, with its note.
        assert_eq!(code(&mut app, KeyCode::Esc), Command::None);
        assert_eq!(app.kept_paths(), [tmp.join("edit")]);
        key(&mut app, 'E');
        assert!(
            matches!(&app.mode, Mode::EditNote { input, .. } if input == "-by hand"),
            "{:?}",
            app.mode
        );
        assert_eq!(code(&mut app, KeyCode::Esc), Command::None);
        assert_eq!(app.kept_edits.len(), 1, "Esc keeps it too");
        // The project menu offers the kept edit and its discard.
        app.select(Selection::Project);
        let items = app.menu_items();
        assert!(items.iter().any(|i| i.action == Action::ContinueKept));
        let discard = items
            .iter()
            .find(|i| i.action == Action::DiscardKept)
            .unwrap()
            .clone();
        app.open_menu();
        if let Mode::Menu(m) = &mut app.mode {
            m.focus = m.items.iter().position(|i| *i == discard).unwrap();
        }
        code(&mut app, KeyCode::Enter);
        let Mode::Dialog(c) = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert_eq!(c.dialog.focus, 0, "focused on Keep");
        // D discards — only once armed.
        assert_eq!(key(&mut app, 'D'), Command::None);
        assert!(matches!(app.mode, Mode::Dialog(_)));
        arm(&mut app);
        assert_eq!(key(&mut app, 'D'), Command::Cleanup(tmp.clone()));
        assert!(app.kept_edits.is_empty());
        key(&mut app, 'E');
        assert!(said(&app).contains("no kept hand edit"), "{}", said(&app));
        // The crate must be in the executor layout for `e` at all.
        attempt(&mut app, PROVENANCE);
        assert!(matches!(key(&mut app, 'e'), Command::Edit { .. }));
    }

    /// Review ACTS-2 / STATE-3 / PROC-1: an override that recorded nothing
    /// keeps the edit, E offers it again; only a recorded one frees its dir.
    #[test]
    fn an_unrecorded_override_keeps_the_edit_and_reoffers_it() {
        let mut app = app("keepedit");
        let tmp = PathBuf::from("/tmp/k");
        app.edit_staged("u-lib".into(), tmp.join("stage"), tmp.clone());
        code(&mut app, KeyCode::Enter);
        arm(&mut app);
        let Command::Spawn(p) = key(&mut app, 'y') else {
            panic!("y must spawn: {:?}", app.notice);
        };
        let argv = p.argv.clone();
        app.on_spawned(&p);
        app.on_child_msg(ChildMsg::event(Event::Error {
            kind: harness_core::error::ERROR_KIND_LOCKED.into(),
            message: "ledger is locked".into(),
            holder: None,
        }));
        assert_eq!(
            app.on_child_exit(ExitStatus::from_raw(1 << 8)),
            None,
            "kept"
        );
        assert_eq!(app.kept_paths(), [tmp.join("edit")]);
        key(&mut app, 'E');
        code(&mut app, KeyCode::Enter);
        assert_eq!(dialog_argv(&app), strs(&argv));
        arm(&mut app);
        let Command::Spawn(p) = key(&mut app, 'y') else {
            panic!("y must spawn");
        };
        app.on_spawn_failed(p.clone(), "no such file");
        assert_eq!(app.kept_edits.len(), 1);
        app.on_spawned(&p);
        app.on_child_msg(ChildMsg::event(Event::Attempt {
            unit: "u-lib".into(),
            id: "a-000000000abc".into(),
            outcome: "red".into(),
            provider: "human".into(),
            model: "-".into(),
            promoted: false,
            promotion: "not promoted: override never promotes".into(),
        }));
        assert_eq!(app.on_child_exit(ExitStatus::from_raw(10 << 8)), Some(tmp));
        assert!(app.kept_edits.is_empty());
    }

    /// Review ACTS-2: notes the CLI refuses are refused at the prompt; a
    /// paste that does not fit says so; a paste never answers a dialog.
    #[test]
    fn notes_and_pastes() {
        assert!(note_problem("[TASK]", 400).is_some());
        assert!(note_problem("fine [not a header]", 400).is_none());
        assert!(note_problem(&"x".repeat(401), 400).is_some());
        let mut app = app("notes");
        app.edit_staged(
            "u-lib".into(),
            PathBuf::from("/tmp/n/stage"),
            PathBuf::from("/tmp/n"),
        );
        app.on_paste("[GUIDANCE]");
        code(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::EditNote { .. }), "{:?}", app.mode);
        assert!(said(&app).contains("section header"));
        code(&mut app, KeyCode::Esc);
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'm');
        app.on_paste(&"x".repeat(MAX_NOTE_BYTES + 10));
        assert!(said(&app).contains("10 bytes dropped"));
        code(&mut app, KeyCode::Esc);
        key(&mut app, 'a');
        app.on_paste("y\ny");
        assert!(matches!(app.mode, Mode::Dialog(_)));
        assert!(said(&app).contains("paste ignored"));
    }

    /// Review ACTS-3: every outstanding hand-off is tracked; Resume resumes
    /// the selected attempt's.
    #[test]
    fn several_hand_offs_are_tracked() {
        let mut app = app("handoffs");
        let (a, b) = ("a-00000000000a", "a-00000000000b");
        in_progress_attempt(&app, a);
        in_progress_attempt(&app, b);
        app.reload(true);
        for (id, n) in [(a, 1), (b, 2)] {
            let path = app.config.target.join(format!("r{n}.json"));
            std::fs::write(&path, "{}").unwrap();
            app.on_spawned(&pending(
                vec![
                    OsString::from(format!("run-{n}")),
                    OsString::from("--steer=x"),
                ],
                Act::Modify,
            ));
            app.on_child_msg(ChildMsg::event(Event::Awaiting {
                attempt: Some(id.into()),
                path: path.display().to_string(),
                resume: String::new(),
                args: None,
                request_key: None,
            }));
            app.on_child_exit(ExitStatus::from_raw(1 << 8));
            app.load_now();
        }
        assert_eq!(app.awaiting.len(), 2);
        attempt(&mut app, a);
        key(&mut app, 'R');
        assert_eq!(dialog_argv(&app), ["run-1", "--steer=x"]);
        code(&mut app, KeyCode::Esc);
        attempt(&mut app, b);
        key(&mut app, 'R');
        assert_eq!(dialog_argv(&app), ["run-2", "--steer=x"]);
    }

    /// §6.2: a plan run leaves one summary line until the next command.
    #[test]
    fn a_plan_run_leaves_its_summary() {
        let mut app = app("plansum");
        let p = app.act_argv(Act::Plan, None, None, None).unwrap();
        app.on_spawned(&p);
        for text in [
            "plan: u-lib: re-approved",
            "plan: execution order: u-lib",
            "plan: next, write the first unit's differential driver: `harness gen-driver u-lib`",
        ] {
            app.on_child_msg(ChildMsg::event(Event::Message { text: text.into() }));
        }
        app.on_child_exit(ExitStatus::from_raw(0));
        app.load_now();
        // One plain sentence, no command and no file of ours (the cold walk
        // on cJSON, 2026-12-14): the details are the way to look.
        assert_eq!(
            app.plan_notice.as_deref(),
            Some("The plan has 1 piece now — c shows what changed")
        );
        // In a git checkout, the same words.
        std::fs::create_dir_all(app.config.target.join(".git")).unwrap();
        let p = app.act_argv(Act::Plan, None, None, None).unwrap();
        app.on_spawned(&p);
        app.on_child_msg(ChildMsg::event(Event::Message {
            text: "plan: u-lib: re-approved".into(),
        }));
        app.on_child_exit(ExitStatus::from_raw(0));
        app.load_now();
        assert_eq!(
            app.plan_notice.as_deref(),
            Some("The plan has 1 piece now — c shows what changed")
        );
        // A unit the plan only keeps is none of the pieces it counts.
        let file = app.snapshot.units[0].unit.files[0].clone();
        let plan = app.config.ledger().plan_path();
        let text = std::fs::read_to_string(&plan).unwrap();
        std::fs::write(
            &plan,
            format!(
                "{text}\n[[unit]]\nid = \"u-old\"\nstatus = \"blocked\"\nfiles = [\"{file}\"]\n"
            ),
        )
        .unwrap();
        let p = app.act_argv(Act::Plan, None, None, None).unwrap();
        app.on_spawned(&p);
        app.on_child_msg(ChildMsg::event(Event::Message {
            text: "plan: u-lib: re-approved".into(),
        }));
        app.on_child_exit(ExitStatus::from_raw(0));
        app.load_now();
        assert_eq!(app.snapshot.units.len(), 2);
        assert_eq!(
            app.plan_notice.as_deref(),
            Some("The plan has 1 piece now — c shows what changed")
        );
        app.on_spawned(&app.act_argv(Act::Scan, None, None, None).unwrap());
        assert_eq!(app.plan_notice, None);
    }

    /// The whole-journey check, item 1: the plan's summary yields its row
    /// to the hint line at the first key or mouse move, as `Last:` does —
    /// it never stays on through the stages that follow.
    #[test]
    fn the_plan_summary_yields_to_the_hint_at_the_first_input() {
        let mut app = app("planyield");
        let plan_once = |app: &mut App| {
            let p = app.act_argv(Act::Plan, None, None, None).unwrap();
            app.on_spawned(&p);
            app.on_child_msg(ChildMsg::event(Event::Message {
                text: "plan: u-lib: re-approved".into(),
            }));
            app.on_child_exit(ExitStatus::from_raw(0));
            app.load_now();
            assert!(app.plan_notice.is_some());
        };
        plan_once(&mut app);
        code(&mut app, KeyCode::Down);
        assert_eq!(app.plan_notice, None, "a key");
        plan_once(&mut app);
        let now = Instant::now();
        app.on_mouse(
            MouseEvent {
                kind: MouseEventKind::Moved,
                column: 1,
                row: 1,
                modifiers: KeyModifiers::NONE,
            },
            now,
            Duration::ZERO,
        );
        assert_eq!(app.plan_notice, None, "a mouse move");
        for k in ['g', 'c'] {
            plan_once(&mut app);
            key(&mut app, k);
            assert_eq!(app.plan_notice, None, "{k}");
            app.mode = Mode::Normal;
        }
        plan_once(&mut app);
        code(&mut app, KeyCode::Esc);
        assert_eq!(app.plan_notice, None, "Esc");
    }

    /// §6.3: a failed read keeps the last snapshot and says why once; `g`
    /// always says it; requests fold.
    #[test]
    fn a_failed_read_keeps_the_last_snapshot() {
        let mut app = app("failread");
        let units = app.snapshot.units.len();
        assert!(!app.on_loaded(Err("boom".into()), LoadWhy::Tick));
        assert_eq!(app.snapshot.units.len(), units);
        assert_eq!(said(&app), "unreadable: boom");
        app.notice = None;
        assert!(!app.on_loaded(Err("boom".into()), LoadWhy::Tick));
        assert_eq!(app.notice, None, "said once");
        assert!(!app.on_loaded(Err("boom".into()), LoadWhy::Key));
        assert_eq!(said(&app), "unreadable: boom");
        app.request_load(LoadWhy::Reaped);
        app.request_load(LoadWhy::Tick);
        assert_eq!(app.load_request, Some(LoadWhy::Reaped));
    }

    /// Review STATE-1, STATE-9: the diff covers every file of both sides,
    /// is bounded as a whole, and refuses huge files.
    #[test]
    fn the_diff_is_complete_and_bounded() {
        let base = std::env::temp_dir().join(format!("harness-tui-diff-{}", std::process::id()));
        crate::testutil::register(&base);
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("old"), base.join("new"));
        for d in [&old, &new] {
            std::fs::create_dir_all(d.join("src")).unwrap();
        }
        std::fs::write(old.join("src/ffi.rs"), "a\n").unwrap();
        std::fs::write(new.join("src/ffi.rs"), "// see src/logic.rs\n").unwrap();
        std::fs::write(old.join("src/logic.rs"), "b\n").unwrap();
        std::fs::write(new.join("src/logic.rs"), "c\n").unwrap();
        std::fs::write(new.join("src/extra.rs"), "d\n").unwrap();
        let lines = diff_crates((&old, "a-old"), (&new, "a-new"));
        for f in ["src/ffi.rs", "src/logic.rs", "src/extra.rs"] {
            assert!(
                lines.iter().any(|l| l.starts_with("+++") && l.ends_with(f)),
                "{f} missing: {lines:?}"
            );
        }
        std::fs::write(new.join("src/logic.rs"), vec![b'x'; 2 * 1024 * 1024]).unwrap();
        let lines = diff_crates((&old, "a-old"), (&new, "a-new"));
        assert!(lines.iter().any(|l| l.contains("not diffed")), "{lines:?}");
        for i in 0..3 {
            let body: String = (0..9_000).map(|n| format!("line {n}\n")).collect();
            std::fs::write(old.join(format!("src/f{i}.rs")), &body).unwrap();
            std::fs::write(
                new.join(format!("src/f{i}.rs")),
                body.replace("line", "LINE"),
            )
            .unwrap();
        }
        let lines = diff_crates((&old, "a-old"), (&new, "a-new"));
        assert!(lines.len() <= MAX_DIFF_LINES + 1, "{}", lines.len());
        assert!(lines.last().unwrap().contains("the diff stops here"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// `d` compares an attempt with the provenance attempt.
    #[test]
    fn compare_is_offered_against_the_provenance_attempt() {
        let mut app = app("diff");
        attempt(&mut app, PROVENANCE);
        assert!(
            !app.menu_items().iter().any(|i| i.action == Action::Compare),
            "not with itself"
        );
        attempt(&mut app, SUPERSEDED);
        key(&mut app, 'd');
        let Mode::Diff { title, .. } = &app.mode else {
            panic!("{:?}", app.notice);
        };
        assert!(title.contains(PROVENANCE));
    }

    pub(crate) fn locked(app: &mut App, p: &Pending) {
        app.on_spawned(p);
        app.on_child_msg(ChildMsg::event(Event::Error {
            kind: harness_core::error::ERROR_KIND_LOCKED.into(),
            message: "ledger is locked".into(),
            holder: Some(crate::events::Holder {
                pid: Some(1),
                command: "verify u-lib".into(),
                started: String::new(),
            }),
        }));
        app.on_child_exit(ExitStatus::from_raw(1 << 8));
        app.load_now();
    }

    /// Review USE-2/ENG-1/SAFE-4: Try again offers the WHOLE command again —
    /// a Re-check keeps its unit, runs its gates, names its object.
    #[test]
    fn try_again_offers_the_whole_command() {
        let mut app = app("tryagain2");
        app.select(Selection::Unit("u-lib".into()));
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        locked(&mut app, &p);
        assert!(app
            .last
            .as_deref()
            .unwrap()
            .contains("another command is changing this project"));
        key(&mut app, 't');
        let Mode::Dialog(c) = &app.mode else {
            panic!("{:?}", app.notice)
        };
        assert_eq!(c.title, "Re-check u-lib with the judge?");
        arm(&mut app);
        let Command::Spawn(again) = key(&mut app, 'y') else {
            panic!("refused: {}", said(&app));
        };
        assert_eq!(again.argv, p.argv);
        assert_eq!(again.unit.as_deref(), Some("u-lib"));
    }

    /// Review PROC-1: a read that started before a command was reaped is
    /// dropped when the reaped (or asked-for) read follows; its reasons
    /// carry over; a lone tick applies.
    #[test]
    fn a_read_superseded_by_the_reaped_read_is_dropped() {
        let mut asked = vec![(1, LoadWhy::Tick), (2, LoadWhy::Reaped)];
        assert_eq!(fold_loaded(&mut asked, 1), None);
        assert_eq!(asked, [(2, LoadWhy::Reaped)]);
        assert_eq!(fold_loaded(&mut asked, 2), Some(LoadWhy::Reaped));
        let mut asked = vec![(3, LoadWhy::Key), (4, LoadWhy::Reaped)];
        assert_eq!(fold_loaded(&mut asked, 3), None);
        assert_eq!(asked, [(4, LoadWhy::Key)], "the Key carries over");
        let mut asked = vec![(5, LoadWhy::Tick), (6, LoadWhy::Tick)];
        assert_eq!(
            fold_loaded(&mut asked, 5),
            Some(LoadWhy::Tick),
            "ticks never starve"
        );
        let mut asked = vec![(7, LoadWhy::Tick), (8, LoadWhy::Reaped)];
        assert_eq!(fold_loaded(&mut asked, 8), Some(LoadWhy::Reaped), "folded");
        assert!(asked.is_empty());
    }

    /// Review SAFE-12: a blind hand-off is never tracked for Resume, and a
    /// Resume confirms only for a steer attempt still in progress.
    #[test]
    fn resume_is_only_for_steer_hand_offs_rechecked_at_confirm() {
        let mut app = app("resumeblind");
        let awaited = "a-000000000abd";
        in_progress_attempt(&app, awaited);
        app.reload(true);
        let response = app.config.target.join("response.json");
        std::fs::write(&response, "{\"text\": \"x\"}").unwrap();
        let blind = vec![OsString::from(HARNESS), OsString::from("migrate")];
        let awaiting = |app: &mut App, argv: Vec<OsString>| {
            app.on_spawned(&pending(argv, Act::Retry));
            app.on_child_msg(ChildMsg::event(Event::Awaiting {
                attempt: Some(awaited.into()),
                path: response.display().to_string(),
                resume: String::new(),
                args: None,
                request_key: None,
            }));
            app.on_child_exit(ExitStatus::from_raw(1 << 8));
            app.load_now();
        };
        awaiting(&mut app, blind);
        assert!(
            app.awaiting.is_empty(),
            "a blind hand-off is the audited protocol's"
        );
        let steer = vec![OsString::from(HARNESS), OsString::from("--steer=x")];
        awaiting(&mut app, steer);
        assert_eq!(app.awaiting.len(), 1);
        attempt(&mut app, awaited);
        key(&mut app, 'R');
        assert!(matches!(app.mode, Mode::Dialog(_)), "{}", said(&app));
        // The record loses its seed under the open dialog: refused.
        record(&mut app, awaited, |r| r.seeded_from = None);
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(
            said(&app).contains("not a try changed with a note"),
            "{}",
            said(&app)
        );
    }

    /// Review SAFE-1, SAFE-2: at confirm the plan is read again — a unit
    /// whose plan now names another crate is refused — and the preflight
    /// runs first, so a link planted in the crate is refused, never hashed.
    #[test]
    fn recheck_confirms_on_a_fresh_plan_and_a_preflight() {
        let mut app = app("recheckfresh");
        app.select(Selection::Unit("u-lib".into()));
        let open = |app: &mut App| {
            let p = app
                .act_argv(Act::Verify, Some("u-lib"), None, None)
                .unwrap();
            app.ask(p);
            arm(app);
        };
        open(&mut app);
        let plan = app.config.target.join("migration/plan.toml");
        let text = std::fs::read_to_string(&plan).unwrap();
        std::fs::write(
            &plan,
            text.replace("rust_crate = \"u_lib_rs\"", "rust_crate = \"other_rs\""),
        )
        .unwrap();
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(said(&app).contains("another Rust folder"), "{}", said(&app));
        std::fs::write(&plan, &text).unwrap();
        open(&mut app);
        let src = app.snapshot.units[0].crate_dir.clone().unwrap().join("src");
        std::os::unix::fs::symlink("/dev/zero", src.join("zero.rs")).unwrap();
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(
            said(&app).contains("cannot be read safely"),
            "{}",
            said(&app)
        );
        std::fs::remove_file(src.join("zero.rs")).unwrap();
        open(&mut app);
        assert!(
            matches!(key(&mut app, 'y'), Command::Spawn(_)),
            "{}",
            said(&app)
        );
    }

    /// Review SAFE-3/ENG-8: the digest shown is captured when the dialog
    /// opens; a load behind the open dialog cannot move it.
    #[test]
    fn a_load_behind_the_dialog_never_moves_what_was_shown() {
        let mut app = app("digestpin");
        app.select(Selection::Unit("u-lib".into()));
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        app.ask(p);
        // Another KNOWN crate replaces it (a recorded candidate).
        let unit_crate = app.snapshot.units[0].crate_dir.clone().unwrap();
        let ledger = Ledger::new(&app.config.target);
        let cand = attempts::attempt_dir(&ledger, "u-lib", RED).join("candidate/src/logic.rs");
        std::fs::copy(&cand, unit_crate.join("src/logic.rs")).unwrap();
        let cand_ffi = attempts::attempt_dir(&ledger, "u-lib", RED).join("candidate/src/ffi.rs");
        std::fs::copy(&cand_ffi, unit_crate.join("src/ffi.rs")).unwrap();
        // A tick load lands while the dialog is open.
        app.request_load(LoadWhy::Reaped);
        app.load_now();
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(
            said(&app).contains("changed on disk since the cockpit showed it"),
            "{}",
            said(&app)
        );
    }

    /// Review SAFE-10: a lock file that cannot be read is busy, not free.
    #[test]
    fn an_unreadable_lock_is_busy() {
        let mut app = app("lockdir");
        let lock = Ledger::new(&app.config.target).lock_path();
        let _ = std::fs::remove_file(&lock);
        std::fs::create_dir_all(&lock).unwrap();
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        assert_eq!(app.mode, Mode::Normal);
        assert!(
            said(&app).contains("the writer lock could not be read"),
            "{}",
            said(&app)
        );
    }

    /// Review ENG-3, ENG-6: the Next step skips a blocked unit and knows an
    /// empty plan from none; a missing file counts once.
    #[test]
    fn the_next_step_skips_blocked_units_and_counts_once() {
        let mut app = app("nextstep2");
        let plan = app.config.target.join("migration/plan.toml");
        let text = std::fs::read_to_string(&plan).unwrap();
        std::fs::write(
            &plan,
            text.replace("status = \"verified\"", "status = \"blocked\"")
                .replace("source_hash = \"blake3:fd", "source_hash = \"blake3:00"),
        )
        .unwrap();
        assert!(app.reload(true));
        assert!(!app.snapshot.units[0].report.source_fresh);
        assert_eq!(app.next_step(), None, "a blocked piece is no next step");
        let head = text.split("[[unit]]").next().unwrap().to_string();
        std::fs::write(&plan, head).unwrap();
        assert!(app.reload(true));
        assert!(app.snapshot.units.is_empty());
        assert_eq!(app.next_step(), None, "an empty plan is a plan");
        std::fs::remove_file(app.config.target.join("test_case/include/lib.h")).unwrap();
        assert!(app.reload(true));
        assert_eq!(
            app.next_step().unwrap().text,
            "1 file changed since the scan — Scan the project again"
        );
    }

    /// Review USE-4: an internal function's source opens at the function.
    #[test]
    fn a_function_opens_at_its_line() {
        let mut app = app("fnline");
        app.select(Selection::Function(
            LIB_C.into(),
            "test_case/src/lib.c::get_bits".into(),
        ));
        assert_eq!(app.scroll, 2, "get_bits starts at line 3");
    }

    /// Review USE-13, USE-14: Enter in the View opens the menu until a link
    /// was chosen; sideways scroll stops at the widest line; Space does not
    /// page the tree; Ctrl-C closes the checks.
    #[test]
    fn view_keys_behave() {
        let mut app = app("viewkeys");
        let lib = app.config.target.join(LIB_C);
        let c = std::fs::read_to_string(&lib).unwrap();
        std::fs::write(&lib, format!("{c}\n")).unwrap();
        assert!(app.reload(true));
        app.links = vec![Selection::File(LIB_C.into())];
        app.focus = Focus::View;
        code(&mut app, KeyCode::Enter);
        assert!(
            matches!(app.mode, Mode::Menu(_)),
            "no link chosen: the menu"
        );
        code(&mut app, KeyCode::Esc);
        code(&mut app, KeyCode::Down);
        code(&mut app, KeyCode::Enter);
        assert_eq!(app.selection, Selection::File(LIB_C.into()));
        app.select(Selection::Unit("u-lib".into()));
        app.focus = Focus::View;
        app.links.clear();
        for _ in 0..1000 {
            code(&mut app, KeyCode::Right);
        }
        assert!(
            app.hscroll <= app.code_cols,
            "{} > {}",
            app.hscroll,
            app.code_cols
        );
        assert!(app.hscroll > 0);
        app.focus = Focus::Files;
        let before = app.selection.clone();
        key(&mut app, ' ');
        assert_eq!(app.selection, before);
        key(&mut app, 'v');
        assert!(matches!(app.mode, Mode::Verdict { .. }));
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        app.on_key(ctrl_c, Instant::now());
        assert_eq!(app.mode, Mode::Normal);
    }

    /// Review USE-9, SAFE-13, USE-11: the words follow the sandbox flag;
    /// ids that are not plain never reach an argv; E works from anywhere
    /// and Discard's dialog says what it is.
    #[test]
    fn words_ids_and_the_kept_edit() {
        let mut app = app("words");
        app.config.allow_unsandboxed = true;
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        let (_, body) = app.dialog_words(&p);
        assert!(
            !body.iter().any(|b| b.contains("in the sandbox")),
            "{body:?}"
        );
        // An attempt whose id is not a plain segment (a copied record named
        // `-x`): it exists, and still never reaches the argv.
        let ledger = Ledger::new(&app.config.target);
        let from = attempts::attempt_dir(&ledger, "u-lib", PROVENANCE);
        let odd = from.parent().unwrap().join("-x");
        assert!(std::process::Command::new("cp")
            .arg("-R")
            .arg(&from)
            .arg(&odd)
            .status()
            .unwrap()
            .success());
        let mut rec = AttemptRecord::load(&odd).unwrap();
        rec.id = "-x".into();
        rec.store(&odd).unwrap();
        assert!(app.reload(true));
        assert!(
            app.snapshot.units[0].attempt("-x").is_some(),
            "the odd try is read"
        );
        let err = app
            .act_argv(Act::Accept, Some("u-lib"), Some("-x"), None)
            .unwrap_err();
        assert!(err.contains("not a plain id"), "{err}");
        app.edit_staged(
            "u-lib".into(),
            PathBuf::from("/tmp/w/stage"),
            PathBuf::from("/tmp/w"),
        );
        code(&mut app, KeyCode::Esc);
        app.select(Selection::File(LIB_C.into()));
        key(&mut app, 'E');
        assert!(
            matches!(app.mode, Mode::EditNote { .. }),
            "E from a file row"
        );
        code(&mut app, KeyCode::Esc);
        app.select(Selection::Project);
        app.open_menu();
        if let Mode::Menu(m) = &mut app.mode {
            m.focus = m
                .items
                .iter()
                .position(|i| i.action == Action::DiscardKept)
                .unwrap();
        }
        code(&mut app, KeyCode::Enter);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        assert!(
            c.title.contains("keep it, record it, or discard it"),
            "{}",
            c.title
        );
    }

    /// The green try of a unit whose C another piece holds now: accepting it
    /// would make that unit a piece again, and its C stand twice in the
    /// program. Every act on it is refused in the command's own words, and the
    /// menu's Accept is greyed with them.
    #[test]
    fn nothing_is_accepted_or_asked_for_a_unit_that_is_no_piece() {
        let base = app("no-piece-acts");
        let plan = base.config.target.join("migration/plan.toml");
        let text = std::fs::read_to_string(&plan).unwrap();
        let status = text
            .lines()
            .find(|l| l.starts_with("status = "))
            .expect("a status");
        let aside = text.replacen(status, "status = \"blocked\"", 1);
        let unit = base.snapshot.units[0].unit.clone();
        let files = &unit.files;
        std::fs::write(
            &plan,
            format!(
                "{aside}\n[[unit]]\nid = \"u-other\"\nstatus = \"pending\"\nfiles = {files:?}\n"
            ),
        )
        .unwrap();
        let mut app = app_of_path(&base.config.target);
        let why = "u-lib is set aside: its C now belongs to another piece: u-other, so it is no \
                   piece of the program, and there is nothing to do for it; what is left to do \
                   is done there; the work done on it stays in its folder, and it comes back by \
                   itself if its files are one piece again";
        for act in [
            Act::Verify,
            Act::MeasureTestProgram,
            Act::Accept,
            Act::Modify,
            Act::Retry,
            Act::Resume,
            Act::MakeFaster,
            Act::Revise,
        ] {
            assert_eq!(
                app.act_argv(act, Some("u-lib"), Some(PROVENANCE), Some("a note"))
                    .err()
                    .as_deref(),
                Some(why),
                "{act:?}"
            );
        }
        // Its accepted speed can still be taken back, as the command allows.
        app.speed.budget = Ok(harness_core::perf::budget::Budget {
            percent: None,
            accepted: vec![harness_core::perf::budget::Accepted {
                unit: "u-lib".into(),
                crate_digest: format!("blake3:{}", "0".repeat(64)),
                on: "2026-12-01".into(),
                high: [("w".to_string(), 10)].into(),
            }],
        });
        let undo = app.act_argv(Act::UnacceptSpeed, Some("u-lib"), None, None);
        let argv = undo.expect("the undo").argv;
        assert!(argv.iter().any(|a| a == "--undo"), "{argv:?}");
        let accept = app.act_argv(Act::AcceptSpeed, Some("u-lib"), None, None);
        assert_eq!(accept.err().as_deref(), Some(why));
        attempt(&mut app, PROVENANCE);
        assert_eq!(app.hand_edit_target().err().as_deref(), Some(why));
        let accept = (app.menu_items().into_iter())
            .find(|i| i.label.starts_with("Accept") || i.label.starts_with("Go back to"))
            .expect("the item");
        assert_eq!(accept.greyed.as_deref(), Some(why));
        key(&mut app, 'a');
        assert!(!matches!(app.mode, Mode::Dialog(_)), "no dialog opens");
        assert_eq!(
            app.act_argv(Act::Verify, Some("u-other"), None, None).err(),
            None
        );
    }

    /// Second fix pass, SAFE-8/NEW-2: Accept re-checks the unit crate at
    /// confirm — an outside edit after the dialog opened is refused, from
    /// the menu and from Try again.
    #[test]
    fn accept_refuses_unknown_code_at_confirm() {
        let mut app = app("acceptknown");
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        assert!(matches!(app.mode, Mode::Dialog(_)));
        let logic = app.snapshot.units[0]
            .crate_dir
            .clone()
            .unwrap()
            .join("src/logic.rs");
        let text = std::fs::read_to_string(&logic).unwrap();
        std::fs::write(&logic, format!("{text}\n// by someone\n")).unwrap();
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(said(&app).contains("does not know"), "{}", said(&app));
        // Try again of a lock-refused Accept: the same gate.
        std::fs::write(&logic, &text).unwrap();
        let p = app
            .act_argv(Act::Accept, Some("u-lib"), Some(PROVENANCE), None)
            .unwrap();
        locked(&mut app, &p);
        std::fs::write(&logic, format!("{text}\n// again\n")).unwrap();
        key(&mut app, 't');
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(said(&app).contains("does not know"), "{}", said(&app));
    }

    /// Second fix pass, NEW-6: the confirm-time preflight runs only where
    /// confirm reads — a broken record elsewhere never refuses the Scan that
    /// could repair things; it refuses a Re-check.
    #[test]
    fn a_broken_record_never_refuses_a_scan() {
        let mut app = app("scanpf");
        let big = attempts::attempt_dir(&Ledger::new(&app.config.target), "u-lib", RED)
            .join("attempt-verdict.json");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(crate::preflight::MAX_LEDGER_FILE_BYTES + 1)
            .unwrap();
        let scan = app.act_argv(Act::Scan, None, None, None).unwrap();
        app.ask(scan);
        arm(&mut app);
        assert!(
            matches!(key(&mut app, 'y'), Command::Spawn(_)),
            "{}",
            said(&app)
        );
        app.select(Selection::Unit("u-lib".into()));
        let verify = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        app.ask(verify);
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(
            said(&app).contains("cannot be read safely"),
            "{}",
            said(&app)
        );
    }

    /// Second fix pass, NEW-2/NEW-8: a Re-check with nothing shown opens no
    /// dialog and says why; one shown keeps its digest through Try again.
    #[test]
    fn a_recheck_needs_its_code_shown() {
        let mut app = app("recheckshown");
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        app.ask(p.clone());
        assert_eq!(app.mode, Mode::Normal);
        assert!(said(&app).contains("open u-lib"), "{}", said(&app));
        app.select(Selection::Unit("u-lib".into()));
        app.ask(p);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        let Purpose::Act(shown) = &c.purpose else {
            panic!()
        };
        let shown = shown.clone();
        code(&mut app, KeyCode::Esc);
        locked(&mut app, &shown);
        app.select(Selection::Project);
        key(&mut app, 't');
        arm(&mut app);
        assert!(
            matches!(key(&mut app, 'y'), Command::Spawn(_)),
            "{}",
            said(&app)
        );
    }

    /// Second fix pass, NEW-5, NEW-7: a stale link never swallows Enter; a
    /// re-read keeps where the user scrolled a function's source.
    #[test]
    fn stale_links_and_rereads() {
        let mut app = app("stalelink");
        app.focus = Focus::View;
        app.link = Some(3);
        app.links.clear();
        code(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Menu(_)));
        code(&mut app, KeyCode::Esc);
        app.focus = Focus::Files;
        app.select(Selection::Function(
            LIB_C.into(),
            "test_case/src/lib.c::get_bits".into(),
        ));
        app.scroll = 15;
        assert!(app.reload(true));
        assert_eq!(app.scroll, 15);
    }

    /// Second fix pass, NEW-8: discarding a kept edit also drops its Try
    /// again; SAFE-9: a hand edit re-reads the crate first.
    #[test]
    fn discard_drops_try_again_and_edits_reread_the_crate() {
        let mut app = app("discardtry");
        let tmp = PathBuf::from("/tmp/dt");
        app.edit_staged("u-lib".into(), tmp.join("stage"), tmp.clone());
        code(&mut app, KeyCode::Enter);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        let Purpose::Act(p) = &c.purpose else {
            panic!()
        };
        let p = p.clone();
        code(&mut app, KeyCode::Esc);
        locked(&mut app, &p);
        assert!(app.try_again.is_some());
        key(&mut app, 't');
        arm(&mut app);
        assert_eq!(key(&mut app, 'D'), Command::Cleanup(tmp));
        assert!(app.try_again.is_none());
        app.select(Selection::Crate("u-lib".into()));
        assert!(app.hand_edit_target().is_ok());
        let logic = app.snapshot.units[0]
            .crate_dir
            .clone()
            .unwrap()
            .join("src/logic.rs");
        let text = std::fs::read_to_string(&logic).unwrap();
        std::fs::write(&logic, format!("{text}\n// later\n")).unwrap();
        let (_, dir) = app.hand_edit_target().unwrap();
        assert!(app
            .hand_edit_fresh(&dir)
            .unwrap_err()
            .contains("changed on disk"));
        // …and choosing the Hand edit says so instead of starting it.
        let it = app
            .menu_items()
            .into_iter()
            .find(|i| i.action == Action::HandEdit)
            .unwrap();
        assert_eq!(app.choose(&it), Command::None);
        assert!(said(&app).contains("changed on disk"), "{}", said(&app));
    }

    /// Third pass, N2-1: the crate's menu never hashes the crate (a FIFO in
    /// it would freeze the UI thread); the edit's own start checks it first.
    #[test]
    fn a_fifo_in_the_crate_never_freezes_the_menu() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        // A regression blocks forever on the FIFO, and nothing can unblock a
        // read reliably: the watchdog fails the whole test binary instead, so
        // the mutation check sees a failure rather than a hang.
        let done = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&done);
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            while Instant::now() < deadline {
                if watched.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            eprintln!("a_fifo_in_the_crate_never_freezes_the_menu: blocked on the FIFO");
            std::process::exit(1);
        });
        let mut app = app("fifocrate");
        app.select(Selection::Crate("u-lib".into()));
        let dir = app.snapshot.units[0].crate_dir.clone().unwrap();
        assert!(std::process::Command::new("mkfifo")
            .arg(dir.join("src/zz.rs"))
            .status()
            .unwrap()
            .success());
        assert!(!app.reload(true), "the read refuses the FIFO");
        let edit = app
            .menu_items()
            .into_iter()
            .find(|i| i.action == Action::HandEdit)
            .unwrap();
        assert!(edit.greyed.unwrap().contains("could not be read"));
        let err = app.hand_edit_fresh(&dir).unwrap_err();
        assert!(err.contains("cannot be read safely"), "{err}");
        done.store(true, Ordering::SeqCst);
    }

    /// Third pass, N2-2: Accept checks the crate the plan names NOW, even
    /// when the last read saw none.
    #[test]
    fn accept_checks_a_crate_the_last_read_did_not_see() {
        let mut app = app("acceptnocrate");
        super::asks::tests::test_program_checked_today(&app.config.target, "u-lib");
        let dir = app.snapshot.units[0].crate_dir.clone().unwrap();
        let aside = app.config.target.join("aside");
        std::fs::rename(&dir, &aside).unwrap();
        assert!(app.reload(true));
        assert!(app.snapshot.units[0].crate_dir.is_none());
        attempt(&mut app, PROVENANCE);
        key(&mut app, 'a');
        assert!(matches!(app.mode, Mode::Dialog(_)), "{}", said(&app));
        std::fs::rename(&aside, &dir).unwrap();
        let logic = dir.join("src/logic.rs");
        let text = std::fs::read_to_string(&logic).unwrap();
        std::fs::write(&logic, format!("{text}\n// by someone\n")).unwrap();
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(said(&app).contains("does not know"), "{}", said(&app));
    }

    /// Third pass, N2-5: a Re-check offered again whose crate changed can
    /// never confirm — the offer goes.
    #[test]
    fn a_stale_try_again_is_dropped() {
        let mut app = app("staletry");
        app.select(Selection::Unit("u-lib".into()));
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        app.ask(p);
        let Mode::Dialog(c) = &app.mode else { panic!() };
        let Purpose::Act(shown) = &c.purpose else {
            panic!()
        };
        let shown = shown.clone();
        code(&mut app, KeyCode::Esc);
        locked(&mut app, &shown);
        let logic = app.snapshot.units[0]
            .crate_dir
            .clone()
            .unwrap()
            .join("src/logic.rs");
        let text = std::fs::read_to_string(&logic).unwrap();
        std::fs::write(&logic, format!("{text}\n// changed by the holder\n")).unwrap();
        key(&mut app, 't');
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(app.try_again.is_none());
        assert!(said(&app).contains("from the menu again"), "{}", said(&app));
    }

    #[test]
    fn short_ids_and_shell_lines() {
        assert_eq!(short_id("a-13c941dfff95"), "a-13c9");
        assert_eq!(short_id("a-13c941dfff95.r2"), "a-13c9.r2");
        assert_eq!(
            shell_line(&["harness", "--steer=it's", "a b", "--x"].map(OsString::from)),
            "harness '--steer=it'\\''s' 'a b' --x"
        );
    }

    fn log_rows(app: &mut App) -> Vec<serde_json::Value> {
        app.log_pass();
        app.runlog.close();
        let text = std::fs::read_to_string(
            app.config
                .target
                .join("migration/build")
                .join(crate::runlog::FILE),
        )
        .unwrap();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
            .collect()
    }

    /// docs/RUN-LOG-DESIGN.md §8, the hooks: a dialog answered, a command
    /// started with its command line and who allowed it, every line with
    /// the line as printed, its exit with the duration — and every line
    /// Details shows is in the file, in order.
    #[test]
    fn the_log_keeps_the_dialog_the_command_and_every_line() {
        let mut app = app("log-hooks");
        // A dialog answered: the quit dialog (a command runs), left by Esc.
        app.running = true;
        assert_eq!(key(&mut app, 'q'), Command::None);
        arm(&mut app);
        assert_eq!(code(&mut app, KeyCode::Esc), Command::None);
        assert!(matches!(app.mode, Mode::Normal));
        app.running = false;
        let p = app
            .act_argv(Act::Verify, Some("u-lib"), None, None)
            .unwrap();
        app.on_spawned(&p);
        let printed = std::fs::read_to_string(
            crate::testutil::repo()
                .join("crates/harness-tui/tests/fixtures/events/verify-green.ndjson"),
        )
        .unwrap();
        for line in printed.lines() {
            app.on_child_msg(ChildMsg::Event {
                event: crate::events::parse_line(line),
                line: line.to_string(),
            });
        }
        app.on_child_msg(ChildMsg::Stderr("warning: slow disk".into()));
        app.say("a notice the row showed");
        let _ = app.on_child_exit(ExitStatus::from_raw(0));
        let shown: Vec<String> = app
            .run
            .as_ref()
            .unwrap()
            .lines
            .iter()
            .map(|l| l.text.clone())
            .collect();
        let rows = log_rows(&mut app);
        assert_eq!(rows[0]["k"], "header");
        assert_eq!(rows[0]["schema"], crate::runlog::SCHEMA);
        let words: Vec<&str> = rows.iter().filter_map(|r| r["words"].as_str()).collect();
        // The dialog's row: its title and the button pressed (Esc: Stay).
        let dialog = rows.iter().find(|r| r["k"] == "dialog").unwrap();
        assert!(
            dialog["words"].as_str().unwrap().ends_with(" — Stay"),
            "{dialog}"
        );
        assert!(dialog.get("piece").is_none());
        // The start: who allowed it, the command line beside it.
        let started = rows
            .iter()
            .find(|r| {
                r["words"]
                    .as_str()
                    .is_some_and(|w| w.ends_with("— started (allowed by you)"))
            })
            .unwrap();
        assert_eq!(started["k"], "command");
        assert_eq!(started["piece"], "u-lib");
        assert!(
            started["raw"].as_str().unwrap().contains("verify u-lib"),
            "{started}"
        );
        // Every line Details shows is in the file, in order.
        let mut at = 0;
        for line in &shown {
            at = words[at..]
                .iter()
                .position(|w| w == line)
                .map(|i| at + i + 1)
                .unwrap_or_else(|| panic!("{line:?} missing after row {at}: {words:#?}"));
        }
        // A check's row carries the event line as printed; stderr its line.
        let check = rows
            .iter()
            .find(|r| {
                r["words"]
                    .as_str()
                    .is_some_and(|w| w.starts_with("[check] "))
            })
            .unwrap();
        assert!(
            check["raw"]
                .as_str()
                .unwrap()
                .starts_with(r#"{"k":"check""#),
            "{check}"
        );
        let stderr = rows
            .iter()
            .find(|r| r["words"] == "warning: slow disk")
            .unwrap();
        assert_eq!(stderr["raw"], "warning: slow disk");
        // The exit, with the duration and the raw exit; the notice once.
        let exit = rows
            .iter()
            .find(|r| {
                r["words"]
                    .as_str()
                    .is_some_and(|w| w.starts_with("exit 0 ("))
            })
            .unwrap();
        assert_eq!(exit["raw"], "exit 0");
        assert_eq!(exit["k"], "command");
        assert_eq!(
            rows.iter().filter(|r| r["k"] == "notice").count(),
            1,
            "{rows:#?}"
        );
        assert_eq!(
            rows.iter().find(|r| r["k"] == "notice").unwrap()["words"],
            "a notice the row showed"
        );
        assert!(rows.iter().all(|r| r["pid"] == std::process::id()));
    }

    /// docs/RUN-LOG-DESIGN.md §8, the adoption: the file is closed before
    /// (the adoption deletes `build/`) and opened again after, with a new
    /// header; the rows after it land.
    #[test]
    fn the_log_is_closed_for_an_adoption_and_opened_again() {
        let mut app = app("log-adopt");
        assert!(app.runlog.writing());
        app.not_adopted = Some("made elsewhere".into());
        app.ask_adopt();
        arm(&mut app);
        assert_eq!(key(&mut app, 'y'), Command::None);
        assert!(app.not_adopted.is_none(), "{:?}", app.notice);
        assert!(app.runlog.writing(), "{:?}", app.runlog.not_written);
        app.say("after the adoption");
        let rows = log_rows(&mut app);
        assert_eq!(rows[0]["k"], "header", "{rows:#?}");
        // The new header comes before every row after the adoption (the
        // earlier file goes with `build/` when the adoption deletes it;
        // here the folder was already this checkout's and stayed).
        let header = rows.iter().rposition(|r| r["k"] == "header").unwrap();
        let after = rows
            .iter()
            .position(|r| r["words"] == "after the adoption")
            .unwrap();
        assert!(header < after, "{rows:#?}");
        assert!(
            rows[header + 1]["words"]
                .as_str()
                .unwrap()
                .contains("Adopt this folder?"),
            "the dialog's row waited for the new file: {rows:#?}"
        );
    }
}
