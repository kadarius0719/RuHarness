//! Tries that wait (docs/SCHEMAS.md "Tries set aside"): an attempt record
//! whose `outcome` is `in-progress`, of either stage, and the hand-off it
//! stopped at — read from the record, never from "the newest request without
//! a response", so a stray request file cannot hold a piece waiting or name
//! the wrong answer file. And the way out of one nobody answers: `harness
//! drop-try` sets it aside under `units/<id>/dropped/`, where no reader looks
//! for tries or for pending requests.

use crate::attempts::{self, AttemptRecord};
use crate::error::Error;
use crate::ledger::Ledger;
use crate::traits::{CompletionRequest, CompletionResponse};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// `migration/units/<unit>/dropped/`: the tries set aside. No reader of
/// attempts (`attempts/`, `driver-attempts/`) or of hand-offs (`traces/`,
/// `driver-traces/`) looks here; each try is one folder, its record folder
/// moved whole, with its unanswered request(s) under [`UNANSWERED_DIR`].
pub const DROPPED_DIR: &str = "dropped";
/// `dropped/<id>/unanswered/`: the request file(s) the try waited on.
pub const UNANSWERED_DIR: &str = "unanswered";
/// When a command that goes on with a kept answer ([`crate::not_judged`])
/// asks a model, for after "`…` judges it, and": the judge's no is followed
/// by a repair. The answer is gone on with whatever its question would say
/// today, for as long as the piece's C is the same ([`kept_for`]). The one
/// way every line says it.
pub const KEPT_ASKS_ONLY: &str = "asks a model only if the judge says no to it";
/// How many entries of a traces folder are looked at.
const MAX_SCAN: usize = 65_536;

/// A try in progress and the hand-off it waits on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingTry {
    /// Its record.
    pub record: AttemptRecord,
    /// The folder its record lives in (`attempts/<id>/` or
    /// `driver-attempts/<id>/`).
    pub dir: PathBuf,
    /// The traces folder its hand-offs are posed in ([`traces_dir`]).
    pub traces: PathBuf,
    /// The key of the request it waits on, when one is found there
    /// ([`waiting_request`]).
    pub request: Option<String>,
    /// The time of its record's file, to show how long it has waited. Nothing
    /// is decided by it: a copy of the project gives it another one.
    pub written: Option<SystemTime>,
    /// Why the judge could say nothing of its last answer, when that is why
    /// it is in progress with no question open: the answer is kept
    /// ([`crate::not_judged`]).
    pub not_judged: Option<String>,
    /// Why no command goes on with that kept answer any more, though it is
    /// of today's C ([`beyond`]).
    pub beyond: Option<&'static str>,
    /// Its question was answered and nobody judged the answer: its run was cut
    /// short while it did, or is still doing so, or nobody asked for it. The
    /// command that goes on with it judges it, while the C is the same
    /// ([`waiting_of`]).
    pub unjudged: bool,
}

/// What became of a try that never finished, once another try for the same C
/// took its place ([`left`]). Nothing waits for it any more; its files stay
/// where they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    /// The same was asked again in other words. An answer to the older one
    /// would still be judged.
    Replaced,
    /// Another try's result was accepted, and nobody answered its question.
    Unanswered,
    /// The same of a try that was cut short before it asked one.
    Unfinished,
}

impl Left {
    /// In a word, where a try's outcome stands.
    pub fn word(self) -> &'static str {
        match self {
            Left::Replaced => "replaced",
            Left::Unanswered => "left unanswered",
            Left::Unfinished => "left unfinished",
        }
    }

    /// In words, after the try was named.
    pub fn words(self) -> &'static str {
        match self {
            Left::Replaced => {
                "its question was replaced by a newer one; an answer to it would still be judged"
            }
            Left::Unanswered => {
                "its question was left unanswered: another try was accepted, and nothing waits \
                 for it"
            }
            Left::Unfinished => {
                "it was left unfinished: another try was accepted, and nothing waits for it"
            }
        }
    }
}

/// What became of `w`, a try with no answer to judge, once a try of `others`
/// (its piece's) for the same C came after it, by the numbers both records
/// hold ([`AttemptRecord::step`]): one that was accepted, or, for a first
/// question, one asked for in the same way, by the same model, in other
/// words. Of two from before those numbers were kept, only an accepted one is
/// known to have taken its place, and not that of a question to change what
/// is in use.
fn left<'a>(w: &WaitingTry, others: impl Iterator<Item = &'a AttemptRecord>) -> Option<Left> {
    let r = &w.record;
    if w.unjudged || w.not_judged.is_some() {
        return None;
    }
    let of_its_question = attempts::sample_base(&r.id);
    let same_c = |o: &&AttemptRecord| {
        let same_question = attempts::sample_base(&o.id) == of_its_question;
        (!same_question || attempts::sample_of(&o.id) > attempts::sample_of(&r.id))
            && o.stage == r.stage
            && o.unit_source == r.unit_source
    };
    let changes_what_is_in_use = || {
        r.seeded_from.is_some()
            || (w.request.as_deref())
                .and_then(|key| crate::traces::load_pending(&w.traces, key).ok())
                .is_some_and(|asked| asked.user.contains(DRIVER_IN_USE_HEADER))
    };
    let asked_the_same_way = |o: &AttemptRecord| {
        (&o.provider, &o.model, &o.requester) == (&r.provider, &r.model, &r.requester)
            && (&o.seeded_from, &o.steer_note) == (&r.seeded_from, &r.steer_note)
    };
    let others: Vec<&AttemptRecord> = others.filter(same_c).collect();
    let accepted = |o: &&AttemptRecord| {
        o.promoted && (o.step > r.step || r.step == 0 && !changes_what_is_in_use())
    };
    if others.iter().any(accepted) {
        return Some(match w.request {
            Some(_) => Left::Unanswered,
            None => Left::Unfinished,
        });
    }
    let first_question = (w.request.as_deref())
        .is_some_and(|key| r.turns.is_empty() && attempts::first_request_of(r, key));
    (first_question && (others.iter()).any(|o| asked_the_same_way(o) && o.began > r.step))
        .then_some(Left::Replaced)
}

/// The tries of a piece that never finished and that nothing waits for ([`Left`]), by
/// id, from its records of both stages.
pub fn left_of(
    ledger: &Ledger,
    attempts: &[AttemptRecord],
    driver: &[AttemptRecord],
) -> Vec<(WaitingTry, Left)> {
    in_progress_of(ledger, attempts, driver)
        .into_iter()
        .filter_map(|w| left(&w, attempts.iter().chain(driver)).map(|left| (w, left)))
        .collect()
}

