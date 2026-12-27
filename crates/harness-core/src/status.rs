//! The per-unit staleness report behind `harness state status`
//! (docs/SCHEMAS.md "CLI contract"; docs/CLI-HARDENING.md §4): one struct
//! that the human line, the `--json` `unit` event, the review cockpit and
//! the MCP bridge all render from, so the four hash comparisons and the
//! contradiction rule live in exactly one place.

use crate::attempts;
use crate::error::Error;
use crate::hash;
use crate::ledger::{Holder, Ledger, WriterLock};
use crate::plan::{Plan, Unit, UnitStatus};
use crate::verdict::Verdict;
use crate::TargetContext;
use serde::Serialize;

mod whole_checks;
pub(crate) use whole_checks::{from_where, real_inputs_changed, suites_unreadable, UNREADABLE};
pub use whole_checks::{
    holds_the_write_back, own_tests_lines, own_tests_said, real_inputs_line, real_inputs_said,
    real_inputs_stand, whole_check_lines, HeldBack, Said, Worth,
};

/// Whether a unit's latest verdict exists and could be read.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum VerdictState {
    /// `oracle-latest.json` loaded.
    Present,
    /// No verdict yet.
    Missing,
    /// A verdict file that does not parse (corrupt?).
    Unreadable,
}

/// The latest verdict, as far as staleness is concerned.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VerdictReport {
    /// Whether it exists and reads.
    pub state: VerdictState,
    /// Its colour (present only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub green: Option<bool>,
    /// Which of its inputs no longer match the tree: `source`, `rust-crate`,
    /// `driver` (or [`DRIVER_MISSING`]), `exports`, `configuration`,
    /// `dependencies` (a piece it is checked with changed, or its accepted
    /// Rust replaced its C — docs/BEYOND-LEAVES-DESIGN.md §4), [`ONE_RUN`]
    /// (present only; empty = fresh). [`stale_words`] says each in words.
    pub stale: Vec<String>,
}

/// The start of the toolchain entry a file-list verdict records for its
/// configuration ([`configuration_entry`]).
pub const CONFIGURATION_ENTRY_PREFIX: &str = "configuration: ";

/// The toolchain entry a file-list target's verdict of `unit` records for
/// the configuration it was built under (the 2026-10-08 triage, decisions 5
/// and 12): `configuration: <name> <blake3 of the flags, then each of the
/// unit's listed files with its include folders>`, every path in its
/// resolved form (as a scan records it: `-Ix/` and `-Ix` are one flag), so
/// a file added to the tool or a cosmetic spelling stales no verdict.
/// `None` for the folder form, whose verdicts carry no such entry (they
/// stay byte for byte). A verdict whose entry differs from this one is
/// stale: a changed `-D` can change a struct's layout under the verified
/// Rust. (A header the unit reaches is the `source` digest's.)
pub fn configuration_entry(ctx: &TargetContext, unit: &Unit) -> Option<String> {
    let crate::config::Form::FileList(_) = &ctx.config.target.form else {
        return None;
    };
    configuration_entry_with(
        ctx,
        crate::sources::Resolver::of(ctx).ok().flatten().as_ref(),
        unit,
    )
}

/// [`configuration_entry`] with the target's include rule already made
/// (`resolver`: what [`crate::sources::Resolver::of`] gives, `None` when
/// it refuses), for a reading of every piece.
pub fn configuration_entry_with(
    ctx: &TargetContext,
    resolver: Option<&crate::sources::Resolver>,
    unit: &Unit,
) -> Option<String> {
    let crate::config::Form::FileList(list) = &ctx.config.target.form else {
        return None;
    };
    let mut bytes: Vec<u8> = Vec::new();
    let mut field = |s: &str| {
        bytes.extend_from_slice(s.as_bytes());
        bytes.push(0);
    };
    field("flags");
    let flags = match resolver {
        Some(resolver) => resolver.resolved_flags(&list.configuration.flags),
        None => list.configuration.flags.clone(),
    };
    for flag in &flags {
        field(flag);
    }
    // The unit's files as the plan names them (root-relative, as a scan
    // records them, which the resolver's listed paths are): only those
    // are taken from the list.
    let files: Vec<(&String, &Vec<String>)> = match resolver {
        Some(resolver) => resolver
            .listed()
            .iter()
            .map(|f| (&f.path, &f.include_dirs))
            .collect(),
        None => list
            .files
            .iter()
            .map(|f| (&f.path, &f.include_dirs))
            .collect(),
    };
    let mut own: Vec<(&String, &Vec<String>)> = files
        .into_iter()
        .filter(|(path, _)| unit.files.contains(path))
        .collect();
    own.sort();
    own.dedup();
    for (path, dirs) in own {
        field("file");
        field(path);
        for dir in dirs {
            field(dir);
        }
    }
    Some(format!(
        "{CONFIGURATION_ENTRY_PREFIX}{} {}",
        crate::text::safe_line(&list.configuration.name),
        hash::bytes_hash(&bytes)
    ))
}

/// One recorded migrate attempt, for the list a client shows.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AttemptSummary {
    /// The attempt id.
    pub id: String,
    /// Provider kind it ran under.
    pub provider_kind: String,
    /// Its outcome.
    pub outcome: String,
    /// Bound to the CURRENT unit source (the R-5 provenance rule).
    pub bound: bool,
    /// `speed` when its note was written by the harness from the Speed
    /// measurement (`harness migrate --steer-speed`), `worth-knowing` when
    /// from what is worth knowing of the Rust (`--steer-worth-knowing`);
    /// omitted otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_by: Option<String>,
    /// Its last answer got no verdict and is kept ([`crate::not_judged`]):
    /// the command that judges it, or the one that sets it aside when none
    /// judges it any more. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// The same in words ([`crate::waiting::WaitingTry::kept_way`]).
    #[serde(skip)]
    pub kept_way: Option<String>,
    /// Its question was left where it is once another try took its place:
    /// said in place of its outcome, which is still `in-progress`.
    #[serde(skip)]
    pub left: Option<crate::waiting::Left>,
}

/// One of a piece's tries that nothing waits for, and what is still to be
/// known of it ([`UnitReport::tries_left`]).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TryLeft {
    /// The try.
    pub attempt: String,
    /// What became of its question or its answer.
    pub words: String,
}

/// How a try whose note the harness wrote from the Speed measurement is
/// described where its note is (`state status`, the chat's read).
pub const SPEED_NOTE_WORDS: &str = "note written from the Speed measurement";

/// How a try whose note the harness wrote from what is worth knowing of the
/// Rust is described where its note is (`state status`).
pub const WORTH_KNOWING_NOTE_WORDS: &str = "note written from what is worth knowing";

/// The mark of an attempt that repairs one whose result varied
/// ([`attempts::NOTE_BY_VARIES`]).
pub const VARIES_NOTE_WORDS: &str = "a repair: its result was not the same on every run";

/// The mark of an attempt that repairs a test program which prints something
/// else with the memory checker on ([`attempts::NOTE_BY_MEMORY_CHECKER`]).
pub const MEMORY_CHECKER_NOTE_WORDS: &str =
    "a repair: it printed something else with the memory checker on";

/// Everything `harness state status` knows about one unit.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UnitReport {
    /// The unit id.
    pub id: String,
    /// Plan status (`planned`, `in-progress`, `verified`, `merged`, …).
    pub status: String,
    /// The plan's `source_hash` still matches the tree.
    pub source_fresh: bool,
    /// The latest verdict.
    pub verdict: VerdictReport,
    /// Status and verdict evidence disagree (a done-claiming status without
    /// fresh green evidence, or fresh green evidence the status never
    /// absorbed) — and no writer is at work.
    pub contradiction: bool,
    /// A LIVE writer holds the ledger and the unit looked inconsistent: the
    /// verdict+status pair is being written right now
    /// (docs/CLI-HARDENING.md §1). Reported INSTEAD of `contradiction`; a
    /// dead holder's leftover line is ignored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_in_flight: Option<Holder>,
    /// A promotion of this unit was interrupted and no live writer is at
    /// work: the attempt id of its `.promote-<id>/` marker, or `legacy` for a
    /// bare `.<crate>.prev` (docs/TUI-DESIGN.md §2). The next writing command
    /// (`verify`, `migrate`, `promote`, `override`) recovers it by evidence;
    /// until then the unit is reported this way INSTEAD of `contradiction`.
    /// One that is no piece ([`UnitReport::no_piece`]) keeps it: those
    /// commands refuse it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub promotion_interrupted: Option<String>,
    /// The unit's recorded migrate attempts.
    pub attempts: Vec<AttemptSummary>,
    /// How its verdict covers today's features (docs/FEATURES-DESIGN.md §3):
    /// absent without a features file or without a verdict. A marker, never
    /// part of `stale` or `contradiction`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub features: Option<crate::features::Coverage>,
    /// The verdict was written before the person adopted this folder
    /// ([`crate::adopt::made_before_adoption`]): made elsewhere until
    /// `harness verify` runs it here. A marker, never part of `stale` or
    /// `contradiction`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub made_elsewhere: bool,
    /// The linked folder its verdict is behind
    /// ([`crate::adopt::linked_folder`]), from the project's folder: then no
    /// check of it here reads as made here ([`UnitReport::linked_words`]).
    /// Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_folder: Option<String>,
    /// Its newest check ended with no verdict ([`crate::not_judged`]): when,
    /// why, and which pieces have a part in it. Then [`NOT_JUDGED`] is in
    /// `stale`. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_judged: Option<crate::not_judged::Recheck>,
    /// Its last check is red, and all that was wrong is that runs of its Rust
    /// were cut off, which is not held against it yet
    /// ([`crate::rust_varied::only_to_check_again`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rust_only_cut_off: bool,
    /// The pieces it calls whose code, or whose form (C or accepted Rust),
    /// differs from what its verdict was built with, in the plan's
    /// execution order: why `dependencies` is in `stale`
    /// (docs/BEYOND-LEAVES-DESIGN.md §4). Empty when it is not, or when
    /// today's list cannot be computed (a broken plan). By unit id; a file
    /// that changed, and that the harness cut into parts since, is one entry
    /// ([`crate::deps::changed_since`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_callees: Vec<String>,
    /// Its C is one part of a file the harness cut, and that part is out of
    /// date: why, and what to do ([`crate::cut::part_out_of_date`]). Said in
    /// place of "its C changed": the person did not edit that C.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_out_of_date: Option<crate::cut::PartOutOfDate>,
    /// The files the harness cut into parts, when the program is not the one
    /// its features were last checked on: a cut can be all that is behind
    /// that, once ([`UnitReport::recheck_words`]).
    #[serde(skip)]
    pub files_cut: Vec<String>,
    /// The piece defines the program's `main`: it moves last, when every
    /// other piece is in Rust ([`crate::program`]), which its line says
    /// while it is not accepted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub holds_main: bool,
    /// The plan keeps it, set aside, and it is no piece of the program: why,
    /// in words ([`crate::program::no_piece`]). Its line says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_piece: Option<String>,
    /// The plan keeps it, set aside, and no command can move it although it
    /// is a piece still C: why, in words ([`crate::program::stands_still`]).
    /// Its line says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stands_still: Option<String>,
    /// Beside [`UnitReport::no_piece`], how it comes back
    /// ([`crate::program::way_back`]); beside [`UnitReport::stands_still`],
    /// what a person can do ([`crate::program::StandsStill::way_on`]). Said on
    /// a line of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub way_on: Option<String>,
    /// The piece stays C for lack of a test program ([`no_test_possible`]):
    /// asked for one, the model answered that none can check it. Its line
    /// says so; it is not counted among the pieces that can move.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_test_possible: bool,
    /// The piece reads a stream it is handed and has no file grant (the
    /// stream allowance, [`crate::grants::DriverGrant::Streams`]), and its
    /// test program's recorded check was made before a test program could
    /// make a stream ([`crate::driver::DriverValidation::made_streams_in_memory`]
    /// false): that test program never handed it one, so it is out of date
    /// and is made again before the Rust. Its line says so
    /// ([`UnitReport::test_program_leaning`], [`MADE_BEFORE_STREAMS`]). A
    /// marker, never part of
    /// `stale` or `contradiction`; false for every other piece.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub test_program_before_streams: bool,
    /// The person allowed the piece to handle signals, and the recorded
    /// check of its test program was made before: it looked at none of them
    /// ([`crate::driver::DriverValidation::looked_at_signals`] is false), so
    /// it is out of date and is asked for again. A marker as the one above:
    /// the line says it once, in [`Self::test_program_leaning`]'s words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub test_program_before_signals: bool,
    /// The recorded check of its test program does not count today (it is of
    /// other C, another test program or other linked pieces, did not pass,
    /// or rests on what no longer stands): why, and the way out, from the
    /// one function everyone asks ([`crate::test_program::check`]). A marker
    /// as the one above; omitted for every other piece.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_program_leaning: Option<crate::ruled_out::Leaning>,
    /// The check of its test program counts, and its strength could not be
    /// measured, or not for all of its code: why
    /// ([`crate::test_program::Unmeasured`]). Said, and nothing is asked
    /// for. Omitted for every other piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_program_unmeasured: Option<crate::test_program::Unmeasured>,
    /// The check of its test program counts, and in its newest measure some
    /// runs did not end in time ([`crate::test_program::Check::not_ended`]):
    /// a note, with the command that measures again. Omitted for every other
    /// piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_program_not_ended: Option<String>,
    /// Its tries that nothing waits for and that never finished: one nobody
    /// answered, once another try took its place
    /// ([`crate::waiting::left_of`]), and, while the piece is not in Rust, an
    /// answer nobody judged that a later try went past
    /// ([`crate::waiting::passed_over`]), with the command that judges it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tries_left: Vec<TryLeft>,
    /// What its C does that its Rust may do only with the person's yes, one
    /// line each ([`crate::allowed::status_lines`]): what waits and the
    /// command that asks, or what was allowed and what the checks do not see
    /// of it. Omitted for every other piece.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
}

/// Why the check of a test program made before a test program could make a
/// stream to hand its piece does not count
/// ([`UnitReport::test_program_before_streams`]).
pub const MADE_BEFORE_STREAMS: &str = "made before test programs could make streams";

/// Why the check of a test program made before the person allowed its piece
/// to handle signals does not count
/// ([`UnitReport::test_program_before_signals`]).
pub const MADE_BEFORE_SIGNALS: &str = "made before signals were compared";

/// What the line says of a verdict made when a piece the unit is checked
/// with (a piece it calls, or one its C needs for a variable or a function,
/// linked as the program stands) was other than it is now.
pub const CHECKED_WITH_CHANGED: &str = "a piece it is checked with changed";

/// The reason in [`VerdictReport::stale`] of a green verdict of a piece
/// whose test program runs threads, made when the judge ran each build once
/// ([`crate::threads::accepted_on_one_run`]). A re-check needs no model.
pub const ONE_RUN: &str = "single-run";

/// [`ONE_RUN`] in words.
pub const ONE_RUN_WORDS: &str = "its test program runs threads and was run only once, where the \
                                 judge now runs it many times";

/// The reason in [`VerdictReport::stale`] of a verdict whose builds with
/// the memory checker were given other switches than
/// [`crate::memory_checker::SETTING`] gives today. A re-check needs no model.
pub const MEMORY_CHECKER: &str = "memory-checker";

/// [`MEMORY_CHECKER`] in words.
pub const MEMORY_CHECKER_WORDS: &str = "the C is given other switches with the memory checker on \
                                        than when it was checked (memory_checker_defines)";

/// The reason in [`VerdictReport::stale`] of a verdict made when
/// [`crate::file_names::SETTING`] was other than it is today: what `__FILE__`
/// is in the C was something else. A re-check needs no model.
pub const FILE_PATHS: &str = "file-paths";

/// [`FILE_PATHS`] in words.
pub const FILE_PATHS_WORDS: &str = "__FILE__ is given to the C another way than when it was \
                                    checked (full_file_paths)";

/// The reason in [`VerdictReport::stale`] of a verdict that is not of the
/// piece's newest check: that one ended with none ([`crate::not_judged`]).
/// Neither green nor red, so nothing changes for its Rust, but the piece is
/// not current.
pub const NOT_JUDGED: &str = "not-judged";

/// [`NOT_JUDGED`] in words; which pieces have a part in it, and what to do,
/// are [`crate::not_judged::Recheck`]'s.
pub const NOT_JUDGED_WORDS: &str = "its newest check ended with no verdict on it";

/// The reason in [`VerdictReport::stale`] of a verdict whose test program
/// is no longer there: a re-check has nothing to run.
pub const DRIVER_MISSING: &str = "driver-missing";

