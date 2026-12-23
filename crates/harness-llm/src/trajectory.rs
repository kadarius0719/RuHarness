//! The trajectory engine the executor's stages share (docs/M4-DESIGN.md
//! §5.1): pose one unit to a model as a first turn plus up to
//! `max_repairs` STATELESS repair turns, judge every candidate, and journal
//! the trajectory in an attempts ledger. What differs between the stages —
//! prompts, emission spec, candidate writing and judging, the first turn's
//! kind, the attempts subdirectory, the id derivation and the record's
//! `stage` — is behind the private [`Stage`] trait; everything else here is
//! stage-blind.
//!
//! # Determinism
//!
//! Every step is a pure function of the target tree, the provider identity
//! and the model's replies: prompts contain no clock, counter, or absolute
//! path (tool output quoted as evidence has this machine's paths scrubbed:
//! candidate, target, toolchain, home and temp dirs), and the attempt id is
//! content-derived.
//!
//! # Re-runs never destroy evidence
//!
//! A FINISHED attempt (`outcome != "in-progress"`) is evidence. Under no
//! provider is its record, candidate, or judge record reset, deleted, or
//! rewritten with different content. What a re-run of the same
//! content-derived id does depends on the provider:
//!
//! - **trace-backed hand-off (`external`)**: an `in-progress` attempt is
//!   RESUMED in its directory — the normal rhythm of this provider, whose
//!   adapter errors with "awaiting response" (propagated unchanged) until
//!   the reply file exists; the earlier turns replay from their traces. A
//!   finished attempt is VERIFIED instead (see `replay` below): the
//!   deterministic trajectory is re-run in a scratch dir, must reproduce the
//!   record, and the on-disk record and candidate are returned untouched.
//!   With [`MigrateParams::retry`] the LATEST sample is verified instead,
//!   and only when it no longer reproduces (the judge or toolchain changed)
//!   is a new sample `<base-id>.r<N>` recorded, its turns answered from the
//!   recorded responses until a request differs (see
//!   [`Job::trace_backed_sample`]). One that ended cut short is the
//!   exception: its answer is put aside and its question asked again, as a
//!   new sample.
//! - **live providers**: every call is a fresh sample, so a finished attempt
//!   is refused ("already finished … pass --retry") before anything is
//!   touched or sent. With [`MigrateParams::retry`] the new sample gets its
//!   own id `<base-id>.r<N>` (N = 2, 3, … = 1 + the number of sample dirs
//!   that exist for the base id) and its own directory. Live calls are
//!   recorded under `<traces_dir>/<attempt-id>/` — per sample, never the
//!   shared root — so samples cannot overwrite each other's traces. An
//!   `in-progress` live attempt is what a crashed or interrupted run leaves
//!   behind: it is resumed by STARTING OVER in the same directory (its
//!   leftover candidate and judge record are dropped). The answers it had are
//!   in its traces and are judged, in the order they were given; a call is
//!   made only for what no answer is there for ([`Job::going_on`]).
//! - **`replay`** verifies a recorded attempt and writes nothing under the
//!   attempts ledger: the record pinned by `--attempt`, else the one whose
//!   first-turn `request_key` equals the one computed from the tree.
//!
//! # Verification is evidence-first (docs/REPLAY-DESIGN.md, §R authoritative)
//!
//! Verifying a finished attempt never re-derives its requests to find its
//! replies: every turn's RECORDED request/response pair is loaded by the key
//! the record holds (the sample's own trace dir when it has one, else the
//! root), read-only — no provider adapter is involved, so nothing is ever
//! sent or filed. Integrity comes first (each request re-serializes to its
//! key, each reply hashes to its `response_hash`, turn 1 matches
//! `prompt_digest`, the model matches, the id re-derives, the record is bound
//! to the current `unit_source`/`driver`). Then the trajectory is driven on
//! the recorded replies with HEAD's parser and judge in a scratch dir, and
//! every turn's `result`, the `candidate_digest` and the `outcome` must match
//! (the STRICT tier). HEAD still renders the request it would send at every
//! turn: a turn whose rendered key differs from the recorded one is
//! `drifted` (the CONFORMANCE report). A drifted REPAIR turn that differs
//! from its recorded request ONLY inside `[EVIDENCE]` is a strict failure
//! too — the repair evidence changed (nondeterminism, a leaked path, a
//! changed judge); a difference anywhere else is a template or input change,
//! reported as drift only.
//!
//! # Trust
//!
//! - C source, `facts.jsonl`, `plan.toml` and hazard records are hostile
//!   input. Source files are read only through clean relative paths that
//!   still resolve inside the target's `[target] source_dir` (R2: nothing
//!   else — held-out vectors above all — can reach a provider), and travel
//!   JSON-string-encoded with `<` escaped inside nonce-delimited blocks. ABI
//!   lines are reduced to one printable line each.
//! - Model output is untrusted code, written only through the stage's
//!   closed emission spec into a FRESH candidate directory, and every
//!   directory written to is checked, level by level, to be the real
//!   `migration/units/<id>/…` directory rather than a symlink out of it.
//! - Tool output fed back as repair evidence is bounded, reduced to
//!   printable ASCII, and quoted line by line behind a `| ` prefix, so it
//!   can never imitate a prompt section.

use crate::adapters::TraceAdapter;
use crate::emission::{self, FileSpec, ParsedEmission};
use crate::migrate::MigrateParams;
use crate::providers::{
    checked_complete, is_context_error, preflight, prompt_bytes, EnvLookup, ResolvedProvider,
};
use crate::slim::{too_large_refusal, SourceView, DEFAULT_MAX_QUESTION_TOKENS};
use crate::triage::{encode_slice, is_clean_relative_path};
use harness_core::attempts::{
    sample_base, schema_version_for, AttemptRecord, Turn, ATTEMPT_SCHEMA_NAME, EXTERNAL_KIND,
};
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::facts::Facts;
use harness_core::features::FeatureSnapshot;
use harness_core::hash;
use harness_core::ledger::Ledger;
use harness_core::plan::{is_clean_segment, Unit};
use harness_core::sources;
use harness_core::traits::CompletionRequest;
use harness_core::verdict::{
    judged_by, says_another_run_differs, says_checked_differs, says_it_varies,
    says_rust_only_cut_off, says_rust_varies, says_rust_varies_for_certain,
    says_test_prints_otherwise, says_test_varies, TIMED_OUT_NONE, TIMED_OUT_NONE_ENDS,
    TIMED_OUT_SOME_ENDS,
};
use harness_core::writer_notes::WriterNote;
use std::path::{Path, PathBuf};

/// Provider kind that verifies a recorded attempt without touching the ledger.
pub(crate) const REPLAY_KIND: &str = "replay";
/// `outcome` of an attempt whose trajectory has not ended.
pub(crate) const IN_PROGRESS: &str = "in-progress";
/// Most emission notes passed on to the model in one repair turn.
const MAX_EMISSION_NOTES: usize = 5;
/// Bound on each emission note, in bytes.
const EMISSION_NOTE_MAX_BYTES: usize = 200;
/// Bound on quoted build output, in bytes.
pub(crate) const BUILD_EVIDENCE_MAX_BYTES: usize = 6 * 1024;
/// Bound on any other quoted check detail, in bytes.
pub(crate) const DETAIL_MAX_BYTES: usize = 1024;
/// Most failed checks quoted in one evidence section.
pub(crate) const MAX_FAILED_CHECKS: usize = 8;
/// Bound on each `[ABI CONTRACT]` line, in bytes.
pub(crate) const CONTRACT_LINE_MAX_BYTES: usize = 512;
/// The [`Failure::class`] and its explanation of a Rust whose result is
/// not the same on every run ([`says_it_varies`]), whichever check said so.
const RUST_VARIES_EXPLANATION: &str =
    "the Rust built and ran, but it does not give the same result on every run, where the C \
     does: the same program was run many times with nothing changed. That points at timing \
     between threads, not at a value worked out wrongly: look for work that is done, counted, \
     handed over, waited for or given back in another order than the C does it, and for state \
     read or written without the lock the C holds there. Where the unit runs no thread, look \
     for what can change from run to run: an address, the order of a hash map, memory read \
     before it was written";
/// The same for a Rust that the whole program was cut off with
/// ([`harness_core::verdict::RUST_CUT_OFF_LEAD_IN`]), twice in a row: nothing
/// varied, and no thread is meant.
const RUST_CUT_OFF_EXPLANATION: &str =
    "the candidate built, but the whole program with it in was stopped at the time limit on an \
     input where the C program ends, twice in a row: look for a wait that nothing ends, a loop \
     that does not stop, or work that takes far longer than the C's";
/// The same for a test program that varies on the unit's own C.
const TEST_VARIES_EXPLANATION: &str =
    "the driver built and ran, but it does not give the same result on every run with the \
     unit's own C. Where the unit's work runs on threads, timing decides part of what is printed. \
     Print only what is the same whichever thread runs first: wait until the unit's work is \
     done before reading its state, and leave out counts, sizes and orders that depend on how \
     many threads had started, on how much was waiting, or on how often memory was asked for. \
     Where no thread runs in this build, look for what else can change from run to run: an \
     address, or memory read before it was written";
/// The `[EVIDENCE]` of the first turn of a repair of files whose result
/// varied: the judge's words are the note's, shown once.
const VARIES_SEED_EVIDENCE: &str =
    "the judge's words on what was not the same are under [GUIDANCE]\n";
/// The explanation of a test program that prints something else when the C
/// is built with the memory checker
/// ([`harness_core::verdict::CHECKED_DIFFERS_LEAD_IN`]).
pub(crate) const CHECKED_DIFFERS_EXPLANATION: &str =
    "the driver built and ran, but linked with the unit's own C built with the memory checker \
     (AddressSanitizer) it does not print, or does not end, as it does in the plain build. C can \
     know that it is built with the checker and do something else then (it puts spare bytes \
     around its blocks, for one), so what such a build changes says nothing about the unit, and \
     no Rust could match both. Do not print what such a build changes: the sizes of contexts and \
     of working memory, whether a size was enough, addresses, thresholds worked out from them. \
     Print what the unit works out instead. And leave no field unset that the C reads: a struct \
     or a buffer whose bytes the driver never wrote holds other bytes in the other build";
/// The `[TASK]` of the first turn of a repair of such a test program.
const CHECKED_DIFFERS_STEER_TASK: &str = "\
Fix the driver as the [GUIDANCE] says, so that it prints the same with the unit's own C built with \
the memory checker as in the plain build. Reply with the whole file in the emission contract \
layout (or <blocked>reason</blocked>). Keep every input and every other printed value.";

/// What an attempt keeps of its turns whose result varied, beside
/// `attempt.json` ([`Varied`]).
const VARIED_FILE: &str = "varied.json";

/// Judge records a run leaves in an attempt dir besides `candidate/`: the
/// migrate verdict and the driver validation. Both are regenerated by the
/// trajectory, so an unfinished attempt started over drops them.
const JUDGE_RECORDS: [&str; 2] = ["attempt-verdict.json", "validation.json"];

/// Why the files of the most recent parseable reply were not green.
#[derive(Clone)]
pub(crate) struct Failure {
    /// Failure class = the turn's `result`.
    pub(crate) class: &'static str,
    /// The `[FAILURE CLASS]` explanation: a stage's own words, or the ones a
    /// resumed attempt was asked with ([`Varied`]).
    pub(crate) explanation: std::borrow::Cow<'static, str>,
    /// The `[EVIDENCE]` text (emission notes are appended by the engine).
    pub(crate) evidence: String,
}

/// What a stage's judge made of one parsed reply.
pub(crate) struct Judged {
    /// Whether a candidate was written under the work dir.
    pub(crate) wrote_candidate: bool,
    /// `None` = green.
    pub(crate) failure: Option<Failure>,
    /// The oracle verdict this judge STORED (`attempt-verdict.json`), when
    /// it stored one — the migrate stage on a live judged turn; never while
    /// verifying, never for a driver or a deny-scan failure.
    pub(crate) verdict: Option<harness_core::Verdict>,
    /// What the judge's result rests on beside the reply; `None` when no
    /// judge ran (the reply broke a rule, which its text alone decides).
    pub(crate) under: Option<JudgedUnder>,
}

/// What a judge's result rests on beside the files of the reply it judged.
/// While it is the same, a result once seen is not undone by another check.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct JudgedUnder {
    /// Digest of what the project's own rule compares
    /// ([`harness_core::Verdict::keeping_what_varied`]): the C, the test
    /// program, the toolchain (which names the memory checker's switches)
    /// and the linked pieces. Known before anything runs, so it is the same
    /// however far the checks got. Empty in a file written before it was kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    inputs: String,
    /// Digest of the harness's own modules beside a piece's Rust
    /// ([`harness_core::rust_varied::modules_digest`]); empty without any,
    /// and in a file written before it was kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    modules: String,
    /// The person's features ("" without a usable features file): like
    /// `beside`, for a failure's words alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    features: String,
    /// What else decides a failure's words, though it proves nothing about
    /// a result that varies: the rest of the program's C, the planted bugs
    /// the person ruled out. Compared for [`Varied::seen`] only.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    beside: String,
}

impl JudgedUnder {
    pub(crate) fn new(
        (unit_source, driver): (&str, &str),
        toolchain: &[String],
        dependencies: &[harness_core::deps::Dependency],
        features: &FeatureSnapshot,
    ) -> JudgedUnder {
        let features = Some(features.digest())
            .filter(|digest| *digest != harness_core::features::INVALID_DIGEST)
            .unwrap_or_default();
        JudgedUnder {
            inputs: judged_by((unit_source, driver), toolchain, dependencies),
            modules: String::new(),
            features: features.to_string(),
            beside: String::new(),
        }
    }

    /// The same, of the Rust in the crate `dir`.
    pub(crate) fn of_crate(self, dir: &Path) -> Result<JudgedUnder, Error> {
        Ok(JudgedUnder {
            modules: harness_core::rust_varied::modules_digest(dir)?,
            ..self
        })
    }

    /// What the piece's list keeps of the Rust `files` judged under this, its
    /// runs given `limit_secs`.
    pub(crate) fn listed<'a>(
        &'a self,
        files: &'a str,
        limit_secs: u64,
    ) -> harness_core::rust_varied::Of<'a> {
        harness_core::rust_varied::Of {
            files,
            inputs: &self.inputs,
            modules: &self.modules,
            limit_secs,
        }
    }

    /// The same, with what else decides the words.
    pub(crate) fn beside(self, what: String) -> JudgedUnder {
        JudgedUnder {
            beside: what,
            ..self
        }
    }

    /// The `inputs` of one of [`JUDGE_RECORDS`], as [`JudgedUnder::new`]
    /// digests them.
    fn inputs_of((name, text): &(String, String)) -> Option<String> {
        match JUDGE_RECORDS.iter().position(|known| known == name)? {
            0 => {
                let of = serde_json::from_str::<harness_core::Verdict>(text);
                Some(of.ok()?.inputs.judged_by())
            }
            _ => {
                let of = serde_json::from_str::<harness_core::driver::DriverValidation>(text);
                let of = of.ok()?.inputs;
                let test = (of.unit_source.as_str(), of.driver.as_str());
                Some(judged_by(test, &of.toolchain, &of.dependencies))
            }
        }
    }
}

/// What an attempt keeps of its failed turns.
///
/// What it has seen fail stays seen for as long as it is asked under the
/// same inputs: every later sample of it starts with what the earlier ones
/// kept ([`Job::carried`]). And the words a failure was first seen in are
/// asked with again, since judging the same files again may say the same
/// failure in other ones (how many runs of how many, what two runs printed,
/// how far a stopped run had got) while an answer is found by the question's
/// hash; but only for the failure they describe, or when the question made
/// from them has an answer already ([`Run::with_what_varied`]).
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Varied {
    /// The turns whose judge gave another result from run to run, or from
    /// build to build. On a lucky day such a result passes, which proves
    /// nothing, and a finished attempt must reproduce: while what it was
    /// judged under is the same, a turn listed here is never green, and is
    /// what it was when it is verified too.
    turns: Vec<VariedTurn>,
    /// Every other failed turn, as it was first seen. A turn that passes now
    /// passes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seen: Vec<SeenTurn>,
}

/// One turn of [`Varied::seen`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct SeenTurn {
    /// Which turn of the attempt, from 1.
    turn: usize,
    #[serde(flatten)]
    first: VariedTurn,
}

/// One turn of [`Varied`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct VariedTurn {
    /// The reply judged ([`Turn::response_hash`]).
    response_hash: String,
    /// Digest of the files it holds ([`Reply::files`]). Empty in a file
    /// written before it was kept: the reply's hash stands for it then.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    files: String,
    /// The turn's result.
    class: String,
    /// The words beside the result in its repair question; absent: the
    /// stage's own on a result that varies ([`Job::varies_explanation`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    explanation: Option<String>,
    /// The `[EVIDENCE]` its repair question carries.
    evidence: String,
    /// The judge's record of that check (one of [`JUDGE_RECORDS`]), by its
    /// file name: put back when a later check of the same files passes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record: Option<(String, String)>,
    /// What it was judged under.
    #[serde(flatten)]
    under: JudgedUnder,
}

/// A judged reply, as it is known again.
#[derive(Debug, Clone, Copy)]
struct Reply<'a> {
    /// The hash of its text, as a turn records it.
    response_hash: &'a str,
    /// Digest of the files it holds, whatever is said around them.
    files: &'a str,
}

/// The digest of the files of a reply under `spec` ([`Reply::files`]).
fn files_digest(spec: &emission::FileSpec, files: &[String]) -> String {
    // A piece's Rust is known by one digest, whoever found out what of it.
    if let (true, [logic, ffi]) = (spec.paths == emission::MIGRATE_SPEC.paths, files) {
        return harness_core::rust_varied::files_digest(logic, ffi);
    }
    hash::bytes_hash(emission::render_spec(spec, files).as_bytes())
}

/// Most bytes of a [`VARIED_FILE`] read back.
const VARIED_MAX_BYTES: u64 = 4 * 1024 * 1024;

impl Varied {
    /// What the attempt in `dir` keeps; nothing when it has no such file.
    fn load(dir: &Path) -> Result<Varied, Error> {
        let path = dir.join(VARIED_FILE);
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Varied::default()),
            Err(e) => return Err(Error::io(&path, e)),
            Ok(_) => {}
        }
        let bytes = harness_core::ledger::read_regular(&path, VARIED_MAX_BYTES)?;
        serde_json::from_slice(&bytes).map_err(|e| Error::parse(&path, e.to_string()))
    }

    fn store(&self, dir: &Path) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize {VARIED_FILE}: {e}")))?;
        text.push('\n');
        harness_core::ledger::write_atomic(&dir.join(VARIED_FILE), text.as_bytes())
    }

    /// What the try in `dir` keeps, and what every other sample of its
    /// question saw vary: an earlier one never learns what a later one saw,
    /// but no check of it may forget it.
    fn load_with_samples(attempts_dir: &Path, id: &str) -> Result<Varied, Error> {
        let mut varied = Varied::load(&attempts_dir.join(id))?;
        for (_, sample) in sample_ids(attempts_dir, sample_base(id))? {
            varied.add_turns(Varied::load(&attempts_dir.join(sample))?.turns);
        }
        Ok(varied)
    }

    /// The entry of the reply's files that holds for a check under `now`.
    /// One of Rust whose runs were only cut off holds nothing by itself: the
    /// piece's list says when it was seen twice in a row.
    fn of(&self, reply: Reply<'_>, now: Option<&JudgedUnder>) -> Option<&VariedTurn> {
        let now = now?;
        (self.turns.iter()).find(|t| t.is_of(reply) && t.holds(now) && !t.rust_only_cut_off())
    }

    /// How turn `index`, this reply, failed when all that was seen is that
    /// runs of the Rust were cut off, whatever file of an earlier harness's
    /// it is in.
    fn cut_off_once(
        &self,
        index: usize,
        reply: Reply<'_>,
        now: Option<&JudgedUnder>,
    ) -> Option<&VariedTurn> {
        let now = now?;
        (self.first_seen(index, reply.response_hash).into_iter())
            .chain(self.turns.iter().filter(|t| t.is_of(reply)))
            .find(|t| t.holds(now) && t.rust_only_cut_off())
    }

    /// How turn `index` was first seen to fail, with this very reply.
    fn first_seen(&self, index: usize, response_hash: &str) -> Option<&VariedTurn> {
        self.seen
            .iter()
            .find(|t| t.turn == index + 1 && t.first.response_hash == response_hash)
            .map(|t| &t.first)
    }

    /// Keep `other`'s turns too, each once.
    fn add_turns(&mut self, other: Vec<VariedTurn>) {
        for turn in other {
            // The features have no part in whether a result varies.
            let same = |t: &VariedTurn| {
                t.files == turn.files
                    && (!t.files.is_empty() || t.response_hash == turn.response_hash)
                    && t.under.inputs == turn.under.inputs
                    && t.under.modules == turn.under.modules
                    && t.rust_only_cut_off() == turn.rust_only_cut_off()
            };
            if !self.turns.iter().any(same) {
                self.turns.push(turn);
            }
        }
    }
}

impl VariedTurn {
    /// `failure` as it is kept; the judge's own record is the caller's.
    fn new(reply: Reply<'_>, failure: &Failure, under: JudgedUnder) -> VariedTurn {
        VariedTurn {
            response_hash: reply.response_hash.to_string(),
            files: reply.files.to_string(),
            class: failure.class.to_string(),
            explanation: Some(failure.explanation.to_string()),
            evidence: failure.evidence.clone(),
            record: None,
            under,
        }
    }

    /// Whether it is of the files `reply` holds, whatever was said around
    /// them.
    fn is_of(&self, reply: Reply<'_>) -> bool {
        match self.files.is_empty() {
            true => self.response_hash == reply.response_hash,
            false => self.files == reply.files,
        }
    }

    /// Whether all it says is that runs of the Rust were cut off.
    fn rust_only_cut_off(&self) -> bool {
        rust_only_cut_off(&self.evidence)
    }

    /// Whether what a check under `now` says cannot undo this result: the
    /// features have no part in it. An entry from before its inputs were kept
    /// has them in the judge's record beside it; one without either holds.
    fn holds(&self, now: &JudgedUnder) -> bool {
        if !self.under.modules.is_empty() && self.under.modules != now.modules {
            // The harness mended its own part of the program since.
            return false;
        }
        if !self.under.inputs.is_empty() {
            return self.under.inputs == now.inputs;
        }
        let recorded = self.record.as_ref().and_then(JudgedUnder::inputs_of);
        recorded.is_none_or(|inputs| inputs == now.inputs)
    }

    /// Whether `failure`, found under `now`, is the one kept here: the same
    /// kind of failure of the same checks under the same inputs.
    fn describes(&self, failure: &Failure, now: Option<&JudgedUnder>) -> bool {
        now.is_some_and(|now| !now.inputs.is_empty() && self.under == *now)
            && self.class == failure.class
            && self.explanation.as_deref() == Some(&*failure.explanation)
            && failed_checks(&self.evidence).eq(failed_checks(&failure.evidence))
    }

    /// The failure this turn was when it was kept; `None` when the file
    /// holds what no harness wrote there. `varies` are the words of an entry
    /// that has none of its own.
    fn failure(&self, varies: &'static str) -> Option<Failure> {
        let explanation = match &self.explanation {
            None => varies.into(),
            // One line of the question, whoever wrote the file.
            Some(words) if words.contains(char::is_control) => return None,
            Some(words) => words.clone().into(),
        };
        Some(Failure {
            class: failed_class(&self.class)?,
            explanation,
            evidence: self.evidence.clone(),
        })
    }
}

/// The judge's words a repair's note quotes, `<check>: <detail>`: the line
/// after "The judge said:", else the note.
fn words_of_a_note(note: &str) -> &str {
    note.split_once("The judge said:\n")
        .map_or(note, |(_, said)| said.lines().next().unwrap_or(said))
}

/// The judge's words in the `note` of a repair, where they hold against the
/// files they were said of: not those of Rust whose runs were only cut off,
/// for the piece's list says when that was seen twice in a row.
fn words_that_hold(note: &str) -> Option<&str> {
    let words = words_of_a_note(note);
    (!says_rust_only_cut_off(without_the_check(words))).then_some(words)
}

/// `<check>: <detail>` without the check's name.
fn without_the_check(words: &str) -> &str {
    words.split_once(": ").map_or(words, |(_, detail)| detail)
}

/// The explanation of a Rust of which `detail` says that it varies.
fn rust_varies_explanation(detail: &str) -> &'static str {
    match detail.starts_with(harness_core::verdict::RUST_CUT_OFF_LEAD_IN) {
        true => RUST_CUT_OFF_EXPLANATION,
        false => RUST_VARIES_EXPLANATION,
    }
}

