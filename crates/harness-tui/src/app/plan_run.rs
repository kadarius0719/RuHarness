//! Run the plan (docs/RUN-THE-PLAN-DESIGN.md, task 1 "the loop"): every
//! piece with no Rust yet, in the plan's order, through the chat — one
//! message per piece, the act the run expects confirmed by the run itself
//! through the same gates as the person's Run, the result read from the
//! ledger once the chat's turn has ended and everything has settled.
//!
//! The loop is the cockpit's, never the model's: the model neither picks
//! the order nor confirms anything. Anything the run does not do it
//! declines itself, telling the chat so. A green piece is accepted by the
//! run itself when the person chose it in the dialog (task 2: the same
//! `promote` and the same gates as the person's Accept, minus the dialog),
//! else left for the person to accept. One piece's trouble never ends the
//! run (the design's "Going on", 2026-12-09): a piece that does not go
//! green — a command of it failed, a gate refused a request for it, the
//! chat's reply ended in an error, its Accept did not hold — is *not
//! moved*, its reason kept in one plain sentence, and the run goes on; it
//! stops for the person, for what the run itself cannot go past, and after
//! three pieces in a row not moved. A run that chose Accept ends with the
//! one Re-check of the pieces not yet checked on the program as it now
//! stands, when the cockpit says some need it; when it accepted a piece
//! itself and the program is then finished, it checks the program on real
//! inputs and writes it to the folder its dialog named (`finish`).
//!
//! Every piece gets a fresh chat (step (b) of "Going on"): whatever state
//! the last piece left the chat in — mid-turn, a try unanswered, silent,
//! ended by itself — the next piece starts clean, the old chat ended as
//! the person's New chat ends it. A chat silent for [`SILENCE`], or a piece
//! past [`PIECE_LIMIT`], is stopped by the run; that piece is not moved,
//! and the run goes on. Each piece's chat time and usage are kept
//! ([`Spent`]) and said in the diary, the end line and its card.

use super::asks::{refused, request_input, Request};
use super::*;
use crate::chat::transcript::Tone as T;
use crate::chat::{runtime as chat_runtime, Event as ChatEvent, Problem, Trouble, LIMIT_REACHED};
use harness_core::not_judged::KeptFor;

/// What the person's own acts say while a run is on (greyed and refused).
pub const PLAN_RUNNING: &str = "the plan is running — Esc stops it after this step";

/// The same once Esc was pressed, with a step in hand.
pub const PLAN_ENDS: &str = "the plan run is stopping after this step";

/// The same from the usage limit until the run goes on
/// ([`App::plan_run_at_limit`]): Esc ends it at once.
pub const PLAN_PAUSED: &str = "the plan run is paused at your usage limit — Esc ends it";

/// The same while the run waits for a project that cannot be read
/// ([`App::run_stands`]): no step is in hand, so Esc stops it at once.
pub const PLAN_WAITS: &str = "the plan run waits until the project can be read — Esc stops it";

/// The same once Esc was pressed and a read is still on its way
/// ([`App::run_stops`]). That read ends the run when it fails; when it is good
/// the run stops as at other times, after the step in hand.
pub const PLAN_STOPS: &str = "the plan run is stopping — a read of the project has to end first";

/// What Esc says with a step in hand; pressed again, with the chat's Stop beside
/// it while there is a reply to stop.
pub(super) const STOPS_AFTER: &str = "the plan run stops after this step";
pub(super) const STOPS_AFTER_OR_THE_CHAT: &str =
    "the plan run stops after this step — [Stop] in the chat (or Ctrl-C there) stops the chat now";

/// What is added of a command that ended with neither its yes nor its no
/// while the project could not be read (usually because of that).
pub(super) const ENDED_UNREAD: &str = "the project could not be read when it ended";

/// The chat's silence the run does not wait past: no output for this long
/// while it owes some. The run stops that chat; its piece is not moved.
pub const SILENCE: Duration = Duration::from_secs(15 * 60);

/// The time a piece is given, from its message: an hour. A 1,600-line file
/// with three repairs can honestly take forty minutes; the limit is for a
/// runaway, not a pace. Checked only while no command runs and no Accept
/// is in hand (a judge's run or an Accept is never cut short): then the run
/// stops that piece's chat, and the piece is not moved.
pub const PIECE_LIMIT: Duration = Duration::from_secs(60 * 60);

/// The exit status of a check that ended red: its no.
pub(super) const RED: i32 = harness_core::error::EXIT_RED as i32;

/// How near the usage limit's reset must be for a run to wait for it: five
/// and a half hours. The Claude subscription's short window is five hours,
/// so its reset is always this near; a weekly limit can be days away, and a
/// terminal is not left waiting for days — the run ends then, saying when
/// the limit resets and how to start a new run.
pub const PAUSE_NEAR: Duration = Duration::from_secs(5 * 3600 + 30 * 60);

/// How long after the usage limit's reset a paused run goes on: a minute,
/// so its first message does not meet a limit that has not quite reset.
pub const AFTER_RESET: Duration = Duration::from_secs(60);

/// A run waiting for the usage limit's reset (the design's step (d)): no
/// message is sent, its chat is ended, and the piece in hand is tried again
/// first when it goes on.
#[derive(Debug, Clone)]
struct Pause {
    /// When the run goes on: the reset and [`AFTER_RESET`].
    until: Instant,
    /// The same moment on the wall clock. A computer that slept through
    /// part of the wait wakes with `until` still far off (the monotonic
    /// clock stood still while it slept): the run goes on at whichever of
    /// the two comes first.
    until_wall: std::time::SystemTime,
    /// That time on the person's clock, `13:00`, when the local zone is
    /// known; else the status line counts down ([`Pause::left`]).
    at: Option<String>,
    /// The time left, in words (`4 h 57 min`), kept current by the run's
    /// step: the status line changes once a minute, so the screen is drawn
    /// once a minute while the run waits.
    left: String,
}

impl Pause {
    /// When the run goes on, in words: `at 13:00`, or `in 4 h 57 min`.
    fn goes_on(&self) -> String {
        match &self.at {
            Some(at) => format!("at {at}"),
            None => format!("in {}", self.left),
        }
    }

    /// Its time has come, by either clock.
    fn over(&self, now: Instant, wall: std::time::SystemTime) -> bool {
        now >= self.until || wall >= self.until_wall
    }

    /// Keep the time left current: by whichever clock says less (the wall
    /// clock after a sleep).
    fn count_down(&mut self, now: Instant, wall: std::time::SystemTime) {
        let by_wall = self.until_wall.duration_since(wall).unwrap_or_default();
        let left = self.until.saturating_duration_since(now).min(by_wall);
        self.left = left_words(now + left, now);
    }
}

/// The time left until `until` at `now`, in words, rounded up to the minute.
fn left_words(until: Instant, now: Instant) -> String {
    let secs = until.saturating_duration_since(now).as_secs() as i64;
    crate::chat::resets_words((secs + 59) / 60)
}

/// What one piece took: the chat's time and usage while the piece was the
/// run's current one — every turn of that piece's chat, summed from the
/// chat's turn ends, plus the time so far of a turn the run itself cut
/// short (a silent chat, the time limit), whose usage the chat never said.
/// The run keeps one per piece it sent a message for
/// ([`PlanRun::spent`]); the report (the design's step (c)) reads them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spent {
    /// Seconds of the chat's turns.
    pub secs: f64,
    /// Dollars of usage, as the chat reported them; `None` when no turn
    /// said a figure.
    pub usd: Option<f64>,
}

impl Spent {
    /// Add one turn's time and usage.
    fn add(&mut self, secs: f64, usd: Option<f64>) {
        self.secs += secs.max(0.0);
        if let Some(d) = usd {
            self.usd = Some(self.usd.unwrap_or(0.0) + d);
        }
    }

    /// Nothing known: no time, no usage.
    pub(crate) fn is_empty(&self) -> bool {
        self.secs < 0.5 && self.usd.is_none()
    }
}

/// Money in words: `$1.45`.
fn dollars(usd: f64) -> String {
    format!("${usd:.2}")
}

/// A piece's time and usage as the tail of a line, ` (1 min 54 s, $1.45)`
/// (the time alone when no usage figure came); empty when nothing is
/// known.
pub fn spent_tail(s: &Spent) -> String {
    if s.is_empty() {
        return String::new();
    }
    let time = crate::narrate::elapsed_words(Duration::from_secs(s.secs.round() as u64));
    match s.usd {
        Some(d) => format!(" ({time}, {})", dollars(d)),
        None => format!(" ({time})"),
    }
}

