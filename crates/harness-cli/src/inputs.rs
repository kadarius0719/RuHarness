//! `harness inputs check` (docs/SCHEMAS.md "`<ledger>/inputs-check.json`",
//! docs/topics/judge.md "Many real inputs"): the all-C program and the
//! program as it stands run on many inputs in every way the program is run;
//! the report is written to the ledger. It changes no piece's status and no
//! verdict. Then some of the same runs are watched on a copy of the C that
//! notes which functions run, and that record is written apart: the report,
//! the counts and the exit code are the comparison's alone.

use crate::{
    lock_ledger, out, report, require_sandbox, safe_ledger_dir, TargetArg, EXIT_ORACLE_RED,
};
use anyhow::{bail, Result};
use harness_core::error::Error;
use harness_core::features::FEATURES_DIR;
use harness_core::inputs_check::{self as ic, Report};
use harness_core::ledger::Ledger;
use harness_core::{watched, TargetContext};
use serde::Serialize;
use std::time::{Duration, Instant};

/// How often a person's terminal gets a progress line (events go every
/// time the oracle reports).
const HUMAN_PROGRESS_EVERY: Duration = Duration::from_secs(10);

/// `harness inputs check`. `max_inputs` is the hidden test hook (the cap,
/// at most [`ic::MAX_INPUTS`]).
pub(crate) fn cmd_check(
    target: TargetArg,
    allow_unsandboxed: bool,
    max_inputs: Option<usize>,
) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness inputs check")?;
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "inputs check")?;
    let mut progress = Progress {
        said: None,
        human: report::mode() == report::Mode::Human,
    };
    let max = max_inputs.unwrap_or(ic::MAX_INPUTS).min(ic::MAX_INPUTS);
    let (report, ran_on) = match harness_oracle::inputs_check(&ctx, max, &mut progress)? {
        harness_oracle::InputsCheck::Refused(why) => bail!("inputs check: {why}"),
        harness_oracle::InputsCheck::Done(report, ran_on) => (report, ran_on),
    };
    let path = ic::report_path(&ledger);
    harness_core::ledger::write_atomic(&path, &report.to_bytes()?)?;
    // As for a verdict: the report stands whether or not this can be noted.
    let _ = harness_core::adopt::made_here(&ctx.root, &path);
    for line in detail_lines(&report, &ctx.ledger_rel()) {
        out(line);
    }
    let shown = path.strip_prefix(&ctx.root).unwrap_or(&path);
    out(format!("inputs check: wrote {}", shown.display()));
    report::event(&CheckEvent {
        k: "inputs-check",
        runs: report.counts.runs,
        identical: report.counts.identical,
        identical_both_error: report.counts.identical_both_error,
        skipped: report.counts.skipped_total(),
        different: report.counts.different,
        linked: report.mixed_link.is_none(),
        path: shown.display().to_string(),
    });
    // All that the comparison came to is said before anything is watched:
    // that takes about as long again, and may be interrupted.
    out(ic::summary_line(&report));
    if let Some(remark) = ic::one_result_remark(&report) {
        out(format!("inputs check: {remark}"));
    }
    for line in watch(&ctx, &ledger, (&report, &ran_on), &mut progress)? {
        out(format!("inputs check: {line}"));
    }
    Ok(if report.agrees() { 0 } else { EXIT_ORACLE_RED })
}

/// Watch which of the C's functions the runs just compared run, write the
/// record of it, and what to say of it at the end. The comparison's report is
/// on disk by now, and whatever this comes to, it stands: the one error is an
/// interrupt.
fn watch(
    ctx: &TargetContext,
    ledger: &Ledger,
    (report, ran_on): (&Report, &harness_oracle::RanOn),
    progress: &mut Progress,
) -> Result<Vec<String>> {
    let record = match recorded(harness_oracle::watch_real_inputs(
        ctx, report, ran_on, progress,
    ))? {
        Ok(Some(record)) => record,
        Ok(None) => return Ok(Vec::new()),
        Err(line) => return Ok(vec![line]),
    };
    let path = watched::path(ledger);
    let written = safe_ledger_dir(ctx, &[FEATURES_DIR]).and_then(|_| {
        Ok(harness_core::ledger::write_atomic(
            &path,
            &record.to_bytes()?,
        )?)
    });
    if let Err(why) = written {
        return Ok(vec![not_recorded(&why)]);
    }
    Ok(harness_oracle::watched_lines(ctx).unwrap_or_else(|why| {
        vec![format!(
            "which of the C's functions these runs run is recorded, and cannot be told here: {why}"
        )]
    }))
}

/// What the watching `came_to`: an interrupt ends the command, and any other
/// error is a line to say, no failure of the check.
fn recorded<T>(came_to: Result<T, Error>) -> Result<Result<T, String>> {
    match came_to {
        Ok(record) => Ok(Ok(record)),
        Err(Error::Interrupted) => Err(Error::Interrupted.into()),
        Err(why) => Ok(Err(not_recorded(&why))),
    }
}

/// The line that says there is no record, and `why`.
fn not_recorded(why: &dyn std::fmt::Display) -> String {
    format!("which of the C's functions these runs run is not recorded: {why}")
}