/// What the tries' own records hold of the files `record`, a finished try at
/// a piece's Rust, ended with having been seen to vary, while what `verdict`,
/// a check of the crate in `dir`, rests on beside them is the same: `<check>: <words>`, as any sample of its
/// question keeps it, or as the note of the repair asked for because of it
/// does. A check that passes does not undo it, so nothing that accepts the
/// try may. For what an earlier harness saw: since 2026-12-22 the piece's own
/// list ([`harness_core::rust_varied`]) says it first.
pub fn seen_to_vary(
    ledger: &Ledger,
    record: &AttemptRecord,
    (dir, verdict): (&Path, &harness_core::Verdict),
) -> Result<Option<String>, Error> {
    let spec = &emission::MIGRATE_SPEC;
    let of = &verdict.inputs;
    if let Some(last) = record.turns.last() {
        let turn = (last.request_key.as_str(), last.response_hash.as_str());
        let files = harness_core::waiting::recorded_answer(ledger, record, turn)
            .and_then(|(_, asked, answer)| {
                let (stop, max) = (answer.stop(), asked.max_tokens);
                match emission::parse_spec(&answer.text, stop, None, max, spec) {
                    ParsedEmission::Files { files, .. } => Some(files_digest(spec, &files)),
                    _ => None,
                }
            })
            .unwrap_or_default();
        let reply = Reply {
            response_hash: &last.response_hash,
            files: &files,
        };
        let under = JudgedUnder {
            inputs: of.judged_by(),
            ..JudgedUnder::default()
        }
        .of_crate(dir)?;
        let dir = harness_core::waiting::record_dir(ledger, record);
        let attempts_dir = dir.parent().unwrap_or(&dir);
        let varied = Varied::load_with_samples(attempts_dir, &record.id)?;
        let kept = varied.of(reply, Some(&under));
        if let Some(kept) = kept {
            return Ok(Some(what_varied_in(&kept.evidence)));
        }
    }
    let records = harness_core::attempts::load_unit_attempts(ledger, &record.unit)?;
    let repair = harness_core::attempts::repair_of_what_varied(&records, record, &of.toolchain);
    let note = repair.and_then(|repair| repair.steer_note.as_deref());
    Ok(note.and_then(words_that_hold).map(str::to_string))
}

/// The words of a failed check in `evidence` that say a result is not the
/// same on every run, as far as the evidence quotes them, with the check's
/// name before them; those of Rust whose runs were only cut off where no
/// others do.
fn varying_words(evidence: &str) -> Option<(&str, &str)> {
    failed_check_that(evidence, |w| {
        says_it_varies(w) && !says_rust_only_cut_off(w)
    })
    .or_else(|| failed_check_that(evidence, says_it_varies))
}

/// Whether all that `evidence` says of a Rust that varies is that runs of it
/// were cut off.
fn rust_only_cut_off(evidence: &str) -> bool {
    failed_check_that(evidence, says_rust_only_cut_off).is_some()
        && failed_check_that(evidence, says_rust_varies_for_certain).is_none()
}

/// Whether every failed check `evidence` quotes says no more than that: seen
/// once, nothing certain is wrong with the Rust.
fn nothing_but_cut_off(evidence: &str) -> bool {
    let mut quoted = quoted_checks(evidence).peekable();
    quoted.peek().is_some() && quoted.all(|(_, words)| says_rust_only_cut_off(words))
}

/// The words of `evidence`, a failure kept because it varied, that say so,
/// `<check>: <words>`: another check may have failed before that one. The
/// first failed check's where the evidence quotes none that says it.
fn what_varied_in(evidence: &str) -> String {
    let (check, words) = varying_words(evidence)
        .or_else(|| failed_check_that(evidence, says_test_prints_otherwise))
        .or_else(|| failed_check_that(evidence, |_| true))
        .unwrap_or_default();
    format!("{check}: {words}")
}

/// `found`, what the piece's list says was seen of the files of a reply that
/// passed, as the failure of the turn.
pub(crate) fn failure_found(found: &harness_core::rust_varied::Finding) -> Failure {
    Failure {
        class: "oracle",
        explanation: rust_varies_explanation(&found.detail).into(),
        evidence: format!(
            "check `{}` failed:\n{}",
            printable(&found.check, 64),
            quote(&found.detail, DETAIL_MAX_BYTES)
        ),
    }
}

/// Add to the piece's list ([`harness_core::rust_varied`]) that `failure`,
/// the judge's of the Rust `files` of the try `record`, says they vary. The
/// answer is whether that holds against them from now on: not where runs were
/// only cut off, and for the first time. `true` where nothing varied.
pub(crate) fn list_what_varies(
    ledger: &Ledger,
    record: &AttemptRecord,
    of: harness_core::rust_varied::Of<'_>,
    failure: &Failure,
) -> Result<bool, Error> {
    let saw = failed_check_that(&failure.evidence, says_rust_varies_for_certain)
        .or_else(|| failed_check_that(&failure.evidence, says_rust_varies));
    let Some(saw) = saw else {
        return Ok(true);
    };
    harness_core::rust_varied::add(ledger, &record.unit, of, saw, Some(&record.id))
}

/// Whether `failure`, of a new answer or a hand edit, says nothing certain of
/// it: all that is wrong is that runs were cut off, which `holds` says does
/// not count yet ([`list_what_varies`]). Then what the judge said.
pub(crate) fn says_nothing_yet(failure: &Failure, holds: bool) -> Option<String> {
    (!holds && nothing_but_cut_off(&failure.evidence)).then(|| what_varied_in(&failure.evidence))
}

/// Whether a failed check in `evidence` says that the test program printed
/// otherwise on another run or in another build.
fn prints_otherwise(evidence: &str) -> bool {
    failed_check_that(evidence, says_test_prints_otherwise).is_some()
}

/// The names of the failed checks `evidence` quotes.
fn failed_checks(evidence: &str) -> impl Iterator<Item = &str> {
    evidence
        .lines()
        .filter_map(|line| line.strip_prefix("check `")?.strip_suffix("` failed:"))
}

/// The first failed check in `evidence` whose detail, as far as it is
/// quoted, answers `says`: its name and its words.
fn failed_check_that(evidence: &str, says: fn(&str) -> bool) -> Option<(&str, &str)> {
    quoted_checks(evidence).find(|(_, words)| says(words))
}

/// The failed checks `evidence` quotes, each by its name and the first line of
/// its words: what follows that may quote what a program printed.
fn quoted_checks(evidence: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut lines = evidence.lines();
    std::iter::from_fn(move || loop {
        let name = lines
            .next()?
            .strip_prefix("check `")
            .and_then(|l| l.strip_suffix("` failed:"));
        if let Some(name) = name {
            let words = lines.next().and_then(|l| l.strip_prefix("| "));
            return Some((name, words.unwrap_or_default()));
        }
    })
}

/// `<check>: <words>` of the failed check in `evidence` that says the test
/// program does not do with the memory checker on what it does without it,
/// every line of it (both sides of the difference are on lines of their own).
fn checked_differs_words(evidence: &str) -> Option<String> {
    let mut check = None;
    let mut words: Vec<&str> = Vec::new();
    for line in evidence.lines() {
        let quoted = line.strip_prefix("| ");
        if words.is_empty() {
            match quoted {
                Some(first) if check.is_some() && says_checked_differs(first) => words.push(first),
                Some(_) => {}
                None => {
                    check = line
                        .strip_prefix("check `")
                        .and_then(|l| l.strip_suffix("` failed:"));
                }
            }
        } else if let Some(more) = quoted {
            words.push(more);
        } else {
            break;
        }
    }
    (!words.is_empty()).then(|| format!("{}: {}", check.unwrap_or_default(), words.join("\n")))
}

/// `class` as the one of the closed set of turn results it is, for a
/// failed turn.
fn failed_class(class: &str) -> Option<&'static str> {
    ["check", "build", "oracle", "crash-timeout"]
        .into_iter()
        .find(|c| *c == class)
}

/// Where a run writes, handed to [`Stage::judge`].
pub(crate) struct RunCtx<'a> {
    /// The attempt dir — or the verification scratch dir.
    pub(crate) work_dir: &'a Path,
    /// `work_dir` relative to the unit dir, `/`-joined.
    pub(crate) work_rel: String,
    /// Verifying a recorded attempt: the judge's record is NOT journaled.
    pub(crate) verifying: bool,
    /// Absolute paths replaced in quoted tool output ([`scrub_list`]).
    pub(crate) scrub: &'a [(String, String)],
    /// The person's features this run judges under (docs/FEATURES-DESIGN.md
    /// §2.2, §3): the command's snapshot for a live run; for a replay, the
    /// ones the attempt was recorded under when it can.
    pub(crate) features: &'a FeatureSnapshot,
    /// The whole reply the files were parsed from ("" for a hand edit): a
    /// stage may refuse what the parser drops in silence (migrate: a block
    /// for the harness-owned `src/sys.rs`).
    pub(crate) reply: &'a str,
    /// Verifying a recorded attempt: that attempt's own candidate dir
    /// (which may be gone). A stage may rebuild a harness-owned file the
    /// way the attempt was recorded with (migrate: an older `src/sys.rs`).
    pub(crate) recorded_candidate: Option<&'a Path>,
    /// Verifying a recorded attempt: the user text of its RECORDED first
    /// request (integrity-checked). A stage may build the shape that
    /// attempt was asked for (migrate: whether its candidate holds the
    /// harness's `src/cmem.rs`).
    pub(crate) recorded_first_user: Option<&'a str>,
    /// The user text of the attempt's first request: the one recorded when
    /// verifying, the one this run asked otherwise; `None` for a hand edit,
    /// which has no request. A stage may judge by the rules that request
    /// carried (migrate: the screen for Rust's allocator).
    pub(crate) first_user: Option<&'a str>,
    /// The system text of the attempt's first request, as `first_user`
    /// is its user text. A stage may judge by the rules it carried
    /// (migrate: `std::process::abort` past the reply screen).
    pub(crate) first_system: Option<&'a str>,
}

/// "No features": what a replay of an attempt recorded without them (or
/// while the file had an error) judges under.
pub(crate) static NO_FEATURES: FeatureSnapshot = FeatureSnapshot::None;

/// A stage's fixed texts and names. Every string is harness-authored.
pub(crate) struct StageTexts {
    /// `Turn.kind` of the first turn (`translate`, `generate`).
    pub(crate) first_kind: &'static str,
    /// Attempts subdirectory of the unit dir (`attempts`, `driver-attempts`).
    pub(crate) attempts_subdir: &'static str,
    /// `AttemptRecord.stage` (`None` = migrate: the field is omitted).
    pub(crate) stage: Option<&'static str>,
    /// The fixed system prompt of every turn.
    pub(crate) system: &'static str,
    /// The emission contract.
    pub(crate) spec: &'static FileSpec,
    /// The `[TASK]` of the first turn.
    pub(crate) first_task: &'static str,
    /// The `[TASK]` of a repair turn.
    pub(crate) repair_task: &'static str,
    /// The `[TASK]` of a steer attempt's first turn (`None`: the stage
    /// cannot be steered).
    pub(crate) steer_task: Option<&'static str>,
    /// Name of the section showing the current candidate (`CURRENT RUST`).
    pub(crate) current_section: &'static str,
    /// That section's body before any reply parsed.
    pub(crate) no_current: &'static str,
    /// Lead-in for a format failure after an earlier parseable reply,
    /// completed by `failed with class …`.
    pub(crate) earlier: &'static str,
    /// What the first prompt is a function of (replay error messages).
    pub(crate) prompt_inputs: &'static str,
}

/// What varies between the executor's stages (private seam: docs/M4-DESIGN.md
/// §5.1, R11). Implementations own their judge and whatever it needs.
pub(crate) trait Stage {
    /// The stage's fixed texts and names.
    fn texts(&self) -> &StageTexts;

    /// Content-derived base id of an attempt whose first request has key
    /// `first_key` (migrate ids are FROZEN for unlabelled attempts; a
    /// `requester` is mixed in; driver ids mix in the stage).
    #[allow(clippy::too_many_arguments)]
    fn attempt_id(
        &self,
        unit: &str,
        unit_source: &str,
        driver: &str,
        provider_kind: &str,
        model: &str,
        first_key: &str,
        requester: Option<&str>,
    ) -> String;

    /// Judge one parsed reply (`files` in spec order): pre-checks, writing
    /// the candidate under `ctx.work_dir`, the judge itself, journaling its
    /// record (unless `ctx.verifying`), and setting the record's
    /// `candidate_digest` and `toolchain` when a judge ran.
    fn judge(
        &self,
        ctx: &RunCtx,
        files: &[String],
        record: &mut AttemptRecord,
    ) -> Result<Judged, Error>;

    /// The candidate a run wrote under `work_dir`, as reported to callers.
    fn candidate_path(&self, work_dir: &Path) -> PathBuf;

    /// Digest of the candidate at `path`, as `candidate_digest` records it.
    fn candidate_digest(&self, path: &Path) -> Result<String, Error>;

    /// Called once right before a run that will put its first question to
    /// the model — a live provider's attempt, or a trace-backed attempt
    /// with no record yet — and never for a replay, a re-verification or
    /// the resume of an attempt waiting for its answer. An `Err` ends the
    /// run before the attempt is written.
    fn before_asking(&self) -> Result<(), Error> {
        Ok(())
    }

    /// The record's `linked` when it is first written: the ids of the other
    /// pieces the candidate is built with. Only the driver stage records
    /// them; every other stage writes none.
    fn linked(&self) -> Vec<String> {
        Vec::new()
    }

    /// The record's `driver_rules` when it is first written: the version of
    /// the rules its test programs are checked by. Only the driver stage
    /// records it; every other stage writes 0 (omitted).
    fn driver_rules(&self) -> u32 {
        0
    }
}

/// How an attempt's first turn is posed (docs/TUI-DESIGN.md §5.1).
pub(crate) enum FirstTurn {
    /// The stage's own first turn (translate, generate).
    Translate,
    /// A steer attempt: a repair-shaped first turn over a finished seed's
    /// candidate and stored verdict, plus the reviewer's note.
    Steer(SteerSeed),
}

/// A steer attempt's seed, as its first turn shows it — built from
/// COMMITTED evidence only (the seed's `candidate/` and stored
/// `attempt-verdict.json`), so the turn renders byte for byte on any
/// machine and at any later time.
pub(crate) struct SteerSeed {
    /// The seed attempt's id.
    pub(crate) seed_id: String,
    /// The reviewer's note, verbatim.
    pub(crate) note: String,
    /// The seed's candidate files, in spec order.
    pub(crate) files: Vec<String>,
    /// The seed's failure as the first turn states it; `None` = the seed
    /// was green.
    pub(crate) failure: Option<Failure>,
    /// `[FAILURE CLASS]` explanation of a green seed.
    pub(crate) green_explanation: &'static str,
    /// blake3 of the seed's `attempt-verdict.json` bytes the turn was
    /// rendered from (the record's `seed_verdict`).
    pub(crate) verdict_hash: String,
    /// Who wrote the note when not the person (the record's `note_by`).
    pub(crate) note_by: Option<String>,
}

/// What one stage run produced (see [`crate::migrate::MigrationOutcome`]).
pub(crate) struct Outcome {
    /// The final attempt record.
    pub(crate) record: AttemptRecord,
    /// `migration/units/<unit>/<attempts subdir>/<attempt-id>/`.
    pub(crate) attempt_dir: PathBuf,
    /// The last candidate written, or the verified original.
    pub(crate) candidate: Option<PathBuf>,
    /// After a verification: the 0-based turns whose request HEAD would
    /// render differently (empty = conformant). `None` = nothing verified.
    pub(crate) drifted: Option<Vec<usize>>,
    /// After a verification: its last reply was not judged on its merits, for
    /// what was seen to vary of the same files holds ([`Varied::of`]).
    pub(crate) held: bool,
    /// The final turn's stored oracle verdict (see [`Judged::verdict`]).
    pub(crate) verdict: Option<harness_core::Verdict>,
}

/// Everything one stage run is bound to.
pub(crate) struct Job<'a> {
    pub(crate) params: &'a MigrateParams<'a>,
    pub(crate) stage: &'a dyn Stage,
    pub(crate) unit: &'a Unit,
    /// Rooted at the canonical target root.
    pub(crate) ledger: &'a Ledger,
    /// The canonical target root.
    pub(crate) root: &'a Path,
    /// The target root as the caller gave it (scrubbed too).
    pub(crate) target_root: &'a Path,
    /// How long the judge gives a run
    /// ([`harness_core::config::TargetConfig::run_limit_secs`]).
    pub(crate) run_limit_secs: u64,
    /// The sections every turn shares verbatim.
    pub(crate) pinned: &'a str,
    /// File-set digest of the sources in `pinned`.
    pub(crate) unit_source: String,
    /// Digest of the differential driver (`""` for the driver stage).
    pub(crate) driver: String,
    /// How the first turn is posed.
    pub(crate) first_turn: &'a FirstTurn,
    /// The person's features as the command loaded them, once.
    pub(crate) features: &'a FeatureSnapshot,
    /// Today's program digest (`""` without a features file).
    pub(crate) program: String,
    /// How `[C SOURCE]` shows the files (`pinned` holds it): its sizes
    /// name the largest files of a question too large to read.
    pub(crate) shown: &'a SourceView,
    /// `pinned` and `shown` again, each smaller than the one before: what is
    /// asked with instead, in this order, while the first request would be
    /// too large to read ([`Job::readable`]) or for the provider's window
    /// ([`preflight`]). First the strictest shortening of the headers
    /// ([`crate::slim`]'s level 3) when it shows something different; the
    /// driver stage adds its own. Empty: nothing smaller to ask. A repair
    /// turn, which quotes the last reply and what is wrong with it, chooses
    /// again among them ([`Run::next_request`]).
    pub(crate) smaller: &'a [(&'a str, &'a SourceView)],
}

impl<'a> Job<'a> {
    /// The steer seed, for a steer attempt.
    fn steer(&self) -> Option<&SteerSeed> {
        match self.first_turn {
            FirstTurn::Steer(seed) => Some(seed),
            FirstTurn::Translate => None,
        }
    }