/// A run's total time in words, in minutes: `45 s`, `16 min`, `3 h 20 min`.
fn run_time_words(secs: f64) -> String {
    let s = secs.round() as u64;
    match s {
        0..=59 => format!("{s} s"),
        60..=3599 => format!("{} min", s / 60),
        _ if s % 3600 < 60 => format!("{} h", s / 3600),
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// The run's totals over its pieces.
pub fn total_spent(spent: &[(String, Spent)]) -> Spent {
    let mut t = Spent::default();
    for (_, s) in spent {
        t.add(s.secs, s.usd);
    }
    t
}

/// The run's totals as a clause, `16 min, $11.23`; `None` when nothing is
/// known.
pub(crate) fn totals_words(spent: &[(String, Spent)]) -> Option<String> {
    let t = total_spent(spent);
    if t.is_empty() {
        return None;
    }
    let time = run_time_words(t.secs);
    Some(match t.usd {
        Some(d) => format!("{time}, {}", dollars(d)),
        None => time,
    })
}

/// The tool row's Next line for `n` pieces.
pub fn next_words(n: usize) -> String {
    if n == 1 {
        "Run the plan — 1 piece, one after another".into()
    } else {
        format!("Run the plan — {n} pieces, one after another")
    }
}

/// The tool row's menu item.
pub const ITEM: &str = "Run the plan — every piece, one after another";

/// The dialog's title.
pub const TITLE: &str = "Run the plan?";

/// What the run does with a piece that goes green: the person's choice in
/// the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunChoice {
    /// Each green piece is accepted by the run at once, through Accept's
    /// own gates (`y`, the recommended one).
    Accept,
    /// Each green piece waits for the person's Accept (`l`).
    LeaveAccepting,
}

/// What the run tells the chat of an ask it declines.
pub const DECLINED_BY_RUN: &str = "declined by the cockpit's plan run, which only makes a piece's \
                                   test program and its Rust";

/// Why a piece is not moved when a message the cockpit did not send
/// reached its chat before this run made it green.
pub const FOREIGN_REASON: &str =
    "a message the cockpit did not send reached its chat — the run stopped that chat";

/// The same trouble, as the diary says it of a piece accepted all the same.
const FOREIGN_TROUBLE: &str = "a message the cockpit did not send reached it";

/// Why a piece is not moved when its chat ended its reply with a try still
/// waiting for its answer (with the chat's words after it when it said
/// any: ` — it said: “…”`).
pub const UNANSWERED_REASON: &str = "the chat ended its reply before answering — its try is \
                                     unfinished (its card offers to drop it and ask again)";

/// Why a piece is not moved whose Rust the judge could say nothing of.
pub const KEPT_REASON: &str = "its Rust is kept: the judge could say nothing of it yet (press i \
                               on it: its card says what stands in the way)";

/// The part of [`UNANSWERED_REASON`] that speaks of the unfinished try, in
/// today's words and in the words a report was stored with before
/// 2026-12-11: a piece's card leaves it out once the piece has no
/// unfinished try (it was dropped, or answered), since it is no longer true
/// and its way out no longer applies.
const UNFINISHED_TRY_PARTS: [&str; 2] = [
    " — its try is unfinished (its card offers to drop it and ask again)",
    " — its try is unfinished (open the piece to answer it or drop the try)",
];

/// `why` without the part that speaks of an unfinished try
/// ([`UNFINISHED_TRY_PARTS`]); any other reason as it is.
fn without_unfinished_try(why: &str) -> String {
    UNFINISHED_TRY_PARTS
        .iter()
        .fold(why.to_string(), |text, part| text.replace(part, ""))
}

/// Why a piece is not moved when its chat asked for nothing (with the
/// chat's words after it when it said any).
pub const NOTHING_ASKED_REASON: &str =
    "the chat ended its reply without asking for its test program or its Rust";

/// Why a piece is not moved when the model answered that no test program
/// can check it (with its own words after it when they are known).
pub const NO_TEST_REASON: &str = "the model answered that no test program can check it";

/// Why a piece is not moved when the newest Rust try the run made ended
/// blocked: the model answered it cannot translate the piece (with its own
/// words after it when they are known).
pub const CANNOT_TRANSLATE_REASON: &str = "the model answered that it cannot translate it";

/// The most characters of the chat's last words the diary keeps.
pub const LAST_WORDS_MAX: usize = 600;

/// The most characters of the chat's words a reason quotes.
pub const QUOTE_MAX: usize = 120;

/// How far back from a quote's cut a word boundary is looked for.
const QUOTE_WORD_BACK: usize = 30;

/// The model's words made plain for one line: every run of whitespace
/// (newlines included) one space, then the display filter (no control or
/// reordering character is left).
pub(crate) fn plain_words(raw: &str) -> String {
    let joined = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::display::line(&joined).trim().to_string()
}

/// `words` cut to at most `max` characters (the `…` included) on a
/// character boundary, `…` when cut.
pub(crate) fn cut_words(words: &str, max: usize) -> String {
    if words.chars().count() <= max {
        return words.to_string();
    }
    let kept: String = words.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// `words` as a reason quotes them: at most [`QUOTE_MAX`] characters (the
/// `…` included), cut after the last whole word when one ends within the
/// last [`QUOTE_WORD_BACK`] characters, else on a character boundary.
pub(crate) fn quoted(words: &str) -> String {
    if words.chars().count() <= QUOTE_MAX {
        return words.to_string();
    }
    let kept: Vec<char> = words.chars().take(QUOTE_MAX - 1).collect();
    // The cut falls between two words when the next character is a space.
    let next_is_space = words.chars().nth(QUOTE_MAX - 1) == Some(' ');
    let end = if next_is_space {
        kept.len()
    } else {
        kept.iter()
            .rposition(|c| *c == ' ')
            .filter(|&at| at > 0 && kept.len() - at <= QUOTE_WORD_BACK)
            .unwrap_or(kept.len())
    };
    let kept: String = kept[..end].iter().collect();
    format!("{}…", kept.trim_end())
}

/// ` — it said: “…”` quoting the model's `words` ([`plain_words`], then
/// [`quoted`]); empty when they are unknown or nothing is left of them.
fn it_said(words: Option<&str>) -> String {
    words
        .map(plain_words)
        .filter(|w| !w.is_empty())
        .map_or_else(String::new, |w| format!(" — it said: “{}”", quoted(&w)))
}

/// What a try the run made for `step` (`its Rust`, `its test program`)
/// says, by the `outcome` its record holds, when that says more than the
/// command's bare exit. `None` for green and for an outcome not known.
fn outcome_reason(step: &str, outcome: &str) -> Option<String> {
    Some(match outcome {
        "red" => format!("{step} did not pass the checks"),
        "blocked" => format!("{step} was not made: the model answered that it cannot make it"),
        "truncated" => {
            format!("{step} was not made: {CUT_SHORT_WORDS} — the piece's card says what to do")
        }
        "format" => {
            format!("{step} was not made: the model's answers were not in the form asked for")
        }
        "in-progress" => format!("{step} was not made: its try stopped before it finished"),
        _ => return None,
    })
}

/// Why a run stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The chat asked for something the run could not decline for it (its
    /// words): an ask before the run's message, or from another chat.
    Asked(String),
    /// A gate refused what the chat asked for, outside a piece's step
    /// (why).
    Refused(String),
    /// The harness or the chat reported an error (in words).
    Error(String),
    /// The chat cannot be used at all (why): not installed, not signed in,
    /// the harness's tools not connected.
    Unavailable(String),
    /// The plan is stale (what changed).
    Stale(String),
    /// Three pieces in a row were not moved (the last three).
    ThreeInARow([String; 3]),
    /// Three pieces in a row have Rust the judge could say nothing of (the
    /// last three), each with what for: kept, and no fault of theirs.
    ThreeNotJudged([(String, KeptFor); 3]),
    /// The person's Esc, after the step in hand.
    Esc,
    /// The person stopped the chat ([Stop], Ctrl-C).
    ChatStopped,
    /// The person stopped the running command.
    Cancelled,
    /// The person sent the chat a message.
    YouWrote,
    /// The person started a new chat.
    NewChat,
    /// The person quit.
    Quit,
    /// The person left the tool's screen.
    LeftScreen,
    /// Claude Code's usage limit was reached and its reset is
    /// not near ([`PAUSE_NEAR`]): when it resets, in words (`2 days 3 h`),
    /// when the chat said.
    UsageLimit(Option<String>),
}

const AGAIN: &str = "Space on the tool row starts a new run over what is left";

/// The way out of [`Stop::ThreeNotJudged`], after its first part.
const AGAIN_WITHOUT: &str = "Space on the tool row starts a new run over what is left, without \
                             them: it goes on with the later pieces";

/// The way out of the usage limit, its reset said, and not said.
const AGAIN_THEN: &str = "Space on the tool row starts a new run then";
const AGAIN_WHEN: &str = "Space on the tool row starts a new run when it resets";

/// The way out once something else is put right first.
const AGAIN_NEW: &str = "Space on the tool row starts a new run";

/// The way out of a plan out of date.
const WHAT_FIRST: &str = "Space on the tool row shows what to do first";

/// Every ending of a run's end words that says what Space does, a longer
/// one before one that begins it.
const SPACE_ENDINGS: [&str; 8] = [
    AGAIN_WITHOUT,
    AGAIN,
    AGAIN_WHEN,
    AGAIN_THEN,
    AGAIN_NEW,
    WHAT_FIRST,
    finish::ANOTHER_FOLDER,
    recheck_run::THE_REST,
];

/// `words` of a run's end without the endings that say what Space does
/// ([`SPACE_ENDINGS`]), each with what joins it to the words before it, and
/// without the way to a write that was held back
/// ([`finish::WRITE_ALL_THE_SAME`]): while the project cannot be read Space reads
/// it again, and nothing else starts. Any other words are left
/// as they are.
pub(crate) fn without_space_endings(words: &str) -> String {
    let mut out = words.to_string();
    for ending in SPACE_ENDINGS {
        for lead in ["; then ", ", then ", " — ", "; "] {
            out = out.replace(&format!("{lead}{ending}"), "");
        }
    }
    without_the_write(&out)
}

/// `words` of a run's end without the way to a write that was held back
/// ([`finish::WRITE_ALL_THE_SAME`]): the write is not to be started now.
pub(crate) fn without_the_write(words: &str) -> String {
    words.replace(&format!(" {}", finish::WRITE_ALL_THE_SAME), "")
}

/// The way out of a chat that cannot be used, where the tool row is on screen.
const CHAT_WAY: &str = "check the chat's connection (the tool row's menu)";

/// `words` of a run that a chat which cannot be used stopped, over the start
/// screen: it has no tool row and no such item, so `way` says what it offers
/// instead. Any other words are left as they are.
pub(super) fn with_the_start_way(words: &str, way: &str) -> String {
    let Some((said, rest)) = words.split_once(&format!(" — {CHAT_WAY}")) else {
        return words.to_string();
    };
    let rest = rest
        .strip_prefix(&format!(", then {AGAIN_NEW}"))
        .unwrap_or(rest);
    let said = said
        .strip_suffix(&format!(" — {}", crate::chat::CHOOSE_CONNECTION))
        .unwrap_or(said);
    format!("{said} — {way}{rest}")
}

/// What three pieces in a row not moved may mean, until the check-up of
/// this computer says ([`super::checkup`]).
pub(crate) const SETUP_DOUBT: &str = "something may be wrong with the setup";

/// The way out of three in a row: each piece's card says why.
pub(crate) const OPEN_THEM: &str = "open them and read why";

/// The last three of `row`, when it has three.
fn last_three<T: Clone>(row: &[T]) -> Option<[T; 3]> {
    row.last_chunk().cloned()
}

/// What [`Stop::ThreeNotJudged`] says, and the way out: the machine is named
/// for the pieces of which a run did not end, the memory checker for the
/// others.
fn three_not_judged(three: &[(String, KeptFor); 3]) -> (String, String) {
    let checked = |theirs: &str, their: &str| {
        format!("the memory checker stops {theirs} before {their} Rust is part of them")
    };
    let slow = harness_core::not_judged::too_slow_words(three);
    let ended = slow.is_none();
    let others = KeptFor::TheMemoryChecker.named(three);
    let why = match (slow, others) {
        (Some(slow), Some(others)) => format!(
            "{slow}; {}",
            checked(&format!("the test programs of {others}"), "their")
        ),
        (Some(slow), None) => slow,
        (None, _) => checked("their test programs", "that"),
    };
    let (kept, first) = match ended {
        true => ("It is kept, and nothing is wrong with your set-up", ""),
        false => (
            "It is kept, and this is no verdict on it",
            "when the machine has little else to do, or that time is longer, ",
        ),
    };
    let ids: Vec<String> = three.iter().map(|(id, _)| id.clone()).collect();
    (
        format!(
            "the judge could say nothing of the Rust of three pieces in a row, {}: {why}. {kept}",
            harness_core::plan_run::named(&ids)
        ),
        format!(
            "{first}open one and press i: its card says what stands in the way and, once that is \
             gone, what judges it; {AGAIN_WITHOUT}"
        ),
    )
}

/// "up to 3 repairs", by the project's setting: one is "1 repair".
pub(super) fn up_to_repairs(n: u32) -> String {
    match n {
        0 => "no repairs".into(),
        1 => "up to 1 repair".into(),
        n => format!("up to {n} repairs"),
    }
}

/// The same setting for the Rust, named after the test program's repairs.
pub(super) fn and_for_rust(n: u32) -> String {
    match n {
        0 => "none".into(),
        n => n.to_string(),
    }
}

impl Stop {
    /// What happened, and the way out.
    fn words(&self) -> (String, String) {
        let again = || AGAIN.to_string();
        match self {
            Stop::Asked(w) => (
                format!("the chat asked for something the run did not expect ({w})"),
                format!("answer it on the chat's request line; then {AGAIN}"),
            ),
            Stop::Refused(why) => (format!("a request was refused: {why}"), again()),
            Stop::Error(why) => (
                format!("an error: {why}"),
                format!("read the log (L); then {AGAIN}"),
            ),
            Stop::Unavailable(why) => (
                format!("the chat cannot be used: {why}"),
                format!("{CHAT_WAY}, then {AGAIN_NEW}"),
            ),
            Stop::Stale(why) => (format!("the plan is out of date: {why}"), WHAT_FIRST.into()),
            Stop::ThreeInARow([a, b, c]) => (
                format!(
                    "three pieces in a row could not be moved, {a}, {b} and {c} — {SETUP_DOUBT}"
                ),
                format!("{OPEN_THEM}; then {AGAIN}"),
            ),
            Stop::ThreeNotJudged(three) => three_not_judged(three),
            Stop::Esc => ("you pressed Esc".into(), again()),
            Stop::ChatStopped => ("you stopped the chat".into(), again()),
            Stop::Cancelled => ("you stopped the running command".into(), again()),
            Stop::YouWrote => ("you sent the chat a message".into(), again()),
            Stop::NewChat => ("you started a new chat".into(), again()),
            Stop::Quit => ("you quit".into(), "start the cockpit again".into()),
            Stop::LeftScreen => (
                "you left the tool's screen".into(),
                format!("open the tool again, then {AGAIN_NEW}"),
            ),
            Stop::UsageLimit(Some(w)) => (
                format!("{LIMIT_REACHED} — it resets in {w}"),
                AGAIN_THEN.into(),
            ),
            Stop::UsageLimit(None) => (LIMIT_REACHED.into(), AGAIN_WHEN.into()),
        }
    }

    /// The run decided it itself — three in a row, the usage limit, a chat
    /// that cannot be used, a plan out of date, an error — so its report
    /// opens by itself. The person's stops (Esc, their message, a new chat,
    /// stopping the chat or the command, quitting, leaving the screen) do
    /// not, nor an ask the run did not expect (it waits on the request
    /// line) or a request refused.
    fn by_the_run(&self) -> bool {
        matches!(
            self,
            Stop::ThreeInARow(_)
                | Stop::ThreeNotJudged(_)
                | Stop::UsageLimit(_)
                | Stop::Unavailable(_)
                | Stop::Stale(_)
                | Stop::Error(_)
        )
    }

    /// What happened and the way out, in one clause: `what — way`; for the
    /// usage limit `what; way` (its `what` has a dash of its own).
    fn sentence(&self) -> String {
        let (what, way) = self.words();
        match self {
            Stop::UsageLimit(_) => format!("{what}; {way}"),
            _ => format!("{what} — {way}"),
        }
    }
}

pub(super) fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The run's own Accept of the current piece's green try.
#[derive(Debug, Clone)]
struct Accepting {
    /// The try: the one this run made for this piece.
    attempt: String,
    /// Its command was handed to the loop to spawn.
    started: bool,
}

/// The run's last step: the one Re-check of the pieces not yet checked on
/// the program as it now stands.
#[derive(Debug, Clone)]
struct Recheck {
    /// The pieces it takes, as the cockpit counted them at the end.
    pieces: Vec<String>,
    /// Its command was handed to the loop to spawn.
    started: bool,
}

/// What the run may write outside the project at its end: decided when
/// its dialog was confirmed, from what that dialog said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Consent {
    /// The dialog said the program is written to this folder under this
    /// name: the run writes it there, and nowhere else.
    Named {
        /// The folder, absolute.
        folder: PathBuf,
        /// The program's name.
        name: String,
    },
    /// The run holds the program's start, but no folder or no name could
    /// be proposed: nothing is written, and the end line says how to give
    /// the program its name.
    NoName,
    /// The dialog said nothing of writing (the start not in the run, or a
    /// dialog that did not show the sentence): nothing is written.
    NotOffered,
}

/// The run's two steps after its last re-check, once the program is
/// finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinishStep {
    /// Check on real inputs.
    Inputs,
    /// Write the Rust program to the folder its dialog named.
    Write,
}

impl FinishStep {
    /// The act the step starts.
    fn act(self) -> Act {
        match self {
            FinishStep::Inputs => Act::CheckInputs,
            FinishStep::Write => Act::WriteProgram,
        }
    }

    /// What the status line says while it runs.
    fn words(self) -> &'static str {
        match self {
            FinishStep::Inputs => "checking on real inputs",
            FinishStep::Write => "writing the Rust program",
        }
    }
}

/// The run's end, once the program is finished: its step in hand and what
/// the end line will say.
#[derive(Debug, Clone)]
struct Finishing {
    /// The step in hand.
    step: FinishStep,
    /// Its command was handed to the loop to spawn.
    started: bool,
    /// Its read of the project was asked for since the run last waited: the
    /// write starts on no other.
    looked: bool,
    /// The last re-check's words (green), said first.
    recheck: Option<(String, bool)>,
    /// The sentences the steps said, in order.
    said: Vec<String>,
    /// The state they leave: good (written), bad (a run that differs, a
    /// write that did not match), else neither.
    state: Option<bool>,
}

