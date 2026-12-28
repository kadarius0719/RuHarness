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
use crate::error::Error;
use crate::ledger::Ledger;
use crate::plan::{Plan, Unit};
use crate::ruled_out::First;
use crate::status::VerdictState;
use crate::test_program::{TestProgramState, UNREADABLE_DIGEST};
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
    /// Its test program in place, measured again (`harness gen-driver
    /// --measure-again`): no model is asked. What comes after is read again
    /// once the measure is made.
    Measure {
        /// Its Rust comes next. Else a try of it waits for the person, once
        /// it can be accepted or made again.
        then_rust: bool,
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
            Step::TestProgram { .. } | Step::Measure { .. } => "its test program",
            Step::Rust { .. } | Step::Start { .. } => "its Rust",
        }
    }

    /// A finished try of this step exists.
    pub fn earlier_try(&self) -> bool {
        match *self {
            Step::TestProgram { earlier_try, .. }
            | Step::Rust { earlier_try }
            | Step::Start { earlier_try } => earlier_try,
            Step::Measure { .. } => false,
        }
    }
}

/// Who a run asks for a piece's Rust: the provider and the model of its
/// `migrate` steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asks {
    /// The provider's name.
    pub provider: String,
    /// The model.
    pub model: String,
}

impl Asks {
    /// As `migrate` resolves it: the flags given, then `[llm.migrate]`, then
    /// `[llm]`.
    pub fn resolve(
        llm: &crate::config::LlmSection,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> Asks {
        let stage = llm.migrate.as_ref();
        let of = |flag: Option<&str>, stage: Option<&String>, all: &String| {
            flag.map_or_else(|| stage.unwrap_or(all).clone(), str::to_string)
        };
        Asks {
            provider: of(
                provider,
                stage.and_then(|s| s.provider.as_ref()),
                &llm.provider,
            ),
            model: of(model, stage.and_then(|s| s.model.as_ref()), &llm.model),
        }
    }
}

/// A try at a piece's Rust whose answer is kept ([`crate::not_judged`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptTry {
    /// What judges it ([`crate::waiting::WaitingTry::kept_way`]).
    pub way: String,
    /// The command that sets it aside, where a run leaves it alone and
    /// `way` does not name that one already.
    pub drop: Option<String>,
    /// Whom it was asked of, when a run that asks the same goes on with it;
    /// else why none does. A run's `migrate` gives no note and no requester,
    /// and each of the two makes another try, whose answer this is not.
    pub asked_of: Result<Asks, &'static str>,
}

impl KeptTry {
    /// `w`, as [`crate::waiting::waiting_of`] found it.
    pub fn of(w: &crate::waiting::WaitingTry, tool: Option<&str>) -> KeptTry {
        let r = &w.record;
        // The harness goes on with a repair it asked for by itself.
        let by_itself = attempts::repair_note_by(r) && w.beyond.is_none();
        let asked_of = if r.requester.is_some() {
            Err("this one was asked for in the cockpit's chat")
        } else if r.seeded_from.is_some() && !by_itself {
            Err("this one began from an earlier try, with a note")
        } else {
            Ok(Asks {
                provider: r.provider.clone(),
                model: r.model.clone(),
            })
        };
        KeptTry {
            way: w.kept_way(tool, ""),
            drop: w.beyond.is_none().then(|| w.drop_with(tool)),
            asked_of,
        }
    }

    /// The same, where the piece's next step is `step`.
    pub fn before(w: &crate::waiting::WaitingTry, step: Step, tool: Option<&str>) -> KeptTry {
        match step {
            Step::TestProgram { .. } => KeptTry::of(&w.clone().after_a_new_test_program(), tool),
            _ => KeptTry::of(w, tool),
        }
    }

    /// Whether a run that asks `asks` goes on with it.
    fn is_of(&self, asks: &Asks) -> bool {
        self.asked_of.as_ref() == Ok(asks)
    }
}

