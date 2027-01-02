//! The chat's side of the cockpit (docs/CHAT-PANE-DESIGN.md §2–§3, §5.3,
//! §5.4): every act the chat asks for is the cockpit's OWN act — its argv
//! builder, its gates (again at confirm, on a fresh read), its armed dialog,
//! its spawned `harness --json …` — confirmed by the person. The chat's
//! permission request is held meanwhile and answered `deny` with the
//! outcome once the first read after the reap finished. A request never
//! opens a dialog by itself: it waits on a line above the input, inert for
//! a second, and is reviewed, declined, or (a Continue under the
//! continuation permission) held.

use super::*;
use crate::app::plan_run::Stop;
use crate::chat::transcript::Tone as T;
use crate::chat::{short_attempt, Event as ChatEvent};
use crate::fence;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

/// A request line is inert this long after it appears (§3.2).
pub const REQUEST_SETTLE: Duration = crate::dialog::CLICK_SETTLE;
/// Keys read within this long of each other are one burst (§3.2).
pub const BURST: Duration = Duration::from_millis(5);
/// The key read this soon after one read with input still pending closes
/// that burst (a frame drawn between two reads can take longer than
/// [`BURST`]).
pub const BURST_TAIL: Duration = Duration::from_millis(100);
/// Typing this recent guards the panes when the focus leaves the chat.
pub const TYPED_RECENTLY: Duration = Duration::from_secs(2);
/// A waiting Continue waits this long after the person's last key or press.
pub const CONTINUE_QUIET: Duration = Duration::from_secs(1);
// Longest answer the chat may give: the CLI's own bound, from the core.
use harness_core::traces::MAX_ANSWER_BYTES;
/// Largest outcome message sent back to the chat.
pub const MAX_OUTCOME_BYTES: usize = 8 * 1024;
/// Migrate's refusal on a unit with no test program, after its name (§9.4).
pub const NO_TEST_PROGRAM: &str = "has no test program yet — Make the test program first";

/// "Declined": the model reads it as the call's result.
pub const DECLINED: &str = "declined by the person";

/// A chat act, on its [`Pending`]: which request it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTag {
    /// The chat's generation.
    pub gen: u64,
    /// The permission request it answers.
    pub request_id: String,
    /// The tool (`harness_migrate`, …).
    pub tool: String,
    /// The model the dialog names as answering the hand-offs (the chat's).
    pub model: String,
    /// Confirming it grants the continuation permission (§3.4): Migrate,
    /// Modify or Retry on `external`, sandboxed.
    pub grant: bool,
    /// Continue: the answer, for the command's stdin (never a file).
    pub answer: Option<String>,
    /// Continue: the request key it answers.
    pub key: Option<String>,
    /// Continue under the continuation permission: no dialog.
    pub permitted: bool,
    /// Continue: the attempt it answers.
    pub attempt: Option<String>,
    /// The permission epoch when the person confirmed it: an act whose
    /// run saw any cause end a permission grants none (§3.4).
    pub epoch: u64,
}

/// What a run reported, for the chat's outcome (§3.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Collected {
    /// The attempt it ran (the last named).
    pub attempt: Option<String>,
    /// Its `attempt` event's outcome.
    pub outcome: Option<String>,
    /// Its `awaiting` event: the attempt and the request key.
    pub awaiting: Option<(Option<String>, Option<String>)>,
    /// Its `error` event: kind, message.
    pub error: Option<(String, String)>,
    /// The failed checks, by name.
    pub failed: Vec<String>,
    /// Every check.
    pub checks: usize,
    /// The checks that did not run (recorded as passed): name, why.
    pub not_run: Vec<(String, String)>,
    /// Its messages (the last few kept).
    pub messages: Vec<String>,
    /// The last turn it started.
    pub turn: Option<u64>,
}

impl Collected {
    /// One event of the run.
    pub fn on_event(&mut self, ev: &Event) {
        match ev {
            Event::TurnStart { attempt, index, .. } => {
                self.attempt = Some(attempt.clone());
                self.turn = Some(*index);
            }
            Event::Attempt { id, outcome, .. } => {
                self.attempt = Some(id.clone());
                self.outcome = Some(outcome.clone());
            }
            Event::Check {
                name,
                passed,
                detail,
                ..
            } => {
                self.checks += 1;
                if let Some(why) = crate::narrate::not_run_why(name, *passed, detail, None) {
                    self.not_run.push((name.clone(), why));
                }
                if !passed {
                    self.failed.push(name.clone());
                }
            }
            Event::Awaiting {
                attempt,
                request_key,
                ..
            } => {
                if let Some(a) = attempt {
                    self.attempt = Some(a.clone());
                }
                self.awaiting = Some((attempt.clone(), request_key.clone()));
            }
            Event::Error { kind, message, .. } => {
                self.error = Some((kind.clone(), message.clone()));
            }
            Event::Message { text } => {
                self.messages.push(text.clone());
                if self.messages.len() > 6 {
                    self.messages.remove(0);
                }
            }
            _ => {}
        }
    }
}

/// A request of the chat's, waiting for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Its act.
    pub pending: Pending,
    /// When it became the line shown (the settle runs from here).
    pub shown_at: Option<Instant>,
    /// The line's words ("Migrate u001 — a model call, answered here in
    /// chat").
    pub words: String,
    /// A Continue that asks: its dialog shows the answer whole.
    pub continue_asks: bool,
}

impl Request {
    pub(crate) fn tag(&self) -> &ChatTag {
        self.pending
            .chat
            .as_ref()
            .expect("a chat request carries its tag")
    }
}

/// An attempt waiting for the chat's answer: the chat hand-off table's row
/// (§3.4) — "the key the cockpit holds".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandOff {
    /// The request key it waits on.
    pub key: String,
    /// The chat generation whose act posed it.
    pub gen: u64,
    /// The act that posed it, in words.
    pub act: String,
    /// The turn it waits on.
    pub turn: Option<u64>,
    /// Its unit.
    pub unit: String,
}

/// A continuation permission (§3.4): Continues of this attempt, by this
/// chat and this model, run without a dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permit {
    /// The chat generation.
    pub gen: u64,
    /// The model the dialog named.
    pub model: String,
    /// The request of the act that granted it.
    pub from: String,
}

/// The parts of the chat's answer held so far (`harness_answer` with
/// `more: true`): in memory only, never in a file; good only while the
/// hand-off table still holds the same key for the same chat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartsHeld {
    /// The chat generation that sent them.
    pub gen: u64,
    /// The request key they answer.
    pub key: String,
    /// The parts, joined as sent.
    pub held: crate::parts::Held,
}

/// What a `harness_answer` call does with the parts held.
enum AnswerPart {
    /// No part in play: an ordinary answer.
    Plain,
    /// A part held: the chat's result, and the parts and bytes held.
    Held(String, u64, usize),
    /// The last call: the whole answer; `fresh` when it starts it over.
    Whole(String, bool),
    /// A part out of step (a wrong number, an empty part, too long): the
    /// sentence that says what is held and what to send. The chat sends
    /// the right part next; nothing is wrong with the piece.
    OutOfStep(String),
}

/// A chat act's outcome, waiting for the first read after its reap.
#[derive(Debug, Clone, PartialEq)]
pub struct Owed {
    /// Its tag.
    pub tag: ChatTag,
    /// Its unit.
    pub unit: Option<String>,
    /// The act in words.
    pub label: String,
    /// What the run reported.
    pub collect: Collected,
    /// Its exit code.
    pub exit: Option<i32>,
    /// The signal it died by.
    pub signal: Option<String>,
    /// Continue: where the CLI files the answer.
    pub response: Option<PathBuf>,
}

/// The pane's line for a request of the chat's kept while a run waits for the
/// project ([`Asks::later`]).
const KEPT_UNREAD: &str =
    "asks for something — kept, as the project could not be read when it asked";
/// The same for one behind such a request, the project read again since.
const KEPT_BEHIND: &str = "asks for something — kept: its turn comes after the request before it";

/// Why a Continue that waited asks after all: the plan run it was for was
/// stopped while the project could not be read.
pub(super) const RUN_STOPPED: &str = "the plan run stopped";

/// A request of the chat's as it arrived ([`Asks::later`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Later {
    /// The chat's generation.
    pub gen: u64,
    /// The request's id.
    pub request_id: String,
    /// The tool (its short name).
    pub tool: String,
    /// What it was called with.
    pub input: Value,
    /// The model of the message that made the call.
    pub model: Option<String>,
}

/// The chat's requests, hand-offs and permissions.
#[derive(Debug, Clone, Default)]
pub struct Asks {
    /// Requests waiting for the person, the first shown.
    pub requests: VecDeque<Request>,
    /// A Continue under the permission, waiting to run.
    pub waiting: Option<Request>,
    /// The chat hand-off table, by attempt.
    pub table: BTreeMap<String, HandOff>,
    /// The parts of the chat's answers held so far, by attempt.
    pub parts: BTreeMap<String, PartsHeld>,
    /// Continuation permissions, by attempt.
    pub permits: BTreeMap<String, Permit>,
    /// Outcomes the chat was not told, by generation (sent with the next
    /// message to the same chat).
    pub unsent: Vec<(u64, String)>,
    /// Chat acts' outcomes waiting for the read after their reap, in order.
    pub outcome: Vec<Owed>,
    /// The read after a command's end failed while a run waits for the
    /// project ([`App::run_waits`]): the first good read counts as the one
    /// after that end, whatever asked for it.
    pub reaped_unread: bool,
    /// Requests of the chat's that came while a run waits for the project, as
    /// they came, in order: neither answered nor shown until it can be read,
    /// and the chat waits with them.
    pub later: VecDeque<Later>,
    /// Bumped by every cause that ends a generation's continuation
    /// permissions (§3.4) and by the person's Cancel of a grant act: a
    /// grant act confirmed before a bump grants nothing.
    pub epoch: u64,
    /// What ended each attempt's permission, in words (review USE-15;
    /// fix check 2, finding 3) — until it is granted again.
    pub ended: BTreeMap<String, &'static str>,
    /// Reads in a row, up to the last one, with more input pending.
    pending_run: u32,
    /// The typing guard is up.
    pub guard: bool,
    /// When the person last typed into the chat's input.
    pub typed_at: Option<Instant>,
    /// The request the Next line's step typed into the chat's input, and
    /// the row it was typed for: while that row is selected and the input
    /// still begins with it, Enter in the chat sends it, and the Next line
    /// says so ([`App::space_suffix`]).
    pub offered: Option<(String, Selection)>,
    /// Bumped whenever what the chat's `Enter`/`Esc` mean changes: a held
    /// press is dropped across it.
    pub meaning: u64,
    /// The last key was part of a burst.
    pub burst: bool,
    /// When the person last pressed a key or a button.
    pub last_press: Option<Instant>,
    last_key: Option<Instant>,
    /// The chat's transcript area at the last draw (columns, rows).
    pub transcript_size: (usize, usize),
    /// The transcript line of the chat act now running (§9.5): "running —
    /// the chat answers turn 1", updated in place through its turns until
    /// its outcome.
    pub act_line: Option<u64>,
    /// Rows for the run log (a permission granted or ended): the attempt
    /// it names, the words, the raw (the attempt's id when the words leave
    /// it out); drained each loop pass (docs/RUN-LOG-DESIGN.md §2).
    pub pending_log: Vec<(Option<String>, String, Option<String>)>,
    /// The piece of the chat act last run: the log's piece for the chat's
    /// rows (the selection moves freely while the chat works).
    pub last_piece: Option<String>,
}

impl Asks {
    /// A key was read at `now` (`pending`: more input was waiting): whether
    /// it is part of a burst — keys within [`BURST`] of each other, the
    /// last one included.
    pub fn key_read(&mut self, now: Instant, pending: bool) {
        // The key after reads with input pending is the same burst's last,
        // even when a frame drawn between the reads took longer than 5 ms
        // (review PRO-13) — after two such reads in a row: two keys typed
        // while the loop was busy ("ok" then Enter) are no paste (fix check
        // N3).
        let since = self.last_key.map(|t| now.saturating_duration_since(t));
        self.burst = pending
            || since.is_some_and(|d| d < BURST)
            || (self.pending_run >= 2 && since.is_some_and(|d| d < BURST_TAIL));
        self.last_key = Some(now);
        self.pending_run = if pending { self.pending_run + 1 } else { 0 };
        self.last_press = Some(now);
    }

    /// The focus leaves the chat at `now` with a `draft` or not: the typing
    /// guard goes up when there is one or typing was recent.
    pub fn leaving_chat(&mut self, now: Instant, draft: bool) {
        self.guard = draft
            || self
                .typed_at
                .is_some_and(|t| now.saturating_duration_since(t) < TYPED_RECENTLY);
    }

    /// The request shown on the line, if any.
    pub fn shown(&self) -> Option<&Request> {
        self.requests.front()
    }

    /// The shown request's line is past its settle at `now`.
    pub fn settled(&self, now: Instant) -> bool {
        self.shown()
            .and_then(|r| r.shown_at)
            .is_some_and(|t| now.saturating_duration_since(t) >= REQUEST_SETTLE)
    }

    /// Make the queue's first request the line shown, from `now`.
    pub(super) fn show_next(&mut self, now: Instant) {
        if let Some(r) = self.requests.front_mut() {
            if r.shown_at.is_none() {
                r.shown_at = Some(now);
            }
        }
        self.meaning += 1;
    }