/// A run in hand.
#[derive(Debug, Clone)]
pub struct PlanRun {
    /// The pieces, fixed at start, in the plan's order.
    pub pieces: Vec<String>,
    /// When it started, on the wall clock (the diary's form): its record's.
    pub started: String,
    /// The current piece's index.
    pub at: usize,
    /// What it does with a green piece.
    pub choice: RunChoice,
    /// The pieces that went green and wait for the person's Accept (with
    /// accepting on: the piece whose Accept is in hand).
    pub green: Vec<String>,
    /// The pieces the run accepted.
    pub accepted: Vec<String>,
    /// The pieces not moved, each with its reason in one plain sentence.
    pub not_moved: Vec<(String, String)>,
    /// Each piece the run sent a message for, in the order tried, with its
    /// chat's time and usage while it was the current piece (the last
    /// entry is the current piece's while it is in hand). A piece passed
    /// over has none.
    pub spent: Vec<(String, Spent)>,
    /// When the current piece's message was sent: its time limit
    /// ([`PIECE_LIMIT`]) counts from here.
    sent_at: Option<Instant>,
    /// The current piece's chat ended by itself before the piece was done.
    chat_gone: bool,
    /// The pieces not moved since the last that went green or was
    /// accepted (three in a row stop).
    in_a_row: Vec<String>,
    /// The pieces, one after another, whose Rust the judge could say nothing
    /// of: the set-up made and judged it as far as it goes, so they are not
    /// among [`Self::in_a_row`]. Each with whether a run of the C did not
    /// end.
    not_judged_in_a_row: Vec<(String, KeptFor)>,
    /// The person's Esc: stop after the step in hand.
    pub esc: bool,
    /// The chat's generation the current piece's message went to.
    pub gen: u64,
    /// The current piece's message was sent.
    sent: bool,
    /// Where the pane's transcript stood when the current piece's message
    /// was sent ([`crate::chat::transcript::Transcript::mark`]): the
    /// chat's words for this piece are the ones after it, never an
    /// earlier piece's.
    words_from: Option<u64>,
    /// The ask the run will confirm, once quiet.
    ask: Option<Request>,
    /// An act the run confirmed has not told its final outcome yet.
    act_open: bool,
    /// The request of the act the run is spawning (its log's words).
    spawning: Option<String>,
    /// The tools the run confirmed for the current piece (each once).
    confirmed: Vec<String>,
    /// The chat's turn for the current piece ended.
    turn_ended: bool,
    /// The current piece's tries before its message (a green one after
    /// is the run's).
    tries_before: Vec<String>,
    /// An error to stop on, in words.
    error: Option<String>,
    /// Why the current piece's last act did not make it (its outcome:
    /// failed, refused, red), the latest.
    act_trouble: Option<String>,
    /// That trouble is only the command's exit (no message came with it):
    /// what the project records of the try the act made says more.
    act_bare: bool,
    /// The current piece's other trouble, the first: a request for it
    /// refused, withdrawn or declined, its reply ending in an error.
    trouble: Option<String>,
    /// The current piece's chat's reply ended in an error (in words): a
    /// piece this run made green is accepted all the same, its chat
    /// stopped, and the diary says why.
    turn_error: Option<String>,
    /// A message the cockpit did not send reached the current piece's
    /// chat: the run stops that chat once nothing of the piece is in hand,
    /// and the piece is decided — accepted if this run made it green, else
    /// not moved ([`FOREIGN_REASON`]).
    foreign: bool,
    /// The Accept in hand (accepting on).
    accepting: Option<Accepting>,
    /// The end's Re-check in hand.
    recheck: Option<Recheck>,
    /// What the run may write at its end (its dialog's word).
    pub finish: Consent,
    /// The end's steps after the last re-check, in hand.
    finishing: Option<Finishing>,
    /// The current piece's chat reached the usage limit: when it resets
    /// (seconds since the epoch), if the chat said.
    limit: Option<Option<i64>>,
    /// The run waits for the usage limit's reset.
    pause: Option<Pause>,
    /// What came while the project could not be read and is decided by the
    /// project: kept as it came until the run goes on. The reply of the
    /// current piece's chat ended in an error of the person's account (its
    /// words).
    account: Option<String>,
    /// Likewise: the chat said it cannot be used.
    unavailable: bool,
    /// The act whose trouble is [`Self::act_trouble`] ended with neither its
    /// yes nor its no, and the read after it failed.
    act_unread: bool,
    /// The run's own command (an Accept, the last re-check, a step of its
    /// end) ended, and the read after it failed.
    ended_unread: bool,
    /// When the run was last seen waiting for the project
    /// ([`App::plan_run_waits`]).
    waited: Option<Instant>,
    /// A read failed since the person stopped the run while it waited
    /// ([`App::run_read_landed`]).
    pub(super) stop_read: bool,
    /// The piece in hand when the run was stopped while the project could
    /// not be read, and its command had not said what came of it.
    pub not_known: Option<String>,
}

impl PlanRun {
    /// The current piece.
    pub fn piece(&self) -> Option<&str> {
        self.pieces.get(self.at).map(String::as_str)
    }

    /// It holds an ask of the chat's that it confirms once it may.
    pub(super) fn holds_ask(&self) -> bool {
        self.ask.is_some()
    }

    /// The person stopped it.
    pub(super) fn stopping(&self) -> bool {
        self.esc
    }

    /// The current piece's time and usage so far, once its message went.
    fn current_spent(&mut self) -> Option<&mut Spent> {
        let id = self.pieces.get(self.at)?;
        self.spent
            .last_mut()
            .filter(|(p, _)| p == id && self.sent)
            .map(|(_, s)| s)
    }

    /// The run's own command (an Accept, the last re-check, a step of its
    /// end) ended and the read after it failed: kept, and whether there was
    /// one. Asked only while no command runs.
    pub(super) fn own_ended_unread(&mut self) -> bool {
        let ended = self.accepting.as_ref().is_some_and(|a| a.started)
            || self.recheck.as_ref().is_some_and(|r| r.started)
            || self.finishing.as_ref().is_some_and(|f| f.started);
        self.ended_unread |= ended;
        ended
    }

    /// The run is seen at `now`, waiting for the project or (`over`) going on
    /// again: since it was last seen so, the piece's time ([`PIECE_LIMIT`])
    /// did not run when its chat owed nothing (`idle`), for then the run only
    /// waited. A reply that goes on meanwhile is the chat's own time.
    fn seen_waiting(&mut self, now: Instant, idle: bool, over: bool) {
        let since = std::mem::replace(&mut self.waited, (!over).then_some(now));
        if let (Some(since), Some(at), true) = (since, self.sent_at.as_mut(), idle) {
            *at += now.saturating_duration_since(since);
        }
    }
}

/// `id`'s time and usage in `spent` (its last entry), as a line's tail.
fn tail_of(spent: &[(String, Spent)], id: &str) -> String {
    spent
        .iter()
        .rev()
        .find(|(p, _)| p == id)
        .map_or_else(String::new, |(_, s)| spent_tail(s))
}

fn green_words(n: usize) -> String {
    match n {
        0 => "no piece went green".into(),
        1 => "1 piece went green and waits for your Accept".into(),
        n => format!("{n} pieces went green and wait for your Accept"),
    }
}

/// The stop line's count with accepting on.
fn accepted_words(n: usize) -> String {
    match n {
        0 => "no piece was accepted".into(),
        1 => "1 piece was accepted".into(),
        n => format!("{n} pieces were accepted"),
    }
}

/// The end line's count with accepting on.
fn in_rust_words(n: usize) -> String {
    match n {
        0 => "no piece was accepted".into(),
        1 => "1 piece is in Rust and accepted".into(),
        n => format!("{n} pieces are in Rust and accepted"),
    }
}

