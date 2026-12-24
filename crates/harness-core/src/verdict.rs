//! Content-bound oracle verdicts (docs/SCHEMAS.md "Verdicts"): every verdict
//! records blake3 digests of what was actually tested — never timestamps —
//! so `verified` is a checkable claim, not an assertion.

use crate::error::Error;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Version of the verdict schema this build understands.
pub const VERDICT_SCHEMA_VERSION: u64 = 1;
/// Value of the `schema` envelope field.
pub const VERDICT_SCHEMA_NAME: &str = "ruharness-verdict";

/// Lead-in of a failed `boundary` check's detail when the C side — the
/// driver, the unit's C, its interface lines or the toolchain — could not be
/// measured (docs/ORACLE-HARDENING.md §B.R-5): never candidate evidence.
pub const BOUNDARY_C_SIDE_LEAD_IN: &str = "boundary driver invalid (C side): ";

/// Lead-in of a failed `differential-driver` check's detail when the C
/// side's test program does not link (docs/BEYOND-LEAVES-DESIGN.md §2): a
/// build problem on the harness's side, never the Rust's.
pub const DIFFERENTIAL_C_SIDE_LEAD_IN: &str = "the C side does not link: ";

/// The name of the check that runs the test program linked with the Rust
/// under the sanitizers, for a candidate holding the harness's memory
/// module ([`CMEM_PATH`]): a fault it finds is the Rust's, in how it takes
/// or gives back memory through C's allocator.
pub const SANITIZERS_RUST_CHECK: &str = "sanitizers-rust";

/// The candidate crate's path of the harness-owned memory module: a crate
/// holding it (a regular file) is also judged by [`SANITIZERS_RUST_CHECK`].
pub const CMEM_PATH: &str = "src/cmem.rs";

/// The plain words a failed [`SANITIZERS_RUST_CHECK`]'s detail leads with
/// when a sanitizer reported a fault, followed by ` (` and the report's
/// first lines: a block given back twice, used after its release, given
/// back although C's allocator never handed it out, read or written outside
/// its block, used although the C itself had marked it off-limits for the
/// checker, and anything else.
pub const SANITIZERS_RUST_FAULTS: [&str; 6] = [
    "a block was given back twice",
    "memory was used after it was given back",
    "a block was given back that C's allocator never handed out",
    "memory was read or written outside its block",
    MARKED_BY_THE_C_FAULT,
    "the memory checker stopped the run",
];

/// The fault of [`SANITIZERS_RUST_FAULTS`] that is not about how the Rust
/// gives memory back: the C marks its own memory off-limits through the
/// checker's interface when it is built with it
/// ([`crate::memory_checker`]), and the Rust used some of it.
pub const MARKED_BY_THE_C_FAULT: &str =
    "memory was used that the C itself marks as off-limits when it is built with the memory checker";

/// The words a failed `sanitizers` check's detail leads with when the test
/// program, linked with the C and no Rust, does not end or print with the
/// memory checker as it does without it: what the judge's checked build
/// runs is then not the program the Rust replaces.
pub const CHECKED_DIFFERS_LEAD_IN: &str =
    "built with the memory checker, the C does not do what it does without it: ";

/// Whether a check's `detail` says so ([`CHECKED_DIFFERS_LEAD_IN`]).
pub fn says_checked_differs(detail: &str) -> bool {
    detail.starts_with(CHECKED_DIFFERS_LEAD_IN)
}

/// The check that runs the test program and the C built with the memory
/// checker, in a verdict and in a test program's own check.
pub const SANITIZERS_CHECK: &str = "sanitizers";

/// How a failed [`SANITIZERS_RUST_CHECK`]'s detail begins when the piece's
/// own C is what prints otherwise under the checker, and no Rust can match
/// it.
pub const BUILD_DEPENDENT_LEAD_IN: &str =
    "the test program prints something that depends on how the C is built: ";

/// What stands in a failed [`SANITIZERS_RUST_CHECK`]'s detail, after its own
/// words, when the C alone prints otherwise with the checker than without.
pub const C_PRINTS_OTHERWISE_CHECKED: &str =
    "the C itself prints differently with the memory checker on";

/// The words a failed check's detail leads with when the test program linked
/// with the Rust matched the C on some of its runs and not on others, then
/// on how many of how many. The Rust is at fault: the C gave one result on
/// every run.
pub const RUST_VARIES_LEAD_IN: &str = "the Rust does not give the same result on every run: ";

/// What follows one of [`SANITIZERS_RUST_FAULTS`] and ` (` when the memory
/// checker found the fault on some runs only.
pub const FAULT_ON_SOME_RUNS: &str = "on some runs only: ";

/// The words a failed check's detail leads with when the test program linked
/// with the C itself does not print the same on every run: the test program
/// is what must change, and nothing is said of any Rust.
pub const TEST_VARIES_LEAD_IN: &str =
    "the test program does not give the same result on every run with the C itself: ";

/// How the words of a program that could not be started begin (harness-oracle's
/// `exec`), after what each check says before them.
pub const SPAWNING: &str = "spawning `";

/// How they begin when it was started and its end could not be waited for.
pub const WAITING_FOR: &str = "waiting for `";

/// How [`RUST_VARIES_LEAD_IN`]'s words go on to the one run they quote
/// (harness-oracle's `repeat`): one that was not merely cut off, where there
/// is one.
pub const ONE_RUN_THAT_DID_NOT_MATCH: &str = " One run that did not match: ";

