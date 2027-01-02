//! `Enter`: the action menu (docs/COCKPIT-WRAPPER-DESIGN.md §4). The items
//! that fit the selected node in its current state: items that do not apply
//! are not listed; items that apply but cannot run now are greyed with their
//! reason; model-backed items sit under a separator. Every command is
//! project-wide or unit-wide — no tree path ever enters an argv — and each
//! item's argv is exactly what its dialog would show (built by
//! [`App::act_argv`], the one argv builder).

use crate::app::{Act, App, Pending};
use crate::files::{FileState, UnitState};
use crate::model::{DriverState, UnitView};
use crate::tree::Selection;
use harness_core::ruled_out::First;

/// What an item does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open the node: focus moves into the View.
    Open,
    /// Fold a directory (or unfold it).
    Fold,
    /// Re-read the project (`g`).
    Reread,
    /// A writing act on the project or a unit: its dialog.
    Act(Act),
    /// Jump to a unit node.
    OpenUnit(String),
    /// Jump to a unit's attempts, to choose one to accept.
    ChooseAttempt(String),
    /// Show the checks (`v`).
    ShowChecks,
    /// Compare with the promoted attempt (`d`).
    Compare,
    /// Hand edit the crate (`e`).
    HandEdit,
    /// Modify: ask for a note, then its dialog (`m`).
    Modify,
    /// Continue the kept hand edit (`E`).
    ContinueKept,
    /// Discard the kept hand edit: its override dialog, focused on Keep.
    DiscardKept,
    /// Cancel the running command (`x`): its dialog.
    Cancel,
    /// Migrate — ask in chat: the request typed into the chat's input.
    Migrate,
    /// Make the test program — ask in chat: the request typed into the
    /// chat's input (docs/COCKPIT-WRAPPER-DESIGN.md §9.4).
    GenDriver,
    /// Ask a question — ask in chat: the chat focused.
    AskChat,
    /// The Project view's model work, asked in chat: the question typed
    /// into the chat's input — for a proposal of the build configuration
    /// (`build`), else for advice on the held choices.
    AskInChat {
        /// A proposal of the build configuration.
        build: bool,
    },
    /// The chat's connection walk-through, again (docs/CHAT-PANE-DESIGN.md
    /// §1.6).
    CheckChat,
    /// Write or edit the person's features file (docs/FEATURES-DESIGN.md
    /// §7.2), or continue the kept draft.
    EditFeatures,
    /// Discard the kept features draft.
    DiscardFeaturesDraft,
    /// Write or edit the workloads file (docs/PERF-DESIGN.md §3.11), or
    /// continue the kept draft.
    EditWorkloads,
    /// Discard the kept workloads draft.
    DiscardWorkloadsDraft,
    /// Compare the kept outputs of a row that behaves differently.
    CompareOutputs(crate::speed::SideKey, String),
    /// The Project view's Map or Ask: its dialog
    /// (docs/PROJECT-MAP-DESIGN.md §3.7).
    Project(crate::project::Act),
    /// Accept a program or library of the map: its held choices picked
    /// first, then (with `run_name`) a run name typed, then its dialog.
    AcceptProgram {
        /// The program or library.
        id: String,
        /// Ask for a run name of the person's.
        run_name: bool,
    },
    /// Accept's picker: keep the file this row shows.
    Keep(Box<crate::app::accept::KeepRow>),
    /// Read an accepted tool and open it.
    OpenTool(String),
    /// From a tool's screen, back to the Project view.
    BackToProject,
    /// The Project view's Write (or Edit) the build configuration:
    /// `migration/map/config.toml` in the person's editor, or the kept
    /// draft continued.
    WriteBuildConfig,
    /// How accepted program `id` is run: its small dialog, then Accept
    /// again with those flags (its whole-program check).
    RunWith(String),
    /// Discard the kept build configuration draft.
    DiscardBuildConfigDraft,
    /// A command was refused because the folder's results were made
    /// elsewhere: the adoption question again, as at the start.
    Adopt,
    /// What is this?: the selected row's card (`i`,
    /// docs/COCKPIT-WRAPPER-DESIGN.md §9.5).
    Explain,
    /// Propose features (or a workload) — ask in chat: the question typed
    /// into the chat's input (docs/COCKPIT-WRAPPER-DESIGN.md §9.6).
    Propose {
        /// A workload, not features.
        workloads: bool,
    },
    /// Edit from the chat's proposal…: the proposal opened as the draft
    /// against the person's file (§9.6).
    EditFromProposal {
        /// The workloads file's, not the features file's.
        workloads: bool,
    },
    /// Fix the features (or workloads) file — ask in chat: one line per
    /// scenario (or workload) that cannot run typed into the chat's input
    /// (docs/FEATURES-DESIGN.md §14.3).
    FixFile {
        /// The workloads file, not the features file.
        workloads: bool,
    },
    /// Set the speed budget…: its picker (docs/SPEED-BUDGET-DESIGN.md §3).
    BudgetPicker,
    /// The picker's choice: a budget in percent, or none.
    Budget(Option<u32>),
    /// The picker's What is this?: the budget's card.
    ExplainBudget,
    /// Make it faster — ask in chat: the sentence typed into the chat's
    /// input (docs/SPEED-BUDGET-DESIGN.md §4).
    MakeFaster,
    /// Ask for a revision of this Rust — ask in chat: the sentence typed
    /// into the chat's input (`--steer-worth-knowing`).
    Revise,
    /// Run the plan: every piece with no Rust yet through the chat, one
    /// after another — its dialog (docs/RUN-THE-PLAN-DESIGN.md).
    RunPlan,
    /// Re-check on this computer every piece whose last check was made
    /// elsewhere, one after another — its dialog.
    RecheckHere,
    /// The last run's report: the card of the last plan run.
    PlanReport,
}

/// The last item of every Enter menu: the row's card.
pub fn explain_item() -> Item {
    item("What is this?", Action::Explain, Some("i"))
}

/// One menu item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its words.
    pub label: String,
    /// What it does.
    pub action: Action,
    /// Its accelerator, shown beside it.
    pub accel: Option<&'static str>,
    /// Why it cannot run now (greyed); `None` = it can.
    pub greyed: Option<String>,
    /// It calls a model (listed under the separator).
    pub model: bool,
    /// The command it spawns (acts only; shown whole in its dialog).
    pub pending: Option<Pending>,
    /// What it does, in one plain line: under the menu while it is
    /// highlighted (§9.8, point 4).
    pub about: String,
}

pub(crate) fn item(label: impl Into<String>, action: Action, accel: Option<&'static str>) -> Item {
    let label = label.into();
    Item {
        about: about(&action, &label),
        label,
        action,
        accel,
        greyed: None,
        model: false,
        pending: None,
    }
}

/// Reading the project again, on every row's menu and the Next step while
/// it cannot be read ([`crate::app::unread`]).
pub(crate) fn reread_item() -> Item {
    item("Re-read the project", Action::Reread, Some("g"))
}

/// What an item does, in one plain line of at most 76 characters, no
/// command names (§9.8, point 4): an act's own line ([`Act::about`]), or
/// the item's. The label tells apart the few items one action serves
/// under two names (Accept and Go back, Fold and Unfold, a draft and the
/// file).
pub fn about(action: &Action, label: &str) -> String {
    let has = |w: &str| label.contains(w);
    match action {
        Action::Act(Act::Accept) if label.starts_with("Go back") => {
            "Makes this earlier Rust the piece's Rust again; the judge checks it first."
        }
        Action::Act(Act::Accept) if has("in place of") => {
            "Puts this try in place of the Rust in use; the judge checks it first."
        }
        Action::Act(Act::Measure) if has("this piece") => {
            "Times this piece's Rust against the C on your workloads; changes no code."
        }
        Action::Act(act) => act.about(),
        Action::Open => "Shows this row in the middle pane.",
        Action::Fold if label == "Fold" => "Hides the rows under this one.",
        Action::Fold => "Shows the rows under this one.",
        Action::Reread => "Reads the project again, after a change made outside the cockpit.",
        Action::OpenUnit(_) => "Goes to that piece's row; Backspace comes back here.",
        Action::ChooseAttempt(_) if label.starts_with("Go back") => {
            "Opens that earlier Rust's try; go back to it from there."
        }
        Action::ChooseAttempt(_) if label.starts_with("Choose") => {
            "Goes to the tries that passed every check, to pick one to accept."
        }
        Action::ChooseAttempt(_) => {
            "Opens the try that passed every check: look it over, then accept."
        }
        Action::ShowChecks => "Lists each check the judge ran and whether it passed.",
        Action::Compare => "Shows how this try's Rust differs from the Rust in use.",
        Action::HandEdit => Act::HandEdit.about(),
        Action::Modify => Act::Modify.about(),
        Action::ContinueKept => "Opens your kept hand edit again, to finish and record it.",
        Action::DiscardKept => "Throws your kept hand edit away; it asks first.",
        Action::Cancel => "Stops the running command; it asks first.",
        Action::Migrate => "Puts the request in the chat: a model writes this piece's Rust.",
        Action::GenDriver => "Puts the request in the chat: a model writes a small C test program.",
        Action::AskChat => "Moves to the chat, where you ask anything in plain words.",
        Action::AskInChat { build: true } => {
            "Puts the question in the chat: a model proposes the build configuration."
        }
        Action::AskInChat { build: false } => {
            "Puts the question in the chat: a model advises which file to keep."
        }
        Action::CheckChat => "Shows why the chat cannot be used, and the steps to fix it.",
        Action::EditFeatures if has("draft") => "Opens your kept draft of the features file again.",
        Action::EditFeatures => {
            "Opens the features file in your editor; it is checked when you save."
        }
        Action::DiscardFeaturesDraft => "Throws your kept draft of the features file away.",
        Action::EditWorkloads if has("draft") => {
            "Opens your kept draft of the workloads file again."
        }
        Action::EditWorkloads => {
            "Opens the workloads file in your editor; it is checked when you save."
        }
        Action::DiscardWorkloadsDraft => "Throws your kept draft of the workloads file away.",
        Action::CompareOutputs(..) => {
            "Shows what the C and the Rust printed, around their first difference."
        }
        Action::Project(crate::project::Act::Map) => Act::ProjectMap.about(),
        Action::Project(crate::project::Act::Ask) => Act::ProjectAsk.about(),
        Action::Project(crate::project::Act::Accept) => Act::ProjectAccept.about(),
        Action::AcceptProgram {
            run_name: false, ..
        } => Act::ProjectAccept.about(),
        Action::AcceptProgram { run_name: true, .. } => {
            "Accepts it under a name you type, to keep two runs of it apart."
        }
        Action::Keep(_) => {
            "Keeps this file's copy of the functions; the other copies are left out."
        }
        Action::OpenTool(_) => "Opens this tool's screen: its pieces, its features and its speed.",
        Action::BackToProject => "Goes back to the project's list of programs.",
        Action::WriteBuildConfig if has("draft") => {
            "Opens your kept draft of the build configuration again."
        }
        Action::WriteBuildConfig if label.starts_with(crate::app::typed_ask::BUILD_STEP) => {
            "Asks for the settings your build gives the compiler, then maps the project."
        }
        Action::WriteBuildConfig => {
            "Opens the build configuration in your editor: how the project builds."
        }
        Action::RunWith(_) => {
            "Asks the flags the program takes on a file, then accepts it again with them."
        }
        Action::DiscardBuildConfigDraft => {
            "Throws your kept draft of the build configuration away."
        }
        Action::Adopt => "Trusts results made on another computer; it asks first.",
        Action::Explain => "Opens a card that says what this row is and what to do next.",
        Action::Propose { workloads: false } => {
            "Puts the question in the chat: a model proposes your features."
        }
        Action::Propose { workloads: true } => {
            "Puts the question in the chat: a model proposes a workload."
        }
        Action::EditFromProposal { .. } => {
            "Opens the chat's proposal in your editor as your draft."
        }
        Action::FixFile { .. } => "Puts the question in the chat: a model fixes what cannot run.",
        Action::BudgetPicker => "Chooses how much slower than the C the Rust may be.",
        Action::Budget(Some(_)) => "Sets this budget: a slower piece over it asks for a decision.",
        Action::Budget(None) => "Removes the budget: every slower piece asks for a decision.",
        Action::ExplainBudget => "Opens a card that says what the budget is.",
        Action::MakeFaster => {
            "Puts the request in the chat: a model makes a faster try from the numbers."
        }
        Action::Revise => {
            "Puts the request in the chat: a model revises what is worth knowing of the Rust."
        }
        Action::RunPlan => "Runs every piece with no Rust yet through the chat, one after another.",
        Action::RecheckHere => {
            "Runs the judge here on each piece checked elsewhere, one after another."
        }
        Action::PlanReport => "Opens a card: what the last plan run did, and what needs you.",
    }
    .to_string()
}

