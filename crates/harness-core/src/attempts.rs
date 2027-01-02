//! The attempts ledger (docs/SCHEMAS.md "M3 additions"): one committed,
//! content-identified record per executor attempt, rewritten atomically after
//! every turn so a crash — or the normal exit-and-resume rhythm of the
//! `external` provider — always leaves an accurate record.

use crate::error::Error;
use crate::ledger::Ledger;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Version of the attempt schema a record WITHOUT a `requester` is written
/// with — every record written before the label existed, byte-identical.
pub const ATTEMPT_SCHEMA_VERSION: u64 = 1;
/// Version a record carrying a `requester` is written with
/// (docs/CHAT-PANE-DESIGN.md §4.1): an older build refuses it
/// (`SchemaTooNew`) rather than rewriting it without the label or scoring
/// it as pipeline output.
pub const ATTEMPT_SCHEMA_VERSION_LABELLED: u64 = 2;
/// The highest attempt schema version this build reads.
pub const ATTEMPT_SCHEMA_MAX_READ: u64 = ATTEMPT_SCHEMA_VERSION_LABELLED;
/// The one `requester` value (docs/CHAT-PANE-DESIGN.md §4.1): the act that
/// created the attempt was asked for by a chat agent, and its model turns
/// may be answered there.
pub const REQUESTER_CHAT: &str = "chat";

/// The schema version a record with `requester` is written with: 2 when
/// labelled, else 1 (the ONE rule; both record literals use it).
pub fn schema_version_for(requester: Option<&str>) -> u64 {
    if requester.is_some() {
        ATTEMPT_SCHEMA_VERSION_LABELLED
    } else {
        ATTEMPT_SCHEMA_VERSION
    }
}
/// `schema` field of attempt.json.
pub const ATTEMPT_SCHEMA_NAME: &str = "ruharness-attempt";
/// `stage` of a driver-generation attempt (M4). Migrate attempts carry no
/// `stage` field at all, so every pre-M4 record stays byte-identical.
pub const DRIVER_STAGE: &str = "driver";
/// `provider_kind` (and `provider`) of a labelled human attempt recorded by
/// `harness override` (docs/TUI-DESIGN.md §5.2): judged like any other,
/// never counted as the pipeline's (see [`provenance`]).
pub const HUMAN_KIND: &str = "human";
/// `provider_kind` (and profile name) of an answer kept from an earlier run
/// and used again.
pub const REPLAY_KIND: &str = "replay";
/// `provider_kind` (and profile name) of `harness demo`'s answerer: its
/// replies were written before the demo ran, and no model is asked.
pub const DEMO_KIND: &str = "demo";

/// How the answer of a try was asked for, as far as its record tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// The harness called the model itself.
    Called,
    /// Handed over as files ([`EXTERNAL_KIND`]): who answered is what was
    /// said beside them.
    HandedOver,
    /// Written beforehand for the demonstration ([`DEMO_KIND`]).
    WrittenBeforehand,
    /// An answer kept from an earlier run, used again ([`REPLAY_KIND`]).
    Replayed,
    /// The record does not tell.
    NotRecorded,
}

impl Asked {
    /// What a record's `provider_kind` tells: the one place this is decided.
    /// Only the kinds the harness is known to call are [`Asked::Called`]; a
    /// kind not named here says nothing, so a new one is never taken for a
    /// call (a test of harness-llm walks every kind there is).
    pub fn of(provider_kind: &str) -> Asked {
        match provider_kind {
            "anthropic" | "openai-compat" => Asked::Called,
            EXTERNAL_KIND => Asked::HandedOver,
            DEMO_KIND => Asked::WrittenBeforehand,
            REPLAY_KIND => Asked::Replayed,
            _ => Asked::NotRecorded,
        }
    }
}

/// `Turn.kind` of the first turn of a steer attempt (docs/TUI-DESIGN.md §5.1).
pub const STEER_KIND: &str = "steer";
/// `attempts/<id>/edit/`: where a human attempt the judge wrote no
/// candidate for (a deny-scan red) keeps its two files verbatim, as
/// `src/logic.rs` and `src/ffi.rs` — so the ledger always holds what its
/// `response_hash` hashes.
pub const HUMAN_EDIT_DIR: &str = "edit";
/// Longest steer note (docs/TUI-DESIGN.md §5.1).
pub const MAX_STEER_NOTE_BYTES: usize = 2000;
/// Longest human-attempt note (docs/TUI-DESIGN.md §5.2).
pub const MAX_HUMAN_NOTE_BYTES: usize = 400;
/// `note_by` of a steer attempt whose note the harness wrote from the Speed
/// measurement (`harness migrate --steer-speed`,
/// docs/SPEED-BUDGET-DESIGN.md §4).
pub const NOTE_BY_SPEED: &str = "speed";
/// `note_by` of a steer attempt whose note the harness wrote from what is
/// worth knowing of the piece's Rust in use (`harness migrate
/// --steer-worth-knowing`, [`crate::worth_knowing::revision_note`]).
pub const NOTE_BY_WORTH_KNOWING: &str = "worth-knowing";
/// `note_by` of a steer attempt whose note the harness wrote because the
/// judge's answer about the seed's files is not the same on every run: a
/// repair, told what varied. The one note the driver stage can carry too
/// (a test program that varies on the C itself).
pub const NOTE_BY_VARIES: &str = "varies";
/// `note_by` of a steer attempt of the driver stage whose note the harness
/// wrote because the seed's test program, accepted before that was asked,
/// prints something else when the C is built with the memory checker: a
/// repair, told what differed.
pub const NOTE_BY_MEMORY_CHECKER: &str = "memory-checker";
/// Every `note_by` value (closed).
pub const NOTE_BY: &[&str] = &[
    NOTE_BY_SPEED,
    NOTE_BY_WORTH_KNOWING,
    NOTE_BY_VARIES,
    NOTE_BY_MEMORY_CHECKER,
];

/// The `note_by` values of a repair of files the judge accepted once and
/// would not accept now: the ones the driver stage can carry.
pub const NOTE_BY_REPAIR: [&str; 2] = [NOTE_BY_VARIES, NOTE_BY_MEMORY_CHECKER];

/// Whether `r` is a repair of files accepted once ([`NOTE_BY_REPAIR`]).
pub fn repair_note_by(r: &AttemptRecord) -> bool {
    harness_note_by(r).is_some_and(|n| NOTE_BY_REPAIR.contains(&n))
}

/// Whether `r` is a repair asked for because the judge's answer about its
/// seed's files varies from run to run.
pub fn varies_note_by(r: &AttemptRecord) -> bool {
    r.seeded_from.is_some() && r.note_by.as_deref() == Some(NOTE_BY_VARIES)
}

/// The id of the try whose Rust is in place in `unit`'s crate, when one of
/// its tries made it.
pub fn made_what_is_in_place(ledger: &Ledger, unit: &crate::Unit) -> Option<String> {
    let in_place = unit_crate_digest(ledger, unit).ok().flatten()?;
    let records = load_unit_attempts(ledger, &unit.id).ok()?;
    (records.into_iter())
        .find(|r| r.promoted && r.candidate_digest == in_place)
        .map(|r| r.id)
}

/// The repair of `record` asked for because a later check saw its result vary
/// ([`varies_note_by`]), of the same C and test program and, as far as it was
/// judged, by the same tools as `toolchain`: what was seen stays seen,
/// however that repair ended, so `record` is not accepted on a check that
/// passes.
pub fn repair_of_what_varied<'a>(
    records: &'a [AttemptRecord],
    record: &AttemptRecord,
    toolchain: &[String],
) -> Option<&'a AttemptRecord> {
    (records.iter()).find(|r| {
        varies_note_by(r)
            && r.seeded_from.as_ref() == Some(&record.id)
            && r.unit_source == record.unit_source
            && r.driver == record.driver
            && (r.toolchain.is_empty() || r.toolchain == toolchain)
    })
}

/// Whether `r` is a steer attempt whose note the harness wrote from the
/// Speed measurement.
pub fn speed_note_by(r: &AttemptRecord) -> bool {
    r.seeded_from.is_some() && r.note_by.as_deref() == Some(NOTE_BY_SPEED)
}

/// Whether `r` is a steer attempt whose note the harness wrote from what is
/// worth knowing of the piece's Rust.
pub fn worth_knowing_note_by(r: &AttemptRecord) -> bool {
    r.seeded_from.is_some() && r.note_by.as_deref() == Some(NOTE_BY_WORTH_KNOWING)
}

/// The harness's mark on a steer attempt's note, when it wrote it: one of
/// [`NOTE_BY`] (as the constant), on a seeded record; `None` otherwise.
pub fn harness_note_by(r: &AttemptRecord) -> Option<&'static str> {
    r.seeded_from.as_ref()?;
    NOTE_BY
        .iter()
        .copied()
        .find(|n| r.note_by.as_deref() == Some(*n))
}

/// Why a note cannot travel into a prompt or a record, or `None`: empty
/// (or only whitespace), over `max` bytes, a control character other than
/// `\n`/`\t` (those only in a `multiline` note), or a line that looks like
/// a prompt section header (`[WORDS]`), which would confuse the prompt's
/// section structure. The ONE rule: `harness_llm::validate_note` and every
/// client (harness-mcp) check notes with it.
pub fn note_problem(note: &str, max: usize, multiline: bool) -> Option<String> {
    if note.trim().is_empty() {
        return Some("is empty".into());
    }
    if note.len() > max {
        return Some(format!("is longer than {max} bytes"));
    }
    if note
        .chars()
        .any(|c| c.is_control() && !(multiline && (c == '\n' || c == '\t')))
    {
        return Some("contains a control character".into());
    }
    if note.lines().any(|line| {
        let t = line.trim();
        t.len() >= 3
            && t.starts_with('[')
            && t.ends_with(']')
            && t[1..t.len() - 1]
                .chars()
                .all(|c| c.is_ascii_uppercase() || c == ' ' || c == '_')
    }) {
        return Some("has a line that looks like a prompt section header ([WORDS])".into());
    }
    None
}