/// Whether a check's `detail` says that a result varies ([`says_it_varies`])
/// only because a run did not end in time or could not be started, where the
/// others ended well: a busy machine does that to a program that has nothing
/// wrong with it. Of a test program, the difference such words show is the
/// first one, and no run is made after one that was cut off, so nothing else
/// differed; of a Rust, they quote a run that ended and did not match before
/// one that was cut off. One that printed too much, or ended badly, is not of
/// that kind.
pub fn says_only_cut_off(detail: &str) -> bool {
    if detail.starts_with(RUST_CUT_OFF_LEAD_IN) {
        return true;
    }
    if let Some(of_the_rust) = detail.strip_prefix(RUST_VARIES_LEAD_IN) {
        return (of_the_rust.split_once(ONE_RUN_THAT_DID_NOT_MATCH))
            .is_some_and(|(_, run)| how_run_was_cut_off(run).is_some());
    }
    /// How [`says_test_varies`]'s words go on when two runs did not end
    /// alike, and how they say that one ended well.
    const ENDS: &str = " The first difference: most runs ";
    const WELL: &str = "exited 0";
    let Some((_, ends)) =
        (detail.strip_prefix(TEST_VARIES_LEAD_IN)).and_then(|differs| differs.split_once(ENDS))
    else {
        return false;
    };
    let cut_off = |end: &str| {
        end.starts_with("timed out (")
            || end.starts_with("could not be started (")
            // As a harness before 2026-12-22 said it, of too much output too.
            || end.starts_with("could not run to its end (") && !end.contains(" produced more than ")
    };
    match ends.strip_prefix(WELL) {
        Some(odd) => (odd.strip_prefix(", one run ")).is_some_and(cut_off),
        None => cut_off(ends) && ends.contains(&format!("), one run {WELL}")),
    }
}

/// How the detail of a failed check begins when the whole program with the Rust
/// in it was cut off on a sample both times it was run, where the C program
/// ended: one busy moment is no verdict on a Rust, and two are held against it
/// as every run of it that is only cut off is ([`crate::rust_varied`]).
pub const RUST_CUT_OFF_LEAD_IN: &str = "candidate run failed: it was cut off both times, where \
     the C program ended, and a busy machine does that too. ";

/// How the detail of a failed check begins when a run of the C it needed was
/// cut off: it did not end in time or could not be started, however often it
/// was made, and nothing else was wrong. Then that check says nothing of the
/// Rust, nor for certain of the test program ([`Check::cut_off`]).
pub const C_CUT_OFF_LEAD_IN: &str = "C-side run failed: it was cut off, which a busy machine \
     does too and which says nothing of the Rust. ";

/// How a run came to say nothing of the program ([`says_only_cut_off`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutOff {
    /// It did not end in the time it was given.
    ByTheClock,
    /// It could not be started.
    NotStarted,
    /// It was started, and its end could not be waited for.
    NotWaitedFor,
}

/// How the run that `detail` quotes was cut off, where runs of the Rust were
/// only that ([`says_rust_only_cut_off`], [`RUST_CUT_OFF_LEAD_IN`]); `None`
/// of any other detail, and where its words do not tell.
pub fn rust_cut_off_how(detail: &str) -> Option<CutOff> {
    if let Some(seen) = detail.strip_prefix(RUST_CUT_OFF_LEAD_IN) {
        return end_of_cut_off(seen);
    }
    let (_, run) =
        (detail.strip_prefix(RUST_VARIES_LEAD_IN)?).split_once(ONE_RUN_THAT_DID_NOT_MATCH)?;
    how_run_was_cut_off(run)
}

/// How a run was cut off whose end is told as `end`.
fn end_of_cut_off(end: &str) -> Option<CutOff> {
    [
        ("timed out after ", CutOff::ByTheClock),
        (SPAWNING, CutOff::NotStarted),
        (WAITING_FOR, CutOff::NotWaitedFor),
    ]
    .into_iter()
    .find_map(|(words, how)| end.starts_with(words).then_some(how))
}

/// How `run`, the words of one run held to one of the C, begin by saying that
/// either was cut off: against a run of the C that did not end, no other says
/// anything.
fn how_run_was_cut_off(run: &str) -> Option<CutOff> {
    const PLAIN: [&str; 2] = ["C-side run failed: ", "candidate run failed: "];
    const CHECKED: &str = "with the memory checker on, the test program linked with the Rust ";
    if let Some(end) = run.strip_prefix(CHECKED) {
        return (end.starts_with("could not be started, ")).then_some(CutOff::NotStarted);
    }
    (PLAIN.iter().find_map(|side| run.strip_prefix(side)))
        .or_else(|| run.strip_prefix("the run with the memory checker on "))
        .and_then(end_of_cut_off)
}

/// Whether a check's `detail` says that the Rust's result varies
/// ([`says_rust_varies`]), and only because runs of it were cut off
/// ([`says_only_cut_off`]): seen once, that says nothing certain.
pub fn says_rust_only_cut_off(detail: &str) -> bool {
    says_rust_varies(detail) && says_only_cut_off(detail)
}

/// Whether a check's `detail` says that the Rust's result varies by a run
/// that ended and did not match, whatever was cut off beside it.
pub fn says_rust_varies_for_certain(detail: &str) -> bool {
    says_rust_varies(detail) && !says_only_cut_off(detail)
}

/// What a failed `determinism` check's detail says after `run N ` when a
/// later run of the test program printed otherwise. The lines the two runs
/// printed follow.
pub const ANOTHER_RUN_PRINTS_OTHERWISE: &str = "printed something else than run 1";

