//! The plan run's one rule: given what each piece of a plan is now, the
//! pieces a run takes, in order, each with the step it needs next, and the
//! pieces it leaves out, each with its reason. `harness run` follows it,
//! `harness plan`'s closing "next" line is made from it, and the cockpit's
//! "Run the plan" asks it which pieces to take.
//!
//! What a piece is now ([`Now`]) is read from the project's records: by
//! [`pieces_now`] for the command line, by the cockpit from the read model
//! it already holds. The rule itself ([`plan_run`]) reads nothing.

use crate::attempts::{self, AttemptRecord};
use crate::driver::DriverValidation;
use crate::error::Error;
use crate::ledger::Ledger;
use crate::plan::{Plan, Unit};
use crate::status::VerdictState;
use crate::{deps, grants, program, status, Facts, TargetContext};

/// The step a piece needs next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Its test program (`harness gen-driver`). `again`: the one in place is
    /// out of date, so a new one must also be put in its place
    /// (`--promote`). `earlier_try`: a finished try at its test program
    /// exists (`--retry`).
    TestProgram {
        /// The test program in place is out of date.
        again: bool,
        /// A finished try at its test program exists.
        earlier_try: bool,
    },
    /// Its Rust (`harness migrate`). `earlier_try`: a finished try at its
    /// Rust exists (`--retry`).
    Rust {
        /// A finished try at its Rust exists.
        earlier_try: bool,
    },
    /// The Rust of the piece holding `main`, judged as the whole program
    /// (`harness migrate`, no test program).
    Start {
        /// A finished try at its Rust exists.
        earlier_try: bool,
    },
}

impl Step {
    /// The step in the cockpit's words: `its test program` or `its Rust`.
    pub fn words(&self) -> &'static str {
        match self {
            Step::TestProgram { .. } => "its test program",
            Step::Rust { .. } | Step::Start { .. } => "its Rust",
        }
    }

    /// A finished try of this step exists.
    pub fn earlier_try(&self) -> bool {
        match *self {
            Step::TestProgram { earlier_try, .. }
            | Step::Rust { earlier_try }
            | Step::Start { earlier_try } => earlier_try,
        }
    }
}

/// What a piece is now, as the rule reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    /// In Rust and accepted (a re-check may be due: that is not the run's).
    InRust,
    /// The plan set it aside (`status = "blocked"`).
    SetAside,
    /// Another harness command is writing its records right now.
    Busy,
    /// Something must be put right before it can move: the words say what.
    NeedsAttention(String),
    /// The judge said no at its last check: of its accepted Rust, or of
    /// its newest try, made for today's C and test program.
    Failing,
    /// A try of `Step` waits for a hand-off answer.
    Waiting(Step),
    /// A try passed the judge and waits to be accepted: its id.
    GreenWaits(String),
    /// Asked for its test program, the model answered that none can check
    /// it: it stays C.
    StaysC,
    /// The piece holding `main`, while it cannot move yet (see
    /// [`Piece::start`] for what is in its way).
    MovesLast,
    /// It can take `Step` now.
    Next(Step),
}

/// What is in the way of the piece holding `main`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Start {
    /// The other pieces still C, in the plan's order
    /// ([`crate::program::still_c`]).
    pub still_c: Vec<String>,
    /// Why its judge, the whole-program check, is off
    /// ([`crate::program::whole_program_off_refusal`]); `None` when on.
    pub check_off: Option<String>,
}

/// One piece as the rule reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Its id.
    pub id: String,
    /// What it is now.
    pub now: Now,
    /// Why it stays C whatever is done: its C uses what the rules cannot
    /// grant ([`crate::grants::cannot_move_refusal`]); `None` = it can move.
    pub cannot_move: Option<String>,
    /// For the piece holding `main` only: what is in its way.
    pub start: Option<Start>,
}