/// The tries whose answer is kept, for the C `c_now` and by the test program
/// `driver_now`, and which read as nothing that waits, since a later try has
/// finished ([`finished_since`]): nobody ever judged that answer, and the
/// command that does still judges it.
pub fn passed_over(
    ledger: &Ledger,
    attempts: &[AttemptRecord],
    (c_now, driver_now): (&str, &str),
) -> Vec<WaitingTry> {
    in_progress_of(ledger, attempts, &[])
        .into_iter()
        .filter(|w| {
            w.not_judged.is_some()
                && w.record.unit_source == c_now
                && beyond(&w.record, driver_now).is_none()
                && finished_since(ledger, &w.record, attempts)
                && kept_pairs(ledger, &w.record).is_some()
        })
        .collect()
}

/// The header of the section that shows, in the question for a stronger test
/// program, the one in use (harness-llm's `missed_bugs` writes it). The C a
/// question quotes stands on lines of its own kind, so it cannot imitate it.
pub const DRIVER_IN_USE_HEADER: &str = "\n[DRIVER IN USE]\n";

impl WaitingTry {
    /// A test program's try (`stage: driver`), not a try at the Rust.
    pub fn is_driver(&self) -> bool {
        self.record.stage.as_deref() == Some(attempts::DRIVER_STAGE)
    }

    /// Whether the piece goes no further before this try does. One at its
    /// Rust: always. One at its test program: only while a new test program
    /// is what comes next; the one in place that counts today (measured
    /// again since the question was asked, say), or that is measured again
    /// first, waits for no other. The one rule of `run` and the cockpit.
    pub fn holds_up(&self, new_test_program_next: bool) -> bool {
        !self.is_driver() || new_test_program_next
    }

    /// `<traces>/<key>.request.json` of the request it waits on.
    pub fn request_path(&self) -> Option<PathBuf> {
        self.request
            .as_ref()
            .map(|k| self.traces.join(format!("{k}.request.json")))
    }

    /// `<traces>/<key>.response.json`: the answer file it waits for.
    pub fn response_path(&self) -> Option<PathBuf> {
        self.request
            .as_ref()
            .map(|k| crate::traces::response_path(&self.traces, k))
    }

    /// The command that goes on with it, as a person types it: with the
    /// provider and the model it was made with, and the note of a try that
    /// began from one, since each is part of which try it is; and with
    /// `--retry` when it is a second or later sample of its question, which
    /// no command goes on with otherwise. A repair of files accepted once
    /// ([`attempts::repair_note_by`]) is gone on with by the plain command.
    /// For a kept answer ([`Self::not_judged`]) it is judged first
    /// ([`KEPT_ASKS_ONLY`]).
    pub fn goes_on_with(&self, tool: Option<&str>) -> String {
        let r = &self.record;
        let request = (self.request.as_deref().filter(|_| self.is_driver()))
            .and_then(|key| crate::traces::load_pending(&self.traces, key).ok());
        let retry = attempts::sample_base(&r.id) != r.id;
        command_of(r, request.as_ref(), tool, retry)
    }

    /// The piece needs a new test program before its Rust: a kept answer that
    /// began from an earlier try is beyond every command then ([`beyond`]).
    pub fn after_a_new_test_program(mut self) -> WaitingTry {
        if self.record.seeded_from.is_some() {
            self.beyond = self.beyond.or(Some(
                "it began from an earlier try, and the piece needs a new test program first",
            ));
        }
        self
    }

    /// The command that sets it aside ([`drop_try`]), as a person types it.
    pub fn drop_with(&self, tool: Option<&str>) -> String {
        use crate::runtime_view::shell_quote as q;
        let r = &self.record;
        let cmd = format!("drop-try {} --attempt={}", q(&r.unit), q(&r.id));
        crate::text::safe_line(&crate::runtime_view::command_line(&cmd, tool))
    }

    /// What becomes of its kept answer, as the end of a sentence: the
    /// command that judges it and when that asks a model, or, where none
    /// goes on with it any more, why and the command that sets it aside.
    /// `at` is where a command is typed (" in a terminal"), said by a screen.
    pub fn kept_way(&self, tool: Option<&str>, at: &str) -> String {
        match self.beyond {
            None => format!(
                "`{}`{at} judges it, and {KEPT_ASKS_ONLY}",
                self.goes_on_with(tool)
            ),
            Some(why) => format!(
                "no command judges it any more, since {why}: `{}`{at} sets it aside, and the \
                 piece's next try asks a model anew",
                self.drop_with(tool)
            ),
        }
    }

    /// Input and output tokens its turns recorded, when any did (an
    /// `external` hand-off records none).
    pub fn tokens(&self) -> Option<u64> {
        let known: Vec<u64> = self
            .record
            .turns
            .iter()
            .flat_map(|t| [t.input_tokens, t.output_tokens])
            .flatten()
            .collect();
        (!known.is_empty()).then(|| known.iter().sum())
    }
}

/// The command that asks `record`'s question again, as a person types it:
/// the finished try's own, with `--retry`. `request` is one of its
/// questions, where it can be read.
pub fn ask_again(
    record: &AttemptRecord,
    request: Option<&CompletionRequest>,
    tool: Option<&str>,
) -> String {
    command_of(record, request, tool, true)
}

/// The command `r` was made with, spelled from the record and, for a test
/// program, one of its questions: one that was to take the place of a test
/// program in use was asked for with `--promote`, and so is a repair of one,
/// which either command asks for by itself (no flag names it).
fn command_of(
    r: &AttemptRecord,
    request: Option<&CompletionRequest>,
    tool: Option<&str>,
    retry: bool,
) -> String {
    use crate::runtime_view::shell_quote as q;
    let driver = r.stage.as_deref() == Some(attempts::DRIVER_STAGE);
    let what = if driver { "gen-driver" } else { "migrate" };
    let mut cmd = crate::runtime_view::command_line(&format!("{what} {}", q(&r.unit)), tool);
    match (r.note_by.as_deref(), &r.seeded_from, &r.steer_note) {
        _ if driver => {
            if r.seeded_from.is_some()
                || request.is_some_and(|asked| asked.user.contains(DRIVER_IN_USE_HEADER))
            {
                cmd.push_str(" --promote");
            }
        }
        (Some(attempts::NOTE_BY_SPEED), ..) => cmd.push_str(" --steer-speed"),
        (Some(attempts::NOTE_BY_WORTH_KNOWING), ..) => cmd.push_str(" --steer-worth-knowing"),
        (None, Some(from), Some(note)) => {
            cmd.push_str(&format!(" --from={} --steer={}", q(from), q(note)));
        }
        _ => {}
    }
    if retry {
        cmd.push_str(" --retry");
    }
    if let Some(who) = &r.requester {
        cmd.push_str(&format!(" --requester={}", q(who)));
    }
    cmd.push_str(&format!(
        " --provider {} --model {}",
        q(&r.provider),
        q(&r.model)
    ));
    crate::text::safe_line(&cmd)
}