/// An item that starts a command, an editor or a chat request (greyed
/// while the plan runs); reading, moving and the stops are not.
fn starts_something(action: &Action) -> bool {
    !matches!(
        action,
        Action::Open
            | Action::Fold
            | Action::Reread
            | Action::OpenUnit(_)
            | Action::ChooseAttempt(_)
            | Action::ShowChecks
            | Action::Compare
            | Action::Cancel
            | Action::AskChat
            | Action::CheckChat
            | Action::CompareOutputs(..)
            | Action::BackToProject
            | Action::Explain
            | Action::ExplainBudget
            | Action::PlanReport
    )
}

/// The menu's separator text for model-backed items.
pub const MODEL_SEPARATOR: &str = "Uses a model — can take minutes";

/// Why Migrate is greyed on a piece no test program can check.
pub const NO_TEST_POSSIBLE_GREY: &str = "it stays in C: no test program can check it";

/// Put the Next step's item first (docs/reviews/2026-10-18-cockpit-usability-
/// critique.md, pass 1): the item that does what the View's "Next step" says,
/// when the menu holds it and it can run now. Returns its one-line reason,
/// the Next step up to its first " — ". A greyed item keeps its place and
/// its reason; nothing moves when no item does it. No recommendation when
/// the Next line has nothing to do ("↳ recommended: nothing to do" was
/// drawn under an act the line did not ask for).
pub fn recommend(items: &mut Vec<Item>, advice: Option<&crate::next::Advice>) -> Option<String> {
    let advice = advice?;
    let want = advice.action.as_ref()?;
    let reason = advice
        .reason
        .clone()
        .unwrap_or_else(|| reason_of(&advice.text));
    if advice.idle || advice.is_done() || nothing_to_do(&reason) {
        return None;
    }
    let at = items
        .iter()
        .position(|i| &i.action == want && i.greyed.is_none())?;
    let it = items.remove(at);
    items.insert(0, it);
    Some(reason)
}

/// A reason that recommends nothing: empty, or "nothing to do".
fn nothing_to_do(reason: &str) -> bool {
    let r = reason.trim().to_lowercase();
    r.is_empty() || r.starts_with("nothing to do")
}

/// The menu item that re-checks the `n` pieces behind the program as it
/// stands.
pub fn recheck_behind_label(n: usize) -> String {
    if n == 1 {
        "Re-check the 1 piece not yet checked".into()
    } else {
        format!("Re-check the {n} pieces not yet checked")
    }
}

/// Why an act on the piece the chat is answering cannot start now, with
/// [`App::stop_the_chat`] after it.
pub const CHAT_ANSWERS_PIECE: &str = "the chat is answering this piece's question — wait for it";

/// The same while that question waits for the project ([`App::chat_held`]).
pub const CHAT_HELD_PIECE: &str =
    "this piece's question waits until the project can be read — read it again";

/// The other way out of both ([`crate::next::CHAT_STOP_NEXT`]).
pub const OR_STOP_THE_CHAT: &str = ", or stop the chat with Ctrl-C in the chat pane";

/// The same between the person's stop of the run of the plan and its end.
pub const RUN_STOPS_PIECE: &str =
    "this piece's question waits while the plan run is stopping — wait for the run to stop";

/// [`App::question_open_refusal`]'s word on a piece the chat is answering.
pub(crate) const CHAT_ANSWERS_IT: &str = " (the chat is answering it)";
/// The same while the question waits for the project.
pub(crate) const CHAT_HELD_WITH_IT: &str = " (it waits until the project can be read)";
/// The same between the person's stop of the run of the plan and its end.
pub(crate) const RUN_STOPS_WITH_IT: &str = " (the run is stopping)";

/// The acts that change what a piece's question is posed against: the
/// prompt is built from the plan's unit, the facts (the C source, its
/// signatures, its callees) and the observer's confirmed findings
/// (harness-llm's `migrate.rs`, `driver_gen.rs`, `trajectory.rs`). Scan
/// rewrites the facts, Refresh the plan the plan, Find risky patterns the
/// findings. Not on the list: Map the features and the features file (they
/// change what an answer is judged on, not the question), the speed acts
/// and the Re-checks (they read the Rust in use), `project map` (it writes
/// only the project's map, never a tool's facts or plan); `project accept`
/// has its own guard ([`App::question_guard`]).
pub fn changes_questions(act: Act) -> bool {
    matches!(act, Act::Scan | Act::Plan | Act::Detect)
}

/// What keeps every writing act from starting ([`App::hold`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// A command of this cockpit's runs.
    Command,
    /// No `harness` to run.
    NoHarness,
    /// The writer lock cannot be read.
    LockUnread,
    /// A command started elsewhere has the writer lock.
    Elsewhere,
}

/// The acts that start a harness command on one piece (the chat's
/// Continue, the answer itself, left out).
fn on_a_piece(act: Act) -> bool {
    matches!(
        act,
        Act::Verify
            | Act::MeasureTestProgram
            | Act::Accept
            | Act::Modify
            | Act::HandEdit
            | Act::Retry
            | Act::Resume
            | Act::Migrate
            | Act::GenDriver
            | Act::Measure
            | Act::MeasureMore
            | Act::DropTry
            | Act::AcceptSpeed
            | Act::UnacceptSpeed
            | Act::MakeFaster
            | Act::Revise
    )
}

/// The tries of `unit` that Accept can take, in the order its Accept item
/// opens them: the green try waiting over the Rust in use (a speed try
/// first, [`UnitView::changed_try`]), then the others not yet accepted, then
/// the earlier Rusts of the piece ([`UnitView::earlier_rust`]).
pub fn accept_order(unit: &UnitView) -> Vec<&str> {
    let mut out: Vec<&str> = unit
        .changed_try()
        .map(|a| a.record.id.as_str())
        .into_iter()
        .collect();
    let ok = |a: &&crate::model::AttemptView| {
        a.record.outcome == "green" && a.last_result() == "green" && a.bound
    };
    for a in unit
        .attempts
        .iter()
        .filter(ok)
        .filter(|a| !a.record.promoted)
    {
        if !out.contains(&a.record.id.as_str()) {
            out.push(&a.record.id);
        }
    }
    for a in unit
        .attempts
        .iter()
        .filter(ok)
        .filter(|a| unit.earlier_rust(a))
    {
        out.push(&a.record.id);
    }
    out
}

/// A Next step's reason: its words up to the first " — ".
pub fn reason_of(text: &str) -> String {
    text.split(" — ")
        .next()
        .unwrap_or(text)
        .trim_end_matches(':')
        .to_string()
}

impl App {
    /// The unit a node belongs to (itself, its crate or attempts, or the
    /// owned file or function), by index.
    pub fn owning_unit(&self, sel: &Selection) -> Option<usize> {
        let by_id = |id: &str| self.snapshot.units.iter().position(|u| u.unit.id == id);
        match sel {
            Selection::Unit(id) | Selection::Crate(id) | Selection::Attempt(id, _) => by_id(id),
            Selection::File(path) | Selection::Function(path, _) => {
                self.files.file(path).and_then(|f| f.owner)
            }
            _ => None,
        }
    }