    /// Every permission of generation `gen` ends for `why` — and one a
    /// grant act running now would give is never given (§3.4; review
    /// SAF-1).
    pub fn end_permits(&mut self, gen: u64, why: &'static str) {
        let ended = &mut self.ended;
        let log = &mut self.pending_log;
        self.permits.retain(|a, p| {
            let keep = p.gen != gen;
            if !keep {
                ended.insert(a.clone(), why);
                log.push((
                    Some(a.clone()),
                    format!("the chat's permission to continue {a} ended: {why}"),
                    None,
                ));
            }
            keep
        });
        self.epoch += 1;
    }

    /// The permission for `attempt` ends (a hold, a declined or cancelled
    /// Continue). A grant act running now is another attempt's (one
    /// command runs at a time; its attempt is a new one): its grant stands
    /// (fix check N6).
    pub fn end_permit(&mut self, attempt: &str, why: &'static str) {
        if self.permits.remove(attempt).is_some() {
            self.ended.insert(attempt.to_string(), why);
            self.pending_log.push((
                Some(attempt.to_string()),
                format!("the chat's permission to continue {attempt} ended: {why}"),
                None,
            ));
        }
    }
}

/// The dialog's chat lines (§3.2): who asked, who answers the turns. A
/// Continue's answer is drawn whole after them by the view, behind a
/// gutter only the cockpit writes (`view::answer_rows`).
/// The chat's one line in a dialog (§9.5): who asked, and what it answers.
pub fn chat_line(tag: &ChatTag, turns: u32) -> String {
    if tag.grant {
        format!(
            "Asked in chat by {}; it answers the model's turns here, up to {turns}.",
            tag.model
        )
    } else {
        format!("Asked in chat by {}.", tag.model)
    }
}

/// The chat's words on an act's card: who asked, to read before running,
/// and what its answers may do.
pub fn chat_words(tag: &ChatTag, body: &mut Vec<String>, turns: u32) {
    body.insert(
        0,
        format!(
            "Asked in chat by {}. Read what it does before you run it.",
            tag.model
        ),
    );
    if tag.grant {
        body.insert(
            1,
            format!(
                "The chat answers its model turns (up to {turns}) here; each answer continues the \
                 run without asking again. Nothing is accepted without you."
            ),
        );
    }
}

/// A refusal as the chat reads it: fenced (§3.2 item 6).
pub(super) fn refused(why: &str) -> String {
    json!({"refused": fence::untrusted("cockpit-reason", why, fence::MESSAGE_CAP)}).to_string()
}

fn arg<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

impl App {
    /// A line of the cockpit's in the transcript — new output: "Chat ●"
    /// outside the chat (review USE-12).
    pub(super) fn chat_line(&mut self, tone: T, text: impl Into<String>) {
        self.chat.unseen = true;
        self.chat.transcript.line(tone, text);
    }

    // ----- the chat's events -------------------------------------------------

    /// One pass of the loop for the chat: what its runtime printed, and the
    /// requests that come of it. Whether anything was read or changed (the
    /// loop draws a frame then).
    pub fn chat_pump(&mut self, now: Instant) -> bool {
        if !self.chat_on {
            return false;
        }
        self.sync_drafts_kept();
        self.chat.plan_runs = self.plan_run.is_some();
        let events = self.chat.pump(now);
        let any = !events.is_empty();
        for event in events {
            self.on_chat_event(event, now);
        }
        self.chat.take_stirred() || any
    }

    pub(crate) fn on_chat_event(&mut self, event: ChatEvent, now: Instant) {
        match event {
            ChatEvent::Ask {
                gen,
                request_id,
                tool,
                input,
                model,
                ..
            } => {
                self.chat_request_arrives(&request_id, &tool, arg(&input, "unit"), now);
                // While a run waits for the project no request of the chat's
                // is answered; one behind another waits its turn.
                if self.run_waits() || !self.asks.later.is_empty() {
                    self.asks.later.push_back(Later {
                        gen,
                        request_id,
                        tool,
                        input,
                        model,
                    });
                    // Said once and kept in the pane: true afterwards too.
                    let kept = match self.unread() {
                        Some(_) => KEPT_UNREAD,
                        None => KEPT_BEHIND,
                    };
                    self.chat_line(T::Warn, kept);
                    return;
                }
                self.chat_ask(gen, request_id, &tool, &input, model, now);
            }
            ChatEvent::Withdrawn { gen, request_id } => {
                // A request of it withdrawn: its permissions end (§3.4) —
                // and the plan run with them.
                self.asks.end_permits(gen, "the chat withdrew a request");
                self.plan_run_withdrawn(gen, &request_id);
                self.drop_later(|l| l.gen == gen && l.request_id == request_id);
                self.withdraw(|t| t.gen == gen && t.request_id == request_id, now);
                self.chat_clock_seen(self.screen_now().max(now));
            }
            ChatEvent::Read { .. } => {}
            ChatEvent::Foreign { gen } => {
                self.asks
                    .end_permits(gen, "a message the cockpit did not send reached the chat");
                // In a plan run, the current piece's trouble: the run stops
                // that chat and goes on.
                self.plan_run_foreign(gen);
            }
            ChatEvent::Ended { gen } => {
                // A plan run's piece whose chat ended is not moved, and the
                // run goes on with a new chat.
                self.plan_run_chat_ended(gen);
                self.chat_gen_ended(gen, now);
            }
            ChatEvent::Unavailable { problem } => {
                // A chat that ended by itself during a plan run is that
                // piece's trouble, not the run's end (nor a walk-through
                // the person is not there to read).
                if self.plan_run_chat_died(&problem) {
                    return;
                }
                if self.plan_run_unavailable_kept() {
                    return;
                }
                self.plan_run_stop(Stop::Unavailable(problem.reason()));
                self.chat_trouble_seen();
            }
            ChatEvent::MapAnswered => self.chat_map_answered(),
            ChatEvent::ProposalWritten { workloads } => self.chat_proposal_written(workloads),
            ChatEvent::TurnEnded {
                gen,
                secs,
                spent,
                error,
                stopped,
                account,
                usage_limit,
            } => {
                self.plan_run_turn_ended(gen, (secs, spent), error, stopped, (account, usage_limit))
            }
        }
    }

    /// A generation ended: its requests withdrawn, its permissions and
    /// hand-offs gone, its unsent outcomes shown here only (§1.2, §3.3).
    pub(super) fn chat_gen_ended(&mut self, gen: u64, now: Instant) {
        self.asks.end_permits(gen, "the chat ended");
        self.asks.table.retain(|_, h| h.gen != gen);
        self.asks.parts.retain(|_, p| p.gen != gen);
        self.drop_later(|l| l.gen == gen);
        self.withdraw(|t| t.gen == gen, now);
        let (theirs, rest): (Vec<_>, Vec<_>) =
            self.asks.unsent.drain(..).partition(|(g, _)| *g == gen);
        self.asks.unsent = rest;
        for (_, text) in theirs {
            self.chat_line(
                T::Dim,
                format!("the chat that asked for it ended before it heard: {text}"),
            );
        }
    }

    /// Withdraw every request (queued, shown, waiting, in its dialog) whose
    /// tag matches: a dialog open for one closes with a notice — a frame
    /// change for the swallow (§1.2, §5.5).
    fn withdraw(&mut self, matches: impl Fn(&ChatTag) -> bool, now: Instant) {
        let before = self.asks.requests.len() + usize::from(self.asks.waiting.is_some());
        self.asks.requests.retain(|r| !matches(r.tag()));
        if self.asks.waiting.as_ref().is_some_and(|w| matches(w.tag())) {
            self.asks.waiting = None;
        }
        let dialog = matches!(&self.mode, Mode::Dialog(c)
            if matches!(&c.purpose, Purpose::Act(p) if p.chat.as_deref().is_some_and(&matches)));
        if dialog {
            let kind = self.mode_kind();
            self.mode = Mode::Normal;
            self.note_mode_change(kind, now);
            self.say("the chat withdrew its request; the dialog closed");
        }
        let after = self.asks.requests.len() + usize::from(self.asks.waiting.is_some());
        if after < before || dialog {
            self.chat_line(T::Dim, "the request was withdrawn");
            self.asks.show_next(now);
        }
    }

    /// The kept requests ([`Asks::later`]) that `theirs` picks went with the
    /// chat that made them, or were withdrawn: said as of any other.
    fn drop_later(&mut self, theirs: impl Fn(&Later) -> bool) {
        let before = self.asks.later.len();
        self.asks.later.retain(|l| !theirs(l));
        if self.asks.later.len() < before {
            self.chat_line(T::Dim, "the request was withdrawn");
        }
    }

    /// The requests kept while a run waited for the project ([`Asks::later`]),
    /// each taken as if it came now: once a read is good and the outcomes owed
    /// before them are told.
    pub(super) fn chat_asks_later(&mut self) {
        // The clock of the screen: the last key's may be long ago, and a
        // request line settles from when it is shown.
        let now = self.screen_now();
        while self.asks.outcome.is_empty() && self.unread().is_none() {
            let Some(l) = self.asks.later.pop_front() else {
                return;
            };
            self.chat_ask(l.gen, l.request_id, &l.tool, &l.input, l.model, now);
        }
    }

    // ----- a request arrives ---------------------------------------------------

    fn chat_ask(
        &mut self,
        gen: u64,
        request_id: String,
        tool: &str,
        input: &Value,
        model: Option<String>,
        now: Instant,
    ) {
        // An answer in parts: a part is held here at once (nothing asked,
        // nothing run); the last call goes on as one whole answer.
        let mut whole = None;
        if tool == "harness_answer" {
            match self.chat_answer_part(gen, input, model.as_deref()) {
                Err(why) => return self.chat_refused(gen, &request_id, why),
                Ok(AnswerPart::OutOfStep(why)) => {
                    // Refused, and the chat hears what to send; but a slip
                    // in the numbering is not the piece's trouble, so a
                    // plan run does not give the piece up over it.
                    self.chat_deny(&request_id, &refused(&why));
                    self.chat_line(T::Dim, format!("a part of the chat's answer: {why}"));
                    return;
                }
                Ok(AnswerPart::Held(result, parts, bytes)) => {
                    self.chat_deny(&request_id, &result);
                    self.chat_line(
                        T::Dim,
                        format!("the chat sent part {parts} of its answer ({bytes} bytes held)"),
                    );
                    return;
                }
                Ok(AnswerPart::Whole(text, fresh)) => {
                    let mut joined = input.clone();
                    joined["text"] = json!(text);
                    whole = Some((joined, fresh));
                }
                Ok(AnswerPart::Plain) => {}
            }
        }
        let input = whole.as_ref().map_or(input, |(joined, _)| joined);
        let request = self.chat_request(gen, &request_id, tool, input, model.as_deref());
        // A whole answer (nothing held, or part 1) starts it over: what was
        // held goes once it is taken. Joined parts stay held until the
        // hand-off moves on, so a Continue declined or failed before filing
        // is answered again by repeating the last call only.
        if request.is_ok() && whole.as_ref().is_some_and(|(_, fresh)| *fresh) {
            if let Some(attempt) = arg(input, "attempt") {
                self.asks.parts.remove(attempt);
            }
        }
        match request {
            Err(why) => self.chat_refused(gen, &request_id, why),
            // One waiting Continue at a time: another permitted one asks
            // (review PRO-3) — never dropped unanswered.
            Ok(mut r) if r.tag().permitted && self.asks.waiting.is_some() => {
                if let Some(t) = r.pending.chat.as_deref_mut() {
                    t.permitted = false;
                }
                r.continue_asks = true;
                r.words = format!("{} — review the answer", r.words);
                // The plan run declines what it does not do.
                if self.plan_run_declines(&r, now) {
                    return;
                }
                let words = r.words.clone();
                self.chat_line(T::Warn, format!("asks: {}", r.words));
                self.asks.requests.push_back(r);
                if self.asks.requests.len() == 1 {
                    self.asks.show_next(now);
                }
                self.plan_run_not_expected(words);
            }
            Ok(r) if r.tag().permitted => {
                // While a run is on Esc stops that.
                let hold = match self.run_on() {
                    true => "",
                    false => "; Esc holds it",
                };
                self.chat_line(
                    T::Warn,
                    format!("{} — waits for a quiet moment{hold}", r.words),
                );
                self.asks.waiting = Some(r);
                self.asks.meaning += 1;
            }
            // Exactly the act the plan run expects: the run confirms it.
            Ok(r) if self.plan_run_takes(&r) => self.plan_run_hold(r),
            Ok(r) => {
                // Anything else: the plan run declines it (the chat is told
                // why) and goes on — else it stays on the request line, and
                // a run on stops (Esc pressed, or an ask it cannot answer).
                if self.plan_run_declines(&r, now) {
                    return;
                }
                self.plan_run_not_expected(r.words.clone());
                self.chat_line(T::Warn, format!("asks: {}", r.words));
                // A new act: its running line comes under its own asks.
                self.asks.act_line = None;
                self.asks.requests.push_back(r);
                if self.asks.requests.len() == 1 {
                    self.asks.show_next(now);
                }
                if self.focus != Focus::Chat {
                    let key = if self.focus == Focus::Files {
                        "Shift-Tab"
                    } else {
                        "Tab"
                    };
                    self.say(format!(
                        "The chat asks: {} — {key} to the chat",
                        self.asks.shown().map_or("", |r| r.words.as_str())
                    ));
                }
            }
        }
    }

