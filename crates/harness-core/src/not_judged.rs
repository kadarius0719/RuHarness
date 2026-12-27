//! Tries at a piece's Rust whose answer the judge could say nothing of
//! ([`crate::Error::NotJudged`]): the checks with the memory checker on
//! failed for a reason that is not the Rust's ([`crate::memory_checker`]), or
//! a run of the C itself did not end ([`crate::did_not_end::not_judged`]).
//!
//! Such an answer was paid for and is kept: the turn is not counted, no
//! repair is asked, and the next `harness migrate` of the piece judges it
//! again. `attempts/<id>/not-judged.json` says so, until the answer is
//! judged: then the file moves to the try's `withdrawn/` ([`settle`]), where
//! no reader looks for it.
//!
//! A harness before 2026-12-22 counted the turn as failed and wrote a repair
//! question for the Rust, though the record it kept said the C alone already
//! differed ([`blames_the_rust_wrongly`]). [`withdraw`] takes such a
//! question back: it moves beside the try, and the file says why. A result
//! made since then says so ([`Verdict::c_asked_first`]), and its question is
//! never taken back.
//!
//! A re-check of Rust that is in use can end the same way. Its last verdict
//! stands, since nothing was proved against that Rust, but the piece is not
//! current: `oracle-not-judged.json`, beside that verdict, says so
//! ([`Recheck`]) until the next verdict on the piece is stored
//! ([`store_verdict`]).

use crate::attempts::{self, AttemptRecord, Turn};
use crate::deps::Dependency;
use crate::error::Error;
use crate::ledger::Ledger;
use crate::verdict::{
    Verdict, BUILD_DEPENDENT_LEAD_IN, C_PRINTS_OTHERWISE_CHECKED, SANITIZERS_RUST_CHECK,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file, beside the try's `attempt.json`.
pub const NOT_JUDGED_FILE: &str = "not-judged.json";
/// The folder beside it a question taken back is moved to, and the file
/// itself once the answer is judged.
pub const WITHDRAWN_DIR: &str = "withdrawn";
/// Most bytes of the file read back.
const MAX_BYTES: u64 = 1024 * 1024;

/// What `not-judged.json` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotJudged {
    /// Why the last answer judged got no verdict, in the words that were
    /// said.
    pub why: String,
    /// The answer that waits for a verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    /// The questions taken back (`withdrawn/<key>.request.json`), each with
    /// the turn that had been counted as failed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub withdrawn: Vec<Withdrawn>,
    /// When it was written, in the order of the piece's tries
    /// ([`AttemptRecord::step`]); absent when an earlier harness wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    /// A measure of the test program passed since a run of the C was cut off
    /// while this answer was judged: it ended with the C of every piece.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ended_with_c_alone: bool,
}

/// An answer that was paid for, by what it answers and what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// The key of the question it answers.
    pub request: String,
    /// The hash of its text, as a turn records it.
    pub response_hash: String,
}

/// A question for a repair that was taken back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Withdrawn {
    /// Its key.
    pub request: String,
    /// The turn it was asked after, as the try's record had it.
    pub turn: Turn,
}

impl NotJudged {
    /// The file of the try recorded in `dir`; `None` when there is none, or
    /// none that can be read.
    pub fn of(dir: &Path) -> Option<NotJudged> {
        let bytes = crate::ledger::read_regular(&dir.join(NOT_JUDGED_FILE), MAX_BYTES).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Why it got no verdict, in the words that were said, and that the measure
    /// they name was made since and passed, when it was.
    pub fn words(self) -> String {
        const SAID: &str = " The judge said: ";
        const MEASURED: &str = " That measure was made since, and it passed.";
        match self.why.split_once(SAID) {
            _ if !self.ended_with_c_alone => self.why,
            Some((why, said)) => format!("{why}{MEASURED}{SAID}{said}"),
            None => self.why + MEASURED,
        }
    }

    fn store(&self, dir: &Path) -> Result<(), Error> {
        self.store_in(&dir.join(NOT_JUDGED_FILE))
    }

    fn store_in(&self, path: &Path) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize {NOT_JUDGED_FILE}: {e}")))?;
        text.push('\n');
        crate::ledger::write_atomic(path, text.as_bytes())
    }
}

/// What kept the judge from saying anything of a piece's Rust that is kept,
/// as its words say it: what a run that stops after three such pieces names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptFor {
    /// With the memory checker on, its test program does something else before
    /// that Rust is part of it.
    TheMemoryChecker,
    /// A run of the C did not end ([`crate::did_not_end`]).
    TheC,
    /// A run of that Rust did not end, for the first time, where the C did
    /// ([`crate::rust_varied`]).
    TheRust,
}

impl KeptFor {
    /// By the words that were said, a note's ([`NotJudged::why`]) or a
    /// refusal's.
    pub fn of(why: &str) -> KeptFor {
        if crate::did_not_end::says_so(why) {
            KeptFor::TheC
        } else if crate::rust_varied::says_cut_off_once(why) {
            KeptFor::TheRust
        } else {
            KeptFor::TheMemoryChecker
        }
    }

    /// The pieces of `kept` that are kept for this, as a line names them.
    pub fn named(self, kept: &[(String, KeptFor)]) -> Option<String> {
        let these: Vec<String> = (kept.iter())
            .filter(|(_, why)| *why == self)
            .map(|(id, _)| id.clone())
            .collect();
        (!these.is_empty()).then(|| crate::plan_run::named(&these))
    }
}

/// What a run that stops after `kept`, the pieces in a row whose Rust is kept,
/// says of those whose runs did not end, of the C or of the Rust: which, that
/// this machine or the time limit is the cause, and nothing of a memory
/// checker. `None` when each of them ended.
pub fn too_slow_words(kept: &[(String, KeptFor)]) -> Option<String> {
    const NOT_ENDED: &str = "did not end in time or could not be started";
    let of_the_c = KeptFor::TheC.named(kept).map(|these| {
        format!("runs with the C itself {NOT_ENDED} while the Rust of {these} was judged")
    });
    let of_the_rust = KeptFor::TheRust.named(kept).map(|these| {
        format!("runs with the Rust of {these} {NOT_ENDED}, for the first time, where the C ended")
    });
    let seen: Vec<String> = [of_the_c, of_the_rust].into_iter().flatten().collect();
    (!seen.is_empty()).then(|| {
        format!(
            "{}, so this machine is too busy or too slow for them, or the time one run may take \
             is too short (`timeout_secs` under `[oracle]` in harness.toml)",
            seen.join(", and ")
        )
    })
}