    /// What keeps every writing act from starting now, if anything does. The
    /// holder is the one last read ([`App::refresh_holder`]).
    pub(crate) fn hold(&self) -> Option<Hold> {
        if self.running {
            Some(Hold::Command)
        } else if self.config.harness.is_none() {
            Some(Hold::NoHarness)
        } else if self.holder_error.is_some() {
            Some(Hold::LockUnread)
        } else {
            self.holder.is_some().then_some(Hold::Elsewhere)
        }
    }

    /// Why no writing act can start now (busy, or read-only), if so:
    /// [`App::hold`] in words.
    pub fn busy(&self) -> Option<String> {
        self.hold().map(|hold| self.hold_words(hold))
    }

    /// `hold` in words.
    pub(crate) fn hold_words(&self, hold: Hold) -> String {
        match hold {
            Hold::Command => "a command is running (one at a time)".into(),
            Hold::NoHarness => {
                "no `harness` binary found (PATH, or --harness <path>): read-only".into()
            }
            Hold::LockUnread => format!(
                "the writer lock could not be read ({})",
                self.holder_error.as_deref().unwrap_or_default()
            ),
            Hold::Elsewhere => {
                let command = self.holder.as_ref().map_or("", |h| h.command.as_str());
                format!(
                    "busy: {} — wait for it to finish",
                    crate::files::Busy::running_words(command)
                )
            }
        }
    }

    /// The pieces with a question open — a try of it in progress, whatever
    /// the piece's state (a verified piece with a new try waiting too) — in
    /// plan order, each with whether the cockpit's chat is answering it
    /// right now.
    pub fn open_questions(&self) -> Vec<(String, bool)> {
        self.snapshot
            .units
            .iter()
            .filter_map(|unit| {
                let id = &unit.unit.id;
                let answering = self.chat_answering(id);
                let open = answering || !unit.waiting.is_empty();
                open.then(|| (id.clone(), answering))
            })
            .collect()
    }

    /// "Drop the waiting try" items of piece `u`, one per try of it in
    /// progress (`attempt`: only that try, from its own row), each naming
    /// its try when the piece has several. While the chat answers the
    /// piece they are greyed by [`App::question_guard`], with its words.
    fn drop_items(&self, u: usize, attempt: Option<&str>, items: &mut Vec<Item>) {
        let unit = &self.snapshot.units[u];
        let tries = &unit.waiting;
        for w in tries
            .iter()
            .filter(|w| attempt.is_none_or(|a| a == w.record.id))
        {
            let label = if tries.len() == 1 || attempt.is_some() {
                Act::DropTry.label().to_string()
            } else {
                format!(
                    "{} ({}, its {})",
                    Act::DropTry.label(),
                    crate::app::short_id(&w.record.id),
                    if w.is_driver() {
                        "test program"
                    } else {
                        "Rust"
                    }
                )
            };
            items.push(self.act_item(label, Act::DropTry, Some(unit), Some(&w.record.id)));
        }
    }

    /// Why an act that changes what a question is posed against (the facts,
    /// the plan, the observer's findings: [`changes_questions`]) cannot
    /// start now: a piece has a question open, and its answer, when it
    /// comes, would have no home. The way out is said by case.
    pub fn question_open_refusal(&self) -> Option<String> {
        let open = self.open_questions();
        let (first, answering) = open.first()?;
        let goes_on = (self.snapshot.unit(first)).is_some_and(|u| u.held_up_by().next().is_none());
        let held = self.piece_waits_for_project(first);
        let stops = self.piece_run_stops(first);
        let judged = self.answer_judged(first);
        let or_stop = self.stop_the_chat(OR_STOP_THE_CHAT);
        let chats_way;
        let way = if stops {
            "wait for the run to stop"
        } else if judged {
            "wait for that to finish"
        } else if held && !*answering {
            "read the project again, or stop the plan run with Esc"
        } else if *answering {
            let first = match held {
                true => "read the project again",
                false => "wait for it",
            };
            chats_way = format!("{first}{or_stop}");
            &chats_way
        } else if goes_on {
            // The piece's own Next step is another: its card says where.
            "answer it first (`i` on the piece says where), or drop the waiting try"
        } else {
            "answer it first (open the piece), or drop the waiting try"
        };
        let chat = if stops {
            RUN_STOPS_WITH_IT
        } else if held {
            CHAT_HELD_WITH_IT
        } else if *answering {
            CHAT_ANSWERS_IT
        } else if judged {
            " (its answer is being judged)"
        } else {
            ""
        };
        Some(match open.len() - 1 {
            0 => format!(
                "{first} has a question open{chat} — this would leave its answer without a \
                 home; {way}"
            ),
            more => format!(
                "{first} has a question open{chat}, and {more} more — this would leave their \
                 answers without a home; {way}"
            ),
        })
    }

    /// The one guard of a question open (the old kickoff in docs/history/,
    /// "Guards while a question is open"): why `act` on `unit` cannot start now, if
    /// so. The menu greys with it ([`App::act_argv`]) and confirm refuses
    /// with it again (`confirm_gate`), so a key, a Next step or a dialog
    /// opened before the question was posed refuse alike.
    ///
    /// - An act that changes what a question is posed against, while any
    ///   question is open ([`App::question_open_refusal`]).
    /// - An act on the very piece the chat is answering (`chat`: a request
    ///   of the chat's own is the answerer's, not refused here) — except the
    ///   chat's Continue, which is the answer.
    /// - `project accept` of a tool accepted before while a piece of it has
    ///   a question open: it rewrites the tool's `harness.toml`, which sets
    ///   the sources that question reads.
    pub fn question_guard(&self, act: Act, unit: Option<&str>, chat: bool) -> Option<String> {
        if changes_questions(act) {
            return self.question_open_refusal();
        }
        if act == Act::ProjectAccept {
            let id = unit?;
            let tool = self.project.as_ref()?.progress.get(id)?;
            if let Some(why) = &tool.unread {
                return Some(format!("tool {id} cannot be read: {why}"));
            }
            return tool.waits.first().map(|piece| {
                format!(
                    "tool {id} has a question open, on {piece} — accepting it again would leave \
                     its answer without a home; open the tool and answer it first, or drop its \
                     waiting try there"
                )
            });
        }
        // Re-check every piece behind (`RecheckBehind`) has no unit: it
        // re-checks only pieces whose Rust is in use, and a piece with a
        // question open has none in use (its try is still in progress) —
        // allowed on purpose.
        let unit = unit?;
        (!chat && on_a_piece(act) && self.chat_answering(unit)).then(|| self.chat_has_piece())
    }

    /// Why the person's action `action` on a row of piece `u` cannot start
    /// now because the chat is answering that piece's question (items that
    /// are not acts: Accept's jump to a try, the hand edit, Modify's note,
    /// the chat's Migrate and Make the test program, the kept hand edit) —
    /// or because a harness command is writing the piece's records right
    /// now ([`UnitState::Busy`], in its own words).
    fn chat_answers_item(&self, u: usize, action: &Action) -> Option<String> {
        let unit = self.snapshot.units.get(u)?;
        let starts = match action {
            Action::Act(act) => on_a_piece(*act),
            Action::ChooseAttempt(_)
            | Action::HandEdit
            | Action::Modify
            | Action::ContinueKept
            | Action::Migrate
            | Action::GenDriver
            | Action::MakeFaster
            | Action::Revise => true,
            _ => false,
        };
        if !starts {
            return None;
        }
        // A harness command is writing the piece right now: its own words.
        if let Some(UnitState::Busy(b)) = self.files.units.get(u).map(|i| &i.state) {
            return Some(b.grey().into());
        }
        self.chat_answering(&unit.unit.id)
            .then(|| self.chat_has_piece())
    }

    /// Why the project's facts cannot feed `plan`/`detect`, if so.
    fn facts_gate(&self) -> Option<String> {
        // The stale paths hold the missing files already (review ENG-6).
        let Some(since) = self.snapshot.since_scan() else {
            return Some("nothing is scanned yet — scan first".into());
        };
        let n = since.total();
        (n > 0).then(|| {
            format!(
                "{n} file{} changed or new since the scan — scan first",
                if n == 1 { "" } else { "s" }
            )
        })
    }

    /// Speed's items (docs/PERF-DESIGN.md §3.11): Write / Edit the
    /// workloads file or Continue the kept draft, Measure speed, and the
    /// program as it stands's own.
    fn speed_items(&self, items: &mut Vec<Item>) {
        use crate::speed::{Group, SideKey};
        let name = crate::app::features_edit::editor_name(&self.features_editor());
        let start = items.len();
        if self.workloads_draft.is_some() {
            items.push(item(
                "Continue my workloads draft",
                Action::EditWorkloads,
                None,
            ));
            items.push(item(
                "Discard my workloads draft",
                Action::DiscardWorkloadsDraft,
                None,
            ));
        } else if self.speed.group == Group::NoFile {
            items.push(item(
                format!("Write your workloads file (in {name})"),
                Action::EditWorkloads,
                None,
            ));
        } else {
            items.push(item(
                format!("Edit the workloads file (in {name})"),
                Action::EditWorkloads,
                None,
            ));
        }
        if self.running {
            for it in &mut items[start..] {
                it.greyed = Some("a command is running (one at a time)".into());
            }
        }
        let scanned = |mut it: Item| {
            if it.greyed.is_none() {
                it.greyed = self
                    .facts_gate()
                    .map(|_| "the scan is missing or out of date — Scan the project first".into());
            }
            it
        };
        items.push(scanned(self.act_item(
            Act::Measure.label().into(),
            Act::Measure,
            None,
            None,
        )));
        if self.speed.measurable.len() >= 2 {
            items.push(scanned(self.act_item(
                Act::MeasureProgram.label().into(),
                Act::MeasureProgram,
                None,
                None,
            )));
        }
        if !self.speed.runs_again(&SideKey::AsItStands).is_empty() {
            items.push(scanned(self.act_item(
                "Measure the program as it stands again with 31 runs".into(),
                Act::MeasureMore,
                None,
                None,
            )));
        }
        // The budget is not sure on the one piece measured, whose row is
        // the program's: 31 runs of that piece, from here too.
        if let Some((SideKey::Unit(id), more)) = self.speed.budget_more_runs() {
            let unit = self.snapshot.unit(&id);
            items.push(scanned(self.act_item(
                format!(
                    "Measure {id}'s speed again with 31 runs ({})",
                    more.join(", ")
                ),
                Act::MeasureMore,
                unit,
                None,
            )));
        }
        // The C's rows measured on a busy computer: the cheap way out.
        let busy = self.speed.busy_c();
        if !busy.is_empty() {
            items.push(scanned(self.act_item(
                format!("Measure the C again ({})", busy.join(", ")),
                Act::MeasureC,
                None,
                None,
            )));
        }
        for w in self.speed.comparable(&SideKey::AsItStands) {
            items.push(item(
                format!("Compare the outputs of the program as it stands ({w})"),
                Action::CompareOutputs(SideKey::AsItStands, w),
                None,
            ));
        }
        // With workloads named, the budget can be set (it judges the rows
        // there are, and measures nothing).
        if !matches!(
            self.speed.group,
            Group::NoFile | Group::NoWorkload | Group::FileError(_)
        ) {
            items.push(self.budget_item());
        }
    }