/// The same when a later run left other files in its own folder. The
/// oracle's `validate_driver` writes it; which files differ follows.
pub const ANOTHER_RUN_LEFT_OTHERWISE: &str = "left other files than run 1";

/// How a failed `opt-levels` check's detail begins when the test program
/// prints otherwise built at `-O0`. The lines the two builds printed follow.
pub const O0_PRINTS_OTHERWISE: &str = "the -O0 build prints something else than -O2";

/// How the words of a run of a test program with the C go on that was stopped
/// after it had printed another line than the runs that ended: what they
/// printed follows. No busy machine does that, so it is certain
/// ([`says_only_cut_off`]).
pub const PRINTED_OTHERWISE_THEN_STOPPED: &str =
    "one run was stopped, and what it had printed differs, ";

/// The same of a run with the Rust.
pub const RUST_PRINTED_OTHERWISE_THEN_STOPPED: &str =
    "before it was stopped it had printed something else, ";

/// A check's `detail` up to where it shows what the program printed: the
/// compares show the differing lines of both sides after `outputs differ (`
/// or `stderr differs (`, the memory-checker check shows the C's own after
/// [`C_PRINTS_OTHERWISE_CHECKED`], and a test program's own check shows them
/// after [`ANOTHER_RUN_PRINTS_OTHERWISE`] or [`O0_PRINTS_OTHERWISE`], or,
/// where its runs do not agree ([`TEST_VARIES_LEAD_IN`]), after `The first
/// difference: at line`; a run stopped after another line shows it after
/// [`PRINTED_OTHERWISE_THEN_STOPPED`] or
/// [`RUST_PRINTED_OTHERWISE_THEN_STOPPED`]. A printed line that happens to hold "timed out" or
/// "run failed" is the program's text, not how a run ended: whoever asks how
/// it ended reads only what comes before.
pub fn before_printed_lines(detail: &str) -> &str {
    let cut = [
        "outputs differ (",
        "stderr differs (",
        C_PRINTS_OTHERWISE_CHECKED,
        ANOTHER_RUN_PRINTS_OTHERWISE,
        O0_PRINTS_OTHERWISE,
        "The first difference: at line ",
        "The first difference: on stderr, at line ",
        PRINTED_OTHERWISE_THEN_STOPPED,
        RUST_PRINTED_OTHERWISE_THEN_STOPPED,
    ]
    .iter()
    .filter_map(|marker| detail.find(marker))
    .min()
    .unwrap_or(detail.len());
    &detail[..cut]
}

/// Whether a check's `detail` says that the test program did otherwise on
/// another run or in another build of it, and shows what.
pub fn says_test_prints_otherwise(detail: &str) -> bool {
    detail.starts_with(O0_PRINTS_OTHERWISE) || says_another_run_differs(detail)
}

/// Whether a check's `detail` says that a later run of the same test program
/// printed otherwise, or left other files, than the first
/// ([`ANOTHER_RUN_PRINTS_OTHERWISE`], [`ANOTHER_RUN_LEFT_OTHERWISE`]): what
/// the check of a test program that runs no threads says of one that varies.
pub fn says_another_run_differs(detail: &str) -> bool {
    detail
        .strip_prefix("run ")
        .map(|rest| rest.trim_start_matches(|c: char| c.is_ascii_digit()))
        .and_then(|rest| rest.strip_prefix(' '))
        .is_some_and(|rest| {
            rest.starts_with(ANOTHER_RUN_PRINTS_OTHERWISE)
                || rest.starts_with(ANOTHER_RUN_LEFT_OTHERWISE)
        })
}

/// Whether the `detail` of a test program's own check says that it does not
/// do the same on every run of one build, in the words for a piece that runs
/// threads ([`says_test_varies`]) or in those for every other
/// ([`says_another_run_differs`]).
pub fn says_test_changes_from_run_to_run(detail: &str) -> bool {
    says_test_varies(detail) || says_another_run_differs(detail)
}

/// Whether a check's `detail` says a result that is not the same on every
/// run of the same program.
pub fn says_it_varies(detail: &str) -> bool {
    says_rust_varies(detail) || says_test_varies(detail)
}

/// Whether a check's `detail` says the Rust's result varies
/// ([`RUST_VARIES_LEAD_IN`], or a memory fault on some runs only), or that all
/// its runs were cut off where another time may end otherwise
/// ([`RUST_CUT_OFF_LEAD_IN`]).
pub fn says_rust_varies(detail: &str) -> bool {
    detail.starts_with(RUST_VARIES_LEAD_IN)
        || detail.starts_with(RUST_CUT_OFF_LEAD_IN)
        || SANITIZERS_RUST_FAULTS.iter().any(|f| {
            detail
                .strip_prefix(f)
                .and_then(|rest| rest.strip_prefix(" ("))
                .is_some_and(|rest| rest.starts_with(FAULT_ON_SOME_RUNS))
        })
}

/// Whether a check's `detail` says the test program varies on the C
/// ([`TEST_VARIES_LEAD_IN`]).
pub fn says_test_varies(detail: &str) -> bool {
    detail.starts_with(TEST_VARIES_LEAD_IN)
}

/// How a timed-out run's words say none of its output had arrived, after
/// the leading `timed out after <N>s` (harness-oracle's
/// `RunFailure::TimedOut`); then one of [`TIMED_OUT_NONE_ENDS`].
pub const TIMED_OUT_NONE: &str = "; none of its output had arrived by then";