/// A piece the run takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// Its id.
    pub id: String,
    /// The step it needs next.
    pub step: Step,
    /// A try of that step waits for a hand-off answer: running the step
    /// again reads the answer (or waits again).
    pub waiting: bool,
}

/// Why a run leaves a piece out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// No test program can check it.
    StaysC,
    /// The plan set it aside.
    SetAside,
    /// Another harness command is working on it.
    Busy,
    /// Its C uses what the rules cannot grant, or (for the piece holding
    /// `main`) its judge is off: the sentence.
    CannotMove(String),
    /// Something must be put right first: what.
    NeedsAttention(String),
    /// The judge said no at its last check.
    Failing,
    /// A try passed and waits to be accepted: its id.
    GreenWaits(String),
    /// A try waits for an answer (only when the run does not take such a
    /// piece, as the cockpit's does not).
    Waiting,
    /// The piece holding `main`: it moves last, and these pieces stay C
    /// after this run.
    MovesLast(Vec<String>),
}

impl Why {
    /// The reason in one plain phrase, with the command that is the way out
    /// where there is one, spelled for `tool`: `stays C`, `a try passed and
    /// waits: harness promote u-z a-1b2c`.
    pub fn words(&self, id: &str, tool: Option<&str>) -> String {
        let cmd = |c: &str| crate::runtime_view::command_line(c, tool);
        match self {
            Why::StaysC => "stays C: no test program can check it".into(),
            Why::SetAside => "set aside: the plan marks it blocked".into(),
            Why::Busy => "another harness command is working on it".into(),
            // The sentence names the piece first; said after its id, it
            // is said once.
            Why::CannotMove(why) => why
                .strip_prefix(&format!("{id} "))
                .unwrap_or(why)
                .to_string(),
            Why::NeedsAttention(why) => format!("needs attention first: {why}"),
            Why::Failing => format!(
                "the judge said no at its last check; to try again: {} --retry",
                cmd(&format!("migrate {id}"))
            ),
            Why::GreenWaits(attempt) => format!(
                "a try passed and waits: {}",
                cmd(&format!("promote {id} {attempt}"))
            ),
            Why::Waiting => "waits for an answer".into(),
            Why::MovesLast(still) => format!(
                "it holds the program's start and moves last, but {} {} C",
                named(still),
                if still.len() == 1 {
                    "is still"
                } else {
                    "are still"
                }
            ),
        }
    }
}

/// Ids in a sentence: `u-a`, `u-a and u-b`, `u-a, u-b and u-c`, at most
/// five named.
pub fn named(ids: &[String]) -> String {
    const MAX: usize = 5;
    if ids.len() > MAX {
        return format!("{} and {} more", ids[..MAX].join(", "), ids.len() - MAX);
    }
    match ids {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A piece the run leaves out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// Its id.
    pub id: String,
    /// Why.
    pub why: Why,
}

/// What a run would do now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunPlan {
    /// The pieces it takes, in order: the plan's execution order, the piece
    /// holding `main` last.
    pub taken: Vec<Taken>,
    /// The pieces it leaves out, in the same order.
    pub left_out: Vec<LeftOut>,
    /// How many pieces are in Rust and accepted already.
    pub in_rust: usize,
}