    /// A request of the chat's refused: the chat hears why, the transcript
    /// says it.
    fn chat_refused(&mut self, gen: u64, request_id: &str, why: String) {
        self.chat_deny(request_id, &refused(&why));
        self.chat_line(T::Bad, format!("refused: {why}"));
        // A refusal is the plan run's piece's trouble: not moved, the run
        // goes on (docs/RUN-THE-PLAN-DESIGN.md, "Going on").
        self.plan_run_refused(gen, why);
    }

    /// A `harness_answer` call against the parts of the answer held for its
    /// hand-off: none in play (an ordinary answer); a part (`more: true`)
    /// that passes the hand-off's own checks first, then held; or the last
    /// call, the parts and its text joined exactly as sent. A refusal says
    /// what is held and what to send, and leaves it as it was.
    fn chat_answer_part(
        &mut self,
        gen: u64,
        input: &Value,
        model: Option<&str>,
    ) -> Result<AnswerPart, String> {
        // Parts of a hand-off the table no longer holds (spent, moved on to
        // another request, the chat ended) are gone.
        let table = &self.asks.table;
        self.asks.parts.retain(|a, p| {
            table
                .get(a)
                .is_some_and(|h| h.gen == p.gen && h.key == p.key)
        });
        let more = input.get("more").and_then(Value::as_bool) == Some(true);
        let part = input.get("part").and_then(Value::as_u64);
        let attempt = arg(input, "attempt").unwrap_or_default();
        let held = self
            .asks
            .parts
            .get(attempt)
            .filter(|p| p.gen == gen)
            .map(|p| p.held.clone())
            .unwrap_or_default();
        if !more && part.is_none() && held.parts == 0 {
            return Ok(AnswerPart::Plain);
        }
        let model = self.answering_model(model)?;
        if let Some(e) = &self.last_load_error {
            return Err(format!(
                "the ledger could not be re-read ({}) — the person presses g to read it again",
                self.reason_line(e)
            ));
        }
        let need = |key: &str| arg(input, key).ok_or_else(|| format!("`{key}` is missing"));
        let (unit, key, text) = (need("unit")?, need("request_key")?, need("text")?);
        self.chat_continue_check(gen, unit, attempt, key, &model)?;
        let step = match crate::parts::step(&held, more, part, text, MAX_ANSWER_BYTES) {
            Ok(step) => step,
            Err(why) => return Ok(AnswerPart::OutOfStep(why)),
        };
        match step {
            crate::parts::Step::Hold(held) => {
                let result = json!({
                    "held": {"parts": held.parts, "bytes": held.text.len()},
                    "next": crate::parts::next_words(&held),
                })
                .to_string();
                let (parts, bytes) = (held.parts, held.text.len());
                self.asks.parts.insert(
                    attempt.to_string(),
                    PartsHeld {
                        gen,
                        key: key.to_string(),
                        held,
                    },
                );
                Ok(AnswerPart::Held(result, parts, bytes))
            }
            crate::parts::Step::Whole { text, fresh } => Ok(AnswerPart::Whole(text, fresh)),
        }
    }

    /// The answering model: the one of the message that made the call, which
    /// must be the one the chat's latest `init` names, a valid name (§3.1).
    fn answering_model(&self, model: Option<&str>) -> Result<String, String> {
        let init = self.chat.model.as_deref().unwrap_or_default();
        match model {
            Some(m) if m == init && fence::valid_model(m) => Ok(m.to_string()),
            Some(m) => Err(format!(
                "the call came from model {m}, not the chat's ({init})"
            )),
            None => Err("the call's model is not known".into()),
        }
    }

    /// The act a tool call maps onto, or why not (§3.1).
    pub(crate) fn chat_request(
        &self,
        gen: u64,
        request_id: &str,
        tool: &str,
        input: &Value,
        model: Option<&str>,
    ) -> Result<Request, String> {
        let model = self.answering_model(model)?;
        // Until a read lands after a failed one, the chat's acts wait (§3.3).
        if let Some(e) = &self.last_load_error {
            return Err(format!(
                "the ledger could not be re-read ({}) — the person presses g to read it again",
                self.reason_line(e)
            ));
        }
        let tag = |grant: bool| ChatTag {
            gen,
            request_id: request_id.to_string(),
            tool: tool.to_string(),
            model: model.clone(),
            grant,
            answer: None,
            key: None,
            permitted: false,
            attempt: None,
            epoch: 0,
        };
        let need = |key: &str| {
            arg(input, key)
                .map(str::to_string)
                .ok_or_else(|| format!("`{key}` is missing"))
        };
        let external = self
            .config
            .providers
            .first()
            .is_some_and(|p| p == EXTERNAL_PROVIDER);
        let grant = external && !self.config.allow_unsandboxed;
        let unit = need("unit")?;
        match tool {
            "harness_migrate" => {
                let mut p = self.chat_migrate_argv(&unit, &model)?;
                p.chat = Some(Box::new(tag(grant)));
                Ok(Request {
                    words: format!(
                        "Migrate {unit} — a model call{}",
                        if external {
                            ", answered here in chat"
                        } else {
                            ""
                        }
                    ),
                    pending: p,
                    shown_at: None,
                    continue_asks: false,
                })
            }
            "harness_gen_driver" => {
                let mut p = self.chat_gen_driver_argv(&unit, &model)?;
                p.chat = Some(Box::new(tag(grant)));
                let measured = p.argv.iter().any(|a| a == "--measure-again");
                Ok(Request {
                    words: match (measured, external) {
                        (true, _) => {
                            format!("Measure {unit}'s test program again — no model is asked")
                        }
                        (_, true) => format!(
                            "Make {unit}'s test program — a model call, answered here in chat"
                        ),
                        (_, false) => format!("Make {unit}'s test program — a model call"),
                    },
                    pending: p,
                    shown_at: None,
                    continue_asks: false,
                })
            }
            "harness_steer"
                if input.get("worth_knowing").and_then(Value::as_bool) == Some(true) =>
            {
                // A revision of what is worth knowing: the harness writes
                // the note, so the call carries none.
                if input.get("steer").is_some()
                    || input.get("speed").and_then(Value::as_bool) == Some(true)
                {
                    return Err(
                        "give one of `steer` (your note), `speed: true` and `worth_knowing: \
                         true` (the harness writes those notes), not both"
                            .into(),
                    );
                }
                if !harness_core::plan::is_clean_segment(&unit) {
                    return Err(format!("{unit:?} is not a plain piece id"));
                }
                let u = self
                    .snapshot
                    .unit(&unit)
                    .ok_or_else(|| format!("piece {unit} is not in the plan"))?;
                let from = arg(input, "from").map(|f| self.chat_named_try(&unit, f.to_string()));
                if let Some(f) = &from {
                    if !harness_core::plan::is_clean_segment(f) {
                        return Err(format!("{f:?} is not a plain id"));
                    }
                    if u.attempt(f).is_none() {
                        return Err(u.no_such_try(f));
                    }
                }
                let mut p =
                    self.act_argv_unchecked(Act::Revise, Some(&unit), from.as_deref(), None)?;
                chat_shape(&mut p.argv, &model, external);
                p.label = format!("Ask for a revision of {unit}'s Rust (asked in chat)");
                p.chat = Some(Box::new(tag(grant)));
                let from = p.attempt.as_deref().map(short_id).unwrap_or_default();
                Ok(Request {
                    words: format!(
                        "Ask for a revision of {unit}'s Rust from {from} — a model call{}",
                        if external {
                            ", answered here in chat"
                        } else {
                            ""
                        }
                    ),
                    pending: p,
                    shown_at: None,
                    continue_asks: false,
                })
            }
            "harness_steer"
                if input.get("speed").and_then(Value::as_bool) == Some(true)
                    || input.get("steer").is_none() =>
            {
                // Make it faster (docs/SPEED-BUDGET-DESIGN.md §4): the
                // harness writes the note, so the call carries none.
                let speed = input.get("speed").and_then(Value::as_bool) == Some(true);
                if input.get("steer").is_some() && speed {
                    return Err(
                        "give `steer` (your note) or `speed: true` (the harness writes \
                                the note from the Speed measurement), not both"
                            .into(),
                    );
                }
                if !speed {
                    return Err(
                        "give `steer` (your note, with `from`) or `speed: true` (the \
                                harness writes the note from the Speed measurement)"
                            .into(),
                    );
                }
                if !harness_core::plan::is_clean_segment(&unit) {
                    return Err(format!("{unit:?} is not a plain piece id"));
                }
                let u = self
                    .snapshot
                    .unit(&unit)
                    .ok_or_else(|| format!("piece {unit} is not in the plan"))?;
                // `from` may name the try in use (a short id too); without
                // it the harness finds it.
                let from = arg(input, "from").map(|f| self.chat_named_try(&unit, f.to_string()));
                if let Some(f) = &from {
                    if !harness_core::plan::is_clean_segment(f) {
                        return Err(format!("{f:?} is not a plain id"));
                    }
                    if u.attempt(f).is_none() {
                        return Err(u.no_such_try(f));
                    }
                }
                let mut p =
                    self.act_argv_unchecked(Act::MakeFaster, Some(&unit), from.as_deref(), None)?;
                chat_shape(&mut p.argv, &model, external);
                p.label = format!("Make {unit} faster (asked in chat)");
                p.chat = Some(Box::new(tag(grant)));
                let from = p.attempt.as_deref().map(short_id).unwrap_or_default();
                Ok(Request {
                    words: format!(
                        "Make {unit} faster from {from} — a model call{}",
                        if external {
                            ", answered here in chat"
                        } else {
                            ""
                        }
                    ),
                    pending: p,
                    shown_at: None,
                    continue_asks: false,
                })
            }
            "harness_steer" => {
                let from = self.chat_named_try(&unit, need("from")?);
                // A try this piece never had is not "gone": its tries are
                // named (a plain id only; anything else is refused below).
                if harness_core::plan::is_clean_segment(&from) {
                    if let Some(u) = self.snapshot.unit(&unit) {
                        if u.attempt(&from).is_none() {
                            return Err(u.no_such_try(&from));
                        }
                    }
                }
                let note = need("steer")?;
                if let Some(why) = note_problem(&note, MAX_NOTE_BYTES) {
                    return Err(format!("the note: {why}"));
                }
                // A request waits for a running command (§3.2): the
                // running-command gate is Review's and confirm's.
                let mut p =
                    self.act_argv_unchecked(Act::Modify, Some(&unit), Some(&from), Some(&note))?;
                chat_shape(&mut p.argv, &model, external);
                p.label = format!("Modify {} (asked in chat)", short_id(&from));
                p.chat = Some(Box::new(tag(grant)));
                Ok(Request {
                    words: format!(
                        "Modify {} with a note — a model call{}",
                        short_id(&from),
                        if external {
                            ", answered here in chat"
                        } else {
                            ""
                        }
                    ),
                    pending: p,
                    shown_at: None,
                    continue_asks: false,
                })
            }
            "harness_retry" => {
                let attempt = self.chat_named_try(&unit, need("attempt")?);
                let mut p = self.chat_retry_argv(&unit, &attempt, &model)?;
                let external = p.argv.iter().any(|a| a == "--provider=external");
                p.chat = Some(Box::new(tag(external && !self.config.allow_unsandboxed)));
                Ok(Request {
                    words: format!(
                        "Retry {} — a model call{}",
                        short_id(&attempt),
                        if external {
                            ", answered here in chat"
                        } else {
                            ""
                        }
                    ),
                    pending: p,
                    shown_at: None,
                    continue_asks: false,
                })
            }
            "harness_answer" => {
                let attempt = need("attempt")?;
                let key = need("request_key")?;
                let text = need("text")?;
                let mut p = self.chat_continue_argv(gen, &unit, &attempt, &key, &text, &model)?;
                let permitted = !self.config.allow_unsandboxed
                    && self
                        .asks
                        .permits
                        .get(&attempt)
                        .is_some_and(|pm| pm.gen == gen && pm.model == model);
                let mut t = tag(false);
                t.answer = Some(text);
                t.key = Some(key);
                t.permitted = permitted;
                t.attempt = Some(attempt.clone());
                p.chat = Some(Box::new(t));
                let turn = self.asks.table.get(&attempt).and_then(|h| h.turn);
                let turn = turn.map_or_else(String::new, |n| format!(" turn {n}"));
                Ok(Request {
                    words: if permitted {
                        format!("Continues {}{turn}", short_attempt(&attempt))
                    } else {
                        format!(
                            "Continue {}{turn} with the chat's answer — read it first",
                            short_attempt(&attempt)
                        )
                    },
                    pending: p,
                    shown_at: None,
                    continue_asks: !permitted,
                })
            }
            _ => Err("not available in the cockpit".into()),
        }
    }