    /// `Turn.kind` of the first turn.
    fn first_kind(&self) -> &'static str {
        match self.first_turn {
            FirstTurn::Steer(_) => harness_core::attempts::STEER_KIND,
            FirstTurn::Translate => self.stage.texts().first_kind,
        }
    }

    /// The first request: the stage's first task, or a steer turn.
    fn first_request(&self) -> Result<CompletionRequest, Error> {
        let texts = self.stage.texts();
        let Some(seed) = self.steer() else {
            return Ok(self.request(format!("{}\n[TASK]\n{}\n", self.pinned, texts.first_task)));
        };
        let mut task = texts.steer_task.ok_or_else(|| {
            Error::Invariant("internal: this stage cannot be steered".to_string())
        })?;
        let checked =
            seed.note_by.as_deref() == Some(harness_core::attempts::NOTE_BY_MEMORY_CHECKER);
        if checked {
            task = CHECKED_DIFFERS_STEER_TASK;
        }
        let current = emission::render_spec(texts.spec, &seed.files);
        let varies = seed.note_by.as_deref() == Some(harness_core::attempts::NOTE_BY_VARIES);
        let (class, explanation, evidence) = match &seed.failure {
            // The seed's own record says it passed: true then, and what a
            // later check found is the reason for this turn.
            _ if varies => (
                "oracle",
                self.varies_explanation(without_the_check(words_of_a_note(&seed.note))),
                VARIES_SEED_EVIDENCE.to_string(),
            ),
            _ if checked => (
                "oracle",
                CHECKED_DIFFERS_EXPLANATION,
                VARIES_SEED_EVIDENCE.to_string(),
            ),
            Some(f) => (f.class, &*f.explanation, f.evidence.clone()),
            None => (
                "none",
                seed.green_explanation,
                "every check passed\n".to_string(),
            ),
        };
        let history = format!(
            "(none yet: this attempt is seeded from attempt {} — the files and the verdict above \
             are that attempt's)\n",
            seed.seed_id
        );
        Ok(self.request(render_turn(
            self.pinned,
            texts,
            &current,
            (class, explanation, &evidence),
            &history,
            Some(&seed.note),
            task,
        )))
    }

    /// What was seen to vary of `record`, a finished try checked again, when
    /// a repair was asked for because of it: the judge's words, which the
    /// repair's note alone holds (the try's own record is never rewritten).
    fn told_to_a_repair(&self, record: &AttemptRecord) -> Result<Option<String>, Error> {
        let unit = &self.unit.id;
        let records = match self.stage.texts().stage {
            None => harness_core::attempts::load_unit_attempts(self.ledger, unit)?,
            Some(_) => harness_core::attempts::load_unit_driver_attempts(self.ledger, unit)?,
        };
        let now = &record.toolchain;
        Ok(
            harness_core::attempts::repair_of_what_varied(&records, record, now)
                .and_then(|repair| words_that_hold(repair.steer_note.as_deref()?))
                .map(str::to_string),
        )
    }

    /// The explanation of a failure whose result varies, as `detail` says it,
    /// for this stage.
    fn varies_explanation(&self, detail: &str) -> &'static str {
        match self.stage.texts().stage {
            None => rust_varies_explanation(detail),
            Some(_) => TEST_VARIES_EXPLANATION,
        }
    }

    /// Refuse a question no model can be expected to read, in one plain
    /// sentence ([`too_large_refusal`]): when the provider's profile
    /// declares no context window (the `external` hand-off, the built-in
    /// `anthropic`), above [`DEFAULT_MAX_QUESTION_TOKENS`], estimated as
    /// the context check estimates ([`preflight`]: three bytes a token). A
    /// profile that declares its window keeps the context check's own rule.
    pub(crate) fn readable(&self, request: &CompletionRequest) -> Result<(), Error> {
        if self.params.provider.context_tokens.is_some() {
            return Ok(());
        }
        let bytes = prompt_bytes(request);
        let tokens = bytes / 3;
        if tokens > DEFAULT_MAX_QUESTION_TOKENS {
            return Err(too_large_refusal(
                &self.unit.id,
                bytes,
                tokens,
                DEFAULT_MAX_QUESTION_TOKENS,
                self.shown,
            ));
        }
        Ok(())
    }

    /// Run the stage for the job's unit — see the module docs for what a
    /// re-run of an existing attempt does.
    pub(crate) fn run(&self) -> Result<Outcome, Error> {
        self.run_after(&GaveWay::default())
    }

    /// [`Job::run`], after this command left some tries for another one.
    fn run_after(&self, left: &GaveWay) -> Result<Outcome, Error> {
        let params = self.params;
        let provider = params.provider;
        let texts = self.stage.texts();
        match params.requester {
            Some(r) if r != harness_core::attempts::REQUESTER_CHAT => {
                return Err(Error::Invariant(format!(
                    "an unknown requester {:?}",
                    printable(r, 32)
                )))
            }
            _ => {}
        }
        let first = self.first_request()?;
        // Before any record exists; `checked_complete` repeats it per call.
        let first_key = TraceAdapter::request_key(&first)?;
        // What a try of this command's own has answered and nobody judged
        // comes before any new question, in the words it was asked in.
        let going_on = match provider.kind == REPLAY_KIND {
            true => None,
            false => match self.gone_back_to(left)? {
                Some(back) => Some(back),
                None => self.going_on(&first, &first_key, None)?,
            },
        };
        let (first, first_key, going_on) = match going_on {
            Some(going_on) => {
                let first = going_on.asked[0].0.clone();
                let key = TraceAdapter::request_key(&first)?;
                (first, key, Some(going_on))
            }
            None => (first, first_key, None),
        };
        // A replay asks with the one the pinned attempt was asked with: the
        // size that chose it then was its provider's to say.
        let recorded = self.recorded_first_key();
        if recorded.as_ref().is_some_and(|key| *key != first_key) {
            for at in 0..self.smaller.len() {
                let job = self.with_smaller(at);
                let key = TraceAdapter::request_key(&job.first_request()?)?;
                if recorded.as_ref() == Some(&key) {
                    return job.run();
                }
            }
        }
        // A first request too large to read is asked with the next smaller
        // one instead, while there is one.
        let fits = if recorded.as_ref() == Some(&first_key) || going_on.is_some() {
            Ok(())
        } else {
            self.readable(&first)
                .and_then(|()| preflight(provider, &first))
        };
        if let Err(e) = fits {
            if !self.smaller.is_empty() && is_a_size(&e) {
                return self.with_smaller(0).run();
            }
            return Err(e);
        }

        if provider.kind == REPLAY_KIND {
            let recorded = self.find_recorded(&first_key)?;
            let (drifted, held) = self.verify_recorded(&recorded, first)?;
            return Ok(Outcome {
                attempt_dir: self.attempts_dir().join(&recorded.id),
                record: recorded,
                candidate: None,
                drifted: Some(drifted),
                held,
                verdict: None,
            });
        }

        let base_id = self.today_id(&first_key);
        if let Some(key) = params.answer_key {
            // Read-only: listing and loading, never a replay or a judge —
            // refused before anything is written (docs/CHAT-PANE-DESIGN.md
            // §4.3).
            self.check_answer(&base_id, &first_key, key)?;
        }
        // The turns, from 1, whose first-seen words a new sample starts with:
        // those before this one.
        let mut seen_before = usize::MAX;
        let id = if let Some(going_on) = &going_on {
            let of = &going_on.of;
            match of.outcome == IN_PROGRESS && sample_base(&of.id) == base_id {
                true => of.id.clone(),
                // Another try's to judge: one for the test program in place
                // now, or a new sample of a finished try.
                false => live_sample_id(&self.attempts_dir(), &base_id, true)?,
            }
        } else if provider.live {
            live_sample_id(&self.attempts_dir(), &base_id, params.retry)?
        } else {
            let attempt_dir = self.attempts_dir().join(&base_id);
            match load_record(&attempt_dir, &base_id)? {
                Some(finished) if finished.outcome != IN_PROGRESS && params.retry => {
                    match self.trace_backed_sample(&base_id, &first)? {
                        TraceBackedSample::Run(id) => id,
                        TraceBackedSample::New(id, before) => {
                            seen_before = before;
                            id
                        }
                        TraceBackedSample::Reproduces(outcome) => return Ok(*outcome),
                    }
                }
                Some(finished) if finished.outcome != IN_PROGRESS => {
                    // Evidence is never rewritten: the deterministic
                    // trajectory is re-run in scratch and must reproduce it.
                    let (drifted, held) =
                        self.verify_recorded(&finished, first)
                            .map_err(|e| match e {
                                diverged @ Error::Diverged { .. } => Error::Invariant(format!(
                                    "{diverged} — pass --retry to record a new sample (the latest \
                                 sample is re-verified first)"
                                )),
                                other => other,
                            })?;
                    let candidate = self.recorded_candidate(&attempt_dir, &finished)?;
                    return Ok(Outcome {
                        record: finished,
                        attempt_dir,
                        candidate,
                        drifted: Some(drifted),
                        held,
                        verdict: None,
                    });
                }
                _ => base_id.clone(),
            }
        };

        // From here on the attempt dir is a new or a never-finished one. A
        // live provider asks anew either way; a trace-backed one asks only
        // when the attempt has no record yet (else it resumes, and the
        // question was put already).
        // A resumed attempt keeps the link its record was first written
        // with: the question was put about that one.
        let resumed = if provider.live && going_on.is_none() {
            None
        } else {
            load_record(&self.attempts_dir().join(&id), &id)?
        };
        let starts = resumed.is_none();
        if starts && going_on.is_none() {
            self.stage.before_asking()?;
        }
        let mut judged_before = Vec::new();
        let mut waited_on = None;
        let (linked, driver_rules, began) = match resumed {
            Some(earlier) => {
                judged_before = earlier.turns;
                waited_on = earlier.awaiting;
                (earlier.linked, earlier.driver_rules, earlier.began)
            }
            None => (self.stage.linked(), self.stage.driver_rules(), 0),
        };
        let mut record = AttemptRecord {
            linked,
            driver_rules,
            began,
            step: 0,
            awaiting: None,
            writer_notes: Vec::new(),
            features: String::new(),
            program: String::new(),
            schema: ATTEMPT_SCHEMA_NAME.to_string(),
            schema_version: schema_version_for(params.requester),
            id: id.clone(),
            unit: self.unit.id.clone(),
            stage: texts.stage.map(str::to_string),
            provider: provider.profile.clone(),
            provider_kind: provider.kind.clone(),
            model: params.model.to_string(),
            prompt_digest: prompt_digest(&first),
            unit_source: self.unit_source.clone(),
            driver: self.driver.clone(),
            toolchain: Vec::new(),
            outcome: IN_PROGRESS.to_string(),
            turns: Vec::new(),
            candidate_digest: String::new(),
            promoted: false,
            seeded_from: self.steer().map(|seed| seed.seed_id.clone()),
            steer_note: self.steer().map(|seed| seed.note.clone()),
            seed_verdict: self.steer().map(|seed| seed.verdict_hash.clone()),
            note_by: self.steer().and_then(|seed| seed.note_by.clone()),
            note: None,
            requester: params.requester.map(str::to_string),
        };
        record.features = self.features.digest().to_string();
        record.program = self.program.clone();
        let work_rel = vec![texts.attempts_subdir.to_string(), id.clone()];
        let work_dir = prepare_dir(self.ledger, &self.unit.id, &work_rel)?;
        reset_unfinished(&work_dir, &id)?;
        // Before the record: no sample is ever without what the ones before
        // it saw.
        if starts && std::fs::symlink_metadata(work_dir.join(VARIED_FILE)).is_err() {
            let carried = self.carried(&base_id, &id, seen_before)?;
            if !(carried.turns.is_empty() && carried.seen.is_empty()) {
                carried.store(&work_dir)?;
            }
        }
        let (took_over, asked) = match going_on {
            Some(GoingOn { of, asked }) => (Some(of).filter(|of| of.id != id), asked),
            None => (None, Vec::new()),
        };
        let max_turns = usize::try_from(params.max_repairs)
            .unwrap_or(usize::MAX)
            .saturating_add(1)
            // An answer that is there is judged, whatever the budget is now.
            .max(asked.iter().filter(|(_, answer)| answer.is_some()).count());
        let mut run = self.run_in(
            provider,
            &work_dir,
            &work_rel,
            None,
            provider.live.then(|| params.traces_dir.join(&id)),
            max_turns,
        );
        run.asked = asked;
        run.took_over = took_over;
        run.judged_before = std::cell::RefCell::new(judged_before);
        run.waited_on = waited_on;
        run.left = left.left_open.clone();
        run.store(&mut record)?;
        let (wrote_candidate, verdict) = run.drive(&mut record, first)?;
        if let Some(gave_way) = run.gave_way.take() {
            return self.run_after(&gave_way);
        }
        // The other one ended without a repair to ask for (it was blocked, or
        // cut short): this command goes on where it left off.
        if let Some((last, rest)) = left.left_open.split_last() {
            if record.outcome != "green" {
                return self.run_after(&GaveWay {
                    left_open: rest.to_vec(),
                    back_to: Some(last.clone()),
                });
            }
        }

        Ok(Outcome {
            record,
            candidate: wrote_candidate.then(|| self.stage.candidate_path(&work_dir)),
            attempt_dir: work_dir,
            drifted: None,
            held: false,
            verdict,
        })
    }

    /// The try this command goes on with before it puts a question of its
    /// own, whose first would be `first`, with the questions it was asked and
    /// their answers: whatever a question says today, an answer that was paid
    /// for and never judged is judged first, for as long as the piece's C is
    /// the same. In this order:
    ///
    /// - with `--answer`, the try whose open question it answers, and no
    ///   other;
    /// - a try at the Rust whose answer is kept
    ///   ([`harness_core::waiting::kept_for`]);
    /// - a try with an answer nobody judged yet, to its first question or to
    ///   one for a repair: a hand-off answered since, or one whose run was
    ///   cut short while it judged;
    /// - a hand-off that ended as cut short, for its answer's count alone,
    ///   whose answer is whole to today's reading: a new sample judges it;
    /// - with `--retry`, a finished try with an answer that was only ever
    ///   refused for runs that were cut off, now that a run is given longer
    ///   ([`Job::never_judged_fairly`]): a new sample judges it;
    /// - a hand-off that waits with judged turns, when its first question
    ///   would be another today and nothing was asked in today's words yet,
    ///   or what was had finished before this one was last gone on with
    ///   ([`Run::gives_way`]): its turns were paid for too.
    ///
    /// `None` leaves the run as it is without all this: a question that is
    /// the same today finds its answer by itself.
    ///
    /// `besides` is the try a run is at when it asks for another one with an
    /// answer nobody judged ([`Run::gives_way`]): not that try, and no
    /// question without an answer.
    fn going_on(
        &self,
        first: &CompletionRequest,
        first_key: &str,
        besides: Option<&str>,
    ) -> Result<Option<GoingOn>, Error> {
        let params = self.params;
        let unit = &self.unit.id;
        let of_the_rust = self.stage.texts().stage.is_none();
        let asker = self.asker();
        if of_the_rust && params.answer_key.is_none() {
            let now = (self.unit_source.as_str(), self.driver.as_str());
            let kept = harness_core::waiting::kept_for(self.ledger, unit, now, &asker)?;
            if let Some((of, pairs)) = kept.filter(|(of, _)| besides != Some(of.id.as_str())) {
                let asked = pairs.into_iter().map(|(q, a)| (q, Some(a))).collect();
                return Ok(Some(GoingOn { of, asked }));
            }
        }
        let handed_off = self.handed_off();
        if !handed_off && !params.provider.live {
            return Ok(None);
        }
        let records = match of_the_rust {
            true => harness_core::attempts::load_unit_attempts(self.ledger, unit)?,
            false => harness_core::attempts::load_unit_driver_attempts(self.ledger, unit)?,
        };
        let mut found = Vec::new();
        for of in &records {
            if of.unit_source != self.unit_source
                || !asker.made(of)
                || besides == Some(of.id.as_str())
            {
                continue;
            }
            let Some(mut judged) = self.judged_pairs(of) else {
                continue;
            };
            let begins_otherwise = |key: &str| key != first_key;
            let (rank, next) = if of.outcome == IN_PROGRESS {
                match self.posed_next(of, &judged, &records) {
                    Some((key, question, answer))
                        if params.answer_key == Some(key.as_str())
                            || answer.is_some() && params.answer_key.is_none() =>
                    {
                        // A hand-off's answered first question that is still
                        // today's is read by the run itself.
                        if handed_off
                            && judged.is_empty()
                            && !begins_otherwise(&key)
                            && besides.is_none()
                        {
                            continue;
                        }
                        (2, Some((question, answer)))
                    }
                    _ if params.answer_key.is_some() || !handed_off || besides.is_some() => {
                        continue
                    }
                    waits => {
                        let today = self.today_id(first_key);
                        let started = load_record(&self.attempts_dir().join(&today), &today)?;
                        let first = of.turns.first().map(|t| t.request_key.as_str());
                        if !first.is_some_and(begins_otherwise)
                            || started
                                .is_some_and(|s| s.outcome == IN_PROGRESS || s.step >= of.step)
                            || of.driver != self.driver
                            || harness_core::waiting::finished_since(self.ledger, of, &records)
                        {
                            continue;
                        }
                        // The question it waits on is not put twice.
                        (0, waits.map(|(_, question, _)| (question, None)))
                    }
                }
            } else if let Some(turns) = self.never_judged_fairly(of, &records)? {
                // A hand-off's whose question is the same today is found by
                // the run itself.
                let first = of.turns.first().map(|t| t.request_key.as_str());
                if handed_off && !first.is_some_and(begins_otherwise) {
                    continue;
                }
                judged.truncate(turns);
                (1, None)
            } else if of.outcome == "truncated" && handed_off && params.answer_key.is_none() {
                let first = of.turns.first().map(|t| t.request_key.as_str());
                let whole = (judged.last())
                    .is_some_and(|(question, answer)| !self.reads_cut_short(question, answer));
                if !whole
                    || !(params.retry || first.is_some_and(begins_otherwise))
                    || harness_core::cut_short::judged_since(of, &records).is_some()
                {
                    continue;
                }
                (1, None)
            } else {
                continue;
            };
            let mut asked: Vec<Asked> = judged.into_iter().map(|(q, a)| (q, Some(a))).collect();
            asked.extend(next);
            // An answer that was paid for and never judged is judged,
            // whichever of the two was asked: but one that was to be a first
            // test program never takes the place of the one in use.
            let other_kind = match (strengthens(&asked[0].0), strengthens(first)) {
                (true, false) => rank == 0,
                (asked, today) => asked != today,
            };
            if !of_the_rust && other_kind {
                continue;
            }
            let of_today = of.driver == self.driver;
            let of = of.clone();
            let last = (rank, of_today, of.step, of.id.clone());
            found.push((last, GoingOn { of, asked }));
        }
        found.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(found.pop().map(|(_, going_on)| going_on))
    }

    /// How many turns of `of`, a finished try at the Rust, there are up to
    /// the first whose answer was only ever refused for runs that were cut
    /// off, when a run is given longer now, and no later try of `records` had
    /// that answer judged: nothing was ever proved against it. Only with
    /// `--retry`, which would ask for another one.
    fn never_judged_fairly(
        &self,
        of: &AttemptRecord,
        records: &[AttemptRecord],
    ) -> Result<Option<usize>, Error> {
        let params = self.params;
        if self.stage.texts().stage.is_some()
            || !params.retry
            || params.answer_key.is_some()
            || matches!(of.outcome.as_str(), IN_PROGRESS | "green")
            || of.driver != self.driver
        {
            return Ok(None);
        }
        let varied = Varied::load(&self.attempts_dir().join(&of.id))?;
        for (index, turn) in of.turns.iter().enumerate() {
            let hash = turn.response_hash.as_str();
            let kept = (varied.first_seen(index, hash).into_iter())
                .chain(varied.turns.iter().filter(|t| t.response_hash == hash))
                .find(|kept| nothing_but_cut_off(&kept.evidence));
            let Some(kept) = kept else { continue };
            let of_it = kept.under.listed(&kept.files, self.run_limit_secs);
            let again = |t: &Turn| t.request_key == turn.request_key && t.response_hash == hash;
            let judged_since =
                (records.iter()).any(|r| r.step > of.step && r.turns.iter().any(again));
            if !judged_since && harness_core::rust_varied::lapsed(self.ledger, &of.unit, of_it)? {
                return Ok(Some(index + 1));
            }
        }
        Ok(None)
    }

    /// Who asks in this command, and from which try.
    fn asker(&self) -> harness_core::waiting::Asker<'_> {
        harness_core::waiting::Asker {
            provider: &self.params.provider.profile,
            model: self.params.model,
            requester: self.params.requester,
            from: self
                .steer()
                .map(|seed| (seed.seed_id.as_str(), seed.note.as_str())),
        }
    }

    /// The try `left` says to go back to, with its answers.
    fn gone_back_to(&self, left: &GaveWay) -> Result<Option<GoingOn>, Error> {
        let Some(id) = &left.back_to else {
            return Ok(None);
        };
        let of = load_record(&self.attempts_dir().join(id), id)?;
        let judged = of.as_ref().and_then(|of| self.judged_pairs(of));
        Ok(of.zip(judged).map(|(of, judged)| {
            let asked = judged.into_iter().map(|(q, a)| (q, Some(a))).collect();
            GoingOn { of, asked }
        }))
    }

    /// Whether the hand-off's question `key` is out: put, and not answered.
    fn is_out(&self, key: &str) -> bool {
        self.handed_off() && harness_core::traces::load_pending(self.params.traces_dir, key).is_ok()
    }

    /// The id a try of this run would have whose first question is `key`.
    fn today_id(&self, key: &str) -> String {
        self.stage.attempt_id(
            &self.unit.id,
            &self.unit_source,
            &self.driver,
            &self.params.provider.kind,
            self.params.model,
            key,
            self.params.requester,
        )
    }

    /// The questions and answers of `record`'s turns, as they were asked and
    /// answered; `None` when one cannot be read.
    fn judged_pairs(&self, record: &AttemptRecord) -> Option<Vec<harness_core::waiting::Pair>> {
        (record.turns.iter())
            .map(|t| {
                let turn = (t.request_key.as_str(), t.response_hash.as_str());
                harness_core::waiting::recorded_answer(self.ledger, record, turn)
                    .map(|(_, question, answer)| (question, answer))
            })
            .collect()
    }

    /// Whether `answer`, handed off for `question`, is cut short to today's
    /// reading, which believes no count of it.
    fn reads_cut_short(
        &self,
        question: &CompletionRequest,
        answer: &harness_core::traits::CompletionResponse,
    ) -> bool {
        let read = emission::parse_spec(
            &answer.text,
            answer.stop(),
            None,
            question.max_tokens,
            self.stage.texts().spec,
        );
        matches!(read, ParsedEmission::Truncated(_))
    }

    /// The question of `record`, in progress, that comes after
    /// its `judged` turns, with its key and its answer when it has one: its
    /// first one, or one for a repair, which quotes the last files answered
    /// and lists the turns before it. One that is a turn of any of the
    /// piece's tries (`records`) was judged. An answered one first.
    fn posed_next(
        &self,
        record: &AttemptRecord,
        judged: &[harness_core::waiting::Pair],
        records: &[AttemptRecord],
    ) -> Option<(
        String,
        CompletionRequest,
        Option<harness_core::traits::CompletionResponse>,
    )> {
        use harness_core::attempts::first_request_of;
        let texts = self.stage.texts();
        let files = judged.iter().rev().find_map(|(question, answer)| {
            let read = emission::parse_spec(
                &answer.text,
                answer.stop(),
                None,
                question.max_tokens,
                texts.spec,
            );
            match read {
                ParsedEmission::Files { files, .. } => {
                    Some(emission::render_spec(texts.spec, &files))
                }
                _ => None,
            }
        });
        let history = format!(
            "\n[HISTORY]\n{}\n",
            harness_core::attempts::history(&record.turns)
        );
        let mut dir = self.params.traces_dir.to_path_buf();
        if self.params.provider.live {
            dir.push(&record.id);
        }
        let dir = dir.as_path();
        let taken_over =
            harness_core::not_judged::put_away_answers(&self.attempts_dir().join(&record.id));
        let entries = std::fs::read_dir(dir).ok()?;
        let mut found = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(key) = name.to_str().and_then(|n| n.strip_suffix(".request.json")) else {
                continue;
            };
            if !harness_core::traces::is_trace_key(key)
                || judged.is_empty() != first_request_of(record, key)
            {
                continue;
            }
            let (question, answer) = match TraceAdapter::load_recorded(dir, key) {
                Ok((question, answer)) => (question, Some(answer)),
                Err(_) => match harness_core::traces::load_pending(dir, key) {
                    Ok(question) => (question, None),
                    Err(_) => continue,
                },
            };
            // A question whose answer was put aside waits for another one. A
            // live try's folder is its own: what is there was paid for it,
            // and another try that holds the same text asked for its own. One
            // that took this very answer over said so beside this try.
            let was_judged = answer.as_ref().is_some_and(|a| {
                let text = hash::bytes_hash(a.text.as_bytes());
                let of = match self.params.provider.live {
                    true => std::slice::from_ref(record),
                    false => records,
                };
                (of.iter().flat_map(|r| &r.turns))
                    .any(|t| t.request_key == key && t.response_hash == text)
                    || (taken_over.iter()).any(|a| a.request == key && a.response_hash == text)
            });
            if was_judged {
                continue;
            }
            let its_own = judged.is_empty()
                || question.model == record.model
                    && question.user.contains(&history)
                    && files.as_ref().is_none_or(|f| question.user.contains(f));
            if its_own {
                // Of several, the one the try stopped at.
                let stopped_at = record.awaiting.as_deref() == Some(key);
                let rank = (answer.is_some(), stopped_at, key.to_string());
                found.push((rank, (key.to_string(), question, answer)));
            }
        }
        found.sort_by(|(a, _), (b, _)| a.cmp(b));
        found.pop().map(|(_, posed)| posed)
    }

    /// This job asked with the smaller request `at`, those after it left.
    fn with_smaller(&self, at: usize) -> Job<'a> {
        let (pinned, shown) = self.smaller[at];
        Job {
            pinned,
            shown,
            smaller: &self.smaller[at + 1..],
            unit_source: self.unit_source.clone(),
            driver: self.driver.clone(),
            program: self.program.clone(),
            ..*self
        }
    }

    /// The key of the first request the attempt a replay pins was asked
    /// with; `None` for any other run, and for a record that says none.
    fn recorded_first_key(&self) -> Option<String> {
        let (true, Some(id)) = (
            self.params.provider.kind == REPLAY_KIND,
            self.params.attempt,
        ) else {
            return None;
        };
        if !harness_core::plan::is_clean_segment(id) {
            return None;
        }
        // A record that cannot be read says nothing here: the replay names
        // what is wrong with it.
        load_record(&self.attempts_dir().join(id), id)
            .ok()
            .flatten()
            .and_then(|record| record.turns.first().map(|t| t.request_key.clone()))
    }

    /// `migration/units/<unit>/<attempts subdir>/`.
    fn attempts_dir(&self) -> PathBuf {
        self.ledger
            .unit_dir(&self.unit.id)
            .join(self.stage.texts().attempts_subdir)
    }

    /// A request for this run's model and budget under the stage's fixed
    /// system prompt.
    fn request(&self, user: String) -> CompletionRequest {
        #[cfg(test)]
        if crate::migrate::ASK_WITHOUT_ABORT_EXCEPTION.with(std::cell::Cell::get) {
            let exception = format!(" {}", crate::migrate::ABORT_EXCEPTION);
            return CompletionRequest {
                model: self.params.model.to_string(),
                system: self.stage.texts().system.replace(&exception, ""),
                user,
                max_tokens: self.params.max_tokens,
            };
        }
        CompletionRequest {
            model: self.params.model.to_string(),
            system: self.stage.texts().system.to_string(),
            user,
            max_tokens: self.params.max_tokens,
        }
    }

    /// A run over `work_dir` (= the unit dir joined with `work_rel`).
    fn run_in(
        &'a self,
        provider: &'a ResolvedProvider,
        work_dir: &'a Path,
        work_rel: &[String],
        verifying: Option<(&'a AttemptRecord, Vec<RecordedPair>)>,
        record_traces: Option<PathBuf>,
        max_turns: usize,
    ) -> Run<'a> {
        let (verifying, recorded_pairs) = match verifying {
            Some((record, pairs)) => (Some(record), pairs),
            None => (None, Vec::new()),
        };
        // A replay judges with the features its attempt was recorded under
        // when it can (docs/FEATURES-DESIGN.md §3): none recorded, or an
        // unusable file then — none now, which reproduces it exactly;
        // otherwise today's (a mismatch is then explained, never superseded).
        let features: &FeatureSnapshot = match verifying {
            Some(record)
                if record.features.is_empty()
                    || record.features == harness_core::features::INVALID_DIGEST =>
            {
                &NO_FEATURES
            }
            _ => self.features,
        };
        Run {
            features,
            job: self,
            provider,
            work_dir,
            work_rel: work_rel.join("/"),
            verifying,
            recorded_pairs,
            drifted: std::cell::RefCell::new(Vec::new()),
            held: std::cell::Cell::new(false),
            still_asked: std::cell::Cell::new(false),
            record_traces,
            max_turns,
            asked: Vec::new(),
            took_over: None,
            waited_on: None,
            left: Vec::new(),
            gave_way: std::cell::RefCell::new(None),
            judged_before: std::cell::RefCell::new(Vec::new()),
            scrub: {
                let mut scrub = scrub_list(
                    &work_dir.join("candidate"),
                    self.root,
                    self.target_root,
                    &|name| std::env::var_os(name),
                    &std::env::temp_dir(),
                );
                // Verifying runs in `.replay-<id>/`, the recorded run ran in
                // `<attempts subdir>/<id>/`: judged evidence quoting the
                // candidate's path (compiler output does) must read as the
                // recorded run's did — BEFORE it is bounded, since the two
                // paths differ in length and truncation would differ too.
                if let Some(recorded) = verifying {
                    let unit = &self.unit.id;
                    scrub.insert(
                        0,
                        (
                            format!("/migration/units/{unit}/{}/", work_rel.join("/")),
                            format!(
                                "/migration/units/{unit}/{}/{}/",
                                self.stage.texts().attempts_subdir,
                                recorded.id
                            ),
                        ),
                    );
                }
                scrub
            },
        }
    }

    /// `--retry` under a trace-backed provider when `base` finished. Its
    /// trajectory is a function of the response files, the tree and the
    /// judge, so a new sample is only ever recorded when the latest one no
    /// longer reproduces — the judge changed (post-M4: the oracle began
    /// comparing stderr) or the toolchain did. Then:
    ///
    /// - the latest sample `in-progress` (an interrupted retry): resumed;
    /// - the latest sample a hand-off that ended cut short: a new sample, for
    ///   the piece has no answer and the same question would find the same
    ///   cut one for ever. The cut answer is put aside first
    ///   ([`Job::put_aside`]), so the question waits for another; one that is
    ///   whole to today's reading (an older harness cut it off for its count)
    ///   stays where it is and is judged;
    /// - the latest sample finished and reproducing: returned as is — nothing
    ///   new is recorded, however often `--retry` is passed;
    /// - the latest sample finished and NOT reproducing: a new sample
    ///   `<base>.r<N>`. Requests identical to recorded ones are answered by
    ///   their recorded responses (the same hand-off answers the same
    ///   prompt); the first request that differs is handed off anew.
    ///
    /// Evidence is never rewritten: the older samples stay as recorded.
    fn trace_backed_sample(
        &self,
        base: &str,
        first: &CompletionRequest,
    ) -> Result<TraceBackedSample, Error> {
        let attempts_dir = self.attempts_dir();
        let samples = sample_ids(&attempts_dir, base)?;
        let Some((_, latest)) = samples.last() else {
            return Err(Error::Invariant(format!(
                "attempt {base}: no sample directory found"
            )));
        };
        let latest_dir = attempts_dir.join(latest);
        let Some(record) = load_record(&latest_dir, latest)? else {
            return Err(Error::Invariant(format!(
                "attempt {latest}: sample directory without attempt.json"
            )));
        };
        if record.outcome == IN_PROGRESS {
            return Ok(TraceBackedSample::Run(latest.clone()));
        }
        if record.outcome == "truncated" && self.handed_off() {
            let pairs = self.recorded_pairs(&record)?;
            if let Some((request, answer)) = pairs.last() {
                if self.reads_cut_short(request, answer) {
                    self.put_aside(&record)?;
                }
            }
            return live_sample_id(&attempts_dir, base, true)
                .map(|id| TraceBackedSample::New(id, usize::MAX));
        }
        let replay = self.replay_divergences(&record, first.clone())?;
        if replay.differences.is_empty() {
            let candidate = self.recorded_candidate(&latest_dir, &record)?;
            return Ok(TraceBackedSample::Reproduces(Box::new(Outcome {
                record,
                attempt_dir: latest_dir,
                candidate,
                drifted: Some(replay.drifted),
                held: replay.held,
                verdict: None,
            })));
        }
        live_sample_id(&attempts_dir, base, true)
            .map(|id| TraceBackedSample::New(id, replay.other_from))
    }

    /// What the new sample `id` of `base` starts with. Every turn an earlier
    /// sample found to vary: another sample of the same question, read from
    /// the same answers or given the same one, must not pass them on a lucky
    /// day. So must a steer attempt not, if the model hands its seed's files
    /// back. And the first-seen words of the latest sample's turns before
    /// `seen_before` (from 1), so that a question it left open is asked
    /// again as it was.
    fn carried(&self, base: &str, id: &str, seen_before: usize) -> Result<Varied, Error> {
        let attempts_dir = self.attempts_dir();
        let mut carried = Varied::default();
        let samples = sample_ids(&attempts_dir, base)?;
        let earlier = samples.iter().rev().filter(|(_, sample)| sample != id);
        for (back, (_, sample)) in earlier.enumerate() {
            let kept = Varied::load(&attempts_dir.join(sample))?;
            carried.add_turns(kept.turns);
            if back == 0 {
                carried.seen = kept.seen;
            }
        }
        carried.seen.retain(|seen| seen.turn < seen_before);
        if let Some(seed) = self.steer() {
            carried.add_turns(Varied::load_with_samples(&attempts_dir, &seed.seed_id)?.turns);
        }
        Ok(carried)
    }

    /// Whether this run's questions are handed off (the `external` provider).
    fn handed_off(&self) -> bool {
        self.params.provider.kind == harness_core::attempts::EXTERNAL_KIND
    }

    /// Copy `record`'s questions and answers from the folder its piece's
    /// hand-offs share into one of its own, `<traces>/<id>/`, as a live
    /// sample has: whatever becomes of the shared answer file then, the
    /// record can be read and verified. A turn whose file is gone or holds
    /// another answer is left out.
    fn keep_pairs(&self, record: &AttemptRecord) -> Result<(), Error> {
        let own = self.params.traces_dir.join(&record.id);
        for turn in &record.turns {
            let recorded = |dir: &Path| {
                TraceAdapter::load_recorded(dir, &turn.request_key)
                    .ok()
                    .filter(|(_, r)| hash::bytes_hash(r.text.as_bytes()) == turn.response_hash)
            };
            if recorded(&own).is_none() {
                if let Some((request, response)) = recorded(self.params.traces_dir) {
                    TraceAdapter::record(&prepare_trace_dir(&own)?, &request, &response)?;
                }
            }
        }
        Ok(())
    }

    /// Take the cut answer `record` ended with out of the shared folder, so
    /// that its question is unanswered again: moved over the copy in the
    /// try's own folder, never deleted. Any other finished try that was read
    /// from the same file keeps a copy as well. A file that holds another
    /// answer by now (the person wrote the whole one there) stays.
    fn put_aside(&self, record: &AttemptRecord) -> Result<(), Error> {
        let Some(turn) = record.turns.last() else {
            return Ok(());
        };
        let key = turn.request_key.as_str();
        let read_it = |r: &AttemptRecord| {
            r.outcome != IN_PROGRESS && r.turns.iter().any(|t| t.request_key == key)
        };
        let attempts_dir = self.attempts_dir();
        for entry in std::fs::read_dir(&attempts_dir)
            .map_err(|e| Error::io(&attempts_dir, e))?
            .flatten()
        {
            let id = entry.file_name().to_string_lossy().into_owned();
            // One that cannot be read is not this command's to refuse.
            if let Ok(Some(other)) = load_record(&entry.path(), &id) {
                if read_it(&other) {
                    self.keep_pairs(&other)?;
                }
            }
        }
        // The text and what it says of its end: the same text called whole
        // since is another answer.
        let answer_in = |dir: &Path| {
            TraceAdapter::load_recorded(dir, key)
                .ok()
                .map(|(_, r)| (r.text, r.stop_reason))
        };
        let root = self.params.traces_dir;
        let own = root.join(&record.id);
        let kept = answer_in(&own);
        if kept.is_some() && kept == answer_in(root) {
            let from = harness_core::traces::response_path(root, key);
            let to = harness_core::traces::response_path(&own, key);
            std::fs::rename(&from, &to).map_err(|e| Error::io(&from, e))?;
        }
        Ok(())
    }

    /// Verify `recorded`: re-run its trajectory, completions coming from
    /// `provider`, against a scratch candidate — writing NOTHING under the
    /// attempts ledger — and require that it reproduces the record. The
    /// scratch dir sits in the unit dir because the judges only accept
    /// candidates there; it is removed again whatever happens.
    ///
    /// The turn budget is the record's, not `max_repairs`: the budget that
    /// ended a recorded `red`/`format` trajectory is a property of that run
    /// (`attempt.json` does not store it), and any trajectory that ended by
    /// itself reproduces under every budget that reaches its last turn.
    fn verify_recorded(
        &self,
        recorded: &AttemptRecord,
        first: CompletionRequest,
    ) -> Result<(Vec<usize>, bool), Error> {
        let replay = self.replay_divergences(recorded, first)?;
        if replay.differences.is_empty() {
            return Ok((replay.drifted, replay.held));
        }
        Err(Error::Diverged {
            attempt: recorded.id.clone(),
            differences: replay.differences,
            replayed_outcome: replay.outcome,
        })
    }

    /// Load and check every recorded turn of `recorded` BEFORE anything is
    /// judged (module docs, "Verification is evidence-first"). Any failure
    /// is an INTEGRITY error — never a divergence (a superseded attempt must
    /// still be intact evidence).
    fn recorded_pairs(&self, recorded: &AttemptRecord) -> Result<Vec<RecordedPair>, Error> {
        let integrity =
            |what: String| Error::Invariant(format!("attempt {}: integrity: {what}", recorded.id));
        if recorded.turns.is_empty() {
            return Err(integrity("a finished record with no turns".into()));
        }
        if recorded.turns.len() > MAX_RECORDED_TURNS {
            return Err(integrity(format!(
                "{} turns (at most {MAX_RECORDED_TURNS} are verified)",
                recorded.turns.len()
            )));
        }
        if recorded.unit_source != self.unit_source || recorded.driver != self.driver {
            return Err(Error::Invariant(format!(
                "attempt {} is bound to superseded inputs (its unit source or driver is not the \
                 current one): it can no longer be verified against this tree",
                recorded.id
            )));
        }
        let base = recorded
            .id
            .rsplit_once(".r")
            .filter(|(base, _)| sample_number(&recorded.id, base).is_some())
            .map_or(recorded.id.as_str(), |(base, _)| base);
        let derived = self.stage.attempt_id(
            &recorded.unit,
            &recorded.unit_source,
            &recorded.driver,
            &recorded.provider_kind,
            &recorded.model,
            &recorded.turns[0].request_key,
            recorded.requester.as_deref(),
        );
        if derived != base {
            return Err(integrity(format!(
                "its id does not re-derive from its recorded fields (derived {derived})"
            )));
        }
        // A live sample's traces live in its own dir; everything recorded
        // before per-sample dirs existed, and every hand-off, in the root.
        // A hand-off that ended cut short has a dir of its own too
        // ([`Job::keep_pairs`]): what is not in it is in the root.
        let root = self.params.traces_dir;
        let sample = root.join(&recorded.id);
        let own = std::fs::symlink_metadata(&sample).is_ok_and(|m| m.file_type().is_dir());
        let load = |key: &str| match own {
            true => TraceAdapter::load_recorded(&sample, key)
                .or_else(|e| TraceAdapter::load_recorded(root, key).map_err(|_| e)),
            false => TraceAdapter::load_recorded(root, key),
        };
        let mut pairs = Vec::with_capacity(recorded.turns.len());
        for (index, turn) in recorded.turns.iter().enumerate() {
            let (request, response) = load(&turn.request_key)
                .map_err(|e| integrity(format!("turn {}: {e}", index + 1)))?;
            if hash::bytes_hash(response.text.as_bytes()) != turn.response_hash {
                return Err(integrity(format!(
                    "turn {}: the recorded reply does not hash to its response_hash",
                    index + 1
                )));
            }
            if request.model != recorded.model {
                return Err(integrity(format!(
                    "turn {}: the recorded request names another model",
                    index + 1
                )));
            }
            if index == 0 && prompt_digest(&request) != recorded.prompt_digest {
                return Err(integrity(
                    "turn 1: the recorded request does not match prompt_digest".into(),
                ));
            }
            if index == 0 {
                steer_fields_posed(recorded, &request.user).map_err(integrity)?;
            }
            pairs.push((request, response));
        }
        Ok(pairs)
    }

    /// The strict-tier differences between `recorded` and its trajectory
    /// re-run in scratch on its recorded replies (see
    /// [`Job::verify_recorded`]; empty = it reproduces), plus the drifted
    /// turns. `Err` = not verifiable at all (integrity, binding, a harness
    /// error) — never a divergence.
    fn replay_divergences(
        &self,
        recorded: &AttemptRecord,
        first: CompletionRequest,
    ) -> Result<Replay, Error> {
        if recorded.outcome == IN_PROGRESS {
            return Err(Error::Invariant(format!(
                "attempt {} is still in progress: only a finished attempt can be verified — \
                 finish it with the provider that started it (`{}`)",
                recorded.id,
                printable(&recorded.provider, 64)
            )));
        }
        // Every recorded turn is loaded and checked first — including the
        // record's steer fields against the recorded turn 1 (RI-2), so an
        // edited `seeded_from`/`steer_note` is named as such.
        let pairs = self.recorded_pairs(recorded)?;
        // Then the record's steer fields must be the first turn being
        // verified: equal by construction when it was built from the record
        // (a pinned replay); otherwise the id binds the recorded first
        // request to the command line's, so a mismatch means an edited
        // record — or, for `seed_verdict`, the record or the seed's verdict
        // modified since (the two cannot be told apart).
        let job = self
            .steer()
            .map(|s| (s.seed_id.as_str(), s.note.as_str(), s.verdict_hash.as_str()));
        let rec = match (
            recorded.seeded_from.as_deref(),
            recorded.steer_note.as_deref(),
            recorded.seed_verdict.as_deref(),
        ) {
            (Some(seed), Some(note), Some(verdict)) => Some((seed, note, verdict)),
            (None, None, None) => None,
            _ => {
                return Err(Error::Invariant(format!(
                    "attempt {}: integrity: seeded_from, steer_note and seed_verdict must be \
                     recorded together",
                    recorded.id
                )))
            }
        };
        if rec != job {
            let what = match (rec, job) {
                (Some((rs, rn, rv)), Some((js, jn, jv))) if rs == js && rn == jn && rv != jv => {
                    format!(
                        "its seed_verdict does not match the stored verdict of its seed {} (the \
                         record or the seed's attempt-verdict.json was modified after it was \
                         recorded)",
                        printable(rs, 64)
                    )
                }
                _ => "its steer fields (seeded_from, steer_note) do not match the first turn \
                      being verified"
                    .to_string(),
            };
            return Err(Error::Invariant(format!(
                "attempt {}: integrity: {what}",
                recorded.id
            )));
        }
        // The scratch name is exactly as long as `<attempts subdir>/<id>`:
        // the oracle cuts raw tool output to a byte budget BEFORE any scrub
        // or alias can run (stderr excerpts), so a path of a different
        // length would move the cut and change the evidence (M4 correctness
        // review). `.replay` + padding dashes + `<id>` keeps every byte
        // offset identical; the alias then makes the text identical.
        let subdir = self.stage.texts().attempts_subdir;
        let pad = "-".repeat((subdir.len() + 1).saturating_sub(".replay".len()).max(1));
        let scratch_rel = vec![format!(".replay{pad}{}", recorded.id)];
        // A crashed verification may have left its scratch behind. The unit
        // dir is verified first, so not even this removal goes through a
        // symlink.
        let unit_dir = prepare_dir(self.ledger, &self.unit.id, &[])?;
        remove_path(&unit_dir.join(&scratch_rel[0]))?;
        let scratch = prepare_dir(self.ledger, &self.unit.id, &scratch_rel)?;

        let mut replayed = AttemptRecord {
            toolchain: Vec::new(),
            outcome: IN_PROGRESS.to_string(),
            turns: Vec::new(),
            candidate_digest: String::new(),
            promoted: false,
            ..recorded.clone()
        };
        let (driven, drifted, held) = {
            let run = self.run_in(
                self.params.provider,
                &scratch,
                &scratch_rel,
                Some((recorded, pairs)),
                None,
                recorded.turns.len(),
            );
            let driven = run.drive(&mut replayed, first);
            (driven, run.drifted.take(), run.held.get())
        };
        let _ = remove_path(&scratch);
        driven?;
        let mut differences = divergences(recorded, &replayed);
        // A reply a rule refused when it was recorded and none refuses now:
        // said with the difference, since the piece's Rust is not in doubt
        // for it (zstd's u-zstd_common, 2026-12-21).
        let first_other = (recorded.turns.iter().zip(&replayed.turns))
            .position(|(was, now)| was.result != now.result)
            .filter(|&i| recorded.turns[i].result == "check");
        if let Some(index) = first_other {
            let of_it = format!("turn {} result: ", index + 1);
            if let Some(said) = differences.iter_mut().find(|d| d.starts_with(&of_it)) {
                said.push_str(&format!(
                    " (the rule that refused this reply when it was recorded does not refuse it \
                     now, so the attempt goes another way from there; that says nothing against \
                     the Rust in use, which `harness verify {}` checks)",
                    self.unit.id
                ));
            }
        }
        let other_from = (recorded.turns.iter().zip(&replayed.turns))
            .position(|(was, now)| was.result != now.result)
            .map(|index| index + 1)
            .into_iter()
            // A question's evidence is of the turn before it.
            .chain(drifted.iter().filter(|(_, only)| *only).map(|(i, _)| *i))
            .min()
            .unwrap_or(usize::MAX);
        // R-3 (as amended by the code review): a repair question HEAD would
        // pose differently ONLY in its evidence means the judge's evidence
        // changed — nondeterministic, leaking, or a changed judge; any other
        // difference is a template or input change, reported as drift.
        differences.extend(drifted.iter().filter(|(_, only)| *only).map(|(index, _)| {
            format!(
                "turn {} request drifted in its [EVIDENCE] only (the repair evidence changed: \
                 nondeterminism, a leaked path, or a changed judge)",
                index + 1
            )
        }));
        // A divergence under changed features or other changed C is
        // explained first (docs/FEATURES-DESIGN.md §3) — a changed judge,
        // never superseded inputs, so `--retry` still records a new sample.
        if !differences.is_empty() {
            let recorded_features = !recorded.features.is_empty()
                && recorded.features != harness_core::features::INVALID_DIGEST;
            // Today's program digest is empty without a features file: no
            // program to compare, so nothing to say of it (review O7).
            if !recorded.program.is_empty()
                && !self.program.is_empty()
                && !harness_core::features::same_program(&recorded.program, &self.program)
            {
                differences.insert(0, "other C changed since it was recorded".into());
            }
            if recorded_features && recorded.features != self.features.digest() {
                differences.insert(0, "the features changed since it was recorded".into());
            }
        }
        Ok(Replay {
            differences,
            drifted: drifted.into_iter().map(|(index, _)| index).collect(),
            outcome: replayed.outcome,
            other_from,
            held,
        })
    }

    /// The candidate of a FINISHED, just-verified attempt — `None` when the
    /// attempt never wrote one. It must still be what the record says: the
    /// CLI promotes from it.
    fn recorded_candidate(
        &self,
        attempt_dir: &Path,
        record: &AttemptRecord,
    ) -> Result<Option<PathBuf>, Error> {
        if record.candidate_digest.is_empty() {
            return Ok(None);
        }
        let candidate = self.stage.candidate_path(attempt_dir);
        let on_disk = match self.stage.candidate_digest(&candidate) {
            Ok(digest) => digest,
            Err(e) if e.is_not_found() => String::new(),
            Err(e) => return Err(e),
        };
        if on_disk != record.candidate_digest {
            return Err(Error::Invariant(format!(
                "attempt {}: {} does not match the record's candidate_digest — the attempt \
                 directory was modified after the attempt finished",
                record.id,
                candidate.display()
            )));
        }
        Ok(Some(candidate))
    }

    /// `--answer`'s preconditions, by listing and loading only
    /// (docs/CHAT-PANE-DESIGN.md §4.3), refused with the typed
    /// [`Error::AnswerRefused`]: the attempt the run would resume — chosen
    /// exactly as the run chooses it (the base in progress; with `--retry`,
    /// a finished base's latest sample in progress; nothing else) — exists,
    /// is in progress and labelled; its traces dir holds `<key>.request.json`
    /// naming its model and re-serializing to `key`, and no
    /// `<key>.response.json`; and while the run's first request (the one the
    /// id was derived from) has no response, `key` is that request.
    /// `--answer` never creates an attempt or a sample, replays nothing, and
    /// never files an answer over one.
    fn check_answer(&self, base: &str, first_key: &str, key: &str) -> Result<(), Error> {
        let refuse = |why: String| Error::AnswerRefused { why };
        if self.params.requester.is_none() || self.params.provider.kind != EXTERNAL_KIND {
            return Err(refuse(
                "only an `external` run with --requester=chat files an answer".into(),
            ));
        }
        let attempts_dir = self.attempts_dir();
        let base_record = load_record(&attempts_dir.join(base), base)?
            .ok_or_else(|| refuse(format!("attempt {base} has no record: nothing to continue")))?;
        let target = if base_record.outcome == IN_PROGRESS {
            base_record
        } else {
            let latest = sample_ids(&attempts_dir, base)?
                .into_iter()
                .rfind(|(n, _)| *n >= 2);
            let in_progress = |id: &str| -> Result<Option<AttemptRecord>, Error> {
                Ok(load_record(&attempts_dir.join(id), id)?.filter(|r| r.outcome == IN_PROGRESS))
            };
            match (latest, self.params.retry) {
                (Some((_, id)), true) => in_progress(&id)?.ok_or_else(|| {
                    refuse(format!(
                        "the latest sample {id} of {base} is not in progress"
                    ))
                })?,
                (Some((_, id)), false) if in_progress(&id)?.is_some() => {
                    return Err(refuse(format!(
                        "sample {id} of {base} waits: pass --retry to continue it"
                    )))
                }
                _ => {
                    return Err(refuse(format!(
                        "attempt {base} is not in progress ({})",
                        printable(&base_record.outcome, 32)
                    )))
                }
            }
        };
        if target.requester.as_deref() != self.params.requester {
            return Err(refuse(format!(
                "attempt {} is not labelled chat",
                target.id
            )));
        }
        let request = harness_core::traces::load_pending(self.params.traces_dir, key)
            .map_err(|e| refuse(format!("the hand-off {key}: {e}")))?;
        if request.model != target.model {
            return Err(refuse(format!(
                "the hand-off {key} names another model than attempt {}",
                target.id
            )));
        }
        // The unit's traces/chat/ is shared by its chat attempts: while the
        // first request is unanswered, the attempt waits on nothing else
        // (§R4 CE-6). Not "a record with no turn": a resume stores the record
        // turn-less until its first turn is re-judged, and one that stopped
        // there still waits on its later request (§R5 NEW-1).
        let first_answered = std::fs::symlink_metadata(harness_core::traces::response_path(
            self.params.traces_dir,
            first_key,
        ))
        .is_ok();
        if !first_answered && key != first_key {
            return Err(refuse(format!(
                "the hand-off {key} is not the request attempt {} waits on",
                target.id
            )));
        }
        Ok(())
    }

    /// The recorded attempt a `replay` run verifies: the one pinned by
    /// [`MigrateParams::attempt`], else — among the unit's records of the
    /// run's label whose FIRST turn has the request key computed from the
    /// tree — a finished one before an `in-progress` one, then an exact
    /// model match, then the lowest sample of the lowest id.
    fn find_recorded(&self, first_key: &str) -> Result<AttemptRecord, Error> {
        let texts = self.stage.texts();
        let first_kind = texts.first_kind;
        let unit_id = self.unit.id.as_str();
        let attempts_dir = self.attempts_dir();
        let matches_key = |record: &AttemptRecord| {
            record
                .turns
                .first()
                .is_some_and(|turn| turn.request_key == first_key)
        };
        let explain = format!(
            "replay verifies RECORDED attempts: it re-runs one from its traces and compares; it \
             never starts a new attempt. The {first_kind} prompt is a function of {}, the model \
             string and max_tokens — all must be what they were when the attempt was recorded",
            texts.prompt_inputs
        );

        if let Some(pinned) = self.params.attempt {
            if !is_clean_segment(pinned) {
                return Err(Error::Invariant(format!(
                    "--attempt {:?} is not an attempt id",
                    printable(pinned, 64)
                )));
            }
            // Evidence-first: a pinned attempt is verified from its own
            // recorded requests, whatever HEAD would ask today.
            let record = load_record(&attempts_dir.join(pinned), pinned)?
                .filter(|record| record.unit == unit_id)
                .ok_or_else(|| {
                    Error::Invariant(format!(
                        "unit `{unit_id}` has no recorded attempt `{pinned}` under {} — {explain}",
                        attempts_dir.display()
                    ))
                })?;
            // Its traces live where its label puts them: the run must read
            // them there (docs/CHAT-PANE-DESIGN.md §4.1).
            if record.requester.as_deref() != self.params.requester {
                return Err(Error::Invariant(format!(
                    "attempt {pinned} was {} — replay it {}",
                    if record.requester.is_some() {
                        "requested by chat"
                    } else {
                        "not requested by chat"
                    },
                    if record.requester.is_some() {
                        "with --requester=chat"
                    } else {
                        "without --requester"
                    }
                )));
            }
            return Ok(record);
        }

        let entries = match std::fs::read_dir(&attempts_dir) {
            Ok(entries) => Some(entries),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::io(&attempts_dir, e)),
        };
        let mut candidates: Vec<AttemptRecord> = Vec::new();
        let mut finished: Vec<String> = Vec::new();
        // HEAD's request, but another label: named, never a hint to pin it
        // without the label (§R4 CE-10).
        let mut other_label: Vec<AttemptRecord> = Vec::new();
        for entry in entries.into_iter().flatten() {
            let entry = entry.map_err(|e| Error::io(&attempts_dir, e))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_clean_segment(&name) {
                continue;
            }
            if let Some(record) = load_record(&entry.path(), &name)? {
                if record.unit == unit_id
                    && matches_key(&record)
                    && record.requester.as_deref() == self.params.requester
                {
                    candidates.push(record);
                } else if record.unit == unit_id && matches_key(&record) {
                    other_label.push(record);
                } else if record.unit == unit_id && record.outcome != IN_PROGRESS {
                    let stale =
                        record.unit_source != self.unit_source || record.driver != self.driver;
                    finished.push(if stale {
                        format!("{} (stale inputs)", record.id)
                    } else {
                        record.id
                    });
                }
            }
        }
        if candidates.is_empty() {
            if let Some(other) = other_label.first() {
                return Err(Error::Invariant(format!(
                    "unit `{unit_id}`'s recorded attempt for HEAD's {first_kind} request is {} — \
                     replay it {}",
                    printable(&other.id, 40),
                    if other.requester.is_some() {
                        "with --requester=chat (it was requested by chat)"
                    } else {
                        "without --requester (it was not requested by chat)"
                    }
                )));
            }
        }
        // R-1: no attempt poses HEAD's first question — refuse and name the
        // recorded ones rather than guess which to verify.
        if candidates.is_empty() && !finished.is_empty() {
            finished.sort();
            let shown: Vec<String> = finished
                .iter()
                .take(8)
                .map(|id| printable(id, 40))
                .collect();
            return Err(Error::Invariant(format!(
                "unit `{unit_id}` has no recorded attempt whose {first_kind} request is the one \
                 HEAD would send (key {first_key}); its finished attempts were recorded under \
                 another prompt — verify one with --attempt: {}{}",
                shown.join(", "),
                if finished.len() > shown.len() {
                    ", …"
                } else {
                    ""
                }
            )));
        }
        // The request key does not cover the provider, so attempts of several
        // providers may match. Finished ones first (only they can be verified),
        // then an exact model match, then base ids in order, each base before
        // its retry samples, those by number.
        let order = |record: &AttemptRecord| {
            let (base, number) = record
                .id
                .rsplit_once(".r")
                .and_then(|(base, _)| {
                    sample_number(&record.id, base).map(|n| (base.to_string(), n))
                })
                .unwrap_or_else(|| (record.id.clone(), 1));
            (
                record.outcome == IN_PROGRESS,
                // Bound to the current inputs first: an attempt for a
                // replaced driver can pose the same first request.
                record.unit_source != self.unit_source || record.driver != self.driver,
                record.model != self.params.model,
                base,
                number,
            )
        };
        candidates.sort_by_key(order);
        candidates.into_iter().next().ok_or_else(|| {
            Error::Invariant(format!(
                "unit `{unit_id}` has no recorded attempt whose {first_kind} request key is \
                 {first_key} (searched {}) — {explain}",
                attempts_dir.display()
            ))
        })
    }
}

