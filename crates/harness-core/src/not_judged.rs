//! Tries at a piece's Rust whose answer the judge could say nothing of
//! ([`crate::Error::NotJudged`]): the checks with the memory checker on
//! failed for a reason that is not the Rust's ([`crate::memory_checker`]).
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

    fn store(&self, dir: &Path) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize {NOT_JUDGED_FILE}: {e}")))?;
        text.push('\n');
        crate::ledger::write_atomic(&dir.join(NOT_JUDGED_FILE), text.as_bytes())
    }
}

/// Keep the answer of the try recorded in `dir`: its last answer, `answer`,
/// got no verdict, for `why`.
pub fn keep(dir: &Path, why: &str, answer: Answer) -> Result<(), Error> {
    NotJudged {
        why: why.to_string(),
        answer: Some(answer),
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

/// Move the file in `dir`, when there is one, to the first free name in
/// `withdrawn/`: `not-judged.json`, `not-judged-2.json`, …
fn put_away(dir: &Path) -> Result<(), Error> {
    let from = dir.join(NOT_JUDGED_FILE);
    if std::fs::symlink_metadata(&from).is_err() {
        return Ok(());
    }
    let to_dir = dir.join(WITHDRAWN_DIR);
    std::fs::create_dir_all(&to_dir).map_err(|e| Error::io(&to_dir, e))?;
    let mut to = to_dir.join(NOT_JUDGED_FILE);
    let mut number = 2u32;
    while std::fs::symlink_metadata(&to).is_ok() {
        to = to_dir.join(format!("not-judged-{number}.json"));
        number += 1;
    }
    std::fs::rename(&from, &to).map_err(|e| Error::io(&from, e))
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
/// ([`blames_the_rust_wrongly`]), by a judge that did not ask the C first
/// ([`Verdict::c_asked_first`]). A question that was taken back once and is
/// asked again stays: the answer was judged again since. The question moves to the try's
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
}