/// The rule. `pieces` are the plan's pieces in its execution order. A run
/// takes a piece that is still C, can move, is not set aside, does not stay
/// C, is not failing and has no green try waiting to be accepted; a piece
/// that waits on a hand-off answer only with `take_waiting` (the command
/// line runs its step again: answered, it goes on; the cockpit's chat
/// answers its own and leaves such a piece out). The piece holding `main`
/// comes last, and only when every other piece still C is one the run
/// takes and its judge is on.
pub fn plan_run(pieces: &[Piece], take_waiting: bool) -> RunPlan {
    let mut plan = RunPlan::default();
    let mut starts: Vec<&Piece> = Vec::new();
    for p in pieces {
        if p.start.is_some() {
            starts.push(p);
            continue;
        }
        match decide(p, take_waiting) {
            Decision::InRust => plan.in_rust += 1,
            Decision::Take(step, waiting) => plan.taken.push(Taken {
                id: p.id.clone(),
                step,
                waiting,
            }),
            Decision::Leave(why) => plan.left_out.push(LeftOut {
                id: p.id.clone(),
                why,
            }),
        }
    }
    for p in starts {
        let start = p.start.clone().unwrap_or_default();
        // It moves once its judge is on and every piece still C is one
        // this run moves first.
        let gate = |step: Step, waiting: bool| {
            if let Some(off) = &start.check_off {
                return Decision::Leave(Why::CannotMove(off.clone()));
            }
            let stays: Vec<String> = start
                .still_c
                .iter()
                .filter(|id| !plan.taken.iter().any(|t| &t.id == *id))
                .cloned()
                .collect();
            if stays.is_empty() {
                Decision::Take(step, waiting)
            } else {
                Decision::Leave(Why::MovesLast(stays))
            }
        };
        let decision = match decide(p, take_waiting) {
            Decision::Take(step, waiting) => gate(step, waiting),
            // Its step once the others are in Rust: read again then.
            Decision::Leave(Why::MovesLast(_)) => gate(Step::Start { earlier_try: false }, false),
            other => other,
        };
        match decision {
            Decision::InRust => plan.in_rust += 1,
            Decision::Take(step, waiting) => plan.taken.push(Taken {
                id: p.id.clone(),
                step,
                waiting,
            }),
            Decision::Leave(why) => plan.left_out.push(LeftOut {
                id: p.id.clone(),
                why,
            }),
        }
    }
    plan
}

enum Decision {
    InRust,
    Take(Step, bool),
    Leave(Why),
}

/// One piece on its own: in Rust, taken with its step, or left out. The
/// piece holding `main` while it waits for the others reads as left out
/// with an empty list, which [`plan_run`] fills in.
fn decide(p: &Piece, take_waiting: bool) -> Decision {
    match &p.now {
        Now::InRust => return Decision::InRust,
        Now::SetAside => return Decision::Leave(Why::SetAside),
        Now::Busy => return Decision::Leave(Why::Busy),
        Now::NeedsAttention(why) => return Decision::Leave(Why::NeedsAttention(why.clone())),
        Now::Failing => return Decision::Leave(Why::Failing),
        Now::GreenWaits(id) => return Decision::Leave(Why::GreenWaits(id.clone())),
        Now::StaysC => return Decision::Leave(Why::StaysC),
        Now::MovesLast | Now::Waiting(_) | Now::Next(_) => {}
    }
    if let Some(why) = &p.cannot_move {
        return Decision::Leave(Why::CannotMove(why.clone()));
    }
    match p.now {
        Now::Waiting(_) if !take_waiting => Decision::Leave(Why::Waiting),
        Now::Waiting(step) => Decision::Take(step, true),
        Now::Next(step) => Decision::Take(step, false),
        _ => Decision::Leave(Why::MovesLast(Vec::new())),
    }
}

/// What the state of a piece's test program is (the cockpit's "no test
/// program", "test program ready" and "test program out of date").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestProgramState {
    /// No driver configured, or its file is missing.
    None,
    /// The driver exists and the judge takes it: a generated one with a
    /// green validation of today's C and driver, or one written by hand (no
    /// validation record and no generation attempts — `migrate`'s own rule).
    Ready,
    /// A generated driver whose validation is missing, red, of other
    /// inputs, or resting on a planted bug no longer ruled out or on none
    /// planted where there are places for them
    /// ([`crate::ruled_out::leaning`]): `migrate` refuses it until it is
    /// made or measured again.
    OutOfDate,
}

/// The binding of inputs that could not be read: no record carries it.
pub const UNREADABLE_DIGEST: &str = "blake3:unreadable";