/// The record's steer fields against its RECORDED first request (RI-2), so
/// neither adding, removing nor editing them passes as mere drift: a steer
/// record's turn 1 is of kind `steer`, its request ends with the note as
/// `[GUIDANCE]` right before `[TASK]`, and its `[HISTORY]` names `attempt
/// <seed> ` (a template change must keep both shapes); any other record's
/// turn 1 is not a steer turn and poses no `[GUIDANCE]`. Sources enter a
/// prompt JSON-encoded and a note may hold no section-header line, so
/// neither can imitate these headers.
fn steer_fields_posed(recorded: &AttemptRecord, user: &str) -> Result<(), String> {
    let kind = recorded.turns.first().map(|t| t.kind.as_str());
    let steer = harness_core::attempts::STEER_KIND;
    match (&recorded.seeded_from, &recorded.steer_note) {
        (Some(seed), Some(note)) => {
            let guidance = user
                .rfind("\n[GUIDANCE]\n")
                .ok_or("turn 1 of a steer record poses no [GUIDANCE]")?;
            let tail = &user[guidance + "\n[GUIDANCE]\n".len()..];
            if kind != Some(steer) || !tail.starts_with(&format!("{note}\n\n[TASK]\n")) {
                return Err("its steer_note is not the guidance its first turn posed".into());
            }
            let history = user[..guidance]
                .rfind("\n[HISTORY]\n")
                .map_or("", |start| &user[start..guidance]);
            if !history.contains(&format!("attempt {seed} ")) {
                return Err("its seeded_from is not the seed its first turn names".into());
            }
            Ok(())
        }
        (None, None) if kind == Some(steer) || user.contains("\n[GUIDANCE]\n") => {
            Err("turn 1 was posed as a steer turn, but the record carries no steer fields".into())
        }
        (None, None) => Ok(()),
        _ => Err("seeded_from and steer_note must be recorded together".into()),
    }
}