    /// A verified unit's speed items: Measure this unit's speed, and
    /// Measure again with 31 runs when its rows ask for it.
    fn unit_speed_items(&self, u: usize, items: &mut Vec<Item>) {
        let unit = &self.snapshot.units[u];
        let side = crate::speed::SideKey::Unit(unit.unit.id.clone());
        for w in self.speed.comparable(&side) {
            items.push(item(
                format!("Compare the outputs ({w})"),
                Action::CompareOutputs(side.clone(), w),
                None,
            ));
        }
        if !matches!(
            unit.unit.status,
            harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
        ) {
            return;
        }
        let scanned = |mut it: Item| {
            if it.greyed.is_none() {
                it.greyed = self
                    .facts_gate()
                    .map(|_| "the scan is missing or out of date — Scan the project first".into());
            }
            it
        };
        items.push(scanned(self.act_item(
            "Measure this piece's speed".into(),
            Act::Measure,
            Some(unit),
            None,
        )));
        let side = crate::speed::SideKey::Unit(unit.unit.id.clone());
        let more = self.speed.runs_again(&side);
        if !more.is_empty() {
            items.push(scanned(self.act_item(
                format!(
                    "Measure this piece's speed again with 31 runs ({})",
                    more.join(", ")
                ),
                Act::MeasureMore,
                Some(unit),
                None,
            )));
        }
        // Its speed against the budget: accept it as it is, or stop.
        self.budget_unit_items(&unit.unit.id, items);
        // Make it faster (docs/SPEED-BUDGET-DESIGN.md §4): a model item.
        if let Some(it) = self.faster_item(u) {
            items.push(it);
        }
        // A revision of what is worth knowing of its Rust: a model item too.
        if let Some(it) = self.revise_item(u) {
            items.push(it);
        }
    }

    /// An act item: its argv (or why not), greyed while busy.
    fn act_item(
        &self,
        label: String,
        act: Act,
        unit: Option<&UnitView>,
        attempt: Option<&str>,
    ) -> Item {
        let mut it = item(label, Action::Act(act), act.accel());
        it.model = act.model();
        match self.act_argv(act, unit.map(|u| u.unit.id.as_str()), attempt, None) {
            Ok(p) => it.pending = Some(p),
            Err(why) => it.greyed = Some(why),
        }
        if let Some(why) = self.busy() {
            it.greyed = Some(why);
        }
        it
    }

    /// The Re-check item's gate: only code the harness knows (§4.3).
    fn recheck_gate(&self, u: usize) -> Option<String> {
        let unit = &self.snapshot.units[u];
        if unit.crate_dir.is_none() {
            return Some("the piece has no Rust yet".into());
        }
        if let Some(part) = &unit.report.part_out_of_date {
            return Some(part.words());
        }
        if !unit.report.source_fresh {
            return Some(
                "the C changed since the piece was planned — scan, refresh the plan and review \
                 its diff first"
                    .into(),
            );
        }
        if !self.files.units.get(u).is_some_and(|i| i.known_code) {
            return Some(match unit.report.verdict.state {
                harness_core::status::VerdictState::Present => {
                    "its Rust differs from every recorded try and from what the judge last \
                     checked — restore it, or record it with `harness override` (see Help)"
                        .into()
                }
                _ => "its Rust matches no recorded try and its last check's record is missing — \
                      restore that record (git), or record its Rust with `harness override` (see \
                      Help)"
                    .into(),
            });
        }
        // Only code the View shows (review ENG-4): an internal function or
        // a header shows C source, not the crate.
        if self.pairs_unit.as_deref() != Some(unit.unit.id.as_str()) || self.pairs_digest.is_none()
        {
            return Some(
                "open the piece (or its Rust) first — the cockpit re-checks only code it shows"
                    .into(),
            );
        }
        None
    }

    /// Why an act that replaces or edits the unit crate must wait: the crate
    /// holds code the harness does not know (review SAFE-8, SAFE-9).
    fn unknown_crate(&self, u: usize) -> Option<String> {
        let unit = &self.snapshot.units[u];
        (unit.crate_dir.is_some() && !self.files.units.get(u).is_some_and(|i| i.known_code)).then(
            || {
                format!(
                    "{}'s Rust holds code the harness does not know — record it with `harness \
                     override` or restore it first (see Help)",
                    unit.unit.id
                )
            },
        )
    }

    /// The unit's own items (unit, crate, owned file or function), labelled
    /// with the unit when `labelled`.
    fn unit_items(&self, u: usize, labelled: bool, items: &mut Vec<Item>) {
        let unit = &self.snapshot.units[u];
        let id = unit.unit.id.as_str();
        let of = |text: &str| {
            if labelled {
                format!("{text} ({id})")
            } else {
                text.to_string()
            }
        };
        if unit.verdict.as_ref().is_some_and(|v| !v.checks.is_empty()) {
            items.push(item(of("Show the checks"), Action::ShowChecks, Some("v")));
        }
        // Offered only where there is Rust to check (the cold walk of
        // 2026-12-15: a piece with no Rust listed it first, greyed): its
        // crate on disk, or a state past moving.
        let has_rust = unit.crate_dir.is_some()
            || self
                .files
                .units
                .get(u)
                .is_some_and(|i| !i.state.before_rust() && !i.state.stays_c());
        if has_rust {
            let mut recheck =
                self.act_item(of("Re-check with the judge"), Act::Verify, Some(unit), None);
            if recheck.greyed.is_none() {
                recheck.greyed = self.recheck_gate(u);
            }
            items.push(recheck);
        }
        // Its Rust was accepted by a test program whose check does not count
        // today, and measuring that again is what clears it; or how strong
        // it is could not be measured, and this harness may do better; or the
        // runs of its last measure did not end.
        let still_c = unit.driver == DriverState::Stale
            && !harness_core::allowed::in_rust(&unit.unit)
            && unit.comes_first() == Some(First::Measure);
        if self.files.units.get(u).is_some_and(|i| {
            i.not_measured
                || still_c
                || unit.report.test_program_not_ended.is_some()
                || matches!(
                    i.state,
                    UnitState::Attention(crate::files::Cause::TestProgramCheck {
                        measure: true,
                        ..
                    })
                )
        }) {
            items.push(self.act_item(
                of(Act::MeasureTestProgram.label()),
                Act::MeasureTestProgram,
                Some(unit),
                None,
            ));
        }
        // The tries that can be accepted: not accepted yet, or an earlier
        // Rust of the piece (accepted, then replaced) — the faster or
        // changed try waiting first ([`App::accept_order`]).
        let acceptable: Vec<&str> = accept_order(unit);
        // Accept is confirmed on the attempt, where its code is shown — a
        // unit's view shows the unit crate (review ENG-5): the item opens it.
        match acceptable.as_slice() {
            [] => {}
            [one] => items.push(item(
                match unit.attempt(one) {
                    Some(a) if unit.earlier_rust(a) && labelled => format!(
                        "Go back to {} in {id} (opens it first)",
                        crate::app::short_id(one)
                    ),
                    Some(a) if unit.earlier_rust(a) => {
                        format!("Go back to {} (opens it first)", crate::app::short_id(one))
                    }
                    _ if labelled => format!(
                        "Accept its try {} in {id} (opens it first)",
                        crate::app::short_id(one)
                    ),
                    _ => format!(
                        "Accept its try {} (opens it first)",
                        crate::app::short_id(one)
                    ),
                },
                Action::ChooseAttempt(id.to_string()),
                None,
            )),
            _ => items.push(item(
                of("Choose a try to accept…"),
                Action::ChooseAttempt(id.to_string()),
                None,
            )),
        }
    }

    /// The menu of the selection (see the module docs).
    pub fn menu_items(&self) -> Vec<Item> {
        self.menu_items_on(&self.selection)
    }

