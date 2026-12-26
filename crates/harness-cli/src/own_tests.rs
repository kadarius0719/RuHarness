//! `harness own-tests init | run` (docs/topics/own-tests.md, docs/SCHEMAS.md
//! "`<ledger>/own-tests/`"): the person's own test command, run with the
//! program all in C, with a stand-in that only fails and with the program as
//! it stands, each time in a fresh copy of the project and inside the
//! confinement. There is no switch to run it unconfined, no model is asked,
//! and nothing of the project changes outside the tool's own folder; there the
//! command writes the results, the logs and build files.

use crate::{lock_ledger, out, report, safe_ledger_dir, TargetArg, EXIT_ORACLE_RED};
use anyhow::{bail, Context, Result};
use harness_core::ledger::{write_atomic, Ledger};
use harness_core::own_tests::{self as ot, Outcome, Report, Suite};
use harness_core::text::safe_line;
use harness_core::TargetContext;
use harness_oracle::{OwnTests, OwnTestsOpened, OwnTestsRan, OwnTestsTold};
use serde::Serialize;

/// `harness own-tests init`: the starter, never over an existing file.
pub(crate) fn cmd_init(target: TargetArg) -> Result<u8> {
    let ctx = target.load()?;
    if let Some(words) = ot::library_refusal(ctx.tool.as_deref()) {
        bail!("own-tests: {words}");
    }
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "own-tests init")?;
    let path = safe_ledger_dir(&ctx, &[ot::DIR])?.join(ot::SUITES_FILE);
    let file = ot::file_in(&ctx.ledger_rel());
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => bail!("{file} exists; `own-tests init` never overwrites it"),
        Err(e) => return Err(e).with_context(|| format!("inspecting {}", path.display())),
    }
    write_atomic(&path, ot::STARTER.as_bytes())?;
    out(format!(
        "own-tests: wrote a starter to {file} — write your test command in it, then run `{}`",
        crate::hint(&ctx, "own-tests run")
    ));
    Ok(0)
}

/// `harness own-tests run [--suite <name>]`.
pub(crate) fn cmd_run(target: TargetArg, only: Option<&str>) -> Result<u8> {
    if harness_oracle::sandbox_mode() == "none" {
        bail!("own-tests: {}", ot::NO_CONFINEMENT);
    }
    let ctx = target.load()?;
    if let Some(words) = ot::library_refusal(ctx.tool.as_deref()) {
        bail!("own-tests: {words}");
    }
    let ledger = Ledger::of(&ctx);
    // Held to the end: another command would change the pieces under the
    // runs, and another run of this one its logs.
    let _lock = lock_ledger(&ledger, "own-tests run")?;
    let suites = match ot::load(&ledger)? {
        Ok(suites) => suites,
        Err(words) => bail!("own-tests: {words}"),
    };
    let suites = chosen(suites, only, &ctx)?;
    // Read before anything runs: one that cannot be read is no place to
    // write hours of runs to.
    let report = ot::report_path(&ledger);
    let mut kept = Report::load(&report, ctx.tool.as_deref())?;
    // Asked now: the first suite's result is written over it.
    let mut dropped =
        kept.take_out_not_made_here(harness_core::adopt::report_made(&ctx.root, &report));
    // A run of every suite in the file leaves the report with those alone; one
    // of a single suite says nothing of the others.
    if only.is_none() {
        dropped.extend(kept.take_out_gone(&suites));
    }
    let tests = match OwnTests::open(&ctx, &mut Building)? {
        OwnTestsOpened::Refused(words) => bail!("own-tests: {words}"),
        OwnTestsOpened::Ready(tests) => tests,
    };
    out(format!("own-tests: {}", ot::WHAT_A_RUN_HAS_NOT));
    out(format!("own-tests: {}", ot::WHAT_PASSES_MEANS));
    let mut outcomes = Vec::new();
    for suite in &suites {
        for line in ot::what_it_runs(suite) {
            out(format!("own-tests: {}: {line}", suite.name));
        }
        let ran = tests.run_suite(suite, None, &mut |told| {
            let words = match told {
                OwnTestsTold::Starting(given) => ot::starting_words(suite, given, tests.pieces()),
                OwnTestsTold::Ended(run) => ot::ended_words(suite, run, tests.pieces()),
                OwnTestsTold::Note(words) => words,
            };
            out(format!("own-tests: {}: {words}", suite.name));
        })?;
        let lines = ot::verdict_lines(&ran.report, &ctx.ledger_rel(), &ran.last);
        let outcome = ran.report.outcome;
        // Kept after each suite: one that is interrupted loses no other's.
        keep(&ctx, &ledger, &mut kept, ran)?;
        for (i, line) in lines.iter().enumerate() {
            if i == 0 {
                out(format!("own-tests: {}: {line}", suite.name));
            } else {
                out(format!("own-tests:   {line}"));
            }
        }
        // They are gone from the report since that result was written; the
        // suite's own is replaced by what was just said.
        for (old, why) in std::mem::take(&mut dropped) {
            if !old.suite.name.eq_ignore_ascii_case(&suite.name) {
                let words = ot::not_kept_words(&old, why);
                out(format!(
                    "own-tests: {}: {words}",
                    safe_line(&old.suite.name)
                ));
            }
        }
        report::event(&SuiteEvent {
            k: "own-tests",
            suite: &suite.name,
            outcome,
            in_rust: tests.pieces().in_rust,
            pieces: tests.pieces().of,
            stay_c: tests.pieces().stay_c,
        });
        outcomes.push(outcome);
    }
    out(format!(
        "own-tests: wrote {}/{}/{}",
        ctx.ledger_rel(),
        ot::DIR,
        ot::REPORT_FILE
    ));
    Ok(exit_code(&outcomes))
}