/// How [`TIMED_OUT_NONE`]'s words end: for a run of the project's own
/// program, whose output may be held back in a buffer; then for a unit's
/// test program, whose output the harness makes arrive line by line.
pub const TIMED_OUT_NONE_ENDS: [&str; 2] = [
    " (a program holds some output back, so it may have printed a little)",
    " (its output arrives line by line, so it had printed no complete line)",
];

/// How a timed-out run's words end when some output had arrived (`…
/// ending: "<line>"` or `… only blank lines`), as [`TIMED_OUT_NONE_ENDS`]:
/// the project's own program, then a unit's test program.
pub const TIMED_OUT_SOME_ENDS: [&str; 2] = [
    " (a program holds some output back, so it had got at least that far)",
    " (its output arrives line by line, so it had printed no complete line after that)",
];

/// A check's name in the words a person reads (the cockpit's, and `harness
/// demo`'s); the raw name stays in the details.
pub fn check_words(name: &str) -> String {
    match name {
        "symbol-set" => "same exports".into(),
        "capabilities" => "allowed calls only".into(),
        "driver-shape" => "test program shape".into(),
        "rust-build" => "the Rust builds".into(),
        "differential-driver" => "same outputs as C".into(),
        "sanitizers" => "sanitizers".into(),
        "sanitizers-rust" => "sanitizers with the Rust".into(),
        "boundary" => "boundary calls".into(),
        n if n.starts_with("whole-program") => "whole program".into(),
        // A feature's scenario: "scenario compress/text" (fix 22 of the
        // newcomer walk: no internal prefix on the main line).
        n => match n.strip_prefix("feature:") {
            Some(s) => format!("scenario {s}"),
            None => n.into(),
        },
    }
}

/// One oracle check's outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// Check name (e.g. `differential-driver`).
    pub name: String,
    /// Whether it passed.
    pub passed: bool,
    /// Human-readable evidence (byte counts, first-diff offset, …).
    pub detail: String,
}

impl Check {
    /// The failed check `name` of a run of the C that was cut off, `seen`
    /// ([`C_CUT_OFF_LEAD_IN`]).
    pub fn cut_off(name: &str, seen: &str) -> Check {
        Check {
            name: name.into(),
            passed: false,
            detail: format!("{C_CUT_OFF_LEAD_IN}{seen}"),
        }
    }

    /// The failed check `name` of the whole program with the Rust in it, cut
    /// off both times as `seen` ([`RUST_CUT_OFF_LEAD_IN`]).
    pub fn rust_cut_off(name: &str, seen: &str) -> Check {
        Check {
            name: name.into(),
            passed: false,
            detail: format!("{RUST_CUT_OFF_LEAD_IN}{seen}"),
        }
    }

    /// What was seen of the run when this is a check [`Check::cut_off`].
    pub fn seen_when_cut_off(&self) -> Option<&str> {
        self.detail
            .strip_prefix(C_CUT_OFF_LEAD_IN)
            .filter(|_| !self.passed)
    }
}

/// Digests of everything the oracle consumed, computed from the tree it
/// actually tested.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VerdictInputs {
    /// File-set hash of the unit's files plus transitive project includes.
    pub unit_source: String,
    /// Hash of the differential driver (empty when the kind has none).
    #[serde(default)]
    pub driver: String,
    /// File-set hash of the unit's Rust crate tree.
    #[serde(default)]
    pub rust_crate: String,
    /// Source files replaced at link time.
    #[serde(default)]
    pub replaces: Vec<String>,
    /// Toolchain identifiers (e.g. `rustc -V`, `cc --version` first lines).
    #[serde(default)]
    pub toolchain: Vec<String>,
    /// The `features` digest the scenario checks ran under
    /// (docs/FEATURES-DESIGN.md §3), `invalid` when the features file could
    /// not be used; absent without a features file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub features: String,
    /// The `program` digest (§2.4); absent without a features file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub program: String,
    /// Scenario checks that did not run, each `<feature>/<scenario>:
    /// <reason>` with the reason from a closed set (§3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features_skipped: Vec<String>,
    /// The pieces the unit calls, transitively, as the builds linked them —
    /// each one's Rust once accepted, else its C
    /// (docs/BEYOND-LEAVES-DESIGN.md §4); absent for a unit that calls none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<crate::deps::Dependency>,
    /// The exported variables the "same exports" check expected of the
    /// Rust (the plan's `variables` for the unit when it was judged),
    /// sorted; absent for a unit that owns none and for a verdict that
    /// judged no Rust (docs/BEYOND-LEAVES-DESIGN.md, exported variables).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<String>,
}

/// Digest of what a result rests on beside the Rust (or the test program)
/// that was judged: the piece's C, its test program, the tools (which name
/// the memory checker's switches) and the linked pieces, in any order. While it is the same, a result once seen to vary is not undone
/// by another check. The one place that names the four.
pub fn judged_by(
    (unit_source, driver): (&str, &str),
    toolchain: &[String],
    dependencies: &[crate::deps::Dependency],
) -> String {
    // The program linked from the same pieces is the same in any order.
    let mut pieces: Vec<&crate::deps::Dependency> = dependencies.iter().collect();
    pieces.sort_by_key(|d| {
        let rust = d.kind == crate::deps::DependencyKind::Rust;
        (&d.unit, rust, &d.digest)
    });
    // Strings and lists of strings: nothing here can fail to serialize.
    let inputs = serde_json::to_vec(&(unit_source, driver, toolchain, pieces));
    crate::hash::bytes_hash(&inputs.unwrap_or_default())
}