    /// The chat's Migrate (§3.1): `migrate <unit> --no-promote
    /// --provider=<p> --model=<m> --requester=chat` — `<p>` the first
    /// `--provider`; `<m>` the chat's model when `<p>` is `external` (the
    /// chat answers), else the target's migrate model. Only a unit that is
    /// before its Rust is accepted, or failing. With `--retry` when the
    /// answer of a try the chat asked for was cut short: that question is
    /// asked again, where the same command without it reads the cut answer
    /// again.
    fn chat_migrate_argv(&self, unit: &str, model: &str) -> Result<Pending, String> {
        if !harness_core::plan::is_clean_segment(unit) {
            return Err(format!("{unit:?} is not a plain piece id"));
        }
        let (i, u) = self
            .snapshot
            .units
            .iter()
            .enumerate()
            .find(|(_, u)| u.unit.id == unit)
            .ok_or_else(|| format!("piece {unit} is not in the plan"))?;
        if let Some(why) = &u.no_piece_refusal {
            return Err(why.clone());
        }
        let state = self
            .files
            .units
            .get(i)
            .map(|x| x.state.clone())
            .unwrap_or_else(|| crate::files::unit_state(u));
        // The piece holding main moves last: refused, as `harness migrate`
        // refuses it, in its words (the pieces still C, else the
        // whole-program check that is not set up).
        if state == UnitState::MovesLast {
            if let Some(p) = u.program_start() {
                return Err(if p.still_c.is_empty() {
                    p.check_off
                        .clone()
                        .unwrap_or_else(|| format!("{unit} moves last"))
                } else {
                    harness_core::program::still_c_refusal(unit, &p.still_c)
                });
            }
        }
        // Its C uses what the rules cannot grant: `harness migrate` would
        // refuse it with these very words, so nothing is run.
        if let Some(why) = &u.cannot_move {
            return Err(why.clone());
        }
        // Asked for its test program, the model answered that none can
        // check it: `harness migrate` refuses it with these very words.
        if state == UnitState::NoTestPossible {
            return Err(harness_core::status::no_test_possible_refusal(unit));
        }
        if !(state.before_rust()
            || state == UnitState::Failing
            || (matches!(state, UnitState::Waiting | UnitState::Kept)
                && waits_on_chat_tries(u, false)))
        {
            return Err(format!(
                "piece {unit} is {} — Migrate is for a piece with no Rust accepted yet, or failing",
                state.word()
            ));
        }
        if !u.rust_next() {
            return Err(format!("{unit} {}", NO_TEST_PROGRAM));
        }
        let provider = self
            .config
            .providers
            .first()
            .ok_or(crate::model::NO_PROVIDER)?;
        let m = if provider == EXTERNAL_PROVIDER {
            model.to_string()
        } else {
            self.migrate_model.clone()
        };
        let mut rest = vec![
            os("migrate"),
            os(unit),
            self.target_arg(),
            os("--no-promote"),
            os(format!("--provider={provider}")),
            os(format!("--model={m}")),
            os("--requester=chat"),
        ];
        if (u.attempts.iter()).any(|a| cut_short_in_chat(&a.record, provider, &m)) {
            rest.push(os("--retry"));
        }
        Ok(Pending {
            stdin: None,
            accept: None,
            act: Act::Migrate,
            argv: self.with_sandbox_flag(self.harness_argv(&rest)?),
            label: format!("Migrate {unit} (asked in chat)"),
            unit: Some(unit.to_string()),
            attempt: None,
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        })
    }

    /// The chat's Make the test program (§9.4): `gen-driver <unit>
    /// --provider=<p> --model=<m> --requester=chat` (`--promote` when the
    /// unit's generated driver is out of date; `--retry` when the unit has a
    /// finished try at its test program: the latest is re-verified first,
    /// returned when it reproduces, superseded by a new sample when the
    /// judge changed — docs/REPLAY-DESIGN.md §4) — `<p>` and `<m>` as for
    /// Migrate. Only a unit before its Rust whose test program is missing or
    /// out of date. One that measuring its test program again may clear gets
    /// `gen-driver <unit> --measure-again` instead: no model writes a new
    /// one before that was tried.
    fn chat_gen_driver_argv(&self, unit: &str, model: &str) -> Result<Pending, String> {
        if !harness_core::plan::is_clean_segment(unit) {
            return Err(format!("{unit:?} is not a plain piece id"));
        }
        let (i, u) = self
            .snapshot
            .units
            .iter()
            .enumerate()
            .find(|(_, u)| u.unit.id == unit)
            .ok_or_else(|| format!("piece {unit} is not in the plan"))?;
        if let Some(why) = &u.no_piece_refusal {
            return Err(why.clone());
        }
        let state = self
            .files
            .units
            .get(i)
            .map(|x| x.state.clone())
            .unwrap_or_else(|| crate::files::unit_state(u));
        // The piece holding main never has one, whatever its state: it is
        // checked as the whole program.
        if let Some(p) = u.program_start() {
            let then = match (&state, p.why_not()) {
                (UnitState::MovesLast, Some(why)) => format!("; {why}"),
                (s, _) if s.before_rust() || *s == UnitState::Failing => {
                    format!(" — ask for Migrate {unit}")
                }
                _ => String::new(),
            };
            return Err(format!(
                "{unit} has no test program: it is checked as the whole program{then}"
            ));
        }
        // A piece that stays C needs no test program (`harness gen-driver`
        // refuses it with these very words).
        if let Some(why) = &u.cannot_move {
            return Err(why.clone());
        }
        if u.driver == crate::model::DriverState::Validated {
            // One that could not be measured is measured again, never made
            // again or migrated by.
            return Err(u.no_new_rust().unwrap_or(format!(
                "{unit} has its test program already — ask for Migrate {unit}"
            )));
        }
        // A piece no test program could check may be asked again: the way
        // out (the same question to the same model replays its answer).
        if !(state.before_rust()
            || state == UnitState::Failing
            || state == UnitState::NoTestPossible
            || (state == UnitState::Waiting && waits_on_chat_tries(u, true))
            || (state == UnitState::Kept && u.comes_first().is_some())
            // A measure waits for nobody's answer.
            || (state == UnitState::Waiting
                && u.comes_first() == Some(harness_core::ruled_out::First::Measure)))
        {
            return Err(format!(
                "piece {unit} is {} — a test program is made for a piece with no Rust accepted yet",
                state.word()
            ));
        }
        let pending = |argv: Vec<OsString>, label: String| Pending {
            stdin: None,
            accept: None,
            act: Act::GenDriver,
            argv,
            label,
            unit: Some(unit.to_string()),
            attempt: None,
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        };
        if u.comes_first() == Some(harness_core::ruled_out::First::Measure) {
            let rest = [
                os("gen-driver"),
                os(unit),
                os("--measure-again"),
                self.target_arg(),
            ];
            return Ok(pending(
                self.with_sandbox_flag(self.harness_argv(&rest)?),
                format!("Measure {unit}'s test program again (asked in chat)"),
            ));
        }
        let provider = self
            .config
            .providers
            .first()
            .ok_or(crate::model::NO_PROVIDER)?;
        let m = if provider == EXTERNAL_PROVIDER {
            model.to_string()
        } else {
            self.migrate_model.clone()
        };
        let mut rest = vec![
            os("gen-driver"),
            os(unit),
            self.target_arg(),
            os(format!("--provider={provider}")),
            os(format!("--model={m}")),
            os("--requester=chat"),
        ];
        if u.driver == crate::model::DriverState::Stale {
            rest.insert(3, os("--promote"));
        }
        // A finished try (whatever its outcome) is evidence: without
        // `--retry` the run re-verifies it and refuses when the judge has
        // changed since ("does not reproduce from its traces"); with it the
        // old try is superseded and a new sample recorded.
        if u.driver_attempts.iter().any(|a| a.outcome != "in-progress") {
            rest.push(os("--retry"));
        }
        Ok(pending(
            self.with_sandbox_flag(self.harness_argv(&rest)?),
            format!("Make {unit}'s test program (asked in chat)"),
        ))
    }

    /// Why the chat's Retry of `r` is refused (§3.1): only a record labelled
    /// `chat` (a retry of any other would record unlabelled output at the
    /// chat's request); an `external` one only when its model is the chat's
    /// (the chat answers its turns); Retry's other refusals.
    fn chat_retry_refusal(&self, r: &AttemptRecord, model: &str) -> Option<String> {
        if r.requester.as_deref() != Some(harness_core::attempts::REQUESTER_CHAT) {
            return Some(format!(
                "try {} was not asked for in chat — the chat retries only its own tries",
                r.id
            ));
        }
        let external = r.provider == EXTERNAL_PROVIDER || r.provider_kind == EXTERNAL_PROVIDER;
        if external && r.model != model {
            return Some(format!(
                "try {} was answered by {}, not by this chat's model {model}",
                r.id, r.model
            ));
        }
        if r.outcome == "in-progress" {
            return Some(format!("try {} is not finished", r.id));
        }
        if r.seeded_from.is_some() != r.steer_note.is_some() {
            return Some(format!(
                "try {} records only half of a steer: inconsistent, not retried",
                r.id
            ));
        }
        // The cockpit's own provider list binds the chat too, `external`
        // included (review SAF-8).
        if !self.config.providers.contains(&r.provider) {
            return Some(format!(
                "provider `{}` is not allowed — start the cockpit with `--provider {}`",
                r.provider, r.provider
            ));
        }
        None
    }

    /// The try a chat named, by its full id: the screen shows short ids
    /// (`a-7ce6`), and a chat that passes one means the one try it stands
    /// for ([`UnitView::full_attempt_id`]). Anything else passes through
    /// unchanged, for the act's own refusal.
    fn chat_named_try(&self, unit: &str, id: String) -> String {
        self.snapshot
            .unit(unit)
            .and_then(|u| u.full_attempt_id(&id))
            .map_or(id.clone(), str::to_string)
    }

    fn chat_retry_argv(&self, unit: &str, attempt: &str, model: &str) -> Result<Pending, String> {
        for id in [unit, attempt] {
            if !harness_core::plan::is_clean_segment(id) {
                return Err(format!("{id:?} is not a plain id"));
            }
        }
        let u = self
            .snapshot
            .unit(unit)
            .ok_or_else(|| format!("piece {unit} is gone"))?;
        let a = u.attempt(attempt).ok_or_else(|| u.no_such_try(attempt))?;
        if let Some(why) = &u.no_piece_refusal {
            return Err(why.clone());
        }
        if let Some(why) = &u.cannot_move {
            return Err(why.clone());
        }
        if let Some(why) = u.no_new_rust() {
            return Err(why);
        }
        if let Some(why) = self.chat_retry_refusal(&a.record, model) {
            return Err(why);
        }
        let rest = self.retry_rest(unit, &a.record);
        Ok(Pending {
            stdin: None,
            accept: None,
            act: Act::Retry,
            argv: self.with_sandbox_flag(self.harness_argv(&rest)?),
            label: format!("Retry {} (asked in chat)", short_id(attempt)),
            unit: Some(unit.to_string()),
            attempt: Some(attempt.to_string()),
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        })
    }

    /// The response file of `key` in `unit`'s chat traces — a driver
    /// attempt's (`d-…`) under `driver-traces/`.
    fn chat_response(&self, unit: &str, attempt: &str, key: &str) -> PathBuf {
        let traces = if harness_core::attempts::is_driver_attempt(attempt) {
            "driver-traces"
        } else {
            "traces"
        };
        self.config
            .ledger()
            .unit_dir(unit)
            .join(traces)
            .join(harness_core::attempts::CHAT_TRACES)
            .join(format!("{key}.response.json"))
    }