/// The traces folder `record`'s hand-offs are posed in: `traces/` for a try
/// at the Rust, `driver-traces/` for a test program's, with `chat/` under
/// it when the chat asked for the try (as `migrate` and `gen-driver` choose
/// it).
pub fn traces_dir(ledger: &Ledger, record: &AttemptRecord) -> PathBuf {
    let stage = if record.stage.as_deref() == Some(attempts::DRIVER_STAGE) {
        "driver-traces"
    } else {
        "traces"
    };
    let dir = ledger.unit_dir(&record.unit).join(stage);
    match record.requester {
        Some(_) => dir.join(attempts::CHAT_TRACES),
        None => dir,
    }
}

/// The record folder of `record` (`attempts/<id>/`, or `driver-attempts/<id>/`
/// for a test program's try).
pub fn record_dir(ledger: &Ledger, record: &AttemptRecord) -> PathBuf {
    if record.stage.as_deref() == Some(attempts::DRIVER_STAGE) {
        attempts::driver_attempt_dir(ledger, &record.unit, &record.id)
    } else {
        attempts::attempt_dir(ledger, &record.unit, &record.id)
    }
}

/// The keys of the unanswered requests in `traces`, at most [`MAX_SCAN`]
/// entries looked at.
fn unanswered(traces: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(traces) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .take(MAX_SCAN)
        .filter_map(|e| {
            let name = e.file_name();
            let key = name.to_str()?.strip_suffix(".request.json")?.to_string();
            if !crate::traces::is_trace_key(&key)
                || std::fs::symlink_metadata(crate::traces::response_path(traces, &key)).is_ok()
            {
                return None;
            }
            Some(key)
        })
        .collect();
    out.sort();
    out
}

/// The request `record` waits on in its traces folder `traces`, by its
/// record (`others`: the unit's other tries in progress, whose requests are
/// theirs):
///
/// - The one the record names ([`AttemptRecord::awaiting`]), while it has no
///   response.
/// - In a record that names none (an earlier harness wrote it, or its run
///   was cut short before it stopped at the question): the request its id was
///   derived from, while that one has no response
///   ([`attempts::first_request_of`]); otherwise (a repair) the unanswered
///   request there that lists the record's turns as what came before it and
///   is no other try's. Of several, the last by key.
///
/// `None`: no request of it was found (a human try poses none; a request
/// removed by hand). A request file with no try in progress behind it is
/// never anyone's.
pub fn waiting_request(
    traces: &Path,
    record: &AttemptRecord,
    others: &[&AttemptRecord],
) -> Option<String> {
    if record.provider_kind == attempts::HUMAN_KIND {
        return None;
    }
    let open = unanswered(traces);
    if let Some(named) = &record.awaiting {
        return open.contains(named).then(|| named.clone());
    }
    if let Some(key) = open.iter().find(|k| attempts::first_request_of(record, k)) {
        return Some(key.clone());
    }
    let turns = format!("\n[HISTORY]\n{}\n", attempts::history(&record.turns));
    let its_own = |key: &String| {
        !others.iter().any(|o| {
            attempts::first_request_of(o, key) || o.awaiting.as_deref() == Some(key.as_str())
        })
    };
    // One that cannot be read says nothing about whose it is.
    let read = |key: &String| match crate::traces::load_pending(traces, key) {
        Ok(asked) => asked.user.contains(&turns).then_some(true),
        Err(_) => Some(false),
    };
    open.into_iter()
        .filter(its_own)
        .filter_map(|key| read(&key).map(|read| (read, key)))
        .max()
        .map(|(_, key)| key)
}

/// When the record in `dir` was last written.
fn written(dir: &Path) -> Option<SystemTime> {
    std::fs::metadata(dir.join("attempt.json"))
        .and_then(|m| m.modified())
        .ok()
}

/// The tries of a unit in progress, both stages (its tries at the Rust,
/// then its test program's), each with the request it waits on — from
/// records already read (`attempts`: migrate's, `driver`: driver
/// generation's).
///
/// A try whose answer was kept without a verdict ([`crate::not_judged`]) is
/// among them for as long as the piece waits for that verdict. It does not
/// once the piece's C (`c_now`, its digest) is not the C it was answered
/// for, or a later try for the same C has finished ([`finished_since`]), or
/// another try had the same answer judged, or the answer cannot be read any
/// more. Nor does a question nobody answered once another try took its place
/// ([`left_of`]). `driver_now` is the digest of the piece's test program ("" without
/// one).
pub fn waiting_of(
    ledger: &Ledger,
    attempts: &[AttemptRecord],
    driver: &[AttemptRecord],
    (c_now, driver_now): (&str, &str),
) -> Vec<WaitingTry> {
    let mut waiting = in_progress_of(ledger, attempts, driver);
    waiting.retain_mut(|w| {
        w.unjudged &= w.record.unit_source == c_now;
        if left(w, attempts.iter().chain(driver)).is_some() {
            return false;
        }
        if w.is_driver() {
            return true;
        }
        if w.not_judged.is_none() {
            return w.request.is_some() || !judged_elsewhere(w);
        }
        w.beyond = beyond(&w.record, driver_now);
        w.record.unit_source == c_now
            && !finished_since(ledger, &w.record, attempts)
            && kept_pairs(ledger, &w.record).is_some()
    });
    waiting
}

/// Which tries of a tool's pieces wait, by [`waiting_of`], for a reader that
/// did not read the tool whole: each piece is held to the C and the test
/// program of today, as the tool's own reading holds it. What that takes is
/// read once, and only when a piece has a try in progress.
pub struct Waits<'p> {
    root: &'p Path,
    tool: &'p str,
    ledger: Ledger,
    lookup: crate::deps::Lookup<'p>,
    /// The tool as it is today: `None` with no facts, when no reading of it
    /// holds a piece; `Err` is why it cannot be read.
    today: std::cell::OnceCell<Result<Option<(crate::TargetContext, crate::Facts)>, String>>,
}