/// Keep the answer of the try recorded in `dir`: its last answer, `answer`,
/// got no verdict, for `why`.
pub fn keep(dir: &Path, why: &str, answer: Answer) -> Result<(), Error> {
    NotJudged {
        why: why.to_string(),
        answer: Some(answer),
        step: next_step(dir),
        ..NotJudged::of(dir).unwrap_or_default()
    }
    .store(dir)
}

/// The number the note of the try recorded in `dir`
/// (`units/<unit>/attempts/<id>/`) gets when it is written now.
fn next_step(dir: &Path) -> Option<u32> {
    let unit_dir = dir.parent()?.parent()?;
    Some(attempts::next_step(unit_dir))
}

/// The tries of `unit` in progress whose last answer got no verdict, with
/// their folders: its answers are used again before any is asked for.
pub fn kept(ledger: &Ledger, unit: &str) -> Result<Vec<(AttemptRecord, NotJudged)>, Error> {
    Ok(attempts::load_unit_attempts(ledger, unit)?
        .into_iter()
        .filter(|r| r.outcome == "in-progress")
        .filter_map(|r| {
            let found = NotJudged::of(&attempts::attempt_dir(ledger, unit, &r.id))?;
            Some((r, found))
        })
        .collect())
}

/// The answer `answer` of the try recorded in `dir` is judged, green or red:
/// what was kept of it moves to the try's [`WITHDRAWN_DIR`], and so it does
/// in every other try of `unit` that waited with the same answer (one made
/// for a test program that was changed since). A note of the try's own about
/// a later answer stays until that one is judged or the try is `finished`.
/// Nothing is deleted.
pub fn settle(
    ledger: &Ledger,
    unit: &str,
    dir: &Path,
    answer: &Answer,
    finished: bool,
) -> Result<(), Error> {
    if finished || NotJudged::of(dir).is_some_and(|n| n.answer.is_none()) {
        put_away(dir)?;
    }
    for (record, note) in kept(ledger, unit)? {
        if note.answer.as_ref() == Some(answer) {
            put_away(&attempts::attempt_dir(ledger, unit, &record.id))?;
        }
    }
    Ok(())
}

/// The answer `answer` of the try recorded in `dir`, nobody's to judge any
/// more: the try `by` took it over and judged it, or finished before it came
/// to it. What was kept of it moves to the try's [`WITHDRAWN_DIR`]; where
/// nothing was (its run was cut short while it judged), a note is written
/// there, so that no command takes it over again.
pub fn taken_over(dir: &Path, answer: &Answer, by: &str) -> Result<(), Error> {
    let kept = NotJudged::of(dir).and_then(|n| n.answer);
    match kept.as_ref() {
        Some(kept) if kept == answer => return put_away(dir),
        _ if put_away_answers(dir).contains(answer) => return Ok(()),
        // The note in `dir` is of another answer, and stays there.
        _ => {}
    }
    let note = NotJudged {
        why: format!("try {by} took this answer over"),
        answer: Some(answer.clone()),
        ..NotJudged::default()
    };
    note.store_in(&free_name(dir, NOT_JUDGED_FILE)?)
}

/// The answers the try recorded in `dir` kept once and keeps no longer: the
/// notes [`settle`] moved to its [`WITHDRAWN_DIR`], and those of the answers
/// another try took over ([`taken_over`]).
pub fn put_away_answers(dir: &Path) -> Vec<Answer> {
    let name = NOT_JUDGED_FILE.trim_end_matches(".json");
    (std::fs::read_dir(dir.join(WITHDRAWN_DIR)).into_iter())
        .flat_map(|entries| entries.flatten().take(1024))
        .filter(|e| {
            let file = e.file_name();
            file.to_str()
                .is_some_and(|f| f.starts_with(name) && f.ends_with(".json"))
        })
        .filter_map(|e| {
            let bytes = crate::ledger::read_regular(&e.path(), MAX_BYTES).ok()?;
            serde_json::from_slice::<NotJudged>(&bytes).ok()?.answer
        })
        .collect()
}

/// The file beside a piece's `oracle-latest.json`: its newest check, one of
/// the Rust in use, ended with no verdict.
pub const RECHECK_FILE: &str = "oracle-not-judged.json";

/// What [`RECHECK_FILE`] holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recheck {
    /// The piece.
    pub unit: String,
    /// When it was checked (UTC).
    pub when: String,
    /// The switches its builds with the memory checker were given, as a
    /// verdict records them; absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switches: Option<String>,
    /// The other pieces whose Rust was found to have a part in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<String>,
    /// What was seen and what to do, in the words that were said.
    pub why: String,
    /// The hash of the verdict that stands, the last one made: once another
    /// is there, by whatever harness, this says nothing any more. Empty when
    /// there was none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub verdict: String,
    /// It ended so because runs of the C were cut off: of what, and what is
    /// known since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_off: Option<CutOff>,
}

/// The check of a piece in which runs of the C were cut off
/// ([`crate::did_not_end`]): the files it was made on, so that the next one
/// knows it for the second in a row, and what is known of them since.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutOff {
    /// The digest of the piece's C.
    pub unit_source: String,
    /// The digest of the test program's text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub driver: String,
    /// The pieces it was linked with; their order says nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<Dependency>,
    /// It was the whole program that was cut off, not a test program.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_program: bool,
    /// How long a run was given, in seconds. Absent when an earlier harness
    /// wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_secs: Option<u64>,
    /// The check before this one ended so too, on the same files, and its runs
    /// were given no less time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
    /// A measure of the test program passed since the first of them: it ended
    /// with the C of every piece.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ended_with_c_alone: bool,
    /// What was seen is on the list of what was found to vary
    /// ([`crate::found_to_vary`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_the_list: bool,
}

