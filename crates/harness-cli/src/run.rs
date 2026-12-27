//! `harness run`: the whole plan from one command. Every piece a run takes
//! ([`harness_core::plan_run`], the rule the cockpit's "Run the plan"
//! follows) goes through its steps in turn, by calling the commands that
//! exist: its test program (`harness gen-driver`, with the flags the
//! cockpit gives it), then its Rust (`harness migrate`, which judges it,
//! checks it again in place and accepts it when green). The run itself
//! holds no lock and keeps no state: each step takes the ledger's lock and
//! lets it go, and running the command again goes on from what the
//! project's records say.

use anyhow::{Context, Result};
use harness_core::attempts::{self, AttemptRecord};
use harness_core::ledger::Ledger;
use harness_core::not_judged::KeptFor;
use harness_core::plan_run::{self, Asks, Step, Taken};
use harness_core::reach::OwnTests;
use harness_core::status::{self, HeldBack};
use harness_core::waiting::KEPT_ASKS_ONLY;
use harness_core::{Error, Facts, Plan, TargetContext};
use serde::Serialize;
use std::time::{Duration, Instant};

use crate::{gen_driver, out, report, TargetArg, EXIT_ORACLE_RED};

/// How many pieces in a row may end not moved before the run stops: past
/// that, the setup is the likelier cause than the pieces.
const NOT_MOVED_IN_A_ROW: usize = 3;

/// Arguments of `harness run`.
pub struct RunArgs {
    pub target: TargetArg,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub allow_unsandboxed: bool,
    pub list: bool,
    /// Where to write the program once every piece is in Rust, none waits for a
    /// check, the check on many real inputs found no difference and nothing holds
    /// the write back ([`status::holds_the_write_back`]) (`export --to`).
    pub to: Option<std::path::PathBuf>,
    /// The program's name for that (`export --name`).
    pub name: Option<String>,
    /// Once every piece is in Rust, go on to the check on many real inputs
    /// and the export (always, from the command line); `harness demo`
    /// takes those as a step of their own.
    pub then_finish: bool,
}

/// How one step ended.
enum Ended {
    /// It did what it is for.
    Done,
    /// The piece was not moved: why, in a sentence.
    NotMoved(String),
    /// Its Rust is kept, and the judge could say nothing of it. No fault of
    /// the set-up, which made that Rust and judged it as far as it goes.
    NotJudged {
        /// The pieces whose Rust was found to have a part in that.
        pieces: Vec<String>,
        /// What for.
        why: KeptFor,
    },
    /// The measure of its test program says why it is not moved, in a
    /// sentence: it did not pass, or could not be made for a reason of the
    /// piece's own C. A result, and no fault of the set-up, so it counts for
    /// nothing in [`NOT_MOVED_IN_A_ROW`].
    Measured(String),
    /// The same, of a measure that was made and did not pass.
    MeasuredRed(String),
    /// The run stops here, for a reason that is not the piece's: what to
    /// say, its kind for a script, and the step's own error.
    Stop(String, &'static str, anyhow::Error),
}

/// `run-piece`: a piece's turn begins.
#[derive(Serialize)]
struct PieceEvent<'a> {
    k: &'static str,
    unit: &'a str,
    index: usize,
    of: usize,
    /// `test-program` or `rust`: the first step it takes.
    step: &'static str,
}

/// `run-result`: a piece's turn ended.
#[derive(Serialize)]
struct ResultEvent<'a> {
    k: &'static str,
    unit: &'a str,
    /// `moved` (in Rust and accepted), `not-moved`, or `left-for-later`
    /// (the piece holding `main` when another piece is still C).
    result: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<&'a str>,
    seconds: u64,
}

/// `run-end`: the run is over, at its end or stopped.
#[derive(Serialize)]
struct EndEvent<'a> {
    k: &'static str,
    moved: &'a [String],
    not_moved: &'a [String],
    left_out: Vec<LeftOutEvent>,
    /// Why it stopped before its end: `waiting`, `locked`, `stale`,
    /// `provider`, `interrupted`, `not-moved-in-a-row`,
    /// `not-judged-in-a-row`; absent at its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    stopped: Option<&'static str>,
    seconds: u64,
}

#[derive(Serialize)]
struct LeftOutEvent {
    unit: String,
    why: String,
}

/// The step's kind for a `run-piece` event.
fn step_kind(step: &Step) -> &'static str {
    match step {
        Step::TestProgram { .. } | Step::Measure { .. } => "test-program",
        Step::Rust { .. } | Step::Start { .. } => "rust",
    }
}

/// A duration as a person says it: `12 s`, `4 min 12 s`, `1 h 12 min`.
pub(crate) fn spoken(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=59 => format!("{s} s"),
        60..=3599 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// "1 piece", "3 pieces".
fn pieces(n: usize) -> String {
    format!("{n} piece{}", if n == 1 { "" } else { "s" })
}

/// The project as a run reads it: the target, its ledger, plan and facts,
/// refused up front when the facts no longer describe the C (the steps
/// would each refuse it).
fn read(target: &TargetArg) -> Result<(TargetContext, Ledger, Plan, Facts)> {
    let (ctx, ledger, plan, facts, parts) = read_to_list(target)?;
    match parts {
        Some(why) => anyhow::bail!(why),
        None => Ok((ctx, ledger, plan, facts)),
    }
}

/// [`read`] for `--list`, which changes nothing: parts of a cut file that
/// are out of date refuse no list, and come back as the sentence that says
/// so. The scan is out of date with them then, most often.
#[allow(clippy::type_complexity)]
fn read_to_list(
    target: &TargetArg,
) -> Result<(TargetContext, Ledger, Plan, Facts, Option<String>)> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let plan_path = ledger.plan_path();
    if !plan_path.exists() {
        anyhow::bail!(
            "there is no plan yet: run `{}`, then `{}`",
            crate::hint(&ctx, "scan"),
            crate::hint(&ctx, "plan")
        );
    }
    let plan = Plan::load(&plan_path)?;
    plan.execution_order()
        .context("plan.toml is structurally invalid; fix it first")?;
    // Before the facts: `plan` is what puts parts right, whatever the scan
    // says (it scans again itself when it wrote the parts again).
    let parts = harness_core::cut::out_of_date(&ctx)?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    if parts.is_some() {
        return Ok((ctx, ledger, plan, facts, parts));
    }
    harness_core::program::is_scanned(&ctx, &facts)?;
    Ok((ctx, ledger, plan, facts, None))
}

/// Who answers, as a step would resolve it (flag, then the stage's
/// section, then `[llm]`): `external, model m`.
fn who(ctx: &TargetContext, args: &RunArgs) -> String {
    let llm = &ctx.config.llm;
    let resolve = |stage: Option<&harness_core::config::MigrateSection>| {
        let provider = args
            .provider
            .clone()
            .or_else(|| stage.and_then(|s| s.provider.clone()))
            .unwrap_or_else(|| llm.provider.clone());
        let model = args
            .model
            .clone()
            .or_else(|| stage.and_then(|s| s.model.clone()))
            .unwrap_or_else(|| llm.model.clone());
        format!(
            "{}, model {}",
            harness_core::text::safe_line(&provider),
            harness_core::text::safe_line(&model)
        )
    };
    let rust = resolve(llm.migrate.as_ref());
    let tests = resolve(llm.driver.as_ref());
    if rust == tests {
        rust
    } else {
        format!("{rust} (test programs: {tests})")
    }
}

/// This run's command line, as the person typed it (without `--json`):
/// what they run again to go on.
fn again() -> String {
    let words: Vec<String> = report::args()
        .iter()
        .map(|a| report::shell_quote(a))
        .collect();
    format!("harness {}", words.join(" "))
}