/// What a piece is now, as the rule reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    /// In Rust and accepted (a re-check may be due: that is not the run's).
    InRust,
    /// The plan set it aside (`status = "blocked"`): why no command can move
    /// it, and what to do, where that is known
    /// ([`crate::program::stands_still`]).
    SetAside(Option<String>),
    /// The plan keeps it, set aside, and it is no piece of the program: why
    /// ([`crate::program::no_piece`]).
    NoPiece(String),
    /// Another harness command is writing its records right now.
    Busy,
    /// Something must be put right before it can move: the words say what.
    NeedsAttention(String),
    /// The judge said no at its last check: of its accepted Rust, or of
    /// its newest try, made for today's C and test program.
    Failing,
    /// A try waits for a hand-off answer, and `Step` comes next: that try's,
    /// or first its test program's when that does not count today.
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
    /// A try at its Rust has its answer, kept because the judge could say
    /// nothing of it ([`crate::not_judged`]): the step that comes next (its
    /// Rust, or first its test program's), and each such try, one at least.
    Kept(Step, Vec<KeptTry>),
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
    /// A try of it waits for a hand-off answer: running its step again reads
    /// the answer (or waits again).
    pub waiting: bool,
    /// A try at its Rust has its answer, which the judge could say nothing of
    /// ([`crate::not_judged`]), and is one this run goes on with: its Rust's
    /// step judges it first ([`crate::waiting::KEPT_ASKS_ONLY`]).
    pub kept: bool,
}

/// Why a run leaves a piece out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// No test program can check it.
    StaysC,
    /// The plan set it aside, as [`Now::SetAside`].
    SetAside(Option<String>),
    /// It is no piece of the program any more ([`Now::NoPiece`]).
    NoPiece(String),
    /// Another harness command is working on it.
    Busy,
    /// Its C uses what the rules cannot grant: the sentence.
    CannotMove(String),
    /// The piece holding `main`, movable but for its judge: the whole-program
    /// check is off, so nobody has said yet how the program is run
    /// ([`Start::check_off`]): the sentence.
    CheckOff(String),
    /// Something must be put right first: what.
    NeedsAttention(String),
    /// The judge said no at its last check.
    Failing,
    /// A try passed and waits to be accepted: its id.
    GreenWaits(String),
    /// A try waits for an answer (only when the run does not take such a
    /// piece, as the cockpit's does not).
    Waiting,
    /// Its Rust is kept, not judged yet ([`crate::not_judged`]), in the same
    /// case, or because the try is not one the run goes on with.
    Kept {
        /// The step that comes next: its Rust's, or its test program's first.
        step: Step,
        /// What judges it ([`KeptTry::way`]).
        way: String,
        /// Why the run does not, when it goes on with its own, and the
        /// command that sets the try aside ([`KeptTry::drop`]).
        not_the_runs: Option<(String, Option<String>)>,
    },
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
            Why::SetAside(None) => "set aside: the plan marks it blocked".into(),
            Why::SetAside(Some(why)) => format!("set aside: {why}"),
            Why::NoPiece(why) => format!("set aside: {why}, {}", status::NO_PIECE_WORDS),
            Why::Busy => "another harness command is working on it".into(),
            // The sentence names the piece first; said after its id, it
            // is said once.
            Why::CannotMove(why) | Why::CheckOff(why) => why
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
            Why::Kept {
                step,
                way,
                not_the_runs,
            } => {
                let whose = not_the_runs.as_ref().map_or_else(String::new, |(why, _)| {
                    format!("; a run goes on with its own tries only, and {why}")
                });
                let or = (not_the_runs.as_ref().and_then(|(_, drop)| drop.as_ref()))
                    .map_or_else(String::new, |drop| {
                        format!("; or `{drop}` sets it aside, and the run asks a model anew")
                    });
                let first = match step {
                    Step::Measure { .. } => " --measure-again",
                    Step::TestProgram { again: true, .. } => " --promote",
                    _ => "",
                };
                let first = match step {
                    Step::Rust { .. } | Step::Start { .. } => String::new(),
                    _ => format!(
                        "its test program comes first (`{}`), then ",
                        cmd(&format!("gen-driver {id}{first}"))
                    ),
                };
                format!("its Rust is kept, not judged yet{whose}: {first}{way}{or}")
            }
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
    /// The units the plan keeps that are no piece of the program any more
    /// ([`Now::NoPiece`]), named with why: with none left out, every piece
    /// that is not taken is in Rust, whatever stands here.
    pub no_pieces: Vec<LeftOut>,
    /// How many pieces are in Rust and accepted already.
    pub in_rust: usize,
}