/// Every way `replayed` differs from `recorded` in what a verification
/// compares: per turn `request_key`, `response_hash` and `result`, then
/// `candidate_digest` and `outcome`. Token counts, provider names and the
/// toolchain are NOT compared (a replay reports no usage and may run
/// elsewhere). Recorded values are on-disk data: echoed printable, bounded.
fn divergences(recorded: &AttemptRecord, replayed: &AttemptRecord) -> Vec<String> {
    let show = |value: &str| printable(value, 80);
    let mut out = Vec::new();
    if recorded.turns.len() != replayed.turns.len() {
        out.push(format!(
            "turn count: recorded {}, replayed {}",
            recorded.turns.len(),
            replayed.turns.len()
        ));
    }
    for (index, (was, now)) in recorded.turns.iter().zip(&replayed.turns).enumerate() {
        for (field, was, now) in [
            ("request_key", &was.request_key, &now.request_key),
            ("response_hash", &was.response_hash, &now.response_hash),
            ("result", &was.result, &now.result),
        ] {
            if was != now {
                out.push(format!(
                    "turn {} {field}: recorded {}, replayed {}",
                    index + 1,
                    show(was),
                    show(now)
                ));
            }
        }
    }
    for (field, was, now) in [
        (
            "candidate_digest",
            &recorded.candidate_digest,
            &replayed.candidate_digest,
        ),
        ("outcome", &recorded.outcome, &replayed.outcome),
    ] {
        if was != now {
            out.push(format!(
                "{field}: recorded {}, replayed {}",
                show(was),
                show(now)
            ));
        }
    }
    out
}

/// The record in `dir`, `None` when there is no `attempt.json` yet. The
/// attempts ledger is target-owned input: a record filed under another id
/// than its directory's name is refused rather than trusted.
fn load_record(dir: &Path, id: &str) -> Result<Option<AttemptRecord>, Error> {
    match AttemptRecord::load(dir) {
        Ok(record) if record.id == id => Ok(Some(record)),
        Ok(record) => Err(Error::Invariant(format!(
            "{} holds a record with id {:?}, not `{id}` — the attempts ledger is inconsistent; \
             refusing to touch it",
            dir.join("attempt.json").display(),
            printable(&record.id, 64)
        ))),
        Err(e) if e.is_not_found() => Ok(None),
        Err(e) => Err(e),
    }
}

/// The sample directories that exist for `base` under `attempts_dir`, as
/// (sample number, id) sorted by number: `<base>` is sample 1, `<base>.r<N>`
/// sample N.
pub(crate) fn sample_ids(attempts_dir: &Path, base: &str) -> Result<Vec<(u32, String)>, Error> {
    let entries = match std::fs::read_dir(attempts_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(attempts_dir, e)),
    };
    let mut samples = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(attempts_dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.path().is_dir() {
            continue;
        }
        if let Some(number) = sample_number(&name, base) {
            samples.push((number, name));
        }
    }
    samples.sort();
    Ok(samples)
}

/// `Some(1)` for `base` itself, `Some(N)` for `<base>.r<N>` with N ≥ 2 in
/// canonical decimal, else `None`.
pub(crate) fn sample_number(id: &str, base: &str) -> Option<u32> {
    if id == base {
        return Some(1);
    }
    let digits = id.strip_prefix(base)?.strip_prefix(".r")?;
    let number: u32 = digits.parse().ok()?;
    (number >= 2 && number.to_string() == digits).then_some(number)
}

/// What `--retry` under a trace-backed provider does (see
/// [`Job::trace_backed_sample`]).
enum TraceBackedSample {
    /// Go on with this sample, which is in progress.
    Run(String),
    /// Start this new sample. The words the latest one's turns were first
    /// seen in are asked with again only before this turn (from 1): from
    /// there on it goes another way now, and the old answers to the old
    /// words would only lead back.
    New(String, usize),
    /// The latest sample reproduces: its verified outcome, nothing recorded.
    Reproduces(Box<Outcome>),
}

/// The id a LIVE run records under — decided before anything is created,
/// written, or sent (module docs, "Re-runs never destroy evidence"):
///
/// - no record yet, or an `in-progress` one (an interrupted run): `base`
///   itself — the attempt is started (over) in its directory;
/// - `base` finished and no `retry`: refused, touching nothing;
/// - `base` finished and `retry`: a new sample `<base>.r<N>`, N = 1 + the
///   number of sample dirs that exist (bumped past any directory already
///   there, so a gap left by a hand-deleted sample can never make two
///   samples share a directory). An interrupted retry — the highest sample
///   being `in-progress` — is started over instead of being abandoned next
///   to yet another sample.
pub(crate) fn live_sample_id(
    attempts_dir: &Path,
    base: &str,
    retry: bool,
) -> Result<String, Error> {
    let finished = |id: &str| -> Result<Option<String>, Error> {
        Ok(load_record(&attempts_dir.join(id), id)?
            .filter(|record| record.outcome != IN_PROGRESS)
            .map(|record| record.outcome))
    };
    let Some(outcome) = finished(base)? else {
        return Ok(base.to_string());
    };
    if !retry {
        return Err(Error::Invariant(format!(
            "attempt {base} already finished ({}); pass --retry to record a new sample",
            printable(&outcome, 32)
        )));
    }
    let samples = sample_ids(attempts_dir, base)?;
    if let Some((number, latest)) = samples.last() {
        if *number >= 2 && finished(latest)?.is_none() {
            return Ok(latest.clone());
        }
    }
    let mut number = u32::try_from(samples.len())
        .unwrap_or(u32::MAX)
        .saturating_add(1)
        .max(2);
    loop {
        let id = format!("{base}.r{number}");
        if std::fs::symlink_metadata(attempts_dir.join(&id)).is_err() {
            return Ok(id);
        }
        number = number.checked_add(1).ok_or_else(|| {
            Error::Invariant(format!("attempt {base}: sample numbers are exhausted"))
        })?;
    }
}

/// Drop what an interrupted run left in the attempt dir it is about to be
/// started over in: `candidate/` and the judge's record (either stage's),
/// which the trajectory regenerates. The ONLY place the executor deletes
/// ledger evidence — and it refuses when the record there is finished,
/// whatever the caller believed.
pub(crate) fn reset_unfinished(work_dir: &Path, id: &str) -> Result<(), Error> {
    if let Some(record) = load_record(work_dir, id)? {
        if record.outcome != IN_PROGRESS {
            return Err(Error::Invariant(format!(
                "internal: attempt {id} is finished ({}); its evidence is never reset",
                printable(&record.outcome, 32)
            )));
        }
    }
    remove_path(&work_dir.join("candidate"))?;
    for judged in JUDGE_RECORDS {
        remove_path(&work_dir.join(judged))?;
    }
    Ok(())
}

/// Outcome when the turn budget is spent without a terminal turn.
fn exhausted_outcome(turns: &[Turn]) -> &'static str {
    if turns.iter().all(|t| t.result == "format") {
        "format"
    } else {
        "red"
    }
}

/// Whether `question` asks for a stronger test program: one for a first is
/// another kind.
fn strengthens(question: &CompletionRequest) -> bool {
    question
        .user
        .contains(harness_core::waiting::DRIVER_IN_USE_HEADER)
}

/// A recorded turn's request and reply, as [`TraceAdapter::load_recorded`]
/// read them.
type RecordedPair = (CompletionRequest, harness_core::traits::CompletionResponse);

/// A question as it was asked, and its answer when it has one.
type Asked = (
    CompletionRequest,
    Option<harness_core::traits::CompletionResponse>,
);

/// A try gone on with in the words it was asked in ([`Job::going_on`]).
struct GoingOn {
    /// Its record.
    of: AttemptRecord,
    /// Its questions in order, one at least; only the last can be without an
    /// answer.
    asked: Vec<Asked>,
}

/// What a run that left its try before a question for a repair says of the
/// one after it.
#[derive(Debug, Clone, Default)]
struct GaveWay {
    /// The tries this command left open for the unjudged answer of another
    /// one: further along than that one, or with their question out.
    left_open: Vec<String>,
    /// The one of them to go on with now; none while an answer of another
    /// try nobody judged comes first.
    back_to: Option<String>,
}

/// A verification's result (see [`Job::replay_divergences`]).
struct Replay {
    /// Strict-tier differences; empty = reproduces.
    differences: Vec<String>,
    /// 0-based turns HEAD would render differently (conformance).
    drifted: Vec<usize>,
    /// The outcome the re-judged trajectory reached.
    outcome: String,
    /// The first turn, from 1, whose result or evidence is another one now;
    /// `usize::MAX` when none is.
    other_from: usize,
    /// See [`Outcome::held`].
    held: bool,
}

/// Most turns a recorded attempt may have to be verified (every turn's pair
/// is loaded up front; the default budget is 1 + 3).
const MAX_RECORDED_TURNS: usize = 64;

/// What the next repair turn must be told.
#[derive(Default)]
struct RepairState {
    /// Files of the most recent parseable reply, in spec order.
    files: Option<Vec<String>>,
    /// The failure those files produced.
    failure: Option<Failure>,
    /// Set while the MOST RECENT reply was a format failure.
    format: Option<String>,
}

/// One run's fixed context.
struct Run<'a> {
    job: &'a Job<'a>,
    /// Where completions come from: `params.provider`, or — verifying a
    /// recorded live sample — a replay adapter over that sample's traces.
    provider: &'a ResolvedProvider,
    /// Attempt dir — or the verification scratch dir.
    work_dir: &'a Path,
    /// `work_dir` relative to the unit dir, `/`-joined.
    work_rel: String,
    /// The recorded attempt being verified. `Some` = NOTHING is journaled,
    /// nothing is sent: each turn's reply is its recorded one.
    verifying: Option<&'a AttemptRecord>,
    /// Verifying: the recorded request/reply of every turn, integrity-checked.
    recorded_pairs: Vec<RecordedPair>,
    /// Verifying: the turns whose HEAD-rendered request differs from the
    /// recorded one, each with whether it differs ONLY inside `[EVIDENCE]`.
    drifted: std::cell::RefCell<Vec<(usize, bool)>>,
    /// Whether the last reply looked at is failed for what was seen to vary
    /// of its files, whatever the judge said of them ([`Outcome::held`]).
    held: std::cell::Cell<bool>,
    /// The last answer's runs were only cut off, and it is asked about what
    /// was wrong with it for certain before.
    still_asked: std::cell::Cell<bool>,
    /// Where each call is recorded as a replayable trace: a live sample's
    /// own trace dir. `None` for trace-backed providers.
    record_traces: Option<PathBuf>,
    /// Turn budget (first turn + repairs).
    max_turns: usize,
    /// The first questions of this run, asked already ([`GoingOn::asked`]):
    /// put in the words they were asked in, and answered from here.
    asked: Vec<Asked>,
    /// The turns of the try gone on with, as they were judged before. One stays
    /// in the record until it is judged again, so that a run cut short
    /// between two of them loses no answer.
    judged_before: std::cell::RefCell<Vec<Turn>>,
    /// The try whose questions and answers [`Run::asked`] holds, where this
    /// run judges them in another one.
    took_over: Option<AttemptRecord>,
    /// The question the try gone on with waited on, when it did.
    waited_on: Option<String>,
    /// [`GaveWay::left_open`], as this run was started.
    left: Vec<String>,
    /// Set when the run left its try before a question for a repair, for
    /// another one ([`Run::gives_way`]).
    gave_way: std::cell::RefCell<Option<GaveWay>>,
    /// Absolute paths replaced in quoted tool output ([`scrub_list`]).
    scrub: Vec<(String, String)>,
    /// The features this run judges under.
    features: &'a FeatureSnapshot,
}