impl CutOff {
    /// That of `verdict`, when it is none for that reason
    /// ([`Verdict::only_cut_off`]).
    pub fn of(verdict: &Verdict) -> Option<CutOff> {
        let check = verdict.only_cut_off()?;
        let inputs = &verdict.inputs;
        Some(CutOff {
            unit_source: inputs.unit_source.clone(),
            driver: inputs.driver.clone(),
            dependencies: inputs.dependencies.clone(),
            whole_program: crate::did_not_end::of_the_whole_program(check),
            limit_secs: None,
            again: false,
            ended_with_c_alone: false,
            on_the_list: false,
        })
    }

    /// The pieces whose Rust was linked there.
    fn in_rust(&self) -> Vec<String> {
        crate::did_not_end::in_rust(&self.dependencies)
    }

    /// The Rust of another piece is what did not end, as far as is known: the
    /// test program ended with the C of every piece.
    fn suspects(&self) -> Option<String> {
        let rust = self.in_rust();
        (self.ended_with_c_alone && !self.whole_program && !rust.is_empty())
            .then(|| crate::plan_run::named(&rust))
    }

    /// This, whose runs were given `limit_secs`, with what `before` it is known
    /// when that was of the same files. It is the second time in a row only
    /// when a run was given no more time than the first time: a person who
    /// raised the limit, as was said to, is told the first time again.
    fn after(self, before: Option<CutOff>, limit_secs: u64) -> CutOff {
        let now = CutOff {
            limit_secs: Some(limit_secs),
            ..self
        };
        let same = |b: &CutOff| {
            b.unit_source == now.unit_source
                && b.driver == now.driver
                && b.whole_program == now.whole_program
                && crate::found_to_vary::same_pieces(&b.dependencies, &now.dependencies)
        };
        // All of it C, and a measure of just that passed in between: not the
        // second in a row.
        let of_c = now.in_rust().is_empty() && !now.whole_program;
        match before.filter(|b| same(b) && !(of_c && b.ended_with_c_alone)) {
            Some(before) => CutOff {
                again: crate::found_to_vary::counts_under(before.limit_secs, limit_secs),
                ended_with_c_alone: before.ended_with_c_alone,
                ..now
            },
            None => now,
        }
    }
}

/// The refusal to call `verdict` one ([`crate::did_not_end::no_verdict`]).
/// Once a measure of its test program passed since an answer that is kept
/// ended so, the Rust linked here is the suspect, and that is said.
pub fn no_verdict(ledger: &Ledger, tool: Option<&str>, verdict: &Verdict) -> Option<Error> {
    let none = crate::did_not_end::no_verdict(tool, verdict)?;
    let now = CutOff::of(verdict)?;
    let ended_since =
        kept(ledger, &verdict.unit)
            .unwrap_or_default()
            .iter()
            .any(|(record, note)| {
                note.ended_with_c_alone
                    && record.unit_source == now.unit_source
                    && record.driver == now.driver
            });
    let now = CutOff {
        ended_with_c_alone: ended_since,
        ..now
    };
    let (Some(_), Error::NotJudged { words, pieces, .. }) = (now.suspects(), &none) else {
        return Some(none);
    };
    let said = words.split_once("The judge said: ").map_or("", |(_, s)| s);
    Some(Error::NotJudged {
        unit: verdict.unit.clone(),
        words: crate::did_not_end::the_linked_rust_is_the_suspect(
            tool,
            &verdict.unit,
            said,
            &now.in_rust(),
        ),
        pieces: pieces.clone(),
    })
}

/// A measure of `unit`'s test program passed, on the C and the text that
/// `inputs` name: a check of the piece's Rust, in use or kept, that ended
/// without a verdict since runs were cut off is told so. The caller holds the
/// writer lock.
pub(crate) fn ended_with_c_alone(
    ledger: &Ledger,
    unit: &str,
    inputs: &crate::driver::DriverValidationInputs,
) -> Result<(), Error> {
    for (record, note) in kept(ledger, unit)? {
        if crate::did_not_end::says_so(&note.why)
            && record.unit_source == inputs.unit_source
            && record.driver == inputs.driver
        {
            NotJudged {
                ended_with_c_alone: true,
                ..note
            }
            .store(&attempts::attempt_dir(ledger, unit, &record.id))?;
        }
    }
    let Some(mut found) = Recheck::of(ledger, unit) else {
        return Ok(());
    };
    match &mut found.cut_off {
        Some(cut_off)
            if !cut_off.ended_with_c_alone
                && cut_off.unit_source == inputs.unit_source
                && cut_off.driver == inputs.driver =>
        {
            cut_off.ended_with_c_alone = true;
            found.store(ledger)
        }
        _ => Ok(()),
    }
}

/// The hash of `unit`'s latest verdict; empty when there is none.
fn verdict_digest(ledger: &Ledger, unit: &str) -> String {
    crate::hash::file_hash(&ledger.verdict_latest_path(unit)).unwrap_or_default()
}

impl Recheck {
    /// That of `unit`, when its newest check ended so.
    pub fn of(ledger: &Ledger, unit: &str) -> Option<Recheck> {
        let path = ledger.unit_dir(unit).join(RECHECK_FILE);
        let bytes = crate::ledger::read_regular(&path, MAX_BYTES).ok()?;
        let found: Recheck = serde_json::from_slice(&bytes).ok()?;
        (found.verdict == verdict_digest(ledger, unit)).then_some(found)
    }

    /// Store it for `unit`, whose Rust is in use. The caller holds the
    /// writer lock.
    pub fn keep(
        ledger: &Ledger,
        unit: &str,
        switches: &crate::memory_checker::Switches,
        pieces: &[String],
        why: &str,
    ) -> Result<(), Error> {
        Recheck {
            unit: unit.to_string(),
            when: crate::ledger::now_utc(),
            switches: switches.entry(),
            pieces: pieces.to_vec(),
            why: why.to_string(),
            verdict: verdict_digest(ledger, unit),
            cut_off: None,
        }
        .store(ledger)
    }