/// The state of `unit`'s test program, with `unit_source` and `driver` its
/// current binding (`driver` empty when the file is missing, or
/// [`UNREADABLE_DIGEST`]) and `dependencies` the C of the pieces it calls
/// today ([`crate::deps::Stand::OriginalC`]; `None` when they cannot be
/// computed). With `streams` (the unit has the stream allowance today) a
/// generated driver checked before test programs could make streams is out
/// of date. `validation` is the unit's validation record as read.
pub fn test_program_state(
    ledger: &Ledger,
    unit: &Unit,
    unit_source: &str,
    driver: &str,
    dependencies: Option<&[deps::Dependency]>,
    streams: bool,
    validation: Option<&DriverValidation>,
) -> TestProgramState {
    let complete = unit.oracle_kind() == Some("c-abi-differential")
        && unit.oracle_param_str("driver").is_some()
        && unit.oracle_param_str("rust_crate").is_some();
    if !complete || driver.is_empty() || driver == UNREADABLE_DIGEST {
        return TestProgramState::None;
    }
    let record = ledger.driver_validation_path(&unit.id);
    let generated = ledger.unit_dir(&unit.id).join("driver-attempts").exists();
    if !record.exists() && !generated {
        return TestProgramState::Ready;
    }
    match validation {
        Some(v)
            if v.is_fresh_green(unit_source, driver, dependencies, streams)
                && crate::ruled_out::leaning(ledger, unit, v, None).is_none() =>
        {
            TestProgramState::Ready
        }
        _ => TestProgramState::OutOfDate,
    }
}

/// Every piece of `plan` as the rule reads it, in its execution order, the
/// piece holding `main` last: read from the project's records the way the
/// cockpit reads them.
pub fn pieces_now(
    ctx: &TargetContext,
    ledger: &Ledger,
    plan: &Plan,
    facts: &Facts,
) -> Result<Vec<Piece>, Error> {
    let order = plan.execution_order()?;
    let lookup = deps::Lookup::new(plan);
    let features = crate::features::FeaturesNow::compute(
        ctx,
        facts,
        &crate::features::FeatureSnapshot::load(ctx),
    );
    let mut pieces = Vec::new();
    let mut starts = Vec::new();
    for unit in order {
        let piece = piece_now(ctx, ledger, facts, &lookup, unit, features.as_ref())?;
        if piece.start.is_some() {
            starts.push(piece);
        } else {
            pieces.push(piece);
        }
    }
    pieces.extend(starts);
    Ok(pieces)
}

/// One piece as the rule reads it (see [`pieces_now`]).
fn piece_now(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    lookup: &deps::Lookup<'_>,
    unit: &Unit,
    features: Option<&crate::features::FeaturesNow>,
) -> Result<Piece, Error> {
    let plan = lookup.plan();
    let start = if unit.holds_main() {
        Some(Start {
            still_c: program::still_c(ledger, plan, unit)?,
            check_off: program::whole_program_off_refusal(ctx, &unit.id),
        })
    } else {
        None
    };
    let now = now_of(ctx, ledger, facts, lookup, unit, features, start.as_ref())?;
    Ok(Piece {
        id: unit.id.clone(),
        now,
        cannot_move: grants::cannot_move_refusal_in(facts, unit, ctx.tool.as_deref()),
        start,
    })
}