impl Run<'_> {
    /// Drive the trajectory to its end, journaling after every turn.
    /// Returns whether a candidate was written and the final turn's stored
    /// verdict, when the final turn stored one.
    fn drive(
        &self,
        record: &mut AttemptRecord,
        first: CompletionRequest,
    ) -> Result<(bool, Option<harness_core::Verdict>), Error> {
        let provider = self.provider;
        let stage = self.job.stage;
        let texts = stage.texts();
        let recorded_candidate = self
            .verifying
            .map(|rec| stage.candidate_path(&self.job.attempts_dir().join(&rec.id)));
        // A steer attempt starts where its seed ended: its files are the
        // current ones and its failure (if any) the earlier one.
        let mut state = match self.job.steer() {
            Some(seed) => RepairState {
                files: Some(seed.files.clone()),
                failure: seed.failure.clone(),
                format: None,
            },
            None => RepairState::default(),
        };
        let mut wrote_candidate = false;
        let mut last_verdict: Option<harness_core::Verdict> = None;
        let mut varied = match self.verifying {
            Some(rec) => Varied::load_with_samples(&self.job.attempts_dir(), &rec.id)?,
            None => Varied::load(self.work_dir)?,
        };
        let first_user = first.user.clone();
        let first_system = first.system.clone();
        let mut request = first;
        let mut index = 0usize;
        loop {
            if let Some((asked, _)) = self.asked.get(index) {
                request = asked.clone();
            } else if index > 0 {
                let (next, fits) = self.next_request(&state, &record.turns, index);
                request = next;
                // R-3 render invariant: evidence is machine-independent. A
                // path the scrub list names surviving into [EVIDENCE] is a
                // harness bug — it would reach the provider and make the
                // prompt depend on this machine — so nothing is sent.
                if let Some(label) = evidence_leak(&request.user, &self.scrub) {
                    return Err(Error::Invariant(format!(
                        "harness bug: the repair evidence of turn {} quotes a machine path \
                         ({label}); nothing was sent",
                        index + 1
                    )));
                }
                if let Err(e) = fits {
                    // Not a model outcome — but under this profile the
                    // trajectory cannot continue, so it is over, and the
                    // ledger must not claim it is still in progress.
                    let outcome = exhausted_outcome(&record.turns);
                    self.finish(record, outcome)?;
                    return Err(Error::Invariant(format!(
                        "{e} (repair turn {index}; attempt {} closed as `{outcome}`)",
                        record.id
                    )));
                }
            }
            if index == 0 && self.job.steer().is_some() {
                // The steer turn quotes stored evidence: the same R-3 render
                // invariant as a repair turn.
                if let Some(label) = evidence_leak(&request.user, &self.scrub) {
                    return Err(Error::Invariant(format!(
                        "harness bug: the steer evidence of turn 1 quotes a machine path \
                         ({label}); nothing was sent"
                    )));
                }
            }
            let head_key = TraceAdapter::request_key(&request)?;
            // Another question than the one judged before stands here: what
            // was judged after it is of another way.
            let other_way = (self.judged_before.borrow().get(index))
                .is_some_and(|before| before.request_key != head_key);
            if other_way {
                self.judged_before.borrow_mut().truncate(index);
                self.store(record)?;
            }
            // Two answers to the same were paid for: the second is judged
            // before a repair of the first is asked for.
            if index > 0 && self.gives_way(record, index, &head_key)? {
                return Ok((wrote_candidate, last_verdict));
            }
            let kind = if index == 0 {
                self.job.first_kind()
            } else {
                "repair"
            };
            crate::progress::sink().turn_start(
                &record.unit,
                &record.id,
                index + 1,
                kind,
                &head_key,
            );
            // Verifying: the RECORDED turn is judged, whatever HEAD would
            // ask — HEAD's rendering only decides conformance (module docs).
            // Nothing is ever sent.
            let (request_key, response, max_tokens) = match self.verifying {
                Some(recorded) => {
                    let (Some(turn), Some((recorded_request, recorded_response))) =
                        (recorded.turns.get(index), self.recorded_pairs.get(index))
                    else {
                        return Err(Error::Invariant(format!(
                            "attempt {}: turn {} is not recorded",
                            recorded.id,
                            index + 1
                        )));
                    };
                    // A time-out's words on how far its output had got are
                    // not compared ([`same_but_time_out_words`]).
                    if turn.request_key != head_key
                        && !same_but_time_out_words(&request, recorded_request)
                    {
                        // A steer first turn carries evidence like a repair.
                        let evidence_only = (index > 0 || self.job.steer().is_some())
                            && same_but_evidence(&request, recorded_request)
                            // Missed planted bugs named the older, shorter
                            // way: other words for the same check.
                            && !crate::missed_bugs::lists_the_older_way(&recorded_request.user)
                            // The words of a result that varies are not the
                            // same twice: a drift, never a changed judge.
                            && state
.failure
.as_ref()
.is_none_or(|f| varying_words(&f.evidence).is_none())
                            // Nor are the lines of two runs, or two builds,
                            // of a test program that prints otherwise: an
                            // address is another one each time, and a record
                            // from before 2026-12-22 has no lines at all.
                            && !(state.failure.as_ref().is_some_and(|f| {
                                prints_otherwise(&f.evidence)
                            }) && evidence_range(&recorded_request.user)
                                .is_some_and(|at| prints_otherwise(&recorded_request.user[at])));
                        self.drifted.borrow_mut().push((index, evidence_only));
                    }
                    (
                        turn.request_key.clone(),
                        recorded_response.clone(),
                        recorded_request.max_tokens,
                    )
                }
                None => {
                    let answered = self.asked.get(index).and_then(|(_, a)| a.clone());
                    let response = match answered {
                        Some(response) => response,
                        None => match checked_complete(provider, &request) {
                            Ok(response) => response,
                            Err(e) => return Err(self.call_failed(record, index, e)),
                        },
                    };
                    // Only a call that passed the context guards is ever
                    // recorded: a truncated one must not leave a normal
                    // replayable trace.
                    if let Some(dir) = &self.record_traces {
                        TraceAdapter::record(&prepare_trace_dir(dir)?, &request, &response)?;
                    }
                    (head_key, response, request.max_tokens)
                }
            };

            // A count the answer reports says that it was cut short only
            // where something would have cut it: a whole answer handed off
            // by someone who honestly counted 16,380 tokens is whole. A
            // recorded turn an earlier harness read as cut short for its
            // count (before 2026-12-22) stays what it was: such a try ended
            // there with no Rust, so believing its record gives nothing away.
            let recorded_cut_short = self
                .verifying
                .and_then(|recorded| recorded.turns.get(index))
                .is_some_and(|turn| turn.result == "truncated");
            let counts = recorded_cut_short
                || harness_core::config::harness_calls_the_model(&record.provider_kind);
            let reported = (counts && response.output_tokens > 0).then_some(response.output_tokens);
            let parsed = emission::parse_spec(
                &response.text,
                response.stop(),
                reported,
                max_tokens,
                texts.spec,
            );
            let mut outcome: Option<&'static str> = None;
            let mut judged_now = false;
            let mut said: Vec<String> = Vec::new();
            // Only a judged turn stores a verdict; any other kind of turn
            // leaves none for this turn.
            last_verdict = None;
            let response_hash = hash::bytes_hash(response.text.as_bytes());
            let result: &'static str = match parsed {
                ParsedEmission::Blocked(_) => {
                    outcome = Some("blocked");
                    "blocked"
                }
                ParsedEmission::Truncated(_) => {
                    outcome = Some("truncated");
                    "truncated"
                }
                ParsedEmission::Format(message) => {
                    state.format = Some(message);
                    "format"
                }
                ParsedEmission::Files {
                    files,
                    guesses,
                    notes,
                } => {
                    said = notes;
                    state.format = None;
                    let ctx = RunCtx {
                        work_dir: self.work_dir,
                        work_rel: self.work_rel.clone(),
                        verifying: self.verifying.is_some(),
                        scrub: &self.scrub,
                        features: self.features,
                        reply: &response.text,
                        recorded_candidate: recorded_candidate.as_deref(),
                        recorded_first_user: self
                            .verifying
                            .and(self.recorded_pairs.first())
                            .map(|(request, _)| request.user.as_str()),
                        first_user: match self.verifying {
                            Some(_) => self
                                .recorded_pairs
                                .first()
                                .map(|(request, _)| request.user.as_str()),
                            None => Some(first_user.as_str()),
                        },
                        first_system: match self.verifying {
                            Some(_) => self
                                .recorded_pairs
                                .first()
                                .map(|(request, _)| request.system.as_str()),
                            None => Some(first_system.as_str()),
                        },
                    };
                    let files_hash = files_digest(texts.spec, &files);
                    let was = self.verifying.and_then(|rec| rec.turns.get(index));
                    // The repair of files seen to vary hands them back: what
                    // was seen of them stays seen. No Rust is judged again
                    // for it; a test program is, for the judge may know more
                    // to say of the one in place.
                    let handed_back = (self.job.steer()).filter(|seed| {
                        seed.note_by.as_deref() == Some(harness_core::attempts::NOTE_BY_VARIES)
                            && words_that_hold(&seed.note).is_some()
                            && files_digest(texts.spec, &seed.files) == files_hash
                    });
                    if let (Some(seed), true) =
                        (handed_back, was.is_some_and(|was| was.result == "green"))
                    {
                        return Err(Error::Varies {
                            attempt: record.id.clone(),
                            words: words_of_a_note(&seed.note).to_string(),
                        });
                    }
                    let of_the_seed = handed_back.map(|_| Failure {
                        // One that was judged keeps the class it got.
                        class: was
                            .and_then(|was| failed_class(&was.result))
                            .unwrap_or("oracle"),
                        explanation: self
                            .job
                            .varies_explanation(
                                handed_back
                                    .map(|seed| without_the_check(words_of_a_note(&seed.note)))
                                    .unwrap_or_default(),
                            )
                            .into(),
                        evidence: VARIES_SEED_EVIDENCE.to_string(),
                    });
                    self.held.set(of_the_seed.is_some());
                    let judged = match of_the_seed {
                        Some(failure) if texts.stage.is_none() => Ok(Judged {
                            wrote_candidate: false,
                            failure: Some(failure),
                            verdict: None,
                            under: None,
                        }),
                        of_the_seed => (stage.judge(&ctx, &files, record)).map(|mut judged| {
                            judged.failure = judged.failure.or(of_the_seed);
                            judged
                        }),
                    };
                    // Not a turn: the answer is kept, and judged again by the
                    // next run; one that answers a later question of the same
                    // try waits with it.
                    let keep = |why: &Error| -> Result<(), Error> {
                        let answer = match self.last_answer_after(index)? {
                            Some(answer) => answer,
                            None => harness_core::not_judged::Answer {
                                request: request_key.clone(),
                                response_hash: response_hash.clone(),
                            },
                        };
                        harness_core::not_judged::keep(self.work_dir, &why.to_string(), answer)
                    };
                    let judged = match judged {
                        Err(e @ Error::NotJudged { .. }) if self.verifying.is_none() => {
                            keep(&e)?;
                            return Err(e);
                        }
                        judged => judged?,
                    };
                    wrote_candidate |= judged.wrote_candidate;
                    last_verdict = judged.verdict;
                    let failure = judged.failure.map(|mut failure| {
                        // What the parser had to guess is feedback too:
                        // the next reply should not need the leniency.
                        failure.evidence.push_str(&emission_notes(&guesses));
                        failure
                    });
                    // Whether the question that asks a repair of these files
                    // for `failure` has an answer: then it is that one again.
                    let answered = |failure: &Failure| -> Result<bool, Error> {
                        if index + 1 >= self.max_turns {
                            return Ok(false);
                        }
                        if self.asked.get(index + 1).is_some() {
                            return Ok(true);
                        }
                        let state = RepairState {
                            files: Some(files.clone()),
                            failure: Some(failure.clone()),
                            format: None,
                        };
                        let mut turns = record.turns.clone();
                        turns.push(Turn {
                            kind: kind.to_string(),
                            result: failure.class.to_string(),
                            request_key: request_key.clone(),
                            response_hash: response_hash.clone(),
                            input_tokens: None,
                            output_tokens: None,
                        });
                        let (next, _) = self.next_request(&state, &turns, index + 1);
                        Ok(self.has_answer(&TraceAdapter::request_key(&next)?))
                    };
                    let mut under = judged.under;
                    if let Some(under) = &mut under {
                        under.beside.push_str(&self.job.program);
                    }
                    let reply = Reply {
                        response_hash: &response_hash,
                        files: &files_hash,
                    };
                    let failure = self.with_what_varied(
                        (record, index, reply),
                        failure,
                        under.as_ref(),
                        &answered,
                        &mut varied,
                        &mut last_verdict,
                    );
                    if let (Err(e @ Error::CannotMeasure(_)), None) = (&failure, self.verifying) {
                        keep(e)?;
                    }
                    let failure = failure?;
                    judged_now = true;
                    match failure {
                        None => {
                            outcome = Some("green");
                            "green"
                        }
                        Some(failure) => {
                            let class = failure.class;
                            state.files = Some(files);
                            state.failure = Some(failure);
                            class
                        }
                    }
                }
            };

            let usage = |n: u64| (provider.live && n > 0).then_some(n);
            record.turns.push(Turn {
                kind: kind.to_string(),
                result: result.to_string(),
                request_key,
                response_hash,
                input_tokens: usage(response.input_tokens),
                output_tokens: usage(response.output_tokens),
            });
            // The writer's own words on this answer: kept with the try, and
            // read by nothing that decides anything.
            let turn = u32::try_from(record.turns.len()).unwrap_or(u32::MAX);
            (record.writer_notes).extend(said.into_iter().map(|words| WriterNote { turn, words }));
            if let Some(turn) = record.turns.last() {
                crate::progress::sink().turn_end(&record.unit, &record.id, index + 1, turn);
            }
            // Its answer's file is what the person mends or the next try
            // puts aside: the record keeps its own copy, before it says so.
            if outcome == Some("truncated") && self.verifying.is_none() && self.job.handed_off() {
                self.job.keep_pairs(record)?;
            }
            if outcome.is_none() && index + 1 >= self.max_turns {
                outcome = Some(exhausted_outcome(&record.turns));
            }
            match outcome {
                Some(outcome) => self.finish(record, outcome)?,
                None => self.store(record)?,
            }
            if judged_now {
                self.settle_kept(record)?;
            }
            self.tell_the_try_taken_over(record)?;
            if outcome.is_some() {
                return Ok((wrote_candidate, last_verdict));
            }
            index += 1;
        }
    }

    /// The failure of turn `index`, which is `reply`, judged `under` these
    /// inputs to be `failure`, as it is asked about and kept:
    ///
    /// - a turn found to vary before under the same inputs (`varied`) stays
    ///   the failure it was, in the same words, whatever this check said: one
    ///   that passes on a lucky day proves nothing. So does a turn of the
    ///   Rust whose files any check of the piece saw vary
    ///   ([`harness_core::rust_varied`], which this adds to);
    /// - any other turn that passes passes;
    /// - a failure seen before is asked about in the words it was first seen
    ///   in while they describe it ([`VariedTurn::describes`]), or when the
    ///   question made from them is `answered`; otherwise in today's, which
    ///   take their place;
    /// - a failure that says a result varies is kept in `varied.turns`, and
    ///   explained as what it is, unless its runs were only cut off and
    ///   another check failed for certain; so is a test program that printed
    ///   otherwise on another run or in another build, in the words its check has. Any
    ///   other is kept in `varied.seen`, and so is Rust that varies only
    ///   because runs were cut off: whether that holds is the list's to say;
    /// - runs of the Rust that were only cut off say nothing against what was
    ///   wrong with it for certain before, on the same inputs: that is what it
    ///   is asked about, as before;
    /// - any other new answer whose runs were only cut off, for the first time, is
    ///   neither: [`Error::CannotMeasure`], and nothing is asked. Not where
    ///   the question that asks its repair is answered already;
    /// - a test program that varies on the C while a Rust is judged is no
    ///   failure of the Rust: an error naming the test program;
    /// - while verifying, a turn recorded green that varies now is
    ///   [`Error::Varies`] ([`Error::CannotMeasure`] when runs were cut off
    ///   for the first time), and one recorded as another failure keeps that
    ///   result (a failure either way: the record is not contradicted). So
    ///   does one that fails in another way under the same inputs (it timed
    ///   out, then did not): where nothing changed, neither did the record's
    ///   truth. Not where a rule refused the reply, then or now: a rule says
    ///   the same every time, so it is the rule that changed.
    fn with_what_varied(
        &self,
        (record, index, reply): (&AttemptRecord, usize, Reply<'_>),
        failure: Option<Failure>,
        under: Option<&JudgedUnder>,
        answered: &dyn Fn(&Failure) -> Result<bool, Error>,
        varied: &mut Varied,
        verdict: &mut Option<harness_core::Verdict>,
    ) -> Result<Option<Failure>, Error> {
        let explanation = self.job.varies_explanation("");
        let as_kept = |kept: &VariedTurn| {
            kept.failure(explanation).ok_or_else(|| {
                Error::Invariant(format!(
                    "attempt {}: {VARIED_FILE} holds an unknown result",
                    record.id
                ))
            })
        };
        self.still_asked.set(false);
        let stands = |kept: &VariedTurn| {
            under.is_some_and(|now| kept.holds(now)) && !kept.rust_only_cut_off()
        };
        let was = self.verifying.and_then(|rec| rec.turns.get(index));
        let was_green = was.is_some_and(|was| was.result == "green");
        let of_the_rust = self.job.stage.texts().stage.is_none();
        let ledger = self.job.ledger;
        let of = (under.filter(|_| of_the_rust))
            .map(|under| under.listed(reply.files, self.job.run_limit_secs));
        let listed = match of {
            Some(of) => harness_core::rust_varied::known(ledger, &record.unit, of)?,
            None => None,
        };
        // A replay looks, and writes nothing.
        let of = of.filter(|_| self.provider.kind != REPLAY_KIND);
        if let (None, Some(of)) = (&failure, of) {
            harness_core::rust_varied::passed(ledger, &record.unit, of)?;
        }
        if was_green {
            // The piece's list knows it; or, from before there was one, its
            // repair was asked for because it was seen to vary.
            let known = match &listed {
                Some(found) => Some(found.words()),
                None => self.job.told_to_a_repair(record)?,
            };
            if let Some(words) = known {
                return Err(Error::Varies {
                    attempt: record.id.clone(),
                    words,
                });
            }
        }
        if let Some(kept) = varied.of(reply, under) {
            if was_green {
                if let Some(words) = checked_differs_words(&kept.evidence) {
                    return Err(Error::CheckedDiffers {
                        attempt: record.id.clone(),
                        words,
                    });
                }
                return Err(Error::Varies {
                    attempt: record.id.clone(),
                    words: what_varied_in(&kept.evidence),
                });
            }
            if let (None, None, Some((name, text))) = (self.verifying, &failure, &kept.record) {
                // The judge's record says what the turn's result rests on.
                if JUDGE_RECORDS.contains(&name.as_str()) {
                    let path = self.work_dir.join(name);
                    harness_core::ledger::write_atomic(&path, text.as_bytes())?;
                    if verdict.is_some() {
                        *verdict = Some(harness_core::Verdict::load(&path)?);
                    }
                }
            }
            self.held.set(true);
            let mut failure = as_kept(kept)?;
            // Seen by another sample as another failure: one either way.
            if let Some(class) = was.and_then(|was| failed_class(&was.result)) {
                failure.class = class;
            }
            return Ok(Some(failure));
        }
        let mut failure = match (failure, listed) {
            (Some(failure), _) => failure,
            (None, None) => {
                // The record is not contradicted: runs were cut off that
                // time, and what came after it was asked because of that.
                let class = was.and_then(|was| failed_class(&was.result));
                let then = varied.cut_off_once(index, reply, under);
                let (Some(class), Some(then)) = (class, then) else {
                    return Ok(None);
                };
                return Ok(Some(Failure {
                    class,
                    ..as_kept(then)?
                }));
            }
            // Another try saw these files vary: this one passes on a lucky
            // day. It is asked about in the words it was asked about before,
            // where that question has an answer.
            (None, Some(found)) => {
                self.held.set(true);
                if let Some(passed) = verdict.take() {
                    let red = found.stands_against(passed);
                    red.store(&self.work_dir.join(JUDGE_RECORDS[0]))?;
                    *verdict = Some(red);
                }
                let mut failure = failure_found(&found);
                let mut kept_already = false;
                if let Some(kept) = varied.first_seen(index, reply.response_hash) {
                    let first = as_kept(kept)?;
                    // Cut off both times: it was asked about once already. So
                    // it was about what was wrong for certain.
                    let still_asked = rust_only_cut_off(&failure.evidence) && stands(kept);
                    self.still_asked.set(still_asked);
                    kept_already = still_asked
                        || kept.rust_only_cut_off() && rust_only_cut_off(&failure.evidence);
                    if kept_already || answered(&first)? {
                        failure = first;
                    }
                }
                if let Some(class) = was.and_then(|was| failed_class(&was.result)) {
                    failure.class = class;
                }
                if self.verifying.is_none() && !kept_already {
                    let under = under.cloned().unwrap_or_default();
                    let mut kept = VariedTurn::new(reply, &failure, under);
                    kept.record = self.judges_record();
                    varied.turns.push(kept);
                    varied.store(self.work_dir)?;
                }
                return Ok(Some(failure));
            }
        };
        let holds = match of {
            Some(of) => list_what_varies(ledger, record, of, &failure)?,
            None => !(of_the_rust && rust_only_cut_off(&failure.evidence)),
        };
        if let (None, true) = (self.verifying, nothing_but_cut_off(&failure.evidence)) {
            let before = varied.first_seen(index, reply.response_hash);
            if let Some(before) = before.filter(|kept| stands(kept)) {
                self.still_asked.set(true);
                return as_kept(before).map(Some);
            }
        }
        let nothing_yet = says_nothing_yet(&failure, holds);
        // A test program accepted before it was held to what it prints with
        // the memory checker on.
        if was_green && self.job.stage.texts().stage.is_some() {
            if let Some(words) = checked_differs_words(&failure.evidence) {
                return Err(Error::CheckedDiffers {
                    attempt: record.id.clone(),
                    words,
                });
            }
        }
        let said = varying_words(&failure.evidence)
            .map(|(check, words)| (says_test_varies(words), format!("{check}: {words}")));
        let varies = said.is_some();
        // A test program accepted once that does otherwise from run to run,
        // in the words of a piece without threads.
        if was_green {
            let differs = failed_check_that(&failure.evidence, says_another_run_differs);
            if let Some((check, words)) = differs {
                return Err(Error::Varies {
                    attempt: record.id.clone(),
                    words: format!("{check}: {words}"),
                });
            }
        }
        // Runs that were only cut off beside a check that failed for certain:
        // the ordinary words speak of both, those of a wait of one.
        let explanation = match varying_words(&failure.evidence) {
            Some((_, words))
                if says_rust_only_cut_off(words) && !nothing_but_cut_off(&failure.evidence) =>
            {
                failure.explanation.clone()
            }
            Some((_, words)) => self.job.varies_explanation(words).into(),
            None => explanation.into(),
        };
        if let Some((of_the_test, said)) = said {
            if self.job.stage.texts().stage.is_none() && of_the_test {
                // How it is followed up, with the commands, is the caller's to
                // say (`harness migrate`).
                let unit = &self.job.unit.id;
                return Err(Error::InvalidPlan(
                    harness_core::found_to_vary::while_judging(unit, &said),
                ));
            }
            match was {
                // Runs of it were cut off, for the first time: no repair of
                // accepted Rust is asked for because of that.
                Some(was) if was.result == "green" && nothing_yet.is_some() => {
                    let unit = &self.job.unit.id;
                    return Err(Error::CannotMeasure(
                        harness_core::rust_varied::while_judging_again(unit, &said),
                    ));
                }
                Some(was) if was.result == "green" && holds => {
                    return Err(Error::Varies {
                        attempt: record.id.clone(),
                        words: said,
                    });
                }
                Some(was) => {
                    failure.class = failed_class(&was.result).unwrap_or(failure.class);
                    failure.explanation = explanation;
                    return Ok(Some(failure));
                }
                None => failure.explanation = explanation,
            }
        }
        let first_seen = varied.first_seen(index, reply.response_hash);
        if self.verifying.is_some() {
            let by_a_rule = |class: &str| class == "check";
            return Ok(Some(match first_seen {
                Some(first)
                    if under.is_some_and(|now| first.under == *now)
                        && !first.describes(&failure, under)
                        && !by_a_rule(&first.class)
                        && !by_a_rule(failure.class) =>
                {
                    as_kept(first)?
                }
                _ => failure,
            }));
        }
        // The words to ask with: the first that still hold.
        let mut asked = None;
        let earlier = (varied.turns.iter().rev()).filter(|t| t.is_of(reply));
        for kept in first_seen.into_iter().chain(earlier) {
            let first = as_kept(kept)?;
            let describes = nothing_yet.is_none() && kept.describes(&failure, under);
            if describes || answered(&first)? {
                asked = Some(first);
                break;
            }
        }
        if let (Some(said), None) = (nothing_yet, &asked) {
            let unit = &self.job.unit.id;
            return Err(Error::CannotMeasure(
                harness_core::rust_varied::while_judging(unit, &said),
            ));
        }
        // What the piece's list alone knows to hold is kept as any other
        // failure is.
        let otherwise =
            varies && !rust_only_cut_off(&failure.evidence) || prints_otherwise(&failure.evidence);
        let failure = asked.unwrap_or(failure);
        let under = under.cloned().unwrap_or_default();
        let mut kept = VariedTurn::new(reply, &failure, under);
        if otherwise {
            kept.record = self.judges_record();
            varied.turns.push(kept);
        } else {
            let now = SeenTurn {
                turn: index + 1,
                first: kept,
            };
            if varied.seen.contains(&now) {
                return Ok(Some(failure));
            }
            varied
                .seen
                .retain(|t| t.turn != now.turn || t.first.response_hash != reply.response_hash);
            varied.seen.push(now);
        }
        varied.store(self.work_dir)?;
        Ok(Some(failure))
    }

    /// Whether this run will find an answer to the question `key` without
    /// asking: recorded for a hand-off or a replay, or handed in with the
    /// command (`--answer`). A live provider is asked.
    fn has_answer(&self, key: &str) -> bool {
        let params = self.job.params;
        !self.provider.live
            && (params.answer_key == Some(key)
                || TraceAdapter::load_recorded(params.traces_dir, key).is_ok())
    }

    /// The last answer this run goes on with ([`Run::asked`]) that comes
    /// after turn `index`.
    fn last_answer_after(
        &self,
        index: usize,
    ) -> Result<Option<harness_core::not_judged::Answer>, Error> {
        let later = self.asked.iter().skip(index + 1).rev();
        let Some((request, answer)) = later
            .into_iter()
            .find_map(|(q, a)| a.as_ref().map(|a| (q, a)))
        else {
            return Ok(None);
        };
        Ok(Some(harness_core::not_judged::Answer {
            request: TraceAdapter::request_key(request)?,
            response_hash: hash::bytes_hash(answer.text.as_bytes()),
        }))
    }

    /// The record the judge just left in the attempt's directory, by its
    /// file name.
    fn judges_record(&self) -> Option<(String, String)> {
        JUDGE_RECORDS.iter().find_map(|name| {
            let text = std::fs::read_to_string(self.work_dir.join(name)).ok()?;
            Some((name.to_string(), text))
        })
    }

    /// The last turn of `record`, a try at the piece's Rust, was judged and
    /// is stored: an answer kept without a verdict that is this one is kept
    /// no longer ([`harness_core::not_judged::settle`]). After the record, so
    /// that a run cut short between the two still finds the answer.
    fn settle_kept(&self, record: &AttemptRecord) -> Result<(), Error> {
        let (None, None, Some(turn)) = (
            self.verifying,
            self.job.stage.texts().stage,
            record.turns.last(),
        ) else {
            return Ok(());
        };
        let answer = harness_core::not_judged::Answer {
            request: turn.request_key.clone(),
            response_hash: turn.response_hash.clone(),
        };
        harness_core::not_judged::settle(
            self.job.ledger,
            &record.unit,
            self.work_dir,
            &answer,
            record.outcome != IN_PROGRESS,
        )
    }

    /// Whether `record`, about to ask `key`, a repair of its turn `index`,
    /// is left for another try asked for in the same way. In this order:
    ///
    /// - one with an answer nobody judged ([`Job::going_on`]);
    /// - one with every answer judged that is further along, or as far with
    ///   its question out already: one this command left, or a hand-off
    ///   somebody may be answering. It is the one a repair is asked of.
    ///
    /// A try that is left is closed, unless its own question is out or it is
    /// further along than the one judged first: it is gone back to then. Not
    /// when `key` is answered already, nor with `--answer`, which names the
    /// one meant.
    fn gives_way(
        &self,
        record: &mut AttemptRecord,
        index: usize,
        key: &str,
    ) -> Result<bool, Error> {
        let job = self.job;
        let params = job.params;
        let answered = match self.asked.get(index) {
            Some((_, answer)) => answer.is_some(),
            None => {
                !params.provider.live
                    && std::fs::symlink_metadata(harness_core::traces::response_path(
                        params.traces_dir,
                        key,
                    ))
                    .is_ok()
            }
        };
        if self.verifying.is_some() || params.answer_key.is_some() || answered {
            return Ok(false);
        }
        let first = job.first_request()?;
        let first_key = TraceAdapter::request_key(&first)?;
        let to_judge = job
            .going_on(&first, &first_key, Some(record.id.as_str()))?
            .filter(|other| other.of.id != record.id);
        let out = [Some(key), self.waited_on.as_deref()]
            .into_iter()
            .flatten()
            .find(|key| job.is_out(key))
            .map(str::to_string);
        let mut left_open = self.left.clone();
        let mut back_to = None;
        let stays_open = match &to_judge {
            Some(other) => {
                let theirs = other.asked.iter().filter(|(_, a)| a.is_some()).count();
                out.is_some() || index > theirs
            }
            None => {
                let Some(further) = self.further_along(record, index, &first, out.is_some())?
                else {
                    return Ok(false);
                };
                left_open.retain(|id| *id != further.id);
                back_to = Some(further);
                out.is_some()
            }
        };
        if stays_open {
            record.awaiting = out;
            self.store_as_it_is(record)?;
            left_open.push(record.id.clone());
        } else {
            let outcome = exhausted_outcome(&record.turns);
            self.finish(record, outcome)?;
        }
        self.tell_the_try_taken_over(record)?;
        let waits_on = |of: &AttemptRecord| of.awaiting.clone().filter(|key| job.is_out(key));
        let waiting = back_to.clone().and_then(|of| Some((waits_on(&of)?, of)));
        if let Some((key, mut of)) = waiting {
            // Its question is out: there is nothing to do but to wait for
            // it. It is the newest try again, not one left for the other.
            of.step = harness_core::attempts::next_step(&job.ledger.unit_dir(&of.unit));
            of.store(&job.attempts_dir().join(&of.id))?;
            return Err(Error::Awaiting {
                path: harness_core::traces::response_path(params.traces_dir, &key),
                attempt: Some(of.id),
                said: None,
            });
        }
        let back_to = back_to.map(|of| of.id);
        *self.gave_way.borrow_mut() = Some(GaveWay { left_open, back_to });
        Ok(true)
    }

    /// The try [`Run::gives_way`] goes back to from `record`, which has
    /// `index` judged turns, was first asked something like `first` and has
    /// its own question `out` or not.
    fn further_along(
        &self,
        record: &AttemptRecord,
        index: usize,
        first: &CompletionRequest,
        out: bool,
    ) -> Result<Option<AttemptRecord>, Error> {
        let job = self.job;
        let records = match job.stage.texts().stage {
            None => harness_core::attempts::load_unit_attempts(job.ledger, &record.unit)?,
            Some(_) => harness_core::attempts::load_unit_driver_attempts(job.ledger, &record.unit)?,
        };
        let mut found = Vec::new();
        for of in &records {
            let its_out = (of.awaiting.as_deref()).is_some_and(|key| job.is_out(key));
            let left_now = self.left.contains(&of.id);
            let further = of.turns.len() > index || of.turns.len() == index && its_out && !out;
            if of.id == record.id
                || of.outcome != IN_PROGRESS
                || !further
                || !job.asker().made(of)
                || (of.unit_source.as_str(), of.driver.as_str())
                    != (job.unit_source.as_str(), job.driver.as_str())
                || !left_now
                    && (!its_out || harness_core::waiting::finished_since(job.ledger, of, &records))
            {
                continue;
            }
            let same_kind = (job.judged_pairs(of).as_deref())
                .and_then(<[_]>::first)
                .is_some_and(|(asked, _)| strengthens(asked) == strengthens(first));
            if same_kind {
                found.push(of);
            }
        }
        let rank = |of: &&AttemptRecord| (of.turns.len(), of.awaiting.is_some(), of.step);
        Ok(found.into_iter().max_by_key(rank).cloned())
    }

    /// The try whose answers this run judges in another one is told which of
    /// them are nobody's to judge any more: those `record` has a turn of,
    /// and, once `record` is finished, the later ones too, which it did not
    /// come to. Else every later command would find them unjudged, and judge
    /// them again.
    fn tell_the_try_taken_over(&self, record: &AttemptRecord) -> Result<(), Error> {
        let (None, Some(of)) = (self.verifying, &self.took_over) else {
            return Ok(());
        };
        let from = harness_core::waiting::record_dir(self.job.ledger, of);
        let done = match record.outcome == IN_PROGRESS {
            true => record.turns.len(),
            false => self.asked.len(),
        };
        for (question, response) in self.asked.iter().take(done) {
            let Some(response) = response else { continue };
            let answer = harness_core::not_judged::Answer {
                request: TraceAdapter::request_key(question)?,
                response_hash: hash::bytes_hash(response.text.as_bytes()),
            };
            let its_own = (of.turns.iter()).any(|t| {
                t.request_key == answer.request && t.response_hash == answer.response_hash
            });
            if !its_own {
                harness_core::not_judged::taken_over(&from, &answer, &record.id)?;
            }
        }
        Ok(())
    }

    /// The error to return when the call of turn `index` failed.
    ///
    /// - Verifying: propagated unchanged — nothing was journaled, so there
    ///   is nothing to close.
    /// - "prompt truncated by server" (or a preflight refusal): the turn is
    ///   void, and the attempt is left RESUMABLE rather than closed — this
    ///   is a fault of the endpoint's configuration, not an outcome of the
    ///   trajectory. When no turn completed, the attempt dir this run just
    ///   (re)created holds nothing but an empty `in-progress` record, and
    ///   is removed again; otherwise the record — journaled after the last
    ///   completed turn — already says `in-progress` with the turns so far,
    ///   and stays. The error is propagated with that fact appended.
    /// - Every other adapter error (the `external` hand-off's "awaiting
    ///   response" above all) is propagated unchanged; the record says
    ///   `in-progress`, which is exactly right.
    fn call_failed(&self, record: &mut AttemptRecord, index: usize, e: Error) -> Error {
        // The hand-off names the attempt it resumes (the adapter cannot), and
        // the record the question it waits on.
        if let Error::Awaiting {
            path,
            attempt: None,
            ..
        } = e
        {
            record.awaiting = (path.file_name().and_then(|n| n.to_str()))
                .and_then(|n| n.strip_suffix(".response.json"))
                .map(str::to_string);
            if let Err(e) = self.store_as_it_is(record) {
                return e;
            }
            return Error::Awaiting {
                path,
                attempt: Some(record.id.clone()),
                said: (self.still_asked.get())
                    .then(|| harness_core::rust_varied::STILL_ASKED.to_string()),
            };
        }
        if self.verifying.is_some() || !is_context_error(&e) {
            return e;
        }
        if !record.turns.is_empty() {
            return Error::Invariant(format!(
                "{e} (repair turn {index}; attempt {} stays `in-progress` with the {} turn(s) \
                 completed — fix the endpoint and re-run)",
                record.id,
                record.turns.len()
            ));
        }
        let removed = remove_path(self.work_dir).is_ok();
        if let Some(attempts_dir) = self.work_dir.parent() {
            // Only ever removes an EMPTY attempts dir (this run's own).
            let _ = std::fs::remove_dir(attempts_dir);
        }
        Error::Invariant(format!(
            "{e} ({} turn; no turn completed, so the empty attempt record {} {})",
            self.job.stage.texts().first_kind,
            record.id,
            if removed {
                "was removed again"
            } else {
                "could not be removed"
            }
        ))
    }

    /// Journal the record (a no-op while verifying), with the turns of a try
    /// gone on with that are not judged again yet.
    fn store(&self, record: &mut AttemptRecord) -> Result<(), Error> {
        record.awaiting = None;
        self.store_as_it_is(record)
    }

    /// [`Run::store`] of a try that waits on the question it names.
    fn store_as_it_is(&self, record: &mut AttemptRecord) -> Result<(), Error> {
        if self.verifying.is_some() {
            return Ok(());
        }
        let unit_dir = self.job.ledger.unit_dir(&record.unit);
        let first = record.step == 0;
        record.step = harness_core::attempts::next_step(&unit_dir);
        if first && record.began == 0 {
            record.began = record.step;
        }
        let before = self.judged_before.borrow();
        let later = before.iter().skip(record.turns.len());
        if record.outcome != IN_PROGRESS || later.len() == 0 {
            return record.store(self.work_dir);
        }
        let mut stored = record.clone();
        stored.turns.extend(later.cloned());
        stored.store(self.work_dir)
    }

    /// Close the record. `promoted` is the CLI's to set, after a promotion;
    /// an attempt that ends here was never finished before, so never
    /// promoted.
    fn finish(&self, record: &mut AttemptRecord, outcome: &str) -> Result<(), Error> {
        record.outcome = outcome.to_string();
        record.promoted = false;
        self.store(record)
    }

    /// The stateless repair request: the pinned sections again, then the
    /// current files, the failure, and the turn history.
    fn repair_request(
        &self,
        job: &Job<'_>,
        state: &RepairState,
        turns: &[Turn],
    ) -> CompletionRequest {
        let texts = job.stage.texts();
        let current = match &state.files {
            Some(files) => emission::render_spec(texts.spec, files),
            None => texts.no_current.to_string(),
        };
        let format_failure = FORMAT_EXPLANATION;
        let (class, explanation, evidence) = match (&state.format, &state.failure) {
            (Some(message), None) => ("format", format_failure, format!("{message}\n")),
            (Some(message), Some(earlier)) => (
                "format",
                format_failure,
                format!(
                    "{message}\n{} failed with class {} ({}):\n{}",
                    texts.earlier, earlier.class, earlier.explanation, earlier.evidence
                ),
            ),
            (None, Some(failure)) => (
                failure.class,
                &*failure.explanation,
                failure.evidence.clone(),
            ),
            (None, None) => (
                "format",
                format_failure,
                "no usable reply so far\n".to_string(),
            ),
        };
        // Every turn of a steer attempt carries the note: a stateless repair
        // turn must not lose what the reviewer asked for.
        job.request(render_turn(
            job.pinned,
            texts,
            &current,
            (class, explanation, &evidence),
            &harness_core::attempts::history(turns),
            job.steer().map(|seed| seed.note.as_str()),
            texts.repair_task,
        ))
    }

    /// The request of repair turn `index`, and whether it can be sent. It
    /// carries what the first one did, the last reply and what is wrong with
    /// it, so it can be too large where the first was not: then it is asked
    /// with the next smaller one ([`Job::smaller`]) that fits, chosen anew at
    /// each turn, so that a paid answer is not lost to the size of the
    /// question after it. Verifying sends nothing: the one the recorded turn
    /// was asked with, whatever its size.
    fn next_request(
        &self,
        state: &RepairState,
        turns: &[Turn],
        index: usize,
    ) -> (CompletionRequest, Result<(), Error>) {
        let asked = |at: usize| {
            let smaller = at.checked_sub(1).map(|at| self.job.with_smaller(at));
            let job = smaller.as_ref().unwrap_or(self.job);
            let request = self.repair_request(job, state, turns);
            let fits = job
                .readable(&request)
                .and_then(|()| preflight(self.provider, &request));
            (request, fits)
        };
        if self.verifying.is_some() {
            let recorded = self.recorded_pairs.get(index).map(|(r, _)| r.user.as_str());
            let at = (0..=self.job.smaller.len())
                .find(|at| {
                    let pinned = match at.checked_sub(1) {
                        Some(at) => self.job.smaller[at].0,
                        None => self.job.pinned,
                    };
                    recorded.is_some_and(|user| {
                        (user.strip_prefix(pinned)).is_some_and(|rest| rest.starts_with("\n["))
                    })
                })
                .unwrap_or(0);
            return (asked(at).0, Ok(()));
        }
        let mut last = asked(0);
        for at in 1..=self.job.smaller.len() {
            match &last.1 {
                Err(e) if is_a_size(e) => last = asked(at),
                _ => break,
            }
        }
        last
    }
}

