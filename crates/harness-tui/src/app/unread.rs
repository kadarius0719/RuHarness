//! While the project cannot be read (its `harness.toml` saved with a
//! mistake, a damaged plan file): the last read failed, and the cockpit
//! shows the project as it was last read ([`App::on_loaded`] keeps it, and
//! the reason). It lasts until a read succeeds: the person's `g`, the one
//! after a command's end, and those the cockpit makes by itself about every
//! two seconds ([`App::tick`]): while a command runs, while a run waits for
//! the project, while a hand-off waits for its answer (the person's or the
//! chat's), and while a request the chat made since the project could not be
//! read is kept ([`super::asks::Asks::later`]). A request that was already on
//! its line is none of these.
//!
//! A run of the plan or of re-checks that is going then waits
//! ([`App::run_waits`]): one look at the top of its step
//! ([`App::plan_run_step`], [`App::recheck_run_step`]), and what comes
//! meanwhile is kept as it came. The first read that succeeds lets it go on;
//! only the person's stop ends it before that.
//!
//! For as long as it lasts: one standing line on the screen
//! ([`App::unread_standing`], the start screen's own, the last run's
//! report's head), one Next step everywhere, to read the project again
//! ([`App::read_again_advice`]), the whole reason at the head of each card
//! that `i` opens ([`App::unread_part`]), and three things do not start (the
//! run of the plan, the run of re-checks, the set-up). The rows, the views
//! and the counts stay as last read. A good read takes all of it away.

use super::{
    notice, plan_report, plan_run, recheck_run, App, ChatPause, Focus, LoadWhy, Mode, Purpose,
};
use crate::menu::{self, Action};
use crate::narrate::elapsed_words;
use crate::next::Advice;
use crate::{explain, files, next, runlog};
use std::path::Path;
use std::time::{Duration, Instant};

/// The standing line's start.
pub const CANNOT_READ: &str = "Cannot read the project";

/// What the standing line adds while a run waits for the project.
const PLAN_WAITS: &str = "The plan run waits.";
const RECHECK_WAITS: &str = "The re-check waits.";
/// The same once the person stopped it and a read is still on its way.
const PLAN_STOPS: &str = "The plan run is stopping.";
const RECHECK_STOPS: &str = "The re-check is stopping.";

/// Every sentence that says what a run is doing at that moment, and whether it
/// is the one of a run at work ([`App::plan_running`],
/// [`App::recheck_running`]).
const RUN_SAYS: [(&str, bool); 9] = [
    (plan_run::PLAN_RUNNING, true),
    (plan_run::PLAN_ENDS, false),
    (plan_run::PLAN_PAUSED, false),
    (plan_run::PLAN_WAITS, false),
    (plan_run::PLAN_STOPS, false),
    (recheck_run::RECHECK_RUNNING, true),
    (recheck_run::RECHECK_ENDS, false),
    (recheck_run::RECHECK_WAITS, false),
    (recheck_run::RECHECK_STOPS, false),
];

/// Of what a sentence of [`CHAT_SAYS`] is said.
enum Says {
    /// The chat answers the question.
    Answers,
    /// The chat is held for the project ([`App::chat_held`]).
    Held,
    /// The question is, by the chat's side or the run's
    /// ([`App::piece_waits_for_project`]).
    Waits,
    /// The question waits while the run of the plan is stopping
    /// ([`App::piece_run_stops`]).
    Stops,
    /// Ctrl-C in the chat is the way to stop its reply
    /// ([`App::stop_the_chat`]). Said only beside a sentence that the chat
    /// answers or is held, which goes with the reply.
    CtrlC,
}

/// Every sentence kept on screen that says what the chat does with a piece's
/// question, or what the question waits for, and the two that name the key
/// that stops the reply. Found from the second letter on: a line may start with
/// the sentence.
const CHAT_SAYS: [(&str, Says); 15] = [
    (menu::CHAT_ANSWERS_PIECE, Says::Answers),
    (menu::CHAT_HELD_PIECE, Says::Held),
    (menu::CHAT_ANSWERS_IT, Says::Answers),
    (menu::CHAT_HELD_WITH_IT, Says::Waits),
    (explain::CHAT_ANSWERING_CLAUSE, Says::Answers),
    (next::CHAT_ANSWERING_NEXT, Says::Answers),
    // A piece's Next step, and the tool's, which names the piece.
    (QUESTION_GOES_ON, Says::Waits),
    (explain::WAITS_FOR_PROJECT_CLAUSE, Says::Waits),
    // Not `menu::RUN_STOPS_WITH_IT`: while a run is on, an act that an open
    // question holds back says the run first.
    (menu::RUN_STOPS_PIECE, Says::Stops),
    (next::RUN_STOPS_NEXT, Says::Stops),
    (explain::RUN_STOPS_CLAUSE, Says::Stops),
    // The dialogs that would stop it.
    (CHAT_ANSWERS_WITH, Says::Answers),
    (CHAT_WAITS_WITH, Says::Held),
    (next::CHAT_STOP_NEXT, Says::CtrlC),
    (menu::OR_STOP_THE_CHAT, Says::CtrlC),
];