impl<'p> Waits<'p> {
    /// Of accepted tool `tool` of the project at `root`, whose plan is `plan`.
    pub fn new(root: &'p Path, tool: &'p str, plan: &'p crate::Plan) -> Waits<'p> {
        Waits {
            root,
            tool,
            ledger: Ledger::at(root, &crate::config::tool_dir(root, tool)),
            lookup: crate::deps::Lookup::new(plan),
            today: std::cell::OnceCell::new(),
        }
    }

    /// The tries of `unit` that wait, from its records of both stages. `Err`
    /// is why the tool cannot be read.
    pub fn of(
        &self,
        unit: &crate::Unit,
        attempts: &[AttemptRecord],
        driver: &[AttemptRecord],
    ) -> Result<Vec<WaitingTry>, String> {
        let mut records = attempts.iter().chain(driver);
        if !records.any(|r| r.outcome == "in-progress") {
            return Ok(Vec::new());
        }
        let today = self.today.get_or_init(|| {
            let ctx = crate::TargetContext::open(self.root, Some(self.tool))
                .map_err(|e| e.to_string())?;
            match crate::Facts::load(&self.ledger.facts_path()) {
                Ok(facts) => Ok(Some((ctx, facts))),
                Err(e) if e.is_not_found() => Ok(None),
                Err(e) => Err(e.to_string()),
            }
        });
        let Some((ctx, facts)) = today.as_ref().map_err(String::clone)? else {
            return Ok(Vec::new());
        };
        let (c_now, driver_now) =
            attempts::binding_as_read(ctx, &self.lookup, facts, unit).map_err(|e| e.to_string())?;
        let now = (c_now.as_str(), driver_now.as_str());
        Ok(waiting_of(&self.ledger, attempts, driver, now))
    }
}

/// Why no command goes on with the kept answer of `record`, a try at the
/// Rust of a piece whose test program is `driver_now` (its digest): one that
/// began from an earlier try is asked for over that try, which must have been
/// judged by the test program in place.
pub fn beyond(record: &AttemptRecord, driver_now: &str) -> Option<&'static str> {
    (record.seeded_from.is_some() && record.driver != driver_now)
        .then_some("it began from an earlier try, and the test program is another one now")
}

/// Whether a try of `others` made for the same C as `record`, in progress,
/// has finished since: a later sample of its question, or one whose record
/// was written after the last answer of `record`, by the numbers both hold
/// ([`AttemptRecord::step`]). Of two from before those were kept nothing
/// says which came later: only one that was accepted counts then, so that an
/// answer that was paid for is judged rather than lost. Not the try it began
/// from.
pub fn finished_since(ledger: &Ledger, record: &AttemptRecord, others: &[AttemptRecord]) -> bool {
    let sample = |r: &AttemptRecord| {
        let base = attempts::sample_base(&r.id).to_string();
        (base, attempts::sample_of(&r.id))
    };
    let (base, number) = sample(record);
    let kept = crate::not_judged::NotJudged::of(&record_dir(ledger, record));
    let last = record.step.max(kept.and_then(|n| n.step).unwrap_or(0));
    others
        .iter()
        .filter(|r| r.outcome != "in-progress" && r.stage == record.stage)
        .filter(|r| r.unit_source == record.unit_source)
        .filter(|r| record.seeded_from.as_ref() != Some(&r.id))
        .any(|r| match sample(r) {
            (of, n) if of == base => n > number,
            _ => r.step > last || (last == 0 && r.promoted && record.seeded_from.is_none()),
        })
}

/// Whether another try took over an answer `w` had and did not judge itself
/// ([`crate::not_judged::taken_over`]; one for another test program), so that
/// nothing waits here.
fn judged_elsewhere(w: &WaitingTry) -> bool {
    crate::not_judged::put_away_answers(&w.dir)
        .iter()
        .any(|answer| {
            !(w.record.turns.iter())
                .any(|t| t.request_key == answer.request && t.response_hash == answer.response_hash)
        })
}

/// A question of a try as it was asked, and its answer.
pub type Pair = (CompletionRequest, CompletionResponse);

/// The answer of `record` to its question `key` whose text hashes to
/// `response_hash`, with its question and its file: in the try's own traces
/// folder, or, for most hand-offs, in the one its piece's tries share.
/// `None` when it cannot be read or the file holds another answer by now.
pub fn recorded_answer(
    ledger: &Ledger,
    record: &AttemptRecord,
    (key, response_hash): (&str, &str),
) -> Option<(PathBuf, CompletionRequest, CompletionResponse)> {
    let shared = traces_dir(ledger, record);
    [shared.join(&record.id), shared].iter().find_map(|dir| {
        let (request, answer) = crate::traces::load_recorded(dir, key).ok()?;
        (crate::hash::bytes_hash(answer.text.as_bytes()) == response_hash)
            .then(|| (crate::traces::response_path(dir, key), request, answer))
    })
}

/// The questions and answers of `record`, a try whose last answer is kept
/// ([`crate::not_judged`]): those of its judged turns, then the kept one.
/// `None` when there is no such answer, or not all of them can be read.
pub fn kept_pairs(ledger: &Ledger, record: &AttemptRecord) -> Option<Vec<Pair>> {
    let note = crate::not_judged::NotJudged::of(&record_dir(ledger, record))?;
    // The first harness that kept answers wrote no name of them: it is that
    // of the question taken back, else the one the try's first question got.
    let taken_back = || {
        note.withdrawn.last().map(|w| crate::not_judged::Answer {
            request: w.turn.request_key.clone(),
            response_hash: w.turn.response_hash.clone(),
        })
    };
    let kept = (note.answer.clone())
        .or_else(taken_back)
        .or_else(|| first_answer(ledger, record))?;
    let mut asked: Vec<(&str, &str)> = (record.turns.iter())
        .map(|t| (t.request_key.as_str(), t.response_hash.as_str()))
        .collect();
    let kept = (kept.request.as_str(), kept.response_hash.as_str());
    match asked.iter().position(|turn| *turn == kept) {
        Some(at) => asked.truncate(at + 1),
        None => asked.push(kept),
    }
    if !attempts::first_request_of(record, asked.first()?.0) {
        return None;
    }
    asked
        .into_iter()
        .map(|turn| recorded_answer(ledger, record, turn).map(|(_, q, a)| (q, a)))
        .collect()
}

/// The answer to the first question of `record`, a try with no turn.
fn first_answer(ledger: &Ledger, record: &AttemptRecord) -> Option<crate::not_judged::Answer> {
    if !record.turns.is_empty() {
        return None;
    }
    let shared = traces_dir(ledger, record);
    [shared.join(&record.id), shared].iter().find_map(|dir| {
        let entries = std::fs::read_dir(dir).ok()?;
        entries.flatten().take(MAX_SCAN).find_map(|e| {
            let name = e.file_name();
            let key = name.to_str()?.strip_suffix(".response.json")?;
            if !crate::traces::is_trace_key(key) || !attempts::first_request_of(record, key) {
                return None;
            }
            let (_, answer) = crate::traces::load_recorded(dir, key).ok()?;
            Some(crate::not_judged::Answer {
                request: key.to_string(),
                response_hash: crate::hash::bytes_hash(answer.text.as_bytes()),
            })
        })
    })
}

/// Whose question a command puts: with the piece, its stage and its C, what
/// makes a try its own to go on with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asker<'a> {
    /// The provider's profile.
    pub provider: &'a str,
    /// The model.
    pub model: &'a str,
    /// Who asked for it, when labelled (the cockpit's chat).
    pub requester: Option<&'a str>,
    /// The try it begins from, and the note.
    pub from: Option<(&'a str, &'a str)>,
}

impl Asker<'_> {
    /// Whether `record` was asked for this way.
    pub fn made(&self, record: &AttemptRecord) -> bool {
        record.provider == self.provider
            && record.model == self.model
            && record.requester.as_deref() == self.requester
            && (record.seeded_from.as_deref()).zip(record.steer_note.as_deref()) == self.from
    }
}