/// The one-piece command for `step` of `id`, with the model flags the
/// person fills in.
pub(crate) fn one_piece(ctx: &TargetContext, id: &str, step: &Step) -> String {
    match step {
        Step::TestProgram { .. } => crate::model_hint(ctx, &format!("gen-driver {id}")),
        Step::Measure { .. } => crate::hint(ctx, &format!("gen-driver {id} --measure-again")),
        Step::Rust { .. } | Step::Start { .. } => crate::model_hint(ctx, &format!("migrate {id}")),
    }
}

/// What a run does not take, for the lines and the events that name it: the
/// pieces it leaves out, then the units that are no piece any more.
fn not_taken(run: &plan_run::RunPlan) -> impl Iterator<Item = &plan_run::LeftOut> {
    run.left_out.iter().chain(&run.no_pieces)
}

/// The lines saying what the run leaves out, one per piece.
fn left_out_lines(ctx: &TargetContext, run: &plan_run::RunPlan) -> Vec<String> {
    not_taken(run)
        .map(|l| {
            format!(
                "run: left out: {} — {}",
                l.id,
                l.why.words(&l.id, ctx.tool.as_deref())
            )
        })
        .collect()
}

/// Say which pieces in Rust are not yet checked on the program as it
/// stands, why, and the one command that checks them all; apart, those that
/// command would pass over, each with what it waits for; and those whose
/// test program could not be measured, which ask for nothing.
fn say_behind(tool: Option<&str>, behind: &crate::behind::Behind) {
    if let Some(line) = behind.due_line(tool) {
        out(format!("run: {line}"));
    }
    for piece in &behind.due {
        out(format!("run:   {} — {}", piece.unit, piece.why));
    }
    if let Some(line) = behind.waits_line() {
        out(format!("run: {line}"));
    }
    for (_, why) in &behind.passed_over {
        out(format!("run:   {why}"));
    }
    for (unit, why) in &behind.unmeasured {
        out(format!("run: {unit}: {why}"));
    }
}

/// That pieces in Rust are behind, in one line; nothing when none is.
fn count_behind(tool: Option<&str>, behind: &crate::behind::Behind) {
    if let Some(line) = behind.line(tool) {
        out(format!("run: {line}"));
    }
}

/// The same where a run stops early: read anew, since the pieces it moved
/// may have put others behind. What cannot be read is not counted: the
/// reason the run stops is what must be said.
fn count_behind_now(target: &TargetArg, tool: Option<&str>) {
    if let Ok(behind) = crate::behind::read(target) {
        count_behind(tool, &behind);
    }
}

/// What a taken piece will go through, for `--list`. `why`: why its test
/// program in place is out of date ([`harness_core::test_program::check`]).
fn list_words(t: &Taken, why: Option<&str>) -> String {
    let why = why.map(|w| format!(": {w}")).unwrap_or_default();
    let what = match t.step {
        Step::TestProgram { again: true, .. } => {
            format!("a new test program (the one in place is out of date{why}), then its Rust")
        }
        Step::TestProgram { .. } => "its test program, then its Rust".into(),
        Step::Measure { then_rust } => format!(
            "its test program measured again, with no model (its check is out of date{why}){}",
            match then_rust {
                true => ", then its Rust",
                false => "; its try waits for you after that",
            }
        ),
        Step::Rust { .. } => "its Rust".into(),
        Step::Start { .. } => "its Rust, judged as the whole program".into(),
    };
    if t.kept {
        let when = match t.step {
            Step::Rust { .. } | Step::Start { .. } => "judged first",
            _ => "judged then",
        };
        format!("{what} (its answer is kept, not judged yet: {when}, which {KEPT_ASKS_ONLY})")
    } else if t.waiting {
        format!("{what} (a try waits for its answer)")
    } else {
        what
    }
}