/// What `unit` is now: the cockpit's states (its `unit_state`), read from
/// the same records, folded into the rule's.
fn now_of(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    lookup: &deps::Lookup<'_>,
    unit: &Unit,
    features: Option<&crate::features::FeaturesNow>,
    start: Option<&Start>,
) -> Result<Now, Error> {
    let cmd = |c: &str| crate::runtime_view::command_line(c, ctx.tool.as_deref());
    let id = &unit.id;
    let r = status::unit_report_in(ctx, ledger, facts, lookup, unit, features)?;
    let st = r.status.as_str();
    if st == "blocked" {
        return Ok(Now::SetAside);
    }
    if r.write_in_flight.is_some() {
        return Ok(Now::Busy);
    }
    if let Some(attempt) = &r.promotion_interrupted {
        return Ok(Now::NeedsAttention(format!(
            "accepting try {attempt} was cut short: {} puts it right",
            cmd(&format!("verify {id}"))
        )));
    }
    if !r.source_fresh {
        return Ok(Now::NeedsAttention(format!(
            "its C changed since the plan: run {}, then {}",
            cmd("scan"),
            cmd("plan")
        )));
    }
    let present = r.verdict.state == VerdictState::Present;
    // What its Rust was judged by comes before the judgement: Rust accepted
    // on the word of a test program whose measure no longer stands. A
    // measure nobody made again yet is made first too: it needs no model.
    // Measured again and red, a piece still C goes on below, and its next
    // step is a new test program.
    let done = matches!(st, "verified" | "merged");
    let leaning = r.test_program_leaning.as_ref();
    let measure_first = |l: &crate::ruled_out::Leaning| {
        Now::NeedsAttention(format!("its test program is out of date: {}", l.words()))
    };
    if let Some(l) = leaning.filter(|l| done || !l.not_passed_since) {
        return Ok(measure_first(l));
    }
    if present && r.made_elsewhere {
        return Ok(Now::NeedsAttention(format!(
            "its last check was made on another computer: {} makes it here",
            cmd(&format!("verify {id}"))
        )));
    }
    let records = attempts::load_unit_attempts(ledger, id)?;
    if let Some(digest) = attempts::unit_crate_digest(ledger, unit)? {
        let recorded = records
            .iter()
            .any(|a| !a.candidate_digest.is_empty() && a.candidate_digest == digest);
        let judged = present
            && crate::Verdict::load(&ledger.verdict_latest_path(id))
                .is_ok_and(|v| !v.inputs.rust_crate.is_empty())
            && !r.verdict.stale.iter().any(|s| s == "rust-crate");
        if !recorded && !judged {
            return Ok(Now::NeedsAttention(
                "its Rust folder holds code no try of the harness made".into(),
            ));
        }
    }
    if present && !r.verdict.stale.is_empty() {
        if done && r.verdict.green == Some(true) && r.only_a_recheck_is_due() {
            return Ok(Now::InRust);
        }
        return Ok(Now::NeedsAttention(format!(
            "its last check is out of date: {} checks it again",
            cmd(&format!("verify {id}"))
        )));
    }
    if r.contradiction {
        return Ok(Now::NeedsAttention(format!(
            "its records disagree: {} checks it again",
            cmd(&format!("verify {id}"))
        )));
    }
    if present && r.verdict.green == Some(false) {
        return Ok(Now::Failing);
    }
    if done && r.fresh_green() {
        return Ok(Now::InRust);
    }
    if st != "pending" {
        return Ok(Now::NeedsAttention(format!(
            "its plan status is {}",
            st.replace('-', " ")
        )));
    }
    let driver_records = attempts::load_unit_driver_attempts(ledger, id)?;
    let finished = |rs: &[AttemptRecord]| rs.iter().any(|a| a.outcome != "in-progress");
    let in_progress = |rs: &[AttemptRecord]| rs.iter().any(|a| a.outcome == "in-progress");
    let (unit_source, driver) = match attempts::current_binding_in(ctx, lookup, facts, unit) {
        Ok(binding) => binding,
        Err(e) if e.is_not_found() => (UNREADABLE_DIGEST.into(), UNREADABLE_DIGEST.into()),
        Err(e) => return Err(e),
    };
    let test_program = if start.is_some() {
        TestProgramState::None
    } else {
        let validation = DriverValidation::load(&ledger.driver_validation_path(id)).ok();
        let dependencies = deps::as_recorded(
            ctx,
            facts,
            lookup,
            unit,
            deps::Stand::OriginalC,
            validation
                .as_ref()
                .map_or(&[], |v| v.inputs.dependencies.as_slice()),
        );
        let streams = grants::driver_grant(facts, unit) == grants::DriverGrant::Streams;
        test_program_state(
            ledger,
            unit,
            &unit_source,
            &driver,
            dependencies.as_deref(),
            streams,
            validation.as_ref(),
        )
    };
    let test_step = Step::TestProgram {
        again: test_program == TestProgramState::OutOfDate,
        earlier_try: finished(&driver_records),
    };
    let rust_step = |earlier_try| match start {
        Some(_) => Step::Start { earlier_try },
        None => Step::Rust { earlier_try },
    };
    if in_progress(&records) || in_progress(&driver_records) {
        return Ok(Now::Waiting(if in_progress(&driver_records) {
            test_step
        } else {
            rust_step(finished(&records))
        }));
    }
    // A green try that can be accepted (the cockpit's menu rule): made for
    // today's C and test program, judged under today's exported variables,
    // not accepted yet.
    let green = records.iter().find(|a| {
        let older_plan = crate::Verdict::load(
            &attempts::attempt_dir(ledger, id, &a.id).join("attempt-verdict.json"),
        )
        .is_ok_and(|v| v.inputs.exports_differ(&unit.variables));
        a.outcome == "green"
            && a.turns.last().is_some_and(|t| t.result == "green")
            && a.unit_source == unit_source
            && a.driver == driver
            && !older_plan
            && !a.promoted
    });
    // The judge said no to its newest try, made for today's C and test
    // program: a run leaves it out (trying again asks for a new try, which
    // is the person's call). A try made before either changed is old news.
    // The cockpit's own reading does not say this: its run tries the piece
    // again.
    let said_no = newest_try(ledger, &records)
        .is_some_and(|a| a.outcome == "red" && a.unit_source == unit_source && a.driver == driver);
    if let Some(start) = start {
        if let Some(a) = green {
            return Ok(Now::GreenWaits(a.id.clone()));
        }
        if !start.still_c.is_empty() || start.check_off.is_some() {
            return Ok(Now::MovesLast);
        }
        if said_no {
            return Ok(Now::Failing);
        }
        return Ok(Now::Next(rust_step(!records.is_empty())));
    }
    if r.no_test_possible && test_program == TestProgramState::None && green.is_none() {
        return Ok(Now::StaysC);
    }
    // A green try judged by such a test program cannot be accepted, and a
    // new test program would throw it away: the person says which.
    if let Some(l) = leaning.filter(|_| green.is_some()) {
        return Ok(measure_first(l));
    }
    if let Some(a) = green {
        return Ok(Now::GreenWaits(a.id.clone()));
    }
    if said_no && test_program == TestProgramState::Ready {
        return Ok(Now::Failing);
    }
    Ok(Now::Next(match test_program {
        TestProgramState::Ready => rust_step(!records.is_empty()),
        _ => test_step,
    }))
}