impl VerdictInputs {
    /// [`judged_by`] of these.
    pub fn judged_by(&self) -> String {
        let test = (self.unit_source.as_str(), self.driver.as_str());
        judged_by(test, &self.toolchain, &self.dependencies)
    }

    /// `variables` as a verdict records them: sorted, each name once.
    pub fn variables_of(variables: &[String]) -> Vec<String> {
        let mut out = variables.to_vec();
        out.sort();
        out.dedup();
        out
    }

    /// This verdict judged a Rust crate under another list of exported
    /// variables than `variables` (the unit's today), compared as sets: a
    /// green verdict of this kind says nothing of a variable the plan gained
    /// since. A verdict that judged no Rust (a test program checked C
    /// against C) never differs, so a validated test program stays valid
    /// when the plan gains a variable.
    pub fn exports_differ(&self, variables: &[String]) -> bool {
        !self.rust_crate.is_empty()
            && VerdictInputs::variables_of(&self.variables)
                != VerdictInputs::variables_of(variables)
    }
}

/// A complete oracle verdict for one unit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verdict {
    /// Envelope: always [`VERDICT_SCHEMA_NAME`].
    pub schema: String,
    /// Envelope version.
    pub schema_version: u64,
    /// Unit id this verdict is bound to.
    pub unit: String,
    /// True iff every check passed.
    pub green: bool,
    /// What was tested.
    pub inputs: VerdictInputs,
    /// Individual check outcomes.
    pub checks: Vec<Check>,
    /// Made by a judge that asks the C before it blames the Rust for a
    /// failure with the memory checker on (since 2026-12-22): such a failure
    /// is then the Rust's, whatever the words say of the C beside it
    /// ([`crate::not_judged::withdraw`]). Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub c_asked_first: bool,
}

impl Verdict {
    /// Build a verdict; `green` is derived from the checks.
    pub fn new(unit: impl Into<String>, inputs: VerdictInputs, checks: Vec<Check>) -> Verdict {
        let green = !checks.is_empty() && checks.iter().all(|c| c.passed);
        Verdict {
            schema: VERDICT_SCHEMA_NAME.to_string(),
            schema_version: VERDICT_SCHEMA_VERSION,
            unit: unit.into(),
            green,
            inputs,
            checks,
            c_asked_first: false,
        }
    }

    /// This verdict, held to what an `earlier` one of the same inputs found
    /// out: a result that varied once is not steady because one more check
    /// did not see it vary. When this verdict passes the check that varied
    /// there, that check stays failed, in the earlier words; only another
    /// Rust, another test program, other pieces beside it or another way of
    /// checking clears it. Runs that were only cut off are not held against
    /// either: a busy machine does it too ([`says_only_cut_off`]), and the
    /// piece's own lists say when that was seen twice in a row. Every other
    /// verdict comes back as it is.
    pub fn keeping_what_varied(self, earlier: &Verdict) -> Verdict {
        let (now, then) = (&self.inputs, &earlier.inputs);
        let same_test = now.judged_by() == then.judged_by();
        let same_rust = now.rust_crate == then.rust_crate;
        let holds = |c: &&Check| {
            let of_the_test = says_test_varies(&c.detail) && !says_only_cut_off(&c.detail);
            let of_the_rust = same_rust && says_rust_varies_for_certain(&c.detail);
            !c.passed && same_test && (of_the_test || of_the_rust)
        };
        let mut kept = self;
        for old in earlier.checks.iter().filter(holds) {
            kept = kept.with_what_an_earlier_check_saw(old.clone());
        }
        kept
    }

    /// This verdict, held to what an earlier check of its test program found
    /// ([`crate::found_to_vary`]), as [`Verdict::keeping_what_varied`] holds
    /// it to an earlier verdict.
    pub fn held_to(self, found: &crate::found_to_vary::Finding) -> Verdict {
        self.with_what_an_earlier_check_saw(Check {
            name: found.check.clone(),
            passed: false,
            detail: found.detail.clone(),
        })
    }

    /// This verdict with `seen`, a failed check of an earlier check of the
    /// same files on the same inputs, in the place of its own that passed:
    /// red, in the earlier words. One that fails that check too, in whatever
    /// words, comes back as it is.
    pub fn with_what_an_earlier_check_saw(self, mut seen: Check) -> Verdict {
        /// Said after the earlier words, once.
        const SEEN_EARLIER: &str =
            " (an earlier check of these same files found this; the last one did not see it)";
        if !seen.detail.ends_with(SEEN_EARLIER) {
            seen.detail.push_str(SEEN_EARLIER);
        }
        let mut checks = self.checks;
        match checks.iter_mut().find(|c| c.name == seen.name) {
            Some(new) if new.passed => *new = seen,
            Some(_) => return Verdict { checks, ..self },
            None => checks.push(seen),
        }
        Verdict {
            c_asked_first: self.c_asked_first,
            ..Verdict::new(self.unit, self.inputs, checks)
        }
    }

    /// Takes the checks [`Check::cut_off`] out of `checks` when another says
    /// that something is wrong: beside that they say nothing, and a repair is
    /// asked for in the same words whether or not the machine was busy.
    pub fn drop_what_says_nothing(checks: &mut Vec<Check>) {
        let cut_off = |c: &Check| c.seen_when_cut_off().is_some() || says_only_cut_off(&c.detail);
        if checks.iter().any(|c| !c.passed && !cut_off(c)) {
            checks.retain(|c| c.seen_when_cut_off().is_none());
        }
    }