/// `harness run`.
pub fn cmd_run(args: RunArgs) -> Result<u8> {
    let started = Instant::now();
    let (ctx, ledger, plan, facts) = if args.list {
        let (ctx, ledger, plan, facts, parts) = read_to_list(&args.target)?;
        match parts {
            Some(why) => out(format!("run: nothing would be run yet: {why}")),
            None => harness_core::program::is_planned(&ctx, &facts)?,
        }
        (ctx, ledger, plan, facts)
    } else {
        let read = read(&args.target)?;
        // A run goes to the end of the program, so it starts on the pieces the
        // program has today, as it ends on them.
        harness_core::program::is_planned(&read.0, &read.3)?;
        read
    };
    let tool = ctx.tool.as_deref();
    let asks = Asks::resolve(
        &ctx.config.llm,
        args.provider.as_deref(),
        args.model.as_deref(),
    );
    // One reading of the pieces: what the run takes, and which in Rust are
    // behind.
    let (pieces_now, reports) = plan_run::pieces_and_reports(&ctx, &ledger, &plan, &facts)?;
    let read_behind = || crate::behind::of(&ctx, &ledger, &facts, &plan, &reports);
    let rp = plan_run::plan_run(&pieces_now, Some(&asks));
    let n = rp.taken.len();
    let left_events = || {
        not_taken(&rp)
            .map(|l| LeftOutEvent {
                unit: l.id.clone(),
                why: l.why.words(&l.id, tool),
            })
            .collect::<Vec<_>>()
    };
    if args.list {
        if n == 0 {
            out("run: nothing to move now".into());
        } else {
            out(format!(
                "run: would move {}, one after another, with {}:",
                pieces(n),
                who(&ctx, &args)
            ));
            let lookup = harness_core::deps::Lookup::new(&plan);
            for (i, t) in rp.taken.iter().enumerate() {
                let unit = plan.unit(&t.id)?;
                let check =
                    harness_core::test_program::check_now(&ctx, &ledger, &facts, &lookup, unit)?;
                let why = check.out_of_date.as_ref().map(|l| l.why.as_str());
                out(format!(
                    "run:   {}. {} — {}",
                    i + 1,
                    t.id,
                    list_words(t, why)
                ));
            }
        }
        for line in left_out_lines(&ctx, &rp) {
            out(line);
        }
        for r in reports
            .values()
            .filter(|r| !matches!(r.status.as_str(), "verified" | "merged"))
        {
            for t in &r.tries_left {
                out(format!("run: {}: {}: {}", r.id, t.attempt, t.words));
            }
        }
        let behind = read_behind();
        if n == 0 {
            if behind.nothing_to_check() && rp.left_out.is_empty() {
                out("run: every piece is in Rust and accepted".into());
            }
            say_behind(tool, &behind);
        } else {
            count_behind(tool, &behind);
        }
        out("run: nothing was run (--list)".into());
        return Ok(0);
    }
    crate::require_sandbox(args.allow_unsandboxed, "harness run")?;
    let behind = read_behind();
    if n == 0 {
        if rp.left_out.is_empty() {
            out(if behind.nothing_to_check() {
                "run: every piece is in Rust and accepted — nothing to move".into()
            } else {
                "run: every piece is in Rust — nothing to move".into()
            });
            say_behind(tool, &behind);
            if !args.then_finish {
                return Ok(0);
            }
            return finish(&ctx, &ledger, &args, &behind);
        }
        out("run: nothing to move now".into());
        for line in left_out_lines(&ctx, &rp) {
            out(line);
        }
        say_behind(tool, &behind);
        if let Some(line) = export_goes_on(&ctx, &ledger, &args, &rp.left_out, &behind) {
            out(line);
        }
        report::event(&EndEvent {
            k: "run-end",
            moved: &[],
            not_moved: &[],
            left_out: left_events(),
            stopped: None,
            seconds: started.elapsed().as_secs(),
        });
        return Ok(0);
    }
    out(format!(
        "run: {} to move, one after another, with {}",
        pieces(n),
        who(&ctx, &args)
    ));
    // Inside `harness demo` the same command again would be refused.
    if args.then_finish {
        out("run: Ctrl-C stops it; run the same command again to go on from there".into());
    }
    for line in left_out_lines(&ctx, &rp) {
        out(line);
    }
    count_behind(tool, &behind);

    let mut moved: Vec<String> = Vec::new();
    let mut not_moved: Vec<String> = Vec::new();
    let mut in_a_row = 0usize;
    // The measures, one after another, that did not pass.
    let mut red_in_a_row = 0usize;
    let mut doctor_named = false;
    // The pieces, one after another, whose Rust could not be judged, and
    // those whose Rust has a part in that.
    let mut kept_in_a_row: Vec<(String, KeptFor)> = Vec::new();
    let mut stand_in_the_way: Vec<String> = Vec::new();
    let end = |moved: &[String], not_moved: &[String], stopped: Option<&'static str>| {
        report::event(&EndEvent {
            k: "run-end",
            moved,
            not_moved,
            left_out: left_events(),
            stopped,
            seconds: started.elapsed().as_secs(),
        });
    };
    for (i, t) in rp.taken.iter().enumerate() {
        let at = format!("run: piece {} of {n}, {}", i + 1, t.id);
        let piece_started = Instant::now();
        let had_before = answers_had(&ledger, &t.id);
        let left_for_later = |why: &str| {
            report::shown(format!("{at}: left for later — {why}"));
            report::event(&ResultEvent {
                k: "run-result",
                unit: &t.id,
                result: "left-for-later",
                why: Some(why),
                seconds: piece_started.elapsed().as_secs(),
            });
        };
        // The piece holding `main` moves only once every other piece is in
        // Rust: read again when its turn comes.
        let mut step = if matches!(t.step, Step::Start { .. }) {
            match step_now(&args.target, &t.id, &asks)? {
                Ok(step) => step,
                Err(why) => {
                    left_for_later(&why);
                    continue;
                }
            }
        } else {
            t.step
        };
        report::event(&PieceEvent {
            k: "run-piece",
            unit: &t.id,
            index: i + 1,
            of: n,
            step: step_kind(&step),
        });
        let mut ended = Ended::Done;
        if let Step::Measure { .. } = step {
            out(format!(
                "{at}: its test program is measured again; no model is asked"
            ));
            ended = measure(&args, &t.id);
            if matches!(ended, Ended::Done) {
                // What comes next is read from what the measure left.
                match step_now(&args.target, &t.id, &asks)? {
                    Ok(Step::Measure { .. }) => {
                        ended = Ended::Measured(
                            "its test program was measured again, and its check still does not \
                             count"
                                .into(),
                        )
                    }
                    Ok(next) => step = next,
                    Err(why) => {
                        left_for_later(&why);
                        continue;
                    }
                }
            }
        }
        if let (Step::TestProgram { again, .. }, Ended::Done) = (step, &ended) {
            out(format!("{at}: its test program"));
            ended = test_program(&args, &ledger, &t.id, again);
        }
        if matches!(ended, Ended::Done) {
            out(format!("{at}: its Rust"));
            ended = rust(&args, &t.id);
        }
        let took = spoken(piece_started.elapsed());
        let set_up_in_doubt = !matches!(ended, Ended::Measured(_) | Ended::MeasuredRed(_));
        let red = matches!(ended, Ended::MeasuredRed(_));
        red_in_a_row = if red { red_in_a_row + 1 } else { 0 };
        match ended {
            Ended::Done => {
                in_a_row = 0;
                kept_in_a_row.clear();
                moved.push(t.id.clone());
                report::shown(format!("{at}: in Rust and accepted ({took})"));
                report::event(&ResultEvent {
                    k: "run-result",
                    unit: &t.id,
                    result: "moved",
                    why: None,
                    seconds: piece_started.elapsed().as_secs(),
                });
            }
            Ended::NotJudged { pieces, why: kept } => {
                let why = "its Rust could not be judged yet, and is kept: the lines above say \
                           what stands in the way";
                // The set-up made it and judged it as far as it goes.
                in_a_row = 0;
                // Only an answer that is new to this run counts: one that was
                // there before it cost nothing now, kept or (its question for
                // a repair taken back on the way) not yet, and pieces that can
                // never be judged keep no run from the ones after them.
                let new = (answers_kept(&ledger, &t.id).iter()).any(|a| !had_before.contains(a));
                if new {
                    if kept_in_a_row.is_empty() {
                        stand_in_the_way.clear();
                    }
                    kept_in_a_row.push((t.id.clone(), kept));
                    for piece in pieces {
                        if !stand_in_the_way.contains(&piece) {
                            stand_in_the_way.push(piece);
                        }
                    }
                }
                not_moved.push(t.id.clone());
                report::shown(format!("{at}: not moved — {why} ({took})"));
                report::event(&ResultEvent {
                    k: "run-result",
                    unit: &t.id,
                    result: "not-moved",
                    why: Some(why),
                    seconds: piece_started.elapsed().as_secs(),
                });
                if new && kept_in_a_row.len() == NOT_MOVED_IN_A_ROW {
                    out(format!(
                        "run: stopped after the Rust of {NOT_MOVED_IN_A_ROW} pieces in a row \
                         could not be judged"
                    ));
                    count_behind_now(&args.target, tool);
                    end(&moved, &not_moved, Some("not-judged-in-a-row"));
                    let later = (rp.taken.get(i + 1)).map(|t| one_piece(&ctx, &t.id, &t.step));
                    anyhow::bail!(three_not_judged(
                        &kept_in_a_row,
                        &stand_in_the_way,
                        later.as_deref()
                    ));
                }
            }
            Ended::NotMoved(why) | Ended::Measured(why) | Ended::MeasuredRed(why) => {
                if set_up_in_doubt {
                    in_a_row += 1;
                    kept_in_a_row.clear();
                }
                not_moved.push(t.id.clone());
                report::shown(format!("{at}: not moved — {why} ({took})"));
                report::event(&ResultEvent {
                    k: "run-result",
                    unit: &t.id,
                    result: "not-moved",
                    why: Some(&why),
                    seconds: piece_started.elapsed().as_secs(),
                });
                // Once: a longer row says nothing new.
                if red_in_a_row == NOT_MOVED_IN_A_ROW && !doctor_named {
                    doctor_named = true;
                    out(format!(
                        "run: the test programs of {NOT_MOVED_IN_A_ROW} pieces in a row did not \
                         pass when measured again. A change in something they share, such as a \
                         header, explains that; if nothing they share was changed, `{}` checks \
                         the set-up",
                        crate::hint(&ctx, "doctor")
                    ));
                }
                if set_up_in_doubt && in_a_row == NOT_MOVED_IN_A_ROW {
                    out(format!(
                        "run: stopped after {NOT_MOVED_IN_A_ROW} pieces in a row were not moved"
                    ));
                    count_behind_now(&args.target, tool);
                    end(&moved, &not_moved, Some("not-moved-in-a-row"));
                    anyhow::bail!(
                        "when one piece after another is not moved, the setup is the likelier \
                         cause: run `{}`",
                        crate::hint(&ctx, "doctor")
                    );
                }
            }
            Ended::Stop(words, kind, e) => {
                if let Some(Error::Awaiting { path, .. }) = e.downcast_ref::<Error>() {
                    if let Some(refused) = refused_before(path) {
                        report::shown(format!("{at}: {refused}"));
                    }
                }
                report::shown(format!("{at}: {words}"));
                count_behind_now(&args.target, tool);
                end(&moved, &not_moved, Some(kind));
                return Err(e);
            }
        }
    }
    let total = spoken(started.elapsed());
    out(if not_moved.is_empty() && moved.len() == n {
        format!("run: done in {total}: {} moved", pieces(n))
    } else if not_moved.is_empty() {
        format!(
            "run: done in {total}: {} of {} moved",
            moved.len(),
            pieces(n)
        )
    } else {
        format!(
            "run: done in {total}: {} of {} moved; not moved: {}",
            moved.len(),
            pieces(n),
            plan_run::named(&not_moved)
        )
    });
    end(&moved, &not_moved, None);
    // What comes next, from the records as the run leaves them.
    let (ctx, ledger, plan, facts) = read(&args.target)?;
    harness_core::program::is_planned(&ctx, &facts)?;
    let (pieces_now, reports) = plan_run::pieces_and_reports(&ctx, &ledger, &plan, &facts)?;
    let after = plan_run::plan_run(&pieces_now, Some(&asks));
    // The pieces moved now may have changed what an earlier one was checked
    // with.
    let behind = crate::behind::of(&ctx, &ledger, &facts, &plan, &reports);
    if after.taken.is_empty() && after.left_out.is_empty() {
        say_behind(ctx.tool.as_deref(), &behind);
        if !args.then_finish {
            return Ok(0);
        }
        return finish(&ctx, &ledger, &args, &behind);
    } else {
        for id in &not_moved {
            if let Some(line) = needs_line(&ctx, &after, id) {
                out(line);
            }
        }
        count_behind(ctx.tool.as_deref(), &behind);
        if after.taken.is_empty() {
            if let Some(line) = export_goes_on(&ctx, &ledger, &args, &after.left_out, &behind) {
                out(line);
            }
        }
    }
    Ok(if not_moved.is_empty() {
        0
    } else {
        EXIT_ORACLE_RED
    })
}

