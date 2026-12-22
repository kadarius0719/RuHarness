//! A measure of a test program in place whose runs did not end within the
//! time limit, or could not be started (docs/SCHEMAS.md
//! "driver-not-measured.json"). That says nothing certain, since a busy
//! machine does it too: the first time it is a note,
//! `units/<piece>/driver-not-measured.json`, and nothing else is stored; only
//! a second time, on the same files, is it a result. The note is never a
//! pass and holds nothing up.

use crate::deps::Dependency;
use crate::driver::DriverValidationInputs;
use crate::error::Error;
use crate::found_to_vary::checked_under;
use crate::ledger::Ledger;
use serde::{Deserialize, Serialize};

/// Most bytes of the file read back.
const MAX_BYTES: u64 = 1024 * 1024;

/// The runs of one check of a test program that did not end in time or could
/// not be started, when nothing else was wrong with that check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DidNotEnd {
    /// The check they were made for.
    pub check: String,
    /// How many runs it made.
    pub of: usize,
    /// How many of them did not end in time.
    pub not_ended: usize,
    /// The time they had, in seconds; 0 when each ended.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub secs: u64,
    /// How many could not be started.
    #[serde(default, skip_serializing_if = "is_none_of_them")]
    pub not_started: usize,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_none_of_them(n: &usize) -> bool {
    *n == 0
}

impl DidNotEnd {
    /// `1 of 20 runs did not end within 60 seconds`, `1 of 20 runs could not
    /// be started`, or both.
    pub fn words(&self) -> String {
        let runs = if self.of == 1 { "run" } else { "runs" };
        let secs = if self.secs == 1 { "second" } else { "seconds" };
        let not_ended = format!(
            "{} of {} {runs} did not end within {} {secs}",
            self.not_ended, self.of, self.secs
        );
        match (self.not_ended, self.not_started) {
            (_, 0) => not_ended,
            (0, n) => format!("{n} of {} {runs} could not be started", self.of),
            (_, n) => format!("{not_ended}, and {n} could not be started"),
        }
    }
}

/// What the file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// The digest of the piece's C.
    pub unit_source: String,
    /// The digest of the test program's text.
    pub driver: String,
    /// The pieces it was linked with, as C; their order says nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<Dependency>,
    /// The runs were of a build with the memory checker: what it was given,
    /// as [`crate::found_to_vary::Finding::memory_checker`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_checker: Option<String>,
    /// What was seen.
    #[serde(flatten)]
    pub seen: DidNotEnd,
    /// When (UTC).
    pub when: String,
    /// The hash of the newest measure then: once another was made, nobody is
    /// told of this any more. Empty when there was none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub measure: String,
}

impl Note {
    /// That of `unit`, of whatever files; `None` when there is none, or none
    /// that can be read.
    pub fn load(ledger: &Ledger, unit: &str) -> Option<Note> {
        let path = ledger.driver_not_measured_path(unit);
        let bytes = crate::ledger::read_regular(&path, MAX_BYTES).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Store that a measure of `unit`'s test program, made on `inputs`, saw
    /// `seen`. The caller holds the writer lock.
    pub fn keep(
        ledger: &Ledger,
        unit: &str,
        inputs: &DriverValidationInputs,
        seen: &DidNotEnd,
    ) -> Result<(), Error> {
        let path = ledger.driver_not_measured_path(unit);
        let mut text = serde_json::to_string_pretty(&Note {
            unit_source: inputs.unit_source.clone(),
            driver: inputs.driver.clone(),
            dependencies: inputs.dependencies.clone(),
            memory_checker: (seen.check == crate::verdict::SANITIZERS_CHECK)
                .then(|| checked_under(&inputs.toolchain)),
            seen: seen.clone(),
            when: crate::ledger::now_utc(),
            measure: newest_measure(ledger, unit),
        })
        .map_err(|e| Error::Invariant(format!("serialize {}: {e}", path.display())))?;
        text.push('\n');
        crate::ledger::write_atomic(&path, text.as_bytes())
    }

    /// No other measure was stored since.
    pub(crate) fn is_the_newest(&self, ledger: &Ledger, unit: &str) -> bool {
        self.measure == newest_measure(ledger, unit)
    }

    /// What it says of the test program, for a line about its piece.
    pub fn words(&self) -> String {
        format!(
            "in its last measure ({}) {}, which a busy machine does too",
            crate::text::safe_line(&self.when),
            self.seen.words()
        )
    }
}

/// The refusal to go on with a try at the Rust of `unit` when the runs of its
/// test program with the C were cut off, as `said`: nothing is said against
/// the test program, and the answer is kept as it is.
pub fn while_judging(unit: &str, said: &str) -> String {
    format!(
        "the Rust of `{unit}` could not be judged: a run of its test program with the C itself did \
         not end in time or could not be started. A busy machine does that too, so it says nothing \
         certain. The answer is kept: the same command judges it again, best when the machine has \
         little else to do. If it happens again, `harness gen-driver {unit} --measure-again` \
         settles whether it is the test program, and asks no model. The judge said: {said}"
    )
}

/// A measure of `unit`'s test program passed: the note moves away.
pub(crate) fn settle(ledger: &Ledger, unit: &str) -> Result<(), Error> {
    crate::not_judged::move_away(&ledger.driver_not_measured_path(unit))
}

/// The hash of `unit`'s newest measure; empty when there is none.
fn newest_measure(ledger: &Ledger, unit: &str) -> String {
    crate::hash::file_hash(&ledger.driver_measure_path(unit)).unwrap_or_default()
}
