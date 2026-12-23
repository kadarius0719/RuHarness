//! A measure of a test program in place whose runs did not end within the
//! time limit, or could not be started, or whose compiler did not end
//! (docs/SCHEMAS.md
//! "driver-not-measured.json"). That says nothing certain, since a busy
//! machine does it too: the first time it is a note,
//! `units/<piece>/driver-not-measured.json`, and nothing else is stored; only
//! a second time, on the same files, is it a result. The note is never a
//! pass and holds nothing up.

use crate::deps::{Dependency, DependencyKind};
use crate::driver::DriverValidationInputs;
use crate::error::Error;
use crate::found_to_vary::checked_under;
use crate::ledger::Ledger;
use crate::verdict::{Check, Verdict};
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
    /// It was the compiler that did not end, while it built the program for
    /// that check: the one of the one `not_ended`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compiler: bool,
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
    /// be started`, or both; or `the compiler did not end within 60 seconds`.
    pub fn words(&self) -> String {
        let runs = if self.of == 1 { "run" } else { "runs" };
        let secs = if self.secs == 1 { "second" } else { "seconds" };
        if self.compiler {
            return format!("the compiler did not end within {} {secs}", self.secs);
        }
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
    /// How long a run was given then, in seconds (`secs` may be the shorter
    /// limit on a test program's own time). Once one is given longer, this is
    /// no first time any more ([`Note::counts_under`]). Absent when an earlier
    /// harness wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_secs: Option<u64>,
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
    /// `seen` of runs that were given `limit_secs` each. The caller holds the
    /// writer lock.
    pub fn keep(
        ledger: &Ledger,
        unit: &str,
        inputs: &DriverValidationInputs,
        seen: &DidNotEnd,
        limit_secs: u64,
    ) -> Result<(), Error> {
        let path = ledger.driver_not_measured_path(unit);
        let mut text = serde_json::to_string_pretty(&Note {
            unit_source: inputs.unit_source.clone(),
            driver: inputs.driver.clone(),
            dependencies: inputs.dependencies.clone(),
            memory_checker: (seen.check == crate::verdict::SANITIZERS_CHECK)
                .then(|| checked_under(&inputs.toolchain)),
            seen: seen.clone(),
            limit_secs: Some(limit_secs),
            when: crate::ledger::now_utc(),
            measure: newest_measure(ledger, unit),
        })
        .map_err(|e| Error::Invariant(format!("serialize {}: {e}", path.display())))?;
        text.push('\n');
        crate::ledger::write_atomic(&path, text.as_bytes())
    }

    /// Runs are given no more time than then, so the same again is the second
    /// time: with more, the test program was not asked that yet.
    pub fn counts_under(&self, limit_secs: u64) -> bool {
        crate::found_to_vary::counts_under(self.limit_secs, limit_secs)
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

/// What the words of [`not_judged`] say happened, of the test program or of
/// the whole program.
const OF_THE_C: &str = "with the C itself did not end in time or could not be started";

/// The refusal to call `verdict` one, when every check that failed in it did
/// only because a run of the C was cut off ([`Verdict::only_cut_off`]).
pub fn no_verdict(tool: Option<&str>, verdict: &Verdict) -> Option<Error> {
    let check = verdict.only_cut_off()?;
    let seen = check.seen_when_cut_off().unwrap_or(&check.detail);
    let said = format!("{}: {seen}", check.name);
    Some(match of_the_whole_program(check) {
        true => whole_program_not_judged(&verdict.unit, &said),
        false => not_judged(tool, &verdict.unit, &said, &verdict.inputs.dependencies),
    })
}

/// Whether `check` compares the whole program, not a piece's test program.
pub(crate) fn of_the_whole_program(check: &Check) -> bool {
    check.name.starts_with("whole-program")
}

/// [`not_judged`] of a check of the whole program: no test program is in it.
fn whole_program_not_judged(unit: &str, said: &str) -> Error {
    Error::NotJudged {
        unit: unit.to_string(),
        words: format!(
            "the Rust of `{unit}` could not be judged: a run of the whole program {OF_THE_C}. A \
             busy machine does that too, so it says nothing certain. The same command judges it \
             again, best when the machine has little else to do. If it happens again, give a run \
             more time (`timeout_secs` under `[oracle]` in harness.toml), or look at the \
             arguments of `[oracle.whole_program]`: with them that program may wait for ever. \
             The judge said: {said}"
        ),
        pieces: Vec::new(),
    }
}

/// The refusal to judge the Rust of `unit` when a run of its test program
/// with the C was cut off, as the judge `said`: nothing is said against that
/// Rust, nor against the test program. The Rust of other pieces that was
/// `linked` there may be what does not end.
pub fn not_judged(tool: Option<&str>, unit: &str, said: &str, linked: &[Dependency]) -> Error {
    let measure = crate::runtime_view::command_line(
        &format!(
            "gen-driver {} --measure-again",
            crate::text::safe_line(unit)
        ),
        tool,
    );
    let suspect = match in_rust(linked).as_slice() {
        [] => String::new(),
        pieces => format!(
            ". It uses the C of every piece, and the Rust of {} was linked here: if it passes, \
             that Rust is the suspect",
            crate::plan_run::named(pieces)
        ),
    };
    Error::NotJudged {
        unit: unit.to_string(),
        words: format!(
            "the Rust of `{unit}` could not be judged: a run of its test program {OF_THE_C}. A \
             busy machine does that too, so it says nothing certain. The same command judges it again, best when the machine \
             has little else to do. If it happens again, `{measure}` settles whether it is the \
             test program, and asks no model{suspect}. The judge said: {said}"
        ),
        pieces: Vec::new(),
    }
}

/// [`not_judged`] once the test program ended with the C of every piece: what
/// did not end is the Rust of `pieces`, linked here, as far as is known.
pub(crate) fn the_linked_rust_is_the_suspect(
    tool: Option<&str>,
    unit: &str,
    said: &str,
    pieces: &[String],
) -> String {
    let look = match pieces {
        [one] => {
            let command = format!("verify {}", crate::text::safe_line(one));
            format!(" (`{}`)", crate::runtime_view::command_line(&command, tool))
        }
        _ => String::new(),
    };
    format!(
        "the Rust of `{unit}` could not be judged: a run of its test program {OF_THE_C}, though \
         that test program ended with the C of every piece when it was measured since. So the \
         Rust of {}, linked here, is the suspect, not a busy machine: look at it first{look}. The \
         same command judges this Rust again then. The judge said: {said}",
        crate::plan_run::named(pieces)
    )
}

/// The pieces of `linked` that are in Rust.
pub(crate) fn in_rust(linked: &[Dependency]) -> Vec<String> {
    (linked.iter())
        .filter(|d| d.kind == DependencyKind::Rust)
        .map(|d| d.unit.clone())
        .collect()
}

/// Whether the words of a check with no verdict are those of [`not_judged`].
pub fn says_so(words: &str) -> bool {
    words.contains(OF_THE_C)
}

/// A measure of `unit`'s test program passed: the note moves away.
pub(crate) fn settle(ledger: &Ledger, unit: &str) -> Result<(), Error> {
    crate::not_judged::move_away(&ledger.driver_not_measured_path(unit))
}

/// The hash of `unit`'s newest measure; empty when there is none.
fn newest_measure(ledger: &Ledger, unit: &str) -> String {
    crate::hash::file_hash(&ledger.driver_measure_path(unit)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is said when the C did not end: where Rust of other pieces was
    /// linked, that it is the suspect once the C alone passes.
    #[test]
    fn rust_of_other_pieces_is_the_suspect_when_the_c_alone_ends() {
        let words = |kinds: &[(&str, DependencyKind)]| {
            let linked: Vec<Dependency> = (kinds.iter())
                .map(|(unit, kind)| Dependency {
                    unit: unit.to_string(),
                    kind: *kind,
                    digest: String::new(),
                })
                .collect();
            let said = "differential-driver: timed out after 9s";
            let Error::NotJudged { words, pieces, .. } =
                not_judged(Some("t-cli"), "u-a", said, &linked)
            else {
                panic!("no verdict")
            };
            assert!(says_so(&words) && pieces.is_empty() && words.ends_with(said));
            words
        };
        let c = words(&[("u-c", DependencyKind::C)]);
        assert!(
            c.contains("`harness gen-driver u-a --measure-again --tool t-cli` settles")
                && !c.contains("suspect"),
            "{c}"
        );
        let rust = words(&[("u-c", DependencyKind::C), ("u-r", DependencyKind::Rust)]);
        assert!(
            rust.contains(
                "the Rust of u-r was linked here: if it passes, that Rust is the suspect"
            ),
            "{rust}"
        );
        assert!(!says_so(
            "With the memory checker on, its test program fails"
        ));
    }
}