/// Every piece is in Rust: the check on many real inputs (`harness inputs
/// check`, as typed with no flags; passed over when its report is up to
/// date, holds no difference, was made on this computer and does not leave
/// open that an accepted piece's C was in the program,
/// [`inputs_checked_already`]), then, when a folder was given or an earlier
/// export is on record, the program written by `harness export`; else the
/// command that writes it. A difference ends it with the check's own lines
/// and 10. While pieces are `behind`, the program is not written: the export
/// would refuse. Then what the checks came to may hold the write back
/// ([`status::holds_the_write_back`]): that ends it with 10 too, whether or not
/// a folder was given, and the export stays the person's own way to write it.
fn finish(
    ctx: &TargetContext,
    ledger: &Ledger,
    args: &RunArgs,
    behind: &crate::behind::Behind,
) -> Result<u8> {
    let (checked_already, line) = inputs_checked_already(ctx);
    out(format!("run: {line}"));
    if !checked_already {
        let code = crate::inputs::cmd_check(args.target.clone(), args.allow_unsandboxed, None)?;
        if code != 0 {
            out(format!(
                "run: {}",
                stopped_by_the_check(harness_core::inputs_check::load(ledger).as_ref())
            ));
            return Ok(code);
        }
    }
    if !behind.due.is_empty() {
        out(format!(
            "run: re-check first, then the program can be written: `{}`, then this command again",
            crate::hint(ctx, "verify --behind")
        ));
        return Ok(0);
    }
    if !behind.passed_over.is_empty() {
        out(
            "run: the program can be written once each piece above is checked: its line says \
             what it waits for"
                .into(),
        );
        return Ok(0);
    }
    let checks = Checks::of(ctx, ledger);
    if !checks.held.is_empty() {
        for line in held_back_lines(ctx, ledger, args, &checks) {
            out(line);
        }
        return Ok(EXIT_ORACLE_RED);
    }
    if args.to.is_none() && harness_core::export::load_record(ledger).is_none() {
        out(format!(
            "run: {} — next, write the program: `{}`",
            checks.words,
            export_command(ctx, ledger, args)
        ));
        return Ok(0);
    }
    out(format!(
        "run: {} — now the program is written",
        checks.words
    ));
    crate::export::cmd_export(
        args.target.clone(),
        args.to.as_deref(),
        args.name.as_deref(),
        args.allow_unsandboxed,
    )
}

/// Why the check on many real inputs that ended red ends the run, from the
/// report it wrote. No more than this run is spoken of: the folder of an earlier
/// export may hold a program.
fn stopped_by_the_check(report: Option<&harness_core::inputs_check::Report>) -> &'static str {
    if report.is_some_and(|report| report.mixed_link.is_some()) {
        "the program with the Rust does not link (the lines above say why): this run writes no \
         program"
    } else {
        "the check on many real inputs found a difference (the lines above say where): this run \
         writes no program"
    }
}

/// What `run` looked at of the whole program, before it is written: the check on
/// many real inputs, and what the project's own tests found.
struct Checks {
    /// What they came to and no more, a finding of own tests in the words
    /// `harness export` ends with ([`harness_core::reach::own_tests_found`]). No
    /// run on real inputs agreed where none could be compared: that is said as it
    /// is.
    words: String,
    /// What of it holds the write back; empty when nothing does.
    held: Vec<HeldBack>,
}

impl Checks {
    fn of(ctx: &TargetContext, ledger: &Ledger) -> Checks {
        use harness_core::{adopt::Made, inputs_check as ic, own_tests as ot};
        let (now, rel) = (ic::pieces_now(ctx), ctx.ledger_rel());
        let mut today = ic::today(ctx, &now);
        let own = OwnTests::of(&ot::today(ctx, &now), ot::suites_file(ledger), &rel);
        let report = match &mut today {
            ic::Today::Read(read) => {
                // `finish` has just established it, or written the report.
                read.made = Made::Here;
                Some(&read.report)
            }
            _ => None,
        };
        let held = status::holds_the_write_back(report, &own);
        let agrees = || {
            format!(
                "the check on many real inputs agrees{}",
                without_rust_of(ctx, &today)
            )
        };
        let mut words = match held.first() {
            Some(HeldBack::NothingCompared(nothing)) => {
                format!("on many real inputs, {nothing}")
            }
            _ => agrees(),
        };
        for found in &held {
            if let HeldBack::OwnTests(found) = found {
                words.push_str(&format!("; {found}"));
            }
        }
        Checks { words, held }
    }
}

/// Why this run writes no program though every piece is in Rust, and the ways
/// on: the command of each check that holds it back, and `harness export`, which
/// writes it all the same. It writes nothing before its own check agrees. The
/// own tests' command is named only where it has a suite to run.
fn held_back_lines(
    ctx: &TargetContext,
    ledger: &Ledger,
    args: &RunArgs,
    checks: &Checks,
) -> [String; 2] {
    let one = checks.held.len() == 1;
    let while_so = match checks.held.first() {
        Some(HeldBack::OwnTests(_)) => "while such a result is on record",
        _ => "while that is so",
    };
    let mut ways: Vec<String> = Vec::new();
    for held in &checks.held {
        match held {
            HeldBack::NothingCompared(_) => ways.push(format!(
                "`{}` says why and tries again",
                crate::hint(ctx, "inputs check")
            )),
            HeldBack::OwnTests(_) => {
                if harness_core::own_tests::suites_file(ledger).names_a_suite() {
                    ways.push(format!(
                        "`{}` runs {} again",
                        crate::hint(ctx, "own-tests run"),
                        if one {
                            "them"
                        } else {
                            "the project's own tests"
                        }
                    ));
                }
            }
        }
    }
    ways.push(format!(
        "`{}` writes it all the same when its own check on the judge's three samples agrees",
        export_command(ctx, ledger, args)
    ));
    [
        format!("run: {}; a run writes no program {while_so}", checks.words),
        format!("run: {}", ways.join("; ")),
    ]
}

/// ", without the Rust of …" or ", perhaps without the Rust of …", as the status
/// says it of the check on real inputs `today`; empty when its report marks no
/// accepted piece as C. It stands wherever `run` says that this check agrees.
///
/// Where no piece holds `main` cargo builds no program, so a piece whose Rust
/// does not build now is linked as C. "Perhaps" is said of a report from before
/// 2026-12-24 alone, and [`inputs_checked_already`] has such a check made again.
fn without_rust_of(ctx: &TargetContext, today: &harness_core::inputs_check::Today) -> String {
    let said = harness_core::status::real_inputs_said(
        today,
        program_start(ctx).as_deref(),
        &ctx.ledger_rel(),
        None,
    );
    said.map_or_else(String::new, |said| said.without)
}