    /// [`Recheck::keep`] of `verdict`, which is none since runs of the C were
    /// cut off ([`CutOff::of`]). The second time in a row on the same files,
    /// when nothing but C was linked and other runs of the same program
    /// ended, that goes on the list of what was found to vary, as a measure's
    /// second time does. Its runs were given `limit_secs` each.
    pub fn keep_cut_off(
        ledger: &Ledger,
        switches: &crate::memory_checker::Switches,
        why: &str,
        verdict: &Verdict,
        limit_secs: u64,
    ) -> Result<Recheck, Error> {
        let unit = &verdict.unit;
        let before = Recheck::of(ledger, unit).and_then(|before| before.cut_off);
        let mut cut_off = CutOff::of(verdict).map(|now| now.after(before, limit_secs));
        if let Some(now) = cut_off.as_mut().filter(|now| now.again) {
            now.on_the_list = crate::found_to_vary::add_seen_twice(ledger, verdict, limit_secs)?;
        }
        let kept = Recheck {
            unit: unit.clone(),
            when: crate::ledger::now_utc(),
            switches: switches.entry(),
            pieces: Vec::new(),
            why: why.to_string(),
            verdict: verdict_digest(ledger, unit),
            cut_off,
        };
        kept.store(ledger)?;
        Ok(kept)
    }

    fn store(&self, ledger: &Ledger) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize {RECHECK_FILE}: {e}")))?;
        text.push('\n');
        let path = ledger.unit_dir(&self.unit).join(RECHECK_FILE);
        crate::ledger::write_atomic(&path, text.as_bytes())
    }

    /// What was seen when runs of the C were cut off, beyond what one busy
    /// moment does: `None` the first time, when nothing more is known.
    pub fn more_than_a_busy_machine(&self) -> Option<String> {
        let cut_off = self.cut_off.as_ref()?;
        let ran = match cut_off.whole_program {
            true => "a run of the whole program",
            false => "a run of its test program",
        };
        if let Some(pieces) = cut_off.suspects() {
            return Some(format!(
                "{ran} with the C itself did not end, though it ended with the C of every piece \
                 when it was measured since: the Rust of {pieces}, linked here, is the suspect"
            ));
        }
        (cut_off.again).then(|| {
            format!("for the second time in a row, {ran} with the C itself did not end in time")
        })
    }

    /// That it is so, why, and the pieces with a part in it.
    pub fn words(&self) -> String {
        let part = match self.pieces.as_slice() {
            [] => String::new(),
            pieces => format!(
                ", and the Rust of {} has a part in that",
                crate::text::safe_line(&crate::memory_checker::some_of(pieces, 3))
            ),
        };
        let whole_program = self.cut_off.as_ref().is_some_and(|c| c.whole_program);
        let why = match self.cut_off.is_some() || crate::did_not_end::says_so(&self.why) {
            true => self.more_than_a_busy_machine().unwrap_or_else(|| {
                format!(
                    "a run of {} with the C itself did not end, which a busy machine does too",
                    if whole_program {
                        "the whole program"
                    } else {
                        "its test program"
                    }
                )
            }),
            false => "with the memory checker on, its test program already does something else \
                      there before its Rust is linked"
                .to_string(),
        };
        format!(
            "{} ({}): {why}{part}",
            crate::status::NOT_JUDGED_WORDS,
            crate::text::safe_line(&self.when)
        )
    }

    /// What to do about it.
    pub fn to_do(&self, tool: Option<&str>) -> String {
        let verify = |id: &str| {
            let id = crate::text::safe_line(id);
            crate::runtime_view::command_line(&format!("verify {id}"), tool)
        };
        if let Some(cut_off) = &self.cut_off {
            return self.to_do_when_cut_off(cut_off, tool);
        }
        let again = format!(
            "`{}` judges it again and says what stands in the way",
            verify(&self.unit)
        );
        match self.pieces.as_slice() {
            [] => again,
            [one] => format!(
                "look at the Rust of that piece first (`{}`); then {again}",
                verify(one)
            ),
            _ => format!("look at the Rust of those pieces first; then {again}"),
        }
    }
}

impl Recheck {
    /// [`Recheck::to_do`] when runs of the C were cut off.
    fn to_do_when_cut_off(&self, cut_off: &CutOff, tool: Option<&str>) -> String {
        let unit = crate::text::safe_line(&self.unit);
        let command = |c: String| crate::runtime_view::command_line(&c, tool);
        let again = format!("`{}` judges it again", command(format!("verify {unit}")));
        let measure = command(format!("gen-driver {unit} --measure-again"));
        const CALM: &str = "best when the machine has little else to do";
        const MORE_TIME: &str =
            "give a run more time (`timeout_secs` under `[oracle]` in harness.toml)";
        if cut_off.whole_program {
            return match cut_off.again {
                true => format!("{MORE_TIME}; then {again}"),
                false => format!("{again}, {CALM}; if it happens again, {MORE_TIME}"),
            };
        }
        if cut_off.on_the_list {
            return format!(
                "its test program is what must be mended first, since that is on record now: \
                 `{}` asks for it; or, if it only needs longer, {MORE_TIME}, and then {again}",
                command(format!("gen-driver {unit} --promote"))
            );
        }
        if let Some(pieces) = cut_off.suspects() {
            let first = cut_off.in_rust();
            let look = match first.as_slice() {
                [one] => format!(
                    " (`{}`)",
                    command(format!("verify {}", crate::text::safe_line(one)))
                ),
                _ => String::new(),
            };
            return format!("look at the Rust of {pieces} first{look}; then {again}");
        }
        let suspect = match cut_off.in_rust().as_slice() {
            [] => String::new(),
            rust => format!(
                "; if it passes, the Rust of {}, linked here, is the suspect",
                crate::plan_run::named(rust)
            ),
        };
        match cut_off.again {
            true => format!(
                "`{measure}` measures its test program with the C of every piece, and asks no \
                 model{suspect}; then {again}"
            ),
            false => format!(
                "{again}, {CALM}; if it happens again, `{measure}` settles whether it is its \
                 test program, with the C of every piece and no model{suspect}"
            ),
        }
    }
}