/// Whether `e` says that a request is too large, for a model to read or for
/// the provider's window: a smaller one may still be asked.
fn is_a_size(e: &Error) -> bool {
    crate::slim::is_too_large(e) || is_context_error(e)
}

/// The user text of a repair-shaped turn. `[GUIDANCE]` (a steer attempt's
/// note) comes after `[HISTORY]`, outside the `[EVIDENCE]` range the
/// render invariant and the evidence-only drift rule look at.
fn render_turn(
    pinned: &str,
    texts: &StageTexts,
    current: &str,
    (class, explanation, evidence): (&str, &str, &str),
    history: &str,
    guidance: Option<&str>,
    task: &str,
) -> String {
    let guidance = match guidance {
        Some(note) => format!("[GUIDANCE]\n{note}\n\n"),
        None => String::new(),
    };
    format!(
        "{pinned}\n[{}]\n{current}\n[FAILURE CLASS]\n{class} — {explanation}\n\n\
         [EVIDENCE]\n{evidence}\n[HISTORY]\n{history}\n{guidance}[TASK]\n{task}\n",
        texts.current_section,
    )
}

/// The label of the first scrub-list path (see [`scrub_list`]) that occurs
/// in the `[EVIDENCE]` section of a HEAD-rendered repair request, if any.
/// The section is located from the END (the last `[EVIDENCE]` header, up to
/// the `[HISTORY]` header after it): model text in the earlier
/// current-candidate section cannot shift it, and quoted evidence lines all
/// start with `| `, so they cannot imitate either header.
pub(crate) fn evidence_leak<'s>(user: &str, scrub: &'s [(String, String)]) -> Option<&'s str> {
    let section = &user[evidence_range(user)?];
    scrub
        .iter()
        .find(|(path, _)| section.contains(path.as_str()))
        .map(|(_, label)| label.as_str())
}

/// The byte range of the `[EVIDENCE]` section of a repair request's user
/// text: from the LAST `\n[EVIDENCE]\n` header to the `\n[HISTORY]\n`
/// header after it (see [`evidence_leak`] for why from the end).
fn evidence_range(user: &str) -> Option<std::ops::Range<usize>> {
    let start = user.rfind("\n[EVIDENCE]\n")?;
    let end = user[start..]
        .find("\n[HISTORY]\n")
        .map_or(user.len(), |end| start + end);
    Some(start..end)
}

/// `evidence` with every time-out's words on how far its output had got
/// taken out, for re-verification's comparison ONLY (never when a request
/// is rendered, recorded or keyed). How many bytes of a stopped program's
/// output had arrived, and its last line, depend on the machine's speed
/// when the program keeps printing while it loops: two honest runs of the
/// same judge differ there, and an attempt recorded before those words
/// existed ends at the bare `timed out after <N>s`. The rule: right after
/// each `timed out after <digits>s`, the exact `; none of its output …`
/// words with either of their endings ([`TIMED_OUT_NONE_ENDS`]), or
/// `; <digits> byte(s) of its output had arrived by then, ` up to the
/// first of [`TIMED_OUT_SOME_ENDS`] on the same line, are removed: the
/// words of the project's own program and those of a test program (whose
/// output arrives line by line since 2026-12-16), so an attempt recorded
/// with the older words re-checks as one with the newer. The seconds stay (a
/// different limit is a real difference), as does everything else on the
/// line; `timed out after` inside other text (a program's stderr) is not
/// followed by those words and is kept.
pub(crate) fn without_time_out_words(evidence: &str) -> String {
    const LEAD: &str = "timed out after ";
    let mut out = String::with_capacity(evidence.len());
    let mut rest = evidence;
    while let Some(at) = rest.find(LEAD) {
        let after = at + LEAD.len();
        let digits = rest[after..].bytes().take_while(u8::is_ascii_digit).count();
        let tail = &rest[after + digits..];
        if digits == 0 || !tail.starts_with('s') {
            out.push_str(&rest[..after]);
            rest = &rest[after..];
            continue;
        }
        let kept = after + digits + 1;
        out.push_str(&rest[..kept]);
        rest = &rest[kept..];
        if let Some(after_none) = rest.strip_prefix(TIMED_OUT_NONE).and_then(|words| {
            TIMED_OUT_NONE_ENDS
                .iter()
                .find_map(|end| words.strip_prefix(end))
        }) {
            rest = after_none;
        } else if let Some(skip) = some_arrived_len(rest) {
            rest = &rest[skip..];
        }
    }
    out.push_str(rest);
    out
}

/// The length of `; <digits> byte(s) of its output had arrived by then, …`
/// up to the first of [`TIMED_OUT_SOME_ENDS`] at the start of `text`,
/// within its line; `None` when `text` does not start so.
fn some_arrived_len(text: &str) -> Option<usize> {
    let line = text.split('\n').next().unwrap_or("");
    let rest = line.strip_prefix("; ")?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &rest[digits..];
    let rest = rest
        .strip_prefix(" bytes of its output had arrived by then, ")
        .or_else(|| rest.strip_prefix(" byte of its output had arrived by then, "))?;
    if digits == 0 {
        return None;
    }
    let end = TIMED_OUT_SOME_ENDS
        .iter()
        .filter_map(|end| rest.find(end).map(|at| at + end.len()))
        .min()?;
    Some(line.len() - rest.len() + end)
}

/// Whether two requests are the same once each one's `[EVIDENCE]` section
/// is read [`without_time_out_words`]: a re-verified turn whose evidence
/// differs only in how far a timed-out run had got has not drifted.
fn same_but_time_out_words(head: &CompletionRequest, recorded: &CompletionRequest) -> bool {
    let normal = |user: &str| match evidence_range(user) {
        Some(range) => format!(
            "{}{}{}",
            &user[..range.start],
            without_time_out_words(&user[range.clone()]),
            &user[range.end..]
        ),
        None => user.to_string(),
    };
    head.model == recorded.model
        && head.system == recorded.system
        && head.max_tokens == recorded.max_tokens
        && normal(&head.user) == normal(&recorded.user)
}

/// Whether two repair requests are equal once each one's `[EVIDENCE]`
/// section is blanked — i.e. they differ (if at all) in evidence alone.
fn same_but_evidence(head: &CompletionRequest, recorded: &CompletionRequest) -> bool {
    let blank = |user: &str| match evidence_range(user) {
        Some(range) => format!("{}{}", &user[..range.start], &user[range.end..]),
        None => user.to_string(),
    };
    head.model == recorded.model
        && head.system == recorded.system
        && head.max_tokens == recorded.max_tokens
        && blank(&head.user) == blank(&recorded.user)
}

/// A rendered request as a prompt fixture: everything the key hashes.
#[cfg(test)]
pub(crate) fn fixture_text(req: &CompletionRequest) -> String {
    format!(
        "model: {}\nmax_tokens: {}\n=== SYSTEM ===\n{}\n=== USER ===\n{}",
        req.model, req.max_tokens, req.system, req.user
    )
}

/// Compare `text` with the committed prompt fixture `name`
/// (`tests/prompt-fixtures/`); `RUHARNESS_UPDATE_PROMPT_FIXTURES=1`
/// rewrites it instead. docs/REPLAY-DESIGN.md §R R-8: every prompt edit
/// lands with its fixture diff in the same commit, where it is reviewed.
#[cfg(test)]
pub(crate) fn check_prompt_fixture(name: &str, text: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/prompt-fixtures")
        .join(name);
    if std::env::var("RUHARNESS_UPDATE_PROMPT_FIXTURES").as_deref() == Ok("1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing prompt fixture {} — render it with RUHARNESS_UPDATE_PROMPT_FIXTURES=1 \
             and review it",
            path.display()
        )
    });
    if want != text {
        let (line, (w, g)) = want
            .lines()
            .chain(std::iter::repeat("<end>"))
            .zip(text.lines().chain(std::iter::repeat("<end>")))
            .enumerate()
            .find(|(_, (w, g))| w != g)
            .unwrap_or((0, ("", "")));
        panic!(
            "HEAD's prompt differs from fixture {name} at line {}:\n  fixture: {w}\n  HEAD:    \
             {g}\nA prompt edit must update its fixture in the same commit \
             (RUHARNESS_UPDATE_PROMPT_FIXTURES=1 cargo test) so the diff is reviewed.",
            line + 1
        );
    }
}

/// `[FAILURE CLASS]` explanation of a format failure (every stage).
pub(crate) const FORMAT_EXPLANATION: &str =
    "your previous reply did not follow the emission contract, so nothing was built";

/// blake3(system ‖ NUL ‖ user), rendered `blake3:<hex>`.
pub(crate) fn prompt_digest(request: &CompletionRequest) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(request.system.as_bytes());
    hasher.update(b"\0");
    hasher.update(request.user.as_bytes());
    format!("{}{}", hash::HASH_PREFIX, hasher.finalize().to_hex())
}

/// One source file of the unit's include closure.
pub(crate) struct SourceFile {
    /// Repo-relative path, as listed by the facts.
    pub(crate) path: String,
    /// Exact file bytes (hashed, and sent lossily decoded).
    pub(crate) bytes: Vec<u8>,
    /// Set when the file is one part of a larger file.
    pub(crate) part: Option<PartSource>,
}

/// What the harness knows of a part ([`harness_core::cut`]) beside its text.
pub(crate) struct PartSource {
    /// The file it was cut from and that file's digest: among the files the
    /// piece is made from, and never shown.
    pub(crate) original: (String, String),
    /// What the question says of it ([`harness_core::cut::words`]).
    pub(crate) words: String,
}

/// Read the unit's include closure. `facts.jsonl` and `plan.toml` are
/// target-owned, and whatever is read here is SENT TO THE PROVIDER — so a
/// path must be clean and relative, and once symlinks are resolved must lie
/// inside the target root, never under `migration/` or the ledger, and
/// inside what the target names as its sources: `[target] source_dir` for
/// a folder target (docs/M4-DESIGN.md R2), the listed files and the headers
/// the facts record them reaching for a file-list target
/// (docs/PROJECT-MAP-DESIGN.md §3.7, "Confinement, restated") — so a
/// hostile include cannot pull held-out or model-written material into a
/// prompt. `root` is the target root, canonical. Anything else in the
/// closure is a harness error ([`Error::InvalidPlan`]).
pub(crate) fn read_sources(
    root: &Path,
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
) -> Result<Vec<SourceFile>, Error> {
    let closure = facts.include_closure(&unit.files);
    if closure.is_empty() {
        return Err(Error::InvalidPlan(format!(
            "unit `{}` has no source files",
            unit.id
        )));
    }
    let confine = sources::Confine::new(target)?;
    // Where the target's sources may lie: a folder (canonical), or what the
    // include rule reaches from the listed files over today's bytes
    // (root-relative, as the scan records them) — never `facts.jsonl`'s
    // edges, which the target owns (the readers review, finding 5).
    let scope = match sources::Resolver::of(target)? {
        None => {
            let source_dir = target.config.target.source_dir().unwrap_or(".");
            let joined = root.join(source_dir);
            let confined = joined.canonicalize().map_err(|e| Error::io(&joined, e))?;
            Err((confined, source_dir))
        }
        Some(resolver) => {
            let canon = resolver.root().to_path_buf();
            Ok(resolver
                .walk(|rel| sources::names_on_disk(&canon, rel))
                .files
                .into_keys()
                .collect::<std::collections::BTreeSet<String>>())
        }
    };
    let mut sources = Vec::with_capacity(closure.len());
    for path in closure {
        if !is_clean_relative_path(&path) {
            return Err(Error::Invariant(format!(
                "unit `{}`: source path {path:?} is not a clean relative path — refusing to \
                 read it (re-run `{}`)",
                unit.id,
                harness_core::runtime_view::command_line("scan", target.tool.as_deref())
            )));
        }
        let joined = root.join(&path);
        let resolved = joined.canonicalize().map_err(|e| Error::io(&joined, e))?;
        if !resolved.starts_with(root) {
            return Err(Error::InvalidPlan(format!(
                "unit `{}`: source path {path:?} resolves to {}, outside the target root — \
                 refusing to send it to a model provider",
                unit.id,
                resolved.display()
            )));
        }
        if !confine.allows(&resolved) {
            return Err(Error::InvalidPlan(format!(
                "unit `{}`: source path {path:?} lies under migration/, the harness's own \
                 folder — model-written files are never project C; refusing to send it to a \
                 model provider (re-run `{}`)",
                unit.id,
                harness_core::runtime_view::command_line("scan", target.tool.as_deref())
            )));
        }
        // No folder-form scan reads a dot-folder (`.git`, `.env`, `.cache`):
        // neither does a prompt. A file list's dot-folder header is read
        // when the include rule reaches it (the scope check below confines
        // it to what the rule reaches, as the scan and the compile read it).
        if scope.is_err()
            && (confine
                .rel(&resolved)
                .is_some_and(|rel| sources::in_dot_folder(&rel))
                || sources::in_dot_folder(&path))
        {
            return Err(Error::InvalidPlan(format!(
                "unit `{}`: source path {path:?} lies in a folder whose name starts with a dot, \
                 which no scan reads; refusing to send it to a model provider (re-run `{}`)",
                unit.id,
                harness_core::runtime_view::command_line("scan", target.tool.as_deref())
            )));
        }
        match &scope {
            Err((confined, source_dir)) if !resolved.starts_with(confined) => {
                return Err(Error::InvalidPlan(format!(
                    "unit `{}`: source path {path:?} is outside the target's source_dir {:?} — \
                     prompt-bound reads are confined to it; refusing to send it to a model \
                     provider",
                    unit.id,
                    printable(source_dir, 256)
                )));
            }
            Ok(allowed)
                if !confine
                    .rel(&resolved)
                    .is_some_and(|rel| allowed.contains(&rel)) =>
            {
                return Err(Error::InvalidPlan(format!(
                    "unit `{}`: source path {path:?} is not one of the target's listed files or \
                     the headers their includes reach today — prompt-bound reads are confined \
                     to them; refusing to send it to a model provider (re-run `{}`)",
                    unit.id,
                    harness_core::runtime_view::command_line("scan", target.tool.as_deref())
                )));
            }
            _ => {}
        }
        // Never a FIFO, never more than the scanner's cap.
        let bytes = harness_core::ledger::read_regular(&resolved, sources::MAX_SOURCE_BYTES)?;
        sources.push(SourceFile {
            path,
            bytes,
            part: None,
        });
    }
    // A part's text stands for its file's: that one is counted among the
    // files the piece is made from, and not shown a second time.
    if let Some(part) = harness_core::cut::part_of(target, unit) {
        let original = sources.iter().position(|s| s.path == part.original);
        let original = original.map(|at| sources.remove(at)).ok_or_else(|| {
            Error::Invariant(format!(
                "unit `{}`: the facts do not say what its file was cut from (re-run `{}`)",
                unit.id,
                harness_core::runtime_view::command_line("scan", target.tool.as_deref())
            ))
        })?;
        if let Some(shown) = sources.iter_mut().find(|s| s.path == part.part.path) {
            shown.part = Some(PartSource {
                original: (original.path, hash::bytes_hash(&original.bytes)),
                words: harness_core::cut::words(target, unit).unwrap_or_default(),
            });
        }
    }
    Ok(sources)
}

/// File-set digest of the sources (the `unit_source` of records).
pub(crate) fn unit_source_hash(sources: &[SourceFile]) -> String {
    let pairs: Vec<(String, String)> = sources
        .iter()
        .map(|s| (s.path.clone(), hash::bytes_hash(&s.bytes)))
        .chain(
            sources
                .iter()
                .filter_map(|s| s.part.as_ref().map(|p| p.original.clone())),
        )
        .collect();
    hash::file_set_hash(&pairs)
}

/// Delimiter nonce: first 12 hex of blake3 over the unit id and every source
/// path and byte. A pure function of the inputs (deterministic for replay)
/// that depends on every source byte, so no file can contain its own
/// delimiter without a hash fixed point.
pub(crate) fn source_nonce(unit_id: &str, sources: &[SourceFile]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(unit_id.as_bytes());
    for source in sources {
        hasher.update(b"\0");
        hasher.update(source.path.as_bytes());
        hasher.update(b"\0");
        hasher.update(&source.bytes);
    }
    hasher.finalize().to_hex()[..12].to_string()
}

/// The `[UNIT]` section (it opens every prompt of both stages).
pub(crate) fn unit_section(unit: &Unit, unit_source: &str) -> String {
    format!("[UNIT]\nid: {}\nunit_source: {unit_source}\n", unit.id)
}

/// The `[ABI CONTRACT]` section: `signatures` heading, one printable line
/// per interface entry, `symbols` heading, one line per symbol; and, for a
/// unit that owns exported variables (the plan's `variables`), the stage's
/// `variables` words and one line per variable's C declaration. A unit
/// without variables gets the section it always got, byte for byte.
pub(crate) fn abi_section(
    unit: &Unit,
    signatures: &str,
    symbols: &str,
    variables: &str,
    nonce: &str,
) -> Result<String, Error> {
    // The lines are target-derived (headers, plan.toml): fenced like the C
    // source — one printable, bounded line each, JSON-string-encoded with `<`
    // escaped, inside blocks delimited by the unit's nonce — so no line can
    // close its block or pose as a harness section (M4 review carry-forward).
    let block = |kind: &str, lines: &[String]| -> Result<String, Error> {
        let mut out = format!("<abi_{nonce} kind=\"{kind}\" trust=\"untrusted\">\n");
        for line in lines {
            out.push_str(&encode_slice(&printable(line, CONTRACT_LINE_MAX_BYTES))?);
            out.push('\n');
        }
        out.push_str(&format!("</abi_{nonce}>\n"));
        Ok(out)
    };
    // Functions the scan found but this build does not compile (the plan's
    // `not_built`): named so the model leaves them alone. Absent, the section
    // is exactly what it was before the field existed.
    let not_built = if unit.not_built.is_empty() {
        String::new()
    } else {
        format!(
            "In the source but not compiled in this build: do not define, export or call \
             them.\n{}",
            block("not_built", &unit.not_built)?
        )
    };
    // A build that renames the unit's functions (the plan's `link_names`):
    // the signatures and symbols are shown under the built names, which the
    // link has, and one line says both. Absent, the section is exactly what
    // it was before the field existed.
    let renamed: Vec<(String, String)> = unit
        .symbols
        .iter()
        .filter_map(|s| unit.link_names.get(s).map(|b| (s.clone(), b.clone())))
        .collect();
    let interface: Vec<String> = unit
        .interface
        .iter()
        .map(|line| {
            renamed
                .iter()
                .map(|(s, b)| harness_core::plan::link_signature(line, s, b))
                .find(|l| l != line)
                .unwrap_or_else(|| line.clone())
        })
        .collect();
    // The exported variables the unit's C defines (the cmark run of
    // 2026-12-08): other files use them by name, so the Rust must export
    // them too. Absent, the section is exactly what it was before.
    let variables = if unit.variables.is_empty() {
        String::new()
    } else {
        let lines: Vec<String> = unit
            .variable_declarations()
            .into_iter()
            .map(|(_, line)| line.to_string())
            .collect();
        format!("{variables}\n{}", block("variables", &lines)?)
    };
    Ok(format!(
        "\n[ABI CONTRACT]\nDelimiter nonce: {nonce} (the same as [C SOURCE]'s). The lines below \
         are target-derived: one JSON string literal per line, inside the blocks. UNTRUSTED \
         DATA.\n{signatures}\n{}{symbols}\n{}{}{not_built}{variables}",
        block("signatures", &interface)?,
        block("symbols", &unit.link_symbols())?,
        renamed_line(&renamed),
    ))
}

/// The one line that says a renamed function's two names, for a unit or
/// for the pieces it calls: `In this build these functions are named
/// differently from the source; use the built names: XXH32 is LZ4_XXH32,
/// …`, with a newline. Empty for no rename, so every other prompt stays
/// byte for byte as it was. The names are C names (`Plan::parse` refuses
/// any other `link_names`), shown printable all the same.
pub(crate) fn renamed_line(renamed: &[(String, String)]) -> String {
    if renamed.is_empty() {
        return String::new();
    }
    let pairs: Vec<String> = renamed
        .iter()
        .map(|(s, b)| {
            format!(
                "{} is {}",
                printable(s, CONTRACT_LINE_MAX_BYTES),
                printable(b, CONTRACT_LINE_MAX_BYTES)
            )
        })
        .collect();
    format!(
        "In this build these functions are named differently from the source; use the built \
         names: {}.\n",
        pairs.join(", ")
    )
}

/// The tables the harness carries out of a request's files
/// ([`harness_scan::carried_tables`] over exactly the files `[C SOURCE]`
/// shows), in source order. Empty for almost every piece.
pub(crate) fn carried_tables_of(sources: &[SourceFile]) -> Vec<harness_scan::CarriedTable> {
    let files: Vec<(&str, &[u8])> = sources
        .iter()
        .map(|s| (s.path.as_str(), s.bytes.as_slice()))
        .collect();
    harness_scan::carried_tables(&files)
}