/// The plan's piece holding the program's start, judged as the program.
fn program_start(ctx: &TargetContext) -> Option<String> {
    let plan = Plan::load(&Ledger::of(ctx).plan_path()).ok()?;
    let mut units = plan.units.iter();
    let start = units.find(|u| harness_core::program::is_program_unit(u))?;
    Some(start.id.clone())
}

/// Whether the check on many real inputs need not be made again now that
/// every piece is in Rust ([`harness_core::status::real_inputs_stand`]), with
/// the line that says so, or that it is made, and why again where its report
/// is up to date and holds no difference.
fn inputs_checked_already(ctx: &TargetContext) -> (bool, String) {
    use harness_core::inputs_check as ic;
    let now = "every piece is in Rust — now the check on many real inputs";
    let today = ic::today(ctx, &ic::pieces_now(ctx));
    match harness_core::status::real_inputs_stand(&today, program_start(ctx).as_deref()) {
        Err(None) => return (false, now.into()),
        Err(Some(why)) => return (false, format!("{now} ({why})")),
        Ok(()) => {}
    }
    let nothing = match &today {
        ic::Today::Read(read) => ic::nothing_compared(&read.report),
        _ => None,
    };
    let line = match nothing {
        None => format!(
            "every piece is in Rust, and the check on many real inputs agrees already{}",
            without_rust_of(ctx, &today)
        ),
        Some(nothing) => format!(
            "every piece is in Rust, and the check on many real inputs was made already: {nothing}"
        ),
    };
    (true, line)
}

/// The export this run would end with, as a command: the folder and the name
/// it was given, `<folder>` for the person to fill in when neither it nor an
/// earlier export names one.
fn export_command(ctx: &TargetContext, ledger: &Ledger, args: &RunArgs) -> String {
    let mut cmd = "export".to_string();
    match &args.to {
        Some(to) => cmd.push_str(&format!(
            " --to {}",
            report::shell_quote(&to.to_string_lossy())
        )),
        None if harness_core::export::load_record(ledger).is_none() => {
            cmd.push_str(" --to <folder>");
        }
        None => {}
    }
    if let Some(name) = &args.name {
        cmd.push_str(&format!(" --name {}", report::shell_quote(name)));
    }
    crate::hint(ctx, &cmd)
}

/// When all a run leaves out is in Rust and only its newest check ended with
/// no verdict: a run does not write the program then, and `harness export`
/// does; that, and what it says of those pieces. `None` in every other case.
fn export_goes_on(
    ctx: &TargetContext,
    ledger: &Ledger,
    args: &RunArgs,
    left: &[plan_run::LeftOut],
    behind: &crate::behind::Behind,
) -> Option<String> {
    let known = |id: &String| behind.not_judged.contains(id);
    let only_those = left.iter().all(|l| known(&l.id))
        && behind.due.iter().all(|d| known(&d.unit))
        && behind.passed_over.is_empty();
    if left.is_empty() || !only_those || !args.then_finish {
        return None;
    }
    let ids: Vec<String> = left.iter().map(|l| l.id.clone()).collect();
    Some(format!(
        "run: every piece is in Rust, but a run writes no program while the newest check of one \
         ended with no verdict; `{}` writes it all the same, and says that of {} on the screen \
         and in its README",
        export_command(ctx, ledger, args),
        plan_run::named(&ids)
    ))
}

/// What a piece not moved needs next, from the records as the run left
/// them: its reason when a run leaves it out now, else the command that
/// tries its step again.
fn needs_line(ctx: &TargetContext, after: &plan_run::RunPlan, id: &str) -> Option<String> {
    if let Some(l) = after.left_out.iter().find(|l| l.id == id) {
        return Some(format!(
            "run: {id}: {}",
            l.why.words(id, ctx.tool.as_deref())
        ));
    }
    let t = after.taken.iter().find(|t| t.id == id)?;
    Some(format!(
        "run: {id}: to try {} again: `{}{}`",
        t.step.words(),
        one_piece(ctx, id, &t.step),
        if t.step.earlier_try() { " --retry" } else { "" }
    ))
}

/// The step of piece `id` now, or why a run leaves it: of the piece holding
/// `main` once its turn comes, and of a piece whose test program was just
/// measured again.
fn step_now(
    target: &TargetArg,
    id: &str,
    asks: &Asks,
) -> Result<std::result::Result<Step, String>> {
    let (ctx, ledger, plan, facts) = read(target)?;
    let pieces = plan_run::pieces_now(&ctx, &ledger, &plan, &facts)?;
    let Some(p) = pieces.iter().find(|p| p.id == id) else {
        return Ok(Err("the plan no longer has it".into()));
    };
    // The rule, asked about this piece alone: every other piece is either
    // in Rust by now or still C, and a piece still C keeps it out.
    let alone = plan_run::plan_run(std::slice::from_ref(p), Some(asks));
    Ok(if let Some(t) = alone.taken.first() {
        Ok(t.step)
    } else if let Some(l) = alone.left_out.first() {
        Err(l.why.words(id, ctx.tool.as_deref()))
    } else {
        Err("it is in Rust already".into())
    })
}

/// Whether a run that asks `asks` goes on with the kept answer of `id`: only
/// then may a refusal say that `harness run` judges it. What cannot be read
/// promises nothing.
pub(crate) fn judges_the_kept_answer(target: &TargetArg, id: &str, asks: &Asks) -> bool {
    let Ok((ctx, ledger, plan, facts)) = read(target) else {
        return false;
    };
    let Ok(pieces) = plan_run::pieces_now(&ctx, &ledger, &plan, &facts) else {
        return false;
    };
    let run = plan_run::plan_run(&pieces, Some(asks));
    run.taken.iter().any(|t| t.id == id && t.kept)
}

/// The answers for the Rust of piece `id` that are kept, not judged yet. What
/// cannot be read is none: the piece's own step says so.
fn answers_kept(ledger: &Ledger, id: &str) -> Vec<harness_core::not_judged::Answer> {
    let kept = harness_core::not_judged::kept(ledger, id).unwrap_or_default();
    kept.into_iter()
        .filter_map(|(_, note)| note.answer)
        .collect()
}

/// Every answer for the Rust of piece `id` that is there: those kept, and
/// those a try counted, which `migrate` keeps again when it takes back a wrong
/// question for a repair ([`harness_core::not_judged::withdraw`]).
fn answers_had(ledger: &Ledger, id: &str) -> Vec<harness_core::not_judged::Answer> {
    let mut had = answers_kept(ledger, id);
    let tries = harness_core::attempts::load_unit_attempts(ledger, id).unwrap_or_default();
    had.extend(tries.into_iter().flat_map(|a| a.turns).map(|turn| {
        harness_core::not_judged::Answer {
            request: turn.request_key,
            response_hash: turn.response_hash,
        }
    }));
    had
}

/// Why a run stops after the Rust of these `pieces`, one after another, could
/// not be judged (each with what for), and what to do. The
/// Rust of `others` was found to have a part in it; `later` is the command for
/// the piece that would have come next.
fn three_not_judged(
    pieces: &[(String, KeptFor)],
    others: &[String],
    later: Option<&str>,
) -> String {
    let mut why = Vec::new();
    let checked = KeptFor::TheMemoryChecker.named(pieces);
    if let Some(these) = &checked {
        let part = match others {
            [] => String::new(),
            others => format!(
                ", and the Rust of {} has a part in that",
                plan_run::named(others)
            ),
        };
        why.push(format!(
            "the test programs of {these} already do something else with the memory checker on \
             before it is part of them{part}"
        ));
    }
    let mut first = Vec::new();
    let slow = harness_core::not_judged::too_slow_words(pieces);
    let ended = slow.is_none();
    if let Some(words) = slow {
        why.push(words);
        first.push("once the machine has little else to do, or that time is longer");
    }
    if checked.is_some() {
        first.push("once what the lines above say is done");
    }
    let cause = match ended {
        false => "",
        true => "the set-up is not the cause, and ",
    };
    let round = later.map_or(String::new(), |command| {
        format!(
            ". It goes on to the later pieces then even if these cannot be judged yet; to take \
             the next one now: `{command}`"
        )
    });
    format!(
        "{cause}this is no verdict on that Rust: {}. Their answers are kept: {}, the same command \
         measures their test programs again where that is due, judges those answers, which \
         {KEPT_ASKS_ONLY}, and goes on{round}",
        why.join("; "),
        first.join(", and ")
    )
}