    /// The failed check that says a run of the C was cut off, when this is no
    /// verdict at all: there is one, and every other check that failed did
    /// only because a run was cut off too. `None` as soon as one of them says
    /// anything else, which stands whatever was cut off beside it, and when
    /// no run of the C was: a run of the Rust that is cut off is no matter of
    /// the C's. The one rule by which cut-off runs make a check end as "could
    /// not be judged".
    ///
    /// So a Rust that was cut off beside such a C has no verdict either, and
    /// no first time is noted of it ([`crate::rust_varied`]), on purpose: when
    /// the C did not end, nothing was learned about the Rust, so nothing is
    /// held against it.
    pub fn only_cut_off(&self) -> Option<&Check> {
        self.only_cut_off_as(says_only_cut_off)
    }

    /// [`Verdict::only_cut_off`] where `cut_off` reads the words of a result
    /// that varies only because runs were cut off: of the test program with
    /// the C, or of anything else.
    fn only_cut_off_as(&self, cut_off: impl Fn(&str) -> bool) -> Option<&Check> {
        let failed = || self.checks.iter().filter(|c| !c.passed);
        let of_the_c = |c: &&Check| {
            c.seen_when_cut_off().is_some() || says_test_varies(&c.detail) && cut_off(&c.detail)
        };
        let all = failed().all(|c| of_the_c(&c) || cut_off(&c.detail));
        failed().find(of_the_c).filter(|_| all)
    }

    /// The failed check whose result is not the same on every run, when
    /// there is one: a test program that varies on the C first, since
    /// nothing said of the Rust counts then. Runs that were cut off are not
    /// that ([`says_only_cut_off`]).
    pub fn what_varies(&self) -> Option<&Check> {
        fn of_the_test(detail: &str) -> bool {
            says_test_varies(detail) && !says_only_cut_off(detail)
        }
        let failed = |says: fn(&str) -> bool| {
            self.checks
                .iter()
                .find(move |c| !c.passed && says(&c.detail))
        };
        failed(of_the_test)
            .or_else(|| failed(says_rust_varies_for_certain))
            .or_else(|| failed(says_rust_varies))
    }

    /// Write as pretty JSON (deterministic field order, trailing newline,
    /// atomic replace).
    pub fn store(&self, path: &Path) -> Result<(), Error> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Invariant(format!("serialize verdict: {e}")))?;
        text.push('\n');
        crate::ledger::write_atomic(path, text.as_bytes())
    }

    /// Load a verdict, refusing newer schema versions.
    pub fn load(path: &Path) -> Result<Verdict, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        let v: Verdict =
            serde_json::from_str(&text).map_err(|e| Error::parse(path, e.to_string()))?;
        if v.schema != VERDICT_SCHEMA_NAME {
            return Err(Error::parse(path, "not a ruharness-verdict file"));
        }
        if v.schema_version > VERDICT_SCHEMA_VERSION {
            return Err(Error::SchemaTooNew {
                path: path.into(),
                found: v.schema_version,
                supported: VERDICT_SCHEMA_VERSION,
            });
        }
        Ok(v)
    }

    /// Render the human-readable markdown view (no timestamps — run logs with
    /// wall-clock time belong in the gitignored build dir).
    pub fn render_md(&self) -> String {
        let mut md = format!(
            "# Oracle verdict — {}\n\nVerdict: **{}**\n\nInputs tested:\n- unit_source: `{}`\n- rust_crate: `{}`\n- driver: `{}`\n- toolchain: {}\n",
            self.unit,
            if self.green { "GREEN" } else { "RED" },
            self.inputs.unit_source,
            self.inputs.rust_crate,
            self.inputs.driver,
            self.inputs.toolchain.join("; "),
        );
        for dep in &self.inputs.dependencies {
            md.push_str(&format!(
                "- dependency: {} ({}) `{}`\n",
                dep.unit,
                match dep.kind {
                    crate::deps::DependencyKind::C => "c",
                    crate::deps::DependencyKind::Rust => "rust",
                },
                dep.digest
            ));
        }
        for name in &self.inputs.variables {
            md.push_str(&format!("- exported variable: `{name}`\n"));
        }
        if !self.inputs.features.is_empty() {
            md.push_str(&format!(
                "- features: `{}`\n- program: `{}`\n",
                self.inputs.features, self.inputs.program
            ));
            for skipped in &self.inputs.features_skipped {
                md.push_str(&format!("- feature scenario skipped: {skipped}\n"));
            }
        }
        md.push_str("\nChecks:\n");
        for c in &self.checks {
            md.push_str(&format!(
                "- **{}**: {} — {}\n",
                c.name,
                if c.passed { "PASS" } else { "FAIL" },
                c.detail
            ));
        }
        md
    }
}

#[cfg(test)]
mod varying_tests {
    use super::*;

    /// That the C was asked first stays with a verdict, whether or not an
    /// earlier one's varying check is put into it: an acceptance or a
    /// re-check stores the one it leaves, and a question asked after it is
    /// never taken back.
    #[test]
    fn the_mark_that_the_c_was_asked_first_is_never_lost() {
        let words = format!("{TEST_VARIES_LEAD_IN}twice");
        let varied = verdict(&[("c-abi-diff", false, &words)], "r1", "d1");
        let mut new = verdict(&[("c-abi-diff", true, "same")], "r1", "d1");
        new.c_asked_first = true;
        let kept = new.clone().keeping_what_varied(&varied);
        assert!(!kept.green && kept.c_asked_first);
        let plain = new.clone().keeping_what_varied(&new);
        assert!(plain.green && plain.c_asked_first);
    }