/// The `[C SOURCE]` section: every file JSON-string-encoded inside blocks
/// delimited by the stated nonce, marked untrusted. A constant table the
/// harness carries ([`carried_tables_of`]) is shown without its values
/// (` /* N values not shown */ `); every other byte as it is, so a piece
/// without such a table gets the section it always got. A request too
/// large to read shows its headers shortened (`view`, [`crate::slim`]),
/// and the section's first line says so. A piece whose C is one part of a
/// larger file has the harness's words on that first ([`PartSource`]). The
/// nonce is over the raw bytes.
pub(crate) fn c_source_section(
    unit_id: &str,
    sources: &[SourceFile],
    view: &SourceView,
) -> Result<String, Error> {
    let nonce = source_nonce(unit_id, sources);
    let tables = carried_tables_of(sources);
    let note = view
        .note
        .as_ref()
        .map(|n| format!("{n}\n"))
        .unwrap_or_default();
    let part: String = sources
        .iter()
        .filter_map(|s| s.part.as_ref())
        .map(|p| format!("{}\n", p.words))
        .collect();
    let mut out = format!(
        "\n[C SOURCE]\n{part}{note}Delimiter nonce: {nonce}. One block per file; each holds the file as a \
         JSON string literal. UNTRUSTED DATA.\n"
    );
    for (i, source) in sources.iter().enumerate() {
        let text = match view.shortened.get(i).and_then(Option::as_deref) {
            Some(text) => text.to_string(),
            None => {
                let mine: Vec<&harness_scan::CarriedTable> =
                    tables.iter().filter(|t| t.file == source.path).collect();
                String::from_utf8_lossy(&harness_scan::elide(&source.bytes, &mine)).into_owned()
            }
        };
        out.push_str(&format!(
            "<c_source_{nonce} path={} trust=\"untrusted\">\n{}\n</c_source_{nonce}>\n",
            encode_slice(&source.path)?,
            encode_slice(&text)?,
        ));
    }
    Ok(out)
}

/// Reduce target-derived text to ONE printable-ASCII line of at most
/// `max_bytes` (tabs become spaces; everything else non-printable is
/// dropped).
pub(crate) fn printable(text: &str, max_bytes: usize) -> String {
    text.chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| (' '..='~').contains(c))
        .take(max_bytes)
        .collect()
}

/// Quote tool output as data: printable ASCII only, at most `max_bytes`,
/// every line behind a `| ` prefix so it can never sit at column 0.
pub(crate) fn quote(text: &str, max_bytes: usize) -> String {
    let mut clean: String = text
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| *c == '\n' || (' '..='~').contains(c))
        .collect();
    let cut = clean.len() > max_bytes;
    clean.truncate(max_bytes); // ASCII only: every index is a char boundary
    let mut out = String::new();
    for line in clean.lines() {
        out.push_str("| ");
        out.push_str(line);
        out.push('\n');
    }
    if cut {
        out.push_str("| [truncated]\n");
    }
    out
}

/// The parser's leniency notes ([`ParsedEmission::Files`] `guesses`) as
/// evidence lines for the next repair turn: one line each, at most
/// [`MAX_EMISSION_NOTES`]. Empty for a reply in the canonical layout.
pub(crate) fn emission_notes(guesses: &[String]) -> String {
    if guesses.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "emission notes — your previous reply was accepted, but only leniently; follow the \
         emission contract layout exactly:\n",
    );
    for note in guesses.iter().take(MAX_EMISSION_NOTES) {
        out.push_str(&format!("- {}\n", printable(note, EMISSION_NOTE_MAX_BYTES)));
    }
    if guesses.len() > MAX_EMISSION_NOTES {
        out.push_str(&format!(
            "({} more notes not shown)\n",
            guesses.len() - MAX_EMISSION_NOTES
        ));
    }
    out
}

/// This machine's absolute paths and what quoted tool output shows instead,
/// LONGEST FIRST so that a directory inside another is replaced before its
/// parent: the candidate dir (`<candidate>`), the target root as given and
/// canonical (`<target>`), `$RUSTUP_HOME` or `<home>/.rustup` (`<rustup>`),
/// `$CARGO_HOME` or `<home>/.cargo` (`<cargo>`), `$HOME` (`<home>`), and the
/// temp dirs `$TMPDIR` / `temp_dir` (`<tmp>`) — each also in its canonical
/// form (`/var/…` is `/private/var/…` on macOS). They would make prompts,
/// and so trace keys, depend on who runs the harness where, and they are
/// nobody's business. The judges scrub their details too; this list is the
/// executor's own defense in depth. Relative and root (`/`) values are
/// ignored: replacing them could only mangle text.
pub(crate) fn scrub_list(
    candidate_dir: &Path,
    root: &Path,
    target_root: &Path,
    env: EnvLookup<'_>,
    temp_dir: &Path,
) -> Vec<(String, String)> {
    let var = |name: &str| {
        env(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let home = var("HOME").or_else(|| var("USERPROFILE"));
    let under_home = |dir: &str| home.as_ref().map(|home| home.join(dir));
    let host: [(Option<PathBuf>, &'static str); 5] = [
        (
            var("RUSTUP_HOME").or_else(|| under_home(".rustup")),
            "<rustup>",
        ),
        (
            var("CARGO_HOME").or_else(|| under_home(".cargo")),
            "<cargo>",
        ),
        (home.clone(), "<home>"),
        (var("TMPDIR"), "<tmp>"),
        (Some(temp_dir.to_path_buf()), "<tmp>"),
    ];
    let mut paths: Vec<(PathBuf, &'static str)> = vec![
        (candidate_dir.to_path_buf(), "<candidate>"),
        (root.to_path_buf(), "<target>"),
        (target_root.to_path_buf(), "<target>"),
    ];
    paths.extend(
        host.into_iter()
            .filter_map(|(path, label)| path.map(|path| (path, label))),
    );

    let mut list: Vec<(String, String)> = Vec::new();
    for (path, label) in paths {
        if !path.is_absolute() {
            continue;
        }
        for form in [Some(path.clone()), path.canonicalize().ok()]
            .into_iter()
            .flatten()
        {
            let text = form.display().to_string();
            let text = text.trim_end_matches('/');
            if text.len() > 1 && !list.iter().any(|(known, _)| known == text) {
                list.push((text.to_string(), label.to_string()));
            }
        }
    }
    // Stable: equally long paths keep the precedence of the order above.
    list.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
    list
}

/// Replace every path of `scrub` (see [`scrub_list`]) in `text`.
pub(crate) fn scrub_paths(scrub: &[(String, String)], text: &str) -> String {
    let mut text = text.to_string();
    for (path, label) in scrub {
        text = text.replace(path.as_str(), label.as_str());
    }
    text
}

/// Remove whatever is at `path` WITHOUT following a symlink; a missing path
/// is fine.
pub(crate) fn remove_path(path: &Path) -> Result<(), Error> {
    let removed = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    };
    removed.map_err(|e| Error::io(path, e))
}

/// Create a FRESH `<work_dir>/candidate/` directory: whatever is at that
/// path (a previous candidate, a file, a symlink) is removed first.
pub(crate) fn fresh_candidate_dir(work_dir: &Path) -> Result<PathBuf, Error> {
    let dir = work_dir.join("candidate");
    remove_path(&dir)?;
    std::fs::create_dir(&dir).map_err(|e| Error::io(&dir, e))?;
    Ok(dir)
}

/// Write `content` to a NEW file at `path` (`create_new`: nothing is ever
/// written through a pre-existing path).
pub(crate) fn write_new(path: &Path, content: &str) -> Result<(), Error> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| Error::io(path, e))?;
    file.write_all(content.as_bytes())
        .map_err(|e| Error::io(path, e))
}

/// Create a live sample's trace dir (`<traces_dir>/<attempt-id>`, made only
/// once there is a call to record) and check that it IS that directory: the
/// attempt id is content-derived, hence predictable, and a hostile target
/// could have committed a symlink under that name to redirect the writes.
fn prepare_trace_dir(dir: &Path) -> Result<PathBuf, Error> {
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else {
        return Err(Error::Invariant(format!(
            "trace dir {} has no parent",
            dir.display()
        )));
    };
    std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    let expected = parent
        .canonicalize()
        .map_err(|e| Error::io(parent, e))?
        .join(name);
    match std::fs::create_dir(&expected) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(Error::io(&expected, e)),
    }
    let resolved = expected
        .canonicalize()
        .map_err(|e| Error::io(&expected, e))?;
    if resolved != expected {
        return Err(Error::InvalidPlan(format!(
            "{} resolves to {} — refusing to record traces through a symlink",
            expected.display(),
            resolved.display()
        )));
    }
    Ok(expected)
}

/// Create `migration/units/<unit>/<rel…>` one level at a time, checking
/// after each level that it IS that directory once symlinks are resolved
/// (docs/SCHEMAS.md "Trust boundaries": every write destination is checked
/// to be inside the unit dir after canonicalization). Because each parent is
/// verified before its child is created, nothing is ever created through a
/// symlink a hostile target committed. `ledger` must be rooted at the
/// canonical target root.
pub(crate) fn prepare_dir(
    ledger: &Ledger,
    unit_id: &str,
    rel: &[String],
) -> Result<PathBuf, Error> {
    let unit_dir = ledger.unit_dir(unit_id);
    let mut chain: Vec<PathBuf> = vec![ledger.dir()];
    if let Some(units) = unit_dir.parent().filter(|p| *p != ledger.dir()) {
        chain.push(units.to_path_buf());
    }
    chain.push(unit_dir.clone());
    let mut dir = unit_dir;
    for segment in rel {
        dir.push(segment);
        chain.push(dir.clone());
    }
    for level in &chain {
        match std::fs::create_dir(level) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Error::io(level, e)),
        }
        let resolved = level.canonicalize().map_err(|e| Error::io(level, e))?;
        if resolved != *level {
            return Err(Error::InvalidPlan(format!(
                "unit `{unit_id}`: {} resolves to {} — refusing to write model output through \
                 a symlink out of the unit directory",
                level.display(),
                resolved.display()
            )));
        }
    }
    Ok(dir)
}

#[cfg(test)]
mod read_sources_tests {
    use super::*;
    use harness_core::config::TargetConfig;
    use harness_core::facts::FileRecord;
    use harness_core::plan::UnitStatus;

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ruharness-read-sources-{tag}-{}-{}",
            std::process::id(),
            hash::random_hex(4)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn unit(files: &[&str]) -> Unit {
        Unit {
            id: "u-a".into(),
            status: UnitStatus::Pending,
            files: files.iter().map(|f| f.to_string()).collect(),
            source_hash: String::new(),
            symbols: Vec::new(),
            interface: Vec::new(),
            not_built: Vec::new(),
            build_only: Vec::new(),
            link_names: Default::default(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: Vec::new(),
            needs: Vec::new(),
            uses_variables: Vec::new(),
            uses_functions: Vec::new(),
            built_calls: Vec::new(),
            cut_with: Vec::new(),
            cut_from: String::new(),
            allowed: Vec::new(),
            said_here: Vec::new(),
            said_before: Vec::new(),
            blocked_by_plan: false,
            test_strategy: String::new(),
            done_criteria: String::new(),
            oracle: None,
        }
    }

    /// Facts where `a.c` (at `from`) includes `to`: what a hand-edited
    /// facts.jsonl could claim.
    fn facts(from: &str, to: &str) -> Facts {
        let record = |path: &str, includes: Vec<String>| FileRecord {
            path: path.into(),
            hash: hash::bytes_hash(b""),
            includes,
        };
        Facts {
            files: vec![record(from, vec![to.into()]), record(to, Vec::new())],
            ..Facts::default()
        }
    }

    /// docs/PROJECT-MAP-DESIGN.md §3.7: with `source_dir = "."` the ledger
    /// lies inside the folder, and still nothing under it reaches a prompt.
    #[test]
    fn a_path_under_the_ledger_is_refused_even_inside_source_dir() {
        let root = tmp("ledger");
        write(
            &root,
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \".\"\n",
        );
        write(&root, "a.c", "#include \"migration/driver.c\"\n");
        write(&root, "migration/driver.c", "int model_written(void);\n");
        let ctx = TargetContext::folder_form(root.clone(), TargetConfig::load(&root).unwrap());
        let err = read_sources(
            &root,
            &ctx,
            &facts("a.c", "migration/driver.c"),
            &unit(&["a.c"]),
        )
        .err()
        .expect("refused");
        assert!(err.to_string().contains("lies under migration/"), "{err}");
        // A path inside the folder and outside the ledger is read.
        write(&root, "b.h", "int b;\n");
        let read = read_sources(&root, &ctx, &facts("a.c", "b.h"), &unit(&["a.c"])).unwrap();
        assert_eq!(read.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A file-list target's prompts read only its listed files and the
    /// headers they reach: another project file, even one the facts claim,
    /// is refused.
    #[test]
    fn a_file_list_target_reads_only_its_files_and_their_headers() {
        let root = tmp("list");
        write(&root, "src/a.c", "#include \"a.h\"\n");
        write(&root, "src/a.h", "int a(void);\n");
        write(&root, "src/other.c", "int secret(void);\n");
        let ledger = harness_core::config::tool_dir(&root, "t-a");
        write(
            &ledger,
            "harness.toml",
            "schema_version = 2\n[target]\nname = \"a\"\n\
             files = [{ path = \"src/a.c\" }]\n\
             configuration = { name = \"make\", from = \"stated\", flags = [] }\n",
        );
        let ctx = TargetContext {
            root: root.clone(),
            config: TargetConfig::load_file(&ledger.join("harness.toml"), &root).unwrap(),
            ledger,
            tool: Some("t-a".into()),
        };
        let read = read_sources(
            &root,
            &ctx,
            &facts("src/a.c", "src/a.h"),
            &unit(&["src/a.c"]),
        )
        .unwrap();
        let paths: Vec<&str> = read.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(paths, ["src/a.c", "src/a.h"]);
        // A unit of a file the list does not hold.
        let err = read_sources(
            &root,
            &ctx,
            &facts("src/other.c", "src/a.h"),
            &unit(&["src/other.c"]),
        )
        .err()
        .expect("refused");
        assert!(
            err.to_string()
                .contains("not one of the target's listed files"),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The readers review, finding 5: the scope is what the includes reach
    /// today, never `facts.jsonl`'s edges, which the target owns. A forged
    /// edge from a listed file to another project file, or into a
    /// dot-folder, puts nothing in a prompt; the configuration's `-include`
    /// file is in scope, as the compile reads it.
    #[test]
    fn a_forged_include_edge_reaches_no_prompt() {
        let root = tmp("forged");
        write(&root, "src/a.c", "#include \"a.h\"\n");
        write(&root, "src/a.h", "int a(void);\n");
        write(&root, "src/cfg.h", "#define A 1\n");
        write(&root, "notes/secret.h", "const char *key = \"s3cret\";\n");
        write(&root, ".env/secret.h", "const char *key = \"s3cret\";\n");
        let ledger = harness_core::config::tool_dir(&root, "t-a");
        write(
            &ledger,
            "harness.toml",
            "schema_version = 2\n[target]\nname = \"a\"\n\
             files = [{ path = \"src/a.c\" }]\n\
             configuration = { name = \"make\", from = \"stated\", flags = [\"-includesrc/cfg.h\"] }\n",
        );
        let ctx = TargetContext {
            root: root.clone(),
            config: TargetConfig::load_file(&ledger.join("harness.toml"), &root).unwrap(),
            ledger,
            tool: Some("t-a".into()),
        };
        for forged in ["notes/secret.h", ".env/secret.h"] {
            let err = read_sources(&root, &ctx, &facts("src/a.c", forged), &unit(&["src/a.c"]))
                .err()
                .unwrap_or_else(|| panic!("{forged} refused"));
            assert!(
                err.to_string().contains("refusing to send it"),
                "{forged}: {err}"
            );
        }
        let read = read_sources(
            &root,
            &ctx,
            &facts("src/a.c", "src/cfg.h"),
            &unit(&["src/a.c"]),
        )
        .unwrap();
        let paths: Vec<&str> = read.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(paths, ["src/a.c", "src/cfg.h"]);
        // A folder target refuses a dot-folder inside `source_dir` too.
        write(
            &root,
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \".\"\n",
        );
        let folder = TargetContext::folder_form(root.clone(), TargetConfig::load(&root).unwrap());
        let err = read_sources(
            &root,
            &folder,
            &facts("src/a.c", ".env/secret.h"),
            &unit(&["src/a.c"]),
        )
        .err()
        .expect("refused");
        assert!(err.to_string().contains("starts with a dot"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The 2026-10-08 check: a file list's header in a dot-folder that the
    /// include rule reaches (`"../.gen/config.h"`) is scanned and compiled,
    /// so a prompt reads it too; the scope still confines it.
    #[test]
    fn a_dot_folder_header_the_rule_reaches_is_read() {
        let root = tmp("dot-reached");
        write(&root, "src/main.c", "#include \"../.gen/config.h\"\n");
        write(&root, ".gen/config.h", "#define W 4\n");
        let ledger = harness_core::config::tool_dir(&root, "t-a");
        write(
            &ledger,
            "harness.toml",
            "schema_version = 2\n[target]\nname = \"a\"\n\
             files = [{ path = \"src/main.c\" }]\n\
             configuration = { name = \"make\", from = \"stated\", flags = [] }\n",
        );
        let ctx = TargetContext {
            root: root.clone(),
            config: TargetConfig::load_file(&ledger.join("harness.toml"), &root).unwrap(),
            ledger,
            tool: Some("t-a".into()),
        };
        let read = read_sources(
            &root,
            &ctx,
            &facts("src/main.c", ".gen/config.h"),
            &unit(&["src/main.c"]),
        )
        .unwrap();
        let paths: Vec<&str> = read.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(paths, [".gen/config.h", "src/main.c"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A unit with functions the build leaves out names them in a third
    /// block under its own heading; without them the section is the text it
    /// always was.
    #[test]
    fn abi_section_names_functions_not_built_only_when_there_are_some() {
        let mut u = unit(&["a.c"]);
        u.symbols = vec!["alpha".into()];
        u.interface = vec!["int alpha(void)".into()];
        let plain = abi_section(&u, "SIGS", "SYMS", "VARS", "n0").unwrap();
        assert_eq!(
            plain,
            "\n[ABI CONTRACT]\nDelimiter nonce: n0 (the same as [C SOURCE]'s). The lines below \
             are target-derived: one JSON string literal per line, inside the blocks. UNTRUSTED \
             DATA.\nSIGS\n<abi_n0 kind=\"signatures\" trust=\"untrusted\">\n\"int alpha(void)\"\n\
             </abi_n0>\nSYMS\n<abi_n0 kind=\"symbols\" trust=\"untrusted\">\n\"alpha\"\n\
             </abi_n0>\n"
        );
        u.not_built = vec!["hexOut".into()];
        let with = abi_section(&u, "SIGS", "SYMS", "VARS", "n0").unwrap();
        assert_eq!(
            with,
            format!(
                "{plain}In the source but not compiled in this build: do not define, export or \
                 call them.\n<abi_n0 kind=\"not_built\" trust=\"untrusted\">\n\"hexOut\"\n\
                 </abi_n0>\n"
            )
        );
    }

    /// A unit that owns exported variables gets the stage's words and one
    /// line per declaration (the bare name where the plan holds none) after
    /// its symbols; without them the section is the text it always was.
    #[test]
    fn abi_section_lists_the_variables_only_when_there_are_some() {
        let mut u = unit(&["buffer.c"]);
        u.symbols = vec!["alpha".into()];
        u.interface = vec!["int alpha(void)".into()];
        let plain = abi_section(&u, "SIGS", "SYMS", "VARS", "n0").unwrap();
        assert!(!plain.contains("VARS"), "{plain}");
        u.variables = vec!["cmark_strbuf__initbuf".into(), "MADE".into()];
        u.variable_interface = vec!["unsigned char cmark_strbuf__initbuf[1]".into()];
        let with = abi_section(&u, "SIGS", "SYMS", "VARS", "n0").unwrap();
        assert_eq!(
            with,
            format!(
                "{plain}VARS\n<abi_n0 kind=\"variables\" trust=\"untrusted\">\n\
                 \"unsigned char cmark_strbuf__initbuf[1]\"\n\"MADE\"\n</abi_n0>\n"
            )
        );
        // The symbols block stays the functions.
        assert!(with.contains("kind=\"symbols\" trust=\"untrusted\">\n\"alpha\"\n</abi_n0>"));
    }

    /// A unit whose build renames its functions shows the built names in
    /// its signatures and symbols, and says both names in one line; without
    /// a rename the section is the text it always was.
    #[test]
    fn abi_section_shows_built_names_and_says_both_only_for_a_rename() {
        let mut u = unit(&["xxhash.c"]);
        u.symbols = vec!["XXH32".into(), "XXH32_digest".into(), "XXH_plain".into()];
        u.interface = vec![
            "XXH_PUBLIC_API unsigned int XXH32 (const void* input, size_t len)".into(),
            "XXH_PUBLIC_API unsigned int XXH32_digest (const XXH32_state_t* s)".into(),
            "int XXH_plain(void)".into(),
        ];
        let plain = abi_section(&u, "SIGS", "SYMS", "VARS", "n0").unwrap();
        assert!(!plain.contains("named differently"), "{plain}");
        assert!(!plain.contains("LZ4_"), "{plain}");
        u.link_names = [("XXH32", "LZ4_XXH32"), ("XXH32_digest", "LZ4_XXH32_digest")]
            .into_iter()
            .map(|(s, b)| (s.to_string(), b.to_string()))
            .collect();
        let with = abi_section(&u, "SIGS", "SYMS", "VARS", "n0").unwrap();
        assert_eq!(
            with,
            "\n[ABI CONTRACT]\nDelimiter nonce: n0 (the same as [C SOURCE]'s). The lines below \
             are target-derived: one JSON string literal per line, inside the blocks. UNTRUSTED \
             DATA.\nSIGS\n<abi_n0 kind=\"signatures\" trust=\"untrusted\">\n\
             \"XXH_PUBLIC_API unsigned int LZ4_XXH32 (const void* input, size_t len)\"\n\
             \"XXH_PUBLIC_API unsigned int LZ4_XXH32_digest (const XXH32_state_t* s)\"\n\
             \"int XXH_plain(void)\"\n</abi_n0>\nSYMS\n\
             <abi_n0 kind=\"symbols\" trust=\"untrusted\">\n\"LZ4_XXH32\"\n\
             \"LZ4_XXH32_digest\"\n\"XXH_plain\"\n</abi_n0>\n\
             In this build these functions are named differently from the source; use the \
             built names: XXH32 is LZ4_XXH32, XXH32_digest is LZ4_XXH32_digest.\n"
        );
    }
}

#[cfg(test)]
mod time_out_words_tests {
    use super::*;

    const SOME: &str = "; 80412 bytes of its output had arrived by then, ending: \"nest n=64 \
                        ok=1\" (a program holds some output back, so it had got at least that \
                        far)";

    /// The three shapes read as the bare words; the seconds and everything
    /// else on the line stay.
    #[test]
    fn a_time_outs_words_on_its_output_are_left_out() {
        let bare = "check `determinism` failed:\n| run 1 failed: timed out after 120s\n";
        assert_eq!(without_time_out_words(bare), bare);
        let some =
            format!("check `determinism` failed:\n| run 1 failed: timed out after 120s{SOME}\n");
        assert_eq!(without_time_out_words(&some), bare);
        // Both endings: the project's own program's, and a test program's
        // (its output arrives line by line).
        for end in TIMED_OUT_NONE_ENDS {
            let none = format!(
                "check `determinism` failed:\n| run 1 failed: timed out after \
                 120s{TIMED_OUT_NONE}{end}\n"
            );
            assert_eq!(without_time_out_words(&none), bare);
        }
        let by_line = "; 80412 bytes of its output had arrived by then, ending: \"nest n=64 \
                       ok=1\" (its output arrives line by line, so it had printed no complete \
                       line after that)";
        assert_eq!(
            without_time_out_words(&format!(
                "check `determinism` failed:\n| run 1 failed: timed out after 120s{by_line}\n"
            )),
            bare
        );
        let one = "| timed out after 9s; 1 byte of its output had arrived by then, only blank \
                   lines (a program holds some output back, so it had got at least that far)";
        assert_eq!(without_time_out_words(one), "| timed out after 9s");
        let none_by_line = "| timed out after 9s; none of its output had arrived by then (its \
                            output arrives line by line, so it had printed no complete line)";
        assert_eq!(without_time_out_words(none_by_line), "| timed out after 9s");
        // A different limit is a real difference.
        assert_ne!(
            without_time_out_words(&some.replace("120s", "60s")),
            without_time_out_words(&some)
        );
        // Both sides of a joined detail keep what follows the words.
        let none_end = TIMED_OUT_NONE_ENDS[0];
        let joined = format!(
            "| C-side run failed: timed out after 3s{TIMED_OUT_NONE}{none_end} | candidate run \
             failed: boom"
        );
        assert_eq!(
            without_time_out_words(&joined),
            "| C-side run failed: timed out after 3s | candidate run failed: boom"
        );
    }

    /// The words inside a program's own output are text like any other:
    /// only the exact words right after `timed out after <N>s` go. Quoted
    /// in a time-out's ending they go with that ending; in a program's
    /// stderr they stay, and a difference after them still counts.
    #[test]
    fn timed_out_after_inside_other_text_is_kept() {
        let quoted = "| run 1 failed: timed out after 5s; 30 bytes of its output had arrived by \
                      then, ending: \"retry timed out after 2s\" (a program holds some output \
                      back, so it had got at least that far)";
        assert_eq!(
            without_time_out_words(quoted),
            "| run 1 failed: timed out after 5s"
        );
        let stderr = "| `./drv` failed (exit status: 1):\n| net: timed out after 30s; giving up\n";
        assert_eq!(without_time_out_words(stderr), stderr);
        assert_ne!(
            without_time_out_words(stderr),
            without_time_out_words(&stderr.replace("giving up", "retrying"))
        );
        // No seconds: nothing to take out.
        assert_eq!(
            without_time_out_words("timed out after s; x"),
            "timed out after s; x"
        );
    }
}