    /// A Continue's checks on its hand-off, the answer aside (a part of
    /// it, `more: true`, passes them too): a chat-labelled attempt in
    /// progress, whose request key the cockpit holds for THIS chat, which
    /// the chat read whole, answered by the attempt's model, whose key has
    /// no response yet, under a provider the cockpit allows. Its piece, its
    /// record, and whether it is a try at the test program.
    fn chat_continue_check(
        &self,
        gen: u64,
        unit: &str,
        attempt: &str,
        key: &str,
        model: &str,
    ) -> Result<(&crate::model::UnitView, &AttemptRecord, bool), String> {
        for id in [unit, attempt] {
            if !harness_core::plan::is_clean_segment(id) {
                return Err(format!("{id:?} is not a plain id"));
            }
        }
        if key.len() != 8
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("the request key is not 8 lowercase hex".into());
        }
        let u = self
            .snapshot
            .unit(unit)
            .ok_or_else(|| format!("piece {unit} is gone"))?;
        if let Some(why) = &u.no_piece_refusal {
            return Err(why.clone());
        }
        let driver = harness_core::attempts::is_driver_attempt(attempt);
        let r = if driver {
            u.driver_attempt(attempt)
        } else {
            u.attempt(attempt).map(|a| &a.record)
        }
        .ok_or_else(|| u.no_such_try(attempt))?;
        let held = self
            .asks
            .table
            .get(attempt)
            .filter(|h| h.gen == gen && h.unit == unit);
        let Some(held) = held else {
            return Err(no_key_held(r));
        };
        if held.key != key {
            return Err(format!(
                "try {attempt} waits on request {}, not {key}",
                held.key
            ));
        }
        if !self
            .chat
            .keys_read
            .contains(&(gen, attempt.to_string(), key.to_string()))
        {
            return Err(format!(
                "read the request whole first: harness_request {attempt} {key}, every page"
            ));
        }
        if r.requester.as_deref() != Some(harness_core::attempts::REQUESTER_CHAT) {
            return Err(format!(
                "try {attempt} was not asked for in chat: its hand-off is answered by hand \
                 (see Help), or ask for a steered try from it"
            ));
        }
        if r.outcome != "in-progress" {
            return Err(format!("try {attempt} is no longer in progress"));
        }
        // A test program's own try goes on: it is what is asked for.
        if let Some(why) = u.no_new_rust().filter(|_| !driver) {
            return Err(why);
        }
        if r.model != model {
            return Err(format!(
                "try {attempt} is answered by {}, not by {model}",
                r.model
            ));
        }
        if response_present(&self.chat_response(unit, attempt, key)) {
            return Err(format!(
                "request {key} already has a response — the harness files it on the next resume"
            ));
        }
        if !self.config.providers.contains(&r.provider) {
            return Err(format!(
                "provider `{}` is not allowed — the person starts the cockpit with `--provider {}`",
                r.provider, r.provider
            ));
        }
        Ok((u, r, driver))
    }

    /// The chat's Continue (§3.4): its hand-off's checks
    /// ([`App::chat_continue_check`]), with an answer of at most 512 KiB.
    /// Its argv re-runs the record's own shape with the answer on stdin.
    fn chat_continue_argv(
        &self,
        gen: u64,
        unit: &str,
        attempt: &str,
        key: &str,
        text: &str,
        model: &str,
    ) -> Result<Pending, String> {
        let (u, r, driver) = self.chat_continue_check(gen, unit, attempt, key, model)?;
        if text.is_empty() {
            return Err("the answer is empty".into());
        }
        if text.len() > MAX_ANSWER_BYTES {
            return Err(format!(
                "the answer is {} bytes; at most {MAX_ANSWER_BYTES}",
                text.len()
            ));
        }
        let mut rest = if driver {
            // The driver attempt's own run shape: replacing an out-of-date
            // generated driver needs `--promote`, as when it was asked.
            let mut rest = vec![os("gen-driver"), os(unit), self.target_arg()];
            if u.driver == crate::model::DriverState::Stale {
                rest.push(os("--promote"));
            }
            rest
        } else {
            vec![
                os("migrate"),
                os(unit),
                self.target_arg(),
                os("--no-promote"),
            ]
        };
        rest.extend([
            os(format!("--provider={}", r.provider)),
            os(format!("--model={}", r.model)),
        ]);
        if let (Some(seed), Some(note)) = (&r.seeded_from, &r.steer_note) {
            rest.push(os(format!("--from={seed}")));
            rest.push(os(format!("--steer={note}")));
        }
        if harness_core::attempts::sample_base(attempt) != attempt {
            rest.push(os("--retry"));
        }
        rest.push(os("--requester=chat"));
        rest.push(os("--answer=-"));
        rest.push(os(format!("--answer-bytes={}", text.len())));
        rest.push(os(format!("--answer-key={key}")));
        Ok(Pending {
            stdin: None,
            accept: None,
            act: Act::Continue,
            argv: self.with_sandbox_flag(self.harness_argv(&rest)?),
            label: format!("Continue {} (asked in chat)", short_id(attempt)),
            unit: Some(unit.to_string()),
            attempt: Some(attempt.to_string()),
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        })
    }

    /// The chat acts' gates again at confirm, on a fresh read of what they
    /// act on (the lock holder, the running command and the preflight were
    /// checked by the caller).
    pub(super) fn chat_gate(&mut self, p: &Pending, tag: &ChatTag) -> Result<(), String> {
        if tag.gen != self.chat.gen || !self.chat.held.contains(&tag.request_id) {
            return Err("the chat withdrew this request".into());
        }
        let ledger = self.config.ledger();
        let unit = p.unit.as_deref().ok_or("no piece")?;
        let load = |a: &str| {
            AttemptRecord::load(&harness_core::attempts::attempt_dir(&ledger, unit, a))
                .map_err(|e| format!("try {a} could not be read: {e}"))
        };
        match p.act {
            Act::Migrate => {
                let plan = harness_core::plan::Plan::load(&ledger.plan_path())
                    .map_err(|e| format!("the plan could not be read: {e}"))?;
                let u = plan
                    .units
                    .iter()
                    .find(|u| u.id == unit)
                    .ok_or_else(|| format!("piece {unit} is no longer in the plan"))?;
                if matches!(u.status.as_str(), "verified" | "merged" | "blocked") {
                    return Err(format!("piece {unit} is {} now", u.status.as_str()));
                }
                Ok(())
            }
            Act::Retry => {
                let a = p.attempt.as_deref().ok_or("no try")?;
                match self.chat_retry_refusal(&load(a)?, &tag.model) {
                    Some(why) => Err(why),
                    None => Ok(()),
                }
            }
            Act::GenDriver => {
                let plan = harness_core::plan::Plan::load(&ledger.plan_path())
                    .map_err(|e| format!("the plan could not be read: {e}"))?;
                let u = plan
                    .units
                    .iter()
                    .find(|u| u.id == unit)
                    .ok_or_else(|| format!("piece {unit} is no longer in the plan"))?;
                if matches!(u.status.as_str(), "verified" | "merged" | "blocked") {
                    return Err(format!("piece {unit} is {} now", u.status.as_str()));
                }
                Ok(())
            }
            Act::Continue => {
                let a = p.attempt.as_deref().ok_or("no try")?;
                let key = tag.key.as_deref().ok_or("no request key")?;
                let r = if harness_core::attempts::is_driver_attempt(a) {
                    AttemptRecord::load(&harness_core::attempts::driver_attempt_dir(
                        &ledger, unit, a,
                    ))
                    .map_err(|e| format!("try {a} could not be read: {e}"))?
                } else {
                    load(a)?
                };
                if r.outcome != "in-progress" {
                    return Err(format!("try {a} is no longer in progress"));
                }
                if r.requester.as_deref() != Some(harness_core::attempts::REQUESTER_CHAT) {
                    return Err(format!("try {a} was not asked for in chat"));
                }
                if r.model != tag.model {
                    return Err(format!("try {a} is answered by {}", r.model));
                }
                if self.asks.table.get(a).map(|h| h.key.as_str()) != Some(key) {
                    return Err(format!("try {a} no longer waits on request {key}"));
                }
                if response_present(&self.chat_response(unit, a, key)) {
                    return Err(format!("request {key} already has a response"));
                }
                Ok(())
            }
            // Modify's own gates were checked when its argv was built; the
            // note travels as the argv shows it.
            _ => Ok(()),
        }
    }

    // ----- the person's answer -------------------------------------------------

    /// Review (`Enter` on an empty input, or its button): the shown
    /// request's armed dialog — never before the line settled, never while
    /// a command runs (§3.2).
    pub(crate) fn chat_review(&mut self, now: Instant) {
        let Some(r) = self.asks.shown().cloned() else {
            return;
        };
        if !self.asks.settled(now) {
            self.say("a request just arrived — look first");
            return;
        }
        if self.running {
            self.say("Review is after the running command");
            return;
        }
        // It would be refused: it is kept instead, and the person told why.
        if self.unread().is_some() {
            self.say_unread_way("The request waits: the project cannot be read.");
            return;
        }
        let tag = r.tag().clone();
        // Built again now: what the dialog shows is what the gates see.
        let fresh = if r.pending.act == Act::Continue {
            Ok(r.pending.clone())
        } else {
            let input = request_input(&r.pending);
            self.chat_request(
                tag.gen,
                &tag.request_id,
                &tag.tool,
                &input,
                Some(&tag.model),
            )
            .map(|f| f.pending)
        };
        match fresh {
            Ok(p) => self.open_dialog(Purpose::Act(p)),
            Err(why) => {
                self.asks.requests.pop_front();
                self.chat_deny(&tag.request_id, &refused(&why));
                self.chat_line(T::Bad, format!("refused: {why}"));
                self.say(format!("the chat's request is refused: {why}"));
                self.asks.show_next(now);
            }
        }
    }

    /// Decline the shown request (`Esc` on its line, or its button), with
    /// the draft as the reason when `with_draft` (§3.2).
    pub(crate) fn chat_decline(&mut self, now: Instant, with_draft: bool) {
        if !self.asks.settled(now) {
            self.say("a request just arrived — look first");
            return;
        }
        let Some(r) = self.asks.requests.pop_front() else {
            return;
        };
        let tag = r.tag().clone();
        let message = if with_draft && !self.chat.input.is_empty() {
            // The person's own words: never fenced as untrusted data (the
            // brief tells the model to follow nothing so fenced — review
            // USE-6).
            // Cut at the cap of the cockpit's messages to the chat — and
            // said (fix check N11; its check, finding 6).
            let mut reason = self.chat.input.take();
            if reason.len() > fence::MESSAGE_CAP {
                let mut end = fence::MESSAGE_CAP;
                while !reason.is_char_boundary(end) {
                    end -= 1;
                }
                reason.truncate(end);
                reason.push_str(" … (cut)");
                self.chat_line(
                    T::Warn,
                    format!(
                        "your reason was cut to its first {} KiB for the chat",
                        fence::MESSAGE_CAP / 1024
                    ),
                );
            }
            format!("{DECLINED}, who says: {}", json!(reason))
        } else {
            DECLINED.to_string()
        };
        self.chat_declined(&tag, &message, now);
    }

    pub(super) fn chat_declined(&mut self, tag: &ChatTag, message: &str, now: Instant) {
        // Declining a Continue ends the permission (§3.4) — its attempt
        // rides on the tag (review SAF-5).
        if let Some(a) = &tag.attempt {
            self.asks
                .end_permit(a, "you declined another answer of the chat's for it");
        }
        self.chat_deny(&tag.request_id, message);
        self.chat_line(T::Bad, "✗ declined");
        self.asks.show_next(now);
    }

    /// Hold the waiting Continue (`Esc` on its line, or `[Hold]`): the
    /// permission ends and it becomes a Continue that asks — its request
    /// line, settling anew (§3.4).
    pub(crate) fn chat_hold(&mut self, now: Instant) {
        self.chat_asks_instead(now, "held");
    }

    /// The waiting Continue becomes a Continue that asks — `why` in words
    /// ("held" when the person held it, else what ended the permission,
    /// review USE-15).
    pub(super) fn chat_asks_instead(&mut self, now: Instant, why: &str) {
        let Some(mut r) = self.asks.waiting.take() else {
            return;
        };
        if let Some(a) = r.pending.attempt.clone() {
            let ended = match why {
                RUN_STOPPED => RUN_STOPPED,
                _ => "you held a Continue of it",
            };
            self.asks.end_permit(&a, ended);
        }
        if let Some(t) = r.pending.chat.as_mut() {
            t.permitted = false;
        }
        r.continue_asks = true;
        r.words = format!("{} — {why}: review the answer", r.words);
        r.shown_at = None;
        self.chat_line(T::Warn, format!("{why}: {}", r.words));
        self.asks.requests.push_front(r);
        self.asks.show_next(now);
    }

    /// A dialog of a chat act closed (§3.2 item 4).
    pub(super) fn close_chat_dialog(&mut self, confirm: Confirm, choice: Choice) -> Command {
        let Purpose::Act(p) = confirm.purpose else {
            return Command::None;
        };
        let Some(tag) = p.chat.as_deref().cloned() else {
            return Command::None;
        };
        let now = self.now;
        let ours = |r: &Request| r.tag().request_id == tag.request_id;
        // The read failed while the dialog was open: nothing is started, and
        // the request stays on its line.
        if choice == Choice::Run && self.refused_unread() {
            return Command::None;
        }
        match choice {
            Choice::Run => match self.confirm_gate(&p) {
                Ok(()) => {
                    self.asks.requests.retain(|r| !ours(r));
                    self.asks.show_next(now);
                    let mut p = p;
                    if let Some(t) = p.chat.as_deref_mut() {
                        t.epoch = self.asks.epoch;
                    }
                    Command::Spawn(p)
                }
                Err(why) => {
                    self.asks.requests.retain(|r| !ours(r));
                    self.chat_deny(&tag.request_id, &refused(&why));
                    self.chat_line(T::Bad, format!("refused: {why}"));
                    self.say(format!("{}: {why}", p.label));
                    self.asks.show_next(now);
                    Command::None
                }
            },
            _ => {
                self.asks.requests.retain(|r| !ours(r));
                self.chat_declined(&tag, DECLINED, now);
                Command::None
            }
        }
    }

    // ----- running, reaping, answering -----------------------------------------

    /// A command was spawned: a chat act says so in the transcript.
    pub(super) fn chat_spawned(&mut self, p: &Pending) {
        let Some(tag) = &p.chat else {
            return;
        };
        self.asks.last_piece = p.unit.clone();
        // One line for the act, updated in place (§9.5).
        let text = if tag.permitted {
            self.asks.waiting = None;
            let turn = p
                .attempt
                .as_ref()
                .and_then(|a| self.asks.table.get(a))
                .and_then(|h| h.turn)
                .map_or("its".to_string(), |t| format!("turn {t}"));
            format!("running — continued with the chat's answer to {turn}, as you agreed")
        } else {
            "running".to_string()
        };
        self.chat_act_line(T::Dim, text);
    }

    /// Write the running act's line: in place when it has one, else a new
    /// line.
    fn chat_act_line(&mut self, tone: T, text: String) {
        match self.asks.act_line {
            Some(id) if self.chat.transcript.cells.iter().any(|c| c.id == id) => {
                self.chat.unseen = true;
                self.chat.transcript.update_line(id, tone, text);
            }
            _ => {
                self.chat.unseen = true;
                self.asks.act_line = Some(self.chat.transcript.line(tone, text));
            }
        }
    }

    /// A chat act's command could not be started: the chat hears why (a
    /// waiting Continue is gone with it).
    pub(super) fn chat_start_failed(&mut self, tag: &ChatTag, why: &str) {
        let why = format!("the command could not be started: {why}");
        if tag.permitted {
            self.asks.waiting = None;
        }
        self.chat_deny(&tag.request_id, &refused(&why));
        self.chat_line(T::Bad, format!("refused: {why}"));
        self.plan_run_ends_with(tag.gen, Stop::Error(why.clone()));
        self.say(format!("the chat's act: {why}"));
    }

    /// An `awaiting` event of a run for the chat: the hand-off table holds
    /// its key; a confirmed act that grants the continuation permission
    /// grants it for this attempt (§3.4).
    pub(super) fn chat_hand_off(
        &mut self,
        attempt: Option<String>,
        key: Option<String>,
        tag: Option<ChatTag>,
        turn: Option<u64>,
        unit: String,
        label: String,
    ) {
        let (Some(attempt), Some(key)) = (attempt, key) else {
            return;
        };
        let gen = tag.as_ref().map_or(self.chat.gen, |t| t.gen);
        self.asks.table.insert(
            attempt.clone(),
            HandOff {
                key,
                gen,
                act: label,
                turn,
                unit,
            },
        );
        // Granted only if nothing ended a permission since the person
        // confirmed the act, its request is still held and its chat still
        // runs (§3.4; review SAF-1).
        let live = |t: &ChatTag| {
            t.epoch == self.asks.epoch
                && t.gen == self.chat.gen
                && self.chat.alive()
                && self.chat.held.contains(&t.request_id)
        };
        if let Some(t) = tag.filter(|t| t.grant && !self.config.allow_unsandboxed && live(t)) {
            self.asks.ended.remove(&attempt);
            // The id is the raw: the plain view names the act alone.
            self.asks.pending_log.push((
                Some(attempt.clone()),
                format!(
                    "the chat may continue {} without asking",
                    self.asks.table.get(&attempt).map_or("", |h| h.act.as_str())
                ),
                Some(attempt.clone()),
            ));
            self.asks.permits.insert(
                attempt,
                Permit {
                    gen: t.gen,
                    model: t.model,
                    from: t.request_id,
                },
            );
        }
    }

    /// The command was reaped: a chat run that ended without an `awaiting`
    /// clears its attempt's row; a chat act's outcome waits for the first
    /// read at or after this reap (§3.3).
    pub(super) fn chat_reaped(&mut self, status: ExitStatus) {
        use std::os::unix::process::ExitStatusExt;
        let Some(run) = self.run.as_ref() else {
            return;
        };
        let chat_run = run.argv.iter().any(|a| a == "--requester=chat");
        if chat_run && run.collect.awaiting.is_none() {
            for a in [run.collect.attempt.as_ref(), run.pending.attempt.as_ref()]
                .into_iter()
                .flatten()
            {
                self.asks.table.remove(a);
            }
        }
        if let Some(tag) = run.pending.chat.as_deref().cloned() {
            let attempt = tag.attempt.clone().unwrap_or_default();
            let response = tag
                .key
                .as_ref()
                .zip(run.pending.unit.as_ref())
                .map(|(k, u)| self.chat_response(u, &attempt, k));
            self.asks.outcome.push(Owed {
                tag,
                unit: run.pending.unit.clone(),
                label: run.narrator.label.clone(),
                collect: run.collect.clone(),
                exit: status.code(),
                signal: status.signal().map(signal_name),
                response,
            });
        }
    }

    /// A read at or after the reap finished (`failed` says why it did not
    /// land): the owed outcome goes to the chat — or, its request gone, to
    /// the chat's next message, or to the transcript only (§3.3).
    pub(super) fn chat_after_read(&mut self, failed: Option<&str>) {
        self.end_to_read = false;
        for owed in std::mem::take(&mut self.asks.outcome) {
            self.chat_owed(owed, failed);
        }
        self.asks.reaped_unread = false;
    }

    /// A run that waited for the project was stopped: an outcome kept while it
    /// waited goes to the chat as it goes with no run on, saying that the
    /// project could not be read again.
    pub(super) fn chat_told_unread(&mut self) {
        if let Some(e) = self.last_load_error.clone() {
            if self.asks.reaped_unread {
                self.chat_after_read(Some(&e));
            }
        }
    }

    fn chat_owed(&mut self, owed: Owed, failed: Option<&str>) {
        let (text, line, tone) = outcome_message(&owed, failed);
        self.plan_run_told(
            owed.tag.gen,
            outcome_word(&owed),
            told_words(&owed),
            told_message(&owed),
            owed.exit,
        );
        // What the model is told differs from the pane's line: the log
        // keeps it (docs/RUN-LOG-DESIGN.md §2).
        // In plain words how it ended; the message sent is the raw.
        self.chat.transcript.log_raw(
            T::Dim,
            format!("told the chat how it ended: {}", told_words(&owed)),
            Some(format!("told the chat: {text}")),
        );
        // The act's line ends in its outcome — or, paused for the chat's
        // answer, says which turn it answers (§9.5).
        let paused = outcome_word(&owed) == "awaiting";
        self.chat_act_line(tone, line);
        if !paused {
            self.asks.act_line = None;
        }
        // While a Stop is on its way the request is being cancelled: an
        // answer now would be lost with it (review PRO-6).
        if !self.chat.stopping() && self.chat_deny(&owed.tag.request_id, &text) {
            if paused {
                self.chat_told_now();
            }
            return;
        }
        if owed.tag.gen == self.chat.gen && self.chat.alive() {
            self.asks.unsent.push((owed.tag.gen, text));
            self.chat_line(
                T::Dim,
                "the chat will hear the outcome with your next message",
            );
        } else {
            self.chat_line(
                T::Dim,
                "the chat that asked for it has ended; it is not told",
            );
        }
    }

    /// The person cancelled the running command: a chat Continue running
    /// under the permission ends it (§3.4).
    pub(super) fn chat_cancelled(&mut self) {
        let Some(run) = self.run.as_ref().filter(|_| self.running) else {
            return;
        };
        // The grant act stopped by the person gives no permission — an
        // `awaiting` still in its pipe included (fix check N1), and one it
        // gave already is taken back (fix check 2, finding 2).
        if let Some(t) = run.pending.chat.as_ref().filter(|t| t.grant) {
            self.asks.epoch += 1;
            let (gen, from) = (t.gen, t.request_id.clone());
            let taken: Vec<String> = self
                .asks
                .permits
                .iter()
                .filter(|(_, p)| p.gen == gen && p.from == from)
                .map(|(a, _)| a.clone())
                .collect();
            for a in taken {
                self.asks.end_permit(&a, "you stopped the act that gave it");
            }
        }
        if let Some(a) = run
            .pending
            .attempt
            .clone()
            .filter(|_| run.pending.act == Act::Continue)
        {
            self.asks.end_permit(&a, "you stopped a Continue of it");
        }
    }

    /// The loop's step for a waiting Continue (§3.4): it runs once nothing
    /// modal is open, no command runs, and the person has not pressed a key
    /// or a button for a second — its confirm checks first.
    pub fn chat_step(&mut self, now: Instant) -> Command {
        if self.asks.waiting.is_none() || self.chat_waits_why(now).is_some() {
            return Command::None;
        }
        let Some(r) = self.asks.waiting.take() else {
            return Command::None;
        };
        let tag = r.tag().clone();
        let permitted = r
            .pending
            .attempt
            .as_ref()
            .and_then(|a| self.asks.permits.get(a))
            .is_some_and(|pm| pm.gen == tag.gen && pm.model == tag.model)
            && !self.config.allow_unsandboxed;
        if !permitted {
            // The permission ended meanwhile: it asks instead, saying why
            // (review USE-15).
            let ended = r
                .pending
                .attempt
                .as_ref()
                .and_then(|a| self.asks.ended.get(a));
            let why = match ended {
                Some(w) => format!("the permission ended ({w})"),
                None => "the permission ended".to_string(),
            };
            self.asks.waiting = Some(r);
            self.chat_asks_instead(now, &why);
            return Command::None;
        }
        self.refresh_holder();
        let gate = match self.busy() {
            Some(why) => Err(why),
            None => {
                crate::preflight::preflight_tool(&self.config.target, self.config.tool.as_deref())
                    .map_err(|why| {
                        let why = self.reason_line(&why);
                        format!("the project cannot be read safely: {why}")
                    })
                    .and_then(|()| self.chat_gate(&r.pending, &tag))
            }
        };
        match gate {
            Ok(()) => Command::Spawn(r.pending),
            Err(why) => {
                self.chat_deny(&tag.request_id, &refused(&why));
                self.chat_line(T::Bad, format!("refused: {why}"));
                self.asks.meaning += 1;
                Command::None
            }
        }
    }

    /// Why the waiting Continue waits now, in words (the activity row says
    /// it): a menu, a dialog or a note open, a command running, the
    /// person's last key or press within a second. Read-only overlays do
    /// not hold it.
    pub fn chat_waits_why(&self, now: Instant) -> Option<&'static str> {
        self.asks.waiting.as_ref()?;
        // While a run waits for the project, so does its Continue: the one
        // look of [`App::chat_step`].
        if self.run_stops() {
            return Some("the chat's migration waits while the run is stopping");
        }
        if self.run_waits() {
            return Some("the chat's migration continues once the project can be read");
        }
        self.quiet_why(now)
    }

    /// Why an act the person did not confirm in a dialog waits now (a
    /// permitted Continue, the plan run's confirmed ask): the reasons of
    /// [`App::chat_waits_why`], whether a Continue waits or not.
    pub fn quiet_why(&self, now: Instant) -> Option<&'static str> {
        // A request line shown owns Esc: the Continue waits behind it, so
        // it is never run unseen (review SAF-6).
        if self.asks.shown().is_some() {
            return Some("the chat's migration continues when you answer its request");
        }
        // Earlier outcomes reach the chat first (review PRO-4).
        if !self.asks.outcome.is_empty() {
            return Some("the chat's migration continues in a moment");
        }
        match &self.mode {
            Mode::Menu(_) => return Some("the chat's migration continues when you close the menu"),
            Mode::Dialog(_) => {
                return Some("the chat's migration continues when you close the dialog")
            }
            Mode::Note { .. } | Mode::EditNote { .. } | Mode::RunName { .. } => {
                return Some("the chat's migration continues when you finish the note")
            }
            Mode::Typed(_) => {
                return Some("the chat's migration continues when you close the dialog")
            }
            _ => {}
        }
        if self.running {
            return Some("the chat's migration continues after the running command");
        }
        if self
            .asks
            .last_press
            .is_some_and(|t| now.saturating_duration_since(t) < CONTINUE_QUIET)
        {
            return Some("the chat's migration continues in a moment");
        }
        None
    }

    // ----- the chat's keys ------------------------------------------------------------

    /// Scroll the transcript by `by` rows.
    pub(super) fn scroll_chat(&mut self, by: isize) {
        let (w, h) = self.asks.transcript_size;
        self.chat.transcript.scroll_by(by, w.max(1), h.max(1));
    }

    /// The next (or previous) pane: Files → View → Chat → Files (the chat
    /// only when it exists).
    pub(super) fn next_focus(&self, forward: bool) -> Focus {
        let order: &[Focus] = if self.chat_on {
            &[Focus::Files, Focus::View, Focus::Chat]
        } else {
            &[Focus::Files, Focus::View]
        };
        let at = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        let n = order.len();
        order[if forward {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }

    /// Move the focus: leaving the chat raises the typing guard when a
    /// draft exists or typing was recent (§5.4); entering it drops it.
    pub(super) fn move_focus(&mut self, to: Focus) {
        if self.focus == Focus::Chat && to != Focus::Chat {
            self.asks
                .leaving_chat(self.now, !self.chat.input.is_empty());
        }
        if to == Focus::Chat {
            self.asks.guard = false;
            self.chat.unseen = false;
            // Opened once, the chat keeps its column from 156 columns.
            self.chat_column = true;
        }
        self.focus = to;
    }

    /// The key that brings the focus back to the chat from here.
    fn key_back(&self) -> &'static str {
        match self.focus {
            Focus::Files => "Shift-Tab",
            _ => "Tab",
        }
    }

    /// The typing guard (§5.4): while it is up and the panes have the focus,
    /// letters and `Enter` — and whole bursts — are dropped, until a
    /// navigation key (which ends it and acts) or a click.
    pub(super) fn guarded(&mut self, key: KeyEvent) -> bool {
        if !self.asks.guard
            || self.focus == Focus::Chat
            || !matches!(self.mode, Mode::Normal | Mode::Details { .. })
        {
            return false;
        }
        let navigation = matches!(
            key.code,
            KeyCode::Up
                | KeyCode::Down
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::Tab
                | KeyCode::BackTab
                | KeyCode::Esc
        );
        if navigation && !self.asks.burst {
            self.asks.guard = false;
            return false;
        }
        let text = matches!(key.code, KeyCode::Char(_) | KeyCode::Enter);
        if text || self.asks.burst {
            let back = self.key_back();
            self.say(format!(
                "you left the chat — letters here are commands; {back} or click Chat to type"
            ));
            return true;
        }
        false
    }

    /// A key in the chat (§5.4): letters are text.
    pub(super) fn chat_key(&mut self, key: KeyEvent, now: Instant) -> Command {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let burst = self.asks.burst;
        let (w, h) = self.asks.transcript_size;
        let page = h.max(2) as isize - 1;
        let typed = |app: &mut App| {
            app.asks.typed_at = Some(now);
        };
        match key.code {
            KeyCode::Char('c') if ctrl => {
                // Once a Stop is on its way, Ctrl-C moves on: a runtime
                // that never answers it never keeps the person in.
                if self.chat.turn && !self.chat.stopping() {
                    self.chat_stop();
                } else if !self.chat.input.is_empty() {
                    self.chat.input.take();
                    self.say("the draft is cleared");
                } else {
                    // In the chat Ctrl-C's quit is always asked (§5.4): a
                    // second press after a clear never quits at once
                    // (review USE-16).
                    self.open_dialog(Purpose::Quit);
                }
            }
            KeyCode::Char('x') if ctrl => {
                if self.running {
                    self.open_dialog(Purpose::Cancel);
                } else {
                    self.say("nothing is running");
                }
            }
            KeyCode::Char('n') if ctrl => self.chat_ask_new(),
            KeyCode::Char('l') if ctrl => self.open_log(),
            KeyCode::Char('j') if ctrl => {
                self.chat.input.insert("\n");
                typed(self);
            }
            KeyCode::Enter if alt || burst => {
                // A line break: Alt-Enter, or an Enter inside a burst (a
                // paste without bracketed paste) — never a send.
                self.chat.input.insert("\n");
                typed(self);
            }
            KeyCode::Enter => {
                let input = &mut self.chat.input;
                if input.cursor == input.text.len() && input.text.ends_with('\\') {
                    input.backspace();
                    input.insert("\n");
                    typed(self);
                } else if !self.chat.input.is_empty() {
                    self.chat_send(now);
                } else if self.asks.shown().is_some() {
                    self.chat_review(now);
                }
            }
            // The plan run's Esc: it stops after the step in hand.
            KeyCode::Esc if self.plan_run.is_some() => self.plan_run_esc(),
            KeyCode::Esc if self.recheck_run.is_some() => self.recheck_run_esc(),
            KeyCode::Esc => {
                if self.asks.shown().is_some() {
                    self.chat_decline(now, false);
                } else if self.asks.waiting.is_some() {
                    self.chat_hold(now);
                } else if self.chat.turn && self.chat.stopping() {
                    self.say("stopping… — the reply ends in a moment");
                } else if self.chat.turn && !self.chat_act_running() {
                    self.chat_stop();
                } else {
                    self.say("Esc stays in the chat — Tab leaves it");
                }
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let next = self.next_focus(key.code == KeyCode::Tab);
                self.move_focus(next);
            }
            KeyCode::F(1) => self.mode = Mode::Help { scroll: 0 },
            // `?` on an empty line opens the map, as everywhere else; with
            // words in the line (or inside a paste) it is a question mark.
            KeyCode::Char('?') if !ctrl && !alt && !burst && self.chat.input.is_empty() => {
                self.mode = Mode::Help { scroll: 0 }
            }
            KeyCode::Up => {
                if !self.chat.input.up() {
                    self.chat.transcript.scroll_by(-1, w.max(1), h.max(1));
                }
            }
            KeyCode::Down => {
                if !self.chat.input.down() {
                    self.chat.transcript.scroll_by(1, w.max(1), h.max(1));
                }
            }
            KeyCode::PageUp => self.chat.transcript.scroll_by(-page, w.max(1), h.max(1)),
            KeyCode::PageDown => self.chat.transcript.scroll_by(page, w.max(1), h.max(1)),
            KeyCode::Home if self.chat.input.is_empty() => self.chat.transcript.to_top(w.max(1)),
            KeyCode::End if self.chat.input.is_empty() => self.chat.transcript.follow(),
            KeyCode::Home => self.chat.input.home(),
            KeyCode::End => self.chat.input.end(),
            KeyCode::Left => self.chat.input.left(),
            KeyCode::Right => self.chat.input.right(),
            KeyCode::Backspace => {
                self.chat.input.backspace();
                typed(self);
            }
            KeyCode::Delete => {
                self.chat.input.delete();
                typed(self);
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                let dropped = self.chat.input.insert(&c.to_string());
                if dropped > 0 {
                    self.say("the draft is full");
                }
                typed(self);
            }
            _ => {}
        }
        Command::None
    }

    /// A paste into the chat: its text, line breaks kept, bounded.
    pub(crate) fn chat_paste(&mut self, text: &str, now: Instant) {
        let dropped = self.chat.input.paste(text);
        self.asks.typed_at = Some(now);
        self.asks.last_press = Some(now);
        if dropped > 0 {
            self.say(format!("the paste did not fit: {dropped} bytes dropped"));
        }
    }

    fn chat_act_running(&self) -> bool {
        self.running && self.run.as_ref().is_some_and(|r| r.pending.chat.is_some())
    }

    /// Stop the chat's turn: every permission of it ends (§3.5).
    pub(crate) fn chat_stop(&mut self) {
        // The immediate stop ends the plan run too.
        if self.chat.turn && !self.chat.stopping() {
            self.plan_run_stop(Stop::ChatStopped);
        }
        if self.chat.stop() {
            self.asks.end_permits(self.chat.gen, "you stopped the chat");
        }
    }

    /// `Ctrl-N` or `[New]`: New chat, asked when a conversation exists.
    pub(crate) fn chat_ask_new(&mut self) {
        if self.chat.has_conversation() {
            self.open_dialog(Purpose::NewChat);
        } else {
            self.say("no conversation yet — type a message to start one");
        }
    }

    /// New chat (confirmed): the old one ends; its requests and
    /// permissions with it.
    pub(super) fn chat_new_chat(&mut self) {
        // The pause the old chat was answering is over for the status row.
        self.chat_pause_over();
        let now = self.now;
        if let Some(ChatEvent::Ended { gen }) = self.chat.new_chat(now) {
            self.chat_gen_ended(gen, now);
        }
    }

    /// Send the draft, with the context block first (and any outcome this
    /// chat was not told).
    pub(crate) fn chat_send(&mut self, now: Instant) {
        // Before the chat starts — and while a problem stands — the
        // connection is checked (§1.6): the draft stays.
        if (!self.chat.alive() || self.chat.problem.is_some()) && !self.chat_connected() {
            return;
        }
        if let Err(why) = &self.chat.bins {
            let why = why.clone();
            self.say(why);
            return;
        }
        // The end-to-end tests' panic (debug builds only, armed by the
        // environment): a message sent while a chat runs panics the loop, so
        // the panic hook must end the chat's group.
        #[cfg(debug_assertions)]
        if self.chat.alive()
            && std::env::var_os("HARNESS_TUI_TEST_PANIC").is_some_and(|v| v == "chat-send")
        {
            panic!("the test trigger: a panic while sending a chat message");
        }
        // A message of the person's is not the run's: the plan run stops.
        self.plan_run_stop(Stop::YouWrote);
        let text = self.chat.input.take();
        let context = self.context_block();
        match self.chat.send(&text, Some(&context), now) {
            Ok(()) => {
                self.chat_told_with_message();
                self.asks.typed_at = None;
            }
            Err(why) => {
                self.chat.input.insert(&text);
                self.say(why);
            }
        }
    }

    /// A message went to the chat, and with it the outcomes it was not told
    /// ([`App::context_block`]): the time of a question among them begins.
    pub(super) fn chat_told_with_message(&mut self) {
        let gen = self.chat.gen;
        let before = self.asks.unsent.len();
        self.asks.unsent.retain(|(g, _)| *g != gen);
        // One still owed goes by itself.
        if self.asks.unsent.len() < before && self.asks.outcome.is_empty() {
            self.chat_told_now();
        }
    }

    /// The context block (§5.3): what is selected, harness-shaped only, and
    /// the outcomes this chat was not told.
    pub fn context_block(&self) -> String {
        // While the project cannot be read, no state is given: the one kept
        // is of the read before.
        let mut out = match self.unread_line() {
            None => format!("[cockpit context] About: {}.", self.about()),
            Some(why) => format!(
                "[cockpit context] About: {}. The project cannot be read now ({}), so no state \
                 is given.",
                self.about_in(false),
                harness_core::text::safe_line(&why).trim_end_matches('.')
            ),
        };
        for (gen, text) in &self.asks.unsent {
            if *gen == self.chat.gen && self.chat.alive() {
                out.push_str(&format!(
                    "\n[cockpit context] While you were stopped, an act you asked for ran: {text}"
                ));
            }
        }
        out
    }

    /// The selection in words, harness-shaped only: its kind, a unit or
    /// attempt id of their grammar, a repo path of `[A-Za-z0-9._/-]` (1–200
    /// characters) or none, and the state word.
    pub fn about(&self) -> String {
        self.about_in(true)
    }

    /// [`App::about`], a piece's state and a try's outcome only with `states`.
    fn about_in(&self, states: bool) -> String {
        let path = |p: &str| {
            let ok = (1..=200).contains(&p.len())
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b));
            if ok {
                p.to_string()
            } else {
                "a file whose name is not shown".to_string()
            }
        };
        let unit_word = |id: &str| -> String {
            match self.snapshot.units.iter().position(|u| u.unit.id == id) {
                Some(i) if harness_core::plan::is_clean_segment(id) => {
                    let state =
                        (self.files.units.get(i).filter(|_| states)).map(|x| x.state.word());
                    match state {
                        Some(s) => format!("the piece {id} ({s})"),
                        None => format!("the piece {id}"),
                    }
                }
                _ => "a piece whose id is not shown".into(),
            }
        };
        match &self.selection {
            Selection::Project => "the project".into(),
            Selection::Dir(p) => format!("the directory {}", path(p)),
            Selection::File(p) => format!("the C file {}", path(p)),
            Selection::Function(p, _) => format!("a function in {}", path(p)),
            Selection::Units => "the list of pieces".into(),
            Selection::Features => "the list of the person's features".into(),
            // Ids only: a feature's name is the person's text, never the
            // chat's (docs/FEATURES-DESIGN.md §2.3).
            Selection::Feature(id) if harness_core::features::is_id(id) => {
                format!("the feature {id}")
            }
            Selection::Feature(_) => "a feature".into(),
            Selection::Speed => "the speed of the C against the Rust".into(),
            Selection::Inputs => {
                "the whole program, as C and with its Rust pieces, run on many real files".into()
            }
            Selection::RustProgram => {
                "the finished Rust program, written to a folder of its own".into()
            }
            Selection::ProjectHome => "the row back to the project view".into(),
            // Ids only, shape-checked: the map lives in the download.
            Selection::Program(id) | Selection::Tool(id)
                if harness_core::config::is_tool_id(id) =>
            {
                format!("the program {id} on the project view (the project map)")
            }
            Selection::MapProject | Selection::Program(_) | Selection::Tool(_) => {
                "the project view (the project map)".into()
            }
            // No path: it is the download's text.
            Selection::NotCompiled(_) => {
                "a program file that did not compile, on the project view (the project map)".into()
            }
            Selection::ProjectGroup(g) => format!(
                "the project's {} on the project view (the project map)",
                g.plural()
            ),
            Selection::Unit(id) => unit_word(id),
            Selection::Crate(id) => format!("the crate of {}", unit_word(id)),
            Selection::Attempt(u, a) => {
                let outcome = self
                    .snapshot
                    .unit(u)
                    .and_then(|x| x.attempt(a))
                    .map(|x| x.record.outcome.clone())
                    .filter(|o| states && fence::OUTCOMES.contains(&o.as_str()));
                let id = if fence::is_attempt_id(a) {
                    a.clone()
                } else {
                    "a try".into()
                };
                match outcome {
                    Some(o) => format!("the try {id} ({o}) of {}", unit_word(u)),
                    None => format!("the try {id} of {}", unit_word(u)),
                }
            }
        }
    }

    /// The menu's "Migrate — ask in chat": the request typed into the input
    /// (never over a draft), the chat focused.
    pub(super) fn chat_migrate_item(&mut self) {
        if !self.chat.input.is_empty() {
            self.say("the chat has a draft — send or clear it first");
            self.move_focus(Focus::Chat);
            return;
        }
        let text = match &self.selection {
            Selection::Unit(id) => format!("Migrate {id}"),
            _ => match self.model_step_unit(false) {
                Some(id) => format!("Migrate {id}"),
                None => "Migrate the next piece with no Rust yet".to_string(),
            },
        };
        self.chat.input.insert(&text);
        self.move_focus(Focus::Chat);
    }

    /// The menu's "Make the test program — ask in chat": the request typed
    /// into the input, as Migrate's (§9.4).
    pub(super) fn chat_gen_driver_item(&mut self) {
        if !self.chat.input.is_empty() {
            self.say("the chat has a draft — send or clear it first");
            self.move_focus(Focus::Chat);
            return;
        }
        let text = match &self.selection {
            Selection::Unit(id) => format!("Make the test program for {id}"),
            _ => "Make the test program for the next piece".to_string(),
        };
        self.chat.input.insert(&text);
        self.move_focus(Focus::Chat);
    }

    /// A click on one of the chat's keys (§5.5).
    pub(super) fn press_chat(&mut self, k: &str, now: Instant) -> Command {
        match k {
            "review" => {
                self.move_focus(Focus::Chat);
                self.chat_review(now);
            }
            "decline" => self.chat_decline(now, false),
            "decline-draft" => self.chat_decline(now, true),
            "hold" => self.chat_hold(now),
            "stop" => self.chat_stop(),
            "new" => {
                self.move_focus(Focus::Chat);
                self.chat_ask_new();
            }
            "close" => {
                self.chat_column = false;
                if self.focus == Focus::Chat {
                    self.move_focus(Focus::View);
                }
            }
            "help" => self.mode = Mode::Help { scroll: 0 },
            "tab-view" => self.move_focus(Focus::View),
            "tab-chat" => {
                self.chat_column = true;
                self.move_focus(Focus::Chat);
            }
            _ => {}
        }
        Command::None
    }

    /// A click on a hint or activity entry while the chat has the focus:
    /// what its key does in the chat — never a letter typed into the input
    /// (§5.4: `[Details]` opens the details, `[Try again]` its dialog,
    /// `Ctrl-C` asks first).
    pub(super) fn press_chat_hint(&mut self, k: &str, now: Instant) -> Command {
        match k {
            "c" => {
                self.mode = Mode::Details {
                    scroll: usize::MAX / 2,
                };
                Command::None
            }
            "t" => match self.try_again.clone() {
                Some(p) if !self.running => self.try_it_again(p),
                _ => {
                    self.say("nothing to try again");
                    Command::None
                }
            },
            "x" | "Ctrl-X" => {
                if self.running {
                    self.open_dialog(Purpose::Cancel);
                }
                Command::None
            }
            // What the key does now, a quit asked (review USE-7).
            "Ctrl-C" => {
                if self.chat.turn && !self.chat.stopping() {
                    self.chat_stop();
                } else if !self.chat.input.is_empty() {
                    self.chat.input.take();
                    self.say("the draft is cleared");
                } else {
                    self.open_dialog(Purpose::Quit);
                }
                Command::None
            }
            "q" => {
                self.open_dialog(Purpose::Quit);
                Command::None
            }
            "F1" | "?" => {
                self.mode = Mode::Help { scroll: 0 };
                Command::None
            }
            "Ctrl-N" => {
                self.chat_ask_new();
                Command::None
            }
            "Ctrl-L" => {
                self.open_log();
                Command::None
            }
            "Enter" => self.chat_key(KeyEvent::from(KeyCode::Enter), now),
            "Esc" => self.chat_key(KeyEvent::from(KeyCode::Esc), now),
            "Tab" => self.chat_key(KeyEvent::from(KeyCode::Tab), now),
            "Ctrl-J" => {
                self.chat.input.insert("\n");
                self.asks.typed_at = Some(now);
                Command::None
            }
            _ => Command::None,
        }
    }
}