/// Pieces named in a sentence: `u-a`, `u-a and u-b`, `u-a, u-b and u-c`.
pub(crate) fn named(ids: &[String]) -> String {
    match ids {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The pieces not moved, named briefly — at most three by name, commas
/// only — with where to read why; `None` when every piece tried moved.
/// Short, so that on an 80-column screen the status row (which keeps a
/// line's end after its last `; `) shows it whole for two pieces.
fn not_moved_words(not_moved: &[(String, String)]) -> Option<String> {
    let ids: Vec<&str> = not_moved.iter().map(|(id, _)| id.as_str()).collect();
    let names = if ids.len() > 3 {
        format!("{} and {} more", ids[..3].join(", "), ids.len() - 3)
    } else {
        ids.join(", ")
    };
    match ids.len() {
        0 => None,
        1 => Some(format!("1 was not moved ({names}) — its card says why")),
        n => Some(format!("{n} were not moved ({names}) — each card says why")),
    }
}

/// A count, then the pieces not moved when any: `Count; 2 were not moved
/// (…) — each card says why.` or `Count.`
fn counted(count: &str, not_moved: &[(String, String)]) -> String {
    match not_moved_words(not_moved) {
        Some(w) => format!("{count}; {w}."),
        None => format!("{count}."),
    }
}

impl App {
    /// The pieces a run would take now, in the plan's order, by the one
    /// rule `harness run` follows too ([`harness_core::plan_run::plan_run`]):
    /// each can move (before its Rust, nothing its C uses the rules cannot
    /// grant), has no accepted Rust and no green try waiting for Accept; a
    /// piece waiting for an answer is the chat's, not the run's. The piece
    /// holding `main` comes last, when every piece still C is one the run
    /// takes and its judge is set up — so one run goes all the way (the
    /// person, 2026-12-08: a whole program must run in one go); when its
    /// turn comes while a piece before it was not moved, the run passes it
    /// over ([`App::plan_run_start_waits`]).
    pub fn plan_run_pieces(&self) -> Vec<String> {
        let pieces: Vec<harness_core::plan_run::Piece> = self
            .snapshot
            .execution_order()
            .into_iter()
            .filter_map(|i| {
                let u = self.snapshot.units.get(i)?;
                let s = &self.files.units.get(i)?.state;
                Some(files::run_piece(u, s))
            })
            .collect();
        harness_core::plan_run::plan_run(&pieces, None)
            .taken
            .into_iter()
            .map(|t| t.id)
            .collect()
    }

    /// The piece holding `main` is in the run's queue but cannot move now
    /// (a piece before it was not moved, or went back to C): the run
    /// passes it over, said in the log as what it is — it moves last —
    /// never as a piece not moved.
    fn plan_run_start_waits(&self, id: &str) -> Option<String> {
        let i = self.snapshot.units.iter().position(|u| u.unit.id == id)?;
        let p = self.snapshot.units[i].program_start()?;
        (self.files.units.get(i)?.state == UnitState::MovesLast).then(|| {
            format!(
                "the plan run leaves {id} for later: it moves last, and {}",
                p.in_the_way()
            )
        })
    }

    /// A run is offered: the chat is on and some piece would be taken.
    pub fn plan_run_offered(&self) -> usize {
        if self.chat_on && self.plan_run.is_none() {
            self.plan_run_pieces().len()
        } else {
            0
        }
    }

    /// The current step's words: the test program until it is validated,
    /// then the Rust.
    fn plan_run_step_words(&self, id: &str) -> &'static str {
        match self.snapshot.unit(id) {
            Some(u) if u.rust_next() => "its Rust",
            _ => "its test program",
        }
    }

    /// The status line while a run is on, at its longest.
    pub fn plan_run_line(&self) -> Option<String> {
        self.plan_run_lines()?.into_iter().next()
    }

    /// The status line in at most `width` columns: the longest of its
    /// forms that fits whole (the counts and the way to stop always in
    /// it), else the shortest.
    pub fn plan_run_line_fit(&self, width: usize) -> Option<String> {
        let lines = self.plan_run_lines()?;
        let fits = lines.iter().find(|l| l.chars().count() <= width);
        fits.or(lines.last()).cloned()
    }

    /// The status line's forms, longest first.
    fn plan_run_lines(&self) -> Option<Vec<String>> {
        let run = self.plan_run.as_ref()?;
        let waits = self.run_stands();
        // Waiting for the reset (a green piece's Accept, in hand, says
        // its own step).
        if let Some(p) = run.pause.as_ref().filter(|_| self.plan_run_paused_now()) {
            let mut on = p.goes_on();
            if waits {
                on.push_str(", once the project can be read");
            }
            return Some(vec![
                format!("Paused: {LIMIT_REACHED} — the run goes on {on} · Esc ends it"),
                format!("Paused at your Claude usage limit — the run goes on {on} · Esc ends it"),
                format!("Paused: usage limit — goes on {on} · Esc ends it"),
            ]);
        }
        if self.run_stops() {
            return Some(vec![
                "The plan run is stopping · a read of the project has to end first".into(),
            ]);
        }
        if waits {
            return Some(vec![
                "The plan run waits until the project can be read · Esc stops it".into(),
            ]);
        }
        let (end, short_end) = if run.esc {
            ("stopping after this step", "stopping")
        } else if self.plan_run_at_limit() {
            ("Esc ends it", "Esc ends it")
        } else {
            ("Esc stops after this step", "Esc stops")
        };
        let count = match run.choice {
            RunChoice::Accept => format!("{} accepted", run.accepted.len()),
            RunChoice::LeaveAccepting => format!("{} green", run.green.len()),
        };
        let not_moved = format!("{} not moved", run.not_moved.len());
        let n = run.pieces.len();
        let (at, id, what) = match run.piece() {
            _ if run.recheck.is_some() => (n, None, "the last re-check".to_string()),
            _ if run.finishing.is_some() => (
                n,
                None,
                run.finishing
                    .as_ref()
                    .map_or("", |f| f.step.words())
                    .to_string(),
            ),
            Some(id) if run.accepting.is_some() => (run.at + 1, Some(id), "accepting it".into()),
            Some(id) => (
                run.at + 1,
                Some(id),
                self.plan_run_step_words(id).to_string(),
            ),
            None => return None,
        };
        let what_in_full = match id {
            Some(id) => format!("{id}, {what}"),
            None => what.clone(),
        };
        let what_short = id.map_or(what, str::to_string);
        Some(vec![
            format!(
                "Running the plan: piece {at} of {n} — {what_in_full} · {count} · {not_moved} · \
                 {end}"
            ),
            format!("Piece {at} of {n}: {what_in_full} · {count} · {not_moved} · {short_end}"),
            format!("Piece {at} of {n}: {what_short} · {count} · {not_moved} · {short_end}"),
        ])
    }

    /// The usage limit was reached and the run has not gone on since: Esc ends
    /// it at once, also while the Accept of a piece that was green by then
    /// still runs.
    pub(crate) fn plan_run_at_limit(&self) -> bool {
        (self.plan_run.as_ref()).is_some_and(|r| r.pause.is_some())
    }

    /// The run waits for the usage limit's reset and for nothing else: its
    /// time has not come (once it has, a run that cannot go on yet waits for
    /// the project alone), and no Accept is in hand.
    pub(crate) fn plan_run_paused_now(&self) -> bool {
        let Some(run) = self.plan_run.as_ref() else {
            return false;
        };
        run.accepting.is_none()
            && run.pause.as_ref().is_some_and(|p| {
                !self.run_stands() || !p.over(self.screen_now(), self.runlog.wall_now())
            })
    }

    /// What the loop compares to draw a frame after the run's step.
    pub fn plan_run_face(&self) -> (Option<String>, Option<String>, Selection) {
        (
            self.plan_run_line(),
            self.last.clone(),
            self.selection.clone(),
        )
    }

    /// The dialog's sentences, each true today.
    pub(super) fn plan_run_body(&self, pieces: &[String]) -> Vec<String> {
        let driver = self.driver_repairs;
        let rust = self.migrate_turns.saturating_sub(1);
        let repairs = match (driver, rust) {
            (0, 0) => up_to_repairs(0),
            (d, r) if d == r => format!("{} each", up_to_repairs(r)),
            (d, r) => format!(
                "{} of the test program and {} of the Rust",
                up_to_repairs(d),
                and_for_rust(r)
            ),
        };
        let is_start = |id: &String| {
            self.snapshot
                .unit(id)
                .is_some_and(|u| u.program_start().is_some())
        };
        let what = match pieces {
            [one] if is_start(one) => format!(
                "For the one piece with no Rust yet, {one}: its Rust and the judge on it, with {}.",
                up_to_repairs(rust)
            ),
            [one] => format!(
                "For the one piece with no Rust yet, {one}: its test program, its Rust, and the \
                 judge on both, with {repairs}."
            ),
            _ => format!(
                "For each of the {} pieces with no Rust yet, in the plan's order: its test \
                 program, its Rust, and the judge on both, with {repairs}.",
                pieces.len()
            ),
        };
        let mut body = vec![what];
        // The program's start, alone once every other piece is in Rust: its
        // Rust, with no test program.
        if matches!(pieces, [one] if is_start(one)) {
            body.push(
                "It holds the program's start: it has no test program, and its Rust is checked \
                 as the whole program."
                    .into(),
            );
        }
        body.extend([
            format!(
                "The chat's model writes them, with {}; its sign-in is checked when the chat \
                 starts. No time or cost can be told in advance; the chat shows each reply's \
                 time and usage.",
                self.chat.sign_in
            ),
            "y: each green piece is accepted at once, through Accept's own checks (not moved if \
             they fail). At the end, the pieces not yet checked on the program as it then \
             stands are re-checked."
                .into(),
        ]);
        if let Some(sentence) = self.plan_run_finish_sentence(&self.plan_run_consent(pieces)) {
            body.push(sentence);
            body.extend(self.plan_run_finding_sentence());
        }
        body.extend([
            "l: each green piece waits for your Accept.".into(),
            "Each piece is given at most an hour; one that cannot be moved is left as it is, with \
             the reason, and the run goes on."
                .into(),
            // The words of `PAUSE_NEAR`; whatever the chat signs in with.
            "It stops for three pieces in a row not moved, for Esc (after the step in hand), \
             and at a usage limit, unless that is said to reset within 5 h 30 min: then it \
             waits and goes on."
                .into(),
        ]);
        match self.plan_run_green_waiting() {
            0 => {}
            1 => body.push(
                "1 piece already has a green try waiting for your Accept: the run leaves it to \
                 you."
                    .into(),
            ),
            n => body.push(format!(
                "{n} pieces already have a green try waiting for your Accept: the run leaves \
                 them to you."
            )),
        }
        if !self.whole_program_set_up() {
            body.push(
                "The whole-program check is not set up: each piece is checked on its own only."
                    .into(),
            );
        }
        body
    }

    /// The pieces that can move, with no accepted Rust and a green try
    /// waiting for the person's Accept: the run leaves them out (it never
    /// accepts a try it did not make).
    pub(super) fn plan_run_green_waiting(&self) -> usize {
        self.snapshot
            .units
            .iter()
            .zip(&self.files.units)
            .filter(|(u, f)| {
                f.state.before_rust() && u.cannot_move.is_none() && files::acceptable(u).is_some()
            })
            .count()
    }

    /// The whole-program check is set up in the tool's configuration.
    fn whole_program_set_up(&self) -> bool {
        self.config
            .target_config()
            .ok()
            .is_some_and(|c| c.oracle.contains_key("whole_program"))
    }

    /// The person's Run in the dialog: the run starts — after the same
    /// checks again, on the state as it is now.
    pub(super) fn plan_run_start(&mut self, shown: Vec<String>, choice: RunChoice) {
        self.refresh_holder();
        let refusal = if self.plan_run.is_some() {
            Some(self.plan_running().to_string())
        } else {
            self.busy()
                .or_else(|| self.question_open_refusal())
                .or_else(|| self.chat_unavailable())
        };
        if let Some(why) = refusal {
            self.say(format!("Run the plan: {why}"));
            return;
        }
        // A read can fail while the dialog is open: nothing is started, and
        // the last run's record and report stay.
        if self.refused_unread() {
            return;
        }
        if self.plan_run_pieces() != shown {
            self.say(
                "Run the plan: the pieces changed since the dialog opened — press Space again",
            );
            return;
        }
        self.last = None;
        self.last_stopped = false;
        self.last_bad = false;
        self.last_good = false;
        // The last run's reasons go: this run says its own.
        self.last_not_moved.clear();
        self.last_not_known = None;
        self.last_spent.clear();
        self.runlog.push(
            runlog::Kind::Cockpit,
            None,
            format!(
                "the plan run started{}: {} — {}",
                match choice {
                    RunChoice::Accept => ", accepting each green piece",
                    RunChoice::LeaveAccepting => "",
                },
                if shown.len() == 1 {
                    "1 piece".to_string()
                } else {
                    format!("{} pieces", shown.len())
                },
                shown.join(", ")
            ),
            None,
            runlog::Tone::Plain,
        );
        // Its record says the failure to write it once per run.
        self.plan_record_failed = false;
        let finish = match choice {
            RunChoice::Accept => self.plan_run_consent(&shown),
            RunChoice::LeaveAccepting => Consent::NotOffered,
        };
        self.plan_run = Some(PlanRun {
            pieces: shown,
            started: runlog::rfc3339_ms(self.runlog.wall_now()),
            at: 0,
            choice,
            green: Vec::new(),
            accepted: Vec::new(),
            not_moved: Vec::new(),
            spent: Vec::new(),
            sent_at: None,
            chat_gone: false,
            in_a_row: Vec::new(),
            not_judged_in_a_row: Vec::new(),
            esc: false,
            gen: self.chat.gen,
            sent: false,
            words_from: None,
            ask: None,
            act_open: false,
            spawning: None,
            confirmed: Vec::new(),
            turn_ended: false,
            tries_before: Vec::new(),
            error: None,
            act_trouble: None,
            act_bare: false,
            trouble: None,
            turn_error: None,
            foreign: false,
            accepting: None,
            recheck: None,
            finish,
            finishing: None,
            limit: None,
            pause: None,
            account: None,
            unavailable: false,
            act_unread: false,
            ended_unread: false,
            waited: None,
            stop_read: false,
            not_known: None,
        });
        // The last run's record goes: this run's replaces it.
        self.plan_record_now();
    }

    /// Esc while a run is on: it stops after the step in hand.
    pub(super) fn plan_run_esc(&mut self) {
        let stands = self.run_stands();
        let reading = self.load_request.is_some() || self.loading;
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        // Paused at the usage limit: the run ends at once. An Accept of a
        // piece that was green by then may still run: it goes on by itself.
        if run.pause.is_some() {
            self.plan_run_stop(Stop::Esc);
            return;
        }
        // Waiting for the project: no step is in hand either, and the run's
        // next step stops it, saying what is known of the piece; with a read
        // on its way, once that has landed, and the screens say so.
        if stands {
            run.esc = true;
            if reading {
                self.say_unread(PLAN_STOPS.into());
            }
            return;
        }
        if run.esc {
            self.say(match self.chat.turn && !self.chat.stopping() {
                true => STOPS_AFTER_OR_THE_CHAT,
                false => STOPS_AFTER,
            });
            return;
        }
        run.esc = true;
        let piece = run.piece().map(str::to_string);
        self.runlog.push(
            runlog::Kind::Cockpit,
            piece.as_deref(),
            "Esc: the plan run stops after this step",
            None,
            runlog::Tone::Plain,
        );
        self.say(STOPS_AFTER);
    }

    /// The run's own spawn (the log says who allowed it).
    pub(super) fn plan_run_spawns(&self, p: &Pending) -> bool {
        let Some(run) = &self.plan_run else {
            return false;
        };
        if let Some(t) = p.chat.as_deref() {
            return !t.permitted && run.spawning.as_deref() == Some(&t.request_id);
        }
        // Its own Accept of this piece's try, its end's Re-check, its end's
        // check on real inputs and write.
        if let Some(f) = &run.finishing {
            return f.started && p.act == f.step.act() && p.chat.is_none();
        }
        if let Some(a) = &run.accepting {
            return a.started
                && p.act == Act::Accept
                && p.attempt.as_deref() == Some(a.attempt.as_str())
                && p.unit.as_deref() == run.piece();
        }
        run.recheck
            .as_ref()
            .is_some_and(|r| r.started && p.act == Act::RecheckBehind)
    }

    /// The run's own command could not be started: an Accept stops the run
    /// (its green try waits for the person's Accept); the end's Re-check is
    /// said to be still to do.
    pub(super) fn plan_run_spawn_failed(&mut self, why: &str) {
        if let Some(f) = self.plan_run.as_ref().and_then(|r| r.finishing.clone()) {
            self.plan_run_finish_refused(f, &format!("it could not start: {why}"));
            return;
        }
        if self.plan_run.as_ref().is_some_and(|r| r.recheck.is_some()) {
            let words = self.recheck_to_do(&format!("it could not start: {why}"));
            self.plan_run_done(Some(words));
        } else {
            // It never ran: its green try waits for the person's Accept.
            if let Some(a) = self.plan_run.as_mut().and_then(|r| r.accepting.as_mut()) {
                a.started = false;
            }
            self.plan_run_stop(Stop::Error(format!("the Accept could not start: {why}")));
        }
    }

    /// An ask the run confirms by itself: exactly the act expected — the
    /// test program while the current piece's is not validated, then its
    /// Rust — for the current piece, from the run's own chat, each once.
    pub(super) fn plan_run_takes(&self, r: &Request) -> bool {
        let Some(run) = &self.plan_run else {
            return false;
        };
        let t = r.tag();
        let Some(id) = run.piece() else {
            return false;
        };
        if t.permitted || r.continue_asks || !run.sent || run.esc {
            return false;
        }
        if run.accepting.is_some() || run.recheck.is_some() || run.finishing.is_some() {
            return false;
        }
        if run.ask.is_some() || run.act_open || t.gen != run.gen || t.gen != self.chat.gen {
            return false;
        }
        if r.pending.unit.as_deref() != Some(id) {
            return false;
        }
        let want = match self.snapshot.unit(id) {
            Some(u) if u.rust_next() => "harness_migrate",
            Some(_) => "harness_gen_driver",
            None => return false,
        };
        t.tool == want && !run.confirmed.contains(&t.tool)
    }

    /// Hold the expected ask: the run confirms it once quiet.
    pub(super) fn plan_run_hold(&mut self, r: Request) {
        self.chat_line(
            T::Warn,
            format!("asks: {} — the plan run confirms it", r.words),
        );
        // A new act: its running line comes under its own asks.
        self.asks.act_line = None;
        if let Some(run) = self.plan_run.as_mut() {
            run.ask = Some(r);
        }
    }

    /// An ask the run does not do, in the current piece's step from the
    /// run's own chat: the run declines it as the person's decline does,
    /// the chat told in one sentence what the run does, and the run keeps
    /// waiting for the turn's end (the piece may still go green). Not with
    /// Esc pressed: then the ask is the person's. Whether it was declined.
    pub(super) fn plan_run_declines(&mut self, r: &Request, now: Instant) -> bool {
        let Some(run) = &self.plan_run else {
            return false;
        };
        let t = r.tag();
        if run.esc || !run.sent || t.gen != run.gen || t.gen != self.chat.gen {
            return false;
        }
        let tag = t.clone();
        let words = r.words.clone();
        let piece = run.piece().map(str::to_string);
        self.chat_line(T::Warn, format!("asks: {words}"));
        self.chat_declined(&tag, DECLINED_BY_RUN, now);
        if let Some(run) = self.plan_run.as_mut() {
            run.trouble.get_or_insert_with(|| {
                format!("the chat asked for something the run does not do ({words})")
            });
        }
        self.runlog.push(
            runlog::Kind::Cockpit,
            piece.as_deref(),
            format!(
                "the plan run declined: {words} — it only makes a piece's test program and its Rust"
            ),
            None,
            runlog::Tone::Plain,
        );
        true
    }

    /// An ask the run did not expect and did not decline (on the request
    /// line as today): the run stops — at Esc's word when Esc was pressed.
    pub(super) fn plan_run_not_expected(&mut self, words: String) {
        let Some(run) = &self.plan_run else {
            return;
        };
        let why = if run.esc {
            Stop::Esc
        } else {
            Stop::Asked(words)
        };
        self.plan_run_stop(why);
    }

    /// A cause in generation `gen` ends the run (the run's own chat only).
    pub(super) fn plan_run_ends_with(&mut self, gen: u64, why: Stop) {
        if self.plan_run.as_ref().is_some_and(|r| r.gen == gen) {
            self.plan_run_stop(why);
        }
    }

    /// A message the cockpit did not send reached generation `gen`: the
    /// current piece's trouble when it is that piece's chat, never the
    /// run's end — the run stops that chat at its next step, once nothing
    /// of the piece is in hand. A chat the run is done with (its piece
    /// decided, the next message not sent) is replaced by the next piece's
    /// new chat anyway.
    pub(super) fn plan_run_foreign(&mut self, gen: u64) {
        if let Some(run) = self.plan_run.as_mut() {
            if run.gen == gen && run.sent {
                run.foreign = true;
            }
        }
    }

    /// A request of generation `gen` was withdrawn by the chat: a held ask
    /// of the run's with it; the piece's trouble if it does not go green.
    pub(super) fn plan_run_withdrawn(&mut self, gen: u64, request_id: &str) {
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        if gen != run.gen {
            return;
        }
        if run
            .ask
            .as_ref()
            .is_some_and(|r| r.tag().request_id == request_id)
        {
            run.ask = None;
        }
        run.trouble
            .get_or_insert_with(|| "the chat withdrew its request".into());
    }

    /// A request of generation `gen` was refused at its arrival (why): in
    /// the current piece's step, the piece's trouble; else the run stops.
    pub(super) fn plan_run_refused(&mut self, gen: u64, why: String) {
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        if gen == run.gen && run.sent && !run.esc {
            run.trouble
                .get_or_insert_with(|| format!("a request for it was refused: {why}"));
            return;
        }
        self.plan_run_stop(Stop::Refused(why));
    }

    /// The outcome of an act of generation `gen` was told to the chat
    /// (`word` the closed word, `words` the log's, `message` the error it
    /// carried, `exit` its exit). Failed, refused or red: the piece's
    /// trouble, in plain words; interrupted (the person stopped it): the
    /// run stops.
    pub(super) fn plan_run_told(
        &mut self,
        gen: u64,
        word: &str,
        words: String,
        message: Option<String>,
        exit: Option<i32>,
    ) {
        let Some(run) = self.plan_run.as_ref() else {
            return;
        };
        if gen != run.gen || !run.act_open || word == "awaiting" {
            return;
        }
        let piece = run.piece().map(str::to_string);
        // The step that finished is the act the run confirmed last — not
        // what the piece needs now: by this line the project was read
        // again, and a piece whose test program was just made reads "its
        // Rust" (the first real run's diary, 2026-12-09).
        let step = match run.confirmed.last().map(String::as_str) {
            Some("harness_gen_driver") => "its test program",
            Some("harness_migrate") => "its Rust",
            _ => piece
                .as_deref()
                .map_or("", |id| self.plan_run_step_words(id)),
        };
        let trouble = match word {
            "failed" | "refused" => Some(match (&message, exit) {
                (Some(m), _) => format!("{step} could not be made: {m}"),
                (None, Some(code)) => {
                    format!("{step} was not made (the command ended with exit {code})")
                }
                (None, None) => {
                    format!("{step} was not made (the command ended without saying why)")
                }
            }),
            "red" => Some(format!("{step} did not pass the checks")),
            _ => None,
        };
        let unread = self.asks.reaped_unread;
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        run.act_open = false;
        run.act_unread = unread && matches!(word, "failed" | "refused");
        if word == "interrupted" {
            run.error = Some(words.clone());
        }
        run.act_bare = matches!(word, "failed" | "refused") && message.is_none();
        run.act_trouble = trouble;
        self.runlog.push(
            runlog::Kind::Cockpit,
            piece.as_deref(),
            format!("the plan run: {step} — {words}"),
            None,
            runlog::Tone::Plain,
        );
    }

    /// The chat's turn ended (generation `gen`, after `secs`, having used
    /// `usd`): its time and usage count for the current piece; the usage
    /// limit reached (`usage_limit`: when it resets, if said) pauses the run
    /// or ends it (decided at the run's next step); another error of the
    /// person's account's (`account`: not signed in, credits) stops the
    /// run — unless this run already made the piece green: then, as any
    /// other error, it is the piece's trouble, and its green try is
    /// accepted all the same (the next piece's chat meets the account's
    /// trouble again, and the run stops there).
    pub(super) fn plan_run_turn_ended(
        &mut self,
        gen: u64,
        (secs, usd): (Option<f64>, Option<f64>),
        error: Option<String>,
        stopped: bool,
        (account, usage_limit): (bool, Option<Option<i64>>),
    ) {
        let waits = self.run_waits();
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        if gen != run.gen || !run.sent {
            return;
        }
        if let Some(s) = run.current_spent() {
            s.add(secs.unwrap_or(0.0), usd);
        }
        run.turn_ended = true;
        if let Some(e) = error {
            if let Some(reset) = usage_limit {
                run.limit = Some(reset);
            } else if account && waits {
                // Whether the piece is green is the project's to say.
                run.account = Some(e);
            } else {
                self.plan_run_reply_error(&e, account);
            }
        }
        if stopped {
            self.plan_run_stop(Stop::ChatStopped);
        }
    }

    /// The current piece's chat's reply ended in the error `e`, not the usage
    /// limit's: one of the person's `account` stops the run unless this run
    /// made the piece green; any other is the piece's trouble.
    fn plan_run_reply_error(&mut self, e: &str, account: bool) {
        let green = self
            .plan_run
            .as_ref()
            .and_then(PlanRun::piece)
            .map(str::to_string)
            .is_some_and(|id| self.plan_run_green_try(&id).is_some());
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        let words = format!("the chat's reply ended in an error: {e}");
        if account && !green {
            run.error = Some(words);
        } else {
            run.turn_error
                .get_or_insert(format!("its reply ended in an error: {e}"));
            run.trouble.get_or_insert(words);
        }
    }

    /// Generation `gen` of the chat ended by itself: the current piece's
    /// chat gone is the piece's trouble (decided once nothing of it is in
    /// hand), never the run's end.
    pub(super) fn plan_run_chat_ended(&mut self, gen: u64) {
        if let Some(run) = self.plan_run.as_mut() {
            if run.gen == gen && run.sent {
                run.chat_gone = true;
                // An ask it held went with its chat.
                run.ask = None;
            }
        }
    }

    /// The chat said it cannot be used: whether the run takes it as one
    /// piece's trouble — a chat process that ended by itself while a run
    /// is on (the next piece starts a new chat, and three pieces in a row
    /// not moved catch a chat that keeps dying). Its walk-through is not
    /// opened then, nor does its problem stand in the next chat's way. Not
    /// signed in, not installed, the harness's tools not connected: the
    /// run's end.
    pub(super) fn plan_run_chat_died(&mut self, problem: &Problem) -> bool {
        if self.plan_run.is_none()
            || problem.trouble != Trouble::Stopped
            || !self.chat.died_by_itself
            || self.chat.alive()
        {
            return false;
        }
        if self.chat.problem.as_ref() == Some(problem) {
            self.chat.problem = None;
        }
        true
    }

    /// The chat said it cannot be used, and not by a process that ended by
    /// itself: while the run waits for the project, kept until it goes on
    /// (`true`); at any other time the run's end, now.
    pub(super) fn plan_run_unavailable_kept(&mut self) -> bool {
        let waits = self.run_waits();
        match self.plan_run.as_mut().filter(|_| waits) {
            Some(run) => {
                run.unavailable = true;
                true
            }
            None => false,
        }
    }

    /// The run stops the current piece's chat (silent too long, past the
    /// piece's time limit, a message the cockpit did not send, a reply
    /// that ended in an error after green), as the person's New chat ends
    /// it, and decides the piece: one this run made green is accepted all
    /// the same (or counts as green), the diary saying why (`trouble`, in
    /// words); any other is not moved for `reason`. The run goes on with a
    /// new chat.
    fn plan_run_cut(&mut self, id: &str, now: Instant, trouble: &str, reason: String) {
        self.plan_run_stop_chat(now);
        if self.plan_run_green_try(id).is_some() {
            self.plan_run_green_kept(id, trouble);
            self.plan_run_decide(id);
            return;
        }
        self.plan_run_not_moved(id, reason);
    }

    /// The diary's line for a piece this run made green whose chat then
    /// ended badly (`trouble`): its green try is kept and decided as it
    /// would have been.
    fn plan_run_green_kept(&mut self, id: &str, trouble: &str) {
        let then = match self.plan_run.as_ref().map(|r| r.choice) {
            Some(RunChoice::LeaveAccepting) => "it counts as green and waits for your Accept",
            _ => "the run accepts the green try",
        };
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(id),
            format!(
                "the plan run: {id}'s chat ended badly after its Rust went green ({trouble}) — \
                 {then}"
            ),
            None,
            runlog::Tone::Plain,
        );
    }

    /// The run ends the current chat as the person's New chat ends it (its
    /// process, its permissions, an ask it held); the time of the turn it
    /// cut short counts for the piece. The pane says so when it was there.
    fn plan_run_stop_chat(&mut self, now: Instant) {
        let was_there = self.chat.alive();
        let so_far = self
            .chat
            .turn_since()
            .map(|t| now.saturating_duration_since(t).as_secs_f64());
        // An ask it held goes with its chat.
        if let Some(run) = self.plan_run.as_mut() {
            run.ask = None;
        }
        if let (Some(secs), Some(s)) = (
            so_far,
            self.plan_run.as_mut().and_then(PlanRun::current_spent),
        ) {
            s.add(secs, None);
        }
        self.chat_pause_over();
        if let Some(ChatEvent::Ended { gen }) = self.chat.end(
            now,
            chat_runtime::END_TERM_AFTER,
            chat_runtime::END_KILL_AFTER,
        ) {
            self.chat_gen_ended(gen, now);
        }
        if was_there {
            self.chat_line(T::Warn, "the plan run stopped this chat");
        }
    }

    /// Why the current piece cannot be run on the plan as read, if so.
    fn plan_run_stale(&self, id: &str) -> Option<String> {
        let Some(since) = self.snapshot.since_scan() else {
            return Some("nothing is scanned".into());
        };
        // The way out of a part that is out of date is the plan's, or names
        // the scan itself.
        let unit = self.snapshot.unit(id);
        if let Some(part) = unit.and_then(|u| u.report.part_out_of_date.as_ref()) {
            return Some(format!("{id}: {}", part.words()));
        }
        let changed = since.total();
        if changed > 0 {
            return Some(format!(
                "{changed} C file{} changed or new since the scan",
                if changed == 1 { "" } else { "s" }
            ));
        }
        let Some(u) = unit else {
            return Some(format!("{id} is no longer in the plan"));
        };
        if !u.report.source_fresh {
            return Some(format!("{id}'s C changed since the plan was made"));
        }
        None
    }

    /// The loop's step for the run (from the main loop after the chat's):
    /// send the current piece's message, confirm the ask it expects once
    /// quiet, decide the piece once the turn ended and all settled, stop
    /// when it must.
    pub fn plan_run_step(&mut self, now: Instant) -> Command {
        let Some(run) = self.plan_run.as_ref() else {
            return Command::None;
        };
        if self.running {
            return Command::None;
        }
        // The one look: while the project cannot be read the run waits, and
        // nothing below decides, starts or sends anything.
        if self.unread().is_some() {
            self.plan_run_waits(now);
            return Command::None;
        }
        let kept = run.waited.is_some() || run.account.is_some() || run.unavailable;
        if kept && self.plan_run_goes_on(now) {
            return Command::None;
        }
        let Some(run) = self.plan_run.as_ref() else {
            return Command::None;
        };
        if run.finishing.is_some() {
            return self.plan_run_finish_step(now);
        }
        if run.recheck.is_some() {
            return self.plan_run_recheck_step(now);
        }
        let Some(id) = run.piece().map(str::to_string) else {
            self.plan_run_end();
            return Command::None;
        };
        // The usage limit reached: once nothing of the piece is in hand,
        // the run pauses for a reset that is near, else ends.
        if let Some(reset) = run.limit {
            let in_hand =
                !self.asks.outcome.is_empty() || self.load_request.is_some() || self.loading;
            if !in_hand {
                self.plan_run_limit(&id, reset, now);
            }
            return Command::None;
        }
        if let Some(e) = run.error.clone() {
            self.plan_run_stop(Stop::Error(e));
            return Command::None;
        }
        // A message the cockpit did not send reached the piece's chat: once
        // nothing of the piece is in hand (the ledger read last), the run
        // stops that chat; a piece it made green is accepted all the same
        // (its Accept, if already in hand, goes on), any other is not
        // moved — and the run goes on.
        if run.foreign {
            let in_hand =
                !self.asks.outcome.is_empty() || self.load_request.is_some() || self.loading;
            if in_hand {
                return Command::None;
            }
            let accepting = run.accepting.is_some();
            if let Some(run) = self.plan_run.as_mut() {
                run.foreign = false;
            }
            if !accepting {
                self.plan_run_cut(&id, now, FOREIGN_TROUBLE, FOREIGN_REASON.into());
                return Command::None;
            }
            self.plan_run_stop_chat(now);
            self.plan_run_green_kept(&id, FOREIGN_TROUBLE);
            return Command::None;
        }
        if run.accepting.is_some() {
            return self.plan_run_accept_step(&id, now);
        }
        if run.pause.is_some() {
            self.plan_run_paused(now);
            return Command::None;
        }
        if !run.sent {
            return self.plan_run_send(&id, now);
        }
        // The piece's chat ended by itself: the piece's trouble, decided
        // once nothing of it is in hand (the ledger read last).
        if run.chat_gone || run.gen != self.chat.gen || !self.chat.alive() {
            let in_hand =
                !self.asks.outcome.is_empty() || self.load_request.is_some() || self.loading;
            if !in_hand {
                if let Some(run) = self.plan_run.as_mut() {
                    run.chat_gone = true;
                    run.ask = None;
                }
                if self.plan_run_green_try(&id).is_some() {
                    self.plan_run_green_kept(&id, "it ended by itself");
                }
                self.plan_run_decide(&id);
            }
            return Command::None;
        }
        if let Some(why) = self.chat_unavailable() {
            self.plan_run_stop(Stop::Unavailable(why));
            return Command::None;
        }
        // Silent too long (no command runs and no Accept is in hand here):
        // the run stops that chat.
        if self.chat.owes_output() && self.chat.heard_ago(now) >= SILENCE {
            let minutes = SILENCE.as_secs() / 60;
            self.plan_run_cut(
                &id,
                now,
                &format!("it said nothing for {minutes} minutes"),
                format!("the chat said nothing for {minutes} minutes — the run stopped it"),
            );
            return Command::None;
        }
        if run.ask.is_some() {
            // Esc before the run confirmed it: the ask goes to the request
            // line (as any other) and the run stops.
            if run.esc {
                self.plan_run_stop(Stop::Esc);
                return Command::None;
            }
            if self.quiet_why(now).is_some() {
                return Command::None;
            }
            return self.plan_run_confirm();
        }
        let in_hand = run.act_open || self.asks.waiting.is_some() || !self.asks.outcome.is_empty();
        if run.esc && !in_hand {
            self.plan_run_stop(Stop::Esc);
            return Command::None;
        }
        let settled = run.turn_ended
            && !self.chat.turn
            && self.asks.outcome.is_empty()
            && self.load_request.is_none()
            && !self.loading
            && self.asks.requests.is_empty()
            && self.asks.waiting.is_none()
            && self.chat.held.is_empty();
        if !settled {
            // Past the piece's time limit, its work not done (no command
            // runs and no Accept is in hand here, and the ledger was read
            // last): the run stops its chat.
            let late = run
                .sent_at
                .is_some_and(|t| now.saturating_duration_since(t) >= PIECE_LIMIT)
                && self.asks.outcome.is_empty()
                && self.load_request.is_none()
                && !self.loading;
            if late {
                let minutes = PIECE_LIMIT.as_secs() / 60;
                self.plan_run_cut(
                    &id,
                    now,
                    &format!("the piece took longer than {minutes} minutes"),
                    format!(
                        "it took longer than {minutes} minutes — the run stopped its chat (a try \
                         left unfinished waits on the piece)"
                    ),
                );
            }
            return Command::None;
        }
        // Its reply ended in an error after this run made it green: the run
        // stops that chat and accepts the green try all the same.
        if let Some(e) = run.turn_error.clone() {
            if self.plan_run_green_try(&id).is_some() {
                self.plan_run_cut(&id, now, &e, String::new());
                return Command::None;
            }
        }
        self.plan_run_decide(&id);
        Command::None
    }

    /// The run's step while the project cannot be read: it waits. Nothing is
    /// decided; what comes meanwhile is kept where it came (the outcome owed
    /// to the chat and the chat's requests in [`super::asks::Asks`], the rest
    /// in the run). Only the clocks are kept, and the person's Esc ends the
    /// run: at once when no read is on its way, else with the first that has
    /// failed since, whatever was asked for after it.
    fn plan_run_waits(&mut self, now: Instant) {
        self.plan_run_look_again();
        let idle = !self.chat.owes_output();
        let wall = self.runlog.wall_now();
        let reading = self.load_request.is_some() || self.loading;
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        run.seen_waiting(now, idle, false);
        if let Some(p) = run.pause.as_mut() {
            p.count_down(now, wall);
        }
        if run.esc && (run.stop_read || !reading) {
            self.plan_run_stop(Stop::Esc);
        }
    }

    /// The first step after a wait: what came meanwhile and is the project's
    /// to decide is decided now, by the project as it is. `true` when that
    /// ended the run.
    fn plan_run_goes_on(&mut self, now: Instant) -> bool {
        let idle = !self.chat.owes_output();
        let Some(run) = self.plan_run.as_mut() else {
            return true;
        };
        run.seen_waiting(now, idle, true);
        let account = run.account.take();
        let unavailable = std::mem::take(&mut run.unavailable);
        if let Some(e) = account {
            self.plan_run_reply_error(&e, true);
        }
        // Put right meanwhile (the person's Check again): the piece's chat is
        // gone, and that is decided as at any other time.
        let why = self.chat_unavailable().filter(|_| unavailable);
        if let Some(why) = why {
            self.plan_run_stop(Stop::Unavailable(why));
            self.chat_trouble_seen();
            return true;
        }
        false
    }

    /// Send the current piece's message to a new chat (the person's draft
    /// and the focus untouched), once nothing holds it: the old chat ends
    /// as with the person's New chat — whatever state the last piece left
    /// it in — and the pane says which piece the new one is for.
    fn plan_run_send(&mut self, id: &str, now: Instant) -> Command {
        let esc = self.plan_run.as_ref().is_some_and(|r| r.esc);
        if esc {
            self.plan_run_stop(Stop::Esc);
            return Command::None;
        }
        if self.quiet_why(now).is_some() {
            return Command::None;
        }
        self.refresh_holder();
        if self.busy().is_some() {
            return Command::None;
        }
        if let Some(why) = self.plan_run_stale(id) {
            self.plan_run_stop(Stop::Stale(why));
            return Command::None;
        }
        if let Some(why) = self.chat_unavailable() {
            self.plan_run_stop(Stop::Unavailable(why));
            return Command::None;
        }
        if let Err(why) = &self.chat.bins {
            let why = why.clone();
            self.plan_run_stop(Stop::Unavailable(why));
            return Command::None;
        }
        // Its piece taken meanwhile (accepted, or now with a green try):
        // passed over, said in the log. A piece tried again after the usage
        // limit's pause may hold a try the limit left waiting for its
        // answer: it is not passed over (the chat's ask for that step
        // resumes the try and poses its request again).
        let again = self
            .plan_run
            .as_ref()
            .is_some_and(|r| r.spent.last().is_some_and(|(p, _)| p == id));
        let waits = again
            && self
                .snapshot
                .unit(id)
                .is_some_and(|u| u.held_up_by().next().is_some() && files::acceptable(u).is_none());
        // The program's start, its turn come while a piece before it is
        // still C: passed over, as the piece that moves last — no failure.
        if let Some(words) = self.plan_run_start_waits(id) {
            self.runlog.push(
                runlog::Kind::Cockpit,
                Some(id),
                words,
                None,
                runlog::Tone::Plain,
            );
            self.plan_run_next();
            return Command::None;
        }
        if !waits && !self.plan_run_pieces().iter().any(|p| p == id) {
            self.runlog.push(
                runlog::Kind::Cockpit,
                Some(id),
                format!("the plan run passes over {id}: it no longer waits for its Rust"),
                None,
                runlog::Tone::Plain,
            );
            self.plan_run_next();
            return Command::None;
        }
        // A new chat for the piece: the old one, if its process is still
        // there, ends (its requests and permissions with it); the message
        // starts the new one. The run's own New chat never stops the run.
        let (i, n) = self
            .plan_run
            .as_ref()
            .map_or((0, 0), |r| (r.at + 1, r.pieces.len()));
        self.chat_pause_over();
        if let Some(ChatEvent::Ended { gen }) = self
            .chat
            .new_chat_saying(now, &format!("— a new chat for {id} (piece {i} of {n}) —"))
        {
            self.chat_gen_ended(gen, now);
        }
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(id),
            format!("the plan run started a new chat for {id} (piece {i} of {n})"),
            None,
            runlog::Tone::Plain,
        );
        // Selected: the chat's context names it.
        self.select(Selection::Unit(id.to_string()));
        let tries_before: Vec<String> = self
            .snapshot
            .unit(id)
            .map(|u| {
                u.attempts
                    .iter()
                    .map(|a| a.record.id.clone())
                    .chain(u.driver_attempts.iter().map(|a| a.id.clone()))
                    .collect()
            })
            .unwrap_or_default();
        // The program's start has no test program: its Rust is the first
        // and only step.
        let steps = if self
            .snapshot
            .unit(id)
            .is_some_and(|u| u.program_start().is_some())
        {
            "it holds the program's start and has no test program (it is checked as the whole \
             program), so ask for its Rust only, as your steps say"
        } else {
            "make its test program first if it has none, then its Rust, as your steps say"
        };
        let text = format!(
            "Migrate {id}. The cockpit's plan run sent this message: {steps}. Ask for nothing \
             else; if it does not go green, say so and stop. If it goes green, say so and stop \
             too: this run accepts it by itself, so do not tell the person to accept it."
        );
        let context = self.context_block();
        let words_from = self.chat.transcript.mark();
        if let Err(why) = self.chat.send(&text, Some(&context), now) {
            self.plan_run_stop(Stop::Error(format!("the message could not be sent: {why}")));
            return Command::None;
        }
        let gen = self.chat.gen;
        self.chat_told_with_message();
        let (i, n) = match self.plan_run.as_mut() {
            Some(run) => {
                // Tried again after the usage limit's pause: its time and
                // usage go on adding up, and the tries it had before the
                // run's first message for it stay the ones that are not the
                // run's (a try the run made before the pause is its own).
                let again = run.spent.last().is_some_and(|(p, _)| p == id);
                run.gen = gen;
                run.sent = true;
                run.words_from = Some(words_from);
                run.sent_at = Some(now);
                run.chat_gone = false;
                if !again {
                    run.spent.push((id.to_string(), Spent::default()));
                    run.tries_before = tries_before;
                }
                run.turn_ended = false;
                run.confirmed.clear();
                run.act_open = false;
                run.act_trouble = None;
                run.act_bare = false;
                run.act_unread = false;
                run.trouble = None;
                run.turn_error = None;
                run.foreign = false;
                (run.at + 1, run.pieces.len())
            }
            None => return Command::None,
        };
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(id),
            format!("the plan run asked the chat to migrate {id} (piece {i} of {n})"),
            Some(&text),
            runlog::Tone::Plain,
        );
        Command::None
    }

    /// Confirm the held ask as the person's Run does — rebuilt from a fresh
    /// read, through the same gates — minus the dialog.
    fn plan_run_confirm(&mut self) -> Command {
        let Some(r) = self.plan_run.as_mut().and_then(|run| run.ask.take()) else {
            return Command::None;
        };
        let tag = r.tag().clone();
        let input = request_input(&r.pending);
        let fresh = self
            .chat_request(
                tag.gen,
                &tag.request_id,
                &tag.tool,
                &input,
                Some(&tag.model),
            )
            .map(|f| f.pending);
        let gate = fresh.and_then(|p| self.act_gate(&p).map(|()| p));
        match gate {
            Ok(mut p) => {
                if let Some(t) = p.chat.as_deref_mut() {
                    t.epoch = self.asks.epoch;
                }
                if let Some(run) = self.plan_run.as_mut() {
                    run.act_open = true;
                    run.spawning = Some(tag.request_id.clone());
                    run.confirmed.push(tag.tool.clone());
                }
                self.runlog.push(
                    runlog::Kind::Cockpit,
                    p.unit.as_deref(),
                    format!("the plan run confirmed: {}", r.words),
                    None,
                    runlog::Tone::Plain,
                );
                Command::Spawn(p)
            }
            Err(why) => {
                // Refused: the chat is told, and the run waits for its
                // turn's end; the piece is decided as usual.
                self.chat_deny(&tag.request_id, &refused(&why));
                self.chat_line(T::Bad, format!("refused: {why}"));
                if let Some(run) = self.plan_run.as_mut() {
                    run.trouble
                        .get_or_insert_with(|| format!("a request for it was refused: {why}"));
                }
                Command::None
            }
        }
    }

    /// The green try this run made for piece `id`, from the ledger as read:
    /// its test program validated, no try waiting for an answer, and a try
    /// ready for Accept that was not there before the run's message.
    fn plan_run_green_try(&self, id: &str) -> Option<String> {
        let run = self.plan_run.as_ref()?;
        let u = self.snapshot.unit(id)?;
        if u.held_up_by().next().is_some() || !u.rust_next() {
            return None;
        }
        files::acceptable(u)
            .filter(|a| !run.tries_before.iter().any(|b| b == a))
            .map(str::to_string)
    }

    /// The usage limit reached in the current piece's chat (`reset`: when
    /// it resets, seconds since the epoch, if said). A reset at most
    /// [`PAUSE_NEAR`] away: the run pauses — the chat ended as a new chat
    /// for a piece ends it, nothing sent — and goes on [`AFTER_RESET`]
    /// after it, the piece tried again first (not counted as not moved);
    /// a piece already green is decided as usual (its Accept needs no
    /// chat). A reset further away or not said: the run ends, saying when
    /// it resets and how to start again. Esc pressed: the run stops.
    fn plan_run_limit(&mut self, id: &str, reset: Option<i64>, now: Instant) {
        if self.plan_run.as_ref().is_some_and(|r| r.esc) {
            self.plan_run_stop(Stop::Esc);
            return;
        }
        let wall = self.runlog.wall_now();
        let wall_secs = wall
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let left = match reset.map(|r| r - wall_secs) {
            Some(left) if left <= PAUSE_NEAR.as_secs() as i64 => left.max(0) as u64,
            Some(left) => {
                let words = crate::chat::resets_words((left + 59) / 60);
                self.plan_run_stop(Stop::UsageLimit(Some(words)));
                return;
            }
            None => {
                self.plan_run_stop(Stop::UsageLimit(None));
                return;
            }
        };
        let wait = Duration::from_secs(left) + AFTER_RESET;
        let until = now + wait;
        // The clock time on the person's clock, when the zone is known.
        let at = self.runlog.offset().map(|o| {
            let mut hm = runlog::hms(wall + wait, Some(o));
            hm.truncate(5);
            hm
        });
        let pause = Pause {
            until,
            until_wall: wall + wait,
            at,
            left: left_words(until, now),
        };
        let words = format!(
            "the plan run paused: {LIMIT_REACHED} — it goes on {}",
            pause.goes_on()
        );
        // Its chat ends, as a new chat for a piece ends it: nothing of it
        // is left running while the run waits.
        self.chat_pause_over();
        if let Some(ChatEvent::Ended { gen }) = self.chat.end(
            now,
            chat_runtime::END_TERM_AFTER,
            chat_runtime::END_KILL_AFTER,
        ) {
            self.chat_gen_ended(gen, now);
        }
        self.chat_line(T::Warn, words.clone());
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(id),
            words,
            None,
            runlog::Tone::Warn,
        );
        let green = self.plan_run_green_try(id).is_some();
        if let Some(run) = self.plan_run.as_mut() {
            run.limit = None;
            run.pause = Some(pause);
            if !green {
                // Tried again first when the run goes on: its message not
                // sent yet, nothing of its step in hand.
                run.sent = false;
                run.words_from = None;
                run.sent_at = None;
                run.chat_gone = false;
                run.turn_ended = false;
                run.act_open = false;
                run.ask = None;
                run.spawning = None;
                run.confirmed.clear();
                run.error = None;
                run.act_trouble = None;
                run.act_bare = false;
                run.act_unread = false;
                run.trouble = None;
                run.turn_error = None;
                run.foreign = false;
            }
        }
        if green {
            self.plan_run_decide(id);
        }
    }

    /// The run's step while it waits for the usage limit's reset: the
    /// time left kept current, and at the time, the run goes on (the next
    /// step sends the piece's message to a new chat).
    fn plan_run_paused(&mut self, now: Instant) {
        let wall = self.runlog.wall_now();
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        if run.esc {
            self.plan_run_stop(Stop::Esc);
            return;
        }
        let Some(p) = run.pause.as_mut() else {
            return;
        };
        if !p.over(now, wall) {
            p.count_down(now, wall);
            return;
        }
        run.pause = None;
        let piece = run.piece().map(str::to_string);
        let words = "the plan run goes on after the pause";
        self.chat_line(T::Dim, words);
        self.runlog.push(
            runlog::Kind::Cockpit,
            piece.as_deref(),
            words,
            None,
            runlog::Tone::Plain,
        );
    }

    /// The current piece's result, from the ledger as read: green, or not
    /// moved with its reason.
    fn plan_run_decide(&mut self, id: &str) {
        if self.snapshot.unit(id).is_none() {
            self.plan_run_stop(Stop::Stale(format!("{id} is no longer in the plan")));
            return;
        }
        let made = self.plan_run_green_try(id);
        let Some(run) = self.plan_run.as_ref() else {
            return;
        };
        if made.is_none() {
            let reason = self.plan_run_reason(id);
            self.plan_run_not_moved(id, reason);
            return;
        }
        let tail = tail_of(&run.spent, id);
        // Accepting on: the green try the run made is accepted next, as
        // part of this piece's step (Esc stops after it).
        if let (RunChoice::Accept, Some(attempt)) = (run.choice, made) {
            if let Some(run) = self.plan_run.as_mut() {
                run.green.push(id.to_string());
                run.accepting = Some(Accepting {
                    attempt: attempt.clone(),
                    started: false,
                });
            }
            self.runlog.push(
                runlog::Kind::Cockpit,
                Some(id),
                format!(
                    "the plan run: {id} went green — the run accepts its try {}{tail}",
                    short_id(&attempt)
                ),
                None,
                runlog::Tone::Good,
            );
            self.plan_record_now();
            return;
        }
        if let Some(run) = self.plan_run.as_mut() {
            run.green.push(id.to_string());
            run.in_a_row.clear();
            run.not_judged_in_a_row.clear();
        }
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(id),
            format!("the plan run: {id} went green — it waits for your Accept{tail}"),
            None,
            runlog::Tone::Good,
        );
        self.plan_record_now();
        self.plan_run_go_on();
    }

    /// The newest Rust try of piece `id` this run made (not one of the
    /// tries before its message), newest by
    /// [`crate::model::UnitView::tries_newest_first`].
    fn plan_run_new_rust_try(&self, id: &str) -> Option<&crate::model::AttemptView> {
        let run = self.plan_run.as_ref()?;
        self.snapshot
            .unit(id)?
            .tries_newest_first()
            .into_iter()
            .find(|a| !run.tries_before.contains(&a.record.id))
    }

    /// The outcome of the newest test-program try of piece `id` this run
    /// made ([`harness_core::status::newest_driver_attempt`] among them).
    fn plan_run_new_test_outcome(&self, id: &str) -> Option<String> {
        let run = self.plan_run.as_ref()?;
        let made: Vec<AttemptRecord> = self
            .snapshot
            .unit(id)?
            .driver_attempts
            .iter()
            .filter(|a| !run.tries_before.contains(&a.id))
            .cloned()
            .collect();
        harness_core::status::newest_driver_attempt(&self.snapshot.ledger(), &made)
            .map(|a| a.outcome.clone())
    }

    /// The model's own reason for not moving piece `id`, made plain
    /// ([`plain_words`]), when it gave one: the piece stays C for lack of a
    /// test program (its answer), else the newest Rust try this run made
    /// ended blocked (that try's answer). `None` otherwise, or when its
    /// words cannot be read.
    fn plan_run_model_words(&self, id: &str) -> Option<String> {
        let u = self.snapshot.unit(id)?;
        let words = if u.no_test_possible() {
            u.no_test_reason.as_deref()?
        } else {
            self.plan_run_new_rust_try(id)
                .filter(|a| a.record.outcome == "blocked")?
                .blocked_reason
                .as_deref()?
        };
        Some(plain_words(words)).filter(|w| !w.is_empty())
    }

    /// Why the current piece did not go green, in one plain sentence: what
    /// the project says first (a try still waiting for an answer, a piece
    /// that stays C for lack of a test program, a Rust try this run made
    /// that the model answered it cannot translate — the model's words
    /// quoted), then its last act's outcome (a bare exit gives way to the
    /// outcome the act's try recorded), then the step's other trouble, then
    /// what was (not) made.
    fn plan_run_reason(&self, id: &str) -> String {
        let Some(run) = self.plan_run.as_ref() else {
            return String::new();
        };
        let Some(u) = self.snapshot.unit(id) else {
            return format!("{id} is no longer in the plan");
        };
        if run.chat_gone {
            return "the chat ended by itself before the piece was done".into();
        }
        let quote = || {
            self.plan_run_last_words()
                .map_or_else(String::new, |w| format!(" — it said: “{}”", quoted(&w)))
        };
        if self.rust_kept(id).is_some() {
            return KEPT_REASON.into();
        }
        if u.held_up_by().next().is_some() {
            return format!("{UNANSWERED_REASON}{}", quote());
        }
        if u.no_test_possible() {
            return format!("{NO_TEST_REASON}{}", it_said(u.no_test_reason.as_deref()));
        }
        if let Some(t) = self
            .plan_run_new_rust_try(id)
            .filter(|a| a.record.outcome == "blocked")
        {
            return format!(
                "{CANNOT_TRANSLATE_REASON}{}",
                it_said(t.blocked_reason.as_deref())
            );
        }
        if let Some(t) = run.act_trouble.clone() {
            // The command's exit alone: the try it made says more.
            let recorded = run
                .act_bare
                .then(|| match run.confirmed.last().map(String::as_str) {
                    Some("harness_gen_driver") => self
                        .plan_run_new_test_outcome(id)
                        .and_then(|o| outcome_reason("its test program", &o)),
                    Some("harness_migrate") => self
                        .plan_run_new_rust_try(id)
                        .and_then(|a| outcome_reason("its Rust", &a.record.outcome)),
                    _ => None,
                });
            let t = recorded.flatten().unwrap_or(t);
            return match run.act_unread {
                true => format!("{t}; {ENDED_UNREAD}"),
                false => t,
            };
        }
        if let Some(t) = run.trouble.clone() {
            return t;
        }
        if run.confirmed.is_empty() {
            return format!("{NOTHING_ASKED_REASON}{}", quote());
        }
        if u.rust_next() {
            "its Rust did not pass the checks".into()
        } else {
            "its test program was not made".into()
        }
    }

    /// Piece `id`'s Rust is kept, not judged yet
    /// ([`harness_core::not_judged`]): what for; `None` when it is not kept.
    fn rust_kept(&self, id: &str) -> Option<KeptFor> {
        let waiting = &self.snapshot.unit(id)?.waiting;
        let why = waiting.iter().find_map(|w| w.not_judged.as_deref())?;
        Some(KeptFor::of(why))
    }

    /// The current piece is not moved, for `reason`: kept, logged, and the
    /// run goes on — unless it is the third in a row (the breaker) or Esc
    /// was pressed.
    fn plan_run_not_moved(&mut self, id: &str, reason: String) {
        if let Some(words) = self.plan_run_last_words() {
            self.runlog.push(
                runlog::Kind::Chat,
                Some(id),
                format!(
                    "the chat's last words on {id}: “{}”",
                    cut_words(&words, LAST_WORDS_MAX)
                ),
                None,
                runlog::Tone::Plain,
            );
        }
        if let Some(words) = self.plan_run_model_words(id) {
            self.runlog.push(
                runlog::Kind::Chat,
                Some(id),
                format!(
                    "the model's reason for {id}: “{}”",
                    cut_words(&words, LAST_WORDS_MAX)
                ),
                None,
                runlog::Tone::Plain,
            );
        }
        let kept = self.rust_kept(id);
        let mut three = None;
        let mut tail = String::new();
        if let Some(run) = self.plan_run.as_mut() {
            tail = tail_of(&run.spent, id);
            run.green.retain(|g| g != id);
            run.not_moved.push((id.to_string(), reason.clone()));
            if let Some(why) = kept {
                run.in_a_row.clear();
                run.not_judged_in_a_row.push((id.to_string(), why));
                three = last_three(&run.not_judged_in_a_row).map(Stop::ThreeNotJudged);
            } else {
                run.not_judged_in_a_row.clear();
                run.in_a_row.push(id.to_string());
                three = last_three(&run.in_a_row).map(Stop::ThreeInARow);
            }
        }
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(id),
            format!("the plan run: {id} was not moved — {reason}{tail}"),
            None,
            runlog::Tone::Warn,
        );
        self.plan_record_now();
        if let Some(three) = three {
            self.plan_run_stop(three);
            return;
        }
        self.plan_run_go_on();
    }

    /// What the current piece's chat said last, made plain ([`plain_words`]),
    /// when it said anything since the run sent the piece its message.
    fn plan_run_last_words(&self) -> Option<String> {
        let mark = self.plan_run.as_ref()?.words_from?;
        let words = plain_words(&self.chat.transcript.last_words(mark)?);
        (!words.is_empty()).then_some(words)
    }

    /// The piece is decided: the run stops if Esc was pressed, else goes on
    /// to the next piece.
    fn plan_run_go_on(&mut self) {
        if self.plan_run.as_ref().is_some_and(|r| r.esc) {
            self.plan_run_stop(Stop::Esc);
            return;
        }
        self.plan_run_next();
    }

    /// Why the current piece of the run on, or of the last run, was not
    /// moved: its card's line, until it has accepted Rust.
    pub fn plan_run_not_moved_reason(&self, id: &str) -> Option<&str> {
        let list = match &self.plan_run {
            Some(run) => &run.not_moved,
            None => &self.last_not_moved,
        };
        list.iter()
            .rev()
            .find(|(p, _)| p == id)
            .map(|(_, why)| why.as_str())
    }

    /// The card's line for a piece the run on, or the last run, did not
    /// move: `The last plan run did not move it: <reason> (8 min 46 s,
    /// $5.42)`. A reason that spoke of an unfinished try says so only while
    /// the piece still has one.
    pub fn plan_run_not_moved_line(&self, id: &str) -> Option<String> {
        let why = self.plan_run_not_moved_reason(id)?;
        // The stored reason is the run's; the card speaks of the piece as
        // it is now: a try since dropped or answered is not "unfinished".
        let waits = self
            .snapshot
            .unit(id)
            .is_some_and(|u| u.held_up_by().next().is_some());
        let why = if waits {
            why.to_string()
        } else {
            without_unfinished_try(why)
        };
        let spent = match &self.plan_run {
            Some(run) => &run.spent,
            None => &self.last_spent,
        };
        Some(format!(
            "The last plan run did not move it: {why}{}",
            tail_of(spent, id)
        ))
    }

    /// The card's line for the piece in hand when the last run was stopped
    /// while the project could not be read, for as long as it cannot be: once
    /// it is read, the project says what came of it.
    pub fn plan_run_not_known_line(&self, id: &str) -> Option<&'static str> {
        let theirs = self.last_not_known.as_deref() == Some(id) && self.plan_run.is_none();
        (theirs && self.unread().is_some())
            .then_some("The last plan run was stopped before it could read what came of it.")
    }

    /// On to the next piece, or the run's end.
    fn plan_run_next(&mut self) {
        let Some(run) = self.plan_run.as_mut() else {
            return;
        };
        run.at += 1;
        run.sent = false;
        run.words_from = None;
        run.sent_at = None;
        run.chat_gone = false;
        run.turn_ended = false;
        run.act_open = false;
        run.ask = None;
        run.spawning = None;
        run.confirmed.clear();
        run.tries_before.clear();
        run.error = None;
        run.act_trouble = None;
        run.act_bare = false;
        run.act_unread = false;
        run.trouble = None;
        run.turn_error = None;
        run.foreign = false;
        run.accepting = None;
        run.limit = None;
        if run.at >= run.pieces.len() {
            self.plan_run_end();
        }
    }

    /// Past the last piece: a run that chose Accept re-checks every piece
    /// not yet checked on the program as it now stands, when the cockpit
    /// says some need it (the tool row's own Re-check) — whether this run
    /// accepted a piece itself or not, so pieces due from before the run
    /// are re-checked too; a run with the other choice re-checks nothing.
    /// Else the end.
    fn plan_run_end(&mut self) {
        let accept = self
            .plan_run
            .as_ref()
            .is_some_and(|r| r.choice == RunChoice::Accept);
        let behind = if accept {
            self.behind_pieces()
        } else {
            Vec::new()
        };
        if behind.is_empty() {
            self.plan_run_finish_or_done(None);
            return;
        }
        self.runlog.push(
            runlog::Kind::Cockpit,
            None,
            format!(
                "the plan run: {} not yet checked on the program as it now stands — the run \
                 re-checks {}",
                named(&behind),
                if behind.len() == 1 { "it" } else { "them" }
            ),
            None,
            runlog::Tone::Plain,
        );
        if let Some(run) = self.plan_run.as_mut() {
            run.recheck = Some(Recheck {
                pieces: behind,
                started: false,
            });
        }
    }

    /// The run's own Accept of the current piece's green try: started once
    /// quiet with the chat idle, through every gate a person's Accept
    /// passes (minus the dialog); decided from the ledger as read once it
    /// ended.
    fn plan_run_accept_step(&mut self, id: &str, now: Instant) -> Command {
        let Some(acc) = self.plan_run.as_ref().and_then(|r| r.accepting.clone()) else {
            return Command::None;
        };
        if !acc.started {
            // Esc pressed before the Accept began: it is not begun — the
            // person asked the run to stop, so its green try waits for
            // their own Accept (an Accept already running finishes).
            if self.plan_run.as_ref().is_some_and(|r| r.esc) {
                self.plan_run_stop(Stop::Esc);
                return Command::None;
            }
            if self.chat.turn || self.quiet_why(now).is_some() {
                return Command::None;
            }
            let gated = self
                .act_argv(Act::Accept, Some(id), Some(&acc.attempt), None)
                .and_then(|p| {
                    // Exactly `promote <piece> <its try>`: never --replace,
                    // never another try.
                    if p.attempt.as_deref() != Some(acc.attempt.as_str())
                        || p.unit.as_deref() != Some(id)
                        || p.argv.iter().any(|a| a == "--replace")
                    {
                        return Err(format!(
                            "{id} already has Rust accepted — its try {} is not accepted over it \
                             by a run",
                            short_id(&acc.attempt)
                        ));
                    }
                    self.act_gate(&p).map(|()| p)
                });
            return match gated {
                Ok(p) => {
                    if let Some(run) = self.plan_run.as_mut() {
                        run.ended_unread = false;
                        if let Some(a) = run.accepting.as_mut() {
                            a.started = true;
                        }
                    }
                    self.runlog.push(
                        runlog::Kind::Cockpit,
                        Some(id),
                        format!("the plan run confirmed: {}", p.label),
                        None,
                        runlog::Tone::Plain,
                    );
                    Command::Spawn(p)
                }
                Err(why) => {
                    // Its green try is kept and waits for the person.
                    if let Some(run) = self.plan_run.as_mut() {
                        run.accepting = None;
                    }
                    self.plan_run_not_moved(
                        id,
                        format!(
                            "the run could not accept it: {why} — its green try waits for your \
                             Accept"
                        ),
                    );
                    Command::None
                }
            };
        }
        // It ended: decided once the read after it landed.
        if self.load_request.is_some() || self.loading {
            return Command::None;
        }
        let accepted = self.snapshot.unit(id).is_some_and(|u| {
            matches!(
                u.unit.status,
                harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
            ) && u.attempt(&acc.attempt).is_some_and(|a| a.record.promoted)
        });
        let ended = self.last.clone().unwrap_or_default() + &self.plan_run_ended_unread("; ");
        if let Some(run) = self.plan_run.as_mut() {
            run.accepting = None;
        }
        if !accepted {
            self.plan_run_not_moved(
                id,
                format!("its Accept did not hold — its try is kept ({ended})"),
            );
            return Command::None;
        }
        let mut tail = String::new();
        if let Some(run) = self.plan_run.as_mut() {
            tail = tail_of(&run.spent, id);
            run.green.retain(|g| g != id);
            run.accepted.push(id.to_string());
            run.in_a_row.clear();
            run.not_judged_in_a_row.clear();
        }
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(id),
            format!("the plan run: {id} is accepted — its Rust is in the program{tail}"),
            None,
            runlog::Tone::Good,
        );
        self.plan_record_now();
        self.plan_run_go_on();
        Command::None
    }

    /// `lead` and [`ENDED_UNREAD`] when the run's own command that ended last
    /// ended with neither its yes (exit 0) nor its no while the project could
    /// not be read; else nothing.
    fn plan_run_ended_unread(&self, lead: &str) -> String {
        let neither = !matches!(self.ended_with(), Some(0 | RED));
        match self.plan_run.as_ref() {
            Some(run) if run.ended_unread && neither => format!("{lead}{ENDED_UNREAD}"),
            _ => String::new(),
        }
    }

    /// The exit status of the command that ran last, once it has ended by
    /// itself.
    pub(super) fn ended_with(&self) -> Option<i32> {
        let run = self.run.as_ref().filter(|_| !self.running)?;
        match run.status.as_ref()? {
            (code, None) => *code,
            _ => None,
        }
    }

    /// The end's Re-check: started once quiet with the chat idle, through
    /// its gates; its result said in the end line.
    fn plan_run_recheck_step(&mut self, now: Instant) -> Command {
        let Some(rc) = self.plan_run.as_ref().and_then(|r| r.recheck.clone()) else {
            return Command::None;
        };
        let esc = self.plan_run.as_ref().is_some_and(|r| r.esc);
        // Nothing is left to re-check (they were re-checked elsewhere, in a
        // terminal, while the run waited): the end goes on as it does when
        // none is due.
        if !rc.started && self.behind_pieces().is_empty() {
            if let Some(run) = self.plan_run.as_mut() {
                run.recheck = None;
            }
            self.plan_run_end();
            return Command::None;
        }
        if !rc.started {
            if esc {
                let words = self.recheck_to_do("you pressed Esc");
                self.plan_run_done(Some(words));
                return Command::None;
            }
            if self.chat.turn || self.quiet_why(now).is_some() {
                return Command::None;
            }
            let gated = self
                .act_argv(Act::RecheckBehind, None, None, None)
                .and_then(|p| self.act_gate(&p).map(|()| p));
            return match gated {
                Ok(p) => {
                    if let Some(run) = self.plan_run.as_mut() {
                        run.ended_unread = false;
                        if let Some(r) = run.recheck.as_mut() {
                            r.started = true;
                        }
                    }
                    self.runlog.push(
                        runlog::Kind::Cockpit,
                        None,
                        format!("the plan run confirmed: {}", p.label),
                        None,
                        runlog::Tone::Plain,
                    );
                    Command::Spawn(p)
                }
                Err(why) => {
                    let words = self.recheck_to_do(&why);
                    self.plan_run_done(Some(words));
                    Command::None
                }
            };
        }
        if self.load_request.is_some() || self.loading {
            return Command::None;
        }
        let red: Vec<String> = rc
            .pieces
            .iter()
            .filter(|id| {
                self.snapshot
                    .unit(id)
                    .is_some_and(|u| u.report.verdict.green == Some(false))
            })
            .cloned()
            .collect();
        let exit = self
            .run
            .as_ref()
            .and_then(|r| r.exit.clone())
            .unwrap_or_default();
        let words = if !red.is_empty() {
            (
                format!(
                    "The last re-check found {} red on the program as it now stands — open {} \
                     and read why.",
                    named(&red),
                    if red.len() == 1 { "it" } else { "them" }
                ),
                false,
            )
        } else if exit == "exit 1"
            && !self.behind_not_checkable().is_empty()
            && self.behind_pieces().is_empty()
        {
            // Every piece it took is checked; the rest it passed over.
            let waits = self.behind_not_checkable();
            (
                format!(
                    "The last re-check is green for {}; {} {} for you before {} can be checked \
                     again: open {} and read why.",
                    named(&rc.pieces),
                    named(&waits),
                    if waits.len() == 1 { "waits" } else { "wait" },
                    if waits.len() == 1 { "it" } else { "they" },
                    if waits.len() == 1 { "it" } else { "them" },
                ),
                false,
            )
        } else if exit != "exit 0" {
            (
                format!(
                    "The last re-check did not finish: {exit}{} — read the log (L), then choose \
                     {} in the tool row's menu.",
                    self.plan_run_ended_unread("; "),
                    menu::recheck_behind_label(rc.pieces.len())
                ),
                false,
            )
        } else {
            (
                format!(
                    "The last re-check is green: {} {} checked on the program as it now stands.",
                    named(&rc.pieces),
                    if rc.pieces.len() == 1 { "is" } else { "are" }
                ),
                true,
            )
        };
        if words.1 {
            self.plan_run_finish_or_done(Some(words));
        } else {
            self.plan_run_done(Some(words));
        }
        Command::None
    }

    /// The end line's words when the end's Re-check could not run: still to
    /// do, and how.
    fn recheck_to_do(&self, why: &str) -> (String, bool) {
        let n = self
            .plan_run
            .as_ref()
            .and_then(|r| r.recheck.as_ref())
            .map_or(0, |r| r.pieces.len());
        (
            format!(
                "The re-check of the pieces not yet checked is still to do ({why}) — choose {} in \
                 the tool row's menu.",
                menu::recheck_behind_label(n.max(1))
            ),
            false,
        )
    }

    /// The run's end: how many went green (or were accepted), which were
    /// not moved, and the end's Re-check (its words, green or not).
    fn plan_run_done(&mut self, recheck: Option<(String, bool)>) {
        self.plan_run_done_with(recheck, Vec::new(), None);
    }

    /// [`App::plan_run_done`], the end's steps' sentences (`said`) after
    /// the re-check's, the state they leave (`state`: good, bad) giving the
    /// end line its colour.
    fn plan_run_done_with(
        &mut self,
        recheck: Option<(String, bool)>,
        said: Vec<String>,
        state: Option<bool>,
    ) {
        let Some(run) = self.plan_run.take() else {
            return;
        };
        let count = match run.choice {
            RunChoice::Accept => in_rust_words(run.accepted.len()),
            RunChoice::LeaveAccepting => green_words(run.green.len()),
        };
        let totals = totals_words(&run.spent).map_or_else(String::new, |t| format!(" in {t}"));
        let mut line = format!(
            "The plan run is done{totals}: {}",
            counted(&count, &run.not_moved)
        );
        // Good only where nothing was left: the program written, or a run whose
        // end had no more steps than its re-check.
        let red = recheck.as_ref().is_some_and(|(_, g)| !*g) || state == Some(false);
        let tone = match red {
            true => runlog::Tone::Warn,
            false if said.is_empty() || state == Some(true) => runlog::Tone::Good,
            false => runlog::Tone::Plain,
        };
        if let Some((words, _)) = &recheck {
            line.push(' ');
            line.push_str(words);
        }
        for words in &said {
            line.push(' ');
            line.push_str(words);
        }
        self.plan_record_ended(&run, false, &line, &said);
        let esc = run.esc;
        self.last_not_moved = run.not_moved;
        self.last_spent = run.spent;
        self.last = Some(line.clone());
        self.last_stopped = false;
        self.last_bad = state == Some(false);
        self.last_good = state == Some(true);
        self.last_waiting = false;
        self.runlog
            .push(runlog::Kind::Cockpit, None, line.clone(), None, tone);
        self.say(line);
        // Its report opens by itself, unless the person's Esc ended it.
        if !esc {
            self.plan_report_by_itself();
        }
    }

    /// Stop the run, if one is on: the piece selected, one line saying what
    /// happened and the way out. An ask it held goes to the request line,
    /// as any other.
    pub(crate) fn plan_run_stop(&mut self, why: Stop) {
        let Some(mut run) = self.plan_run.take() else {
            return;
        };
        let piece = run
            .piece()
            .or_else(|| run.pieces.last().map(String::as_str))
            .unwrap_or_default()
            .to_string();
        if let Some(r) = run.ask.take() {
            self.chat_line(T::Warn, format!("asks: {}", r.words));
            self.asks.requests.push_back(r);
            if self.asks.requests.len() == 1 {
                self.asks.show_next(self.now);
            }
        }
        // While the project cannot be read: what is known of the step in hand
        // all the same is counted, and the stop's way out, a new run, is not
        // offered.
        let unread = self.plan_run_stopped_unread(&mut run);
        let what = match &unread {
            Some(_) => without_space_endings(&why.sentence()),
            None => why.sentence(),
        };
        let at = match totals_words(&run.spent) {
            Some(t) => format!("{piece} after {t}"),
            None => piece.clone(),
        };
        let mut line = match run.choice {
            RunChoice::Accept => {
                let mut line = format!(
                    "The plan run stopped at {at}: {what}. {}",
                    counted(
                        &capitalized(&accepted_words(run.accepted.len())),
                        &run.not_moved
                    )
                );
                // A green try whose Accept never started waits for the
                // person's.
                if run.accepting.as_ref().is_some_and(|a| !a.started) && !run.green.is_empty() {
                    line.push_str(&format!(
                        " {} went green and waits for your Accept.",
                        named(&run.green)
                    ));
                }
                line
            }
            RunChoice::LeaveAccepting => format!(
                "The plan run stopped at {at}: {what}. {}",
                counted(&capitalized(&green_words(run.green.len())), &run.not_moved)
            ),
        };
        if let Some(words) = &unread {
            line.push(' ');
            line.push_str(words);
        }
        self.plan_record_ended(&run, true, &line, &[]);
        self.last_not_moved = run.not_moved;
        self.last_not_known = run.not_known;
        self.last_spent = run.spent;
        self.last = Some(line.clone());
        self.last_stopped = true;
        self.last_waiting = false;
        self.runlog.push(
            runlog::Kind::Cockpit,
            Some(&piece),
            line.clone(),
            None,
            runlog::Tone::Warn,
        );
        if !matches!(why, Stop::Quit | Stop::LeftScreen) && self.snapshot.unit(&piece).is_some() {
            self.select(Selection::Unit(piece));
        }
        match unread {
            // The status line has it ("Ready. Last: …", cut in a narrow
            // window) and the log has it whole: no notice over the line that
            // says the project cannot be read.
            Some(_) => {
                self.notice = None;
                // A Continue of the piece in hand waited with the run: it does
                // not start by itself now.
                self.chat_asks_instead(self.screen_now(), super::asks::RUN_STOPPED);
            }
            None => self.say(line.clone()),
        }
        // The chat hears what it is owed, as it does with no run on.
        self.chat_told_unread();
        // A stop the run decided itself opens its report; never the
        // person's own.
        if why.by_the_run() {
            self.plan_report_by_itself();
        }
        // Three in a row: the cockpit checks this computer, and the stop's
        // words say what it found once it has ([`super::checkup`]).
        if matches!(why, Stop::ThreeInARow(_)) {
            self.checkup = Some(super::checkup::CheckUp::new(line, what));
        }
    }

    /// What a stop of `run` adds while the project cannot be read (`None`
    /// when it can): what is known of the end's step in hand, that the project
    /// could not be read and why, and what is not known. The run's own
    /// command has the word where it holds one: an Accept that ended with exit
    /// 0 is counted as accepted. Else the piece in hand is in no count.
    fn plan_run_stopped_unread(&self, run: &mut PlanRun) -> Option<String> {
        let why = self.unread_line()?;
        let exit = self.ended_with();
        // Said once, of the stop.
        run.ended_unread = false;
        let mut words = Vec::new();
        let mut not_known = None;
        if let Some(f) = &run.finishing {
            let (said, unknown) = self.plan_run_finish_unread(run, f);
            words.extend(said);
            not_known = unknown.map(str::to_string);
        } else if let Some(r) = &run.recheck {
            match exit.filter(|_| r.started) {
                _ if !r.started => words.push("The last re-check was not started.".into()),
                // The names are the run's own: what it started the re-check
                // for, listed at a good read (`plan_run_end`).
                Some(0) => words.push(format!(
                    "The last re-check was green for {}.",
                    named(&r.pieces)
                )),
                // Exit 10 says that a piece is red. Which one, only the
                // command's own line does ("verify: u-b (2 of 3)"): it stops
                // at the first that is red.
                Some(RED) => {
                    let on = self.run.as_ref().and_then(|r| r.narrator.sweep_at());
                    words.push(match on {
                        Some(on) => format!("The last re-check found {on} red."),
                        None => "The last re-check found a piece red: read the log (L).".into(),
                    });
                }
                _ => not_known = Some("the last re-check".into()),
            }
        } else if let Some(id) = run.piece().map(str::to_string) {
            match &run.accepting {
                // Its green try was read before the project could not be: it
                // waits for the person's Accept, as any stop says.
                Some(a) if !a.started => {}
                Some(_) => {
                    run.green.retain(|g| *g != id);
                    if exit == Some(0) {
                        run.accepted.push(id);
                    } else {
                        run.not_known = Some(id.clone());
                        not_known = Some(id);
                    }
                }
                None if run.sent => {
                    run.not_known = Some(id.clone());
                    not_known = Some(id);
                }
                None => {}
            }
        }
        words.push(unread_then(&why, not_known.as_deref()));
        Some(words.join(" "))
    }
}

/// The last sentence of a stop while the project could not be read (`why`),
/// with what came of nobody knows what, if anything.
pub(super) fn unread_then(why: &str, not_known: Option<&str>) -> String {
    let why = why.trim_end_matches('.');
    match not_known {
        Some(what) => format!(
            "The project could not be read then ({why}); what came of {what} was not known."
        ),
        None => format!("The project could not be read then ({why})."),
    }
}

pub(super) mod finish;

#[cfg(test)]
mod tests;