/// The rule. `pieces` are the plan's pieces in its execution order. A run
/// takes a piece that is still C, can move, is not set aside, does not stay
/// C, is not failing and has no green try waiting to be accepted; a piece
/// that waits on a hand-off answer, or whose answer is kept, only with
/// `asks` (the command line runs its step again: answered, it goes on; the
/// cockpit's chat answers its own and leaves such a piece out). A kept
/// answer it takes only when it is of a try the run goes on with
/// ([`KeptTry::asked_of`]): any other try would ask anew. The piece holding `main`
/// comes last, and only when every other piece still C is one the run
/// takes and its judge is on.
pub fn plan_run(pieces: &[Piece], asks: Option<&Asks>) -> RunPlan {
    let mut plan = RunPlan::default();
    let mut starts: Vec<&Piece> = Vec::new();
    for p in pieces {
        if let Now::NoPiece(why) = &p.now {
            plan.no_pieces.push(LeftOut {
                id: p.id.clone(),
                why: Why::NoPiece(why.clone()),
            });
            continue;
        }
        if p.start.is_some() {
            starts.push(p);
            continue;
        }
        match decide(p, asks) {
            Decision::InRust => plan.in_rust += 1,
            Decision::Take(step, waiting) => plan.taken.push(Taken {
                id: p.id.clone(),
                step,
                waiting,
                kept: matches!(p.now, Now::Kept(..)),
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
                return Decision::Leave(Why::CheckOff(off.clone()));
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
        let decision = match decide(p, asks) {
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
                kept: matches!(p.now, Now::Kept(..)),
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
fn decide(p: &Piece, asks: Option<&Asks>) -> Decision {
    match &p.now {
        Now::InRust => return Decision::InRust,
        Now::SetAside(why) => return Decision::Leave(Why::SetAside(why.clone())),
        Now::NoPiece(why) => return Decision::Leave(Why::NoPiece(why.clone())),
        Now::Busy => return Decision::Leave(Why::Busy),
        Now::NeedsAttention(why) => return Decision::Leave(Why::NeedsAttention(why.clone())),
        Now::Failing => return Decision::Leave(Why::Failing),
        Now::GreenWaits(id) => return Decision::Leave(Why::GreenWaits(id.clone())),
        Now::StaysC => return Decision::Leave(Why::StaysC),
        Now::MovesLast | Now::Waiting(_) | Now::Kept(..) | Now::Next(_) => {}
    }
    if let Some(why) = &p.cannot_move {
        return Decision::Leave(Why::CannotMove(why.clone()));
    }
    match &p.now {
        Now::Waiting(_) if asks.is_none() => Decision::Leave(Why::Waiting),
        Now::Waiting(step) => Decision::Take(*step, true),
        Now::Kept(step, tries) => {
            if asks.is_some_and(|a| tries.iter().any(|t| t.is_of(a))) {
                return Decision::Take(*step, false);
            }
            let first = tries.first();
            // One no command goes on with says so, and nothing else.
            let beyond = first.is_some_and(|t| t.drop.is_none());
            let not_the_runs = asks.and(first).filter(|_| !beyond).map(|t| {
                let why = match &t.asked_of {
                    Err(why) => (*why).to_string(),
                    Ok(of) => format!(
                        "this one was asked of {} through {}",
                        crate::text::safe_line(&of.model),
                        crate::text::safe_line(&of.provider)
                    ),
                };
                (why, t.drop.clone())
            });
            Decision::Leave(Why::Kept {
                step: match beyond {
                    true => Step::Rust { earlier_try: false },
                    false => *step,
                },
                way: first.map_or_else(String::new, |t| t.way.clone()),
                not_the_runs,
            })
        }
        Now::Next(step) => Decision::Take(*step, false),
        _ => Decision::Leave(Why::MovesLast(Vec::new())),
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
    Ok(pieces_and_reports(ctx, ledger, plan, facts)?.0)
}

/// What [`status::unit_report`] says of each piece, by its id.
pub type Reports = std::collections::BTreeMap<String, status::UnitReport>;

/// [`pieces_now`] with the reports the pieces were read from, for whoever
/// asks more of them: the reading is the dear part.
pub fn pieces_and_reports(
    ctx: &TargetContext,
    ledger: &Ledger,
    plan: &Plan,
    facts: &Facts,
) -> Result<(Vec<Piece>, Reports), Error> {
    let order = plan.execution_order()?;
    let lookup = deps::Lookup::new(plan);
    let features = crate::features::FeaturesNow::compute(
        ctx,
        facts,
        &crate::features::FeatureSnapshot::load(ctx),
    );
    let mut pieces = Vec::new();
    let mut starts = Vec::new();
    let mut reports = Reports::new();
    for unit in order {
        let r = status::unit_report_in(ctx, ledger, facts, &lookup, unit, features.as_ref())?;
        let piece = piece_now(ctx, ledger, facts, &lookup, unit, &r)?;
        reports.insert(unit.id.clone(), r);
        if piece.start.is_some() {
            starts.push(piece);
        } else {
            pieces.push(piece);
        }
    }
    pieces.extend(starts);
    Ok((pieces, reports))
}

/// One piece as the rule reads it (see [`pieces_now`]).
fn piece_now(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    lookup: &deps::Lookup<'_>,
    unit: &Unit,
    r: &status::UnitReport,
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
    let now = now_of(ctx, ledger, facts, lookup, unit, r, start.as_ref())?;
    Ok(Piece {
        id: unit.id.clone(),
        now,
        cannot_move: grants::cannot_move_refusal_in(facts, unit, ctx.tool.as_deref()),
        start,
    })
}

/// What a unit the plan set aside is, from its report.
pub fn set_aside(r: &status::UnitReport) -> Now {
    match (&r.no_piece, &r.stands_still, &r.way_on) {
        (Some(why), _, _) => Now::NoPiece(why.clone()),
        (None, Some(why), Some(way)) => Now::SetAside(Some(format!("{why}; {way}"))),
        _ => Now::SetAside(None),
    }
}

/// What `unit` is now: the cockpit's states (its `unit_state`), read from
/// the same records, folded into the rule's.
fn now_of(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    lookup: &deps::Lookup<'_>,
    unit: &Unit,
    r: &status::UnitReport,
    start: Option<&Start>,
) -> Result<Now, Error> {
    let cmd = |c: &str| crate::runtime_view::command_line(c, ctx.tool.as_deref());
    let id = &unit.id;
    let st = r.status.as_str();
    if st == "blocked" {
        return Ok(set_aside(r));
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
    if let Some(part) = &r.part_out_of_date {
        return Ok(Now::NeedsAttention(part.words()));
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
    // on the word of a test program whose measure no longer stands. Of a
    // piece still C, a measure nobody made again yet is the run's own step,
    // which asks no model; measured again and red, its next step is a new
    // test program. Only what a person must do leaves it out.
    let done = matches!(st, "verified" | "merged");
    let first = (r.test_program_leaning.as_ref()).map(|l| l.comes_first(done));
    let measure = !done && first == Some(First::Measure);
    if !measure && first.is_some_and(|f| f != First::NewTestProgram) {
        if let Some(words) = r.test_program_words() {
            return Ok(Now::NeedsAttention(words));
        }
    }
    if let Some(words) = r.linked_words() {
        return Ok(Now::NeedsAttention(words));
    }
    if present && r.made_elsewhere {
        return Ok(Now::NeedsAttention(format!(
            "it was last checked elsewhere, not in this folder on this computer: {} checks it here",
            cmd(&format!("verify {id}"))
        )));
    }
    // The words of `state status`.
    let disagreement = r
        .disagreement(ctx.tool.as_deref())
        .map(|(said, to_do)| format!("{said}; {to_do}"));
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
            // Of a piece already accepted, `state status` says more: what
            // changed, and the way out.
            return Ok(Now::NeedsAttention(match disagreement.filter(|_| done) {
                Some(words) => words,
                None => "its Rust folder holds code no try of the harness made".into(),
            }));
        }
    }
    if present
        && !r.verdict.stale.is_empty()
        && done
        && r.verdict.green == Some(true)
        && r.a_quiet_recheck_is_due()
    {
        return Ok(Now::InRust);
    }
    if let Some(words) = disagreement {
        return Ok(Now::NeedsAttention(words));
    }
    // A re-check was made and ended with no verdict: what it said to do.
    if let Some(n) = r.not_judged.as_ref().filter(|_| present) {
        return Ok(Now::NeedsAttention(format!(
            "{}: {}",
            r.stale_in_words(),
            n.to_do(ctx.tool.as_deref())
        )));
    }
    if present && !r.verdict.stale.is_empty() {
        return Ok(Now::NeedsAttention(format!(
            "{}: `{}` checks it again",
            r.stale_in_words(),
            cmd(&format!("verify {id}"))
        )));
    }
    if present && r.verdict.green == Some(false) {
        // What its next Rust is judged by, before it is left to the person.
        return Ok(match (measure, r.only_cut_off_words(ctx.tool.as_deref())) {
            (true, _) => Now::Next(Step::Measure { then_rust: false }),
            (false, Some(words)) => Now::NeedsAttention(words),
            (false, None) => Now::Failing,
        });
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
    let (unit_source, driver) = match attempts::current_binding_in(ctx, lookup, facts, unit) {
        Ok(binding) => binding,
        Err(e) if e.is_not_found() => (UNREADABLE_DIGEST.into(), UNREADABLE_DIGEST.into()),
        Err(e) => return Err(e),
    };
    let test_program = if start.is_some() {
        TestProgramState::None
    } else {
        crate::test_program::check_now(ctx, ledger, facts, lookup, unit)?.state
    };
    let test_step = Step::TestProgram {
        again: test_program == TestProgramState::OutOfDate,
        earlier_try: finished(&driver_records),
    };
    let rust_step = |earlier_try| match start {
        Some(_) => Step::Start { earlier_try },
        None => Step::Rust { earlier_try },
    };
    // Its test program first while that does not count: no Rust is judged by
    // it, not even one that is answered already.
    let first_step = |rust| match (start, test_program) {
        _ if measure => Step::Measure { then_rust: true },
        (Some(_), _) | (None, TestProgramState::Ready) => rust,
        _ => test_step,
    };
    // Its kept answer is judged before anything else is done with it.
    let now = (unit_source.as_str(), driver.as_str());
    let waiting = crate::waiting::waiting_of(ledger, &records, &driver_records, now);
    let step = first_step(rust_step(finished(&records)));
    let kept: Vec<KeptTry> = (waiting.iter())
        .filter(|w| w.not_judged.is_some())
        .map(|w| KeptTry::before(w, step, ctx.tool.as_deref()))
        .collect();
    if !kept.is_empty() {
        return Ok(Now::Kept(step, kept));
    }
    let new_test_program_next = !measure && test_program != TestProgramState::Ready;
    if waiting.iter().any(|w| w.holds_up(new_test_program_next)) {
        return Ok(Now::Waiting(step));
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
    let of_today = |a: &AttemptRecord| a.unit_source == unit_source && a.driver == driver;
    let said_no = attempts::newest(&records, |a| a.outcome != "in-progress", of_today)
        .is_some_and(|a| a.outcome == "red" && of_today(a));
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
    // Before a green try is accepted or a refused one tried again, too.
    if measure {
        let then_rust = green.is_none() && !said_no;
        return Ok(Now::Next(Step::Measure { then_rust }));
    }
    // A green try judged by such a test program cannot be accepted, and a
    // new test program would throw it away: the person says which.
    if let Some(words) = r.test_program_words().filter(|_| green.is_some()) {
        return Ok(Now::NeedsAttention(words));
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

    fn asks() -> Asks {
        Asks {
            provider: "p".into(),
            model: "m".into(),
        }
    }

    fn kept(asked_of: Result<Asks, &'static str>) -> Vec<KeptTry> {
        vec![KeptTry {
            way: format!(
                "`harness migrate u-kept` judges it, and {}",
                crate::waiting::KEPT_ASKS_ONLY
            ),
            drop: Some("harness drop-try u-kept --attempt=a-1".into()),
            asked_of,
        }]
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
        let plan = plan_run(&pieces, Some(&asks()));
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

    /// A unit that is no piece any more is named with why, apart from the
    /// pieces left out, so that nothing reads it as one that stays C; one
    /// set aside for another reason is left out.
    #[test]
    fn a_unit_that_is_no_piece_any_more_is_named_apart() {
        let why = "its file is no longer among the program's files";
        let mut main_gone = start(Now::NoPiece(why.into()), &["u-a"], None);
        main_gone.id = "u-old_main".into();
        let pieces = vec![
            piece("u-gone", Now::NoPiece(why.into())),
            main_gone,
            piece("u-a", Now::InRust),
            start(Now::MovesLast, &[], None),
        ];
        let plan = plan_run(&pieces, Some(&asks()));
        assert_eq!(ids(&plan), ["u-main"]);
        assert!(plan.left_out.is_empty(), "{:?}", plan.left_out);
        assert_eq!(plan.in_rust, 1);
        let named: Vec<String> = (plan.no_pieces.iter())
            .map(|l| format!("{}: {}", l.id, l.why.words(&l.id, None)))
            .collect();
        let said =
            "set aside: its file is no longer among the program's files, so it is no piece of the \
                    program";
        assert_eq!(
            named,
            [format!("u-gone: {said}"), format!("u-old_main: {said}")]
        );
    }

    /// Each reason a piece is left out, in the plan's order; a piece the
    /// rules cannot move is left out whatever its step.
    #[test]
    fn every_piece_left_out_has_its_reason() {
        let mut cannot = piece("u-net", Now::Next(FIRST));
        cannot.cannot_move = Some("u-net stays in C for now: its C uses the network".into());
        let pieces = vec![
            piece("u-stays", Now::StaysC),
            piece("u-aside", Now::SetAside(None)),
            cannot,
            piece("u-red", Now::Failing),
            piece("u-green", Now::GreenWaits("a-1b2c".into())),
            piece("u-busy", Now::Busy),
            piece("u-odd", Now::NeedsAttention("its records disagree".into())),
            piece("u-ok", Now::Next(RUST)),
        ];
        let plan = plan_run(&pieces, Some(&asks()));
        assert_eq!(ids(&plan), ["u-ok"]);
        assert_eq!(
            left(&plan),
            [
                ("u-stays", &Why::StaysC),
                ("u-aside", &Why::SetAside(None)),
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
            piece("u-kept", Now::Kept(RUST, kept(Ok(asks())))),
            start(Now::MovesLast, &["u-a"], None),
        ];
        let plan = plan_run(&pieces, Some(&asks()));
        assert_eq!(ids(&plan), ["u-a", "u-kept", "u-main"]);
        assert!(plan.taken[0].waiting && !plan.taken[0].kept);
        // An answer that is kept is judged: nobody is waited for.
        assert!(!plan.taken[1].waiting && plan.taken[1].kept);
        let plan = plan_run(&pieces, None);
        assert!(plan.taken.is_empty());
        assert_eq!(
            left(&plan),
            [
                ("u-a", &Why::Waiting),
                (
                    "u-kept",
                    &Why::Kept {
                        step: RUST,
                        way: kept(Ok(asks()))[0].way.clone(),
                        not_the_runs: None,
                    }
                ),
                ("u-main", &Why::MovesLast(vec!["u-a".to_string()])),
            ]
        );
    }

    /// A run goes on with its own tries only: a kept answer the chat asked
    /// for, one that began from a note, or one of another model is left out,
    /// with the reason and the command that judges it, and its test program's
    /// step before that when it comes first. With one of its own beside it,
    /// the piece is taken.
    #[test]
    fn a_kept_answer_that_is_not_the_runs_is_left_out_with_its_command() {
        let measure = Step::Measure { then_rust: true };
        let chat = Err("this one was asked for in the cockpit's chat");
        let other = Asks {
            provider: "mine".into(),
            ..asks()
        };
        let pieces = vec![
            piece("u-chat", Now::Kept(RUST, kept(chat.clone()))),
            piece("u-other", Now::Kept(measure, kept(Ok(other)))),
            piece(
                "u-both",
                Now::Kept(RUST, [kept(chat), kept(Ok(asks()))].concat()),
            ),
            start(Now::MovesLast, &["u-chat", "u-other", "u-both"], None),
        ];
        let plan = plan_run(&pieces, Some(&asks()));
        assert_eq!(ids(&plan), ["u-both"]);
        assert!(plan.taken[0].kept);
        let words: Vec<String> = (plan.left_out.iter())
            .map(|l| l.why.words(&l.id, None))
            .collect();
        assert_eq!(
            words[0],
            "its Rust is kept, not judged yet; a run goes on with its own tries only, and this \
             one was asked for in the cockpit's chat: `harness migrate u-kept` judges it, and \
             asks a model only if the judge says no to it; or `harness drop-try u-kept \
             --attempt=a-1` sets it aside, and the run asks a model anew"
        );
        assert_eq!(
            words[1],
            "its Rust is kept, not judged yet; a run goes on with its own tries only, and this \
             one was asked of m through mine: its test program comes first (`harness gen-driver \
             u-other --measure-again`), then `harness migrate u-kept` judges it, and asks a \
             model only if the judge says no to it; or `harness drop-try u-kept --attempt=a-1` \
             sets it aside, and the run asks a model anew"
        );
        assert!(words[2].contains("u-chat and u-other are still C"));
    }

    /// Whose a kept answer is, by its record: a repair the harness asks for
    /// by itself is a run's while it is of the test program in place.
    #[test]
    fn whose_a_kept_answer_is() {
        let of = |edit: &dyn Fn(&mut serde_json::Value), driver: &str| {
            let mut v = serde_json::json!({
                "schema": "attempt", "schema_version": 1, "id": "a-1", "unit": "u",
                "provider": "p", "provider_kind": "external", "model": "m",
                "prompt_digest": "", "unit_source": "c", "driver": "d", "toolchain": [],
                "outcome": "in-progress", "turns": [], "candidate_digest": "",
                "promoted": false,
            });
            edit(&mut v);
            let record: AttemptRecord = serde_json::from_value(v).unwrap();
            let w = crate::waiting::WaitingTry {
                unjudged: false,
                beyond: crate::waiting::beyond(&record, driver),
                record,
                dir: Default::default(),
                traces: Default::default(),
                request: None,
                written: None,
                not_judged: Some("why".into()),
            };
            // The rule of the command a run runs: no requester, no note.
            let run = crate::waiting::Asker {
                provider: "p",
                model: "m",
                requester: None,
                from: None,
            };
            let kept = KeptTry::of(&w, None);
            if w.record.seeded_from.is_none() {
                assert_eq!(kept.is_of(&asks()), run.made(&w.record));
            }
            // One no command goes on with names the way to set it aside.
            let says = kept.way.contains("drop-try u --attempt=a-1");
            assert_eq!((says, kept.drop.is_none()), (w.beyond.is_some(), says));
            kept.is_of(&asks())
        };
        let noted = |by: &'static str| {
            move |v: &mut serde_json::Value| {
                v["seeded_from"] = "a-0".into();
                v["steer_note"] = "n".into();
                v["note_by"] = by.into();
            }
        };
        assert!(of(&|_| {}, "d"));
        assert!(of(&|_| {}, "another"));
        assert!(!of(&|v| v["requester"] = "chat".into(), "d"));
        assert!(!of(&|v| v["model"] = "m2".into(), "d"));
        assert!(!of(&noted(attempts::NOTE_BY_SPEED), "d"));
        assert!(of(&noted(attempts::NOTE_BY_VARIES), "d"));
        assert!(!of(&noted(attempts::NOTE_BY_VARIES), "another"));
    }

    /// A test program measured again is a step of the run's own, whatever
    /// comes after it: the piece is taken, and one whose answer is kept is
    /// still said to be.
    #[test]
    fn a_measure_is_a_step_and_names_no_model() {
        let then_rust = Step::Measure { then_rust: true };
        assert_eq!(then_rust.words(), "its test program");
        assert!(!then_rust.earlier_try());
        let pieces = vec![
            piece("u-a", Now::Next(then_rust)),
            piece("u-kept", Now::Kept(then_rust, kept(Ok(asks())))),
            start(Now::MovesLast, &["u-a", "u-kept"], None),
        ];
        let plan = plan_run(&pieces, Some(&asks()));
        assert_eq!(ids(&plan), ["u-a", "u-kept", "u-main"]);
        assert_eq!(plan.taken[1].step, then_rust);
        assert!(!plan.taken[0].kept && plan.taken[1].kept);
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
        let plan = plan_run(&pieces, Some(&asks()));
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
        let plan = plan_run(&pieces, Some(&asks()));
        assert_eq!(ids(&plan), ["u-a"]);
        assert_eq!(plan.left_out[0].why, Why::CheckOff(off.into()));
        // The command line says it as it says any other piece that cannot
        // move: the refusal, the piece named once.
        assert_eq!(
            plan.left_out[0].why.words("u-main", None),
            "cannot move yet: the whole-program check is not configured"
        );
        // One whose own C cannot be granted is that, whatever its judge:
        // saying how the program is run would not move it.
        let mut held = start(Now::MovesLast, &["u-a"], Some(off));
        held.cannot_move = Some("u-main stays in C for now: its C uses the network".into());
        let plan = plan_run(&[piece("u-a", Now::Next(FIRST)), held], Some(&asks()));
        assert_eq!(
            plan.left_out[0].why,
            Why::CannotMove("u-main stays in C for now: its C uses the network".into())
        );

        let pieces = vec![
            piece("u-a", Now::InRust),
            start(Now::Next(Step::Start { earlier_try: true }), &[], None),
        ];
        let plan = plan_run(&pieces, Some(&asks()));
        assert_eq!(ids(&plan), ["u-main"]);
        assert_eq!(plan.taken[0].step, Step::Start { earlier_try: true });

        let pieces = vec![
            piece("u-a", Now::InRust),
            start(Now::GreenWaits("a-9".into()), &[], None),
        ];
        let plan = plan_run(&pieces, Some(&asks()));
        assert!(plan.taken.is_empty());
        assert_eq!(plan.left_out[0].why, Why::GreenWaits("a-9".into()));

        let pieces = vec![piece("u-a", Now::InRust), start(Now::InRust, &[], None)];
        let plan = plan_run(&pieces, Some(&asks()));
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