/// A reason of [`VerdictReport::stale`] in plain words; one this harness
/// does not know, as it is.
pub fn stale_words(reason: &str) -> &str {
    match reason {
        "source" => "its C changed since it was last checked",
        "rust-crate" => "its Rust is not the Rust that was checked",
        "driver" => "its test program was replaced since it was last checked",
        DRIVER_MISSING => "its test program is no longer there",
        "exports" => {
            "the plan's list of the shared variables it must define changed since it was \
                      last checked"
        }
        "configuration" => "how the program is built changed since it was last checked",
        "dependencies" => CHECKED_WITH_CHANGED,
        ONE_RUN => ONE_RUN_WORDS,
        MEMORY_CHECKER => MEMORY_CHECKER_WORDS,
        FILE_PATHS => FILE_PATHS_WORDS,
        NOT_JUDGED => NOT_JUDGED_WORDS,
        other => other,
    }
}

/// The reasons a re-check clears with no model and nothing for a person to
/// put right first. Not among them: Rust that is not the Rust that was
/// checked (whether it is wanted is the person's to say), and a test
/// program that is gone.
const RECHECK_CLEARS: [&str; 9] = [
    "source",
    "driver",
    "exports",
    "configuration",
    "dependencies",
    ONE_RUN,
    MEMORY_CHECKER,
    FILE_PATHS,
    NOT_JUDGED,
];

/// What the line says after the status of the piece holding `main`, while
/// it is not accepted.
pub const HOLDS_MAIN_WORDS: &str = "holds main — moves last, when every other piece is in Rust";

/// What follows [`UnitReport::no_piece`] and a comma, where it is
/// said of a unit that a run or the status names.
pub const NO_PIECE_WORDS: &str = "so it is no piece of the program";

/// What the program line ends with when every piece, the one holding
/// `main` too, is in Rust ([`program_line`]).
pub const BUILDS_WITH_CARGO_WORDS: &str = "it builds with cargo alone";

/// What the line says after the status of a piece that stays C for lack of
/// a test program ([`no_test_possible`]).
pub const NO_TEST_POSSIBLE_WORDS: &str =
    "stays C — asked for its test program, the model answered that none can check it";

/// What the program line says of a piece that stays C for lack of a test
/// program, after its id.
pub const NO_TEST_POSSIBLE_PROGRAM_WORDS: &str = "has no test program that can check it";

/// The one sentence a piece that stays C for lack of a test program is
/// refused Migrate with — by `harness migrate`, by the chat's ask, and as
/// its `stays_c` for an agent — in the style of
/// [`crate::grants::cannot_move_refusal`]. Asking for its test program
/// again stays allowed: it is the way out.
pub fn no_test_possible_refusal(id: &str) -> String {
    format!(
        "{id} stays in C for now: asked for its test program, the model answered that none can \
         check it — nothing else is affected (to ask again: harness gen-driver {id})"
    )
}

/// The unit has a test program today, by the facts the cockpit's "no test
/// program" reads: a `[unit.oracle]` of the differential kind naming a
/// driver and a crate, and that driver file present under the target root
/// (`root`). A generated driver out of date still counts: it is there.
pub fn test_program_present(root: &std::path::Path, unit: &Unit) -> bool {
    let complete = unit.oracle_kind() == Some("c-abi-differential")
        && unit.oracle_param_str("rust_crate").is_some();
    complete
        && unit
            .oracle_param_str("driver")
            .is_some_and(|rel| root.join(rel).exists())
}

/// The newest of a unit's driver attempts ([`attempts::newest`]). `None`
/// without any.
pub fn newest_driver_attempt<'a>(
    _: &Ledger,
    records: &'a [attempts::AttemptRecord],
) -> Option<&'a attempts::AttemptRecord> {
    attempts::newest(records, |_| true, |_| true)
}

/// The newest of `unit`'s driver attempts made for its C as it is today: one
/// made for other C says nothing about it.
pub fn newest_on_todays_c<'a>(
    unit: &Unit,
    records: &'a [attempts::AttemptRecord],
) -> Option<&'a attempts::AttemptRecord> {
    let today = |a: &attempts::AttemptRecord| {
        !unit.source_hash.is_empty() && a.unit_source == unit.source_hash
    };
    attempts::newest(records, today, |_| true)
}

/// The ids of the other pieces `unit`'s test program links today
/// ([`crate::deps::transitive`] under `plan`, in its order) — what a driver
/// attempt records as its `linked`. `None` when it cannot be worked out (an
/// invalid plan). The plan is not consulted for a unit that neither
/// depends on nor needs anything: that list is empty.
pub fn linked_ids(plan: &Plan, unit: &Unit) -> Option<Vec<String>> {
    crate::deps::transitive(plan, unit)
        .ok()
        .map(|units| units.into_iter().map(|u| u.id.clone()).collect())
}

/// The unit stays C for lack of a test program: it is `pending`, does not
/// hold `main` (that state wins), has no test program today
/// (`test_program`, see [`test_program_present`]), none of its driver
/// attempts (`driver_attempts`) is in progress (a waiting question wins),
/// and the newest of them made for today's C ([`newest_on_todays_c`]: its
/// `unit_source` is the plan's `source_hash`) ended `blocked` with the
/// test linked as it is linked today (its `linked` is `linked_now`, see
/// [`linked_ids`]; `None`, not known, binds nothing): the model, asked for
/// its test program, answered that none can check it. That answer binds
/// only when it was the model's first (the try has at most one turn: no
/// check had refused anything) or the try was checked by today's rules (its
/// `driver_rules` is [`crate::driver::DRIVER_RULES`]): an answer given
/// after the check refused its test programs under older rules may have
/// been about those rules, not the piece. Read from what is recorded, never
/// written: once the C changes, the plan gives the piece other pieces to
/// link with, the rules change under a later answer, or a test program
/// appears, it is an ordinary piece again. (A record from before `linked`
/// existed reads as linked with nothing: it holds only while the piece's
/// test links nothing else.)
pub fn no_test_possible(
    unit: &Unit,
    test_program: bool,
    driver_attempts: &[attempts::AttemptRecord],
    linked_now: Option<&[String]>,
) -> bool {
    blocked_on_today(unit, test_program, driver_attempts, || {
        linked_now.map(<[String]>::to_vec)
    })
}

/// [`no_test_possible`] with today's link worked out (`linked_now`) only
/// when everything else already says yes: a refresh asks it of every piece,
/// and only a blocked one needs it.
fn blocked_on_today(
    unit: &Unit,
    test_program: bool,
    driver_attempts: &[attempts::AttemptRecord],
    linked_now: impl FnOnce() -> Option<Vec<String>>,
) -> bool {
    unit.status == UnitStatus::Pending
        && !unit.holds_main()
        && !test_program
        && !driver_attempts.iter().any(|a| a.outcome == "in-progress")
        && newest_on_todays_c(unit, driver_attempts).is_some_and(|a| {
            a.outcome == "blocked"
                && (a.turns.len() <= 1 || a.driver_rules == crate::driver::DRIVER_RULES)
                && linked_now().is_some_and(|now| now == a.linked)
        })
}

/// [`no_test_possible`] from the ledger under `plan` (what the caller
/// already holds): the unit's driver attempts read (an unreadable one reads
/// as none, as the cockpit shows it), its test program looked for under
/// the ledger's target root, and today's link worked out from `plan`.
pub fn no_test_possible_in(ledger: &Ledger, plan: &Plan, unit: &Unit) -> bool {
    no_test_possible_lookup(ledger, &crate::deps::Lookup::new(plan), unit)
}

/// [`no_test_possible_in`] through the reading's [`crate::deps::Lookup`].
fn no_test_possible_lookup(ledger: &Ledger, lookup: &crate::deps::Lookup<'_>, unit: &Unit) -> bool {
    let driver_attempts = attempts::load_unit_driver_attempts(ledger, &unit.id).unwrap_or_default();
    blocked_on_today(
        unit,
        test_program_present(ledger.target_root(), unit),
        &driver_attempts,
        || {
            crate::deps::transitive_in(lookup, unit)
                .ok()
                .map(|units| units.into_iter().map(|u| u.id.clone()).collect())
        },
    )
}

/// The hash of the files `unit`'s compile reads (a file list's resolver
/// closure, the 2026-10-08 triage, decision 11) as they are on disk: what
/// `verify` hashed, and what the plan recorded as the unit's `source_hash`.
fn source_on_disk(
    ctx: &TargetContext,
    facts: &crate::Facts,
    lookup: &crate::deps::Lookup<'_>,
    unit: &Unit,
) -> String {
    let closure = lookup.unit_closure(ctx, facts, &unit.files);
    lookup
        .file_set_hash_on_disk(&ctx.root, &closure)
        .unwrap_or_else(|_| "blake3:unreadable".into())
}

/// The piece stays C for lack of a test program, as `state status` means it
/// ([`UnitReport::no_test_possible`]): the model answered so
/// ([`no_test_possible_in`]), and of today's C. With the C on disk changed
/// since planning, the piece is out of date first, and counts as any other.
/// Whoever counts the pieces asks this too ([`counted_pieces`]), so no count
/// can differ from the status' own. The C on disk is read only for a unit so
/// answered. Without `facts` which files to read is not known: the answer
/// then stands as if the C had not changed.
fn stays_c_for_no_test(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: Option<&crate::Facts>,
    lookup: &crate::deps::Lookup<'_>,
    unit: &Unit,
) -> bool {
    no_test_possible_lookup(ledger, lookup, unit)
        && facts.is_none_or(|facts| source_on_disk(ctx, facts, lookup, unit) == unit.source_hash)
}

/// [`no_test_possible_in`] for a caller that holds no plan: the plan file
/// is read only when it matters — the newest try was blocked and the unit
/// depends on or needs another piece (else its test links nothing else).
/// A plan that cannot be read binds nothing.
pub fn no_test_possible_now(ledger: &Ledger, unit: &Unit) -> bool {
    let driver_attempts = attempts::load_unit_driver_attempts(ledger, &unit.id).unwrap_or_default();
    blocked_on_today(
        unit,
        test_program_present(ledger.target_root(), unit),
        &driver_attempts,
        || match crate::deps::plan_for(ledger, unit) {
            Ok(None) => Some(Vec::new()),
            Ok(Some(plan)) => linked_ids(&plan, unit),
            Err(_) => None,
        },
    )
}

/// Longest reason [`no_test_possible_reason`] gives, in chars.
pub const NO_TEST_REASON_MAX: usize = 1200;

/// The model's own reason for a piece that stays C for lack of a test
/// program: the words inside the first `<blocked>…</blocked>` of the reply
/// recorded for the last turn of the newest driver attempt
/// ([`newest_on_todays_c`]), runs of white space made one space, cut at
/// [`NO_TEST_REASON_MAX`] chars. `None` when that attempt did not end
/// `blocked`, or its reply cannot be read or holds no such words: the
/// reason is an explanation shown to a person, never evidence.
pub fn no_test_possible_reason(ledger: &Ledger, unit: &Unit) -> Option<String> {
    let driver_attempts = attempts::load_unit_driver_attempts(ledger, &unit.id).ok()?;
    attempt_blocked_reason(ledger, newest_on_todays_c(unit, &driver_attempts)?)
}

/// The model's own reason for a try that ended `blocked` (of either
/// stage): [`blocked_words`] of the reply recorded for its last turn.
/// `None` when it did not end `blocked`, or its reply cannot be read or
/// holds no such words.
pub fn attempt_blocked_reason(ledger: &Ledger, record: &attempts::AttemptRecord) -> Option<String> {
    if record.outcome != "blocked" {
        return None;
    }
    let key = &record.turns.last()?.request_key;
    let dir = crate::waiting::traces_dir(ledger, record);
    let (_, reply) = crate::traces::load_recorded(&dir, key).ok()?;
    blocked_words(&reply.text)
}

/// The words inside the first `<blocked>…</blocked>` of `reply` (to its end
/// when the closing tag is missing), white space collapsed, cut at
/// [`NO_TEST_REASON_MAX`] chars; `None` when there are none. The cockpit
/// shows a blocked try's reason with it (a speed try the model would not
/// write, docs/SPEED-BUDGET-DESIGN.md §4).
pub fn blocked_words(reply: &str) -> Option<String> {
    let (_, after) = reply.split_once("<blocked>")?;
    let inside = after
        .split_once("</blocked>")
        .map_or(after, |(inside, _)| inside);
    let words = inside.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return None;
    }
    Some(if words.chars().count() > NO_TEST_REASON_MAX {
        let cut: String = words.chars().take(NO_TEST_REASON_MAX).collect();
        format!("{cut}…")
    } else {
        words
    })
}

impl UnitReport {
    /// The verdict is present, green and fresh.
    pub fn fresh_green(&self) -> bool {
        self.verdict.state == VerdictState::Present
            && self.verdict.green == Some(true)
            && self.verdict.stale.is_empty()
    }

    /// Its verdict is out of date only because a piece it is checked with
    /// changed.
    pub fn only_callees_changed(&self) -> bool {
        self.verdict.state == VerdictState::Present
            && !self.verdict.stale.is_empty()
            && self.verdict.stale.iter().all(|s| s == "dependencies")
    }

    /// Its verdict is out of date only for reasons a re-check clears without
    /// any model, and that nobody has to put right first
    /// ([`RECHECK_CLEARS`]): its test program was replaced, its C changed and
    /// the plan was made again on it, a piece it is checked with changed, and
    /// the like. Until 2026-12-21 a replaced test program was not one of
    /// them: `verify --behind` said there was nothing to do.
    pub fn only_a_recheck_is_due(&self) -> bool {
        self.verdict.state == VerdictState::Present
            && self.source_fresh
            && self.part_out_of_date.is_none()
            && !self.verdict.stale.is_empty()
            && (self.verdict.stale.iter()).all(|s| RECHECK_CLEARS.contains(&s.as_str()))
    }

    /// [`UnitReport::only_a_recheck_is_due`], and what its Rust answers for
    /// did not change: its C, how it is built and what it must define are
    /// what they were. Such a piece still counts as in Rust while it waits
    /// for its re-check; any other is for a person to look at, and so is one
    /// whose newest check ended with no verdict: a re-check was made, and
    /// something else has to be put right first.
    pub fn a_quiet_recheck_is_due(&self) -> bool {
        self.only_a_recheck_is_due()
            && (self.verdict.stale.iter()).all(|s| {
                matches!(
                    s.as_str(),
                    "driver" | "dependencies" | ONE_RUN | MEMORY_CHECKER | FILE_PATHS
                )
            })
    }

    /// Why its verdict is out of date, every reason in words, the pieces
    /// that changed named: `its test program was replaced since it was last
    /// checked, a piece it is checked with changed (u-hash)`.
    pub fn stale_in_words(&self) -> String {
        let reasons: Vec<String> = self
            .verdict
            .stale
            .iter()
            .map(|s| match (s.as_str(), self.changed_callees.as_slice()) {
                (NOT_JUDGED, _) => (self.not_judged.as_ref())
                    .map_or_else(|| stale_words(s).to_string(), |n| n.words()),
                ("dependencies", ids) if !ids.is_empty() => format!(
                    "{CHECKED_WITH_CHANGED} ({})",
                    crate::text::safe_line(&ids.join(", "))
                ),
                (s, _) => stale_words(s).to_string(),
            })
            .collect();
        reasons.join(", ")
    }

    /// Why `harness verify --behind` takes the piece ([`needs_recheck`]):
    /// every reason its check is out of date, one a re-check alone does not
    /// clear among them (a piece whose Rust was edited is taken too when
    /// your features are behind on it), then the features.
    pub fn recheck_words(&self) -> String {
        let mut why = Vec::new();
        if self.verdict.state == VerdictState::Present && !self.verdict.stale.is_empty() {
            why.push(self.stale_in_words());
        }
        if (self.features.as_ref()).is_some_and(crate::features::Coverage::recheck_helps) {
            let mut said =
                "your features are not all checked on it as the program stands".to_string();
            if let [first, rest @ ..] = self.files_cut.as_slice() {
                let more = match rest.len() {
                    0 => String::new(),
                    1 => " and 1 other file".to_string(),
                    n => format!(" and {n} other files"),
                };
                said.push_str(&format!(
                    " (cutting {}{more} into parts can by itself ask for this, once)",
                    crate::text::safe_line(first)
                ));
            }
            why.push(said);
        }
        why.join("; ")
    }