/// The try at `unit`'s Rust whose kept answer `asker` goes on with before it
/// asks a model anything, with its questions and answers ([`kept_pairs`]):
/// one of the same C, whatever else its question would say today. One
/// answered for the test program in place first, then the last kept.
pub fn kept_for(
    ledger: &Ledger,
    unit: &str,
    (c_now, driver_now): (&str, &str),
    asker: &Asker<'_>,
) -> Result<Option<(AttemptRecord, Vec<Pair>)>, Error> {
    Ok(crate::not_judged::kept(ledger, unit)?
        .into_iter()
        .map(|(record, _)| record)
        .filter(|r| r.unit_source == c_now && asker.made(r))
        .filter_map(|r| kept_pairs(ledger, &r).map(|pairs| (r, pairs)))
        .max_by_key(|(r, _)| {
            let of_today = r.driver == driver_now;
            (of_today, r.step, r.id.clone())
        }))
}

/// Every try in progress of these records, those among them too whose kept
/// answer is of other C ([`waiting_of`]).
fn in_progress_of(
    ledger: &Ledger,
    attempts: &[AttemptRecord],
    driver: &[AttemptRecord],
) -> Vec<WaitingTry> {
    let in_progress: Vec<&AttemptRecord> = attempts
        .iter()
        .chain(driver)
        .filter(|r| r.outcome == "in-progress")
        .collect();
    in_progress
        .iter()
        .map(|record| {
            let dir = record_dir(ledger, record);
            let traces = traces_dir(ledger, record);
            let written = written(&dir);
            let others: Vec<&AttemptRecord> = in_progress
                .iter()
                .copied()
                .filter(|o| o.id != record.id && traces_dir(ledger, o) == traces)
                .collect();
            let request = waiting_request(&traces, record, &others);
            WaitingTry {
                not_judged: (request.is_none())
                    .then(|| crate::not_judged::NotJudged::of(&dir))
                    .flatten()
                    .map(crate::not_judged::NotJudged::words),
                request,
                record: (*record).clone(),
                dir,
                traces,
                written,
                beyond: None,
                unjudged: has_an_answer_nobody_judged(ledger, record),
            }
        })
        .collect()
}

/// Whether an answer to a question of `record` is there that is none of its
/// turns, and that no other try took over ([`WaitingTry::unjudged`]): in the
/// folder of its own that a try of a model connected directly has, or, for a
/// hand-off, to the question the try stopped at.
fn has_an_answer_nobody_judged(ledger: &Ledger, record: &AttemptRecord) -> bool {
    let live = crate::config::harness_calls_the_model(&record.provider_kind);
    let mut dir = traces_dir(ledger, record);
    if live {
        dir.push(&record.id);
    }
    let its_own = |key: &str| {
        live || record.awaiting.as_deref() == Some(key)
            || record.turns.is_empty() && attempts::first_request_of(record, key)
    };
    let taken_over = crate::not_judged::put_away_answers(&record_dir(ledger, record));
    (std::fs::read_dir(&dir).into_iter())
        .flat_map(|entries| entries.flatten().take(MAX_SCAN))
        .any(|e| {
            let name = e.file_name();
            let Some(key) = name.to_str().and_then(|n| n.strip_suffix(".response.json")) else {
                return false;
            };
            if !its_own(key) {
                return false;
            }
            let Ok((_, answer)) = crate::traces::load_recorded(&dir, key) else {
                return false;
            };
            let answer = crate::not_judged::Answer {
                request: key.to_string(),
                response_hash: crate::hash::bytes_hash(answer.text.as_bytes()),
            };
            let judged = (record.turns.iter()).any(|t| {
                t.request_key == answer.request && t.response_hash == answer.response_hash
            });
            !judged && !taken_over.contains(&answer)
        })
}

/// The tries of `unit` in progress, both stages, read from the ledger: every
/// one, whatever C it was made for ([`waiting_of`] leaves some out).
pub fn waiting_tries(ledger: &Ledger, unit: &str) -> Result<Vec<WaitingTry>, Error> {
    let attempts = attempts::load_unit_attempts(ledger, unit)?;
    let driver = attempts::load_unit_driver_attempts(ledger, unit)?;
    Ok(in_progress_of(ledger, &attempts, &driver))
}

/// What setting a try aside did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    /// The try's id.
    pub id: String,
    /// A test program's try.
    pub driver: bool,
    /// How many turns it had.
    pub turns: usize,
    /// The unanswered request(s) moved with it, by key.
    pub requests: Vec<String>,
    /// Where it is now (`units/<id>/dropped/<attempt>/`).
    pub to: PathBuf,
}