    /// The same of row `sel`, selected or not.
    pub(crate) fn menu_items_on(&self, sel: &Selection) -> Vec<Item> {
        let mut items = Vec::new();
        // The View already shows the selected row beside the tree: Open is
        // offered only where it is hidden — one pane, Files showing (pass 1
        // of the 2026-10-18 critique). A directory and the groups also fold.
        if self.layout.single_pane && self.focus == crate::app::Focus::Files {
            items.push(item("Open", Action::Open, None));
        }
        // The project's Next step names a unit: the jump to it.
        if *sel == Selection::Project {
            // The piece to move next, whatever the Next line names first
            // (the run's dialog after the set-up never hides it).
            if let Some(Action::OpenUnit(id)) = self.next_step_past_run().and_then(|n| n.action) {
                items.push(item(format!("Open piece {id}"), Action::OpenUnit(id), None));
            }
            // A program the project map made: how it is run, at any time
            // (the checker's walk of 2026-12-15: flags that gave its check
            // nothing to compare took it out of this menu, and Space on the
            // Next line naming it did nothing). The Next step after the
            // set-up names it while its check is off or compares nothing,
            // and the menu recommends it then.
            if let Some(tool) = self.run_dialog_tool() {
                let mut it = item(
                    format!("{}…", crate::app::typed_ask::run_step(&tool)),
                    Action::RunWith(tool),
                    None,
                );
                if self.running {
                    it.greyed = Some("a command is running (one at a time)".into());
                }
                items.push(it);
            }
        }
        // Fold only on a row that has something under it (the
        // whole-journey check, item 18): never on `Features (none yet)`.
        let has_children = match sel {
            Selection::Units => !self.snapshot.units.is_empty(),
            Selection::Features => !self.features.features.is_empty(),
            Selection::Dir(_) => true,
            _ => false,
        };
        if has_children {
            items.push(item(
                if self.expansion.is_open(sel) {
                    "Fold"
                } else {
                    "Unfold"
                },
                Action::Fold,
                None,
            ));
        }
        let file_state = match sel {
            Selection::File(p) | Selection::Function(p, _) => {
                self.files.file(p).map(|f| f.state.clone())
            }
            _ => None,
        };
        let project = *sel == Selection::Project;
        let is_file = matches!(sel, Selection::File(_));
        // Scan: the project, and a file the scan does not reflect.
        if project
            || (is_file
                && matches!(
                    file_state,
                    Some(FileState::Missing | FileState::Changed | FileState::New)
                ))
        {
            items.push(self.act_item("Scan the project".into(), Act::Scan, None, None));
        }
        let c_changed = self
            .owning_unit(sel)
            .is_some_and(|u| !self.snapshot.units[u].report.source_fresh);
        if project || (is_file && file_state == Some(FileState::NotInPlan)) || c_changed {
            let mut it = self.act_item(self.plan_label().into(), Act::Plan, None, None);
            if it.greyed.is_none() {
                it.greyed = self.facts_gate();
            }
            items.push(it);
        }
        if project || is_file {
            let mut it = self.act_item(
                "Find risky patterns in the C".into(),
                Act::Detect,
                None,
                None,
            );
            if it.greyed.is_none() {
                it.greyed = self.facts_gate();
            }
            items.push(it);
        }
        // The person's features (docs/FEATURES-DESIGN.md §8.5).
        let on_features = project || matches!(sel, Selection::Features | Selection::Feature(_));
        let scenarios = match &self.snapshot.features {
            harness_core::features::FeatureSnapshot::Valid { features, .. } => {
                features.scenarios.len()
            }
            _ => 0,
        };
        if on_features {
            let name = crate::app::features_edit::editor_name(&self.features_editor());
            let has_file = !matches!(
                self.snapshot.features,
                harness_core::features::FeatureSnapshot::None
            );
            if self.features_draft.is_some() {
                items.push(item(
                    "Continue my features draft",
                    Action::EditFeatures,
                    None,
                ));
                items.push(item(
                    "Discard my features draft",
                    Action::DiscardFeaturesDraft,
                    None,
                ));
            } else if has_file {
                items.push(item(
                    format!("Edit the features file (in {name})"),
                    Action::EditFeatures,
                    None,
                ));
            } else if self.takes_features() {
                items.push(item(
                    format!("Write your features file (in {name})"),
                    Action::EditFeatures,
                    None,
                ));
            }
            // Both draft items too: a save or a discard must not race a
            // running command (review C9).
            for it in items.iter_mut().filter(|it| {
                matches!(
                    it.action,
                    Action::EditFeatures | Action::DiscardFeaturesDraft
                )
            }) {
                if self.running {
                    it.greyed = Some("a command is running (one at a time)".into());
                }
            }
        }
        if on_features && scenarios > 0 {
            let mut it = self.act_item("Map the features".into(), Act::MapFeatures, None, None);
            if it.greyed.is_none() {
                it.greyed = self
                    .facts_gate()
                    .map(|_| "the scan is missing or out of date — Scan the project first".into());
            }
            items.push(it);
        }
        // Every piece the program as it stands has left behind, in one go:
        // offered only while there is one (`harness verify --behind`).
        if project || *sel == Selection::Features {
            let n = self.behind_pieces().len();
            if n > 0 {
                items.push(self.act_item(recheck_behind_label(n), Act::RecheckBehind, None, None));
            }
        }
        if matches!(sel, Selection::Speed) {
            // Speed's Next step names a piece (over the budget, or slower
            // and not accepted): the jump to it.
            if let Some(Action::OpenUnit(id)) = self.advice(sel).and_then(|n| n.action) {
                items.push(item(format!("Open piece {id}"), Action::OpenUnit(id), None));
            }
            self.speed_items(&mut items);
        }
        // The whole program on real inputs: on its own row, and on the tool
        // row once there is a plan; greyed with the way out until it can
        // run.
        let on_inputs = matches!(sel, Selection::Inputs);
        if on_inputs {
            // Its Next step may name a piece, the one behind the first
            // difference or the first accepted one whose C was in the
            // program: the jump to it.
            if let Some(Action::OpenUnit(id)) = self.advice(sel).and_then(|n| n.action) {
                items.push(item(format!("Open piece {id}"), Action::OpenUnit(id), None));
            }
        }
        if on_inputs || (project && !self.snapshot.units.is_empty()) {
            items.push(self.act_item(
                Act::CheckInputs.label().into(),
                Act::CheckInputs,
                None,
                None,
            ));
            // Both programs built for the person's own tests: beside the
            // check, greyed exactly when it is, in its words.
            items.push(self.act_item(
                Act::BuildPrograms.label().into(),
                Act::BuildPrograms,
                None,
                None,
            ));
        }
        // The finished program written to a folder: on its own row (greyed
        // with what is missing until the program is finished), and on the
        // tool row once it can be written.
        let on_program = matches!(sel, Selection::RustProgram);
        if on_program || (project && self.rust_program_row() != crate::rust_program::Row::NotYet) {
            items.push(self.act_item(
                Act::WriteProgram.label().into(),
                Act::WriteProgram,
                None,
                None,
            ));
        }
        let owner = self.owning_unit(sel);
        match sel {
            Selection::File(_) | Selection::Function(..) => {
                if let Some(u) = owner {
                    let id = self.snapshot.units[u].unit.id.clone();
                    items.push(item(format!("Open piece {id}"), Action::OpenUnit(id), None));
                    self.unit_items(u, true, &mut items);
                }
            }
            Selection::Unit(_) | Selection::Crate(_) => {
                if let Some(u) = owner {
                    // The pieces that call it, out of date because its Rust
                    // changed: the tool row's one Re-check of every piece
                    // behind when it takes them all, else the way to each
                    // one's own Re-check.
                    if matches!(sel, Selection::Unit(_)) {
                        let id = self.snapshot.units[u].unit.id.clone();
                        if self.callers_recheck_together(&id) {
                            let n = self.behind_pieces().len();
                            items.push(self.act_item(
                                recheck_behind_label(n),
                                Act::RecheckBehind,
                                None,
                                None,
                            ));
                        } else {
                            for id in self.callers_to_recheck(&id) {
                                items.push(item(
                                    format!("Open piece {id}"),
                                    Action::OpenUnit(id),
                                    None,
                                ));
                            }
                        }
                    }
                    self.unit_items(u, false, &mut items);
                    // The way out of a question nobody answers.
                    if matches!(sel, Selection::Unit(_)) {
                        self.drop_items(u, None, &mut items);
                    }
                }
            }
            _ => {}
        }
        // After the unit's own items: its speed (docs/PERF-DESIGN.md §3.11).
        if let (Selection::Unit(_), Some(u)) = (sel, owner) {
            self.unit_speed_items(u, &mut items);
        }
        if let (Selection::Crate(_) | Selection::Attempt(..), Some(_)) = (sel, owner) {
            let mut it = item("Hand edit", Action::HandEdit, Some("e"));
            // (`hand_edit_target` refuses a unit crate of unknown code.)
            if let Err(why) = self.hand_edit_target() {
                it.greyed = Some(why);
            }
            items.push(it);
        }
        if let (Selection::Attempt(_, id), Some(u)) = (sel, owner) {
            self.attempt_items(u, id, &mut items);
        }
        // The kept hand edit.
        if let Some(k) = self.kept_edits.last() {
            let here = match sel {
                Selection::Project => true,
                Selection::Unit(id) | Selection::Crate(id) | Selection::Attempt(id, _) => {
                    *id == k.unit
                }
                _ => false,
            };
            if here {
                let mut cont = item(
                    format!("Continue my kept hand edit ({})", k.unit),
                    Action::ContinueKept,
                    Some("E"),
                );
                cont.greyed = self.busy();
                items.push(cont);
                // Never while a command runs: it may be the override
                // recording this very edit (review SAFE-7).
                let mut discard = item("Discard my kept hand edit", Action::DiscardKept, None);
                discard.greyed = self
                    .running
                    .then(|| "a command is running (one at a time)".to_string());
                items.push(discard);
            }
        }
        // Model work that happens in chat.
        let migratable = |u: &UnitView| {
            let s = crate::files::unit_state(u);
            s.before_rust() || s == UnitState::Failing
        };
        let offer_migrate = match sel {
            Selection::Project => self.snapshot.units.iter().any(migratable),
            Selection::Unit(_) => owner.is_some_and(|u| migratable(&self.snapshot.units[u])),
            _ => false,
        };
        // A unit whose test program is missing or out of date: Make the test
        // program first, and Migrate greyed saying so (§9.4).
        let needs_driver = match sel {
            Selection::Unit(_) => owner
                .and_then(|u| self.files.units.get(u))
                .is_some_and(|i| i.state.needs_test_program()),
            _ => false,
        };
        // Its test program's hand-off, posed here, waits for the answer the
        // person writes in its file: asked again once written (its Next
        // line, and Space).
        let driver_awaits = match sel {
            Selection::Unit(_) => owner.is_some_and(|u| {
                self.snapshot.units[u].driver_attempts.iter().any(|d| {
                    self.awaiting
                        .iter()
                        .any(|aw| aw.attempt.as_deref() == Some(d.id.as_str()))
                })
            }),
            _ => false,
        };
        // The piece holding main while it cannot move yet: Migrate greyed
        // with what is in the way (it moves last). A piece that calls others
        // moves like any other (docs/BEYOND-LEAVES-DESIGN.md §5).
        // So does a piece whose C uses what the rules cannot grant, in the
        // sentence `harness migrate` refuses it with (DECISIONS 2026-11-28).
        let start = match sel {
            Selection::Unit(_) => owner.and_then(|u| self.snapshot.units.get(u)?.program_start()),
            _ => None,
        };
        let stays_c = match sel {
            Selection::Unit(_) => owner
                .and_then(|u| self.files.units.get(u))
                .filter(|i| i.state == UnitState::MovesLast)
                .and_then(|_| start?.why_not())
                .or_else(|| owner.and_then(|u| self.snapshot.units.get(u)?.cannot_move.clone())),
            _ => None,
        };
        // The piece holding main of a tool the project map made: how its
        // program is run (its whole-program check), at any time.
        if let Some(tool) = start.and_then(|_| self.mapped_tool()) {
            let mut it = item(
                format!("{}…", crate::app::typed_ask::run_step(&tool)),
                Action::RunWith(tool),
                None,
            );
            if self.running {
                it.greyed = Some("a command is running (one at a time)".into());
            }
            items.push(it);
        }
        // With the chat off, the reason names the command line's way.
        // The chat proposes the features or a workload (§9.6).
        self.proposal_items(sel, &mut items);
        // The chat fixes a file whose scenarios cannot run (§14.3).
        self.fix_items(sel, &mut items);
        let chat_off = |gen_driver: bool| {
            self.chat_off_way(gen_driver)
                .or_else(|| self.chat_unavailable())
        };
        let draft = || {
            (!self.chat.input.is_empty())
                .then(|| "the chat has a draft — send or clear it first".to_string())
        };
        self.check_chat_item(&mut items);
        // Asked for its test program, the model answered that none can
        // check it: it stays C, Migrate greyed saying so, and asking again
        // stays offered — the way out.
        let untestable = match sel {
            Selection::Unit(_) => owner
                .and_then(|u| self.files.units.get(u))
                .is_some_and(|i| i.state == UnitState::NoTestPossible),
            _ => false,
        };
        // The piece holding main has no test program, in every state: the
        // item is there, greyed, saying why (it is checked as the whole
        // program).
        if start.is_some() && (offer_migrate || stays_c.is_some()) {
            let mut it = item(
                "Make the test program — ask in chat",
                Action::GenDriver,
                None,
            );
            it.model = true;
            it.greyed = Some(crate::files::NO_TEST_PROGRAM_FOR_START.into());
            items.push(it);
        } else if needs_driver || untestable || stays_c.is_some() || driver_awaits {
            let mut it = item(
                if driver_awaits {
                    "Make the test program again — ask in chat"
                } else {
                    "Make the test program — ask in chat"
                },
                Action::GenDriver,
                None,
            );
            it.model = true;
            it.greyed = stays_c.clone().or_else(|| chat_off(true)).or_else(draft);
            items.push(it);
        }
        if offer_migrate || untestable || stays_c.is_some() {
            let mut it = item("Migrate — ask in chat", Action::Migrate, None);
            it.model = true;
            it.greyed = if let Some(why) = &stays_c {
                Some(why.clone())
            } else if untestable {
                Some(NO_TEST_POSSIBLE_GREY.into())
            } else if let Some(why) = owner
                .and_then(|u| self.snapshot.units.get(u))
                .filter(|_| needs_driver)
                .and_then(|u| u.no_new_rust())
            {
                Some(why)
            } else if needs_driver {
                // Never the chat's item while the chat cannot be used
                // (the whole-journey check, item 13).
                // In words: the command for a terminal is on the `i` card.
                Some(match self.chat_unavailable() {
                    Some(_) => "it has no test program yet — make one first".into(),
                    None => "it has no test program yet — Make the test program first".into(),
                })
            } else {
                chat_off(false).or_else(draft)
            };
            items.push(it);
        }
        // The last run's report, on the tool row, once a run left a record
        // (not while one is on).
        if project && self.plan_run.is_none() && self.plan_report.is_some() {
            items.push(item(
                crate::app::plan_report::ITEM,
                Action::PlanReport,
                None,
            ));
        }
        // Every piece checked elsewhere, re-checked here in one
        // go, on the tool row (two or more: one keeps its own Re-check).
        let here = self.recheck_here_offered();
        // Neither run is offered while the project cannot be read: both go
        // by it.
        let read = self.unread().is_none();
        if project && here > 0 && read {
            let mut it = item(
                crate::app::recheck_run::recheck_here_words(here),
                Action::RecheckHere,
                None,
            );
            it.greyed = self.busy().or_else(|| self.question_open_refusal());
            items.push(it);
        }
        // Run the plan, on the tool row (docs/RUN-THE-PLAN-DESIGN.md).
        let run_pieces = self.plan_run_offered();
        if project && run_pieces > 0 && read {
            let mut it = item(crate::app::plan_run::ITEM, Action::RunPlan, None);
            it.model = true;
            it.greyed = self
                .chat_unavailable()
                .or_else(|| self.busy())
                .or_else(|| self.question_open_refusal());
            items.push(it);
        }
        let chat_off = self.chat_unavailable();
        if self.chat_on {
            let mut it = item("Ask a question — ask in chat", Action::AskChat, None);
            it.model = true;
            it.greyed = chat_off;
            items.push(it);
        }
        // Housekeeping last: after what the row is for.
        items.push(reread_item());
        if self.running {
            items.push(item(
                "Cancel the running command",
                Action::Cancel,
                Some("x"),
            ));
        }
        // The chat answers this piece's question: what would start a
        // command (or an editor) on it waits; reading stays free.
        if let Some(u) = owner {
            for it in &mut items {
                if let Some(why) = self.chat_answers_item(u, &it.action) {
                    it.greyed = Some(why);
                }
            }
        }
        // While the plan runs, the person's own acts wait; reading and
        // moving stay free.
        if self.plan_run.is_some() {
            for it in &mut items {
                if starts_something(&it.action) {
                    it.greyed = Some(self.plan_running().into());
                }
            }
        }
        // Likewise while the pieces are re-checked.
        if self.recheck_run.is_some() {
            for it in &mut items {
                if starts_something(&it.action) {
                    it.greyed = Some(self.recheck_running().into());
                }
            }
        }
        // Model-backed items last, under the separator.
        items.sort_by_key(|i| i.model);
        items
    }