    /// What a command that hands the program over, or calls it done, still
    /// says of the piece: that its newest check ended with no verdict and
    /// what to do, and [`Self::test_program_attention`].
    pub fn attention(&self, tool: Option<&str>) -> Option<String> {
        let not_judged =
            (self.not_judged.as_ref()).map(|n| format!("{}: {}", n.words(), n.to_do(tool)));
        let said: Vec<String> = (not_judged.into_iter())
            .chain(self.test_program_attention())
            .collect();
        (!said.is_empty()).then(|| said.join("; "))
    }

    /// That no check of it here can read as made here, and the way out
    /// ([`crate::adopt::linked_words`]), when a linked folder is why.
    pub fn linked_words(&self) -> Option<String> {
        let folder = self.linked_folder.as_ref()?;
        Some(crate::adopt::linked_words(folder, &self.id))
    }

    /// Its last verdict is green, and all that is out of date about it is
    /// that a later check ended with none.
    pub fn only_not_judged(&self) -> bool {
        self.verdict.state == VerdictState::Present
            && self.verdict.green == Some(true)
            && self.not_judged.is_some()
            && self.verdict.stale.iter().all(|s| s == NOT_JUDGED)
    }

    /// The words for a test program whose own check does not count today:
    /// why, and the command that clears it. `None` when it counts.
    pub fn test_program_words(&self) -> Option<String> {
        self.test_program_leaning
            .as_ref()
            .map(|l| format!("its test program is out of date: {}", l.words()))
    }

    /// Why no other Rust may be made or accepted for it by its test program
    /// ([`crate::test_program::Check::judges_no_new_rust`]): what `migrate`,
    /// `promote` and `override` refuse with.
    pub fn judges_no_new_rust(&self) -> Option<String> {
        crate::test_program::judges_no_new_rust(
            self.test_program_leaning.as_ref(),
            self.test_program_unmeasured.as_ref(),
        )
    }

    /// [`Self::test_program_words`], or else why its strength could not be
    /// measured, or not for all of its code: what a command that calls the
    /// program done still says of the piece.
    pub fn test_program_attention(&self) -> Option<String> {
        self.test_program_words()
            .or_else(|| self.test_program_unmeasured.as_ref().map(|u| u.words()))
    }

    /// Records that truly disagree, which no re-check alone puts right: what
    /// they say, and what to do. `None` when they agree, and when only a
    /// re-check is due ([`UnitReport::only_a_recheck_is_due`]).
    pub fn disagreement(&self, tool: Option<&str>) -> Option<(String, String)> {
        if !self.contradiction || self.only_a_recheck_is_due() {
            return None;
        }
        let id = &self.id;
        let cmd = |c: &str| crate::runtime_view::command_line(c, tool);
        let verify = cmd(&format!("verify {id}"));
        let done = matches!(self.status.as_str(), "verified" | "merged");
        let status = &self.status;
        let is = |reason: &str| self.verdict.stale.iter().any(|s| s == reason);
        Some(match self.verdict.state {
            VerdictState::Missing => (
                format!("the plan calls it {status}, but there is no record of its last check"),
                format!("`{verify}` checks it again"),
            ),
            VerdictState::Unreadable => (
                format!(
                    "the plan calls it {status}, but the record of its last check cannot be read"
                ),
                format!("`{verify}` checks it again and writes a new one"),
            ),
            VerdictState::Present if !done => (
                format!("its last check is green, but the plan calls it {status}"),
                format!("`{verify}` checks it again and puts the plan right"),
            ),
            VerdictState::Present if is(DRIVER_MISSING) => (
                format!("the plan calls it {status}, but its test program is no longer there"),
                format!(
                    "put its driver.c back (git), or `{}` asks for a new one",
                    cmd(&format!("gen-driver {id}"))
                ),
            ),
            VerdictState::Present if is("rust-crate") => (
                format!(
                    "the plan calls it {status}, but its Rust is not the Rust that was checked"
                ),
                format!("put that Rust back (git), or `{verify}` checks this one"),
            ),
            VerdictState::Present => (
                format!("the plan calls it {status}, but its last check is red"),
                format!("`{verify}` checks it again"),
            ),
        })
    }

    /// Its C is not the C the plan was made on, or is a part of a file that
    /// is no longer the one that was cut: what to do.
    fn plan_again_words(&self, tool: Option<&str>) -> Option<String> {
        if let Some(part) = &self.part_out_of_date {
            return Some(part.words());
        }
        if self.source_fresh {
            return None;
        }
        let cmd = |c: &str| crate::runtime_view::command_line(c, tool);
        Some(format!(
            "its C changed since the plan was made: `{}`, then `{}`{}",
            cmd("scan"),
            cmd("plan"),
            if matches!(self.status.as_str(), "verified" | "merged") {
                format!(", then `{}`", cmd(&format!("verify {}", self.id)))
            } else {
                String::new()
            }
        ))
    }

    /// What a piece in Rust needs that `harness verify --behind` does not do
    /// for it, each with its way out: a plan made on its C, records put
    /// right, its test program measured again. Empty when nothing does.
    pub fn needs_a_person(&self, tool: Option<&str>) -> Vec<String> {
        if !matches!(self.status.as_str(), "verified" | "merged") {
            return Vec::new();
        }
        (self.plan_again_words(tool))
            .or_else(|| {
                let (said, to_do) = self.disagreement(tool)?;
                Some(format!("{said}; {to_do}"))
            })
            .into_iter()
            .chain(self.test_program_words())
            .collect()
    }

    /// What follows the facts on the line of a piece whose records ask for
    /// something: the command that brings it up to date, or, for records
    /// that truly disagree, what they say and what to do.
    fn asks_words(&self, tool: Option<&str>) -> Option<String> {
        if let Some(words) = self.plan_again_words(tool) {
            return Some(words);
        }
        if let Some((said, to_do)) = self.disagreement(tool) {
            return Some(format!(
                "CONTRADICTION: status and verdict evidence disagree: {said}; {to_do}"
            ));
        }
        if let Some(words) = self.only_cut_off_words(tool) {
            return Some(words);
        }
        if !self.contradiction {
            return None;
        }
        // Only a re-check is due. Its test program's own check comes first:
        // that is said, with its command, just before.
        let first = match &self.test_program_leaning {
            Some(_) => "after that, ",
            None => "",
        };
        if let Some(n) = &self.not_judged {
            return Some(format!("{first}{}", n.to_do(tool)));
        }
        let verify = crate::runtime_view::command_line(&format!("verify {}", self.id), tool);
        Some(format!("{first}`{verify}` checks it again"))
    }

    /// That its last check, red, says nothing against its Rust yet, and what
    /// checks it again ([`Self::rust_only_cut_off`]).
    pub fn only_cut_off_words(&self, tool: Option<&str>) -> Option<String> {
        let verify = crate::runtime_view::command_line(&format!("verify {}", self.id), tool);
        self.rust_only_cut_off.then(|| {
            format!(
                "a run with its Rust did not end in time or could not be started, and nothing \
                 else was wrong. A busy machine does that too: `{verify}` checks it again and \
                 asks no model"
            )
        })
    }

    /// The human status line, exactly as `harness state status` prints it.
    /// `tool` is the mapped tool open, spelled into the commands.
    pub fn render_line(&self, tool: Option<&str>) -> String {
        let desc = match self.verdict.state {
            VerdictState::Present => {
                let color = if self.verdict.green == Some(true) {
                    "green"
                } else {
                    "red"
                };
                if self.verdict.stale.is_empty() {
                    format!("{color} (fresh)")
                } else {
                    format!("{color} (out of date: {})", self.stale_in_words())
                }
            }
            VerdictState::Missing => "no verdict".to_string(),
            VerdictState::Unreadable => "verdict UNREADABLE (corrupt?)".to_string(),
        };
        let tail = match &self.write_in_flight {
            Some(h) => format!(
                "  << write in flight (pid {}, `{}`) — re-check when it is done",
                h.pid, h.command
            ),
            None => match &self.promotion_interrupted {
                // Every writing command refuses a unit that is no piece
                // before it would recover anything.
                Some(id) if self.no_piece.is_some() => format!(
                    "  << promotion of {id} interrupted — left as it is while this is no piece; \
                     once it is one again, the next writing command recovers it"
                ),
                Some(id) => format!(
                    "  << promotion of {id} interrupted — the next writing command recovers it"
                ),
                None => match self.asks_words(tool) {
                    Some(words) => format!("  << {words}"),
                    None => String::new(),
                },
            },
        };
        let desc = match &self.features {
            Some(crate::features::Coverage::Behind(reasons)) => {
                format!("{desc} features=behind({})", reasons.join(", "))
            }
            // Of the last verdict, and that is not of its newest check.
            Some(crate::features::Coverage::Current) if self.not_judged.is_some() => desc,
            Some(crate::features::Coverage::Current) => format!("{desc} features=current"),
            None => desc,
        };
        let desc = if self.made_elsewhere {
            format!("{desc} made-elsewhere")
        } else {
            desc
        };
        let desc = match &self.test_program_leaning {
            Some(l) => format!("{desc} test-program=out-of-date({})", l.words()),
            None => desc,
        };
        let desc = match &self.test_program_unmeasured {
            Some(u) if u.in_part => format!("{desc} test-program=measured-in-part({})", u.words()),
            Some(u) => format!("{desc} test-program=not-measured({})", u.words()),
            None => desc,
        };
        let desc = match &self.test_program_not_ended {
            Some(words) => format!("{desc} test-program=measure-did-not-end({words})"),
            None => desc,
        };
        let accepted = matches!(self.status.as_str(), "verified" | "merged");
        let main = if let Some(why) = &self.no_piece {
            format!(" {why}, {NO_PIECE_WORDS}")
        } else if let Some(why) = &self.stands_still {
            format!(" {why}")
        } else if self.holds_main && !accepted {
            format!(" {HOLDS_MAIN_WORDS}")
        } else if self.no_test_possible {
            format!(" {NO_TEST_POSSIBLE_WORDS}")
        } else {
            String::new()
        };
        format!(
            "status: {} [{}{}]{main} plan={} verdict={desc}{tail}",
            self.id,
            self.status,
            match self.not_judged {
                Some(_) => "; not judged since",
                None => "",
            },
            if self.source_fresh {
                "fresh"
            } else {
                "out-of-date"
            },
        )
    }

    /// The line under a unit set aside: how it comes back, or what a person can
    /// do ([`UnitReport::way_on`]).
    pub fn render_way_on(&self) -> Option<String> {
        self.way_on.as_ref().map(|way| format!("status:   {way}"))
    }

    /// One line for each try whose answer is kept and not judged yet: that
    /// it is, and what judges it. Then one for each try nothing waits for
    /// ([`Self::tries_left`]).
    pub fn render_kept_lines(&self) -> Vec<String> {
        (self.attempts.iter())
            .filter_map(|a| {
                let way = a.kept_way.as_ref()?;
                Some(format!(
                    "status:   the answer of {} is kept, not judged yet: {way}",
                    a.id,
                ))
            })
            .chain(
                (self.tries_left.iter()).map(|t| format!("status:   {}: {}", t.attempt, t.words)),
            )
            .collect()
    }

    /// The human attempts line (`None` when there are no attempts).
    pub fn render_attempts_line(&self) -> Option<String> {
        if self.attempts.is_empty() {
            return None;
        }
        let bound = self.attempts.iter().filter(|a| a.bound).count();
        let outcome = |a: &AttemptSummary| match a.left {
            Some(left) => left.word().to_string(),
            None => a.outcome.clone(),
        };
        let summary: Vec<String> = self
            .attempts
            .iter()
            .map(|a| match a.note_by.as_deref() {
                Some(attempts::NOTE_BY_SPEED) => format!(
                    "{}:{}:{} ({SPEED_NOTE_WORDS})",
                    a.id,
                    a.provider_kind,
                    outcome(a)
                ),
                Some(attempts::NOTE_BY_WORTH_KNOWING) => format!(
                    "{}:{}:{} ({WORTH_KNOWING_NOTE_WORDS})",
                    a.id,
                    a.provider_kind,
                    outcome(a)
                ),
                Some(attempts::NOTE_BY_VARIES) => format!(
                    "{}:{}:{} ({VARIES_NOTE_WORDS})",
                    a.id,
                    a.provider_kind,
                    outcome(a)
                ),
                Some(attempts::NOTE_BY_MEMORY_CHECKER) => format!(
                    "{}:{}:{} ({MEMORY_CHECKER_NOTE_WORDS})",
                    a.id,
                    a.provider_kind,
                    outcome(a)
                ),
                _ => format!("{}:{}:{}", a.id, a.provider_kind, outcome(a)),
            })
            .collect();
        Some(format!(
            "status:   attempts: {} ({} bound to current source) [{}]",
            self.attempts.len(),
            bound,
            summary.join(", ")
        ))
    }
}

/// Compute the report for `unit`. Detection of a contradiction or a stale
/// input is two-phase: a lock-free reader's plan-then-verdict snapshot can
/// straddle a writer's non-atomic verdict+status pair, so a first hit is
/// re-checked once from fresh reads; if it holds and a writer holds the
/// ledger, the unit is reported `write_in_flight` instead
/// (docs/CLI-HARDENING.md §1 "What a lock-free reader can see").
///
/// `features` is today's digests ([`crate::features::FeaturesNow::compute`],
/// once per read), `None` without a features file. `plan` is the plan
/// `unit` was read from (the caller's, read once for every unit): what its
/// test links today is worked out from it.
pub fn unit_report(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &crate::Facts,
    plan: &Plan,
    unit: &Unit,
    features: Option<&crate::features::FeaturesNow>,
) -> Result<UnitReport, Error> {
    unit_report_in(
        ctx,
        ledger,
        facts,
        &crate::deps::Lookup::new(plan),
        unit,
        features,
    )
}

/// [`unit_report`] for a caller that reads every piece of the plan: one
/// [`crate::deps::Lookup`] of the plan for the whole reading, so the plan is
/// walked, ordered and its pieces' digests hashed once, not once per piece.
/// The same report. (Phase two still reads the plan again, with a lookup of
/// its own.)
pub fn unit_report_in(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &crate::Facts,
    lookup: &crate::deps::Lookup<'_>,
    unit: &Unit,
    features: Option<&crate::features::FeaturesNow>,
) -> Result<UnitReport, Error> {
    let mut report = compute(ctx, ledger, facts, lookup, unit, features)?;
    if report.contradiction || !report.verdict.stale.is_empty() {
        // Phase two: the plan entry and the verdict, re-read.
        let plan = Plan::load(&ledger.plan_path())?;
        let again = match plan.units.iter().find(|u| u.id == unit.id) {
            Some(fresh_unit) => compute(
                ctx,
                ledger,
                facts,
                &crate::deps::Lookup::new(&plan),
                fresh_unit,
                features,
            )?,
            None => report.clone(),
        };
        report = again;
        if report.contradiction || !report.verdict.stale.is_empty() {
            // A holder that died without cleanup (a signal death never
            // truncates the line) is diagnostics, not a writer at work.
            if let Some(holder) = live_holder(ledger)? {
                report.contradiction = false;
                report.write_in_flight = Some(holder);
            }
        }
    }
    // An interrupted promotion (marker left behind, nobody at work) explains
    // whatever the unit looks like until the next writer recovers it.
    if report.write_in_flight.is_none() {
        if let Some(marker) = promotion_marker(ledger, unit)? {
            if live_holder(ledger)?.is_none() {
                report.contradiction = false;
                report.promotion_interrupted = Some(marker);
            }
        }
    }
    Ok(report)
}

/// The ledger's writer-lock holder, when its process is alive (a dead
/// holder's leftover line is ignored). Reads one bounded file and probes one
/// pid — cheap enough for a client to call before offering a writing act.
pub fn live_holder(ledger: &Ledger) -> Result<Option<Holder>, Error> {
    Ok(WriterLock::holder(ledger)?.filter(|h| pid_alive(h.pid)))
}

/// The attempt id of the first `.promote-<id>/` marker in the unit dir, or
/// `legacy` for a bare `.<crate>.prev` (the pre-marker protocol). Public for
/// perf, which refuses to measure a unit whose Accept was interrupted
/// (docs/PERF-DESIGN.md §3.2).
pub fn promotion_marker(ledger: &Ledger, unit: &Unit) -> Result<Option<String>, Error> {
    let dir = ledger.unit_dir(&unit.id);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(&dir, e)),
    };
    let mut markers: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|n| n.strip_prefix(".promote-"))
                .map(str::to_string)
        })
        .collect();
    markers.sort();
    if let Some(first) = markers.into_iter().next() {
        return Ok(Some(first));
    }
    let legacy = unit
        .oracle_param_str("rust_crate")
        .is_some_and(|name| dir.join(format!(".{name}.prev")).is_dir());
    Ok(legacy.then(|| "legacy".to_string()))
}