/// One executor turn. Token fields are nullable: `None` = unknown (external
/// hand-off, or a provider that reports no usage) — never `0`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Turn {
    /// OPEN, display-only (no behavior keys on it): `translate` (first migrate
    /// turn), `steer` (first turn of a seeded attempt), `human` (the one turn
    /// of a hand edit), `generate` (first driver turn) or `repair`.
    pub kind: String,
    /// Closed: `green | format | check | build | oracle | crash-timeout |
    /// truncated | blocked`.
    pub result: String,
    /// Trace key of the request (first 8 hex of its canonical-JSON hash).
    pub request_key: String,
    /// blake3 of the response text (checkable wherever traces are shared).
    pub response_hash: String,
    /// Input tokens, when the provider reported them.
    pub input_tokens: Option<u64>,
    /// Output tokens, when the provider reported them.
    pub output_tokens: Option<u64>,
}

/// A complete attempt record (`attempt.json`). Field order is canonical.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttemptRecord {
    /// Always [`ATTEMPT_SCHEMA_NAME`].
    pub schema: String,
    /// Schema version.
    pub schema_version: u64,
    /// Content-derived id (`a-<12hex>`), see [`attempt_id`].
    pub id: String,
    /// Unit id.
    pub unit: String,
    /// Pipeline stage: `None` = migrate (the field is then omitted, keeping
    /// pre-M4 records byte-identical); `Some("driver")` = driver generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Provider profile name used.
    pub provider: String,
    /// Adapter kind behind the profile (`anthropic`, `openai-compat`, `external`).
    pub provider_kind: String,
    /// Model string sent.
    pub model: String,
    /// blake3(system ‖ NUL ‖ user) of the FIRST turn (translate, or the steer
    /// turn of a seeded attempt; empty for a human attempt) — equal digests
    /// across attempts prove the same question was posed to different
    /// providers.
    pub prompt_digest: String,
    /// Unit source digest the attempt is bound to (file-set hash incl. includes).
    pub unit_source: String,
    /// Driver digest the attempt is bound to (`""` for a driver attempt).
    pub driver: String,
    /// Toolchain + sandbox mode strings from the oracle (empty until a verdict ran).
    pub toolchain: Vec<String>,
    /// Closed: `in-progress | green | red | blocked | truncated | format`
    /// (reserved: `budget`, `thrash`).
    pub outcome: String,
    /// Turns so far.
    pub turns: Vec<Turn>,
    /// Location-independent digest of the last candidate written (empty if none).
    pub candidate_digest: String,
    /// Whether this attempt's candidate was promoted into the unit crate.
    pub promoted: bool,
    /// A steer attempt's seed: the finished attempt whose candidate and stored
    /// verdict its first turn shows (additive; omitted otherwise).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seeded_from: Option<String>,
    /// A steer attempt's guidance note, verbatim — so its first turn renders
    /// from the ledger alone (additive; omitted otherwise).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steer_note: Option<String>,
    /// A steer attempt's binding to its seed's stored verdict: blake3 of the
    /// seed's `attempt-verdict.json` bytes as its first turn read them
    /// (additive; omitted otherwise). A seed verdict modified afterwards is
    /// an integrity error on verification, never a divergence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed_verdict: Option<String>,
    /// A human attempt's note (printable, bounded; additive, optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Who wrote a steer attempt's note when it was not the person: closed,
    /// [`NOTE_BY_SPEED`] (the harness wrote it from the Speed measurement,
    /// `harness migrate --steer-speed`) or [`NOTE_BY_WORTH_KNOWING`] (from
    /// what is worth knowing of the Rust, `--steer-worth-knowing`). Additive and optional: omitted
    /// otherwise, so every other record stays byte-identical. Not an input
    /// of the attempt's id (the note itself is, through its request).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_by: Option<String>,
    /// Who asked for the attempt, when not the pipeline itself — closed:
    /// [`REQUESTER_CHAT`] (docs/CHAT-PANE-DESIGN.md §4.1). A labelled record
    /// is schema version 2, its id mixes the label in ([`attempt_id_with`]),
    /// its hand-offs live in its own traces directory, and it is never
    /// scored as unassisted pipeline output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requester: Option<String>,
    /// The `features` digest its turns were judged under
    /// (docs/FEATURES-DESIGN.md §3); absent without a features file. Not a
    /// binding input: a replay judges with it when it can.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub features: String,
    /// The `program` digest its run judged against (§3): a replay that
    /// diverges after other C changed says so. Absent without a features
    /// file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub program: String,
    /// A driver attempt's link: the ids of every other piece its test
    /// program was linked with ([`crate::deps::transitive`] of the plan as
    /// it stood when the record was first written, in that order). An
    /// answer that no test program can be written holds only while the
    /// piece's test links these same pieces
    /// ([`crate::status::no_test_possible`]). Additive and optional:
    /// omitted when empty (a piece linked alone, every migrate attempt, and
    /// every record written before it existed, which reads as empty). Not
    /// an input of the attempt's id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked: Vec<String>,
    /// A driver attempt's rules: the [`crate::driver::DRIVER_RULES`] its
    /// test programs were checked by, recorded when the record is first
    /// written (a resumed attempt keeps it). An answer that no test program
    /// can be written, given after a refused turn, holds only under these
    /// same rules ([`crate::status::no_test_possible`]). Additive and
    /// optional: omitted when 0 (every migrate attempt, and every record
    /// written before it existed, which reads as 0). Not an input of the
    /// attempt's id.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub driver_rules: u32,
    /// The order in which the piece's tries were last written: one more than
    /// the highest there was in its records then ([`next_step`]). What came
    /// after what is read from this number, never from a file's time, which a
    /// copy, a checkout or a backup changes. Additive and optional: omitted
    /// when 0, a record from before it was kept. Not an input of the
    /// attempt's id.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub step: u32,
    /// [`AttemptRecord::step`] as it was when the record was first written.
    /// Additive and optional, in the same way.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub began: u32,
    /// The key of the question the try waits on, written when a hand-off
    /// stopped there and gone once its answer is judged. Additive and
    /// optional: a record without it says nothing about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awaiting: Option<String>,
    /// What the writers of its answers said they had to guess or could not
    /// do as the C does ([`crate::writer_notes`]): their own words, safe to
    /// show and cut, never checked and never read to decide anything.
    /// Additive and optional: omitted when empty (an answer without the
    /// section, every record written before it was asked for). Not an input
    /// of the attempt's id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub writer_notes: Vec<crate::writer_notes::WriterNote>,
}