    /// "Check the chat's connection…" while Claude Code was not found or its
    /// check failed, is not signed in or stopped: the walk-through again
    /// (docs/CHAT-PANE-DESIGN.md §1.6).
    pub(crate) fn check_chat_item(&self, items: &mut Vec<Item>) {
        if self.chat_on && self.chat.problem.is_some() {
            items.push(item(
                "Check the chat's connection…",
                Action::CheckChat,
                None,
            ));
        }
    }

    fn attempt_items(&self, u: usize, id: &str, items: &mut Vec<Item>) {
        let unit = &self.snapshot.units[u];
        let Some(a) = unit.attempt(id) else {
            return;
        };
        let r = &a.record;
        let finished = r.outcome != "in-progress";
        if a.verdict.as_ref().is_some_and(|v| !v.checks.is_empty()) {
            items.push(item("Show the checks", Action::ShowChecks, Some("v")));
        }
        // Accept: a green attempt (greyed when it cannot be promoted now).
        if r.outcome == "green" {
            let replace =
                r.promoted || matches!(unit.report.status.as_str(), "verified" | "merged");
            let label = if unit.earlier_rust(a) {
                // An earlier Rust of the piece: the same replace, under the
                // name that says what it does (docs/SPEED-BUDGET-DESIGN.md
                // §4, "Going back").
                format!("Go back to {}", crate::app::short_id(id))
            } else if replace {
                format!(
                    "Accept {} in place of the Rust in use",
                    crate::app::short_id(id)
                )
            } else {
                format!("Accept {}", crate::app::short_id(id))
            };
            let mut accept = self.act_item(label, Act::Accept, Some(unit), Some(id));
            if accept.greyed.is_none() {
                accept.greyed = self.unknown_crate(u);
            }
            items.push(accept);
        }
        if self.diff_available(unit, a) {
            items.push(item(
                "Compare with the accepted try",
                Action::Compare,
                Some("d"),
            ));
        }
        if a.is_human() {
            return;
        }
        // A speed try that did not come back green: one more round, or the
        // piece's speed accepted as it is (docs/SPEED-BUDGET-DESIGN.md §4).
        if unit.failed_speed_try().is_some_and(|f| f.record.id == id) {
            if let Some(it) = self.faster_item(u) {
                items.push(it);
            }
            self.budget_unit_items(&unit.unit.id, items);
        }
        // Model-backed.
        if finished {
            let mut it = item("Modify with a note", Action::Modify, Some("m"));
            it.model = true;
            match self.act_argv(Act::Modify, Some(&unit.unit.id), Some(id), Some("-")) {
                Ok(_) => it.greyed = self.busy(),
                Err(why) => it.greyed = Some(why),
            }
            items.push(it);
        }
        // Retry: never offered for a blind `external` hand-off.
        if !crate::app::blind(r) {
            items.push(self.act_item("Retry".into(), Act::Retry, Some(unit), Some(id)));
        }
        if self
            .awaiting
            .iter()
            .any(|aw| aw.attempt.as_deref() == Some(id))
        {
            items.push(self.act_item("Resume".into(), Act::Resume, Some(unit), Some(id)));
        }
        if !finished {
            self.drop_items(u, Some(id), items);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, app_of, strs};
    use crate::app::{Command, Mode};
    use crate::tree::Expansion;

    /// Every node of the app's tree, everything unfolded.
    fn every_node(app: &mut App) -> Vec<Selection> {
        let seen;
        loop {
            let rows: Vec<Selection> = app
                .rows
                .iter()
                .filter_map(|r| r.selection().cloned())
                .collect();
            let closed: Vec<Selection> = app
                .rows
                .iter()
                .filter(|r| r.expandable && !r.open)
                .filter_map(|r| r.selection().cloned())
                .collect();
            if closed.is_empty() {
                seen = rows;
                break;
            }
            for sel in closed {
                app.expansion.set(&sel, true);
            }
            app.select(Selection::Units);
            app.select(Selection::Project);
            app.rows = crate::tree::rows(
                &app.snapshot,
                &app.files,
                &app.features,
                &app.walk,
                &app.expansion,
            );
        }
        seen
    }

    fn labels(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .map(|i| match &i.greyed {
                Some(_) => format!("({})", i.label),
                None => i.label.clone(),
            })
            .collect()
    }

    /// §4.2, the table: the items of each node of the tractor case. The
    /// View shows the selected row already, so no Open; Re-read the project
    /// comes after what the row is for (pass 1 of the 2026-10-18 critique).
    #[test]
    fn the_items_fit_each_node() {
        let mut app = app("menutable");
        let mut at = |sel: Selection| {
            app.select(sel);
            labels(&app.menu_items())
        };
        assert_eq!(
            at(Selection::Project),
            [
                "Scan the project",
                "Refresh the plan",
                "Find risky patterns in the C",
                // Greyed: this project's whole-program check is off.
                "(Check on real inputs)",
                "(Build both programs for your own tests)",
                "Re-read the project"
            ]
        );
        // The source folder starts folded once the project has units.
        assert_eq!(
            at(Selection::Dir("test_case".into())),
            ["Unfold", "Re-read the project"]
        );
        assert_eq!(
            at(Selection::File("test_case/src/lib.c".into())),
            [
                "Find risky patterns in the C",
                "Open piece u-lib",
                "Show the checks (u-lib)",
                "Re-check with the judge (u-lib)",
                // a-28d8 was accepted once and replaced since: an earlier
                // Rust, offered as Go back (docs/SPEED-BUDGET-DESIGN.md §4).
                "Go back to a-28d8 in u-lib (opens it first)",
                "Re-read the project"
            ]
        );
        assert_eq!(
            at(Selection::File("test_case/include/lib.h".into())),
            ["Find risky patterns in the C", "Re-read the project"]
        );
        assert_eq!(
            at(Selection::Unit("u-lib".into())),
            [
                "Show the checks",
                "Re-check with the judge",
                "Go back to a-28d8 (opens it first)",
                // Greyed: no workloads file yet.
                "(Measure this piece's speed)",
                "Re-read the project"
            ]
        );
        assert_eq!(
            at(Selection::Crate("u-lib".into())),
            [
                "Show the checks",
                "Re-check with the judge",
                "Go back to a-28d8 (opens it first)",
                "Hand edit",
                "Re-read the project"
            ]
        );
        assert_eq!(
            at(Selection::Attempt("u-lib".into(), "a-13c941dfff95".into())),
            [
                "Hand edit",
                "Show the checks",
                "Accept a-13c9 in place of the Rust in use",
                "Re-read the project",
                "Modify with a note"
            ]
        );
        assert_eq!(
            at(Selection::Attempt("u-lib".into(), "a-28d8ddc411f9".into())),
            [
                "Hand edit",
                "Show the checks",
                "Go back to a-28d8",
                "Compare with the accepted try",
                "Re-read the project",
                "Modify with a note"
            ]
        );
        assert_eq!(
            at(Selection::Attempt("u-lib".into(), "a-d2e5513cdfa6".into())),
            [
                "Hand edit",
                "Show the checks",
                "Compare with the accepted try",
                "Re-read the project",
                "Modify with a note"
            ]
        );
        // One pane, Files showing: the View is hidden, so Open comes back.
        app.layout.single_pane = true;
        app.select(Selection::Unit("u-lib".into()));
        assert_eq!(labels(&app.menu_items())[0], "Open");
        app.focus = crate::app::Focus::View;
        assert!(!labels(&app.menu_items()).contains(&"Open".to_string()));
    }

    /// Pass 1 of the 2026-10-18 critique: the menu opens on the Next step's
    /// item, first and focused, its reason beside it; a greyed item never
    /// moves, and keeps its reason.
    #[test]
    fn the_menu_opens_on_the_next_step() {
        let mut app = app("menunext");
        // A planned unit: Migrate — ask in chat first, though it uses a
        // model, with "no Rust yet" as its reason.
        let plan = app.config.target.join("migration/plan.toml");
        let text = std::fs::read_to_string(&plan).unwrap();
        std::fs::write(
            &plan,
            text.replace("status = \"verified\"", "status = \"pending\""),
        )
        .unwrap();
        // No attempt, no verdict, no Rust: planned.
        let dir = app.config.target.join("migration/units/u-lib");
        for d in ["attempts", "u_lib_rs"] {
            std::fs::remove_dir_all(dir.join(d)).unwrap();
        }
        for f in [
            "oracle-latest.json",
            "oracle-last-green.json",
            "oracle-latest.md",
        ] {
            std::fs::remove_file(dir.join(f)).unwrap();
        }
        assert!(app.reload(true));
        // A chat that can start (its binaries found).
        app.chat_on = true;
        app.chat.bins = Ok(crate::chat::runtime::Binaries {
            claude: "/bin/sh".into(),
            mcp: "/bin/sh".into(),
        });
        app.select(Selection::Unit("u-lib".into()));
        // Its test program passed before a rule of today's: measured again
        // first, which asks no model, never made anew.
        let next = app.advice(&app.selection).expect("a Next step");
        assert_eq!(next.action, Some(Action::Act(Act::MeasureTestProgram)));
        assert_eq!(
            next.text,
            "Measure its test program again — no model is asked"
        );
        let why = next.card.expect("why, on the card");
        assert!(why.contains("with the memory checker on"), "{why}");
        app.open_menu();
        let crate::app::Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert_eq!(m.items[m.focus].label, "Measure its test program again");
        assert_eq!(m.items[m.focus].greyed, None);
        let migrate = m.items.iter().find(|i| i.label == "Migrate — ask in chat");
        assert_eq!(
            migrate.and_then(|i| i.greyed.as_deref()),
            Some("its test program is out of date — Measure its test program again first")
        );
        app.mode = crate::app::Mode::Normal;
        crate::app::asks::tests::test_program_checked_today(&app.config.target, "u-lib");
        assert!(app.reload(true));
        let next = app.advice(&app.selection).expect("a Next step");
        assert_eq!(next.action, Some(Action::Migrate), "{}", next.text);
        assert!(next.text.starts_with("no Rust yet — "), "{}", next.text);
        app.open_menu();
        let crate::app::Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert_eq!(m.items[0].label, "Migrate — ask in chat");
        assert_eq!(m.focus, 0);
        assert_eq!(m.reason.as_deref(), Some("no Rust yet"));
        // No Rust to check: no Re-check at all (the cold walk of
        // 2026-12-15: a piece with no Rust listed it first, greyed).
        assert!(
            !m.items.iter().any(|i| i.label == "Re-check with the judge"),
            "{:?}",
            m.items
        );
        // The chat off: Migrate is greyed, so nothing is recommended.
        app.mode = crate::app::Mode::Normal;
        app.chat.bins = Err("no `claude` on PATH".into());
        app.open_menu();
        let crate::app::Mode::Menu(m) = &app.mode else {
            panic!("a menu")
        };
        assert!(m.reason.is_none());
        assert_ne!(m.items[0].action, Action::Migrate);
        assert_eq!(reason_of("no Rust yet — ask the chat"), "no Rust yet");
        assert_eq!(
            reason_of("write your features: press Enter"),
            "write your features: press Enter"
        );
    }

    /// Model-backed items come last, under the separator; a greyed item
    /// says why in the footer and never spawns.
    #[test]
    fn model_items_come_last_and_greyed_items_explain_themselves() {
        let mut app = app("menuorder");
        app.running = true;
        app.select(Selection::Attempt("u-lib".into(), "a-13c941dfff95".into()));
        let items = app.menu_items();
        let first_model = items.iter().position(|i| i.model).unwrap();
        assert!(items[first_model..].iter().all(|i| i.model));
        assert!(items.iter().any(|i| i.action == Action::Cancel));
        app.open_menu();
        let Mode::Menu(m) = &app.mode else { panic!() };
        let greyed = m.items.iter().position(|i| i.greyed.is_some()).unwrap();
        if let Mode::Menu(m) = &mut app.mode {
            m.focus = greyed;
        }
        assert_eq!(
            app.on_key(
                ratatui::crossterm::event::KeyEvent::from(
                    ratatui::crossterm::event::KeyCode::Enter
                ),
                std::time::Instant::now()
            ),
            Command::None
        );
        let Mode::Menu(m) = &app.mode else {
            panic!("the menu stays open")
        };
        assert!(m
            .footer
            .as_deref()
            .unwrap()
            .contains("a command is running"));
    }

    /// With no piece behind the program as it stands (here: no features
    /// file), the one Re-check of them all is not offered, and its argv is
    /// refused; its words say the count, singular and plural.
    #[test]
    fn the_recheck_of_the_pieces_behind_is_offered_only_when_one_is() {
        let mut app = app("nobehind");
        assert!(app.behind_pieces().is_empty());
        let behind = Action::Act(Act::RecheckBehind);
        for sel in [Selection::Project, Selection::Features] {
            app.select(sel.clone());
            assert!(
                !app.menu_items().iter().any(|i| i.action == behind),
                "{sel:?}: {:?}",
                labels(&app.menu_items())
            );
        }
        assert!(app.act_argv(Act::RecheckBehind, None, None, None).is_err());
        assert_eq!(
            recheck_behind_label(1),
            "Re-check the 1 piece not yet checked"
        );
        assert_eq!(
            recheck_behind_label(3),
            "Re-check the 3 pieces not yet checked"
        );
        assert_eq!(
            crate::app::recheck_behind_next(3),
            "Re-check the 3 pieces not yet checked"
        );
    }

    fn find(app: &App, action: &Action) -> Item {
        app.menu_items()
            .into_iter()
            .find(|i| i.action == *action)
            .unwrap_or_else(|| panic!("no {action:?} in {:?}", labels(&app.menu_items())))
    }

    /// Review SAFE-8, SAFE-9: with the unit crate changed outside the
    /// harness, Accept (which would replace it) and a hand edit of it (which
    /// would record it all as a human's) wait until it is recorded or
    /// restored. Review ENG-4: Re-check needs the unit's code on screen.
    #[test]
    fn unknown_code_is_never_replaced_or_relabelled() {
        let mut app = app("unknownmenu");
        let logic = app.snapshot.units[0]
            .crate_dir
            .clone()
            .unwrap()
            .join("src/logic.rs");
        let text = std::fs::read_to_string(&logic).unwrap();
        std::fs::write(&logic, format!("{text}\n// someone\n")).unwrap();
        assert!(app.reload(true));
        app.select(Selection::Attempt("u-lib".into(), "a-13c941dfff95".into()));
        let accept = find(&app, &Action::Act(crate::app::Act::Accept));
        assert!(accept.greyed.unwrap().contains("does not know"));
        app.select(Selection::Crate("u-lib".into()));
        assert!(find(&app, &Action::HandEdit)
            .greyed
            .unwrap()
            .contains("does not know"));
        std::fs::write(&logic, &text).unwrap();
        assert!(app.reload(true));
        assert_eq!(find(&app, &Action::HandEdit).greyed, None);
        // An internal function shows C source: Re-check waits for the unit.
        app.select(Selection::Function(
            "test_case/src/lib.c".into(),
            "test_case/src/lib.c::get_bits".into(),
        ));
        let recheck = find(&app, &Action::Act(crate::app::Act::Verify));
        assert!(recheck.greyed.unwrap().contains("open the piece"));
        app.select(Selection::Unit("u-lib".into()));
        assert_eq!(
            find(&app, &Action::Act(crate::app::Act::Verify)).greyed,
            None
        );
    }

    /// Review ENG-5: Accept from a unit opens the attempt first (where its
    /// code is shown); review SAFE-7: Discard waits while a command runs.
    #[test]
    fn unit_accept_opens_the_attempt_and_discard_waits() {
        let mut app = app("unitaccept");
        let ledger = harness_core::ledger::Ledger::new(&app.config.target);
        let dir = harness_core::attempts::attempt_dir(&ledger, "u-lib", "a-28d8ddc411f9");
        let mut r = harness_core::attempts::AttemptRecord::load(&dir).unwrap();
        r.promoted = false;
        r.store(&dir).unwrap();
        // An earlier green attempt whose last turn is not green: not
        // acceptable — the jump must skip it as the menu does (ENG-5).
        let first = harness_core::attempts::attempt_dir(&ledger, "u-lib", "a-13c941dfff95");
        let mut r = harness_core::attempts::AttemptRecord::load(&first).unwrap();
        r.promoted = false;
        r.turns.last_mut().unwrap().result = "oracle".into();
        r.store(&first).unwrap();
        assert!(app.reload(true));
        app.select(Selection::Unit("u-lib".into()));
        let it = app
            .menu_items()
            .into_iter()
            .find(|i| i.label.starts_with("Accept its try a-28d8"))
            .expect("the piece's Accept");
        assert_eq!(it.action, Action::ChooseAttempt("u-lib".into()));
        assert!(
            it.pending.is_none(),
            "nothing is accepted from the piece's view"
        );
        app.choose(&it);
        assert_eq!(
            app.selection,
            Selection::Attempt("u-lib".into(), "a-28d8ddc411f9".into())
        );
        app.edit_staged("u-lib".into(), "/tmp/d/stage".into(), "/tmp/d".into());
        app.mode = Mode::Normal;
        app.select(Selection::Project);
        app.running = true;
        assert!(find(&app, &Action::DiscardKept).greyed.is_some());
    }

    /// Second fix pass, ENG-6: a missing file counts once in the greyed
    /// reason too; NEW-10: an owned header with no function shows its
    /// source, and Re-check waits for the unit.
    #[test]
    fn counts_and_owned_headers() {
        let mut app = app("countsmenu");
        std::fs::remove_file(app.config.target.join("test_case/include/lib.h")).unwrap();
        assert!(app.reload(true));
        let plan = find(&app, &Action::Act(crate::app::Act::Plan));
        assert_eq!(
            plan.greyed.as_deref(),
            Some("1 file changed or new since the scan — scan first")
        );
        let mut app = crate::app::tests::app("ownedhmenu");
        let p = app.config.target.join("migration/plan.toml");
        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(
            &p,
            text.replace(
                "files = [\"test_case/src/lib.c\"]",
                "files = [\"test_case/src/lib.c\", \"test_case/include/lib.h\"]",
            ),
        )
        .unwrap();
        assert!(app.reload(true));
        app.select(Selection::File("test_case/include/lib.h".into()));
        assert!(app.source.is_some(), "its source, not an empty pairs view");
        let recheck = find(&app, &Action::Act(crate::app::Act::Verify));
        assert!(recheck.greyed.unwrap().contains("open the piece"));
    }

    /// No recommendation when the Next line has nothing to do: nothing
    /// moves up and no "↳ recommended:" line is drawn ("recommended: nothing
    /// to do" stood under an act the line did not ask for, the cold walk of
    /// 2026-12-15).
    #[test]
    fn nothing_to_do_recommends_nothing() {
        let act = Action::Act(crate::app::Act::WriteProgram);
        let items = || {
            vec![
                item("Other", Action::ShowChecks, None),
                item("Write", act.clone(), None),
            ]
        };
        for text in [
            "Nothing to do — write it again after a change, if you like",
            "nothing to do here",
        ] {
            let advice = crate::next::Advice {
                text: text.into(),
                action: Some(act.clone()),
                ..Default::default()
            };
            let mut list = items();
            assert_eq!(recommend(&mut list, Some(&advice)), None, "{text}");
            assert_eq!(list[0].label, "Other", "{text}");
        }
        // A finished line, and an idle row's: none either.
        let done = crate::next::Advice {
            text: crate::next::FINISHED_LEAD.into(),
            action: Some(act.clone()),
            ..Default::default()
        };
        assert_eq!(recommend(&mut items(), Some(&done)), None);
        // A step to do: moved up, with its reason.
        let step = crate::next::Advice {
            text: "Write the Rust program to a folder".into(),
            action: Some(act.clone()),
            ..Default::default()
        };
        let mut list = items();
        assert_eq!(
            recommend(&mut list, Some(&step)).as_deref(),
            Some("Write the Rust program to a folder")
        );
        assert_eq!(list[0].label, "Write");
    }

    /// Mutation-checked rules, over every node of both committed targets:
    /// no tree path ever enters an argv; a greyed item never spawns; Modify
    /// always carries `--provider=`.
    #[test]
    fn no_tree_path_in_any_argv_and_greyed_items_never_spawn() {
        for (rel, tag) in [
            (crate::testutil::READ_SCALEFACTORS, "menuprop"),
            ("targets/zopfli", "menupropz"),
        ] {
            let mut app = app_of(rel, tag);
            app.expansion = Expansion::default();
            let nodes = every_node(&mut app);
            assert!(nodes.len() > 5, "{rel}: {nodes:?}");
            let paths: Vec<String> = app
                .files
                .files
                .iter()
                .map(|f| f.path.clone())
                .chain(nodes.iter().filter_map(|n| match n {
                    Selection::Dir(d) => Some(d.clone()),
                    _ => None,
                }))
                .collect();
            let mut acts = 0;
            // Busy too: every act greyed "busy", and choosing it never opens
            // a dialog (with nothing busy, most greyed items would not open one
            // anyway).
            let busy = harness_core::ledger::Holder {
                pid: std::process::id(),
                command: "verify u-x".into(),
                started: String::new(),
            };
            for sel in &nodes {
                app.select(sel.clone());
                app.holder = Some(busy.clone());
                for it in app.menu_items() {
                    if matches!(it.action, Action::Act(_)) {
                        assert!(
                            it.greyed.is_some(),
                            "{sel:?} {}: not greyed while busy",
                            it.label
                        );
                        let before = app.mode.clone();
                        assert_eq!(app.choose(&it), Command::None);
                        assert!(!matches!(app.mode, Mode::Dialog(_)), "{sel:?} {}", it.label);
                        app.mode = before;
                    }
                }
                app.holder = None;
            }
            for sel in &nodes {
                app.select(sel.clone());
                for it in app.menu_items() {
                    if let Some(p) = &it.pending {
                        acts += 1;
                        for arg in strs(&p.argv) {
                            for path in &paths {
                                assert!(
                                    !arg.contains(path.as_str()),
                                    "{sel:?} {}: {arg} holds {path}",
                                    it.label
                                );
                            }
                        }
                    }
                    if it.greyed.is_some() {
                        let before = app.mode.clone();
                        assert_eq!(app.choose(&it), Command::None, "{sel:?} {}", it.label);
                        assert!(!matches!(app.mode, Mode::Dialog(_)), "{sel:?} {}", it.label);
                        app.mode = before;
                    }
                }
                if let Selection::Attempt(u, a) = sel {
                    if let Ok(p) =
                        app.act_argv(crate::app::Act::Modify, Some(u), Some(a), Some("x"))
                    {
                        assert!(strs(&p.argv).iter().any(|s| s.starts_with("--provider=")));
                    }
                }
            }
            assert!(acts > 3, "{rel}: the property saw acts");
        }
    }
}