/// `kill -0 <pid>`: true while the process exists — the same unsafe-free
/// probe the oracle uses for its own process groups; it runs no target
/// code. A pid reused by an unrelated process reads as alive (the next
/// writer truncates the stale line anyway); a holder owned by another user
/// reads as dead (the ledger is single-user by design). If the probe itself
/// cannot run, assume alive: never invent a contradiction from a failed
/// probe.
fn pid_alive(pid: u32) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(true)
}

fn compute(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &crate::Facts,
    lookup: &crate::deps::Lookup<'_>,
    unit: &Unit,
    features: Option<&crate::features::FeaturesNow>,
) -> Result<UnitReport, Error> {
    let source_now = source_on_disk(ctx, facts, lookup, unit);
    let source_fresh = source_now == unit.source_hash;

    let mut coverage = None;
    let mut made_elsewhere = false;
    let mut linked_folder = None;
    let mut changed_callees = Vec::new();
    let verdict_path = ledger.verdict_latest_path(&unit.id);
    let not_judged = crate::not_judged::Recheck::of(ledger, &unit.id);
    let mut judged = None;
    let verdict = match Verdict::load(&verdict_path) {
        Ok(v) => {
            coverage = features.map(|now| now.coverage(&unit.id, &v.inputs));
            made_elsewhere = crate::adopt::made_before_adoption(&ctx.root, &verdict_path);
            linked_folder = made_elsewhere
                .then(|| crate::adopt::linked_folder(&ctx.root, &verdict_path))
                .flatten()
                .map(|f| {
                    f.strip_prefix(&ctx.root)
                        .unwrap_or(&f)
                        .display()
                        .to_string()
                });
            let mut stale: Vec<String> = Vec::new();
            if v.inputs.unit_source != source_now {
                stale.push("source".into());
            }
            if !v.inputs.rust_crate.is_empty() {
                if let Some(crate_dir) = unit.oracle_param_str("rust_crate") {
                    let dir = ledger.unit_dir(&unit.id).join(crate_dir);
                    let now = lookup.rust_digest(ctx, &dir);
                    if now != v.inputs.rust_crate {
                        stale.push("rust-crate".into());
                    }
                }
            }
            if !v.inputs.driver.is_empty() {
                if let Some(driver) = unit.oracle_param_str("driver") {
                    let path = ctx.root.join(driver);
                    let now = hash::file_hash(&path).unwrap_or_else(|_| "blake3:unreadable".into());
                    if !path.exists() {
                        stale.push(DRIVER_MISSING.into());
                    } else if now != v.inputs.driver {
                        stale.push("driver".into());
                    }
                }
            }
            // The exported variables the "same exports" check expected of
            // the Rust: a plan that gained, lost or renamed one since makes a
            // Rust-judging verdict out of date (a verdict that judged no
            // Rust never is).
            if v.inputs.exports_differ(&unit.variables) {
                stale.push("exports".into());
            }
            // The configuration a file-list verdict was built under: an
            // edited flag or folder, or a verdict that predates the entry.
            let recorded = v
                .inputs
                .toolchain
                .iter()
                .find(|t| t.starts_with(CONFIGURATION_ENTRY_PREFIX));
            if recorded.map(String::as_str)
                != configuration_entry_with(ctx, lookup.resolver(ctx), unit).as_deref()
            {
                stale.push("configuration".into());
            }
            // The pieces it calls, as the program stands today: a callee
            // whose Rust was accepted since, or whose C or Rust changed.
            let deps_now = crate::deps::as_recorded(
                ctx,
                facts,
                lookup,
                unit,
                crate::deps::Stand::AsItStands,
                &v.inputs.dependencies,
            );
            if deps_now.as_deref() != Some(v.inputs.dependencies.as_slice()) {
                stale.push("dependencies".into());
                changed_callees = crate::deps::changed_since(
                    ctx,
                    facts,
                    lookup,
                    crate::deps::Stand::AsItStands,
                    deps_now.as_deref(),
                    &v.inputs.dependencies,
                );
            }
            // A threaded piece's Rust accepted on the word of one run.
            if crate::threads::accepted_on_one_run(facts, lookup, unit, v.green, &v.inputs) {
                stale.push(ONE_RUN.into());
            }
            // The switches its builds with the memory checker were given. A
            // verdict without a test program (the piece holding `main`) made
            // no such build.
            if !v.inputs.driver.is_empty() {
                let now =
                    crate::memory_checker::Switches::of(&ctx.config).map_err(Error::InvalidPlan)?;
                if crate::memory_checker::switches_changed(&v.inputs.toolchain, &now) {
                    stale.push(MEMORY_CHECKER.into());
                }
            }
            let full = crate::file_names::full_paths(&ctx.config).map_err(Error::InvalidPlan)?;
            if crate::file_names::changed(&v.inputs.toolchain, full) {
                stale.push(FILE_PATHS.into());
            }
            if not_judged.is_some() {
                stale.push(NOT_JUDGED.into());
            }
            let green = Some(v.green);
            judged = Some(v);
            VerdictReport {
                state: VerdictState::Present,
                green,
                stale,
            }
        }
        Err(e) if e.is_not_found() => VerdictReport {
            state: VerdictState::Missing,
            green: None,
            stale: Vec::new(),
        },
        // Newer-schema refusals must surface, not read as "unreadable".
        Err(e @ Error::SchemaTooNew { .. }) => return Err(e),
        Err(_) => VerdictReport {
            state: VerdictState::Unreadable,
            green: None,
            stale: Vec::new(),
        },
    };

    // Verdicts are authoritative over plan status; flag both directions
    // (docs/SCHEMAS.md): a done-claiming status without FRESH green evidence
    // (red, or stale because crate/source/driver changed since), and fresh
    // green evidence the status never absorbed.
    let done_claimed = matches!(unit.status, UnitStatus::Verified | UnitStatus::Merged);
    let none = crate::program::no_piece(Some(facts), lookup.plan(), unit);
    let still = crate::program::stands_still(facts, lookup.plan(), unit);
    let way_on = match (&none, &still) {
        (Some(none), _) => Some(crate::program::way_back(ctx, unit, none)),
        (None, Some(still)) => Some(still.way_on(lookup.plan(), ctx)),
        (None, None) => None,
    };
    let no_piece = none.map(|n| n.words());
    let contradiction = match verdict.state {
        // No piece of the program: its records ask for nothing.
        _ if no_piece.is_some() => false,
        VerdictState::Present => {
            let green = verdict.green == Some(true);
            let fresh = verdict.stale.is_empty();
            (done_claimed && (!green || !fresh)) || (green && fresh && !done_claimed)
        }
        VerdictState::Missing | VerdictState::Unreadable => done_claimed,
    };

    let recorded = crate::allowed::Recorded::of(&ctx.root, ledger, unit, judged.as_ref());
    let red = (judged.as_ref()).filter(|v| !v.green && verdict.stale.is_empty());
    let rust_only_cut_off =
        red.zip(unit.oracle_param_str("rust_crate"))
            .is_some_and(|(v, krate)| {
                let dir = ledger.unit_dir(&unit.id).join(krate);
                let limit = ctx.config.run_limit_secs();
                // A list that cannot be read is said by the command that asks it.
                crate::rust_varied::only_to_check_again(ledger, &unit.id, &dir, v, limit)
                    .unwrap_or(false)
            });

    // Of the plan's C only: with the C changed since, the piece is out of
    // date first. A project that cannot be read says nothing here: the
    // verdict above already does.
    let test_program = (source_fresh && !unit.holds_main())
        .then(|| crate::test_program::check_now(ctx, ledger, facts, lookup, unit).ok())
        .flatten();
    let (test_program_leaning, test_program_unmeasured, test_program_not_ended) = match test_program
    {
        Some(check) => (check.out_of_date, check.unmeasured, check.not_ended),
        None => (None, None, None),
    };

    let records = attempts::load_unit_attempts(ledger, &unit.id)?;
    let tool = ctx.tool.as_deref();
    let new_test_program = (test_program_leaning.as_ref())
        .is_some_and(|l| l.comes_first(done_claimed) == crate::ruled_out::First::NewTestProgram);
    let driver_now = (records.iter().any(|r| r.outcome == "in-progress"))
        .then(|| attempts::current_binding_in(ctx, lookup, facts, unit).ok())
        .flatten()
        .map_or_else(String::new, |(_, driver)| driver);
    let mut kept: std::collections::BTreeMap<String, (String, String)> =
        crate::waiting::waiting_of(ledger, &records, &[], (&source_now, &driver_now))
            .into_iter()
            .filter(|w| w.not_judged.is_some())
            .map(|w| match new_test_program {
                true => w.after_a_new_test_program(),
                false => w,
            })
            .map(|w| {
                let command = match w.beyond {
                    None => w.goes_on_with(tool),
                    Some(_) => w.drop_with(tool),
                };
                (w.record.id.clone(), (command, w.kept_way(tool, "")))
            })
            .collect();
    let driver_records = attempts::load_unit_driver_attempts(ledger, &unit.id).unwrap_or_default();
    let left = crate::waiting::left_of(ledger, &records, &driver_records);
    // Of a try at the test program nothing is said here while it is in
    // progress, nor once another one was accepted.
    let mut tries_left: Vec<TryLeft> = (left.iter())
        .filter(|(w, left)| !w.is_driver() || *left == crate::waiting::Left::Replaced)
        .map(|(w, left)| TryLeft {
            attempt: w.record.id.clone(),
            words: left.words().to_string(),
        })
        .collect();
    if !done_claimed {
        let passed_over = crate::waiting::passed_over(ledger, &records, (&source_now, &driver_now));
        tries_left.extend(passed_over.iter().map(|w| TryLeft {
            attempt: w.record.id.clone(),
            words: format!(
                "its answer was never judged, and a later try has finished since: {}",
                w.kept_way(tool, "")
            ),
        }));
    }
    let left_of = |id: &str| {
        left.iter()
            .find(|(w, _)| w.record.id == id)
            .map(|(_, l)| *l)
    };
    let attempts = records
        .into_iter()
        .map(|a| (kept.remove(&a.id).unzip(), a))
        .map(|((kept, kept_way), a)| AttemptSummary {
            kept,
            kept_way,
            left: left_of(&a.id),
            note_by: attempts::harness_note_by(&a).map(str::to_string),
            bound: a.unit_source == source_now,
            id: a.id,
            provider_kind: a.provider_kind,
            outcome: a.outcome,
        })
        .collect();

    Ok(UnitReport {
        id: unit.id.clone(),
        status: unit.status.as_str().to_string(),
        source_fresh,
        verdict,
        contradiction,
        write_in_flight: None,
        promotion_interrupted: None,
        attempts,
        files_cut: match &coverage {
            Some(crate::features::Coverage::Behind(why)) if why.iter().any(|r| r == "program") => {
                let files: std::collections::BTreeSet<String> = (crate::cut::parts(ctx))
                    .map(|p| p.original.clone())
                    .collect();
                files.into_iter().collect()
            }
            _ => Vec::new(),
        },
        features: coverage,
        // No check of a unit that is no piece can be made here.
        made_elsewhere: made_elsewhere && no_piece.is_none(),
        linked_folder: linked_folder.filter(|_| no_piece.is_none()),
        not_judged,
        rust_only_cut_off,
        changed_callees,
        part_out_of_date: crate::cut::part_out_of_date(ctx, facts, lookup, unit),
        holds_main: unit.holds_main(),
        // A yes would count for nothing.
        permissions: match no_piece {
            Some(_) => Vec::new(),
            None => crate::allowed::status_lines(facts, unit, &recorded, |c| {
                crate::runtime_view::command_line(c, ctx.tool.as_deref())
            }),
        },
        no_piece,
        stands_still: still.map(|s| s.words()),
        way_on,
        no_test_possible: stays_c_for_no_test(ctx, ledger, Some(facts), lookup, unit),
        test_program_before_streams: test_program_before_streams(ledger, facts, unit),
        test_program_before_signals: test_program_before_signals(ledger, facts, unit),
        test_program_leaning,
        test_program_unmeasured,
        test_program_not_ended,
        tries_left,
    })
}

/// The piece has the stream allowance ([`crate::grants::DriverGrant::Streams`])
/// and a recorded check of its test program made without it
/// ([`UnitReport::test_program_before_streams`]). A record that cannot be
/// read says nothing here.
fn test_program_before_streams(ledger: &Ledger, facts: &crate::Facts, unit: &Unit) -> bool {
    crate::grants::driver_grant(facts, unit) == crate::grants::DriverGrant::Streams
        && crate::driver::DriverValidation::load(&ledger.driver_validation_path(&unit.id))
            .is_ok_and(|v| !v.made_streams_in_memory())
}

/// The person allowed the piece to handle signals, and the recorded check of
/// its test program looked at none ([`UnitReport::test_program_before_signals`]).
/// A record that cannot be read says nothing here.
fn test_program_before_signals(ledger: &Ledger, facts: &crate::Facts, unit: &Unit) -> bool {
    crate::grants::CheckedUnder::of(facts, unit).signals
        && crate::driver::DriverValidation::load(&ledger.driver_validation_path(&unit.id))
            .is_ok_and(|v| !v.looked_at_signals())
}

/// The piece is one `harness verify --behind` re-checks: its Rust is in use
/// (accepted: verified or merged, its crate present — what the program as
/// it stands links) and its verdict's coverage of today's features
/// (`report.features`, what `state status` prints as `features=behind(…)`)
/// is behind for a reason a re-check can clear
/// ([`crate::features::Coverage::recheck_helps`]). The cockpit counts the
/// same pieces with this same rule.
pub fn needs_features_recheck(ledger: &Ledger, unit: &Unit, report: &UnitReport) -> bool {
    report
        .features
        .as_ref()
        .is_some_and(crate::features::Coverage::recheck_helps)
        && crate::deps::accepted_crate(ledger, unit).is_some()
}

/// The piece is "behind": its Rust is in use and its check is not yet made
/// on the program as it stands, so `harness verify --behind` re-checks it.
/// Either the person's features are not yet checked on it
/// ([`needs_features_recheck`]), or its Rust is accepted and its verdict is
/// out of date only for what a re-check clears
/// ([`UnitReport::only_a_recheck_is_due`]) — the second needs no features
/// file; [`UnitReport::recheck_words`] says why. A red verdict counts too:
/// re-checked, it stops the pass and says so. The cockpit counts the same
/// pieces with this same rule.
pub fn needs_recheck(ledger: &Ledger, unit: &Unit, report: &UnitReport) -> bool {
    needs_features_recheck(ledger, unit, report)
        || (report.only_a_recheck_is_due() && crate::deps::accepted_crate(ledger, unit).is_some())
}

/// Whether [`program_line`] counts `unit` among the program's pieces: not a
/// blocked one, nor one that stays C for lack of a test program
/// (`no_test`). The cockpit counts with this same rule.
pub fn counts_as_piece(unit: &Unit, no_test: bool) -> bool {
    unit.status != UnitStatus::Blocked && !no_test
}

/// How many pieces [`program_line`] counts under `plan` (its "of M"), worked
/// out without the units' reports: what `harness inputs check` records beside
/// its runs, so its line and the status line name the same number (zstd,
/// 2026-12-19: one said 30 and the other 31, a blocked piece apart). `facts`:
/// the target's, `None` when they cannot be read (a piece no test program can
/// check is then left out even if its C changed since).
pub fn counted_pieces(
    ctx: &TargetContext,
    ledger: &Ledger,
    plan: &Plan,
    facts: Option<&crate::Facts>,
) -> usize {
    let lookup = crate::deps::Lookup::new(plan);
    plan.units
        .iter()
        .filter(|u| counts_as_piece(u, stays_c_for_no_test(ctx, ledger, facts, &lookup, u)))
        .count()
}

/// How many pieces of the program stay C beside those [`counted_pieces`]
/// counts: the blocked ones and those that stay C for lack of a test program,
/// less the units that are no piece of the program any more
/// ([`crate::program::no_pieces`]). 0 is what [`program_line`] asks before it
/// says the program builds with cargo alone; whoever says "all" of the counted
/// pieces asks the same.
pub fn more_stay_c(
    ctx: &TargetContext,
    ledger: &Ledger,
    plan: &Plan,
    facts: Option<&crate::Facts>,
) -> usize {
    let accounted =
        counted_pieces(ctx, ledger, plan, facts) + crate::program::no_pieces(ledger, plan).len();
    plan.units.len().saturating_sub(accounted)
}