/// `skip_serializing_if` for the numbers of [`AttemptRecord`].
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Content-derived attempt id: `a-` + 12 hex of blake3(unit ‖ NUL ‖ unit_source
/// ‖ NUL ‖ driver ‖ NUL ‖ provider_kind ‖ NUL ‖ model ‖ NUL ‖ translate
/// request_key). Never a counter: parallel branches cannot collide, and a
/// re-run of the same attempt resumes the same directory.
pub fn attempt_id(
    unit: &str,
    unit_source: &str,
    driver: &str,
    provider_kind: &str,
    model: &str,
    translate_request_key: &str,
) -> String {
    attempt_id_with(
        unit,
        unit_source,
        driver,
        provider_kind,
        model,
        translate_request_key,
        None,
    )
}

/// [`attempt_id`] of an attempt with `requester`: unchanged without one (the
/// derivation stays frozen for unlabelled attempts); with one, `‖ NUL ‖
/// "requester:" requester` is mixed in, so a chat-requested attempt never
/// shares an id (a directory) with a blind one of the same inputs.
pub fn attempt_id_with(
    unit: &str,
    unit_source: &str,
    driver: &str,
    provider_kind: &str,
    model: &str,
    translate_request_key: &str,
    requester: Option<&str>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in [unit, unit_source, driver, provider_kind, model] {
        hasher.update(part.as_bytes());
        hasher.update(b"\0");
    }
    hasher.update(translate_request_key.as_bytes());
    if let Some(requester) = requester {
        hasher.update(b"\0requester:");
        hasher.update(requester.as_bytes());
    }
    format!("a-{}", &hasher.finalize().to_hex().to_string()[..12])
}

/// The number the next record written in `unit_dir` gets
/// ([`AttemptRecord::step`]): one more than the highest in its tries, at its
/// Rust and at its test program, and in what was kept of them
/// ([`crate::not_judged::NotJudged::step`]). A file that cannot be read has
/// none.
pub fn next_step(unit_dir: &Path) -> u32 {
    #[derive(Deserialize)]
    struct Step {
        #[serde(default)]
        step: u32,
    }
    let step = |path: PathBuf| {
        let bytes = crate::ledger::read_regular(&path, MAX_RECORD_BYTES).ok()?;
        serde_json::from_slice::<Step>(&bytes).ok().map(|s| s.step)
    };
    ["attempts", "driver-attempts"]
        .iter()
        .filter_map(|stage| std::fs::read_dir(unit_dir.join(stage)).ok())
        .flat_map(|entries| entries.flatten())
        .flat_map(|e| {
            ["attempt.json", crate::not_judged::NOT_JUDGED_FILE].map(|f| e.path().join(f))
        })
        .filter_map(step)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// Most bytes of a record [`next_step`] reads.
const MAX_RECORD_BYTES: u64 = 16 * 1024 * 1024;

/// The newest of `records`, tries of one piece and one stage, among those
/// `counts` says: the one written last ([`AttemptRecord::step`]). Records from
/// before that number was kept come first, and among them what they say of
/// themselves decides: those made for today's inputs (`today`) come after
/// the others, then the ones checked by later rules, then a try that began
/// from another one, a later sample of a question, and the larger id.
pub fn newest(
    records: &[AttemptRecord],
    counts: impl Fn(&AttemptRecord) -> bool,
    today: impl Fn(&AttemptRecord) -> bool,
) -> Option<&AttemptRecord> {
    let seeds = |r: &AttemptRecord| {
        let mut from = r.seeded_from.as_deref();
        let mut n = 0;
        while let Some(id) = from.filter(|_| n < records.len()) {
            n += 1;
            from = (records.iter().find(|r| r.id == id)).and_then(|r| r.seeded_from.as_deref());
        }
        n
    };
    records.iter().filter(|r| counts(r)).max_by_key(|r| {
        (
            r.step,
            today(r),
            r.driver_rules,
            seeds(r),
            sample_of(&r.id),
            r.id.as_str(),
        )
    })
}

/// Which sample of its question the try `id` is, from 1.
pub fn sample_of(id: &str) -> u32 {
    (id.strip_prefix(sample_base(id)))
        .and_then(|n| n.strip_prefix(".r"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

/// The `[HISTORY]` of the question that comes after `turns`.
pub fn history(turns: &[Turn]) -> String {
    (turns.iter().enumerate())
        .map(|(i, turn)| format!("{}. {} -> {}\n", i + 1, turn.kind, turn.result))
        .collect()
}

/// The base id of an attempt id: `<base>` for a sample `<base>.r<N>` (N ≥ 2,
/// canonical decimal), else the id itself.
pub fn sample_base(id: &str) -> &str {
    match id.rsplit_once(".r") {
        Some((base, digits))
            if digits
                .parse::<u32>()
                .is_ok_and(|n| n >= 2 && n.to_string() == digits) =>
        {
            base
        }
        _ => id,
    }
}

/// Whether `key` is the FIRST request of `record` — the only hand-off whose
/// key the record binds (its id is derived from it): while that request is
/// unanswered, the attempt waits on it and nothing else (§R4 CE-6; "no turn
/// yet" is not the test — a resume stores its record turn-less, §R5 NEW-1).
/// A repair's key is not in the record.
pub fn first_request_of(record: &AttemptRecord, key: &str) -> bool {
    // A driver attempt's id (`d-…`) is derived its own way: the same key
    // must be recognised there, or the chat can never read or answer a
    // test program's hand-off (the person's first live run, 2026-10-20).
    let id = if is_driver_attempt(&record.id) {
        driver_attempt_id_with(
            &record.unit,
            &record.unit_source,
            &record.provider_kind,
            &record.model,
            key,
            record.requester.as_deref(),
        )
    } else {
        attempt_id_with(
            &record.unit,
            &record.unit_source,
            &record.driver,
            &record.provider_kind,
            &record.model,
            key,
            record.requester.as_deref(),
        )
    };
    id == sample_base(&record.id)
}

/// A BLIND hand-off's record (docs/CHAT-PANE-DESIGN.md §4.2): an unseeded
/// model attempt of the `external` provider that no chat asked for — only
/// the audited protocol may answer it (or retry it). The cockpit, harness-mcp
/// and their refusals use it; harness-mcp's `blind_hand_off_pending` flag
/// counts wider (fail-closed: a half-seeded record too).
pub fn blind(r: &AttemptRecord) -> bool {
    r.seeded_from.is_none()
        && r.steer_note.is_none()
        && r.provider_kind != HUMAN_KIND
        && (r.provider == EXTERNAL_KIND || r.provider_kind == EXTERNAL_KIND)
        && r.requester.is_none()
}

/// `provider_kind` (and profile name) of the trace-backed hand-off provider.
pub const EXTERNAL_KIND: &str = "external";
/// The subdirectory of a unit's `traces/` that holds the hand-offs of its
/// chat-requested attempts (docs/CHAT-PANE-DESIGN.md §4.1).
pub const CHAT_TRACES: &str = "chat";

/// `migration/units/<unit>/attempts/<attempt-id>/`.
pub fn attempt_dir(ledger: &Ledger, unit: &str, attempt: &str) -> PathBuf {
    ledger.unit_dir(unit).join("attempts").join(attempt)
}

/// Content-derived driver-attempt id: `d-` + 12 hex of blake3(`driver` ‖ NUL ‖
/// unit ‖ NUL ‖ unit_source ‖ NUL ‖ provider_kind ‖ NUL ‖ model ‖ NUL ‖
/// generate request_key). A separate derivation from [`attempt_id`], which
/// never mixes in a stage (migrate ids are frozen).
pub fn driver_attempt_id(
    unit: &str,
    unit_source: &str,
    provider_kind: &str,
    model: &str,
    generate_request_key: &str,
) -> String {
    driver_attempt_id_with(
        unit,
        unit_source,
        provider_kind,
        model,
        generate_request_key,
        None,
    )
}

/// [`driver_attempt_id`] of a driver attempt with `requester` (the
/// cockpit's chat, docs/COCKPIT-WRAPPER-DESIGN.md §9.4): unchanged without
/// one; with one, `‖ NUL ‖ "requester:" requester` is mixed in, as
/// [`attempt_id_with`] does, so a chat-requested driver attempt never
/// shares a directory with a blind one of the same inputs.
pub fn driver_attempt_id_with(
    unit: &str,
    unit_source: &str,
    provider_kind: &str,
    model: &str,
    generate_request_key: &str,
    requester: Option<&str>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in [DRIVER_STAGE, unit, unit_source, provider_kind, model] {
        hasher.update(part.as_bytes());
        hasher.update(b"\0");
    }
    hasher.update(generate_request_key.as_bytes());
    if let Some(requester) = requester {
        hasher.update(b"\0requester:");
        hasher.update(requester.as_bytes());
    }
    format!("d-{}", &hasher.finalize().to_hex().to_string()[..12])
}

/// Whether `id` names a driver-generation attempt (`d-…`), whose record
/// lives under `driver-attempts/` and whose hand-offs under
/// `driver-traces/`.
pub fn is_driver_attempt(id: &str) -> bool {
    id.starts_with("d-")
}

/// `migration/units/<unit>/driver-attempts/<attempt-id>/`.
pub fn driver_attempt_dir(ledger: &Ledger, unit: &str, attempt: &str) -> PathBuf {
    ledger.unit_dir(unit).join("driver-attempts").join(attempt)
}

impl AttemptRecord {
    /// Atomic pretty-JSON write of `attempt.json` inside the attempt dir.
    /// Refuses a record no reader would accept: a `requester` outside the
    /// closed set, or a `schema_version` other than the one its `requester`
    /// implies ([`schema_version_for`]) — never a record that would make its
    /// whole unit unreadable (§R4 CS-11).
    pub fn store(&self, dir: &Path) -> Result<(), Error> {
        if let Some(other) = self.requester.as_deref().filter(|r| *r != REQUESTER_CHAT) {
            return Err(Error::Invariant(format!(
                "attempt {}: an unknown requester {:?}",
                printable(&self.id, 64),
                printable(other, 32)
            )));
        }
        if let Some(other) = self.note_by.as_deref().filter(|n| !NOTE_BY.contains(n)) {
            return Err(Error::Invariant(format!(
                "attempt {}: an unknown note_by {:?}",
                printable(&self.id, 64),
                printable(other, 32)
            )));
        }
        let want = schema_version_for(self.requester.as_deref());
        if self.schema_version != want {
            return Err(Error::Invariant(format!(
                "attempt {}: schema_version {} with requester {:?} (must be {want})",
                printable(&self.id, 64),
                self.schema_version,
                self.requester.as_deref().map(|r| printable(r, 32))
            )));
        }
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize attempt: {e}")))?;
        text.push('\n');
        crate::ledger::write_atomic(&dir.join("attempt.json"), text.as_bytes())
    }

    /// Load an attempt record, refusing newer schema versions.
    pub fn load(dir: &Path) -> Result<AttemptRecord, Error> {
        let path = dir.join("attempt.json");
        let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        let rec: AttemptRecord =
            serde_json::from_str(&text).map_err(|e| Error::parse(&path, e.to_string()))?;
        if rec.schema != ATTEMPT_SCHEMA_NAME {
            return Err(Error::parse(&path, "not a ruharness-attempt file"));
        }
        if rec.schema_version > ATTEMPT_SCHEMA_MAX_READ {
            return Err(Error::SchemaTooNew {
                path,
                found: rec.schema_version,
                supported: ATTEMPT_SCHEMA_MAX_READ,
            });
        }
        // The label is closed and tied to the version: every reader refuses
        // the same hostile records, so no two can disagree about one.
        match rec.requester.as_deref() {
            Some(REQUESTER_CHAT) | None => {}
            Some(other) => {
                return Err(Error::parse(
                    &path,
                    format!("an unknown requester {:?}", printable(other, 32)),
                ))
            }
        }
        if rec.schema_version != schema_version_for(rec.requester.as_deref()) {
            return Err(Error::parse(
                &path,
                format!(
                    "schema_version {} does not match its requester (a labelled record is \
                     version {ATTEMPT_SCHEMA_VERSION_LABELLED}, an unlabelled one \
                     {ATTEMPT_SCHEMA_VERSION})",
                    rec.schema_version
                ),
            ));
        }
        Ok(rec)
    }
}

/// All migrate attempt records for a unit, sorted by id (display order only).
pub fn load_unit_attempts(ledger: &Ledger, unit: &str) -> Result<Vec<AttemptRecord>, Error> {
    load_records(&ledger.unit_dir(unit).join("attempts"))
}

/// All driver-generation attempt records for a unit, sorted by id.
pub fn load_unit_driver_attempts(ledger: &Ledger, unit: &str) -> Result<Vec<AttemptRecord>, Error> {
    load_records(&ledger.unit_dir(unit).join("driver-attempts"))
}

/// One migrate attempt of `unit` by id, for callers that take the id from
/// outside (`--attempt`, `harness promote`, a client): `id` must be a clean
/// path segment (never joined otherwise), the record filed under it must
/// carry that id (the attempts ledger is target-owned input — a record
/// posing under another directory's name is refused, not trusted) and
/// belong to `unit`. `None` when there is no such attempt.
pub fn load_pinned(ledger: &Ledger, unit: &str, id: &str) -> Result<Option<AttemptRecord>, Error> {
    load_pinned_in(attempt_dir(ledger, unit, id), unit, id)
}

/// [`load_pinned`] for a driver-generation attempt (`driver-attempts/`).
pub fn load_pinned_driver(
    ledger: &Ledger,
    unit: &str,
    id: &str,
) -> Result<Option<AttemptRecord>, Error> {
    load_pinned_in(driver_attempt_dir(ledger, unit, id), unit, id)
}

fn load_pinned_in(dir: PathBuf, unit: &str, id: &str) -> Result<Option<AttemptRecord>, Error> {
    if !crate::plan::is_clean_segment(id) {
        return Err(Error::Invariant(format!(
            "{:?} is not an attempt id",
            printable(id, 64)
        )));
    }
    let record = match AttemptRecord::load(&dir) {
        Ok(record) => record,
        Err(e) if e.is_not_found() => return Ok(None),
        Err(e) => return Err(e),
    };
    if record.id != id {
        return Err(Error::Invariant(format!(
            "{} holds a record with id {:?}, not `{id}` — the attempts ledger is inconsistent; \
             refusing to touch it",
            dir.join("attempt.json").display(),
            printable(&record.id, 64)
        )));
    }
    if record.unit != unit {
        return Err(Error::Invariant(format!(
            "attempt {id} belongs to unit `{}`, not `{unit}`",
            printable(&record.unit, 64)
        )));
    }
    Ok(Some(record))
}

/// The `(unit_source, driver)` digests an attempt of `unit` is bound to when
/// recorded against the CURRENT tree — derived exactly as the executor
/// records them: the include-closure file-set hash and the driver file hash
/// (`[unit.oracle] driver`, else the unit's default `driver.c`; `""` when
/// the file does not exist). The binding half of R-5
/// (docs/REPLAY-DESIGN.md §R): `bench`, `harness promote`, `harness
/// override`, a steer seed and the review cockpit all use this one function.
pub fn current_binding(
    ctx: &crate::TargetContext,
    facts: &crate::Facts,
    unit: &crate::Unit,
) -> Result<(String, String), Error> {
    let closure = facts.include_closure(&unit.files);
    let unit_source = crate::hash::file_set_hash_on_disk(&ctx.root, &closure)?;
    binding_with_source(ctx, unit, unit_source)
}

/// [`current_binding`] for a reading of every piece: the facts indexed and
/// each source file hashed once for the whole reading (`lookup`). The same
/// digests and the same errors.
pub fn current_binding_in(
    ctx: &crate::TargetContext,
    lookup: &crate::deps::Lookup<'_>,
    facts: &crate::Facts,
    unit: &crate::Unit,
) -> Result<(String, String), Error> {
    let closure = lookup.include_closure(facts, &unit.files);
    let unit_source = lookup.file_set_hash_on_disk(&ctx.root, &closure)?;
    binding_with_source(ctx, unit, unit_source)
}

/// [`current_binding_in`] as every reading of a piece takes it: a file of it
/// that is gone reads as [`crate::test_program::UNREADABLE_DIGEST`], and binds
/// nothing.
pub fn binding_as_read(
    ctx: &crate::TargetContext,
    lookup: &crate::deps::Lookup<'_>,
    facts: &crate::Facts,
    unit: &crate::Unit,
) -> Result<(String, String), Error> {
    let gone = crate::test_program::UNREADABLE_DIGEST;
    match current_binding_in(ctx, lookup, facts, unit) {
        Err(e) if e.is_not_found() => Ok((gone.into(), gone.into())),
        read => read,
    }
}

/// [`current_binding`] once its `unit_source` is hashed: the driver's half.
fn binding_with_source(
    ctx: &crate::TargetContext,
    unit: &crate::Unit,
    unit_source: String,
) -> Result<(String, String), Error> {
    let ledger = Ledger::of(ctx);
    // The piece holding `main` has no test program: its attempts bind the
    // fixed value in its place, whatever file lies where a driver would.
    if unit.holds_main() {
        return Ok((unit_source, crate::program::NO_DRIVER_DIGEST.to_string()));
    }
    let driver_path = match unit.oracle_param_str("driver") {
        Some(rel) => ctx.root.join(rel),
        None => ledger.driver_path(&unit.id),
    };
    let driver = if driver_path.exists() {
        crate::hash::file_hash(&driver_path)?
    } else {
        String::new()
    };
    Ok((unit_source, driver))
}

/// The content hash of the unit's crate on disk (`units/<id>/<rust_crate>/`,
/// crate-relative paths — what every `candidate_digest` is, the program
/// crate's without its harness files, [`crate::program::crate_digest_of`]),
/// `None` when the unit has no `rust_crate` or the crate has no
/// `Cargo.toml`.
pub fn unit_crate_digest(ledger: &Ledger, unit: &crate::Unit) -> Result<Option<String>, Error> {
    unit.oracle_param_str("rust_crate")
        .map(|name| ledger.unit_dir(&unit.id).join(name))
        .filter(|dir| dir.join("Cargo.toml").is_file())
        .map(|dir| crate::program::crate_digest_of(unit, &dir))
        .transpose()
}

/// Who authored an attempt's candidate, judged by its `seeded_from` lineage
/// (docs/TUI-DESIGN.md §2, §R2 1–3). A steer attempt is model output under
/// a reviewer's note: the note is free human text (it may carry the fix, or
/// benchmark vectors the model must never see — docs/M4-DESIGN.md §2), and
/// a seed's whole candidate is shown to the model as its current code — so
/// only an UNSEEDED model attempt is unassisted pipeline output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authorship<'a> {
    /// A model attempt with no seed: unassisted pipeline output.
    Pipeline,
    /// A model attempt seeded — directly or through other steer attempts —
    /// from model attempts only (or from a seed missing from the ledger,
    /// whose lineage cannot be proved): guided by a reviewer's note.
    Steered,
    /// A human (override) attempt, or a steer attempt whose seed chain
    /// reaches one: carries that human attempt (a hand edit revised by the
    /// model is still a hand edit).
    Human(&'a AttemptRecord),
    /// An unseeded model attempt labelled `requester: chat`: its turns may
    /// have been answered in a chat that saw the conversation and the
    /// repository — never unassisted pipeline output
    /// (docs/CHAT-PANE-DESIGN.md §4.2).
    Chat,
}

/// The [`Authorship`] of `record` among the unit's `records`: follows
/// `seeded_from` through `records` (never only through the green ones — a
/// red hand edit a steer attempt fixed is still its origin), bounded by the
/// number of records, so a hand-edited cycle cannot loop.
pub fn authorship<'a>(records: &'a [AttemptRecord], record: &'a AttemptRecord) -> Authorship<'a> {
    let mut current = record;
    for _ in 0..=records.len() {
        if current.provider_kind == HUMAN_KIND {
            return Authorship::Human(current);
        }
        let Some(seed) = current.seeded_from.as_deref() else {
            break;
        };
        match records.iter().find(|r| r.id == seed && r.stage.is_none()) {
            Some(next) => current = next,
            None => break,
        }
    }
    if record.seeded_from.is_some() {
        Authorship::Steered
    } else if record.requester.is_some() {
        Authorship::Chat
    } else {
        Authorship::Pipeline
    }
}

/// Which recorded attempt produced the unit's crate on disk (R-5,
/// docs/REPLAY-DESIGN.md §R, as extended by docs/TUI-DESIGN.md §5.2 and
/// §R2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provenance<'a> {
    /// No green attempt bound to the current inputs has the crate's digest
    /// (on a verified unit: "provenance unknown").
    None,
    /// Exactly one unassisted MODEL attempt did — the pipeline produced the
    /// crate.
    Pipeline(&'a AttemptRecord),
    /// Several unassisted model attempts did (ambiguous provenance), in id
    /// order.
    Ambiguous(Vec<&'a AttemptRecord>),
    /// No unassisted model attempt did, but a steer attempt of model-only
    /// lineage did ([`Authorship::Steered`]; the lowest id when several):
    /// pipeline output guided by a reviewer's note — never counted as
    /// unassisted pipeline output.
    Steered(&'a AttemptRecord),
    /// No unassisted or steered attempt did, but a chat-requested one did
    /// ([`Authorship::Chat`]; the lowest id when several): never counted as
    /// unassisted pipeline output (docs/CHAT-PANE-DESIGN.md §4.2).
    Chat(&'a AttemptRecord),
    /// Only attempts of human lineage did ([`Authorship::Human`]; the
    /// matched attempt, lowest id — [`authorship`] names its human origin):
    /// a hand edit, never counted as the pipeline's.
    Human(&'a AttemptRecord),
}

/// The ONE implementation of R-5: among `records`, the green attempts bound
/// to the current `unit_source` AND `driver` whose `candidate_digest` equals
/// `crate_digest`; a steer attempt that reproduced its seed's candidate is
/// collapsed into its seed (the seed is the provenance); then, by
/// [`authorship`]: exactly one unassisted model attempt →
/// [`Provenance::Pipeline`], several → [`Provenance::Ambiguous`]; else a
/// steered one → [`Provenance::Steered`]; else a chat-requested one →
/// [`Provenance::Chat`]; else one of human lineage →
/// [`Provenance::Human`]; none → [`Provenance::None`]. Not the `promoted`
/// flag: an older attempt keeps it after a newer one replaced its crate.
pub fn provenance<'a>(
    records: &'a [AttemptRecord],
    unit_source: &str,
    driver: &str,
    crate_digest: Option<&str>,
) -> Provenance<'a> {
    let Some(digest) = crate_digest else {
        return Provenance::None;
    };
    let matches: Vec<&AttemptRecord> = records
        .iter()
        .filter(|r| {
            r.stage.is_none()
                && r.outcome == "green"
                && r.unit_source == unit_source
                && r.driver == driver
                && !r.candidate_digest.is_empty()
                && r.candidate_digest == digest
        })
        .collect();
    let seeded_by_a_match = |r: &AttemptRecord| {
        r.seeded_from
            .as_deref()
            .is_some_and(|seed| matches.iter().any(|m| m.id == seed))
    };
    let mut model: Vec<&AttemptRecord> = Vec::new();
    let mut steered: Vec<&AttemptRecord> = Vec::new();
    let mut chat: Vec<&AttemptRecord> = Vec::new();
    let mut human: Vec<&AttemptRecord> = Vec::new();
    for r in &matches {
        if seeded_by_a_match(r) {
            continue;
        }
        match authorship(records, r) {
            Authorship::Pipeline => model.push(r),
            Authorship::Steered => steered.push(r),
            Authorship::Chat => chat.push(r),
            Authorship::Human(_) => human.push(r),
        }
    }
    for bucket in [&mut model, &mut steered, &mut chat, &mut human] {
        bucket.sort_by(|a, b| a.id.cmp(&b.id));
    }
    match (model.len(), steered.first(), chat.first(), human.first()) {
        (1, _, _, _) => Provenance::Pipeline(model[0]),
        (0, Some(s), _, _) => Provenance::Steered(s),
        (0, None, Some(c), _) => Provenance::Chat(c),
        (0, None, None, Some(h)) => Provenance::Human(h),
        (0, None, None, None) => Provenance::None,
        _ => Provenance::Ambiguous(model),
    }
}

/// The try behind a unit's Rust in use, found by [`try_in_use`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TryInUse<'a> {
    /// The try a new steer try is seeded from: [`provenance`]'s match (the
    /// lowest id when several share the crate).
    pub found: &'a AttemptRecord,
    /// Every model try (not of human lineage) whose candidate is the crate,
    /// bound to today's inputs, in id order — `found` among them.
    pub sharing: Vec<&'a AttemptRecord>,
}

/// Why no try behind a unit's Rust in use can be continued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoTryInUse<'a> {
    /// The Rust in use is a hand edit (`harness override`, or a try seeded
    /// from one): the matched attempt.
    HandEdited(&'a AttemptRecord),
    /// A finished try made the Rust in use, but it is bound to older
    /// inputs: `source_changed` when the piece's C changed since, else its
    /// test program did.
    Unbound {
        /// The try (lowest id).
        id: &'a str,
        /// The C changed (else: the test program).
        source_changed: bool,
    },
    /// No try's candidate is the Rust in use (edited outside the harness).
    NoMatch,
}

/// The try behind the unit's crate `crate_digest` ([`unit_crate_digest`]),
/// by the same matching as [`provenance`] (the cockpit's): a model try —
/// unassisted, steered or asked in chat — whose green candidate is the
/// crate, bound to today's `unit_source` and `driver`; several sharing it:
/// the lowest id of the bucket provenance picks. Refused, with the reason,
/// when the crate is a hand edit, when only tries bound to older inputs
/// made it, or when no try did.
pub fn try_in_use<'a>(
    records: &'a [AttemptRecord],
    unit_source: &str,
    driver: &str,
    crate_digest: &str,
) -> Result<TryInUse<'a>, NoTryInUse<'a>> {
    let found = match provenance(records, unit_source, driver, Some(crate_digest)) {
        Provenance::Pipeline(r) | Provenance::Steered(r) | Provenance::Chat(r) => r,
        Provenance::Ambiguous(v) => match v.first() {
            Some(r) => *r,
            None => return Err(NoTryInUse::NoMatch),
        },
        Provenance::Human(r) => return Err(NoTryInUse::HandEdited(r)),
        Provenance::None => {
            let mut old: Vec<&AttemptRecord> = records
                .iter()
                .filter(|r| {
                    r.stage.is_none()
                        && r.outcome == "green"
                        && !r.candidate_digest.is_empty()
                        && r.candidate_digest == crate_digest
                })
                .collect();
            old.sort_by(|a, b| a.id.cmp(&b.id));
            return Err(match old.first() {
                Some(r) if matches!(authorship(records, r), Authorship::Human(_)) => {
                    NoTryInUse::HandEdited(r)
                }
                Some(r) => NoTryInUse::Unbound {
                    id: &r.id,
                    source_changed: r.unit_source != unit_source,
                },
                None => NoTryInUse::NoMatch,
            });
        }
    };
    let mut sharing: Vec<&AttemptRecord> = records
        .iter()
        .filter(|r| {
            r.stage.is_none()
                && r.outcome == "green"
                && r.unit_source == unit_source
                && r.driver == driver
                && r.candidate_digest == crate_digest
                && !matches!(authorship(records, r), Authorship::Human(_))
        })
        .collect();
    sharing.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(TryInUse { found, sharing })
}

/// `text` reduced to printable ASCII and cut to `max_bytes`.
fn printable(text: &str, max_bytes: usize) -> String {
    text.chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { '?' })
        .take(max_bytes)
        .collect()
}

fn load_records(dir: &Path) -> Result<Vec<AttemptRecord>, Error> {
    let dir = dir.to_path_buf();
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(&dir, e))?;
        if entry.path().join("attempt.json").exists() {
            let record = AttemptRecord::load(&entry.path())?;
            // A record filed under another directory would let one attempt
            // pose as another (provenance, supersession): refused.
            if entry.file_name().to_str() != Some(record.id.as_str()) {
                return Err(Error::parse(
                    entry.path().join("attempt.json"),
                    "the record's id is not its directory name",
                ));
            }
            out.push(record);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// `superseded.jsonl` schema name (docs/REPLAY-DESIGN.md §R R-7).
pub const SUPERSEDED_SCHEMA_NAME: &str = "ruharness-superseded";
/// `superseded.jsonl` schema version.
pub const SUPERSEDED_SCHEMA_VERSION: u64 = 1;
/// Longest `reason` kept (it is echoed in reports).
const MAX_REASON_BYTES: usize = 400;
/// Largest `superseded.jsonl` read.
const MAX_SUPERSEDED_BYTES: u64 = 1024 * 1024;

/// One line of `migration/units/<unit>/superseded.jsonl`: a finished attempt
/// that is EXPECTED not to reproduce any more, and the attempt that replaced
/// it. Hand-written, committed, reviewed; `bench check --replay` verifies
/// every entry (docs/REPLAY-DESIGN.md §R R-7) — a line never excuses an
/// integrity failure, and an entry for an attempt that still reproduces is
/// itself a problem.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Supersession {
    /// Always [`SUPERSEDED_SCHEMA_NAME`].
    pub schema: String,
    /// Schema version.
    pub schema_version: u64,
    /// The superseded attempt's id.
    pub attempt: String,
    /// `migrate` | `driver`.
    pub stage: String,
    /// Why (free text, reviewed; echoed printable and bounded).
    pub reason: String,
    /// The finished attempt that replaced it (same unit, stage and inputs).
    pub superseded_by: String,
    /// Set when the superseded attempt was NOT green: the judge accepts now
    /// what it rejected then — always listed, never implied.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loosening: bool,
}

/// The unit's supersession entries, the LATEST line per `(stage, attempt)`
/// winning, in file order of those lines. Absent file = none. The file is
/// target-owned input: a symlink, a malformed line, an unknown schema, a
/// stage other than `migrate`/`driver`, or an id that is not a clean
/// segment is an error naming the line.
pub fn load_supersessions(ledger: &Ledger, unit: &str) -> Result<Vec<Supersession>, Error> {
    let path = ledger.unit_dir(unit).join("superseded.jsonl");
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(&path, e)),
    };
    if !meta.file_type().is_file() {
        return Err(Error::parse(
            &path,
            "not a regular file (symlinks are refused)",
        ));
    }
    if meta.len() > MAX_SUPERSEDED_BYTES {
        return Err(Error::parse(
            &path,
            format!("larger than {MAX_SUPERSEDED_BYTES} bytes"),
        ));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    let mut out: Vec<Supersession> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let bad = |why: String| Error::parse(&path, format!("line {}: {why}", n + 1));
        let entry: Supersession = serde_json::from_str(line).map_err(|e| bad(e.to_string()))?;
        if entry.schema != SUPERSEDED_SCHEMA_NAME {
            return Err(bad("not a ruharness-superseded line".into()));
        }
        if entry.schema_version > SUPERSEDED_SCHEMA_VERSION {
            return Err(Error::SchemaTooNew {
                path: path.clone(),
                found: entry.schema_version,
                supported: SUPERSEDED_SCHEMA_VERSION,
            });
        }
        if entry.stage != "migrate" && entry.stage != DRIVER_STAGE {
            return Err(bad("stage must be `migrate` or `driver`".into()));
        }
        for id in [&entry.attempt, &entry.superseded_by] {
            if !crate::plan::is_clean_segment(id) {
                return Err(bad("attempt ids must be clean path segments".into()));
            }
        }
        if entry.attempt == entry.superseded_by {
            return Err(bad("an attempt cannot supersede itself".into()));
        }
        if entry.reason.trim().is_empty() || entry.reason.len() > MAX_REASON_BYTES {
            return Err(bad(format!("reason must be 1..={MAX_REASON_BYTES} bytes")));
        }
        out.retain(|e| !(e.stage == entry.stage && e.attempt == entry.attempt));
        out.push(entry);
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn supersessions_load_latest_wins_and_refuse_bad_lines() {
        let root = std::env::temp_dir().join(format!("ruharness-supersede-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ledger = Ledger::new(root.clone());
        let dir = ledger.unit_dir("u");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load_supersessions(&ledger, "u").unwrap().is_empty());
        let line = |attempt: &str, reason: &str| {
            format!(
                "{{\"schema\":\"ruharness-superseded\",\"schema_version\":1,\"attempt\":\"{attempt}\",\
                 \"stage\":\"migrate\",\"reason\":\"{reason}\",\"superseded_by\":\"a-b\"}}\n"
            )
        };
        let path = dir.join("superseded.jsonl");
        std::fs::write(
            &path,
            line("a-a", "first") + &line("a-a", "second") + &line("a-c", "x"),
        )
        .unwrap();
        let got = load_supersessions(&ledger, "u").unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got[0].attempt.as_str(), got[0].reason.as_str()),
            ("a-a", "second")
        );
        assert_eq!(
            (got[1].attempt.as_str(), got[1].reason.as_str()),
            ("a-c", "x")
        );
        assert!(!got[0].loosening);
        for (bad, expect) in [
            (line("../x", "r"), "clean path segments"),
            (line("a-b", "self"), "cannot supersede itself"),
            (line("a-a", ""), "reason must be"),
            (
                line("a-a", "r").replace("ruharness-superseded", "other"),
                "not a ruharness-superseded line",
            ),
            (
                line("a-a", "r").replace("\"migrate\"", "\"verify\""),
                "stage must be",
            ),
            (
                line("a-a", "r").replace("\"schema_version\":1", "\"schema_version\":2"),
                "schema_version 2",
            ),
        ] {
            std::fs::write(&path, &bad).unwrap();
            let err = load_supersessions(&ledger, "u").unwrap_err();
            assert!(err.to_string().contains(expect), "{bad} -> {err}");
        }
        #[cfg(unix)]
        {
            std::fs::remove_file(&path).unwrap();
            let real = root.join("elsewhere.jsonl");
            std::fs::write(&real, line("a-a", "r")).unwrap();
            std::os::unix::fs::symlink(&real, &path).unwrap();
            let err = load_supersessions(&ledger, "u").unwrap_err();
            assert!(err.to_string().contains("symlinks are refused"), "{err}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn attempt_ids_are_content_derived() {
        let a = attempt_id("u1", "blake3:s", "blake3:d", "anthropic", "m", "abcd1234");
        let b = attempt_id("u1", "blake3:s", "blake3:d", "anthropic", "m", "abcd1234");
        let c = attempt_id(
            "u1",
            "blake3:s",
            "blake3:d",
            "openai-compat",
            "m",
            "abcd1234",
        );
        assert_eq!(a, b);
        assert_ne!(a, c, "provider kind must distinguish attempts");
        assert!(a.starts_with("a-") && a.len() == 14, "{a}");
        let d = driver_attempt_id("u1", "blake3:s", "anthropic", "m", "abcd1234");
        assert!(d.starts_with("d-") && d.len() == 14, "{d}");
        assert_ne!(&d[2..], &a[2..]);
        // A chat-requested driver attempt: its own id; none: unchanged.
        let chat = |r| driver_attempt_id_with("u1", "blake3:s", "anthropic", "m", "abcd1234", r);
        assert_eq!(chat(None), d);
        assert_ne!(chat(Some(REQUESTER_CHAT)), d);
        assert!(is_driver_attempt(&d) && !is_driver_attempt(&a));
    }

    /// A driver attempt's first request is recognised through the driver
    /// derivation of its id — the check the chat's hand-off reading and
    /// answering rely on (the person's first live Make the test program
    /// was refused "not the one this attempt waits on", 2026-10-20).
    #[test]
    fn a_driver_attempts_first_request_is_recognised() {
        let key = "abcd1234";
        let base = AttemptRecord {
            step: 0,
            began: 0,
            awaiting: None,
            writer_notes: Vec::new(),
            linked: Vec::new(),
            driver_rules: 0,
            features: String::new(),
            program: String::new(),
            schema: "ruharness-attempt".into(),
            schema_version: 2,
            id: String::new(),
            unit: "u1".into(),
            stage: Some(DRIVER_STAGE.into()),
            provider: "external".into(),
            provider_kind: "external".into(),
            model: "m".into(),
            prompt_digest: String::new(),
            unit_source: "blake3:s".into(),
            driver: String::new(),
            toolchain: vec![],
            outcome: "in-progress".into(),
            turns: vec![],
            candidate_digest: String::new(),
            promoted: false,
            seeded_from: None,
            steer_note: None,
            seed_verdict: None,
            note_by: None,
            note: None,
            requester: Some(REQUESTER_CHAT.into()),
        };
        let driver = AttemptRecord {
            id: driver_attempt_id_with(
                "u1",
                "blake3:s",
                "external",
                "m",
                key,
                Some(REQUESTER_CHAT),
            ),
            ..base.clone()
        };
        assert!(first_request_of(&driver, key));
        assert!(!first_request_of(&driver, "ffff0000"));
        // A migrate attempt keeps its own derivation.
        let migrate = AttemptRecord {
            id: attempt_id_with(
                "u1",
                "blake3:s",
                "",
                "external",
                "m",
                key,
                Some(REQUESTER_CHAT),
            ),
            stage: None,
            ..base
        };
        assert!(first_request_of(&migrate, key));
        assert!(!first_request_of(&migrate, "ffff0000"));
    }

    const GOLDEN_M3_ID: &str = "a-7189df7f664d";

    #[test]
    fn migrate_ids_are_frozen() {
        // Golden: the M3 derivation must never change (recorded attempt dirs
        // are keyed by it). Value computed by the M3 implementation.
        let a = attempt_id("u1", "blake3:s", "blake3:d", "anthropic", "m", "abcd1234");
        assert_eq!(a, GOLDEN_M3_ID);
    }

    #[test]
    fn migrate_records_omit_stage() {
        let rec = AttemptRecord {
            step: 0,
            began: 0,
            awaiting: None,
            writer_notes: Vec::new(),
            linked: Vec::new(),
            driver_rules: 0,
            features: String::new(),
            program: String::new(),
            requester: None,
            schema: ATTEMPT_SCHEMA_NAME.into(),
            schema_version: 1,
            id: "a-000000000000".into(),
            unit: "u".into(),
            stage: None,
            provider: "p".into(),
            provider_kind: "k".into(),
            model: "m".into(),
            prompt_digest: String::new(),
            unit_source: String::new(),
            driver: String::new(),
            toolchain: vec![],
            outcome: "green".into(),
            turns: vec![],
            candidate_digest: String::new(),
            promoted: false,
            seeded_from: None,
            steer_note: None,
            seed_verdict: None,
            note_by: None,
            note: None,
        };
        let json = serde_json::to_string(&rec).unwrap();
        assert!(!json.contains("stage"), "{json}");
        let driver = AttemptRecord {
            stage: Some(DRIVER_STAGE.into()),
            ..rec
        };
        let json = serde_json::to_string(&driver).unwrap();
        assert!(
            json.contains(r#""unit":"u","stage":"driver","provider""#),
            "{json}"
        );
    }

    #[test]
    fn unknown_usage_serializes_as_null_not_zero() {
        let t = Turn {
            kind: "translate".into(),
            result: "green".into(),
            request_key: "abcd1234".into(),
            response_hash: "blake3:x".into(),
            input_tokens: None,
            output_tokens: None,
        };
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains("\"input_tokens\":null"), "{json}");
    }

    pub(crate) fn prov_rec(id: &str, kind: &str, outcome: &str, digest: &str) -> AttemptRecord {
        AttemptRecord {
            step: 0,
            began: 0,
            awaiting: None,
            writer_notes: Vec::new(),
            linked: Vec::new(),
            driver_rules: 0,
            features: String::new(),
            program: String::new(),
            requester: None,
            schema: ATTEMPT_SCHEMA_NAME.into(),
            schema_version: 1,
            id: id.into(),
            unit: "u".into(),
            stage: None,
            provider: kind.into(),
            provider_kind: kind.into(),
            model: "m".into(),
            prompt_digest: String::new(),
            unit_source: "blake3:src".into(),
            driver: "blake3:drv".into(),
            toolchain: vec![],
            outcome: outcome.into(),
            turns: vec![],
            candidate_digest: digest.into(),
            promoted: false,
            seeded_from: None,
            steer_note: None,
            seed_verdict: None,
            note_by: None,
            note: None,
        }
    }

    #[test]
    fn provenance_is_the_one_r5_rule() {
        let p = |recs: &[AttemptRecord], crate_digest: Option<&str>| match provenance(
            recs,
            "blake3:src",
            "blake3:drv",
            crate_digest,
        ) {
            Provenance::None => "none".to_string(),
            Provenance::Pipeline(r) => format!("pipeline:{}", r.id),
            Provenance::Steered(r) => format!("steered:{}", r.id),
            Provenance::Chat(r) => format!("chat:{}", r.id),
            // The matched attempt, then its human origin.
            Provenance::Human(r) => match authorship(recs, r) {
                Authorship::Human(origin) => format!("human:{}@{}", r.id, origin.id),
                other => panic!("Human provenance of {other:?} authorship"),
            },
            Provenance::Ambiguous(rs) => format!(
                "ambiguous:{}",
                rs.iter()
                    .map(|r| r.id.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        };
        let model = prov_rec("a-1", "external", "green", "blake3:c");
        // One model attempt: pipeline provenance.
        assert_eq!(
            p(std::slice::from_ref(&model), Some("blake3:c")),
            "pipeline:a-1"
        );
        // No crate, or a crate no attempt produced: none.
        assert_eq!(p(std::slice::from_ref(&model), None), "none");
        assert_eq!(p(std::slice::from_ref(&model), Some("blake3:x")), "none");
        // A RED attempt whose digest equals the crate is not provenance.
        let red = prov_rec("a-2", "external", "red", "blake3:c");
        assert_eq!(p(std::slice::from_ref(&red), Some("blake3:c")), "none");
        // Bound to superseded inputs: not provenance.
        let stale = AttemptRecord {
            driver: "blake3:old".into(),
            ..prov_rec("a-3", "external", "green", "blake3:c")
        };
        assert_eq!(p(std::slice::from_ref(&stale), Some("blake3:c")), "none");
        // A driver-stage record never is.
        let driver = AttemptRecord {
            stage: Some(DRIVER_STAGE.into()),
            ..prov_rec("d-1", "external", "green", "blake3:c")
        };
        assert_eq!(p(std::slice::from_ref(&driver), Some("blake3:c")), "none");
        // Two model attempts: ambiguous, in id order.
        let other = prov_rec("a-0", "anthropic", "green", "blake3:c");
        assert_eq!(
            p(&[model.clone(), other.clone()], Some("blake3:c")),
            "ambiguous:a-0,a-1"
        );
        // A steer attempt that reproduced its seed collapses into the seed.
        let steer = AttemptRecord {
            seeded_from: Some("a-1".into()),
            ..prov_rec("a-9", "external", "green", "blake3:c")
        };
        assert_eq!(
            p(&[model.clone(), steer.clone()], Some("blake3:c")),
            "pipeline:a-1"
        );
        // A human attempt alone: human provenance, never the pipeline's.
        let human = prov_rec("a-h", HUMAN_KIND, "green", "blake3:c");
        assert_eq!(
            p(std::slice::from_ref(&human), Some("blake3:c")),
            "human:a-h@a-h"
        );
        // A model attempt with the same candidate outranks the human one.
        assert_eq!(
            p(&[human.clone(), model.clone()], Some("blake3:c")),
            "pipeline:a-1"
        );
        // A model steer that reproduced a human seed: the human is the source.
        let steer_on_human = AttemptRecord {
            seeded_from: Some("a-h".into()),
            ..prov_rec("a-8", "external", "green", "blake3:c")
        };
        assert_eq!(
            p(&[human, steer_on_human], Some("blake3:c")),
            "human:a-h@a-h"
        );
    }

    /// docs/TUI-DESIGN.md §R2 1–2: a hand edit revised by the model is still
    /// a hand edit, and a steered crate is never unassisted pipeline output —
    /// whatever the steer attempt changed, however many hops away.
    #[test]
    fn provenance_follows_the_seed_lineage() {
        let p = |recs: &[AttemptRecord], crate_digest: &str| match provenance(
            recs,
            "blake3:src",
            "blake3:drv",
            Some(crate_digest),
        ) {
            Provenance::None => "none".to_string(),
            Provenance::Pipeline(r) => format!("pipeline:{}", r.id),
            Provenance::Steered(r) => format!("steered:{}", r.id),
            Provenance::Chat(r) => format!("chat:{}", r.id),
            Provenance::Human(r) => match authorship(recs, r) {
                Authorship::Human(origin) => format!("human:{}@{}", r.id, origin.id),
                other => panic!("Human provenance of {other:?} authorship"),
            },
            Provenance::Ambiguous(rs) => format!(
                "ambiguous:{}",
                rs.iter()
                    .map(|r| r.id.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        };
        let seeded = |id: &str, seed: &str, outcome: &str, digest: &str| AttemptRecord {
            seeded_from: Some(seed.into()),
            ..prov_rec(id, "external", outcome, digest)
        };
        for h_outcome in ["green", "red"] {
            let h = prov_rec("a-h", HUMAN_KIND, h_outcome, "blake3:h");
            // One hop: the model changed the hand edit (a new digest).
            let s = seeded("a-s", "a-h", "green", "blake3:s");
            assert_eq!(
                p(&[h.clone(), s.clone()], "blake3:s"),
                "human:a-s@a-h",
                "{h_outcome} human seed"
            );
            // Two hops, each changing the candidate.
            let t = seeded("a-t", "a-s", "green", "blake3:t");
            assert_eq!(
                p(&[h.clone(), s.clone(), t.clone()], "blake3:t"),
                "human:a-t@a-h",
                "{h_outcome} human seed, two hops"
            );
            // An unassisted model attempt with the same candidate outranks it.
            let m = prov_rec("a-m", "external", "green", "blake3:s");
            assert_eq!(p(&[h, s, m], "blake3:s"), "pipeline:a-m");
        }
        // Two hops back to the hand edit's own bytes: human either way.
        let h = prov_rec("a-h", HUMAN_KIND, "green", "blake3:h");
        let s = seeded("a-s", "a-h", "green", "blake3:s");
        let back = seeded("a-b", "a-s", "green", "blake3:h");
        assert!(p(&[h, s, back], "blake3:h").starts_with("human:"));
        // A model seed: steered, never pipeline — red seed or green.
        for m_outcome in ["green", "red"] {
            let m = prov_rec("a-m", "external", m_outcome, "blake3:m");
            let s = seeded("a-s", "a-m", "green", "blake3:s");
            assert_eq!(p(&[m.clone(), s.clone()], "blake3:s"), "steered:a-s");
            // A steer of the steer that reproduced it collapses into it.
            let again = seeded("a-t", "a-s", "green", "blake3:s");
            assert_eq!(p(&[m, s, again], "blake3:s"), "steered:a-s");
        }
        // A steered and a human match, no unassisted one: steered.
        let m = prov_rec("a-m", "external", "red", "blake3:m");
        let s = seeded("a-s", "a-m", "green", "blake3:c");
        let h = prov_rec("a-h", HUMAN_KIND, "green", "blake3:c");
        assert_eq!(p(&[m, s, h], "blake3:c"), "steered:a-s");
        // A seed missing from the ledger cannot be proved model: steered.
        let dangling = seeded("a-d", "a-gone", "green", "blake3:c");
        assert_eq!(p(&[dangling], "blake3:c"), "steered:a-d");
        // A hand-edited cycle terminates.
        let x = seeded("a-x", "a-y", "green", "blake3:c");
        let y = seeded("a-y", "a-x", "red", "blake3:y");
        assert_eq!(p(&[x, y], "blake3:c"), "steered:a-x");
    }

    #[test]
    fn authorship_walks_every_record_not_only_the_green_ones() {
        let h = prov_rec("a-h", HUMAN_KIND, "red", "");
        let s = AttemptRecord {
            seeded_from: Some("a-h".into()),
            ..prov_rec("a-s", "external", "red", "blake3:s")
        };
        let m = prov_rec("a-m", "external", "red", "");
        let records = [h.clone(), s.clone(), m.clone()];
        assert_eq!(authorship(&records, &h), Authorship::Human(&records[0]));
        assert_eq!(authorship(&records, &s), Authorship::Human(&records[0]));
        assert_eq!(authorship(&records, &m), Authorship::Pipeline);
        // A driver record of the same id is not a migrate seed.
        let driver = AttemptRecord {
            stage: Some(DRIVER_STAGE.into()),
            ..prov_rec("a-h", HUMAN_KIND, "green", "")
        };
        assert_eq!(authorship(&[driver, s.clone()], &s), Authorship::Steered);
    }

    /// The try behind the Rust in use: the one, the lowest of several
    /// sharing the crate, none, a hand edit, and one bound to older inputs.
    #[test]
    fn the_try_in_use() {
        let d = "blake3:c";
        let id = |r: Result<TryInUse, NoTryInUse>| match r {
            Ok(t) => format!(
                "{} [{}]",
                t.found.id,
                t.sharing
                    .iter()
                    .map(|r| r.id.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Err(NoTryInUse::HandEdited(r)) => format!("hand:{}", r.id),
            Err(NoTryInUse::Unbound { id, source_changed }) => {
                format!("unbound:{id}:{source_changed}")
            }
            Err(NoTryInUse::NoMatch) => "none".into(),
        };
        let find = |recs: &[AttemptRecord]| id(try_in_use(recs, "blake3:src", "blake3:drv", d));
        let one = [
            prov_rec("a-2", "external", "green", d),
            prov_rec("a-1", "external", "red", d),
            prov_rec("a-3", "external", "green", "blake3:other"),
        ];
        assert_eq!(find(&one), "a-2 [a-2]");
        // Several unassisted tries share the crate: the lowest id.
        let several = [
            prov_rec("a-5", "external", "green", d),
            prov_rec("a-4", "external", "green", d),
        ];
        assert_eq!(find(&several), "a-4 [a-4 a-5]");
        // A steer try that made the crate.
        let mut steer = prov_rec("a-7", "external", "green", d);
        steer.seeded_from = Some("a-6".into());
        steer.steer_note = Some("n".into());
        let steered = [prov_rec("a-6", "external", "green", "blake3:x"), steer];
        assert_eq!(find(&steered), "a-7 [a-7]");
        // None made it.
        assert_eq!(
            find(&[prov_rec("a-1", "external", "green", "blake3:x")]),
            "none"
        );
        assert_eq!(find(&[]), "none");
        // A hand edit.
        assert_eq!(find(&[prov_rec("a-8", HUMAN_KIND, "green", d)]), "hand:a-8");
        // Made by a try bound to an older test program, or older C.
        let mut old = prov_rec("a-9", "external", "green", d);
        old.driver = "blake3:old".into();
        assert_eq!(find(std::slice::from_ref(&old)), "unbound:a-9:false");
        old.unit_source = "blake3:old".into();
        assert_eq!(find(std::slice::from_ref(&old)), "unbound:a-9:true");
    }

    /// `note_by` is additive: absent, the record is byte-identical; present,
    /// it round-trips; a value outside the closed set is never written.
    #[test]
    fn the_note_by_field() {
        let rec = prov_rec("a-1", "external", "green", "blake3:c");
        assert!(!serde_json::to_string(&rec).unwrap().contains("note_by"));
        let mut speed = rec.clone();
        speed.seeded_from = Some("a-0".into());
        speed.steer_note = Some("Speed.".into());
        speed.note_by = Some(NOTE_BY_SPEED.into());
        let text = serde_json::to_string(&speed).unwrap();
        assert!(text.contains("\"note_by\":\"speed\""), "{text}");
        let back: AttemptRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(back, speed);
        assert!(speed_note_by(&back) && !speed_note_by(&rec));
        let root = std::env::temp_dir().join(format!("ruharness-note-by-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        speed.store(&root).unwrap();
        assert_eq!(AttemptRecord::load(&root).unwrap(), speed);
        assert_eq!(harness_note_by(&speed), Some(NOTE_BY_SPEED));
        // The note written from what is worth knowing: its own mark.
        let mut worth = speed.clone();
        worth.note_by = Some(NOTE_BY_WORTH_KNOWING.into());
        worth.store(&root).unwrap();
        assert_eq!(AttemptRecord::load(&root).unwrap(), worth);
        assert!(worth_knowing_note_by(&worth) && !speed_note_by(&worth));
        assert!(!worth_knowing_note_by(&speed));
        assert_eq!(harness_note_by(&worth), Some(NOTE_BY_WORTH_KNOWING));
        assert_eq!(harness_note_by(&rec), None);
        speed.note_by = Some("someone".into());
        assert_eq!(harness_note_by(&speed), None);
        let err = speed.store(&root).unwrap_err().to_string();
        assert!(err.contains("an unknown note_by"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn additive_fields_are_omitted_when_absent() {
        let rec = prov_rec("a-1", "external", "green", "blake3:c");
        let json = serde_json::to_string(&rec).unwrap();
        for key in ["seeded_from", "steer_note", "\"note\""] {
            assert!(!json.contains(key), "{key} in {json}");
        }
        let steer = AttemptRecord {
            seeded_from: Some("a-0".into()),
            steer_note: Some("use an iterator".into()),
            ..rec
        };
        let back: AttemptRecord =
            serde_json::from_str(&serde_json::to_string(&steer).unwrap()).unwrap();
        assert_eq!(back, steer);
    }

    /// A record without `driver_rules` (every one written before it existed)
    /// reads as 0 and is written back byte for byte; a Rust try never
    /// carries it; a test-program try's rules are written and read back.
    #[test]
    fn driver_rules_are_omitted_at_zero_and_kept_otherwise() {
        let root =
            std::env::temp_dir().join(format!("ruharness-driver-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old_dir, again_dir) = (root.join("old"), root.join("again"));
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&again_dir).unwrap();
        let old = AttemptRecord {
            stage: Some(DRIVER_STAGE.into()),
            ..prov_rec("d-000000000001", "external", "blocked", "")
        };
        old.store(&old_dir).unwrap();
        let old_bytes = std::fs::read(old_dir.join("attempt.json")).unwrap();
        assert!(!String::from_utf8_lossy(&old_bytes).contains("driver_rules"));
        let read = AttemptRecord::load(&old_dir).unwrap();
        assert_eq!(read.driver_rules, 0);
        read.store(&again_dir).unwrap();
        assert_eq!(
            std::fs::read(again_dir.join("attempt.json")).unwrap(),
            old_bytes
        );

        // A Rust try: none written.
        let rust = prov_rec("a-000000000001", "external", "green", "blake3:c");
        assert_eq!(rust.driver_rules, 0);
        assert!(!serde_json::to_string(&rust)
            .unwrap()
            .contains("driver_rules"));

        // A test-program try of today's rules: written, and read back.
        let today = AttemptRecord {
            driver_rules: crate::driver::DRIVER_RULES,
            ..old
        };
        today.store(&again_dir).unwrap();
        let text = std::fs::read_to_string(again_dir.join("attempt.json")).unwrap();
        assert!(
            text.contains(&format!(
                "\"driver_rules\": {}",
                crate::driver::DRIVER_RULES
            )) || text.contains(&format!("\"driver_rules\":{}", crate::driver::DRIVER_RULES)),
            "{text}"
        );
        assert_eq!(AttemptRecord::load(&again_dir).unwrap(), today);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// docs/CHAT-PANE-DESIGN.md §4.1: an unlabelled record stays version 1
    /// and byte-identical; a labelled one is version 2; the label is closed
    /// and tied to the version, on store and on load.
    #[test]
    fn the_requester_label_is_closed_and_tied_to_the_schema_version() {
        let root = std::env::temp_dir().join(format!("ruharness-requester-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let plain = prov_rec("a-000000000001", "external", "green", "blake3:c");
        let text = serde_json::to_string(&plain).unwrap();
        assert!(!text.contains("requester"), "{text}");
        assert_eq!(schema_version_for(None), 1);
        plain.store(&root).unwrap();
        assert_eq!(AttemptRecord::load(&root).unwrap(), plain);
        let mut chat = plain.clone();
        chat.requester = Some(REQUESTER_CHAT.into());
        chat.schema_version = schema_version_for(Some(REQUESTER_CHAT));
        assert_eq!(chat.schema_version, 2);
        chat.store(&root).unwrap();
        assert_eq!(AttemptRecord::load(&root).unwrap(), chat);
        // store refuses a version its label does not imply
        for (requester, version) in [(Some(REQUESTER_CHAT), 1), (None, 2)] {
            let mut bad = plain.clone();
            bad.requester = requester.map(str::to_string);
            bad.schema_version = version;
            let err = bad.store(&root).unwrap_err().to_string();
            assert!(err.contains("schema_version"), "{err}");
        }
        // ... and a label outside the closed set, whatever its version (§R
        // CS-11): nothing is written.
        let mut bad = chat.clone();
        bad.requester = Some("someone".into());
        let err = bad.store(&root).unwrap_err().to_string();
        assert!(err.contains("unknown requester"), "{err}");
        assert_eq!(AttemptRecord::load(&root).unwrap(), chat);
        // load refuses a hostile record, whatever wrote it
        let write = |value: serde_json::Value| {
            std::fs::write(root.join("attempt.json"), value.to_string()).unwrap();
        };
        let mut v = serde_json::to_value(&chat).unwrap();
        v["requester"] = "someone".into();
        write(v);
        let err = AttemptRecord::load(&root).unwrap_err().to_string();
        assert!(err.contains("unknown requester"), "{err}");
        let mut v = serde_json::to_value(&chat).unwrap();
        v["schema_version"] = 1.into();
        write(v);
        assert!(AttemptRecord::load(&root)
            .unwrap_err()
            .to_string()
            .contains("does not match its requester"));
        let mut v = serde_json::to_value(&plain).unwrap();
        v["schema_version"] = 2.into();
        write(v);
        assert!(AttemptRecord::load(&root)
            .unwrap_err()
            .to_string()
            .contains("does not match its requester"));
        let mut v = serde_json::to_value(&chat).unwrap();
        v["schema_version"] = 3.into();
        write(v);
        assert!(matches!(
            AttemptRecord::load(&root),
            Err(Error::SchemaTooNew { found: 3, .. })
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_id_is_frozen_without_a_label_and_differs_with_one() {
        let args = ("u1", "blake3:s", "blake3:d", "external", "m", "abcd1234");
        let plain = attempt_id(args.0, args.1, args.2, args.3, args.4, args.5);
        assert_eq!(
            plain,
            attempt_id_with(args.0, args.1, args.2, args.3, args.4, args.5, None)
        );
        // The committed ledgers' ids depend on this: unchanged derivation.
        let mut hasher = blake3::Hasher::new();
        for part in [args.0, args.1, args.2, args.3, args.4] {
            hasher.update(part.as_bytes());
            hasher.update(b"\0");
        }
        hasher.update(args.5.as_bytes());
        assert_eq!(
            plain,
            format!("a-{}", &hasher.finalize().to_hex().to_string()[..12])
        );
        let chat = attempt_id_with(
            args.0,
            args.1,
            args.2,
            args.3,
            args.4,
            args.5,
            Some(REQUESTER_CHAT),
        );
        assert_ne!(plain, chat, "a chat attempt never shares a blind one's id");
        assert!(chat.starts_with("a-") && chat.len() == 14, "{chat}");
    }

    #[test]
    fn blind_is_unseeded_external_and_asked_for_by_no_chat() {
        let base = prov_rec("a-000000000001", "external", "in-progress", "");
        assert!(blind(&base));
        let mut chat = base.clone();
        chat.requester = Some(REQUESTER_CHAT.into());
        assert!(!blind(&chat), "a chat hand-off is not blind");
        let mut seeded = base.clone();
        seeded.seeded_from = Some("a-000000000000".into());
        seeded.steer_note = Some("n".into());
        assert!(!blind(&seeded));
        assert!(!blind(&prov_rec(
            "a-000000000002",
            "anthropic",
            "green",
            ""
        )));
        assert!(!blind(&prov_rec("a-000000000003", HUMAN_KIND, "green", "")));
    }

    #[test]
    fn chat_provenance_ranks_after_steered_and_before_human() {
        let chat = |id: &str| {
            let mut r = prov_rec(id, "external", "green", "blake3:c");
            r.requester = Some(REQUESTER_CHAT.into());
            r.schema_version = 2;
            r
        };
        let kind = |recs: &[AttemptRecord]| match provenance(
            recs,
            "blake3:src",
            "blake3:drv",
            Some("blake3:c"),
        ) {
            Provenance::Pipeline(r) => format!("pipeline:{}", r.id),
            Provenance::Steered(r) => format!("steered:{}", r.id),
            Provenance::Chat(r) => format!("chat:{}", r.id),
            Provenance::Human(r) => format!("human:{}", r.id),
            Provenance::Ambiguous(_) => "ambiguous".into(),
            Provenance::None => "none".into(),
        };
        let c = chat("a-00000000000c");
        assert_eq!(authorship(std::slice::from_ref(&c), &c), Authorship::Chat);
        assert_eq!(kind(std::slice::from_ref(&c)), "chat:a-00000000000c");
        let pipeline = prov_rec("a-00000000000a", "external", "green", "blake3:c");
        assert_eq!(
            kind(&[c.clone(), pipeline.clone()]),
            "pipeline:a-00000000000a",
            "the same candidate from the blind pipeline outranks a chat attempt"
        );
        let mut steer = prov_rec("a-00000000000b", "external", "green", "blake3:c");
        steer.seeded_from = Some("a-0000000000ff".into());
        steer.steer_note = Some("n".into());
        assert_eq!(kind(&[c.clone(), steer.clone()]), "steered:a-00000000000b");
        let human = prov_rec("a-00000000000d", HUMAN_KIND, "green", "blake3:c");
        assert_eq!(kind(&[c.clone(), human]), "chat:a-00000000000c");
        // A seeded chat attempt stays Steered: the label adds who asked.
        let mut chat_steer = steer.clone();
        chat_steer.requester = Some(REQUESTER_CHAT.into());
        assert_eq!(
            authorship(std::slice::from_ref(&chat_steer), &chat_steer),
            Authorship::Steered
        );
    }
}