/// What [`next::WAITS_FOR_PROJECT_NEXT`] says after "its", and the tool's Next
/// step after the piece's name.
const QUESTION_GOES_ON: &str = "question goes on once the project can be read";

/// The start of what such a dialog says while the chat answers.
pub(super) const CHAT_ANSWERS_WITH: &str = "The chat is answering";

/// The start of what such a dialog says while the chat is held.
pub(super) const CHAT_WAITS_WITH: &str = "The chat waits until the project can be read, with";

/// How long a run stands still for the project before the log says so.
const WAIT_SAID: Duration = Duration::from_secs(5);

/// One wait for the project ([`App::project_wait_seen`]).
#[derive(Debug)]
pub(super) struct ProjectWait {
    /// Since when a run stands still in it.
    stood: Option<Instant>,
    /// The log says so.
    said: bool,
}

/// Why an item of a menu opened while a run was on is not chosen after it, when
/// the menu no longer offers it.
const RUN_OVER: &str = "the run is over — open the menu again";
/// The same of an item that waited for the chat.
const ITEM_GONE: &str = "this has changed — open the menu again";

/// The start of the start screen's note when a read the person asked for
/// there failed too.
const STILL: &str = "Read again, and it still cannot be read: ";

/// The one Next step.
pub const READ_AGAIN: &str = "Read the project again";

/// The first line of [`App::unread_part`].
const PART_FIRST: &str = "The last read of the project failed:";

/// Its last line.
const PART_LAST: &str = "The list and the views show the project as it was last read. Put that \
                         right, then read it again.";

/// The lines at a card's head that say why the project cannot be read
/// ([`App::unread_part`]); none on any other card.
pub fn part_of(lines: &[String]) -> &[String] {
    let last = lines.iter().position(|l| l == PART_LAST);
    match last {
        Some(at) if lines[0] == PART_FIRST => &lines[..=at],
        _ => &[],
    }
}

/// `line` with each file under `root` named from that folder.
fn from_folder(line: &str, root: &Path) -> String {
    let root = format!("{}/", root.display());
    if root == "/" {
        return line.to_string();
    }
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find(&root) {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        // Only a path that starts there: not the end of a longer one.
        if out.ends_with(|c: char| !c.is_whitespace() && !"\"'`(".contains(c)) {
            out.push_str(&root);
        }
        rest = &after[root.len()..];
    }
    out + rest
}

/// `reason` where one line has room for it: its first line, and `…` when
/// more follows (a TOML error's first line names the file, the line and the
/// column; the lines after it quote the file). Of the TOML reader's own
/// "TOML parse error at line 6" it keeps "line 6", as the settings file's
/// reason says it. The whole reason is on the `i` card.
fn one_line(reason: &str) -> String {
    let mut lines = reason.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default();
    let first = first.replacen(": TOML parse error at line ", ": line ", 1);
    if lines.next().is_some() {
        format!("{first}…")
    } else {
        first
    }
}

/// The dialogs that would stop the chat, which say what it does in their own
/// words. Another dialog may show what a person typed (a note to the model),
/// which is not the cockpit's to put right.
fn on_the_chat(purpose: &Purpose) -> bool {
    matches!(
        purpose,
        Purpose::Quit | Purpose::NewChat | Purpose::Switch(_)
    )
}

impl App {
    /// Why the project cannot be read now, whole; `None` when the last read
    /// was good, and in the Project view, which reads only its map.
    pub fn unread(&self) -> Option<&str> {
        self.last_load_error
            .as_deref()
            .filter(|_| !self.in_project_view())
    }

    /// `reason` on one line ([`one_line`]), a file of the project named from
    /// its folder: a whole path would leave no room for what is wrong.
    pub(super) fn reason_line(&self, reason: &str) -> String {
        let line = from_folder(&one_line(reason), &self.snapshot.root);
        from_folder(&line, &self.config.target)
    }

    /// A run of the plan or of re-checks is on and the project cannot be
    /// read: it decides nothing, and what comes for it is kept as it came.
    pub(crate) fn run_waits(&self) -> bool {
        (self.plan_run.is_some() || self.recheck_run.is_some()) && self.unread().is_some()
    }

    /// [`App::run_waits`], with no command of it running: it stands still, and
    /// the screens say so.
    pub(crate) fn run_stands(&self) -> bool {
        !self.running && self.run_waits()
    }

    /// [`App::run_stands`], and the person stopped it: it ends once the read
    /// on its way has landed, or goes on to its ordinary stop when that read
    /// is good. With no read on its way it ends at its next step.
    pub(crate) fn run_stops(&self) -> bool {
        self.run_stands() && self.run_ends()
    }

    /// The person stopped the run that is on: it ends after the step in hand,
    /// or as [`App::run_stops`] says. Esc changes nothing any more.
    pub(crate) fn run_ends(&self) -> bool {
        (self.plan_run.as_ref()).is_some_and(|r| r.esc)
            || (self.recheck_run.as_ref()).is_some_and(|r| r.stopping())
    }

    /// A run of the plan or of re-checks is on: Esc is its key, in the panes
    /// and in the chat.
    pub(crate) fn run_on(&self) -> bool {
        self.plan_run.is_some() || self.recheck_run.is_some()
    }