/// The line under the units (the live proof's third gap): how much of the
/// program as it stands is Rust — "the program as it stands: 3 of 4 pieces
/// in Rust (u-lzg holds main)". A piece is in Rust when its Rust is
/// accepted (verified or merged, its crate present — what every build
/// links); blocked pieces are not counted, nor the pieces that stay C for
/// lack of a test program (`no_test`, the ids whose report says
/// [`UnitReport::no_test_possible`]), which it names: "(u-cli holds main;
/// u-bench has no test program that can check it)". The piece holding
/// `main` is named only while it is not in Rust. When every piece of the
/// program is in Rust, the one holding `main` too (none blocked, none without
/// a test program; a unit that is [`crate::program::no_piece`] apart), the
/// line names the program crate's folder relative to the project and ends
/// with [`BUILDS_WITH_CARGO_WORDS`].
pub fn program_line(ledger: &Ledger, plan: &Plan, no_test: &[String]) -> String {
    let pieces: Vec<&Unit> = plan
        .units
        .iter()
        .filter(|u| counts_as_piece(u, no_test.contains(&u.id)))
        .collect();
    let rust = pieces
        .iter()
        .filter(|u| crate::deps::accepted_crate(ledger, u).is_some())
        .count();
    let main: Vec<&str> = pieces
        .iter()
        .filter(|u| u.holds_main() && crate::deps::accepted_crate(ledger, u).is_none())
        .map(|u| u.id.as_str())
        .collect();
    let n = pieces.len();
    let mut line = format!(
        "the program as it stands: {rust} of {n} piece{} in Rust",
        if n == 1 { "" } else { "s" }
    );
    let program_crate = pieces
        .iter()
        .find(|u| u.holds_main())
        .and_then(|u| crate::deps::accepted_crate(ledger, u));
    let whole = || n + crate::program::no_pieces(ledger, plan).len() == plan.units.len();
    if let (Some(dir), true) = (program_crate, rust == n && whole()) {
        let shown = dir.strip_prefix(ledger.root()).unwrap_or(&dir);
        line.push_str(&format!(
            ", its crate in {} — {BUILDS_WITH_CARGO_WORDS}",
            shown.display()
        ));
        return line;
    }
    let mut said: Vec<String> = Vec::new();
    match main.as_slice() {
        [] => {}
        [one] => said.push(format!("{one} holds main")),
        many => said.push(format!("{} hold main", many.join(", "))),
    }
    let untestable: Vec<&str> = plan
        .units
        .iter()
        .filter(|u| u.status != UnitStatus::Blocked && no_test.contains(&u.id))
        .map(|u| u.id.as_str())
        .collect();
    for id in untestable {
        said.push(format!("{id} {NO_TEST_POSSIBLE_PROGRAM_WORDS}"));
    }
    if !said.is_empty() {
        line.push_str(&format!(" ({})", said.join("; ")));
    }
    line
}

/// The widest [`export_line`] names changed pieces up to: 100 columns with
/// `status: ` before it.
const EXPORT_LINE_COLUMNS: usize = 92;

/// The line under the program line when the program was exported
/// ([`crate::export::ExportRecord`]), in plain words: "the Rust program:
/// written to <to> on <date> UTC", then "; changed since: a, b and N more"
/// when a crate changed — as many names as keep the line within 100
/// columns, at most [`crate::export::MAX_CHANGED_NAMED`], always one — or
/// "the Rust program: was written to <to> on <date> UTC; that folder is no
/// longer there". No line without a record.
pub fn export_line(
    record: &crate::export::ExportRecord,
    state: &crate::export::ExportState,
) -> String {
    use crate::export::{ExportState, MAX_CHANGED_NAMED};
    let to = crate::text::safe_line(&record.to);
    // The record's day is UTC's, which is not always this computer's.
    let date = format!("{} UTC", crate::text::safe_line(record.date()));
    match state {
        ExportState::Written => format!("the Rust program: written to {to} on {date}"),
        ExportState::Changed { units } => {
            let line = |k: usize| {
                let named: Vec<&str> = units.iter().take(k).map(String::as_str).collect();
                let more = units.len().saturating_sub(k);
                let tail = if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                };
                format!(
                    "the Rust program: written to {to} on {date}; changed since: {}{tail}",
                    crate::text::safe_line(&named.join(", "))
                )
            };
            // As many names as fit (at most five, at least one).
            let most = units.len().clamp(1, MAX_CHANGED_NAMED);
            (1..=most)
                .rev()
                .map(line)
                .find(|l| l.chars().count() <= EXPORT_LINE_COLUMNS)
                .unwrap_or_else(|| line(1))
        }
        ExportState::Gone => format!(
            "the Rust program: was written to {to} on {date}; that folder is no longer there"
        ),
    }
}

/// [`export_line`] for `ctx` as it stands ([`crate::export::record_state`]):
/// `None` without a record, or when anything cannot be read. A record that
/// came with an adopted folder ([`crate::export::written_elsewhere`]) is
/// [`written_elsewhere_line`] instead.
pub fn export_line_now(ctx: &TargetContext) -> Option<String> {
    if crate::export::written_elsewhere(ctx) {
        let record = crate::export::load_record(&crate::ledger::Ledger::of(ctx))?;
        return Some(written_elsewhere_line(&record, ctx.tool.as_deref()));
    }
    let (record, state) = crate::export::record_state(ctx)?;
    Some(export_line(&record, &state))
}

/// The line for a write made on another computer, before the person
/// adopted this folder: "the Rust program: written to <to> on another
/// computer, before you adopted this folder; `harness export --to <folder>`
/// writes it here" (`tool`, the mapped tool open, spelled into the command
/// so it runs as printed).
pub fn written_elsewhere_line(record: &crate::export::ExportRecord, tool: Option<&str>) -> String {
    format!(
        "the Rust program: written to {} on another computer, before you adopted this folder; \
         `{}` writes it here",
        crate::text::safe_line(&record.to),
        crate::runtime_view::command_line("export --to <folder>", tool)
    )
}