    fn verdict(checks: &[(&str, bool, &str)], rust: &str, driver: &str) -> Verdict {
        Verdict::new(
            "u1",
            VerdictInputs {
                driver: driver.into(),
                rust_crate: rust.into(),
                ..Default::default()
            },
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

    /// A plan may list the same linked pieces in another order: the program
    /// is the same, and so is what was seen of it.
    #[test]
    fn what_a_result_rests_on_does_not_depend_on_the_order_of_the_pieces() {
        use crate::deps::{Dependency, DependencyKind};
        let piece = |unit: &str, kind| Dependency {
            unit: unit.into(),
            kind,
            digest: format!("blake3:{unit}"),
        };
        let (a, b) = (
            piece("u-a", DependencyKind::Rust),
            piece("u-b", DependencyKind::C),
        );
        let of = |pieces: &[Dependency]| judged_by(("c", "d"), &["cc".into()], pieces);
        assert_eq!(of(&[a.clone(), b.clone()]), of(&[b.clone(), a.clone()]));
        assert_ne!(
            of(&[a.clone(), b]),
            of(&[a, piece("u-b", DependencyKind::Rust)])
        );
    }

    /// Runs of the C that were cut off make a check no verdict only where
    /// every failed check is of that kind: a fault of the Rust beside one is
    /// what the verdict says, and what varies in it.
    #[test]
    fn a_fault_beside_a_cut_off_run_is_never_lost() {
        let v = |checks: &[Check]| Verdict::new("u1", VerdictInputs::default(), checks.to_vec());
        let check = |name: &str, passed: bool, detail: &str| Check {
            name: name.into(),
            passed,
            detail: detail.into(),
        };
        let cut = |name: &str| Check::cut_off(name, "timed out after 9s");
        let passed = check("differential-driver", true, "same");
        let varies = format!("{RUST_VARIES_LEAD_IN}3 of 20 runs did not match the C");
        let varies = check("differential-driver", false, &varies);
        let wrong = check("feature:f/a", false, "exit 0 vs exit 1");

        for no_verdict in [
            v(&[passed.clone(), cut("sanitizers")]),
            v(&[cut("whole-program:text.bin"), cut("sanitizers")]),
        ] {
            let first = no_verdict.only_cut_off().expect("no verdict");
            assert_eq!(first.seen_when_cut_off(), Some("timed out after 9s"));
            assert!(!no_verdict.green && no_verdict.what_varies().is_none());
        }
        assert_eq!(v(std::slice::from_ref(&passed)).only_cut_off(), None);
        for red in [
            v(&[varies.clone(), cut("sanitizers")]),
            v(&[cut("sanitizers"), wrong]),
        ] {
            assert_eq!(red.only_cut_off(), None);
        }
        let both = v(&[varies.clone(), cut("sanitizers")]);
        assert_eq!(both.what_varies(), Some(&varies));
        let mut checks = both.checks;
        Verdict::drop_what_says_nothing(&mut checks);
        assert_eq!(checks, v(std::slice::from_ref(&varies)).checks);
        let mut nothing_else = vec![passed.clone(), cut("sanitizers")];
        Verdict::drop_what_says_nothing(&mut nothing_else);
        assert_eq!(nothing_else.len(), 2);
        // The same where an earlier harness left the words of such a run.
        let earlier = format!(
            "{TEST_VARIES_LEAD_IN}1 of 20 runs differed from the others. The first difference: \
             most runs exited 0, one run timed out (timed out after 9s)"
        );
        let both = v(&[check("sanitizers", false, &earlier), varies.clone()]);
        assert_eq!(both.what_varies(), Some(&varies));

        // A run of the Rust that was cut off is not the C's, whoever learns
        // to read its words; beside one of the C it proves nothing.
        let rust = format!(
            "{RUST_VARIES_LEAD_IN}1 of 20 runs did not match the C. One run that did not match: \
             candidate run failed: timed out after 9s"
        );
        let rust = check("differential-driver", false, &rust);
        let reads_both = |d: &str| says_only_cut_off(d) || d.ends_with("timed out after 9s");
        assert_eq!(
            v(std::slice::from_ref(&rust)).only_cut_off_as(reads_both),
            None
        );
        for of_the_c in [cut("sanitizers"), check("sanitizers", false, &earlier)] {
            let both = v(&[rust.clone(), of_the_c.clone()]);
            assert_eq!(both.only_cut_off_as(reads_both), Some(&of_the_c));
        }
        assert_eq!(
            v(&[varies, cut("sanitizers")]).only_cut_off_as(reads_both),
            None
        );
    }

    /// A result that varied once stays red on the same files, in the same
    /// words however often it is checked, and is cleared by what could have
    /// mended it: another Rust, another test program.
    #[test]
    fn one_steady_check_does_not_take_back_a_result_that_varied() {
        let words = format!("{RUST_VARIES_LEAD_IN}1 of 20 runs did not match the C");
        let steady = |rust: &str, driver: &str| {
            verdict(
                &[
                    ("symbol-set", true, "ok"),
                    ("differential-driver", true, "ok"),
                ],
                rust,
                driver,
            )
        };
        let varied = verdict(
            &[
                ("symbol-set", true, "ok"),
                ("differential-driver", false, &words),
            ],
            "r1",
            "d1",
        );
        let kept = steady("r1", "d1").keeping_what_varied(&varied);
        assert!(!kept.green);
        let said = kept.what_varies().expect("said").detail.clone();
        assert!(
            says_rust_varies(&said) && said.starts_with(&words),
            "{said}"
        );
        assert!(
            said.contains("an earlier check of these same files"),
            "{said}"
        );
        // Again, and again the same words.
        let again = steady("r1", "d1").keeping_what_varied(&kept);
        assert_eq!(again.what_varies().expect("said").detail, said);
        assert!(steady("r2", "d1").keeping_what_varied(&varied).green);
        assert!(steady("r1", "d2").keeping_what_varied(&varied).green);
        // A test program that varies is no Rust's doing: another Rust does
        // not clear it, another test program does.
        let words = format!("{TEST_VARIES_LEAD_IN}4 of 20 runs differed");
        let varied = verdict(&[("sanitizers", false, &words)], "r1", "d1");
        assert!(!steady("r2", "d1").keeping_what_varied(&varied).green);
        assert!(steady("r2", "d2").keeping_what_varied(&varied).green);
        // Not when its runs were only cut off, as a busy machine does too.
        let words = format!(
            "{TEST_VARIES_LEAD_IN}1 of 20 runs differed from the others. The first difference: \
             most runs exited 0, one run timed out (timed out after 9s)"
        );
        let cut_off = verdict(&[("sanitizers", false, &words)], "r1", "d1");
        assert!(steady("r1", "d1").keeping_what_varied(&cut_off).green);
        // An ordinary red is taken back by a green, as it always was.
        let red = verdict(
            &[("differential-driver", false, "outputs differ")],
            "r1",
            "d1",
        );
        assert!(steady("r1", "d1").keeping_what_varied(&red).green);
    }

    /// What the program printed is cut off before anyone asks how a run
    /// ended; a detail that shows no printed line is read whole.
    #[test]
    fn a_detail_is_read_up_to_the_lines_the_program_printed() {
        let whole = "candidate run failed: `drv_rs` failed (exit 3)";
        assert_eq!(before_printed_lines(whole), whole);
        let lines = "at line 1: the one printed \"timed out\", the other \"run failed\"";
        for detail in [
            format!("{O0_PRINTS_OTHERWISE} (lens 9 vs 9) {lines}"),
            format!("run 12 {ANOTHER_RUN_PRINTS_OTHERWISE} on stderr (lens 9 vs 9) {lines}"),
            format!("{TEST_VARIES_LEAD_IN}1 of 20 runs. The first difference: {lines}"),
            format!("{TEST_VARIES_LEAD_IN}1 of 20 runs. The first difference: on stderr, {lines}"),
            format!(
                "{TEST_VARIES_LEAD_IN}1 of 20 runs. The first difference: \
                 {PRINTED_OTHERWISE_THEN_STOPPED}{lines}"
            ),
            format!("{RUST_PRINTED_OTHERWISE_THEN_STOPPED}{lines}"),
        ] {
            let read = before_printed_lines(&detail);
            assert!(
                !read.contains("timed out") && !read.contains("run failed"),
                "{read}"
            );
        }
        // A run that did time out is still seen.
        let ended = format!(
            "{TEST_VARIES_LEAD_IN}1 of 20 runs. The first difference: most runs exited 0, one \
             run timed out (timed out after 5s)"
        );
        assert!(before_printed_lines(&ended).contains("timed out"));
    }

    /// A run that printed another line and then hung is certain, with the C and
    /// with the Rust: neither list reads it as merely cut off.
    #[test]
    fn a_run_stopped_after_another_line_is_certain() {
        let stopped = "at line 2: the one printed \"b\", the other \"x\"";
        let of_the_test = format!(
            "{TEST_VARIES_LEAD_IN}1 of 20 runs. The first difference: \
             {PRINTED_OTHERWISE_THEN_STOPPED}{stopped} (timed out after 9s)"
        );
        assert!(says_test_varies(&of_the_test) && !says_only_cut_off(&of_the_test));
        let of_the_rust = format!(
            "{RUST_VARIES_LEAD_IN}1 of 20 runs.{ONE_RUN_THAT_DID_NOT_MATCH}candidate run failed: \
             {RUST_PRINTED_OTHERWISE_THEN_STOPPED}{stopped}; timed out after 9s"
        );
        assert!(says_rust_varies_for_certain(&of_the_rust));
        assert!(!says_rust_only_cut_off(&of_the_rust));
    }

    #[test]
    fn a_test_program_that_prints_otherwise_is_told_by_its_first_words() {
        assert!(says_test_prints_otherwise(&format!(
            "{O0_PRINTS_OTHERWISE} (lens 1 vs 1)"
        )));
        assert!(!says_test_changes_from_run_to_run(&format!(
            "{O0_PRINTS_OTHERWISE} (lens 1 vs 1)"
        )));
        for run in [ANOTHER_RUN_PRINTS_OTHERWISE, ANOTHER_RUN_LEFT_OTHERWISE] {
            let words = format!("run 3 {run} (lens 1 vs 1)");
            assert!(says_test_prints_otherwise(&words) && !says_test_varies(&words));
            assert!(says_test_changes_from_run_to_run(&words), "{words}");
        }
        assert!(says_test_changes_from_run_to_run(&format!(
            "{TEST_VARIES_LEAD_IN}1 of 20 runs"
        )));
        for other in [
            "run 3 failed: timed out after 5s",
            "the -O0 build failed: x.c:1: the -O0 build prints something else than -O2",
            "run away: run 2 printed something else than run 1",
        ] {
            assert!(!says_test_prints_otherwise(other), "{other}");
        }
    }
}