    /// What the bottom row says Esc does with a run on; none once the person
    /// stopped it.
    pub(crate) fn run_esc_hint(&self) -> Option<&'static str> {
        match self.plan_run {
            _ if !self.run_on() || self.run_ends() => None,
            Some(_) => Some("stop the run"),
            None => Some("stop the re-check"),
        }
    }

    /// A `g` while a run waits and a read is on its way: its read is made
    /// after that one. The loader would drop the one on its way for it, and
    /// a run that is stopping would wait for both. Not one that a command's
    /// end is in too: the read on its way began before that end, and what
    /// came of the command is said by one that began after it.
    pub(super) fn read_later(&self, why: LoadWhy) -> bool {
        why == LoadWhy::Key && self.loading && self.run_stands()
    }

    /// The request to give to the loader now, taken; none while there is no
    /// request, or it is made later ([`App::read_later`]).
    pub(super) fn read_to_start(&mut self) -> Option<LoadWhy> {
        let why = self.load_request.filter(|why| !self.read_later(*why))?;
        self.load_request = None;
        Some(why)
    }

    /// A read failed while a run stands still: one that is stopping waits
    /// for no other.
    pub(super) fn run_read_landed(&mut self) {
        if !self.run_stops() {
            return;
        }
        if let Some(run) = self.plan_run.as_mut() {
            run.stop_read = true;
        }
        if let Some(run) = self.recheck_run.as_mut() {
            run.stop_read = true;
        }
    }

    /// The plan's run is on, as the person's own acts are refused for it: it
    /// runs, or it waits for the project.
    pub(crate) fn plan_running(&self) -> &'static str {
        if self.run_stops() {
            plan_run::PLAN_STOPS
        } else if self.run_stands() {
            plan_run::PLAN_WAITS
        } else if self.plan_run_at_limit() {
            plan_run::PLAN_PAUSED
        } else if self.run_ends() {
            plan_run::PLAN_ENDS
        } else {
            plan_run::PLAN_RUNNING
        }
    }

    /// The same of the pieces' re-check.
    pub(crate) fn recheck_running(&self) -> &'static str {
        if self.run_stops() {
            recheck_run::RECHECK_STOPS
        } else if self.run_stands() {
            recheck_run::RECHECK_WAITS
        } else if self.run_ends() {
            recheck_run::RECHECK_ENDS
        } else {
            recheck_run::RECHECK_RUNNING
        }
    }

    /// The read after a command's end failed while a run waits: the chat is
    /// told nothing yet of a command it asked for, and what the run's own
    /// command came to is not decided. Kept that it was so. Not of a later
    /// read (`g`): the one after the command's end was good.
    pub(super) fn run_read_failed(&mut self) {
        if self.running || !self.end_to_read {
            return;
        }
        let mut ended = !self.asks.outcome.is_empty();
        if let Some(run) = self.plan_run.as_mut() {
            ended |= run.own_ended_unread();
        }
        if let Some(run) = self.recheck_run.as_mut() {
            ended |= run.own_ended_unread();
        }
        self.asks.reaped_unread |= ended;
    }

    /// The last command's words for the status line: while the project cannot
    /// be read, a run's without what Space does at other times.
    pub fn last_shown(&self) -> Option<std::borrow::Cow<'_, str>> {
        let last = self.last.as_deref()?;
        Some(match self.unread() {
            Some(_) => plan_run::without_space_endings(last).into(),
            None => last.into(),
        })
    }

    /// [`App::unread`] on one line ([`App::reason_line`]).
    pub fn unread_line(&self) -> Option<String> {
        self.unread().map(|why| self.reason_line(why))
    }

    /// How to go on from where the keyboard is: `i` and `g` themselves in
    /// the panes; the way to them from the chat, where letters are text,
    /// and from a box over the panes. Nothing while the person types into
    /// one: leaving it would lose the words.
    fn unread_way(&self) -> &'static str {
        let chat = self.focus == Focus::Chat;
        match &self.mode {
            Mode::Normal if chat => "Tab to the list, then i or g.",
            Mode::Normal => "i says why, g reads again.",
            // The details leave the panes' keys working.
            Mode::Details { .. } if !chat => "i says why, g reads again.",
            // A card reads again on `g` itself.
            Mode::Explain { .. } | Mode::Help { .. } | Mode::Verdict { .. } | Mode::Diff { .. } => {
                "g reads again."
            }
            Mode::Note { .. }
            | Mode::EditNote { .. }
            | Mode::RunName { .. }
            | Mode::ProgramField { .. }
            | Mode::Typed(_) => "",
            _ if chat => "Esc, Tab to the list, then i or g.",
            _ => "Esc, then i or g.",
        }
    }

    /// The standing line in at most `width` columns, while the project
    /// cannot be read: whole from 80 columns on; narrower, the way to go on
    /// is kept before the rest. That a run waits for the project is said
    /// before what the screen shows (both from 92 columns on).
    pub fn unread_standing(&self, width: usize) -> Option<String> {
        self.unread()?;
        let way = self.unread_way();
        let mut forms = Vec::new();
        if self.run_stands() {
            let waits = match (&self.plan_run, self.run_stops()) {
                (Some(_), false) => PLAN_WAITS,
                (Some(_), true) => PLAN_STOPS,
                (None, false) => RECHECK_WAITS,
                (None, true) => RECHECK_STOPS,
            };
            // No way to name while the person types: one space, not two.
            let way = format!("{way} ");
            let way = way.trim_start();
            forms.push(format!("{CANNOT_READ}: shown as last read. {way}{waits}"));
            forms.push(format!("{CANNOT_READ}. {way}{waits}"));
        }
        forms.push(format!("{CANNOT_READ}: shown as last read. {way}"));
        forms.push(format!("{CANNOT_READ}. {way}"));
        let fits = |t: &&str| t.chars().count() <= width;
        let whole = forms.iter().map(|t| t.trim_end()).find(fits);
        Some(whole.unwrap_or(CANNOT_READ).to_string())
    }

    /// The one Next step while the project cannot be read.
    pub(crate) fn read_again_advice(&self) -> Option<Advice> {
        self.unread().map(|_| Advice {
            text: READ_AGAIN.into(),
            action: Some(Action::Reread),
            reason: Some("the project cannot be read".into()),
            ..Advice::default()
        })
    }

    /// The head of the card `i` opens while the project cannot be read: the
    /// whole reason, each of its lines on its own (indented by two, as the
    /// view tells them from the card's), and what the screen shows. The
    /// card's own lines, as last read, come after it.
    pub fn unread_part(&self) -> Option<Vec<String>> {
        let why = self.unread()?;
        let mut part = vec![PART_FIRST.to_string()];
        part.extend(why.trim_end().lines().map(|l| format!("  {l}")));
        part.push(PART_LAST.into());
        Some(part)
    }

    /// Say `words` as a notice that is true only while the project cannot
    /// be read: a good read takes it away ([`App::read_is_good`]).
    pub(super) fn say_unread(&mut self, words: String) {
        self.notice = notice(words);
        self.unread_notice = self.notice.as_ref().map(|n| n.at);
    }

    /// [`App::say_unread`] with the way out after `words`, where there is
    /// one to name.
    pub(super) fn say_unread_way(&mut self, words: &str) {
        let said = format!("{words} {}", self.unread_way());
        self.say_unread(said.trim_end().to_string());
    }

    /// The last guard of what goes by the project: `true` while it cannot
    /// be read, and then said, with the way out, that nothing was started.
    pub(super) fn refused_unread(&mut self) -> bool {
        if self.unread().is_none() {
            return false;
        }
        self.say_unread_way("Nothing was started: the project cannot be read.");
        // The start screen has no notice row, and its action says the way.
        if self.start.up {
            self.start.note = Some("Nothing was started: the project cannot be read.".into());
            self.start.came = false;
        }
        true
    }

    /// The set-up ends where it stands when the project cannot be read:
    /// said, with the way out, and nothing more started.
    pub(super) fn setup_unread(&mut self) {
        if self.unread().is_none() {
            return;
        }
        self.setup = None;
        self.say_unread_way("The set-up stopped: the project cannot be read.");
        if self.start.up {
            self.start.chain = None;
            self.start.note = Some("The set-up stopped: the project could not be read.".into());
            self.start.came = true;
        }
    }

    /// Tool `id` was not opened: its first read failed for `why`, and the
    /// Project view stays. A set-up that asked for it ends here: with no
    /// tool open, its scan would be of nothing it chose.
    pub fn tool_not_opened(&mut self, id: &str, why: &str) {
        let line = self.reason_line(why);
        self.notice = notice(format!("Open tool {id}: {line}"));
        if self.setup.take().is_some() && self.start.up {
            self.start.chain = None;
            // A reason cut short ends in its own mark.
            let end = if line.ends_with('…') { "" } else { "." };
            self.start.note = Some(format!(
                "The set-up stopped: {id} cannot be opened: {line}{end} Put that right, then \
                 Space goes on from here."
            ));
            self.start.came = true;
        }
    }

    /// A read failed for `why`: said on the notice row (`said`), and on the
    /// start screen, which has none, when the person asked for it there.
    pub(super) fn read_failed(&mut self, why: &str, say: bool, asked: bool) {
        let line = self.reason_line(why);
        if say {
            self.say_unread(format!("unreadable: {line}"));
        }
        if asked && self.start.up && !self.start_recheck_unseen() {
            self.start.note = Some(format!("{STILL}{line}"));
            self.start.came = false;
        } else if say && (self.start.note.as_deref()).is_some_and(|n| n.starts_with(STILL)) {
            // For another reason now: the screen says the one that is so.
            self.start.note = None;
        }
    }

    /// A read failed: what the lists say of a harness command at work on the
    /// ledger goes by the lock, which can be read all the same. One that has
    /// ended writes no piece's records any more, whatever the last good read
    /// saw.
    pub(super) fn writers_now(&mut self) {
        if self.holder.is_some() {
            self.refresh_holder();
        }
        let of = |u: &crate::model::UnitView| u.report.write_in_flight.clone();
        if !self.snapshot.units.iter().any(|u| of(u).is_some()) {
            return;
        }
        let at_work = harness_core::status::live_holder(&self.config.ledger());
        // One whose lock cannot be read is not over for that.
        let Ok(at_work) = at_work else {
            return;
        };
        let mut over = false;
        for u in &mut self.snapshot.units {
            if of(u).is_some_and(|h| Some(h) != at_work) {
                u.report.write_in_flight = None;
                over = true;
            }
        }
        if over {
            self.files = files::build(&self.snapshot, &self.walk);
            self.sync_chat_answering();
        }
    }

    /// A read landed: what was said of a project that cannot be read goes.
    pub(super) fn read_is_good(&mut self) {
        self.start_recheck_read();
        if self.last_load_error.take().is_none() {
            return;
        }
        let at = self.unread_notice.take();
        if at.is_some() && self.notice.as_ref().map(|n| n.at) == at {
            self.notice = None;
        }
        self.start.note = None;
    }

    /// What comes next waits for the project: a run that is on does
    /// ([`App::run_waits`]), or a request of the chat's kept while one did
    /// ([`super::asks::Asks::later`]).
    pub(crate) fn project_waits(&self) -> bool {
        self.unread().is_some()
            && (self.plan_run.is_some()
                || self.recheck_run.is_some()
                || !self.asks.later.is_empty())
    }

    /// The chat is in a turn and owes nothing: it asked for something, or
    /// waits to be told what a command came to, and that is held until the
    /// project can be read. Not while a command it asked for runs, which is
    /// what it waits for then. A request that is the person's to answer is
    /// not held; one kept beside it is.
    pub(crate) fn chat_held(&self) -> bool {
        // What the next good read lets go on: a request kept as it came, how a
        // command ended, its Continue, the ask the run holds.
        let kept = !self.asks.later.is_empty()
            || !self.asks.outcome.is_empty()
            || self.asks.waiting.is_some()
            || (self.plan_run.as_ref()).is_some_and(|r| r.holds_ask());
        self.project_waits()
            && kept
            && !self.chat_act_runs()
            && self.chat.turn
            && !self.chat.stopping()
            && !self.chat.held.is_empty()
    }

    /// The command that runs is one the chat asked for (its answer's judging
    /// too).
    pub(crate) fn chat_act_runs(&self) -> bool {
        self.running && (self.run.as_ref()).is_some_and(|r| r.pending.chat.is_some())
    }

    /// Nothing of piece `unit`'s question goes on before the project is read:
    /// the chat has it and is held, or the run of the plan stands still with
    /// the piece in hand and its chat owes no answer any more. Not while that
    /// run waits for the usage limit's reset too: a read alone lets nothing go
    /// on. Nor for a piece in hand whose Rust is kept until the judge can judge
    /// it: no question of its is open.
    fn piece_held(&self, unit: &str) -> bool {
        if self.chat_answering(unit) {
            return self.chat_held();
        }
        self.run_stands()
            && !self.plan_run_paused_now()
            && (self.plan_run.as_ref()).and_then(|r| r.piece()) == Some(unit)
            && !(self.snapshot.unit(unit)).is_some_and(|u| u.only_kept())
    }

    /// Its question goes on once the project can be read
    /// ([`App::piece_held`]).
    pub(crate) fn piece_waits_for_project(&self, unit: &str) -> bool {
        self.piece_held(unit) && !self.piece_run_stops(unit)
    }

    /// The same between the person's stop of the run of the plan and its end:
    /// what comes of its question is not known before that. A re-check that is
    /// stopping changes nothing here: it has no question in hand, and what is
    /// kept of the chat's goes on with the first good read all the same.
    pub(crate) fn piece_run_stops(&self, unit: &str) -> bool {
        self.plan_run.is_some() && self.run_stops() && self.piece_held(unit)
    }

    /// The answer to piece `unit`'s question is being judged by the command
    /// that runs, and the chat owes nothing of it any more (its reply ended,
    /// or the person stopped it): neither the person's nor somebody's
    /// elsewhere.
    pub(crate) fn answer_judged(&self, unit: &str) -> bool {
        self.running
            && !self.chat_answering(unit)
            && (self.run.as_ref()).is_some_and(|r| {
                r.pending.act == crate::app::Act::Continue
                    && r.pending.unit.as_deref() == Some(unit)
            })
    }

    /// What piece `unit`'s question waits for when it is not the person, as
    /// the rows say it.
    pub(crate) fn chat_word(&self, unit: &str) -> Option<&'static str> {
        if self.piece_waits_for_project(unit) {
            Some(files::WAITS_FOR_PROJECT_WORD)
        } else if self.piece_run_stops(unit) {
            Some(files::RUN_STOPS_WORD)
        } else if self.chat_answering(unit) {
            Some(files::CHAT_ANSWERING_WORD)
        } else {
            (self.answer_judged(unit)).then_some(files::ANSWER_JUDGED_WORD)
        }
    }

    /// Why the person's acts on a piece the chat is answering wait.
    pub(crate) fn chat_has_piece(&self) -> String {
        let why = match self.chat_held() {
            true if self.plan_run.is_some() && self.run_stops() => {
                return menu::RUN_STOPS_PIECE.into()
            }
            true => menu::CHAT_HELD_PIECE,
            false => menu::CHAT_ANSWERS_PIECE,
        };
        format!("{why}{}", self.stop_the_chat(menu::OR_STOP_THE_CHAT))
    }

    /// `how`, the words that name Ctrl-C in the chat as the way to stop its
    /// reply; nothing while a run of the plan is on, which that key ends too.
    /// Asked only while the reply is on and nobody stopped it
    /// ([`App::chat_answering`], [`App::chat_held`]).
    pub(crate) fn stop_the_chat(&self, how: &'static str) -> &'static str {
        match self.plan_run {
            Some(_) => "",
            None => how,
        }
    }

    /// The title of a confirm that would stop the chat: `answering` while it
    /// answers.
    pub(super) fn chat_busy_title(&self, answering: &str) -> String {
        match self.chat_held() {
            true => answering.replace("is answering?", "waits for the project?"),
            false => answering.into(),
        }
    }

    /// How long the chat has had the question of the pause `p`, whatever the
    /// project's state: since it was told, less the time the cockpit kept a
    /// request of its without answering it, now included. `None` while it was
    /// not told.
    pub(super) fn chat_took(&self, p: &ChatPause, now: Instant) -> Option<Duration> {
        let until = p.kept_since.unwrap_or(now);
        (p.told).map(|told| until.saturating_duration_since(told).saturating_sub(p.kept))
    }

    /// The chat was told what it is asked, now: its time begins.
    pub(super) fn chat_told_now(&mut self) {
        let now = self.screen_now().max(Instant::now());
        let keeps = !self.chat.held.is_empty();
        if let Some(p) = self.chat_pause.as_mut().filter(|p| p.told.is_none()) {
            p.told = Some(now);
            p.kept = Duration::ZERO;
            p.kept_since = keeps.then_some(now);
        }
    }

    /// The chat's time, seen at `now`: it stands still while the cockpit keeps
    /// a request of the chat's (for the project, for a quiet moment, for the
    /// person, for a command it asked for), and runs on once each is
    /// answered. Asked for when one comes, when one is answered and at every
    /// pass.
    pub(super) fn chat_clock_seen(&mut self, now: Instant) {
        self.chat_clock_but(now, None);
    }

    /// [`App::chat_clock_seen`], the request `but` left out: it has just come.
    fn chat_clock_but(&mut self, now: Instant, but: Option<&str>) {
        let keeps = self.chat.held.iter().any(|id| Some(id.as_str()) != but);
        let Some(p) = self.chat_pause.as_mut() else {
            return;
        };
        match p.kept_since {
            None if keeps => p.kept_since = Some(now),
            Some(since) if !keeps => {
                p.kept += now.saturating_duration_since(since);
                p.kept_since = None;
            }
            _ => {}
        }
    }

    /// Answer the chat's request `id` with `message`
    /// ([`crate::chat::Chat::deny`]): its time goes on.
    pub(super) fn chat_deny(&mut self, id: &str, message: &str) -> bool {
        let told = self.chat.deny(id, message);
        self.chat_clock_seen(self.screen_now().max(Instant::now()));
        told
    }

    /// A request of the chat's came at `now`: its time stands still from here,
    /// and an answer to the question it was told of is noted with it, before
    /// anything is done with it.
    pub(super) fn chat_request_arrives(
        &mut self,
        id: &str,
        tool: &str,
        unit: Option<&str>,
        now: Instant,
    ) {
        let now = self.screen_now().max(now);
        self.chat_clock_but(now, Some(id));
        if let Some(p) = &self.chat_pause {
            if tool == "harness_answer" && unit.is_some() && p.piece.as_deref() == unit {
                let came = (id.to_string(), self.chat_took(p, now));
                if let Some(p) = self.chat_pause.as_mut() {
                    p.answers.push(came);
                }
            }
        }
        self.chat_clock_seen(now);
    }

    /// Whether what comes next waits for the project, seen at `now`: at each
    /// read's end and at every pass. A run that stands still for it is said in
    /// the log, once it has for
    /// [`WAIT_SAID`] (a read that fails in the moment a command swaps a
    /// piece's folders is no wait), and again when it goes on.
    pub(super) fn project_wait_seen(&mut self, now: Instant) {
        if self.project_waits() {
            // The usage limit's pause is said as what it is.
            let stands = self.run_stands() && !self.plan_run_paused_now();
            let w = self.project_wait.get_or_insert(ProjectWait {
                stood: None,
                said: false,
            });
            if stands && !w.said {
                let stood = *w.stood.get_or_insert(now);
                if now.saturating_duration_since(stood) >= WAIT_SAID {
                    w.said = true;
                    self.log_run_wait(|who| format!("{who} waits until the project can be read"));
                }
            }
            return;
        }
        let Some(w) = self.project_wait.take() else {
            return;
        };
        if let Some(stood) = w.stood.filter(|_| w.said) {
            let waited = elapsed_words(now.saturating_duration_since(stood));
            // Stopped meanwhile: it ends at its next step, and says that.
            let stops = (self.plan_run.as_ref()).is_some_and(|r| r.stopping())
                || (self.recheck_run.as_ref()).is_some_and(|r| r.stopping());
            self.log_run_wait(|who| match stops {
                true => format!("the project can be read again: {who} waited {waited} for it"),
                false => {
                    format!(
                        "the project can be read again: {who} goes on, after {waited} of waiting"
                    )
                }
            });
        }
    }

    /// A row of the log on the run that is on (none when it is over), with
    /// its piece in hand.
    fn log_run_wait(&mut self, words: impl Fn(&str) -> String) {
        let (who, piece) = match (&self.plan_run, &self.recheck_run) {
            (Some(r), _) => ("the plan run", r.piece()),
            (None, Some(r)) => ("the re-check", r.piece()),
            (None, None) => return,
        };
        let piece = piece.map(str::to_string);
        self.runlog.push(
            runlog::Kind::Cockpit,
            piece.as_deref(),
            words(who),
            None,
            runlog::Tone::Notice,
        );
    }

    /// `text` says of the chat, or of its question, what is no longer so
    /// ([`CHAT_SAYS`]): that the project is waited for when it is not, though
    /// it still cannot be read; that the chat answers when it is held, or
    /// answers no longer; that Ctrl-C in the chat stops the reply when a run of
    /// the plan would end with it.
    fn chat_said(&self, text: &str) -> bool {
        let units = || self.snapshot.units.iter().map(|u| u.unit.id.as_str());
        CHAT_SAYS.iter().any(|(says, of)| {
            text.contains(&says[1..])
                && match of {
                    Says::Held => !self.chat_held(),
                    Says::Waits => !units().any(|id| self.piece_waits_for_project(id)),
                    Says::Stops => !units().any(|id| self.piece_run_stops(id)),
                    Says::Answers => self.chat_held() || !units().any(|id| self.chat_answering(id)),
                    Says::CtrlC => self.plan_run.is_some(),
                }
        })
    }

    /// The sentence that says what the run that is on does now.
    fn run_now(&self) -> Option<&'static str> {
        if self.plan_run.is_some() {
            Some(self.plan_running())
        } else if self.recheck_run.is_some() {
            Some(self.recheck_running())
        } else {
            None
        }
    }

    /// `text` holds a sentence that says what a run does, and it does that no
    /// longer: `text` with the sentence that is so now, or nothing when the
    /// run is over. `None` when what `text` says is so. A run that never had
    /// to wait changes nothing here: its one sentence is so while it is on.
    fn run_said(&self, text: &str) -> Option<Option<String>> {
        let now = self.run_now();
        // From the second letter on: a line may start with the sentence.
        let old = RUN_SAYS.iter().find(|(says, at_work)| {
            Some(*says) != now && (now.is_some() || !at_work) && text.contains(&says[1..])
        })?;
        Some(now.map(|now| text.replace(&old.0[1..], &now[1..])))
    }

    /// What was said of a run, or of the chat, and is still on the screen, by
    /// the state the two are in now: a notice and the start screen's note go
    /// when they are no longer so; an open menu's reason, a card's line and a
    /// dialog say what is so, and once the run is over the menu's item is as it
    /// is offered then and the card closes. Asked for before every frame
    /// ([`App::expire_notice`]).
    pub(super) fn run_words_now(&mut self) {
        let old = |app: &App, text: &str| app.run_said(text).is_some() || app.chat_said(text);
        // No reply is left to stop: the line keeps what it says of the run. No
        // new notice for the log.
        if !self.chat.turn || self.chat.stopping() {
            for text in [
                self.notice.as_mut().map(|n| &mut n.text),
                self.last_logged_notice.as_mut(),
            ] {
                if let Some(t) = text.filter(|t| *t == plan_run::STOPS_AFTER_OR_THE_CHAT) {
                    *t = plan_run::STOPS_AFTER.into();
                }
            }
        }
        if (self.notice.as_ref()).is_some_and(|n| old(self, &n.text)) {
            self.notice = None;
        }
        if (self.start.note.as_deref()).is_some_and(|n| old(self, n)) {
            self.start.note = None;
        }
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Menu(mut m) => {
                // What the menu would hold if it were opened now, on the row it
                // was opened on; nothing once another row is selected. The Next
                // step, which recommends the first item, goes by the piece's
                // state as last brought up to date.
                if self.sync_chat_answering() {
                    self.labels_steady = false;
                }
                let on = m.on.clone();
                let offered = |app: &App| match app.selection == on {
                    true => app.menu_now(),
                    false => (Vec::new(), None),
                };
                for it in &mut m.items {
                    let Some(g) = it.greyed.as_deref() else {
                        continue;
                    };
                    let gone = match self.run_said(g) {
                        Some(Some(now)) => {
                            it.greyed = Some(now);
                            continue;
                        }
                        Some(None) => RUN_OVER,
                        None if self.chat_said(g) => ITEM_GONE,
                        None => continue,
                    };
                    // The same act on the same thing: two tries of a piece have
                    // rows of one action, told apart by the try their labels
                    // name. Rows that nothing tells apart are not guessed at.
                    let mut same = (offered(self).0.into_iter())
                        .filter(|f| f.action == it.action && f.label == it.label);
                    match (same.next(), same.next()) {
                        (Some(fresh), None) => *it = fresh,
                        _ => it.greyed = Some(gone.into()),
                    }
                }
                // Why the first item is recommended: of the item that is first.
                if (m.reason.as_deref()).is_some_and(|r| old(self, r)) {
                    let (fresh, reason) = offered(self);
                    let is = |i: &menu::Item| (i.action.clone(), i.label.clone());
                    m.reason = reason.filter(|_| fresh.first().map(is) == m.items.first().map(is));
                }
                if (m.footer.as_deref()).is_some_and(|f| old(self, f)) {
                    m.footer = None;
                }
                self.mode = Mode::Menu(m);
            }
            Mode::Explain {
                title,
                mut lines,
                scroll,
                back,
            } => {
                // The card of a dialog whose words may be a person's is left as
                // it is.
                if matches!(back.as_deref(), Some(Mode::Dialog(c)) if !on_the_chat(&c.purpose)) {
                    self.mode = Mode::Explain {
                        title,
                        lines,
                        scroll,
                        back,
                    };
                    return;
                }
                // The card made again: the last run's report, or the row's own.
                if lines.iter().any(|l| self.chat_said(l)) {
                    if self.sync_chat_answering() {
                        self.labels_steady = false;
                    }
                    let fresh = if title == plan_report::TITLE {
                        self.plan_report_card()
                    } else {
                        let e = explain::explain(self, &self.selection);
                        (e.title == title).then_some(e.card)
                    };
                    match fresh {
                        Some(fresh) => lines = fresh,
                        None => return self.close_card_now(back),
                    }
                }
                for line in &mut lines {
                    match self.run_said(line) {
                        None => {}
                        Some(Some(now)) => *line = now,
                        Some(None) => return self.close_card_now(back),
                    }
                }
                self.mode = Mode::Explain {
                    title,
                    lines,
                    scroll,
                    back,
                };
            }
            // Asked again in the words that are so; a key typed ahead answers
            // the new question no more than it did the first.
            Mode::Dialog(c)
                if on_the_chat(&c.purpose) && c.body.iter().any(|l| self.chat_said(l)) =>
            {
                self.open_dialog(c.purpose);
            }
            mode => self.mode = mode,
        }
    }

    /// The card goes, and what it was opened from says what is so in the same
    /// frame.
    fn close_card_now(&mut self, back: Option<Box<Mode>>) {
        self.close_explain(back);
        self.run_words_now();
    }

    /// A read landed or failed under an open card that goes by it: the last
    /// run's report is drawn again; a card whose head says why the project
    /// cannot be read closes once that is no longer so, or no longer why.
    pub(super) fn cards_after_read(&mut self) {
        let Mode::Explain { title, lines, .. } = &self.mode else {
            return;
        };
        let fresh = if title == plan_report::TITLE {
            self.plan_report_card()
        } else {
            let head = part_of(lines);
            if head.is_empty() || self.unread_part().as_deref() == Some(head) {
                return;
            }
            None
        };
        match (fresh, std::mem::replace(&mut self.mode, Mode::Normal)) {
            (
                Some(lines),
                Mode::Explain {
                    title,
                    scroll,
                    back,
                    ..
                },
            ) => {
                self.mode = Mode::Explain {
                    title,
                    lines,
                    scroll,
                    back,
                }
            }
            (None, Mode::Explain { back, .. }) => self.close_explain(back),
            (_, mode) => self.mode = mode,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each sentence on the chat is found as it is written and where it starts a
    /// line, its first letter then a capital one or not. No chat is on here, and
    /// no run, so none of them is so. The two that name Ctrl-C start no line.
    #[test]
    fn a_sentence_on_the_chat_is_found_whatever_its_first_letter() {
        let app = crate::app::tests::app("unread-first-letter");
        for (says, _) in CHAT_SAYS
            .iter()
            .filter(|(_, of)| !matches!(of, Says::CtrlC))
        {
            let (first, rest) = says.split_at(1);
            for line in [first.to_lowercase(), first.to_uppercase()].map(|f| f + rest) {
                assert!(app.chat_said(&line), "{line}");
                assert!(app.chat_said(&format!("Next: {line}.")), "{line}");
            }
        }
        assert!(!app.chat_said("the chat has ended"));
    }

    /// A file under the folder is named from it, wherever the line holds
    /// it; the end of a longer path is no such file, nor is the folder
    /// itself.
    #[test]
    fn a_file_is_named_from_the_projects_folder() {
        let root = Path::new("/home/p");
        for (line, want) in [
            (
                "parse error in /home/p/harness.toml: line 1",
                "parse error in harness.toml: line 1",
            ),
            (
                "/home/p/a.c and \"/home/p/b/c.h\" (/home/p/d)",
                "a.c and \"b/c.h\" (d)",
            ),
            ("in /old/home/p/x.toml", "in /old/home/p/x.toml"),
            ("in /home/p2/x.toml", "in /home/p2/x.toml"),
            ("/home/p is no folder", "/home/p is no folder"),
        ] {
            assert_eq!(from_folder(line, root), want);
        }
        assert_eq!(from_folder("in /etc/x", Path::new("/")), "in /etc/x");
    }

    /// The first line, and "…" only when more follows; never a line break.
    #[test]
    fn a_reason_has_one_line() {
        for (reason, want) in [
            ("a FIFO is there", "a FIFO is there"),
            ("a FIFO is there\n", "a FIFO is there"),
            (
                "parse error in p: TOML parse error at line 6, column 18\n  |\n6 | x\n",
                "parse error in p: line 6, column 18…",
            ),
            ("\n  later \nmore", "later…"),
            ("", ""),
        ] {
            assert_eq!(one_line(reason), want);
        }
    }
}