/// The lines before the summary: what was left out, the pieces named, the
/// differences kept. `ledger_rel` is the ledger under the project root.
fn detail_lines(report: &Report, ledger_rel: &str) -> Vec<String> {
    let c = &report.counts;
    let mut lines = Vec::new();
    if let Some(words) = &report.mixed_link {
        lines.push(format!(
            "inputs check: the program as it stands does not link:\n{words}"
        ));
        return lines;
    }
    if c.inputs_left_out > 0 {
        lines.push(format!(
            "inputs check: {}{} more inputs were found than the {} this check runs: they \
             were left out (put the ones that matter in {ledger_rel}/{}/, which come first)",
            if c.inputs_count_stopped {
                "at least "
            } else {
                ""
            },
            ic::thousands(c.inputs_left_out as u64),
            ic::thousands(c.inputs_run as u64),
            ic::INPUTS_DIR
        ));
    }
    if c.inputs_too_large > 0 {
        lines.push(format!(
            "inputs check: {} too large to take (over {} MiB in the project, over {} MiB in \
             inputs/)",
            files(c.inputs_too_large),
            ic::MAX_PROJECT_INPUT_BYTES >> 20,
            ic::MAX_LEDGER_INPUT_BYTES >> 20
        ));
    }
    if report.shapes_left_out > 0 {
        lines.push(format!(
            "inputs check: {} more ways from your features were left out (at most {})",
            report.shapes_left_out,
            ic::MAX_SHAPES
        ));
    }
    for (n, d) in report.differences.iter().enumerate() {
        lines.push(format!(
            "inputs check: difference {}: {}",
            n + 1,
            ic::difference_words(report, d)
        ));
        for part in d.parts.iter().filter(|p| p.offset.is_some()) {
            lines.push(format!("    C:    {}", part.c));
            lines.push(format!("    Rust: {}", part.rust));
        }
    }
    if c.different > report.differences.len() as u64 {
        lines.push(format!(
            "inputs check: the report keeps the first {} differences of {}",
            report.differences.len(),
            ic::thousands(c.different)
        ));
    }
    if let Some(named) = &report.named {
        for t in &named.tried {
            let words = match t.outcome.as_str() {
                "goes-away" => "the difference goes away",
                "stays" => "the difference stays",
                _ => "the program does not link that way",
            };
            lines.push(format!(
                "inputs check: with {}'s C back in place of its Rust, {words}",
                t.unit
            ));
        }
    }
    lines
}

/// `n file(s)`.
fn files(n: usize) -> String {
    format!(
        "{} {}",
        ic::thousands(n as u64),
        if n == 1 { "file was" } else { "files were" }
    )
}

/// The progress of a check: human lines (every few seconds) and events.
struct Progress {
    /// When the last human progress line went out.
    said: Option<Instant>,
    /// A person's terminal (else events).
    human: bool,
}

impl harness_oracle::InputsProgress for Progress {
    fn message(&mut self, text: &str) {
        out(format!("inputs check: {text}"));
    }

    fn runs(&mut self, done: u64, of: u64) {
        if self.human {
            let due = self
                .said
                .is_none_or(|at| at.elapsed() >= HUMAN_PROGRESS_EVERY)
                || done == of;
            if due && done > 0 {
                out(format!(
                    "inputs check: {} of {} runs",
                    ic::thousands(done),
                    ic::thousands(of)
                ));
                self.said = Some(Instant::now());
            } else if self.said.is_none() {
                self.said = Some(Instant::now());
            }
            return;
        }
        report::event(&ProgressEvent {
            k: "inputs-progress",
            done,
            of,
        });
    }
}

/// `inputs-progress`: how many runs of how many are done.
#[derive(Serialize)]
struct ProgressEvent {
    /// The event kind.
    k: &'static str,
    /// Runs done.
    done: u64,
    /// Runs in all.
    of: u64,
}

/// `inputs-check`: the counts, once the report is written.
#[derive(Serialize)]
struct CheckEvent {
    /// The event kind.
    k: &'static str,
    /// Runs in all.
    runs: u64,
    /// Same result on both programs.
    identical: u64,
    /// Of those, both ended with a non-zero exit.
    identical_both_error: u64,
    /// Skipped, every reason.
    skipped: u64,
    /// Different results.
    different: u64,
    /// The program as it stands linked.
    linked: bool,
    /// The report, under the project root.
    path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only an interrupt ends the command for what the watching came to.
    #[test]
    fn an_error_of_the_watching_is_a_line_and_an_interrupt_is_not() {
        assert_eq!(recorded(Ok(1)).expect("no end"), Ok(1));
        assert_eq!(
            recorded::<()>(Err(Error::Invariant("no facts".into()))).expect("no end"),
            Err("which of the C's functions these runs run is not recorded: no facts".into())
        );
        let ended = recorded::<()>(Err(Error::Interrupted)).expect_err("it ends");
        assert!(matches!(
            ended.downcast_ref::<Error>(),
            Some(Error::Interrupted)
        ));
    }
}