/// Store `verdict` as the latest of `unit`: whatever was kept of a check
/// that ended without one is of an earlier check now, and moves to the
/// piece's [`WITHDRAWN_DIR`]. The one way a command stores a piece's latest
/// verdict. The caller holds the writer lock.
pub fn store_verdict(ledger: &Ledger, unit: &str, verdict: &Verdict) -> Result<(), Error> {
    let path = ledger.verdict_latest_path(unit);
    verdict.store(&path)?;
    // The verdict stands whether or not this computer's list can be changed:
    // one made elsewhere is then only checked once more.
    let _ = crate::adopt::made_here(ledger.root(), &path);
    move_away(&ledger.unit_dir(unit).join(RECHECK_FILE))
}

fn put_away(dir: &Path) -> Result<(), Error> {
    move_away(&dir.join(NOT_JUDGED_FILE))
}

/// Move the file `from`, when there is one, to the first free name in the
/// `withdrawn/` beside it: `not-judged.json`, `not-judged-2.json`, …
pub(crate) fn move_away(from: &Path) -> Result<(), Error> {
    let (Some(dir), Some(name)) = (from.parent(), from.file_name().and_then(|n| n.to_str())) else {
        return Ok(());
    };
    if std::fs::symlink_metadata(from).is_err() {
        return Ok(());
    }
    let to = free_name(dir, name)?;
    std::fs::rename(from, &to).map_err(|e| Error::io(from, e))
}

/// The first free name for `name` in the `withdrawn/` of `dir`, which is
/// made when it is not there.
fn free_name(dir: &Path, name: &str) -> Result<PathBuf, Error> {
    let to_dir = dir.join(WITHDRAWN_DIR);
    std::fs::create_dir_all(&to_dir).map_err(|e| Error::io(&to_dir, e))?;
    let mut to = to_dir.join(name);
    let mut number = 2u32;
    while std::fs::symlink_metadata(&to).is_ok() {
        to = to_dir.join(format!("{}-{number}.json", name.trim_end_matches(".json")));
        number += 1;
    }
    Ok(to)
}

/// Whether a red verdict failed at the memory checker's checks alone, and
/// its own words say the C did too, with no Rust of this piece: the
/// `sanitizers` check is red (its run links none), or the C alone printed
/// something else with the checker on.
pub fn blames_the_rust_wrongly(verdict: &Verdict) -> bool {
    let mut failed = verdict.checks.iter().filter(|c| !c.passed).peekable();
    failed.peek().is_some()
        && verdict
            .checks
            .iter()
            .filter(|c| !c.passed)
            .all(|c| c.name == "sanitizers" || c.name == SANITIZERS_RUST_CHECK)
        && failed.any(|c| {
            !crate::verdict::says_test_varies(&c.detail)
                && (c.name == "sanitizers"
                    || c.detail.starts_with(BUILD_DEPENDENT_LEAD_IN)
                    || c.detail.contains(C_PRINTS_OTHERWISE_CHECKED))
        })
}

/// What [`withdraw`] did to one try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// The try.
    pub attempt: String,
    /// Where the question is now.
    pub to: PathBuf,
    /// What the judge had said, on one line.
    pub said: String,
    /// The try as it waited: whose C it is of, and the command that goes on
    /// with it.
    pub waited: crate::waiting::WaitingTry,
}

/// Take back every question for a repair of `unit`'s Rust that waits for an
/// answer and was asked after a failure that is not the Rust's
/// ([`blames_the_rust_wrongly`]), by a judge that did not ask the C first
/// ([`Verdict::c_asked_first`]). A question that was taken back once and is
/// asked again stays: the answer was judged again since. The question moves
/// to the try's `withdrawn/`, the turn it was asked after leaves the record
/// (it is kept in [`NOT_JUDGED_FILE`]), and the next run judges that answer
/// again. Nothing is deleted. The caller holds the writer lock.
pub fn withdraw(ledger: &Ledger, unit: &str) -> Result<Vec<Taken>, Error> {
    let mut taken = Vec::new();
    for waiting in crate::waiting::waiting_tries(ledger, unit)? {
        finish_taking_back(&waiting)?;
        let (Some(key), Some(from)) = (&waiting.request, waiting.request_path()) else {
            continue;
        };
        let record = &waiting.record;
        let Some(turn) = record.turns.last() else {
            continue;
        };
        if waiting.is_driver()
            || attempts::first_request_of(record, key)
            || !matches!(turn.result.as_str(), "oracle" | "crash-timeout")
        {
            continue;
        }
        let Ok(verdict) = Verdict::load(&waiting.dir.join("attempt-verdict.json")) else {
            continue;
        };
        let to_dir = waiting.dir.join(WITHDRAWN_DIR);
        let to = to_dir.join(format!("{key}.request.json"));
        if verdict.unit != unit
            || verdict.c_asked_first
            || !blames_the_rust_wrongly(&verdict)
            || std::fs::symlink_metadata(&to).is_ok()
        {
            continue;
        }
        let said = verdict
            .checks
            .iter()
            .filter(|c| !c.passed)
            .map(|c| format!("{}: {}", c.name, c.detail))
            .collect::<Vec<_>>()
            .join("\n");
        // The file first: a run cut short after it leaves the question
        // where it was, and the next run takes it back again.
        let mut file = NotJudged::of(&waiting.dir).unwrap_or_default();
        file.why = format!(
            "an earlier harness counted this answer as wrong and asked for a repair of the Rust, \
             though the C alone already failed or printed something else with the memory checker \
             on: {said}"
        );
        file.step = next_step(&waiting.dir);
        file.answer = Some(Answer {
            request: turn.request_key.clone(),
            response_hash: turn.response_hash.clone(),
        });
        if !file.withdrawn.iter().any(|w| w.request == *key) {
            file.withdrawn.push(Withdrawn {
                request: key.clone(),
                turn: turn.clone(),
            });
        }
        file.store(&waiting.dir)?;
        std::fs::create_dir_all(&to_dir).map_err(|e| Error::io(&to_dir, e))?;
        std::fs::rename(&from, &to).map_err(|e| Error::io(&from, e))?;
        let mut record = record.clone();
        record.turns.pop();
        record.awaiting = None;
        record.store(&waiting.dir)?;
        taken.push(Taken {
            attempt: record.id,
            to,
            said: crate::text::safe_line(&said.replace('\n', " ")),
            waited: waiting,
        });
    }
    Ok(taken)
}