/// The step's error, sorted: a reason the run stops (with its words and
/// kind), or the reason this piece was not moved.
fn sort_error(e: anyhow::Error, again: &str) -> Ended {
    let typed = e.downcast_ref::<Error>();
    match typed {
        Some(Error::Awaiting { .. }) => Ended::Stop(
            format!(
                "waits for an answer — write it as the lines above say, then run the same \
                 command again: {again}"
            ),
            "waiting",
            e,
        ),
        Some(Error::Locked { .. }) => Ended::Stop(
            "stopped: another harness command is working on this project; run this one again \
             when it is done"
                .into(),
            "locked",
            e,
        ),
        Some(Error::Stale { .. }) => Ended::Stop(
            "stopped: the project's records are out of date (the line below says what to run \
             first)"
                .into(),
            "stale",
            e,
        ),
        // Said whole: it names what stands in the way and what to do.
        Some(Error::NotJudged { words, pieces, .. }) => {
            for line in words.lines() {
                out(report::terminal_safe(line));
            }
            Ended::NotJudged {
                pieces: pieces.clone(),
                why: KeptFor::of(words),
            }
        }
        // The answer is kept as well: a run of that Rust did not end, for the
        // first time. Bought again and again on a busy machine, each would be
        // paid for and judged no better.
        Some(Error::CannotMeasure(why)) if harness_core::rust_varied::says_cut_off_once(why) => {
            out(report::terminal_safe(why));
            Ended::NotJudged {
                pieces: Vec::new(),
                why: KeptFor::TheRust,
            }
        }
        Some(Error::CannotMeasure(why)) => Ended::Measured(first_line(why)),
        Some(Error::Interrupted) => Ended::Stop("stopped".into(), "interrupted", e),
        Some(err) if harness_llm::providers::is_provider_failure(err) => Ended::Stop(
            "stopped: the model provider failed, not the piece (its own words are below); \
             run the same command again once it answers"
                .into(),
            "provider",
            e,
        ),
        _ => Ended::NotMoved(first_line(&format!("{e:#}"))),
    }
}

/// Longest reason [`refused_before`] quotes, in characters.
const REFUSED_WORDS_MAX: usize = 100;

/// When the question waiting at `response` (its answer's file) was written
/// because the last answer was refused, the line that says so: the judge's
/// failed check as the evidence names it and its first detail line, or the
/// refusal's first line when the answer never reached the judge, cut at
/// [`REFUSED_WORDS_MAX`] characters. `None` for a first question, or a
/// request that cannot be read.
fn refused_before(response: &std::path::Path) -> Option<String> {
    let name = response.file_name()?.to_str()?;
    let request = response.with_file_name(format!(
        "{}.request.json",
        name.strip_suffix(".response.json")?
    ));
    let bytes = std::fs::read(&request).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let user = json.get("user")?.as_str()?;
    let user = format!("\n{user}");
    let (_, evidence) = user.split_once("\n[EVIDENCE]\n")?;
    let evidence = evidence.split("\n\n[").next().unwrap_or(evidence);
    let mut lines = evidence.lines().filter(|l| !l.trim().is_empty());
    let first = lines.next()?;
    let cut = |words: &str| -> String {
        let words = words.trim();
        if words.chars().count() > REFUSED_WORDS_MAX {
            let cut: String = words.chars().take(REFUSED_WORDS_MAX).collect();
            format!("{cut}…")
        } else {
            words.to_string()
        }
    };
    let said = match first
        .strip_prefix("check `")
        .and_then(|rest| rest.strip_suffix("` failed:"))
    {
        Some(check) => {
            let detail = lines
                .next()
                .and_then(|l| l.strip_prefix("| "))
                .map(|d| format!(": {}", cut(d)))
                .unwrap_or_default();
            format!("the judge said no to the last answer (check `{check}` failed{detail})")
        }
        None => format!(
            "the last answer was refused before it was judged ({})",
            cut(first)
        ),
    };
    Some(first_line(&format!("{said}; a new question was written")))
}

/// The first line of `text`, made safe for a terminal.
fn first_line(text: &str) -> String {
    report::terminal_safe(text.lines().next().unwrap_or_default())
}

/// The model's own reason in a blocked try's last reply, cut short.
fn blocked_reason(ledger: &Ledger, record: &AttemptRecord) -> Option<String> {
    let words = harness_core::status::attempt_blocked_reason(ledger, record)?;
    let cut: String = words.chars().take(120).collect();
    Some(if cut.len() < words.len() {
        format!("{cut}…")
    } else {
        cut
    })
}

/// Why a step that ended "no" (exit 10) did not move the piece, from its
/// newest try's record.
fn why_not(ledger: &Ledger, id: &str, test_program: bool) -> String {
    let records = if test_program {
        attempts::load_unit_driver_attempts(ledger, id)
    } else {
        attempts::load_unit_attempts(ledger, id)
    }
    .unwrap_or_default();
    let last = attempts::newest(&records, |_| true, |_| true);
    let what = if test_program {
        "its test program"
    } else {
        "its Rust"
    };
    let Some(r) = last else {
        return format!("{what} could not be made");
    };
    match r.outcome.as_str() {
        "blocked" => {
            let said = blocked_reason(ledger, r)
                .map(|w| format!(" — it said: \u{201c}{w}\u{201d}"))
                .unwrap_or_default();
            if test_program {
                format!("the model answered that no test program can check it{said}")
            } else {
                format!("the model answered that it cannot translate it{said}")
            }
        }
        "red" if test_program => {
            "the test programs the model wrote did not pass the checks against the C".into()
        }
        "red" => "the judge said no: its Rust does not behave like the C".into(),
        "truncated" => format!(
            "the model's reply for {what} was cut short (the lines above say what to do about \
             it)"
        ),
        "format" => format!("the model's replies for {what} were not in the layout asked for"),
        "green" if !test_program => {
            "its Rust passed, but did not hold once put in place, so it was taken back".into()
        }
        other => format!("{what} ended {other}"),
    }
}

/// The piece's test program: `harness gen-driver`, with `--promote` when
/// the one in place is out of date (else the new one is recorded but not
/// put in place) and `--retry` when a finished try exists (else a live
/// provider refuses it, and the hand-off re-judges it).
fn test_program(args: &RunArgs, ledger: &Ledger, id: &str, put_in_place: bool) -> Ended {
    let retry = attempts::load_unit_driver_attempts(ledger, id)
        .unwrap_or_default()
        .iter()
        .any(|a| a.outcome != "in-progress");
    let ended = gen_driver::cmd_gen_driver(gen_driver::GenDriverArgs {
        unit: id.to_string(),
        target: args.target.clone(),
        provider: args.provider.clone(),
        model: args.model.clone(),
        promote: put_in_place,
        allow_unsandboxed: args.allow_unsandboxed,
        retry,
        attempt: None,
        requester: None,
        answer: None,
        answer_key: None,
        answer_bytes: None,
    });
    match ended {
        Ok(0) => Ended::Done,
        Ok(code) if code == EXIT_ORACLE_RED => Ended::NotMoved(why_not(ledger, id, true)),
        Ok(code) => Ended::NotMoved(format!("its test program ended with status {code}")),
        Err(e) => sort_error(e, &again()),
    }
}