/// The newest of a unit's Rust tries, as
/// [`status::newest_driver_attempt`] finds the newest test-program try:
/// the one whose `attempt.json` was written last, ties broken by the
/// larger id. Tries still waiting for an answer are not counted.
fn newest_try<'a>(ledger: &Ledger, records: &'a [AttemptRecord]) -> Option<&'a AttemptRecord> {
    records
        .iter()
        .filter(|r| r.outcome != "in-progress")
        .max_by_key(|r| {
            let written = std::fs::metadata(
                attempts::attempt_dir(ledger, &r.unit, &r.id).join("attempt.json"),
            )
            .and_then(|m| m.modified())
            .ok();
            (written, r.id.clone())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(id: &str, now: Now) -> Piece {
        Piece {
            id: id.into(),
            now,
            cannot_move: None,
            start: None,
        }
    }

    fn start(now: Now, still_c: &[&str], check_off: Option<&str>) -> Piece {
        Piece {
            id: "u-main".into(),
            now,
            cannot_move: None,
            start: Some(Start {
                still_c: still_c.iter().map(|s| s.to_string()).collect(),
                check_off: check_off.map(str::to_string),
            }),
        }
    }

    const FIRST: Step = Step::TestProgram {
        again: false,
        earlier_try: false,
    };
    const RUST: Step = Step::Rust { earlier_try: false };

    fn ids(plan: &RunPlan) -> Vec<&str> {
        plan.taken.iter().map(|t| t.id.as_str()).collect()
    }

    fn left(plan: &RunPlan) -> Vec<(&str, &Why)> {
        plan.left_out
            .iter()
            .map(|l| (l.id.as_str(), &l.why))
            .collect()
    }

    /// Every piece still C that can move is taken in the plan's order, each
    /// with its own step; the piece holding `main` comes last, though the
    /// plan's order put it earlier, because every piece still C is taken.
    #[test]
    fn the_run_takes_every_piece_that_can_move_in_order_and_the_start_last() {
        let pieces = vec![
            start(Now::MovesLast, &["u-a", "u-b", "u-c"], None),
            piece("u-a", Now::Next(FIRST)),
            piece("u-done", Now::InRust),
            piece(
                "u-b",
                Now::Next(Step::TestProgram {
                    again: true,
                    earlier_try: true,
                }),
            ),
            piece("u-c", Now::Next(Step::Rust { earlier_try: true })),
        ];
        let plan = plan_run(&pieces, true);
        assert_eq!(ids(&plan), ["u-a", "u-b", "u-c", "u-main"]);
        assert_eq!(plan.taken[0].step, FIRST);
        assert_eq!(
            plan.taken[1].step,
            Step::TestProgram {
                again: true,
                earlier_try: true
            }
        );
        assert_eq!(plan.taken[2].step, Step::Rust { earlier_try: true });
        assert_eq!(plan.taken[3].step, Step::Start { earlier_try: false });
        assert!(plan.left_out.is_empty());
        assert_eq!(plan.in_rust, 1);
    }

    /// Each reason a piece is left out, in the plan's order; a piece the
    /// rules cannot move is left out whatever its step.
    #[test]
    fn every_piece_left_out_has_its_reason() {
        let mut cannot = piece("u-net", Now::Next(FIRST));
        cannot.cannot_move = Some("u-net stays in C for now: its C uses the network".into());
        let pieces = vec![
            piece("u-stays", Now::StaysC),
            piece("u-aside", Now::SetAside),
            cannot,
            piece("u-red", Now::Failing),
            piece("u-green", Now::GreenWaits("a-1b2c".into())),
            piece("u-busy", Now::Busy),
            piece("u-odd", Now::NeedsAttention("its records disagree".into())),
            piece("u-ok", Now::Next(RUST)),
        ];
        let plan = plan_run(&pieces, true);
        assert_eq!(ids(&plan), ["u-ok"]);
        assert_eq!(
            left(&plan),
            [
                ("u-stays", &Why::StaysC),
                ("u-aside", &Why::SetAside),
                (
                    "u-net",
                    &Why::CannotMove("u-net stays in C for now: its C uses the network".into())
                ),
                ("u-red", &Why::Failing),
                ("u-green", &Why::GreenWaits("a-1b2c".into())),
                ("u-busy", &Why::Busy),
                ("u-odd", &Why::NeedsAttention("its records disagree".into())),
            ]
        );
        let words: Vec<String> = plan
            .left_out
            .iter()
            .map(|l| l.why.words(&l.id, None))
            .collect();
        assert_eq!(words[0], "stays C: no test program can check it");
        assert_eq!(words[1], "set aside: the plan marks it blocked");
        // The rules' sentence names the piece: said after its id, once.
        assert_eq!(words[2], "stays in C for now: its C uses the network");
        assert_eq!(
            words[3],
            "the judge said no at its last check; to try again: harness migrate u-red --retry"
        );
        assert_eq!(
            words[4],
            "a try passed and waits: harness promote u-green a-1b2c"
        );
        assert_eq!(
            Why::GreenWaits("a-1".into()).words("u-x", Some("t-y")),
            "a try passed and waits: harness promote u-x a-1 --tool t-y"
        );
    }

    /// A piece that waits on an answer is taken on the command line (its
    /// step runs again) and left out where the chat answers its own.
    #[test]
    fn a_waiting_piece_is_taken_only_when_asked() {
        let pieces = vec![
            piece("u-a", Now::Waiting(RUST)),
            start(Now::MovesLast, &["u-a"], None),
        ];
        let plan = plan_run(&pieces, true);
        assert_eq!(ids(&plan), ["u-a", "u-main"]);
        assert!(plan.taken[0].waiting);
        let plan = plan_run(&pieces, false);
        assert!(plan.taken.is_empty());
        assert_eq!(
            left(&plan),
            [
                ("u-a", &Why::Waiting),
                ("u-main", &Why::MovesLast(vec!["u-a".to_string()])),
            ]
        );
    }

    /// The piece holding `main` stays out while a piece still C is one the
    /// run does not take, or while its judge is off; it is taken when it can
    /// move now, and left out with the others' reason when a try passed.
    #[test]
    fn the_start_moves_last_only_when_the_run_leaves_nothing_c() {
        let pieces = vec![
            piece("u-a", Now::Next(FIRST)),
            piece("u-b", Now::StaysC),
            start(Now::MovesLast, &["u-a", "u-b"], None),
        ];
        let plan = plan_run(&pieces, true);
        assert_eq!(ids(&plan), ["u-a"]);
        assert_eq!(
            plan.left_out[1].why,
            Why::MovesLast(vec!["u-b".to_string()])
        );
        assert_eq!(
            plan.left_out[1].why.words("u-main", None),
            "it holds the program's start and moves last, but u-b is still C"
        );

        let off = "u-main cannot move yet: the whole-program check is not configured";
        let pieces = vec![
            piece("u-a", Now::Next(FIRST)),
            start(Now::MovesLast, &["u-a"], Some(off)),
        ];
        let plan = plan_run(&pieces, true);
        assert_eq!(ids(&plan), ["u-a"]);
        assert_eq!(plan.left_out[0].why, Why::CannotMove(off.into()));

        let pieces = vec![
            piece("u-a", Now::InRust),
            start(Now::Next(Step::Start { earlier_try: true }), &[], None),
        ];
        let plan = plan_run(&pieces, true);
        assert_eq!(ids(&plan), ["u-main"]);
        assert_eq!(plan.taken[0].step, Step::Start { earlier_try: true });

        let pieces = vec![
            piece("u-a", Now::InRust),
            start(Now::GreenWaits("a-9".into()), &[], None),
        ];
        let plan = plan_run(&pieces, true);
        assert!(plan.taken.is_empty());
        assert_eq!(plan.left_out[0].why, Why::GreenWaits("a-9".into()));

        let pieces = vec![piece("u-a", Now::InRust), start(Now::InRust, &[], None)];
        let plan = plan_run(&pieces, true);
        assert!(plan.taken.is_empty() && plan.left_out.is_empty());
        assert_eq!(plan.in_rust, 2);
    }

    #[test]
    fn names_in_a_sentence() {
        let v = |n: usize| (1..=n).map(|i| format!("u-{i}")).collect::<Vec<_>>();
        assert_eq!(named(&v(1)), "u-1");
        assert_eq!(named(&v(2)), "u-1 and u-2");
        assert_eq!(named(&v(3)), "u-1, u-2 and u-3");
        assert_eq!(named(&v(7)), "u-1, u-2, u-3, u-4, u-5 and 2 more");
    }
}