/// A [`withdraw`] that was cut short once its question had moved, and before
/// the turn it was asked after left the record: that turn leaves now. Left
/// there, the next run would ask the same question again without judging the
/// answer, and a question is taken back at most once.
fn finish_taking_back(waiting: &crate::waiting::WaitingTry) -> Result<(), Error> {
    let mut record = waiting.record.clone();
    let Some(file) = NotJudged::of(&waiting.dir) else {
        return Ok(());
    };
    let there = |p: PathBuf| std::fs::symlink_metadata(p).is_ok();
    let cut_short = file.withdrawn.iter().any(|w| {
        let name = format!("{}.request.json", w.request);
        record.turns.last() == Some(&w.turn)
            && there(waiting.dir.join(WITHDRAWN_DIR).join(&name))
            && !there(waiting.traces.join(&name))
    });
    let judged_since = Verdict::load(&waiting.dir.join("attempt-verdict.json"))
        .is_ok_and(|verdict| verdict.c_asked_first);
    if cut_short && !judged_since {
        record.turns.pop();
        record.awaiting = None;
        record.store(&waiting.dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::{Check, VerdictInputs};

    fn verdict(checks: &[(&str, bool, &str)]) -> Verdict {
        Verdict::new(
            "u",
            VerdictInputs::default(),
            checks
                .iter()
                .map(|(name, passed, detail)| Check {
                    name: (*name).into(),
                    passed: *passed,
                    detail: (*detail).into(),
                })
                .collect(),
        )
    }

    /// What an answer is kept for is read from its words, each kind as the
    /// judge or the turn says it, and a run that stops after three names the
    /// machine for the C and for the Rust, never for the memory checker.
    #[test]
    fn what_an_answer_is_kept_for_is_read_from_its_words() {
        let said = "differential-driver: timed out after 9s";
        let Error::NotJudged { words, .. } = crate::did_not_end::not_judged(None, "u", said, &[])
        else {
            panic!("no verdict")
        };
        assert_eq!(KeptFor::of(&words), KeptFor::TheC);
        let rust = crate::rust_varied::while_judging("u", said);
        assert_eq!(KeptFor::of(&rust), KeptFor::TheRust);
        let checker = "with the memory checker on, its test program does something else";
        assert_eq!(KeptFor::of(checker), KeptFor::TheMemoryChecker);
        let kept = |whys: [KeptFor; 3]| -> Vec<(String, KeptFor)> {
            (["u-a", "u-b", "u-c"].map(str::to_string).into_iter())
                .zip(whys)
                .collect()
        };
        assert_eq!(too_slow_words(&kept([KeptFor::TheMemoryChecker; 3])), None);
        let words = too_slow_words(&kept([KeptFor::TheRust, KeptFor::TheC, KeptFor::TheRust]))
            .expect("said");
        assert!(
            words.contains(
                "while the Rust of u-b was judged, and runs with the Rust of u-a and u-c"
            ) && words.contains("so this machine is too busy")
                && words.matches("`timeout_secs`").count() == 1,
            "{words}"
        );
    }

    /// What is known of runs of the C that were cut off while a piece in Rust
    /// was checked again: the first time that they were, the second time in a
    /// row on the same files what settles it, and once a measure with nothing
    /// but C passed, whose Rust is the suspect.
    #[test]
    fn a_check_that_was_cut_off_says_more_the_second_time_and_after_a_measure() {
        use crate::deps::{Dependency, DependencyKind};
        let root = std::env::temp_dir().join(format!("ruharness-cut-off-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let ledger = Ledger::new(&root);
        std::fs::create_dir_all(ledger.unit_dir("u")).unwrap();
        std::fs::write(ledger.verdict_latest_path("u"), "{}").unwrap();
        let none = |check: &str, seen: &str, linked: DependencyKind| {
            let inputs = crate::verdict::VerdictInputs {
                unit_source: "c".into(),
                rust_crate: "r".into(),
                driver: "d".into(),
                dependencies: vec![Dependency {
                    unit: "u-a".into(),
                    kind: linked,
                    digest: "x".into(),
                }],
                ..Default::default()
            };
            Verdict::new("u", inputs, vec![Check::cut_off(check, seen)])
        };
        let switches = crate::memory_checker::Switches::default();
        let keep_under = |v: &Verdict, limit: u64| {
            let kept = Recheck::keep_cut_off(&ledger, &switches, "why", v, limit).unwrap();
            assert_eq!(Recheck::of(&ledger, "u").as_ref(), Some(&kept));
            kept
        };
        let keep = |v: &Verdict| keep_under(v, 9);
        let hung = "C-side run failed: timed out after 9s";
        let measured = || {
            let inputs = crate::driver::DriverValidationInputs {
                unit_source: "c".into(),
                driver: "d".into(),
                toolchain: Vec::new(),
                dependencies: Vec::new(),
            };
            ended_with_c_alone(&ledger, "u", &inputs).unwrap();
            Recheck::of(&ledger, "u").unwrap()
        };
        let measure = "`harness gen-driver u --measure-again --tool t`";
        let has = |n: &Recheck, words: &[&str], not: &[&str]| {
            let said = format!("{} ~ {}", n.words(), n.to_do(Some("t")));
            for w in words {
                assert!(said.contains(w), "no {w:?} in: {said}");
            }
            for w in not {
                assert!(!said.contains(w), "{w:?} in: {said}");
            }
        };

        let v = none("differential-driver", hung, DependencyKind::Rust);
        let first = keep(&v);
        assert_eq!(first.more_than_a_busy_machine(), None);
        has(
            &first,
            &["`harness verify u --tool t` judges it again", measure],
            &["second time"],
        );
        let second = keep(&v);
        has(
            &second,
            &[
                "for the second time in a row",
                measure,
                "the Rust of u-a, linked here, is the suspect",
            ],
            &["busy machine", "ended with the C of every piece"],
        );
        let after = measured();
        has(
            &after,
            &[
                "it ended with the C of every piece",
                "the Rust of u-a",
                "`harness verify u-a --tool t`",
            ],
            &["busy machine", "--measure-again"],
        );
        // It is remembered when it happens again; other files know nothing.
        has(
            &keep(&v),
            &["it ended with the C of every piece"],
            &["busy machine"],
        );
        let mut other = v.clone();
        other.inputs.unit_source = "c2".into();
        assert_eq!(keep(&other).more_than_a_busy_machine(), None);

        // All of it C: the measure takes the first time away; no measure in
        // between, and what varied is on the list.
        let varies = format!(
            "{}1 of 9 runs differed from the others. The first difference: most runs exited 0, one \
             run timed out (timed out after 9s)",
            crate::verdict::TEST_VARIES_LEAD_IN
        );
        let v = none("differential-driver", &varies, DependencyKind::C);
        keep(&v);
        measured();
        assert_eq!(keep(&v).more_than_a_busy_machine(), None);
        let second = keep(&v);
        assert!(second.cut_off.as_ref().is_some_and(|c| c.on_the_list));
        has(
            &second,
            &["`harness gen-driver u --promote --tool t` asks for it"],
            &["busy"],
        );
        assert_eq!(crate::found_to_vary::load(&ledger, "u").unwrap().len(), 1);

        // The limit was raised between two of them: the first time again, and
        // nothing on the list for it; the next under that limit is the second.
        let raised = keep_under(&v, 10);
        assert_eq!(raised.more_than_a_busy_machine(), None);
        assert!(!raised.cut_off.unwrap().on_the_list);
        let list = || crate::found_to_vary::load(&ledger, "u").unwrap().len();
        assert_eq!(list(), 1);
        assert!(keep_under(&v, 10).cut_off.unwrap().on_the_list);
        assert_eq!(list(), 2);

        // The whole program: no test program is named.
        let v = none("whole-program:a", hung, DependencyKind::Rust);
        for (limit, words) in [
            (9, "which a busy machine does too"),
            (10, "which a busy machine does too"),
            (10, "for the second time in a row"),
        ] {
            has(
                &keep_under(&v, limit),
                &[words, "a run of the whole program", "`timeout_secs`"],
                &["test program", "--measure-again"],
            );
        }
        std::fs::remove_dir_all(&root).ok();
    }

    /// The words the harness of 2026-12-21 left on the three parked pieces
    /// of zstd are read for what they say; a Rust that is wrong keeps its
    /// question.
    #[test]
    fn only_a_failure_the_c_shares_is_no_fault_of_the_rust() {
        let same = ("differential-driver", true, "3 bytes identical");
        let c = "the C itself prints differently with the memory checker on (stdout at line 1)";
        for red in [
            &[
                same,
                (
                    "sanitizers-rust",
                    false,
                    "the test program prints something that depends on how the C is built: linked \
                     with the C it prints differently",
                ),
            ][..],
            &[
                same,
                (
                    "sanitizers-rust",
                    false,
                    &format!("the memory checker stopped the run (ERROR: x); {c}, so part"),
                ),
            ],
            &[
                same,
                ("sanitizers", false, "sanitizer reported errors:\nx"),
                (
                    "sanitizers-rust",
                    false,
                    "the memory checker stopped the run (x)",
                ),
            ],
        ] {
            assert!(blames_the_rust_wrongly(&verdict(red)), "{red:?}");
        }
        for red in [
            &[same][..],
            &[
                same,
                ("sanitizers-rust", false, "a block was given back twice (x)"),
            ],
            &[
                ("differential-driver", false, "outputs differ"),
                ("sanitizers", false, "sanitizer reported errors:\nx"),
            ],
            &[(
                "sanitizers",
                false,
                "the test program does not give the same result on every run with the C itself: x",
            )],
        ] {
            assert!(!blames_the_rust_wrongly(&verdict(red)), "{red:?}");
        }
    }

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn ledger() -> (Tmp, Ledger) {
        let root = std::env::temp_dir().join(format!(
            "ruharness-not-judged-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        std::fs::create_dir_all(&root).unwrap();
        (Tmp(root.clone()), Ledger::new(&root))
    }

    fn answer(request: &str) -> Answer {
        Answer {
            request: request.into(),
            response_hash: format!("blake3:{request}"),
        }
    }

    /// A try at `u`'s Rust in progress, whose answers to `asked` were counted
    /// as failed; its folder.
    fn a_try(ledger: &Ledger, id: &str, asked: &[&str]) -> PathBuf {
        let turns: Vec<serde_json::Value> = asked
            .iter()
            .map(|key| {
                serde_json::json!({
                    "kind": "translate", "result": "oracle", "request_key": key,
                    "response_hash": answer(key).response_hash,
                })
            })
            .collect();
        let record: AttemptRecord = serde_json::from_value(serde_json::json!({
            "schema": attempts::ATTEMPT_SCHEMA_NAME,
            "schema_version": attempts::ATTEMPT_SCHEMA_VERSION,
            "id": id, "unit": "u", "provider": "external", "provider_kind": "external",
            "model": "m", "prompt_digest": "", "unit_source": "s", "driver": "d",
            "toolchain": [], "outcome": "in-progress", "turns": turns,
            "candidate_digest": "", "promoted": false,
        }))
        .unwrap();
        let dir = attempts::attempt_dir(ledger, "u", id);
        std::fs::create_dir_all(&dir).unwrap();
        record.store(&dir).unwrap();
        dir
    }

    /// A red that names the C's own difference beside a fault of the Rust's:
    /// asked for by a judge that asked the C first, its question stays, run
    /// after run. One from before is taken back, once.
    #[test]
    fn a_question_asked_after_the_c_was_asked_stays() {
        let (_tmp, ledger) = ledger();
        let id = attempts::attempt_id("u", "s", "d", "external", "m", "00000001");
        let dir = a_try(&ledger, &id, &["00000001"]);
        let traces = ledger.unit_dir("u").join("traces");
        std::fs::create_dir_all(&traces).unwrap();
        let ask = |key: &str| {
            let path = traces.join(format!("{key}.request.json"));
            std::fs::write(&path, "{}").unwrap();
            path
        };
        let mut red = verdict(&[(
            "sanitizers-rust",
            false,
            &format!("a block was given back twice (x); {C_PRINTS_OTHERWISE_CHECKED} (y)"),
        )]);
        red.c_asked_first = true;
        red.store(&dir.join("attempt-verdict.json")).unwrap();
        let question = ask("0badf00d");
        for _ in 0..2 {
            assert_eq!(withdraw(&ledger, "u").unwrap(), []);
            assert!(question.exists());
        }
        assert_eq!(NotJudged::of(&dir), None);

        // The same red without the mark, as an earlier harness made it.
        red.c_asked_first = false;
        red.store(&dir.join("attempt-verdict.json")).unwrap();
        assert!(
            !std::fs::read_to_string(dir.join("attempt-verdict.json"))
                .unwrap()
                .contains("c_asked_first"),
            "its bytes are what they were"
        );
        assert_eq!(withdraw(&ledger, "u").unwrap().len(), 1);
        assert!(!question.exists() && dir.join("withdrawn/0badf00d.request.json").exists());
        assert_eq!(
            NotJudged::of(&dir).unwrap().answer,
            Some(answer("00000001"))
        );
        // Cut short before its turn left the record: it leaves at the next
        // run, or the question would be asked again with no judging.
        let turns = || AttemptRecord::load(&dir).unwrap().turns.len();
        assert_eq!(turns(), 0);
        a_try(&ledger, &id, &["00000001"]);
        assert_eq!(withdraw(&ledger, "u").unwrap(), []);
        assert_eq!(turns(), 0);
        // Not once the answer was judged again: that turn is the new one.
        a_try(&ledger, &id, &["00000001"]);
        red.c_asked_first = true;
        red.store(&dir.join("attempt-verdict.json")).unwrap();
        assert_eq!(withdraw(&ledger, "u").unwrap(), []);
        assert_eq!(turns(), 1);
        red.c_asked_first = false;
        red.store(&dir.join("attempt-verdict.json")).unwrap();
        // Asked again after that, it stays, whatever the record says.
        a_try(&ledger, &id, &["00000001"]);
        ask("0badf00d");
        assert_eq!(withdraw(&ledger, "u").unwrap(), []);
        assert!(question.exists());
    }

    /// Once an answer is judged, what was said of it is moved away in every
    /// try that waited with it, and a note about another answer stays.
    #[test]
    fn a_judged_answer_is_kept_no_longer() {
        let (_tmp, ledger) = ledger();
        let [one, two, other] = ["a", "b", "c"].map(|id| a_try(&ledger, id, &[]));
        let waiting = |ledger: &Ledger| -> Vec<String> {
            let kept = kept(ledger, "u").unwrap();
            kept.into_iter().map(|(r, _)| r.id).collect()
        };
        for _ in 0..2 {
            keep(&one, "why", answer("k1")).unwrap();
            keep(&two, "why", answer("k1")).unwrap();
            keep(&other, "why", answer("k2")).unwrap();
            assert_eq!(waiting(&ledger), ["a", "b", "c"]);
            settle(&ledger, "u", &two, &answer("k1"), false).unwrap();
            assert_eq!(waiting(&ledger), ["c"]);
        }
        for name in ["not-judged.json", "not-judged-2.json"] {
            assert!(one.join(WITHDRAWN_DIR).join(name).exists(), "{name}");
        }
        // Its own later answer still waits, until the try is finished.
        settle(&ledger, "u", &other, &answer("k1"), false).unwrap();
        assert_eq!(waiting(&ledger), ["c"]);
        settle(&ledger, "u", &other, &answer("k1"), true).unwrap();
        assert_eq!(waiting(&ledger), Vec::<String>::new());
    }

    /// A re-check that ended with no verdict is of the verdict that stood
    /// then: the next one stored moves it away, and one an older harness
    /// stores makes it say nothing.
    #[test]
    fn what_is_kept_of_a_recheck_goes_with_the_next_verdict() {
        // The test process's own adoption file, never the person's.
        crate::adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "ruharness-recheck-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let config =
            toml::from_str("schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n")
                .expect("config");
        let ledger = Ledger::of(&crate::TargetContext::folder_form(root.clone(), config));
        let old = verdict(&[("sanitizers", true, "clean")]);
        store_verdict(&ledger, "u", &old).unwrap();
        let keep = || {
            let switches = crate::memory_checker::Switches::default();
            Recheck::keep(&ledger, "u", &switches, &["u-b".to_string()], "why\nmore").unwrap();
        };
        assert_eq!(Recheck::of(&ledger, "u"), None);
        keep();
        let kept = Recheck::of(&ledger, "u").expect("kept");
        assert_eq!(
            (kept.pieces, kept.why.as_str()),
            (vec!["u-b".into()], "why\nmore")
        );
        // The very same verdict again is a verdict all the same.
        store_verdict(&ledger, "u", &old).unwrap();
        assert_eq!(Recheck::of(&ledger, "u"), None);
        assert!(ledger
            .unit_dir("u")
            .join(WITHDRAWN_DIR)
            .join(RECHECK_FILE)
            .exists());
        keep();
        verdict(&[("sanitizers", false, "red")])
            .store(&ledger.verdict_latest_path("u"))
            .unwrap();
        assert_eq!(Recheck::of(&ledger, "u"), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