/// The suites to run: all, or the one called `only`.
fn chosen(suites: Vec<Suite>, only: Option<&str>, ctx: &TargetContext) -> Result<Vec<Suite>> {
    let Some(only) = only else {
        return Ok(suites);
    };
    let names: Vec<String> = suites.iter().map(|s| s.name.clone()).collect();
    match suites.into_iter().find(|s| s.name == only) {
        Some(suite) => Ok(vec![suite]),
        None => bail!(
            "own-tests: {} has no suite called \"{}\": it has {}",
            ot::file_in(&ctx.ledger_rel()),
            safe_line(only),
            names.join(", ")
        ),
    }
}

/// 0 only when every suite passes with both programs and not with the
/// stand-in; the red exit when one passes with the C and not as the program
/// stands; else 1, for one that could not say.
fn exit_code(outcomes: &[Outcome]) -> u8 {
    if outcomes.contains(&Outcome::RustDoesNotPass) {
        EXIT_ORACLE_RED
    } else if outcomes.iter().all(|o| *o == Outcome::Passes) {
        0
    } else {
        1
    }
}

/// Write a suite's logs, in the place of its earlier ones, then the report.
fn keep(ctx: &TargetContext, ledger: &Ledger, kept: &mut Report, ran: OwnTestsRan) -> Result<()> {
    let logs = safe_ledger_dir(ctx, &[ot::DIR, ot::LOGS_DIR])?;
    let ignore = logs.join(".gitignore");
    if std::fs::symlink_metadata(&ignore).is_err() {
        write_atomic(&ignore, ot::LOGS_GITIGNORE.as_bytes())?;
    }
    let dir = safe_ledger_dir(ctx, &[ot::DIR, ot::LOGS_DIR, &ran.report.suite.name])?;
    for given in ot::RUNS {
        let path = dir.join(given.log_name());
        match ran.logs.iter().find(|(g, _)| *g == given) {
            Some((_, log)) => write_atomic(&path, log)?,
            // An earlier call's, of a run this one did not make.
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(e).with_context(|| format!("removing {}", path.display()))
                }
                _ => {}
            },
        }
    }
    kept.tool = ctx.tool.clone();
    kept.put(ran.report);
    let path = ot::report_path(ledger);
    write_atomic(&path, &kept.to_bytes()?)?;
    // As for a verdict: the report stands whether or not this can be noted.
    let _ = harness_core::adopt::made_here(&ctx.root, &path);
    Ok(())
}

/// The builds' progress: one line per step.
struct Building;

impl harness_oracle::InputsProgress for Building {
    fn message(&mut self, text: &str) {
        out(format!("own-tests: {text}"));
    }

    fn runs(&mut self, _: u64, _: u64) {}
}

/// `own-tests`: a suite's runs came to this.
#[derive(Serialize)]
struct SuiteEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// The suite's name.
    suite: &'a str,
    /// The report's word.
    outcome: Outcome,
    /// How many pieces the program as it stands held in Rust.
    in_rust: usize,
    /// How many pieces the program has, as `state status` counts them.
    pieces: usize,
    /// How many more stay C, outside that count; left out when none.
    #[serde(skip_serializing_if = "crate::project::is_zero")]
    stay_c: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_pass_of_every_suite_ends_with_0_and_a_finding_with_10() {
        use Outcome::*;
        for (outcomes, code) in [
            (vec![Passes], 0),
            (vec![Passes, Passes], 0),
            (vec![Passes, RustDoesNotPass], 10),
            (vec![CDoesNotPass, RustDoesNotPass], 10),
            (vec![Passes, NothingInRust], 1),
            (vec![CDoesNotPass], 1),
            (vec![StandInPasses], 1),
            (vec![StandInOutOfTime], 1),
            (vec![NotPrepared], 1),
            (vec![OutOfTime], 1),
            (vec![NotStarted], 1),
        ] {
            assert_eq!(exit_code(&outcomes), code, "{outcomes:?}");
        }
    }
}