/// The pieces whose entry differs between today's list (`now`, `None` when
/// it cannot be computed) and the recorded one: each once, today's order
/// first, then any the verdict linked that the plan no longer names.
pub(crate) fn changed(
    now: Option<&[crate::deps::Dependency]>,
    recorded: &[crate::deps::Dependency],
) -> Vec<String> {
    let Some(now) = now else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for d in now.iter().filter(|d| !recorded.contains(d)) {
        if !out.contains(&d.unit) {
            out.push(d.unit.clone());
        }
    }
    for d in recorded {
        if !now.iter().any(|n| n.unit == d.unit) && !out.contains(&d.unit) {
            out.push(d.unit.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plan with no units: what a unit that links nothing is read under.
    fn empty_plan() -> Plan {
        Plan::parse(std::path::Path::new("plan.toml"), "schema_version = 1\n").expect("plan")
    }

    /// A target over `root` with this `harness.toml` text.
    fn target(root: &std::path::Path, body: &str) -> TargetContext {
        let config: crate::TargetConfig = toml::from_str(&format!("{body}\n")).expect("config");
        TargetContext {
            root: root.to_path_buf(),
            ledger: root.join("migration"),
            tool: None,
            config,
        }
    }

    /// A file-list verdict records its configuration; status reads an
    /// edited flag, an edited folder, or a verdict without the entry as a
    /// stale verdict (`configuration`). A folder-form verdict has none and
    /// needs none.
    #[test]
    fn a_changed_configuration_makes_a_file_list_verdict_stale() {
        // The test process's own adoption file, never the person's.
        crate::adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-config-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        std::fs::create_dir_all(root.join("lib")).expect("dir");
        std::fs::write(root.join("lib/a.c"), "int a;\n").expect("a.c");
        let files = |dirs: &str, flags: &str| {
            format!(
                "schema_version = 2\n[target]\nname = \"t\"\n\
                 files = [{{ path = \"lib/a.c\", include_dirs = [{dirs}] }}]\n\
                 configuration = {{ name = \"make\", from = \"stated\", flags = [{flags}] }}"
            )
        };
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"lib/a.c\"]\nsymbols = [\"a\"]\n",
        )
        .expect("unit");
        let built = target(&root, &files("\"lib\"", "\"-DW=4\", \"-Ilib\""));
        let entry = configuration_entry(&built, &unit).expect("a file list has one");
        assert!(entry.starts_with("configuration: make blake3:"), "{entry}");
        // Resolved forms, and only the unit's own files' folders: a
        // cosmetic spelling or another file of the tool moves nothing.
        std::fs::write(root.join("lib/b.c"), "int b;\n").expect("b.c");
        for same in [
            files("\"lib/\"", "\"-DW=4\", \"-Ilib/\""),
            format!(
                "{}\n",
                files("\"lib\"", "\"-DW=4\", \"-Ilib\"").replace(
                    "include_dirs = [\"lib\"] }]",
                    "include_dirs = [\"lib\"] }, { path = \"lib/b.c\", include_dirs = [\"x\"] }]"
                )
            ),
        ] {
            assert_eq!(
                configuration_entry(&target(&root, &same), &unit).as_ref(),
                Some(&entry),
                "{same}"
            );
        }
        let ledger = Ledger::of(&built);
        let facts = crate::Facts::default();
        let store = |toolchain: Vec<String>| {
            let inputs = crate::verdict::VerdictInputs {
                toolchain,
                ..Default::default()
            };
            Verdict::new("u", inputs, Vec::new())
                .store(&ledger.verdict_latest_path("u"))
                .expect("stored");
        };
        let stale = |ctx: &TargetContext| -> Vec<String> {
            compute(
                ctx,
                &ledger,
                &facts,
                &crate::deps::Lookup::new(&empty_plan()),
                &unit,
                None,
            )
            .expect("report")
            .verdict
            .stale
        };
        std::fs::create_dir_all(ledger.unit_dir("u")).expect("unit dir");
        store(vec!["cflags: -ffp-contract=off".into(), entry.clone()]);
        assert!(!stale(&built).contains(&"configuration".to_string()));
        for changed in [
            files("\"lib\"", "\"-DW=8\", \"-Ilib\""),
            files("\"lib\", \"inc\"", "\"-DW=4\", \"-Ilib\""),
            files("\"lib\"", "\"-DW=4\", \"-Iinc\""),
        ] {
            assert!(
                stale(&target(&root, &changed)).contains(&"configuration".to_string()),
                "{changed}"
            );
        }
        // A file-list verdict from before the entry.
        store(vec!["cflags: -ffp-contract=off".into()]);
        assert!(stale(&built).contains(&"configuration".to_string()));
        // The folder form: no entry recorded, none expected.
        let folder = target(
            &root,
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"lib\"",
        );
        assert_eq!(configuration_entry(&folder, &unit), None);
        assert!(!stale(&folder).contains(&"configuration".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A verdict that judged a Rust crate records the exported variables
    /// the "same exports" check expected; one whose list differs from the
    /// unit's today (a variable gained, lost or renamed) is out of date
    /// (`exports`); the same names in another order are not; a verdict that
    /// judged no Rust (a test program checked C against C) never is.
    #[test]
    fn a_changed_list_of_variables_makes_a_rust_verdict_stale() {
        // The test process's own adoption file, never the person's.
        crate::adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-exports-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        std::fs::create_dir_all(root.join("lib")).expect("dir");
        std::fs::write(root.join("lib/a.c"), "int a;\n").expect("a.c");
        let ctx = target(
            &root,
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"lib\"",
        );
        let ledger = Ledger::of(&ctx);
        let facts = crate::Facts::default();
        std::fs::create_dir_all(ledger.unit_dir("u")).expect("unit dir");
        let unit_with = |vars: &[&str]| -> Unit {
            let mut unit: Unit = toml::from_str(
                "id = \"u\"\nstatus = \"pending\"\nfiles = [\"lib/a.c\"]\nsymbols = [\"a\"]\n",
            )
            .expect("unit");
            unit.variables = vars.iter().map(|s| s.to_string()).collect();
            unit
        };
        let store = |rust_crate: &str, recorded: &[&str]| {
            let inputs = crate::verdict::VerdictInputs {
                rust_crate: rust_crate.into(),
                variables: crate::verdict::VerdictInputs::variables_of(
                    &recorded.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                ),
                ..Default::default()
            };
            Verdict::new("u", inputs, Vec::new())
                .store(&ledger.verdict_latest_path("u"))
                .expect("stored");
        };
        let exports = |unit: &Unit| -> bool {
            compute(
                &ctx,
                &ledger,
                &facts,
                &crate::deps::Lookup::new(&empty_plan()),
                unit,
                None,
            )
            .expect("report")
            .verdict
            .stale
            .contains(&"exports".to_string())
        };
        // Judged a Rust crate with no variables.
        store("blake3:crate", &[]);
        assert!(!exports(&unit_with(&[])));
        assert!(exports(&unit_with(&["initbuf"])), "gained");
        // Judged with two, in the recorded (sorted) order.
        store("blake3:crate", &["b_var", "a_var"]);
        assert!(!exports(&unit_with(&["a_var", "b_var"])));
        assert!(!exports(&unit_with(&["b_var", "a_var"])), "another order");
        assert!(exports(&unit_with(&["a_var"])), "lost");
        assert!(exports(&unit_with(&["a_var", "c_var"])), "renamed");
        assert!(exports(&unit_with(&[])), "all lost");
        // A verdict that judged no Rust: never, whatever the plan says.
        store("", &[]);
        assert!(!exports(&unit_with(&["initbuf"])));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A verdict with no exported variables writes no `variables` key (its
    /// bytes are what they were) and reads back; one with some keeps them.
    #[test]
    fn a_verdict_without_variables_keeps_its_bytes() {
        let none = Verdict::new("u", crate::verdict::VerdictInputs::default(), Vec::new());
        let text = serde_json::to_string(&none).expect("json");
        assert!(!text.contains("variables"), "{text}");
        let back: Verdict = serde_json::from_str(&text).expect("reads back");
        assert!(back.inputs.variables.is_empty());
        let some = Verdict::new(
            "u",
            crate::verdict::VerdictInputs {
                variables: vec!["cmark_strbuf__initbuf".into()],
                ..Default::default()
            },
            Vec::new(),
        );
        let text = serde_json::to_string(&some).expect("json");
        assert!(
            text.contains("\"variables\":[\"cmark_strbuf__initbuf\"]"),
            "{text}"
        );
        let back: Verdict = serde_json::from_str(&text).expect("reads back");
        assert_eq!(back.inputs.variables, ["cmark_strbuf__initbuf"]);
    }

    /// The 2026-10-08 check's case: `inc/common.h` includes `"cfg.h"` and is
    /// reached from `a.c` (folders `inc, d1`) and `b.c` (folders `inc, d2`).
    /// The scan records no edge for that ambiguous name, but `a.c`'s
    /// compile reads `d1/cfg.h`: the planner's `source_hash`, `verify`'s
    /// `unit_source` (the same closure) and status hash it, so an edit to
    /// it stales the plan and the verdict.
    #[test]
    fn an_edit_behind_an_ambiguous_include_stales_the_verdict() {
        // The test process's own adoption file, never the person's.
        crate::adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-ambiguous-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(p, text).expect("write");
        };
        put("a.c", "#include \"common.h\"\nint a(void) { return W; }\n");
        put("b.c", "#include \"common.h\"\nint b(void) { return W; }\n");
        put("inc/common.h", "#include \"cfg.h\"\n");
        put("d1/cfg.h", "#define W 1\n");
        put("d2/cfg.h", "#define W 2\n");
        let ctx = target(
            &root,
            "schema_version = 2\n[target]\nname = \"t\"\n\
             files = [{ path = \"a.c\", include_dirs = [\"inc\", \"d1\"] }, \
                      { path = \"b.c\", include_dirs = [\"inc\", \"d2\"] }]\n\
             configuration = { name = \"make\", from = \"stated\", flags = [] }",
        );
        // The facts as a scan records them: no edge for the ambiguous name.
        let record = |path: &str, includes: &[&str]| crate::facts::FileRecord {
            path: path.into(),
            hash: crate::hash::file_hash(&root.join(path)).expect("hash"),
            includes: includes.iter().map(|s| s.to_string()).collect(),
        };
        let symbol = |name: &str, file: &str| crate::facts::SymbolRecord {
            name: name.into(),
            kind: "function".into(),
            file: file.into(),
            visibility: "public".into(),
            signature: format!("int {name}(void)"),
            span: (2, 2),
        };
        let facts = crate::Facts {
            frontend: "c-tree-sitter".into(),
            files: vec![
                record("a.c", &["inc/common.h"]),
                record("b.c", &["inc/common.h"]),
                record("d1/cfg.h", &[]),
                record("d2/cfg.h", &[]),
                record("inc/common.h", &[]),
            ],
            symbols: vec![symbol("a", "a.c"), symbol("b", "b.c")],
            refs: Vec::new(),
        };
        let a = vec!["a.c".to_string()];
        assert_eq!(facts.include_closure(&a), ["a.c", "inc/common.h"]);
        assert_eq!(
            crate::sources::unit_closure(&ctx, &facts, &a),
            ["a.c", "d1/cfg.h", "inc/common.h"]
        );
        // The planner hashes the same closure (from the facts' hashes).
        let computed = crate::planner::compute_units_in(&ctx, &facts, None).expect("plan");
        let planned = computed.iter().find(|u| u.files == a).expect("a's unit");
        let mut moved = facts.clone();
        moved.files[2].hash = "blake3:other".into();
        let replanned = crate::planner::compute_units_in(&ctx, &moved, None).expect("plan");
        assert_ne!(
            replanned
                .iter()
                .find(|u| u.files == a)
                .expect("a")
                .source_hash,
            planned.source_hash,
            "d1/cfg.h is in a's source_hash"
        );
        let unit: Unit = toml::from_str(&format!(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"a.c\"]\nsymbols = [\"a\"]\n\
             source_hash = \"{}\"\n",
            planned.source_hash
        ))
        .expect("unit");
        let ledger = Ledger::of(&ctx);
        std::fs::create_dir_all(ledger.unit_dir("u")).expect("unit dir");
        let closure = crate::sources::unit_closure(&ctx, &facts, &a);
        let inputs = crate::verdict::VerdictInputs {
            unit_source: crate::hash::file_set_hash_on_disk(&root, &closure).expect("hash"),
            toolchain: vec![configuration_entry(&ctx, &unit).expect("entry")],
            ..Default::default()
        };
        Verdict::new("u", inputs, Vec::new())
            .store(&ledger.verdict_latest_path("u"))
            .expect("stored");
        let now = || {
            compute(
                &ctx,
                &ledger,
                &facts,
                &crate::deps::Lookup::new(&empty_plan()),
                &unit,
                None,
            )
            .expect("report")
        };
        assert!(now().source_fresh);
        assert!(now().verdict.stale.is_empty(), "{:?}", now().verdict.stale);
        // Set aside with a green check on record: the two disagree, but not
        // of a unit whose file a later scan left out.
        let latest = ledger.verdict_latest_path("u");
        let mut verdict = Verdict::load(&latest).expect("verdict");
        verdict.green = true;
        verdict.store(&latest).expect("stored");
        let mut aside = unit.clone();
        aside.status = UnitStatus::Blocked;
        let mut without = facts.clone();
        without.files.retain(|f| f.path != "a.c");
        for (facts, disagree) in [(&facts, true), (&without, false)] {
            let plan = empty_plan();
            let lookup = &crate::deps::Lookup::new(&plan);
            let r = compute(&ctx, &ledger, facts, lookup, &aside, None).expect("report");
            assert_eq!(r.verdict.green, Some(true));
            assert!(r.verdict.stale.is_empty(), "{:?}", r.verdict.stale);
            assert_eq!(r.contradiction, disagree);
            assert_eq!(r.no_piece.is_none(), disagree);
        }
        // b.c's header moves nothing of a's; a's moves both.
        put("d2/cfg.h", "#define W 3\n");
        assert!(now().verdict.stale.is_empty(), "{:?}", now().verdict.stale);
        put("d1/cfg.h", "#define W 4\n");
        assert!(!now().source_fresh);
        assert_eq!(now().verdict.stale, ["source"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn report(state: VerdictState, green: Option<bool>, stale: &[&str]) -> UnitReport {
        UnitReport {
            tries_left: Vec::new(),
            id: "u1".into(),
            status: "verified".into(),
            source_fresh: true,
            verdict: VerdictReport {
                state,
                green,
                stale: stale.iter().map(|s| s.to_string()).collect(),
            },
            contradiction: false,
            write_in_flight: None,
            promotion_interrupted: None,
            attempts: Vec::new(),
            features: None,
            made_elsewhere: false,
            linked_folder: None,
            not_judged: None,
            rust_only_cut_off: false,
            changed_callees: Vec::new(),
            part_out_of_date: None,
            files_cut: Vec::new(),
            holds_main: false,
            no_piece: None,
            stands_still: None,
            way_on: None,
            no_test_possible: false,
            test_program_before_streams: false,
            test_program_before_signals: false,
            test_program_leaning: None,
            test_program_unmeasured: None,
            test_program_not_ended: None,
            permissions: Vec::new(),
        }
    }

    /// The live proof's fourth gap: the command line says a dependency
    /// change in the cockpit's words, and a verified piece out of date
    /// only for it carries no contradiction marker; the piece holding main
    /// says so after its status.
    /// A re-check that ended with no verdict: the piece is not called
    /// verified, its last verdict not fresh, its features not current, and
    /// what to do is said, with the pieces that have a part in it.
    #[test]
    fn a_check_that_ended_with_no_verdict_is_said_and_is_not_current() {
        let mut r = report(VerdictState::Present, Some(true), &[NOT_JUDGED]);
        r.contradiction = true;
        r.features = Some(crate::features::Coverage::Current);
        r.not_judged = Some(crate::not_judged::Recheck {
            unit: "u1".into(),
            when: "2026-12-22T10:00:00Z".into(),
            switches: None,
            pieces: vec!["u-room".into()],
            why: "what was seen".into(),
            verdict: String::new(),
            cut_off: None,
        });
        assert_eq!(
            r.render_line(Some("t-x")),
            "status: u1 [verified; not judged since] plan=fresh verdict=green (out of date: its \
             newest check ended with no verdict on it (2026-12-22T10:00:00Z): with the memory \
             checker on, its test program already does something else there before its Rust is \
             linked, and the Rust of u-room has a part in that)  << look at the Rust of that \
             piece first (`harness verify u-room --tool t-x`); then `harness verify u1 --tool \
             t-x` judges it again and says what stands in the way"
        );
        assert!(!r.fresh_green() && r.only_a_recheck_is_due() && !r.a_quiet_recheck_is_due());
        assert!(r.only_not_judged() && r.disagreement(None).is_none());
        assert!(r.recheck_words().contains("u-room has a part"));
        let said = r.attention(None).expect("said");
        assert!(said.contains("ended with no verdict") && said.contains("harness verify u1"));
        // Out of date for another reason too: not its last verdict's word
        // for the program as it stands.
        r.verdict.stale.insert(0, "dependencies".into());
        assert!(!r.only_not_judged());
    }

    #[test]
    fn a_callee_change_and_the_main_holder_are_said_in_words() {
        let mut r = report(VerdictState::Present, Some(true), &["dependencies"]);
        r.contradiction = true;
        r.changed_callees = vec!["u-checksum".into()];
        assert_eq!(
            r.render_line(None),
            "status: u1 [verified] plan=fresh verdict=green (out of date: a piece it is \
             checked with changed (u-checksum))  << `harness verify u1` checks it again"
        );
        let mut r = report(
            VerdictState::Present,
            Some(true),
            &["rust-crate", "dependencies"],
        );
        r.contradiction = true;
        assert_eq!(
            r.render_line(None),
            "status: u1 [verified] plan=fresh verdict=green (out of date: its Rust is not the \
             Rust that was checked, a piece it is checked with changed)  << CONTRADICTION: status \
             and verdict evidence disagree: the plan calls it verified, but its Rust is not the \
             Rust that was checked; put that Rust back (git), or `harness verify u1` checks this \
             one"
        );
        // Accepted on single runs, alone or with a callee's change: a
        // re-check is all that is due, and no contradiction.
        for (stale, said) in [
            (&[ONE_RUN][..], ONE_RUN_WORDS.to_string()),
            (&[MEMORY_CHECKER][..], MEMORY_CHECKER_WORDS.to_string()),
            (&[FILE_PATHS][..], FILE_PATHS_WORDS.to_string()),
            (
                &["dependencies", ONE_RUN][..],
                format!("{CHECKED_WITH_CHANGED}, {ONE_RUN_WORDS}"),
            ),
        ] {
            let mut r = report(VerdictState::Present, Some(true), stale);
            r.contradiction = true;
            assert!(r.only_a_recheck_is_due());
            assert_eq!(
                r.render_line(None),
                format!(
                    "status: u1 [verified] plan=fresh verdict=green (out of date: {said})  << \
                     `harness verify u1` checks it again"
                )
            );
        }
        let mut r = report(VerdictState::Missing, None, &[]);
        r.status = "pending".into();
        r.holds_main = true;
        assert_eq!(
            r.render_line(None),
            "status: u1 [pending] holds main — moves last, when every other piece is in Rust \
             plan=fresh verdict=no verdict"
        );
        assert!(serde_json::to_string(&r)
            .unwrap()
            .ends_with(",\"holds_main\":true}"));
        // Accepted, it no longer waits: the words go, the field stays.
        r.status = "verified".into();
        assert_eq!(
            r.render_line(None),
            "status: u1 [verified] plan=fresh verdict=no verdict"
        );
        assert!(serde_json::to_string(&r)
            .unwrap()
            .ends_with(",\"holds_main\":true}"));
    }

    #[test]
    fn the_program_line_says_when_the_program_builds_with_cargo_alone() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-cargo-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let plan_text = |main_status: &str| {
            format!(
                "schema_version = 1\n\n\
                 [[unit]]\nid = \"u-a\"\nstatus = \"verified\"\nsymbols = [\"a\"]\n\n\
                 [unit.oracle]\nkind = \"c-abi-differential\"\nrust_crate = \"u_a_rs\"\n\n\
                 [[unit]]\nid = \"u-main\"\nstatus = \"{main_status}\"\nsymbols = [\"main\"]\n\n\
                 [unit.oracle]\nkind = \"program-differential\"\nrust_crate = \"u_main_rs\"\n"
            )
        };
        std::fs::create_dir_all(ledger.unit_dir("u-a").join("u_a_rs")).expect("crate");
        std::fs::create_dir_all(ledger.unit_dir("u-main").join("u_main_rs")).expect("crate");
        let plan =
            Plan::parse(std::path::Path::new("plan.toml"), &plan_text("pending")).expect("plan");
        assert_eq!(
            program_line(&ledger, &plan, &[]),
            "the program as it stands: 1 of 2 pieces in Rust (u-main holds main)"
        );
        let plan =
            Plan::parse(std::path::Path::new("plan.toml"), &plan_text("verified")).expect("plan");
        assert_eq!(
            program_line(&ledger, &plan, &[]),
            "the program as it stands: 2 of 2 pieces in Rust, its crate in \
             migration/units/u-main/u_main_rs — it builds with cargo alone"
        );
        // A unit whose file left the project takes nothing from that; one
        // set aside whose C is still the program's does.
        let aside = |file: &str| {
            let text = plan_text("verified").replacen(
                "schema_version = 1\n\n",
                &format!(
                    "schema_version = 1\n\n[[unit]]\nid = \"u-old\"\nstatus = \"blocked\"\n\
                     files = [\"{file}\"]\n\n"
                ),
                1,
            );
            Plan::parse(std::path::Path::new("plan.toml"), &text).expect("plan")
        };
        crate::Facts {
            files: vec![crate::facts::FileRecord {
                path: "here.c".into(),
                hash: "blake3:00".into(),
                includes: Vec::new(),
            }],
            ..Default::default()
        }
        .store(&ledger.facts_path())
        .expect("facts");
        assert!(program_line(&ledger, &aside("gone.c"), &[]).ends_with(BUILDS_WITH_CARGO_WORDS));
        let ctx = target(
            &root,
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \".\"",
        );
        let facts = crate::Facts::load(&ledger.facts_path()).expect("facts");
        let facts = Some(&facts);
        assert_eq!(counted_pieces(&ctx, &ledger, &aside("gone.c"), facts), 2);
        assert_eq!(more_stay_c(&ctx, &ledger, &aside("gone.c"), facts), 0);
        assert_eq!(
            program_line(&ledger, &aside("here.c"), &[]),
            "the program as it stands: 2 of 2 pieces in Rust"
        );
        assert_eq!(counted_pieces(&ctx, &ledger, &aside("here.c"), facts), 2);
        assert_eq!(more_stay_c(&ctx, &ledger, &aside("here.c"), facts), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_program_line_counts_the_accepted_pieces() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-program-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let plan = Plan::parse(
            std::path::Path::new("plan.toml"),
            "schema_version = 1\n\n\
             [[unit]]\nid = \"u-a\"\nstatus = \"verified\"\nsymbols = [\"a\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\nrust_crate = \"u_a_rs\"\n\n\
             [[unit]]\nid = \"u-b\"\nstatus = \"verified\"\nsymbols = [\"b\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\nrust_crate = \"u_b_rs\"\n\n\
             [[unit]]\nid = \"u-old\"\nstatus = \"blocked\"\nsymbols = [\"o\"]\n\n\
             [[unit]]\nid = \"u-main\"\nstatus = \"pending\"\nsymbols = [\"main\"]\n",
        )
        .expect("plan");
        // u-b says verified but its crate is gone: not linked as Rust.
        std::fs::create_dir_all(ledger.unit_dir("u-a").join("u_a_rs")).expect("crate");
        assert_eq!(
            program_line(&ledger, &plan, &[]),
            "the program as it stands: 1 of 3 pieces in Rust (u-main holds main)"
        );
        // What the real-inputs check records beside its runs is the same
        // number: the blocked piece is not one of the program's pieces.
        let ctx = target(
            &root,
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \".\"",
        );
        assert_eq!(counted_pieces(&ctx, &ledger, &plan, None), 3);
        assert_eq!(plan.units.len(), 4);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_human_line_keeps_its_bytes() {
        let r = report(VerdictState::Present, Some(true), &[]);
        assert_eq!(
            r.render_line(None),
            "status: u1 [verified] plan=fresh verdict=green (fresh)"
        );
        let mut r = report(
            VerdictState::Present,
            Some(false),
            &["rust-crate", "driver"],
        );
        r.source_fresh = false;
        r.contradiction = true;
        assert_eq!(
            r.render_line(None),
            "status: u1 [verified] plan=out-of-date verdict=red (out of date: its Rust is not the \
             Rust that was checked, its test program was replaced since it was last checked)  << \
             its C changed since the plan was made: `harness scan`, then `harness plan`, then \
             `harness verify u1`"
        );
        r.write_in_flight = Some(Holder {
            pid: 7,
            command: "verify u1".into(),
            started: "t".into(),
        });
        assert!(r
            .render_line(None)
            .contains("write in flight (pid 7, `verify u1`)"));
        assert!(!r.render_line(None).contains("CONTRADICTION"));
        r.write_in_flight = None;
        r.promotion_interrupted = Some("a-0123456789ab".into());
        assert!(r.render_line(None).ends_with(
            "<< promotion of a-0123456789ab interrupted — the next writing command recovers it"
        ));
        assert!(!r.render_line(None).contains("CONTRADICTION"));
        // The writing commands refuse a unit that is no piece: none of them
        // recovers it.
        r.status = "blocked".into();
        r.no_piece = Some("its C is no longer among the program's files".into());
        assert!(r.render_line(None).ends_with(
            "<< promotion of a-0123456789ab interrupted — left as it is while this is no piece; \
             once it is one again, the next writing command recovers it"
        ));
        assert_eq!(
            report(VerdictState::Missing, None, &[]).render_line(None),
            "status: u1 [verified] plan=fresh verdict=no verdict"
        );
        assert_eq!(
            report(VerdictState::Unreadable, None, &[]).render_line(None),
            "status: u1 [verified] plan=fresh verdict=verdict UNREADABLE (corrupt?)"
        );
    }

    /// A piece whose test program was replaced is out of date, never in
    /// contradiction: its line says what happened and what to run, with the
    /// mapped tool open; so it is for whatever a re-check clears.
    #[test]
    fn a_replaced_test_program_is_said_in_plain_words() {
        let mut r = report(VerdictState::Present, Some(true), &["driver"]);
        r.contradiction = true;
        assert!(r.only_a_recheck_is_due());
        assert_eq!(
            r.render_line(Some("t-cli")),
            "status: u1 [verified] plan=fresh verdict=green (out of date: its test program was \
             replaced since it was last checked)  << `harness verify u1 --tool t-cli` checks it \
             again"
        );
        // Written out, not read from the list this checks: a reason dropped
        // there must fail here.
        for (reason, quiet) in [
            ("source", false),
            ("driver", true),
            ("exports", false),
            ("configuration", false),
            ("dependencies", true),
            ("single-run", true),
        ] {
            r.verdict.stale = vec![reason.into()];
            let line = r.render_line(None);
            assert!(
                r.only_a_recheck_is_due()
                    && line.ends_with("<< `harness verify u1` checks it again")
                    && !line.contains("CONTRADICTION")
                    && !line.contains("STALE"),
                "{line}"
            );
            assert_ne!(stale_words(reason), reason);
            assert_eq!(r.a_quiet_recheck_is_due(), quiet, "{reason}");
        }
        for reason in ["rust-crate", DRIVER_MISSING, "never heard of"] {
            r.verdict.stale = vec![reason.into()];
            assert!(!r.only_a_recheck_is_due(), "{reason}");
        }
        // When the test program's own check does not count, that comes first.
        r.verdict.stale = vec!["single-run".into()];
        r.test_program_leaning = Some(crate::ruled_out::Leaning {
            why: "its last check did not pass".into(),
            way_out: "`x`".into(),
            not_passed_since: false,
            of_other_inputs: true,
        });
        assert!(r.render_line(None).ends_with(
            " test-program=out-of-date(its last check did not pass; `x`)  << after that, `harness \
             verify u1` checks it again"
        ));
        r.test_program_leaning = None;
        // What a re-check cannot clear is a real disagreement, and says so.
        r.verdict.stale = vec![DRIVER_MISSING.into()];
        assert!(!r.only_a_recheck_is_due());
        assert!(
            r.render_line(None).ends_with(
                "<< CONTRADICTION: status and verdict evidence disagree: the plan calls it \
                 verified, but its test program is no longer there; put its driver.c back (git), \
                 or `harness gen-driver u1` asks for a new one"
            ),
            "{}",
            r.render_line(None)
        );
        for (state, green, status, said) in [
            (
                VerdictState::Present,
                Some(true),
                "in-progress",
                "its last check is green, but the plan calls it in-progress; `harness verify u1` \
                 checks it again and puts the plan right",
            ),
            (
                VerdictState::Present,
                Some(false),
                "verified",
                "the plan calls it verified, but its last check is red; `harness verify u1` \
                 checks it again",
            ),
            (
                VerdictState::Missing,
                None,
                "merged",
                "the plan calls it merged, but there is no record of its last check; `harness \
                 verify u1` checks it again",
            ),
        ] {
            let mut r = report(state, green, &[]);
            r.status = status.into();
            r.contradiction = true;
            let line = r.render_line(None);
            assert!(
                line.ends_with(&format!(
                    "  << CONTRADICTION: status and verdict evidence disagree: {said}"
                )),
                "{line}"
            );
        }
    }

    #[test]
    fn the_event_shape_is_pinned() {
        let mut r = report(VerdictState::Present, Some(true), &["source"]);
        r.attempts.push(AttemptSummary {
            left: None,
            kept: None,
            kept_way: None,
            id: "a-1".into(),
            provider_kind: "external".into(),
            outcome: "green".into(),
            bound: false,
            note_by: None,
        });
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(
            json,
            "{\"id\":\"u1\",\"status\":\"verified\",\"source_fresh\":true,\"verdict\":{\"state\":\
             \"present\",\"green\":true,\"stale\":[\"source\"]},\"contradiction\":false,\
             \"attempts\":[{\"id\":\"a-1\",\"provider_kind\":\"external\",\"outcome\":\"green\",\
             \"bound\":false}]}"
        );
        assert_eq!(
            r.render_attempts_line().unwrap(),
            "status:   attempts: 1 (0 bound to current source) [a-1:external:green]"
        );
        let missing = report(VerdictState::Missing, None, &[]);
        assert!(serde_json::to_string(&missing)
            .unwrap()
            .contains("\"verdict\":{\"state\":\"missing\",\"stale\":[]}"));
    }

    /// A test program checked before test programs could make streams is
    /// said on the line and in the event, and stays out of freshness and
    /// contradiction.
    #[test]
    fn a_test_program_made_before_streams_is_said_out_of_date() {
        let mut r = report(VerdictState::Missing, None, &[]);
        r.status = "pending".into();
        r.test_program_before_streams = true;
        assert!(serde_json::to_string(&r)
            .unwrap()
            .ends_with(",\"test_program_before_streams\":true}"));
        r.test_program_leaning = Some(crate::ruled_out::Leaning {
            why: MADE_BEFORE_STREAMS.into(),
            way_out: "`harness gen-driver u1 --promote` asks for a new one".into(),
            not_passed_since: false,
            of_other_inputs: true,
        });
        assert_eq!(
            r.render_line(None),
            "status: u1 [pending] plan=fresh verdict=no verdict \
             test-program=out-of-date(made before test programs could make streams; `harness \
             gen-driver u1 --promote` asks for a new one)"
        );
        r.test_program_before_streams = false;
        assert!(!serde_json::to_string(&r)
            .unwrap()
            .contains("test_program_before_streams"));
        // The same for one made before the piece's signals were allowed.
        r.test_program_leaning = None;
        r.test_program_before_signals = true;
        assert!(serde_json::to_string(&r)
            .unwrap()
            .ends_with(",\"test_program_before_signals\":true}"));
    }

    /// A verdict made elsewhere is marked on the line and in the event,
    /// and stays out of freshness and contradiction.
    #[test]
    fn a_verdict_made_elsewhere_is_marked() {
        let mut r = report(VerdictState::Present, Some(true), &[]);
        r.made_elsewhere = true;
        assert!(r.fresh_green());
        assert_eq!(
            r.render_line(None),
            "status: u1 [verified] plan=fresh verdict=green (fresh) made-elsewhere"
        );
        assert!(serde_json::to_string(&r)
            .unwrap()
            .ends_with(",\"made_elsewhere\":true}"));
        r.made_elsewhere = false;
        assert!(!serde_json::to_string(&r)
            .unwrap()
            .contains("made_elsewhere"));
    }

    /// A piece in Rust whose check is out of date only because a piece it
    /// is checked with changed is behind without any features; another
    /// cause beside it, or no accepted Rust, and it is not.
    #[test]
    fn a_piece_whose_partner_changed_is_behind_without_features() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-behind-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let plan = Plan::parse(
            std::path::Path::new("plan.toml"),
            "schema_version = 1\n\n\
             [[unit]]\nid = \"u1\"\nstatus = \"verified\"\nsymbols = [\"a\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\nrust_crate = \"u1_rs\"\n\n\
             [[unit]]\nid = \"u2\"\nstatus = \"pending\"\nsymbols = [\"b\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\nrust_crate = \"u2_rs\"\n",
        )
        .expect("plan");
        std::fs::create_dir_all(ledger.unit_dir("u1").join("u1_rs")).expect("crate");
        std::fs::create_dir_all(ledger.unit_dir("u2").join("u2_rs")).expect("crate");
        let (u1, u2) = (&plan.units[0], &plan.units[1]);
        let due = report(VerdictState::Present, Some(true), &["dependencies"]);
        assert!(due.features.is_none());
        assert!(needs_recheck(&ledger, u1, &due));
        assert!(!needs_features_recheck(&ledger, u1, &due));
        let red = report(VerdictState::Present, Some(false), &["dependencies"]);
        assert!(needs_recheck(&ledger, u1, &red), "a red one counts too");
        let more = report(
            VerdictState::Present,
            Some(true),
            &["rust-crate", "dependencies"],
        );
        assert!(!needs_recheck(&ledger, u1, &more));
        // Taken all the same once features are behind on it: every reason is
        // said, the edit first.
        let mut edited = report(VerdictState::Present, Some(true), &["rust-crate"]);
        edited.contradiction = true;
        edited.features = Some(crate::features::Coverage::Behind(vec!["features".into()]));
        assert!(needs_recheck(&ledger, u1, &edited));
        assert_eq!(
            edited.recheck_words(),
            "its Rust is not the Rust that was checked; your features are not all checked on it \
             as the program stands"
        );
        // The program changed, and files of it were cut: that can be all.
        edited.verdict.stale.clear();
        edited.files_cut = vec!["lib/big.c".into(), "lib/large.c".into()];
        assert_eq!(
            edited.recheck_words(),
            "your features are not all checked on it as the program stands (cutting lib/big.c and \
             1 other file into parts can by itself ask for this, once)"
        );
        assert!(
            !needs_recheck(&ledger, u2, &due),
            "pending: no Rust accepted"
        );
        let fresh = report(VerdictState::Present, Some(true), &[]);
        assert!(!needs_recheck(&ledger, u1, &fresh));
        // Its test program replaced, or its C changed and planned again.
        let replaced = report(VerdictState::Present, Some(true), &["driver"]);
        assert!(needs_recheck(&ledger, u1, &replaced));
        assert_eq!(
            replaced.recheck_words(),
            "its test program was replaced since it was last checked"
        );
        let mut changed = report(VerdictState::Present, Some(true), &["source"]);
        assert!(needs_recheck(&ledger, u1, &changed));
        // Not planned again yet: verify would refuse it.
        changed.source_fresh = false;
        assert!(!needs_recheck(&ledger, u1, &changed));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_recheck_helps_unless_the_only_reason_is_a_skip() {
        use crate::features::Coverage;
        let behind = |rs: &[&str]| Coverage::Behind(rs.iter().map(|r| r.to_string()).collect());
        assert!(!Coverage::Current.recheck_helps());
        assert!(!behind(&["skipped"]).recheck_helps());
        for r in ["not-yet", "changed", "invalid", "program"] {
            assert!(behind(&[r]).recheck_helps(), "{r}");
            assert!(behind(&[r, "skipped"]).recheck_helps(), "{r}");
        }
    }

    #[test]
    fn feature_coverage_is_a_marker_beside_the_verdict() {
        use crate::features::Coverage;
        let mut r = report(VerdictState::Present, Some(true), &[]);
        r.features = Some(Coverage::Behind(vec!["changed".into(), "program".into()]));
        assert!(r.fresh_green(), "coverage never enters freshness");
        assert_eq!(
            r.render_line(None),
            "status: u1 [verified] plan=fresh verdict=green (fresh) features=behind(changed, program)"
        );
        let json = serde_json::to_string(&r).unwrap();
        assert!(
            json.ends_with(",\"features\":[\"changed\",\"program\"]}"),
            "{json}"
        );
        r.features = Some(Coverage::Current);
        assert!(serde_json::to_string(&r)
            .unwrap()
            .ends_with(",\"features\":\"current\"}"));
        assert!(r
            .render_line(None)
            .ends_with("verdict=green (fresh) features=current"));
    }

    /// A driver attempt of `unit` stored under the ledger, its
    /// record the `at`th written.
    fn driver_try(ledger: &Ledger, unit: &str, id: &str, outcome: &str, source: &str, at: u32) {
        driver_try_linked(ledger, unit, id, outcome, source, at, &[]);
    }

    /// [`driver_try`] whose test was linked with `linked`.
    fn driver_try_linked(
        ledger: &Ledger,
        unit: &str,
        id: &str,
        outcome: &str,
        source: &str,
        at: u32,
        linked: &[&str],
    ) {
        driver_try_ruled(ledger, unit, id, outcome, source, at, linked, &[], 0);
    }

    /// [`driver_try_linked`] with its turns (their kinds, the last one
    /// ended as `outcome`, the others refused by the check) and its
    /// `driver_rules`.
    #[allow(clippy::too_many_arguments)]
    fn driver_try_ruled(
        ledger: &Ledger,
        unit: &str,
        id: &str,
        outcome: &str,
        source: &str,
        at: u32,
        linked: &[&str],
        turns: &[&str],
        driver_rules: u32,
    ) {
        let turns = turns
            .iter()
            .enumerate()
            .map(|(i, kind)| attempts::Turn {
                kind: (*kind).into(),
                result: if i + 1 == turns.len() {
                    outcome.into()
                } else {
                    "oracle".into()
                },
                request_key: format!("0000000{i}"),
                response_hash: "blake3:x".into(),
                input_tokens: None,
                output_tokens: None,
            })
            .collect();
        let record = attempts::AttemptRecord {
            step: at,
            began: 0,
            awaiting: None,
            writer_notes: Vec::new(),
            linked: linked.iter().map(|s| s.to_string()).collect(),
            driver_rules,
            features: String::new(),
            program: String::new(),
            schema: attempts::ATTEMPT_SCHEMA_NAME.into(),
            schema_version: attempts::schema_version_for(Some(attempts::REQUESTER_CHAT)),
            id: id.into(),
            unit: unit.into(),
            stage: Some(attempts::DRIVER_STAGE.into()),
            provider: "external".into(),
            provider_kind: "external".into(),
            model: "m".into(),
            prompt_digest: String::new(),
            unit_source: source.into(),
            driver: String::new(),
            toolchain: vec![],
            outcome: outcome.into(),
            turns,
            candidate_digest: String::new(),
            promoted: false,
            seeded_from: None,
            steer_note: None,
            seed_verdict: None,
            note_by: None,
            note: None,
            requester: Some(attempts::REQUESTER_CHAT.into()),
        };
        let dir = attempts::driver_attempt_dir(ledger, unit, id);
        std::fs::create_dir_all(&dir).expect("dir");
        record.store(&dir).expect("stored");
    }

    fn bench(status: &str, symbol: &str, source: &str, extra: &str) -> Unit {
        toml::from_str(&format!(
            "id = \"u-bench\"\nstatus = \"{status}\"\nfiles = [\"bench.c\"]\n\
             symbols = [\"{symbol}\"]\nsource_hash = \"{source}\"\n{extra}"
        ))
        .expect("unit")
    }

    /// The reason shown for such a piece is what the model wrote inside
    /// its blocked answer, on one line, bounded.
    #[test]
    fn the_blocked_words_are_the_models_own_on_one_line() {
        assert_eq!(
            blocked_words("Sorry.\n<blocked> it prints\n  only speeds </blocked>\nmore"),
            Some("it prints only speeds".into())
        );
        assert_eq!(blocked_words("<blocked>no end"), Some("no end".into()));
        assert_eq!(blocked_words("<blocked>  </blocked>"), None);
        assert_eq!(blocked_words("no tag at all"), None);
        let long = format!("<blocked>{}</blocked>", "x".repeat(NO_TEST_REASON_MAX + 5));
        let cut = blocked_words(&long).expect("words");
        assert_eq!(cut.chars().count(), NO_TEST_REASON_MAX + 1);
        assert!(cut.ends_with('…'));
    }

    /// The rule of a piece that stays C for lack of a test program: the
    /// newest try at its test program blocked on today's C, no test program,
    /// none in progress, not the piece holding main.
    #[test]
    fn a_piece_stays_c_when_the_newest_test_program_try_was_blocked_on_todays_c() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-notest-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let plain = bench("pending", "bench", "blake3:today", "");
        // No try at all: an ordinary piece.
        assert!(!no_test_possible_now(&ledger, &plain));
        driver_try(
            &ledger,
            "u-bench",
            "d-000000000001",
            "blocked",
            "blake3:today",
            1_000,
        );
        assert!(no_test_possible_now(&ledger, &plain));
        // The answer was about other C: the plan's source_hash moved on.
        let moved = bench("pending", "bench", "blake3:tomorrow", "");
        assert!(!no_test_possible_now(&ledger, &moved));
        // Not pending.
        let verified = bench("verified", "bench", "blake3:today", "");
        assert!(!no_test_possible_now(&ledger, &verified));
        // The piece holding main keeps its own state.
        let main = bench("pending", "main", "blake3:today", "");
        assert!(!no_test_possible_now(&ledger, &main));
        // A test program written by hand: an ordinary piece again; named
        // but missing, it still has none.
        let named = bench(
            "pending",
            "bench",
            "blake3:today",
            "\n[oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u-bench/driver.c\"\nrust_crate = \"u_bench_rs\"\n",
        );
        assert!(no_test_possible_now(&ledger, &named));
        std::fs::write(root.join("migration/units/u-bench/driver.c"), "int x;\n").expect("driver");
        assert!(test_program_present(&root, &named));
        assert!(!no_test_possible_now(&ledger, &named));
        std::fs::remove_file(root.join("migration/units/u-bench/driver.c")).expect("removed");
        // A newer try that is red: the newest decides, by the order the
        // records say, not by its id.
        driver_try(
            &ledger,
            "u-bench",
            "d-000000000000",
            "red",
            "blake3:today",
            2_000,
        );
        assert!(!no_test_possible_now(&ledger, &plain));
        driver_try(
            &ledger,
            "u-bench",
            "d-000000000002",
            "blocked",
            "blake3:today",
            3_000,
        );
        assert!(no_test_possible_now(&ledger, &plain));
        let records = attempts::load_unit_driver_attempts(&ledger, "u-bench").expect("records");
        assert_eq!(
            newest_driver_attempt(&ledger, &records).map(|r| r.id.as_str()),
            Some("d-000000000002")
        );
        // A try in progress waits for its answer, whatever came before.
        driver_try(
            &ledger,
            "u-bench",
            "d-000000000003",
            "in-progress",
            "blake3:today",
            500,
        );
        assert!(!no_test_possible_now(&ledger, &plain));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The answer "no test program can be written" holds only while the
    /// piece's test links what it linked when the model answered
    /// (docs/BEYOND-LEAVES-DESIGN.md, the u-node run of 2026-12-09): an old
    /// answer, recorded before tries said what they linked, holds while the
    /// test links nothing else; a plan that gives the piece a piece it
    /// needs makes it an ordinary piece again, to be asked anew.
    #[test]
    fn a_blocked_answer_holds_only_for_what_the_test_linked() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-notest-linked-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let plan_of = |bench_extra: &str, cmark_extra: &str| -> Plan {
            let text = format!(
                "schema_version = 1\n\n\
                 [[unit]]\nid = \"u-bench\"\nstatus = \"pending\"\nfiles = [\"bench.c\"]\n\
                 symbols = [\"bench\"]\nsource_hash = \"blake3:today\"\n{bench_extra}\n\
                 [[unit]]\nid = \"u-cmark\"\nstatus = \"pending\"\nfiles = [\"cmark.c\"]\n\
                 symbols = [\"cmark\"]\n{cmark_extra}\n\
                 [[unit]]\nid = \"u-alloc\"\nstatus = \"pending\"\nfiles = [\"alloc.c\"]\n\
                 symbols = [\"alloc\"]\n"
            );
            std::fs::create_dir_all(ledger.plan_path().parent().expect("dir")).expect("dir");
            std::fs::write(ledger.plan_path(), &text).expect("plan written");
            Plan::parse(std::path::Path::new("plan.toml"), &text).expect("plan")
        };
        let holds = |plan: &Plan| {
            let unit = plan.unit("u-bench").expect("u-bench");
            let in_plan = no_test_possible_in(&ledger, plan, unit);
            // The plan file holds the same plan: both read it alike.
            assert_eq!(no_test_possible_now(&ledger, unit), in_plan);
            in_plan
        };

        // Linked with nothing, answered before tries recorded their link.
        let alone = plan_of("", "");
        driver_try(
            &ledger,
            "u-bench",
            "d-000000000001",
            "blocked",
            "blake3:today",
            1_000,
        );
        assert!(
            holds(&alone),
            "an old answer holds while nothing else is linked"
        );

        // A new plan: the piece needs u-cmark (a variable it reads).
        let needs = plan_of("needs = [\"u-cmark\"]\n", "");
        assert_eq!(
            linked_ids(&needs, needs.unit("u-bench").expect("unit")),
            Some(vec!["u-cmark".to_string()])
        );
        assert!(
            !holds(&needs),
            "asked again after the plan changed its link"
        );

        // Asked again under that plan, the model answered blocked again.
        driver_try_linked(
            &ledger,
            "u-bench",
            "d-000000000002",
            "blocked",
            "blake3:today",
            2_000,
            &["u-cmark"],
        );
        assert!(holds(&needs));
        // …which no longer holds under the old plan either.
        assert!(!holds(&alone));

        // The link changes again: u-cmark now calls u-alloc, which the
        // piece's test therefore links too.
        let deeper = plan_of("needs = [\"u-cmark\"]\n", "depends_on = [\"u-alloc\"]\n");
        assert_eq!(
            linked_ids(&deeper, deeper.unit("u-bench").expect("unit")),
            Some(vec!["u-alloc".to_string(), "u-cmark".to_string()])
        );
        assert!(!holds(&deeper));

        // What it links now unknown (an invalid plan): the answer binds
        // nothing.
        let records = attempts::load_unit_driver_attempts(&ledger, "u-bench").expect("records");
        let unit = needs.unit("u-bench").expect("unit");
        assert!(no_test_possible(
            unit,
            false,
            &records,
            Some(&["u-cmark".to_string()])
        ));
        assert!(!no_test_possible(unit, false, &records, None));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The answer binds when it was the model's first (lz4's u-bench:
    /// nothing had been refused), or when the check that refused its test
    /// programs was today's (cmark's u-scanners, 2026-12-09: refused twice
    /// by a mutation check since made fairer, the answer was about the
    /// check, not the piece).
    #[test]
    fn an_answer_after_refusals_binds_only_under_todays_rules() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-notest-rules-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let plain = bench("pending", "bench", "blake3:today", "");
        let rules = crate::driver::DRIVER_RULES;
        let mut at = 1_000;
        let mut answer = |turns: &[&str], driver_rules: u32| {
            at += 1_000;
            driver_try_ruled(
                &ledger,
                "u-bench",
                &format!("d-{at:012}"),
                "blocked",
                "blake3:today",
                at,
                &[],
                turns,
                driver_rules,
            );
            no_test_possible_now(&ledger, &plain)
        };
        let after_refusals = ["generate", "repair", "repair"];
        // An old record, the model's first answer: binds.
        assert!(answer(&["generate"], 0));
        // An old record, blocked after two refused turns: does not.
        assert!(!answer(&after_refusals, 0));
        // The same after refusals under today's rules: binds.
        assert!(answer(&after_refusals, rules));
        // Under the rules one lower: does not.
        assert!(!answer(&after_refusals, rules - 1));
        // A first answer binds whatever rules it records.
        assert!(answer(&["generate"], rules - 1));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The status line and the program line say it, in the plan's words.
    #[test]
    fn the_status_and_program_lines_say_a_piece_stays_c_for_lack_of_a_test_program() {
        let mut r = report(VerdictState::Missing, None, &[]);
        r.status = "pending".into();
        r.no_test_possible = true;
        assert_eq!(
            r.render_line(None),
            "status: u1 [pending] stays C — asked for its test program, the model answered that \
             none can check it plan=fresh verdict=no verdict"
        );
        assert!(serde_json::to_string(&r)
            .unwrap()
            .ends_with(",\"no_test_possible\":true}"));
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-notest-line-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let plan = Plan::parse(
            std::path::Path::new("plan.toml"),
            "schema_version = 1\n\n\
             [[unit]]\nid = \"u-a\"\nstatus = \"verified\"\nsymbols = [\"a\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\nrust_crate = \"u_a_rs\"\n\n\
             [[unit]]\nid = \"u-bench\"\nstatus = \"pending\"\nsymbols = [\"b\"]\n\n\
             [[unit]]\nid = \"u-main\"\nstatus = \"pending\"\nsymbols = [\"main\"]\n",
        )
        .expect("plan");
        std::fs::create_dir_all(ledger.unit_dir("u-a").join("u_a_rs")).expect("crate");
        assert_eq!(
            program_line(&ledger, &plan, &["u-bench".to_string()]),
            "the program as it stands: 1 of 2 pieces in Rust (u-main holds main; u-bench has no \
             test program that can check it)"
        );
        assert_eq!(
            no_test_possible_refusal("u-bench"),
            "u-bench stays in C for now: asked for its test program, the model answered that \
             none can check it — nothing else is affected (to ask again: harness gen-driver \
             u-bench)"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The line about the exported program, in its three forms.
    #[test]
    fn the_export_line_in_its_three_forms() {
        use crate::export::{ExportRecord, ExportState, RecordCrate};
        let record = ExportRecord {
            schema: crate::export::RECORD_SCHEMA_NAME.into(),
            schema_version: crate::export::RECORD_SCHEMA_VERSION,
            to: "/home/p/cmark-rust".into(),
            name: "cmark".into(),
            written_at: "2026-12-14T09:30:00Z".into(),
            program: RecordCrate {
                unit: "u-main".into(),
                digest: "blake3:m".into(),
            },
            pieces: Vec::new(),
            files: 12,
        };
        assert_eq!(
            export_line(&record, &ExportState::Written),
            "the Rust program: written to /home/p/cmark-rust on 2026-12-14 UTC"
        );
        let two = ExportState::Changed {
            units: vec!["u-buffer".into(), "u-main".into()],
        };
        // A long path: one name, always, even past the width.
        assert_eq!(
            export_line(&record, &two),
            "the Rust program: written to /home/p/cmark-rust on 2026-12-14 UTC; changed since: \
             u-buffer and 1 more"
        );
        assert_eq!(
            export_line(&record, &ExportState::Gone),
            "the Rust program: was written to /home/p/cmark-rust on 2026-12-14 UTC; that folder is \
             no longer there"
        );
        // A short path: both names; of eight, as many as fit.
        let short = ExportRecord {
            to: "/p".into(),
            ..record.clone()
        };
        assert_eq!(
            export_line(&short, &two),
            "the Rust program: written to /p on 2026-12-14 UTC; changed since: u-buffer, u-main"
        );
        let many = ExportState::Changed {
            units: (1..=8).map(|i| format!("u{i}")).collect(),
        };
        assert_eq!(
            export_line(&short, &many),
            "the Rust program: written to /p on 2026-12-14 UTC; changed since: u1, u2, u3, u4 \
             and 4 more"
        );
        // Shorter names fit, and more than five are never named.
        let eight = ExportState::Changed {
            units: "abcdefgh".chars().map(String::from).collect(),
        };
        assert_eq!(
            export_line(&short, &eight),
            "the Rust program: written to /p on 2026-12-14 UTC; changed since: a, b, c, d, e and \
             3 more"
        );
        // Fewer names as the path grows, within 100 columns with `status: `.
        let middle = ExportRecord {
            to: "/home/p/x".into(),
            ..record.clone()
        };
        assert_eq!(
            export_line(&middle, &many),
            "the Rust program: written to /home/p/x on 2026-12-14 UTC; changed since: u1, u2 \
             and 6 more"
        );
        for line in [
            export_line(&short, &many),
            export_line(&short, &eight),
            export_line(&middle, &many),
            export_line(&record, &ExportState::Written),
            export_line(&short, &ExportState::Gone),
        ] {
            assert!(format!("status: {line}").chars().count() <= 100, "{line}");
        }
    }

    /// A write recorded before the person adopted the folder was made on
    /// another computer ([`crate::export::written_elsewhere`]): the line
    /// says so and names the command that writes it here (with the open
    /// tool); a write recorded after the adoption is this computer's.
    #[test]
    fn a_write_recorded_before_the_adoption_was_made_elsewhere() {
        crate::adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-export-elsewhere-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let mut ctx = target(
            &root,
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"",
        );
        let ledger = Ledger::of(&ctx);
        std::fs::create_dir_all(ledger.dir()).expect("ledger");
        std::fs::write(ledger.dir().join("facts.jsonl"), "").expect("facts");
        std::fs::write(
            ledger.plan_path(),
            "schema_version = 1\n\n[[unit]]\nid = \"u-a\"\nstatus = \"verified\"\n\
             symbols = [\"a\"]\nfiles = []\n",
        )
        .expect("plan");
        let record = crate::export::ExportRecord {
            schema: crate::export::RECORD_SCHEMA_NAME.into(),
            schema_version: crate::export::RECORD_SCHEMA_VERSION,
            to: "/Users/someone/t-rust".into(),
            name: "t".into(),
            written_at: "2026-12-14T09:30:00Z".into(),
            program: crate::export::RecordCrate {
                unit: "u-a".into(),
                digest: "blake3:x".into(),
            },
            pieces: Vec::new(),
            files: 1,
        };
        let write_record = || {
            crate::ledger::write_atomic(
                &crate::export::record_path(&ledger),
                &record.to_bytes().expect("bytes"),
            )
            .expect("record");
        };
        write_record();
        // Neither made here nor adopted: nothing says it is ours.
        assert!(crate::export::written_elsewhere(&ctx));
        std::thread::sleep(std::time::Duration::from_millis(20));
        crate::adopt::adopt(&root).expect("adopt");
        let canonical = root.canonicalize().expect("root");
        ctx.root = canonical.clone();
        ctx.ledger = canonical.join("migration");
        assert!(crate::export::written_elsewhere(&ctx));
        assert_eq!(
            export_line_now(&ctx).as_deref(),
            Some(
                "the Rust program: written to /Users/someone/t-rust on another computer, before \
                 you adopted this folder; `harness export --to <folder>` writes it here"
            )
        );
        ctx.tool = Some("t-x".into());
        assert_eq!(
            export_line_now(&ctx).as_deref(),
            Some(
                "the Rust program: written to /Users/someone/t-rust on another computer, before \
                 you adopted this folder; `harness export --to <folder> --tool t-x` writes it here"
            )
        );
        ctx.tool = None;
        // Written again here, after the adoption: this computer's write.
        std::thread::sleep(std::time::Duration::from_millis(20));
        write_record();
        crate::adopt::made_here(&ctx.root, &crate::export::record_path(&ledger)).expect("listed");
        assert!(!crate::export::written_elsewhere(&ctx));
        assert_ne!(
            export_line_now(&ctx)
                .as_deref()
                .map(|l| l.contains("another computer")),
            Some(true)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Read from a target: no line without a record; written, changed and
    /// gone as the crates and the folder stand.
    #[test]
    fn the_export_line_read_from_the_target() {
        // The test process's own adoption file, never the person's.
        crate::adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "ruharness-status-export-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        std::fs::create_dir_all(&root).expect("root");
        crate::adopt::note_created_here(&root);
        let ctx = target(
            &root,
            "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"",
        );
        let ledger = Ledger::of(&ctx);
        std::fs::create_dir_all(ledger.dir()).expect("ledger");
        std::fs::write(
            ledger.plan_path(),
            "schema_version = 1\n\n\
             [[unit]]\nid = \"u-a\"\nstatus = \"verified\"\nsymbols = [\"a\"]\n\n\
             [unit.oracle]\nkind = \"c-abi-differential\"\nrust_crate = \"u_a_rs\"\n",
        )
        .expect("plan");
        let krate = ledger.unit_dir("u-a").join("u_a_rs");
        std::fs::create_dir_all(krate.join("src")).expect("crate");
        std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"u_a_rs\"\n").expect("w");
        std::fs::write(krate.join("src/lib.rs"), "pub fn a() {}\n").expect("w");
        assert_eq!(export_line_now(&ctx), None, "no record, no line");

        let to = root.join("out");
        std::fs::create_dir_all(&to).expect("out");
        let marker = crate::export::Marker {
            schema: crate::export::SCHEMA_NAME.into(),
            schema_version: crate::export::SCHEMA_VERSION,
            written_at: "2026-12-14T09:30:00Z".into(),
            tool: None,
            program: "t".into(),
            program_crate: crate::export::MarkerCrate {
                unit: "u-a".into(),
                crate_name: "u_a_rs".into(),
                digest: "blake3:x".into(),
            },
            pieces: Vec::new(),
            files: vec!["Cargo.toml".into()],
        };
        std::fs::write(
            to.join(crate::export::MARKER_FILE),
            marker.to_bytes().expect("bytes"),
        )
        .expect("marker");
        let unit = Plan::load(&ledger.plan_path())
            .expect("plan")
            .unit("u-a")
            .expect("unit")
            .clone();
        let record = crate::export::ExportRecord {
            schema: crate::export::RECORD_SCHEMA_NAME.into(),
            schema_version: crate::export::RECORD_SCHEMA_VERSION,
            to: to.to_string_lossy().into_owned(),
            name: "t".into(),
            written_at: "2026-12-14T09:30:00Z".into(),
            program: crate::export::RecordCrate {
                unit: "u-a".into(),
                digest: crate::program::crate_digest_of(&unit, &krate).expect("digest"),
            },
            pieces: Vec::new(),
            files: 1,
        };
        crate::ledger::write_atomic(
            &crate::export::record_path(&ledger),
            &record.to_bytes().expect("bytes"),
        )
        .expect("record");
        let shown = to.display();
        assert_eq!(
            export_line_now(&ctx).as_deref(),
            Some(format!("the Rust program: written to {shown} on 2026-12-14 UTC").as_str())
        );
        std::fs::write(krate.join("src/lib.rs"), "pub fn a() { }\n").expect("w");
        assert_eq!(
            export_line_now(&ctx).as_deref(),
            Some(
                format!(
                    "the Rust program: written to {shown} on 2026-12-14 UTC; changed since: u-a"
                )
                .as_str()
            )
        );
        std::fs::remove_dir_all(&to).expect("rm");
        assert_eq!(
            export_line_now(&ctx).as_deref(),
            Some(
                format!(
                    "the Rust program: was written to {shown} on 2026-12-14 UTC; that folder is no \
                     longer there"
                )
                .as_str()
            )
        );
        std::fs::write(crate::export::record_path(&ledger), b"not a record").expect("w");
        assert_eq!(export_line_now(&ctx), None, "a corrupt record, no line");
        let _ = std::fs::remove_dir_all(&root);
    }
}