/// The input a request's act was built from (Review rebuilds it fresh).
pub(super) fn request_input(p: &Pending) -> Value {
    let mut v = json!({"unit": p.unit.clone().unwrap_or_default()});
    match p.act {
        Act::Modify => {
            v["from"] = json!(p.attempt.clone().unwrap_or_default());
            v["steer"] = json!(p.note.clone().unwrap_or_default());
        }
        Act::Retry => v["attempt"] = json!(p.attempt.clone().unwrap_or_default()),
        Act::MakeFaster => {
            v["speed"] = json!(true);
            v["from"] = json!(p.attempt.clone().unwrap_or_default());
        }
        Act::Revise => {
            v["worth_knowing"] = json!(true);
            v["from"] = json!(p.attempt.clone().unwrap_or_default());
        }
        _ => {}
    }
    v
}

/// The chat's shape of a Modify argv: `--model=` the chat's when the
/// provider is `external` (it answers), and the label.
fn chat_shape(argv: &mut Vec<OsString>, model: &str, external: bool) {
    if external {
        for a in argv.iter_mut() {
            if a.to_string_lossy().starts_with("--model=") {
                *a = os(format!("--model={model}"));
            }
        }
    }
    let at = argv
        .iter()
        .position(|a| a == "--allow-unsandboxed")
        .unwrap_or(argv.len());
    argv.insert(at, os("--requester=chat"));
}

