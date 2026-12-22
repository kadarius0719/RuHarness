//! Tries at a piece's Rust whose answer the judge could say nothing of
//! ([`crate::Error::NotJudged`]): the checks with the memory checker on
//! failed for a reason that is not the Rust's ([`crate::memory_checker`]).
//!
//! Such an answer was paid for and is kept: the turn is not counted, no
//! repair is asked, and the next `harness migrate` of the piece judges it
//! again. `attempts/<id>/not-judged.json` says so.
//!
//! A harness before 2026-12-22 counted the turn as failed and wrote a repair
//! question for the Rust, though the record it kept said the C alone already
//! differed ([`blames_the_rust_wrongly`]). [`withdraw`] takes such a
//! question back: it moves beside the try, and the file says why.

use crate::attempts::{self, AttemptRecord, Turn};
use crate::error::Error;
use crate::ledger::Ledger;
use crate::verdict::{
    Verdict, BUILD_DEPENDENT_LEAD_IN, C_PRINTS_OTHERWISE_CHECKED, SANITIZERS_RUST_CHECK,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file, beside the try's `attempt.json`.
pub const NOT_JUDGED_FILE: &str = "not-judged.json";
/// The folder beside it a question taken back is moved to.
pub const WITHDRAWN_DIR: &str = "withdrawn";
/// Most bytes of the file read back.
const MAX_BYTES: u64 = 1024 * 1024;

/// What `not-judged.json` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotJudged {
    /// Why the last answer judged got no verdict, in the words that were
    /// said.
    pub why: String,
    /// The questions taken back (`withdrawn/<key>.request.json`), each with
    /// the turn that had been counted as failed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub withdrawn: Vec<Withdrawn>,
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

    fn store(&self, dir: &Path) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize {NOT_JUDGED_FILE}: {e}")))?;
        text.push('\n');
        crate::ledger::write_atomic(&dir.join(NOT_JUDGED_FILE), text.as_bytes())
    }
}

/// Keep the answer of the try recorded in `dir`: its last answer got no
/// verdict, for `why`.
pub fn keep(dir: &Path, why: &str) -> Result<(), Error> {
    NotJudged {
        why: why.to_string(),
        ..NotJudged::of(dir).unwrap_or_default()
    }
    .store(dir)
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
}

/// Take back every question for a repair of `unit`'s Rust that waits for an
/// answer and was asked after a failure that is not the Rust's
/// ([`blames_the_rust_wrongly`]): the question moves to the try's
/// `withdrawn/`, the turn it was asked after leaves the record (it is kept
/// in [`NOT_JUDGED_FILE`]), and the next run judges that answer again.
/// Nothing is deleted. The caller holds the writer lock.
pub fn withdraw(ledger: &Ledger, unit: &str) -> Result<Vec<Taken>, Error> {
    let mut taken = Vec::new();
    for waiting in crate::waiting::waiting_tries(ledger, unit)? {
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
        if verdict.unit != unit || !blames_the_rust_wrongly(&verdict) {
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
        if !file.withdrawn.iter().any(|w| w.request == *key) {
            file.withdrawn.push(Withdrawn {
                request: key.clone(),
                turn: turn.clone(),
            });
        }
        file.store(&waiting.dir)?;
        let to_dir = waiting.dir.join(WITHDRAWN_DIR);
        std::fs::create_dir_all(&to_dir).map_err(|e| Error::io(&to_dir, e))?;
        let to = to_dir.join(format!("{key}.request.json"));
        std::fs::rename(&from, &to).map_err(|e| Error::io(&from, e))?;
        let mut record = record.clone();
        record.turns.pop();
        record.store(&waiting.dir)?;
        taken.push(Taken {
            attempt: record.id,
            to,
            said: crate::text::safe_line(&said.replace('\n', " ")),
        });
    }
    Ok(taken)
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
}