/// `path` is a real folder (never a link).
fn real_dir(path: &Path) -> Result<bool, Error> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_dir() => Ok(true),
        Ok(_) => Err(Error::Invariant(format!(
            "{} is not a regular folder (links are refused)",
            path.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// Set `waiting` aside: its record folder moves whole to
/// `units/<unit>/dropped/<id>/` (`<id>-2`, `-3`, … when a try of that id
/// was set aside before), and the request it waits on to
/// `dropped/<id>/unanswered/`. Nothing is deleted: its turns, its candidate
/// and what it cost stay readable there. The answered request/response
/// pairs of its earlier turns stay in the traces folder: a hand-off's new try
/// of the same question reads them there and costs nothing. A live provider's
/// new try does not (its answers lie in a folder of the old try's own): it asks
/// the model again. An `attempts/`
/// or `driver-attempts/` folder left empty is removed, so a unit whose only
/// test-program try was set aside reads as before it (a `driver-attempts/`
/// folder marks a generated driver). The caller holds the writer lock.
pub fn drop_try(ledger: &Ledger, waiting: &WaitingTry) -> Result<Dropped, Error> {
    let record = &waiting.record;
    if !crate::plan::is_clean_segment(&record.id) || !crate::plan::is_clean_segment(&record.unit) {
        return Err(Error::Invariant(
            "the try's id or its piece's is not a plain id; nothing is moved".into(),
        ));
    }
    if !real_dir(&waiting.dir)? {
        return Err(Error::Invariant(format!(
            "try {} has no record folder at {}",
            record.id,
            waiting.dir.display()
        )));
    }
    let dropped = ledger.unit_dir(&record.unit).join(DROPPED_DIR);
    if !real_dir(&dropped)? {
        std::fs::create_dir_all(&dropped).map_err(|e| Error::io(&dropped, e))?;
    }
    let mut to = dropped.join(&record.id);
    let mut n = 2;
    while std::fs::symlink_metadata(&to).is_ok() {
        to = dropped.join(format!("{}-{n}", record.id));
        n += 1;
    }
    std::fs::rename(&waiting.dir, &to).map_err(|e| Error::io(&waiting.dir, e))?;
    let mut requests = Vec::new();
    if let (Some(key), Some(from)) = (&waiting.request, waiting.request_path()) {
        if std::fs::symlink_metadata(&from).is_ok() {
            let into = to.join(UNANSWERED_DIR);
            std::fs::create_dir_all(&into).map_err(|e| Error::io(&into, e))?;
            let dest = into.join(format!("{key}.request.json"));
            std::fs::rename(&from, &dest).map_err(|e| Error::io(&from, e))?;
            requests.push(key.clone());
        }
    }
    // Only ever an EMPTY folder (a remove_dir of a non-empty one fails).
    if let Some(parent) = waiting.dir.parent() {
        let _ = std::fs::remove_dir(parent);
    }
    Ok(Dropped {
        id: record.id.clone(),
        driver: waiting.is_driver(),
        turns: record.turns.len(),
        requests,
        to,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, unit: &str, outcome: &str) -> AttemptRecord {
        AttemptRecord {
            step: 0,
            began: 0,
            awaiting: None,
            writer_notes: Vec::new(),
            linked: Vec::new(),
            driver_rules: 0,
            schema: attempts::ATTEMPT_SCHEMA_NAME.into(),
            schema_version: attempts::ATTEMPT_SCHEMA_VERSION,
            id: id.into(),
            unit: unit.into(),
            stage: None,
            provider: "external".into(),
            provider_kind: "external".into(),
            model: "m".into(),
            prompt_digest: String::new(),
            unit_source: "s".into(),
            driver: "d".into(),
            toolchain: vec![],
            outcome: outcome.into(),
            turns: vec![],
            candidate_digest: String::new(),
            promoted: false,
            seeded_from: None,
            steer_note: None,
            seed_verdict: None,
            note_by: None,
            note: None,
            requester: None,
            features: String::new(),
            program: String::new(),
        }
    }

    fn scratch(tag: &str) -> PathBuf {
        let t =
            std::env::temp_dir().join(format!("ruharness-waiting-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        t
    }

    /// The first request is found by its tie to the record, whatever else
    /// waits in the folder; a request with no try in progress behind it is
    /// nobody's; a repair's is the newest one not older than the record and
    /// not another try's first.
    /// The command names what makes it that try: a later sample needs
    /// `--retry`, or a live connection refuses it and a hand-off goes to the
    /// first one.
    #[test]
    fn the_command_that_goes_on_with_a_try() {
        let of = |record: AttemptRecord| {
            WaitingTry {
                record,
                dir: PathBuf::new(),
                traces: PathBuf::new(),
                request: None,
                written: None,
                not_judged: None,
                beyond: None,
                unjudged: false,
            }
            .goes_on_with(Some("t-x"))
        };
        let first = record("a-0000", "u-a", "in-progress");
        assert_eq!(
            of(first.clone()),
            "harness migrate u-a --tool t-x --provider external --model m"
        );
        assert_eq!(
            of(record("a-0000.r3", "u-a", "in-progress")),
            "harness migrate u-a --tool t-x --retry --provider external --model m"
        );
        assert_eq!(
            of(AttemptRecord {
                seeded_from: Some("a-0001".into()),
                steer_note: Some("it's short".into()),
                ..first.clone()
            }),
            "harness migrate u-a --tool t-x --from=a-0001 --steer='it'\\''s short' --provider \
             external --model m"
        );
        // A note of the harness's own is named by the flag that writes it; a
        // repair is asked for by the plain command.
        for (by, flag) in [
            (attempts::NOTE_BY_SPEED, " --steer-speed"),
            (attempts::NOTE_BY_WORTH_KNOWING, " --steer-worth-knowing"),
            (attempts::NOTE_BY_VARIES, ""),
            (attempts::NOTE_BY_MEMORY_CHECKER, ""),
        ] {
            assert_eq!(
                of(AttemptRecord {
                    seeded_from: Some("a-0001".into()),
                    steer_note: Some("n".into()),
                    note_by: Some(by.into()),
                    ..first.clone()
                }),
                format!("harness migrate u-a --tool t-x{flag} --provider external --model m")
            );
        }
    }

    #[test]
    fn the_request_a_try_waits_on_comes_from_its_record() {
        let t = scratch("tie");
        let ledger = Ledger::new(&t);
        let traces = ledger.unit_dir("u").join("traces");
        std::fs::create_dir_all(&traces).unwrap();
        let first = "0123abcd";
        let id = attempts::attempt_id("u", "s", "d", "external", "m", first);
        let rec = record(&id, "u", "in-progress");
        let dir = attempts::attempt_dir(&ledger, "u", &id);
        std::fs::create_dir_all(&dir).unwrap();
        rec.store(&dir).unwrap();
        // A stray request written after the record, and the try's own.
        std::fs::write(traces.join("ffffffff.request.json"), "{}").unwrap();
        std::fs::write(traces.join(format!("{first}.request.json")), "{}").unwrap();
        let w = waiting_tries(&ledger, "u").unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].request.as_deref(), Some(first));
        assert_eq!(
            w[0].response_path().unwrap(),
            traces.join(format!("{first}.response.json"))
        );
        // Answered: the try waits on a later request (a repair): one that
        // cannot be read may be it, and one that lists its turns is.
        std::fs::write(traces.join(format!("{first}.response.json")), "{}").unwrap();
        let w = waiting_tries(&ledger, "u").unwrap();
        assert_eq!(w[0].request.as_deref(), Some("ffffffff"));
        let turn = attempts::Turn {
            kind: "translate".into(),
            result: "oracle".into(),
            request_key: first.into(),
            response_hash: String::new(),
            input_tokens: None,
            output_tokens: None,
        };
        let mut rec = rec;
        rec.turns = vec![turn];
        rec.store(&dir).unwrap();
        let ask = |user: &str| {
            let asked = CompletionRequest {
                model: "m".into(),
                system: "s".into(),
                user: user.into(),
                max_tokens: 9,
            };
            let key = crate::traces::request_key(&asked).unwrap();
            let text = serde_json::to_string(&asked).unwrap();
            std::fs::write(traces.join(format!("{key}.request.json")), text).unwrap();
            key
        };
        let waits_on = || waiting_tries(&ledger, "u").unwrap()[0].request.clone();
        let its = ask("x\n[HISTORY]\n1. translate -> oracle\n\n[TASK]\n");
        ask("x\n[HISTORY]\n1. translate -> build\n\n[TASK]\n");
        assert_eq!(waits_on(), Some(its));
        // The record names it: that one and no other, for as long as it has
        // no answer.
        for words in ["y", "z"] {
            let named = ask(&format!("{words}\n[HISTORY]\n1. translate -> oracle\n\n"));
            rec.awaiting = Some(named.clone());
            rec.store(&dir).unwrap();
            assert_eq!(waits_on(), Some(named.clone()));
            std::fs::write(traces.join(format!("{named}.response.json")), "{}").unwrap();
            assert_eq!(waits_on(), None);
        }
        // No try in progress: nothing waits, whatever request is there.
        let mut done = rec.clone();
        done.outcome = "red".into();
        done.store(&dir).unwrap();
        assert!(waiting_tries(&ledger, "u").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&t);
    }

    /// A try at `u`'s Rust whose answer to `asked` is kept without a verdict,
    /// as `migrate` leaves it.
    fn kept_try(ledger: &Ledger, asked: &str) -> AttemptRecord {
        let request = CompletionRequest {
            model: "m".into(),
            system: "s".into(),
            user: asked.into(),
            max_tokens: 9,
        };
        let key = crate::traces::request_key(&request).unwrap();
        let record = record(
            &attempts::attempt_id("u", "s", "d", "external", "m", &key),
            "u",
            "in-progress",
        );
        let traces = traces_dir(ledger, &record);
        std::fs::create_dir_all(&traces).unwrap();
        let text = "the answer";
        for (ext, value) in [
            ("request", serde_json::to_value(&request).unwrap()),
            (
                "response",
                serde_json::json!({
                    "text": text, "input_tokens": 0, "output_tokens": 0, "stop_reason": "end_turn"
                }),
            ),
        ] {
            std::fs::write(traces.join(format!("{key}.{ext}.json")), value.to_string()).unwrap();
        }
        let dir = record_dir(ledger, &record);
        std::fs::create_dir_all(&dir).unwrap();
        record.store(&dir).unwrap();
        let answer = crate::not_judged::Answer {
            request: key,
            response_hash: crate::hash::bytes_hash(text.as_bytes()),
        };
        crate::not_judged::keep(&dir, "seen", answer).unwrap();
        record
    }

    /// The tries that wait at `u` with `c_now` and the test program
    /// `driver_now`, each with why no command judges it.
    fn that_wait(
        ledger: &Ledger,
        (c_now, driver_now): (&str, &str),
    ) -> Vec<(String, Option<String>, bool)> {
        let records = attempts::load_unit_attempts(ledger, "u").unwrap();
        waiting_of(ledger, &records, &[], (c_now, driver_now))
            .into_iter()
            .map(|w| (w.record.id, w.not_judged, w.beyond.is_some()))
            .collect()
    }

    /// An answer kept without a verdict waits only for the C it was given
    /// for; a try that waits for an answer is named whatever its C, and both
    /// can be dropped. Another test program takes nothing from it, but for
    /// one that began from an earlier try.
    #[test]
    fn a_kept_answer_waits_only_for_its_own_c() {
        let t = scratch("older-c");
        let ledger = Ledger::new(&t);
        let mut kept = kept_try(&ledger, "a question");
        let first = "0123abcd";
        let asked = attempts::attempt_id("u", "s", "d", "external", "m", first);
        let dir = attempts::attempt_dir(&ledger, "u", &asked);
        std::fs::create_dir_all(&dir).unwrap();
        record(&asked, "u", "in-progress").store(&dir).unwrap();
        // The question is the second try's, and no other waits.
        let traces = ledger.unit_dir("u").join("traces");
        std::fs::write(traces.join(format!("{first}.request.json")), "{}").unwrap();
        let sorted = |mut all: Vec<(String, Option<String>, bool)>| {
            all.sort();
            all
        };
        let seen = Some("seen".to_string());
        let both = |beyond| {
            sorted(vec![
                (kept.id.clone(), seen.clone(), beyond),
                (asked.clone(), None, false),
            ])
        };
        assert_eq!(that_wait(&ledger, ("s", "d")), both(false));
        assert_eq!(that_wait(&ledger, ("s", "d2")), both(false));
        assert_eq!(
            that_wait(&ledger, ("s2", "d")),
            [(asked.clone(), None, false)]
        );
        assert_eq!(waiting_tries(&ledger, "u").unwrap().len(), 2);
        let from_another = both(true);
        kept.seeded_from = Some("a-0".into());
        kept.steer_note = Some("n".into());
        kept.store(&record_dir(&ledger, &kept)).unwrap();
        assert_eq!(that_wait(&ledger, ("s", "d2")), from_another);
        let _ = std::fs::remove_dir_all(&t);
    }

    /// A kept answer counts no longer once a later try for the same C has
    /// finished, however that ended, once another try had it judged, or when
    /// it cannot be read; one that finished before it, or was made for other
    /// C, changes nothing.
    #[test]
    fn a_kept_answer_counts_until_a_later_try_has_finished() {
        let t = scratch("later");
        let ledger = Ledger::new(&t);
        let kept = kept_try(&ledger, "a question");
        let counts = || {
            let waiting = that_wait(&ledger, ("s", "d"));
            waiting.iter().any(|(_, seen, _)| seen.is_some())
        };
        let dir_of = |id: &str| attempts::attempt_dir(&ledger, "u", id);
        // `id` finished `after` steps from when the answer was kept. Its file
        // is the newest of all either way: nothing is read from that.
        let finish = |id: &str, source: &str, outcome: &str, after: i64| {
            let note = crate::not_judged::NotJudged::of(&dir_of(&kept.id)).unwrap();
            let mut other = record(id, "u", outcome);
            other.unit_source = source.into();
            other.step = u32::try_from(i64::from(note.step.unwrap()) + after).unwrap();
            let dir = dir_of(id);
            std::fs::create_dir_all(&dir).unwrap();
            other.store(&dir).unwrap();
        };
        assert!(counts());
        finish("a-other", "s", "red", -1);
        assert!(counts(), "it finished before");
        finish("a-other", "s2", "red", 1);
        assert!(counts(), "it was made for other C");
        finish("a-other", "s", "in-progress", 1);
        assert!(counts(), "it has not finished");
        for outcome in ["red", "green", "truncated"] {
            finish("a-other", "s", outcome, 1);
            assert!(!counts(), "{outcome}");
            finish("a-other", "s", outcome, -1);
            assert!(counts(), "{outcome}");
        }
        // A later sample of the same question is later whatever the numbers
        // say.
        let second = format!("{}.r2", kept.id);
        finish(&second, "s", "red", -1);
        assert!(!counts());
        finish(&second, "s", "in-progress", -1);
        assert!(counts());

        // Neither says when it was written: the answer is judged rather than
        // lost, but for a try whose Rust is in use.
        let note = dir_of(&kept.id).join(crate::not_judged::NOT_JUDGED_FILE);
        let text = std::fs::read_to_string(&note).unwrap();
        assert!(text.contains(",\n  \"step\": 1"), "{text}");
        std::fs::write(&note, text.replace(",\n  \"step\": 1", "")).unwrap();
        let mut old = record("a-other", "u", "green");
        for promoted in [false, true] {
            old.promoted = promoted;
            old.store(&dir_of("a-other")).unwrap();
            assert_eq!(counts(), !promoted);
        }
        std::fs::write(&note, text).unwrap();
        old.store(&dir_of("a-other")).unwrap();

        // Judged by another try, or gone: nothing is there to judge.
        let traces = ledger.unit_dir("u").join("traces");
        let answers = || {
            let entries = std::fs::read_dir(&traces).unwrap().flatten();
            let mut paths = entries.map(|e| e.path());
            paths.find(|p| p.to_string_lossy().ends_with(".response.json"))
        };
        std::fs::write(answers().unwrap(), "{}").unwrap();
        assert!(!counts(), "another answer is in its place");
        let _ = std::fs::remove_dir_all(&t);
    }

    /// A first question nobody answered waits for nothing once another try
    /// of the same C, asked the same way, was asked after it, or was accepted
    /// since. Another model's, one of other C and an earlier one take no
    /// question's place. Between two records from before the order was kept
    /// only an accepted one does, and not that of a question to change what
    /// is in use.
    #[test]
    fn a_question_another_try_took_the_place_of_waits_for_nothing() {
        let t = scratch("left");
        let ledger = Ledger::new(&t);
        let traces = ledger.unit_dir("u").join("traces");
        std::fs::create_dir_all(&traces).unwrap();
        let try_of = |key: &str| {
            let id = attempts::attempt_id("u", "s", "d", "external", "m", key);
            std::fs::write(traces.join(format!("{key}.request.json")), "{}").unwrap();
            record(&id, "u", "in-progress")
        };
        let older = AttemptRecord {
            step: 4,
            began: 3,
            ..try_of("00000001")
        };
        let newer = AttemptRecord {
            step: 6,
            began: 5,
            ..try_of("00000002")
        };
        let left = |others: &[AttemptRecord], driver: &[AttemptRecord]| {
            let left = left_of(&ledger, others, driver);
            let waits = waiting_of(&ledger, others, driver, ("s", "d"));
            assert_eq!(
                left.len() + waits.len(),
                others.iter().filter(|r| r.outcome == "in-progress").count()
            );
            let left = left.into_iter().map(|(w, left)| (w.record.id, left));
            left.collect::<Vec<_>>()
        };
        let one = |which: &AttemptRecord, left: Left| vec![(which.id.clone(), left)];
        let with = |change: &dyn Fn(&mut AttemptRecord)| {
            let mut other = newer.clone();
            change(&mut other);
            [older.clone(), other]
        };
        assert_eq!(left(std::slice::from_ref(&older), &[]), []);
        assert_eq!(left(&with(&|_| ()), &[]), one(&older, Left::Replaced));
        for change in [
            &(|r: &mut AttemptRecord| r.model = "n".into()) as &dyn Fn(&mut AttemptRecord),
            &|r| r.unit_source = "s2".into(),
            &|r| r.began = 2,
            &|r| r.requester = Some("chat".into()),
            &|r| r.stage = Some("driver".into()),
        ] {
            let mut both = with(change);
            both[1].outcome = "red".into();
            assert_eq!(left(&both, &[]), []);
        }
        // Accepted since, by whatever model.
        let accepted = |step: u32| {
            with(&|r| {
                (r.outcome, r.promoted) = ("green".into(), true);
                (r.model, r.step, r.began) = ("n".into(), step, 1);
            })
        };
        assert_eq!(left(&accepted(6), &[]), one(&older, Left::Unanswered));
        assert_eq!(left(&accepted(2), &[]), [], "asked after that");
        let old = |seeded: Option<&str>| {
            let mut both = accepted(0);
            both[1].began = 0;
            (both[0].step, both[0].began) = (0, 0);
            both[0].seeded_from = seeded.map(str::to_string);
            both
        };
        assert_eq!(left(&old(None), &[]), one(&older, Left::Unanswered));
        assert_eq!(left(&old(Some("a-0")), &[]), []);
        // Of an accepted piece, one that waited on a repair too, and one that
        // was cut short before it asked; a repair is no question that another
        // first one replaces.
        let turn = attempts::Turn {
            kind: "translate".into(),
            result: "check".into(),
            request_key: "00000003".into(),
            response_hash: String::new(),
            input_tokens: None,
            output_tokens: None,
        };
        for (asks, then) in [(true, Left::Unanswered), (false, Left::Unfinished)] {
            let mut both = old(None);
            both[0].turns.push(turn.clone());
            if !asks {
                let own = traces.join("00000001.request.json");
                std::fs::remove_file(own).unwrap();
                std::fs::remove_file(traces.join("00000002.request.json")).unwrap();
            }
            assert_eq!(left(&both, &[]), one(&older, then));
            let mut both = with(&|_| ());
            both[0].turns.push(turn.clone());
            assert_eq!(left(&both, &[]), []);
        }
        let _ = std::fs::remove_dir_all(&t);
    }

    /// Dropping moves the record folder and the unanswered request under
    /// `dropped/`, keeps the answered pairs, removes an emptied record
    /// folder, and a second drop of the same id gets its own folder.
    #[test]
    fn a_dropped_try_is_set_aside_not_deleted() {
        let t = scratch("drop");
        let ledger = Ledger::new(&t);
        let traces = ledger.unit_dir("u").join("driver-traces");
        std::fs::create_dir_all(&traces).unwrap();
        let first = "0123abcd";
        let id = attempts::driver_attempt_id("u", "s", "external", "m", first);
        for round in 0..2 {
            let mut rec = record(&id, "u", "in-progress");
            rec.stage = Some("driver".into());
            let dir = attempts::driver_attempt_dir(&ledger, "u", &id);
            std::fs::create_dir_all(&dir).unwrap();
            rec.store(&dir).unwrap();
            std::fs::write(traces.join(format!("{first}.request.json")), "{}").unwrap();
            std::fs::write(traces.join("00000001.request.json"), "{}").unwrap();
            std::fs::write(traces.join("00000001.response.json"), "{}").unwrap();
            let w = waiting_tries(&ledger, "u").unwrap();
            let d = drop_try(&ledger, &w[0]).unwrap();
            assert!(d.driver);
            assert_eq!(d.requests, vec![first.to_string()]);
            let want = if round == 0 {
                ledger.unit_dir("u").join("dropped").join(&id)
            } else {
                ledger.unit_dir("u").join("dropped").join(format!("{id}-2"))
            };
            assert_eq!(d.to, want);
            assert!(want.join("attempt.json").is_file());
            assert!(want
                .join("unanswered")
                .join(format!("{first}.request.json"))
                .is_file());
            assert!(!traces.join(format!("{first}.request.json")).exists());
            assert!(traces.join("00000001.response.json").is_file());
            assert!(!ledger.unit_dir("u").join("driver-attempts").exists());
            assert!(waiting_tries(&ledger, "u").unwrap().is_empty());
        }
        let _ = std::fs::remove_dir_all(&t);
    }
}