/// Whether `r` is a first translation the chat asked `provider` and `model`
/// for whose answer, handed off, was cut short.
fn cut_short_in_chat(r: &AttemptRecord, provider: &str, model: &str) -> bool {
    r.outcome == "truncated"
        && r.requester.is_some()
        && r.seeded_from.is_none()
        && (r.provider.as_str(), r.model.as_str()) == (provider, model)
        && !harness_core::config::harness_calls_the_model(&r.provider_kind)
}

/// Piece `u` waits only on tries the chat asked for, all at its test program
/// (`driver`) or all at its Rust: the chat's same ask again resumes such a
/// try (its id comes from its inputs) and poses its request again — the way
/// "no key held" names, and how a plan run's piece goes on in a new chat
/// after the usage limit's pause. A try asked for by hand waits for the
/// person's answer instead.
fn waits_on_chat_tries(u: &crate::model::UnitView, driver: bool) -> bool {
    u.held_up_by().next().is_some()
        && u.held_up_by().all(|w| {
            w.is_driver() == driver
                && w.record.requester.as_deref() == Some(harness_core::attempts::REQUESTER_CHAT)
        })
}

/// "No key held" (§3.4): the act that resumes the attempt and re-poses its
/// request, from its record.
fn no_key_held(r: &AttemptRecord) -> String {
    let sample = harness_core::attempts::sample_base(&r.id) != r.id;
    let act = match (&r.seeded_from, &r.steer_note) {
        _ if sample => format!("ask for Retry of {}", r.id),
        // A speed try: asked the same way (speed: true), its stored note
        // is reused.
        (Some(_), Some(_)) if harness_core::attempts::speed_note_by(r) => {
            format!("ask again to make {} faster (speed: true)", r.unit)
        }
        (Some(seed), Some(note)) => format!(
            "ask for Modify from {seed} with its recorded note {}",
            json!(fence::untrusted("note", note, fence::STEER_NOTE_CAP))
        ),
        _ if harness_core::attempts::is_driver_attempt(&r.id) => {
            format!("ask for Make the test program of {} again", r.unit)
        }
        _ => format!("ask for Migrate of {} again", r.unit),
    };
    format!(
        "no answer is expected here for try {}: the cockpit holds no request key for it in \
         this chat — {act}; it resumes the try and poses the request again",
        r.id
    )
}