/// The piece's test program in place, measured again: `harness gen-driver
/// --measure-again`, which asks no model. One that does not pass is not moved,
/// as one whose new test program did not; the next run asks for a new one.
fn measure(args: &RunArgs, id: &str) -> Ended {
    match gen_driver::cmd_measure_again(id, &args.target, args.allow_unsandboxed) {
        Ok(0) => Ended::Done,
        Ok(code) if code == EXIT_ORACLE_RED => Ended::MeasuredRed(
            "its test program, measured again, did not pass the checks against the C (the lines \
             above say which)"
                .into(),
        ),
        Ok(code) => Ended::NotMoved(format!(
            "measuring its test program ended with status {code}"
        )),
        Err(e) => sort_error(e, &again()),
    }
}

/// The piece's Rust: `harness migrate`, which judges it, checks it again in
/// place and accepts it when green — with `--retry` when a finished try
/// exists. Done only when the piece is then in Rust and accepted.
fn rust(args: &RunArgs, id: &str) -> Ended {
    let ledger = match args.target.load() {
        Ok(ctx) => Ledger::of(&ctx),
        Err(e) => return sort_error(e, &again()),
    };
    let retry = attempts::load_unit_attempts(&ledger, id)
        .unwrap_or_default()
        .iter()
        .any(|a| a.outcome != "in-progress");
    let ended = crate::cmd_migrate(crate::MigrateArgs {
        unit: id.to_string(),
        target: args.target.clone(),
        provider: args.provider.clone(),
        model: args.model.clone(),
        promote: false,
        no_promote: false,
        allow_unsandboxed: args.allow_unsandboxed,
        retry,
        attempt: None,
        steer: None,
        from: None,
        steer_speed: false,
        steer_worth_knowing: false,
        requester: None,
        answer: None,
        answer_key: None,
        answer_bytes: None,
    });
    match ended {
        Ok(0) => {
            // Green: accepted, unless the project's settings keep a green
            // try for the person's own Accept.
            let accepted = Plan::load(&ledger.plan_path())
                .ok()
                .and_then(|p| p.unit(id).ok().map(|u| u.status))
                .is_some_and(|s| {
                    matches!(
                        s,
                        harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
                    )
                });
            if accepted {
                Ended::Done
            } else {
                Ended::NotMoved(
                    "its Rust passed, but was not accepted: the project's settings keep a green \
                     try for you to accept (the line above says how)"
                        .into(),
                )
            }
        }
        Ok(code) if code == EXIT_ORACLE_RED => Ended::NotMoved(why_not(&ledger, id, false)),
        Ok(code) => Ended::NotMoved(format!("its Rust ended with status {code}")),
        Err(e) => sort_error(e, &again()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report that agrees lets the check be passed over only where it is
    /// known to have been made here.
    #[test]
    fn a_report_that_came_with_the_project_does_not_stand_for_the_check() {
        use harness_core::{adopt, inputs_check as ic, own_tests as ot};
        adopt::testing::adoption_file();
        let root = std::env::temp_dir().join(format!(
            "harness-cli-run-came-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        let rust = "migration/units/u-a/rs/src/lib.rs";
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        for (path, text) in [
            (
                "harness.toml",
                "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n",
            ),
            ("src/a.c", "int main(void) { return 0; }\n"),
            ("migration/facts.jsonl", ""),
            (
                "migration/plan.toml",
                "schema_version = 1\n\n[[unit]]\nid = \"u-a\"\nstatus = \"verified\"\n\
                 symbols = []\nfiles = []\n[unit.oracle]\nkind = \"x\"\nrust_crate = \"rs\"\n",
            ),
            (rust, "// 1\n"),
        ] {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), text).unwrap();
        }
        // Its pieces are read before the folder may be opened as a target.
        let plan = harness_core::Plan::load(&root.join("migration/plan.toml")).unwrap();
        let config = root.join("harness.toml");
        let ctx = TargetContext {
            root: root.clone(),
            ledger: root.join("migration"),
            tool: None,
            config: harness_core::config::TargetConfig::load_file(&config, &root).unwrap(),
        };
        let pieces = ic::pieces_now_in(&ctx, &harness_core::deps::Lookup::new(&plan));
        assert_eq!(pieces.len(), 1);
        let path = root.join("migration/inputs-check.json");
        let write_of = |ran_at: &str, identical: u64| {
            let report = serde_json::json!({
                "schema": ic::SCHEMA_NAME, "schema_version": ic::SCHEMA_VERSION,
                "ran_at": ran_at, "programs": {"c": "c", "mixed": "m"},
                "pieces": [{"unit": "u-a", "rust": pieces[0].1, "in_use": "rust"}],
                "run_timeout_secs": 10, "shapes": [], "shapes_left_out": 0,
                "counts": ic::Counts { runs: 1, identical, ..ic::Counts::default() },
                "differences": []
            });
            std::fs::write(&path, report.to_string()).unwrap();
        };
        let write = |ran_at: &str| write_of(ran_at, 1);
        write("2020-01-01T00:00:00Z");
        assert!(ic::load(&Ledger::of(&ctx)).is_some_and(|r| r.agrees()));
        adopt::adopt(&root).unwrap();
        assert_eq!(
            inputs_checked_already(&ctx),
            (
                false,
                "every piece is in Rust — now the check on many real inputs (its report came with \
                 this project, so it is made again here)"
                    .to_string()
            )
        );
        write("2020-01-02T00:00:00Z");
        assert_eq!(
            inputs_checked_already(&ctx),
            (
                false,
                "every piece is in Rust — now the check on many real inputs (its report is not \
                 known to have been made on this computer, so it is made again)"
                    .to_string()
            )
        );
        write(&harness_core::ledger::now_utc());
        assert_eq!(
            inputs_checked_already(&ctx),
            (
                true,
                "every piece is in Rust, and the check on many real inputs agrees already"
                    .to_string()
            )
        );
        let ledger = Ledger::of(&ctx);
        let agrees = "the check on many real inputs agrees";
        let checks_words = |ctx: &TargetContext, ledger: &Ledger| Checks::of(ctx, ledger).words;
        assert_eq!(checks_words(&ctx, &ledger), agrees);
        // No run compared: passed over as before, and never said to agree.
        write_of(&harness_core::ledger::now_utc(), 0);
        assert_eq!(
            inputs_checked_already(&ctx),
            (
                true,
                "every piece is in Rust, and the check on many real inputs was made already: no \
                 run could be compared"
                    .to_string()
            )
        );
        assert_eq!(
            checks_words(&ctx, &ledger),
            "on many real inputs, no run could be compared"
        );
        // One that ended red ends the run: a program that did not link is not
        // called a difference.
        let mut red = ic::load(&ledger).unwrap();
        let ends = "this run writes no program";
        assert_eq!(
            stopped_by_the_check(Some(&red)),
            format!(
                "the check on many real inputs found a difference (the lines above say where): \
                 {ends}"
            )
        );
        red.mixed_link = Some("ld: no".into());
        assert_eq!(
            stopped_by_the_check(Some(&red)),
            format!("the program with the Rust does not link (the lines above say why): {ends}")
        );
        // What the project's own tests found is said as `harness export` says it,
        // whether the real inputs agreed or none could be compared.
        write(&harness_core::ledger::now_utc());
        let suite = |outcome: &str| {
            let report = serde_json::json!({
                "schema": ot::SCHEMA_NAME, "schema_version": ot::SCHEMA_VERSION,
                "tool": null,
                "suites": [{
                    "suite": {"name": "cli", "first": [], "run": "sh t.sh {program}",
                              "program": null, "env": {}, "minutes": 30},
                    "ran_at": harness_core::ledger::now_utc(), "outcome": outcome,
                    "program": "t", "pieces": 1, "stay_c": 0,
                    "accepted": [{"unit": "u-a", "rust": pieces[0].1, "in_use": "rust"}],
                    "runs": []
                }]
            });
            let path = ot::report_path(&ledger);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, report.to_string()).unwrap();
        };
        for nothing_found in ["passes", "c-does-not-pass", "not-started"] {
            suite(nothing_found);
            assert_eq!(checks_words(&ctx, &ledger), agrees);
        }
        suite("rust-does-not-pass");
        let found = "1 suite of the project's own tests passed with the C and did not pass with \
                     the Rust";
        assert_eq!(checks_words(&ctx, &ledger), format!("{agrees}; {found}"));
        write_of(&harness_core::ledger::now_utc(), 0);
        assert_eq!(
            checks_words(&ctx, &ledger),
            format!("on many real inputs, no run could be compared; {found}")
        );
        write(&harness_core::ledger::now_utc());
        std::fs::write(root.join(rust), "// 2\n").unwrap();
        assert_eq!(
            checks_words(&ctx, &ledger),
            format!("{agrees}; {found}, and something is different since")
        );
        assert_eq!(
            inputs_checked_already(&ctx),
            (
                false,
                "every piece is in Rust — now the check on many real inputs".to_string()
            )
        );
        // An accepted piece's C in the program that agreed. No piece holds
        // `main`: its Rust did not build, and its C was linked.
        let marked = |c: &str| {
            let now = ic::pieces_now(&ctx);
            let pieces: Vec<_> = now
                .iter()
                .map(|(unit, rust)| {
                    let in_use = if unit == c { "c" } else { "rust" };
                    serde_json::json!({"unit": unit, "rust": rust, "in_use": in_use})
                })
                .collect();
            write(&harness_core::ledger::now_utc());
            let text = std::fs::read_to_string(&path).unwrap();
            let mut report: serde_json::Value = serde_json::from_str(&text).unwrap();
            report["pieces"] = pieces.into();
            std::fs::write(&path, report.to_string()).unwrap();
        };
        suite("passes");
        marked("u-a");
        assert_eq!(
            checks_words(&ctx, &ledger),
            format!("{agrees}, without the Rust of u-a")
        );
        let already = "every piece is in Rust, and the check on many real inputs agrees already";
        let is = |without: &str| (true, format!("{already}{without}"));
        assert_eq!(
            inputs_checked_already(&ctx),
            is(", without the Rust of u-a")
        );
        // A report from before 2026-12-24, of the program cargo built, leaves
        // open whether the piece's Rust was in it: up to date and without a
        // difference, and the check is made again all the same.
        let plan = std::fs::read_to_string(root.join("migration/plan.toml")).unwrap();
        let start = "\n[[unit]]\nid = \"u-main\"\nstatus = \"verified\"\nsymbols = [\"main\"]\n\
                     files = []\n[unit.oracle]\nkind = \"program-differential\"\n\
                     rust_crate = \"rs\"\n";
        std::fs::write(root.join("migration/plan.toml"), plan + start).unwrap();
        let main = root.join("migration/units/u-main/rs");
        std::fs::create_dir_all(main.join("src")).unwrap();
        std::fs::write(main.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(main.join("Cargo.toml"), "[package]\nname = \"rs\"\n").unwrap();
        assert_eq!(ic::pieces_now(&ctx).len(), 2);
        marked("u-a");
        assert_eq!(
            inputs_checked_already(&ctx),
            (
                false,
                "every piece is in Rust — now the check on many real inputs (its report is of a \
                 program perhaps without the Rust of u-a, so it is made again)"
                    .to_string()
            )
        );
        let perhaps = format!("{agrees}, perhaps without the Rust of u-a");
        assert_eq!(checks_words(&ctx, &ledger), perhaps);
        suite("rust-does-not-pass");
        assert!(checks_words(&ctx, &ledger).starts_with(&format!("{perhaps}; 1 suite of ")));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Three in a row that could not be judged: what is behind it is said of
    /// each piece as it was, the machine only where the C did not end.
    #[test]
    fn three_not_judged_names_the_machine_only_where_a_run_did_not_end() {
        const C: KeptFor = KeptFor::TheC;
        const CHECKER: KeptFor = KeptFor::TheMemoryChecker;
        let said = |whys: [KeptFor; 3], others: &[String]| {
            let pieces = ["u-a", "u-b", "u-c"].map(str::to_string);
            let pieces: Vec<_> = pieces.into_iter().zip(whys).collect();
            three_not_judged(&pieces, others, None)
        };
        let slow = said([C; 3], &[]);
        assert!(
            slow.contains(
                "runs with the C itself did not end in time or could not be started while the \
                 Rust of u-a, u-b and u-c was judged"
            ) && slow.contains("`timeout_secs` under `[oracle]`")
                && !slow.contains("memory checker")
                && !slow.contains("not the cause"),
            "{slow}"
        );
        let rust = said([KeptFor::TheRust; 3], &[]);
        assert!(
            rust.contains(
                "runs with the Rust of u-a, u-b and u-c did not end in time or could not be started"
            ) && rust.contains("`timeout_secs` under `[oracle]`")
                && !rust.contains("the C itself")
                && !rust.contains("memory checker")
                && !rust.contains("not the cause"),
            "{rust}"
        );
        let checked = said([CHECKER; 3], &["u-d".to_string()]);
        assert!(
            checked.starts_with("the set-up is not the cause")
                && checked.contains("the Rust of u-d has a part in that")
                && !checked.contains("machine"),
            "{checked}"
        );
        let both = said([C, CHECKER, C], &[]);
        assert!(
            both.contains("test programs of u-b already do something else")
                && both.contains("while the Rust of u-a and u-c was judged"),
            "{both}"
        );
        let later = three_not_judged(&[("u-a".into(), C)], &[], Some("harness migrate u-z"));
        assert!(
            later.ends_with("to take the next one now: `harness migrate u-z`"),
            "{later}"
        );
    }

    /// The line before "waits for an answer" when the question was written
    /// because an answer was refused: the judge's check and its first
    /// detail, cut short; a refusal before the judge in its first line;
    /// nothing for a first question or a request that cannot be read.
    #[test]
    fn a_question_after_a_refusal_says_why() {
        let dir = std::env::temp_dir().join(format!("harness-cli-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ask = |user: &str| {
            let request = serde_json::json!({"model": "m", "system": "s", "user": user});
            std::fs::write(dir.join("k.request.json"), request.to_string()).unwrap();
            refused_before(&dir.join("k.response.json"))
        };
        let long = "x".repeat(150);
        assert_eq!(
            ask(
                "[UNIT]\nu\n\n[EVIDENCE]\ncheck `driver-shape` failed:\n| undefined symbol \
                 `fopen`\n| more\n\n[HISTORY]\n1. generate -> check\n"
            )
            .as_deref(),
            Some(
                "the judge said no to the last answer (check `driver-shape` failed: undefined \
                 symbol `fopen`); a new question was written"
            )
        );
        assert_eq!(
            ask(&format!("[EVIDENCE]\n- src/logic.rs: {long}\n\n[TASK]\n")),
            Some(format!(
                "the last answer was refused before it was judged (- src/logic.rs: {}…); a new \
                 question was written",
                "x".repeat(100 - "- src/logic.rs: ".len())
            ))
        );
        assert_eq!(ask("[UNIT]\nu\n\n[TASK]\nwrite it\n"), None);
        assert_eq!(refused_before(&dir.join("none.response.json")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn durations_are_spoken() {
        assert_eq!(spoken(Duration::from_secs(12)), "12 s");
        assert_eq!(spoken(Duration::from_secs(252)), "4 min 12 s");
        assert_eq!(spoken(Duration::from_secs(4320)), "1 h 12 min");
    }
}