/// The closed outcome word of a run (§3.3).
/// How a chat act ended, in the words the log's plain view gives the
/// outcome the cockpit sent the chat: waiting for its answer, green, red
/// with the first failed check's name, an error in its own first words.
/// The untrusted parts are made one safe line and kept short (the view's
/// display filter renders them again).
fn told_words(o: &Owed) -> String {
    let short = |t: &str| {
        let first = harness_core::text::safe_line(t.lines().next().unwrap_or(""));
        let mut cut: String = first.chars().take(80).collect();
        if cut.len() < first.len() {
            cut.push('…');
        }
        cut
    };
    let c = &o.collect;
    match outcome_word(o) {
        "awaiting" => "waiting for its answer".to_string(),
        "green" => "green".to_string(),
        "red" => match c.failed.first() {
            Some(check) => format!("red — {}", short(check)),
            None => "red".to_string(),
        },
        "interrupted" => "stopped".to_string(),
        "done" => "done".to_string(),
        word => match &c.error {
            Some((_, message)) => format!("{word} — {}", short(message)),
            None => match o.exit {
                Some(code) => format!("{word} (exit {code})"),
                None => word.to_string(),
            },
        },
    }
}

/// The error message an act ended with, made one safe short line, when it
/// carried one (the plan run's reason for a piece not moved).
fn told_message(o: &Owed) -> Option<String> {
    let (_, message) = o.collect.error.as_ref()?;
    let first = harness_core::text::safe_line(message.lines().next().unwrap_or(""));
    let first = first.trim();
    if first.is_empty() {
        return None;
    }
    let mut cut: String = first.chars().take(120).collect();
    if cut.len() < first.len() {
        cut.push('…');
    }
    Some(cut)
}

fn outcome_word(o: &Owed) -> &'static str {
    let c = &o.collect;
    if o.signal.is_some()
        || c.error
            .as_ref()
            .is_some_and(|(k, _)| k == harness_core::error::ERROR_KIND_INTERRUPTED)
    {
        return "interrupted";
    }
    if c.awaiting.is_some() {
        return "awaiting";
    }
    match c.outcome.as_deref() {
        Some("green") => return "green",
        Some("red") => return "red",
        _ => {}
    }
    match (o.exit, &c.error) {
        (Some(0), _) => "done",
        (Some(1), Some(_)) => "refused",
        _ => "failed",
    }
}

/// ", 6 of 7 checks passed, 1 not run (whole-program: …)" for an act's
/// outcome line: a check that did not run is never counted as passed (the
/// CLI's rule, [`crate::narrate::not_run_why`]). Empty with no checks.
fn checks_count_words(c: &Collected) -> String {
    if c.checks == 0 {
        return String::new();
    }
    let skipped = crate::narrate::not_run_words(&c.not_run);
    format!(
        ", {} of {} checks passed{}",
        c.checks - c.failed.len() - c.not_run.len(),
        c.checks,
        if skipped.is_empty() {
            skipped
        } else {
            format!(", {skipped}")
        }
    )
}

/// The message the chat reads as the act's result (§3.3): who ran it, then
/// the outcome, every ledger- or CLI-derived string fenced, filled item by
/// item to at most [`MAX_OUTCOME_BYTES`] (whole items dropped, `omitted`
/// naming them) — and its transcript line.
fn outcome_message(o: &Owed, failed_read: Option<&str>) -> (String, String, T) {
    let who = if o.tag.permitted {
        "Continued by the cockpit under the permission the person gave when they ran the \
         migration"
    } else {
        "Ran by the cockpit after the person confirmed it"
    };
    let word = outcome_word(o);
    let c = &o.collect;
    let act = match o.tag.tool.as_str() {
        "harness_migrate" => "migrate",
        "harness_gen_driver" => "gen-driver",
        "harness_steer" => "steer",
        "harness_retry" => "retry",
        _ => "continue",
    };
    let mut body = json!({
        "act": act,
        "outcome": word,
        "exit": o.exit,
        "attempt": c.attempt.as_deref().map_or(Value::Null, fence::attempt),
        "awaiting": c.awaiting.as_ref().map_or(Value::Null, |(a, k)| json!({
            "attempt": a.as_deref().map_or(Value::Null, fence::attempt),
            "request_key": k,
        })),
        "answer_filed": o.response.as_ref().map(|r| response_present(r)),
        "failed_checks": [],
        "messages": [],
        "omitted": Value::Null,
    });
    if let Some(sig) = &o.signal {
        body["signal"] = json!(sig);
    }
    if let Some((kind, message)) = &c.error {
        body["error"] = json!({
            "kind": fence::closed("error kind", kind, fence::ERROR_KINDS),
            "message": fence::untrusted("message", message, fence::MESSAGE_CAP),
        });
    }
    if let Some(e) = failed_read {
        body["read"] = fence::untrusted(
            "cockpit-reason",
            &format!("the ledger could not be re-read: {e}"),
            fence::MESSAGE_CAP,
        );
    }
    if word == "awaiting" {
        body["next"] = json!(
            "read the request whole with harness_request, then answer it with harness_answer \
             (a long answer in parts: `more: true` and `part` from 1 on each part, each at most \
             about 30 KiB, then the last part without `more`)"
        );
    }
    let mut omitted = BTreeMap::new();
    let size = |v: &Value| v.to_string().len() + who.len() + 2;
    for (key, items) in [
        ("failed_checks", c.failed.clone()),
        ("messages", c.messages.clone()),
    ] {
        for (i, text) in items.iter().enumerate() {
            let item = fence::untrusted(
                if key == "messages" {
                    "message"
                } else {
                    "check"
                },
                text,
                fence::MESSAGE_CAP,
            );
            let mut next = body.clone();
            if let Some(list) = next[key].as_array_mut() {
                list.push(item);
            }
            if size(&next) + 64 > MAX_OUTCOME_BYTES {
                omitted.insert(key, items.len() - i);
                break;
            }
            body = next;
        }
    }
    if !omitted.is_empty() {
        body["omitted"] = json!(omitted);
    }
    let text = format!("{who}: {}", fence::ordered_text(&body));
    let checks = checks_count_words(c);
    // Make the test program says what it made, or what failed, in words
    // (§9.4) — a resumed driver attempt too.
    let driver = o.tag.tool == "harness_gen_driver"
        || o.tag
            .attempt
            .as_deref()
            .is_some_and(harness_core::attempts::is_driver_attempt);
    let unit = o.unit.as_deref().unwrap_or("the piece");
    let failed_words = || {
        c.messages
            .iter()
            .rev()
            .find_map(|m| m.strip_prefix("gen-driver: the test program did not pass: "))
            .map(|f| format!(" — it did not pass: {f}"))
            .unwrap_or_default()
    };
    let (line, tone) = match word {
        "green" | "done" if driver => (
            format!("✓ {unit}'s test program is ready — next, its Rust"),
            T::Good,
        ),
        "red" if driver => (
            format!(
                "✗ {unit}'s test program did not pass the judge's checks{} — ask the chat to \
                 make it again",
                failed_words()
            ),
            T::Bad,
        ),
        "green" => (format!("✓ {} — GREEN{checks}", o.label), T::Good),
        "red" => (format!("✗ {} — RED{checks}", o.label), T::Bad),
        "awaiting" => (
            format!(
                "running — the chat answers turn {}",
                c.turn.map_or("?".into(), |t| t.to_string())
            ),
            T::Warn,
        ),
        "refused" => (
            format!(
                "refused: {}",
                c.error.as_ref().map_or("", |(_, m)| m.as_str())
            ),
            T::Bad,
        ),
        "interrupted" => (format!("{} — stopped", o.label), T::Bad),
        "done" => (format!("✓ {} — done", o.label), T::Good),
        _ => (
            format!(
                "✗ {} — failed (exit {})",
                o.label,
                o.exit.map_or("?".into(), |e| e.to_string())
            ),
            T::Bad,
        ),
    };
    (text, line, tone)
}

#[cfg(test)]
pub(crate) mod tests;
