//! `harness project accept <id>` (docs/PROJECT-MAP-DESIGN.md §3.6, §3.8):
//! make a mapped program or library a tool. The checks, the re-link, the
//! trial of how the program is run and the `harness.toml` it writes are
//! harness-oracle's ([`harness_oracle::projectmap::accept`]); this command
//! takes the locks (the project lock, then an existing tool's ledger lock,
//! in that order), prints each pick in words **before** writing, writes the
//! one file and says what the trial showed and what to do next. Exit 1
//! when refused (one sentence), 2 usage.

use crate::{lock_ledger, out, report, require_sandbox};
use anyhow::{bail, Result};
use harness_core::adopt;
use harness_core::config as hconfig;
use harness_core::inputs_check::thousands;
use harness_core::ledger::{Ledger, WriterLock};
use harness_core::plan::{Plan, UnitStatus};
use harness_core::text::safe_line;
use harness_oracle::projectmap::trial::{Ending, Outcome, SampleRun};
use harness_oracle::projectmap::{self, accept};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// One pick, as the `--json` stream carries it.
#[derive(Serialize)]
struct PickEvent<'a> {
    set: &'a str,
    definers: &'a [String],
    keep: &'a str,
    by: &'static str,
}

/// The accepted tool, as the `--json` stream carries it.
#[derive(Serialize)]
struct AcceptEvent<'a> {
    k: &'static str,
    id: &'a str,
    path: &'a str,
    library: bool,
    replaced: bool,
    files: Vec<&'a str>,
    configuration: &'a str,
    flags: &'a [String],
    extra_link_args: &'a [String],
    run_name: &'a str,
    picks: Vec<PickEvent<'a>>,
    not_kept: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    kept: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    dropped: &'a [String],
}

/// One sample's run of the trial, as the `--json` stream carries it.
#[derive(Serialize)]
struct TrialRunEvent<'a> {
    sample: &'a str,
    ended: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    exit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    timeout_secs: Option<u64>,
    stdout_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    stderr_first_line: Option<&'a str>,
}

/// The trial of how the program is run, as the `--json` stream carries it.
#[derive(Serialize)]
struct TrialEvent<'a> {
    k: &'static str,
    id: &'a str,
    flags: &'a [String],
    by: &'static str,
    tried: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_tried: Option<&'a str>,
    runs: Vec<TrialRunEvent<'a>>,
    /// Written only when it is so: every run printed the same.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    same_output: bool,
    on: bool,
    changed: bool,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    recheck: &'a [String],
}

/// `harness project accept <id> --target DIR [--keep …]… [--run-name NAME]
/// [--run-with FLAGS]`.
pub(crate) fn cmd_accept(
    id: String,
    target: PathBuf,
    keeps: Vec<String>,
    run_name: Option<String>,
    run_with: Option<String>,
    allow_unsandboxed: bool,
) -> Result<u8> {
    if !target.is_dir() {
        bail!(
            "{} is not a folder: point --target at the mapped project's folder",
            safe_line(&target.display().to_string())
        );
    }
    let root = target.canonicalize()?;
    // The folder holds no harness.toml of its own, so no `TargetContext`
    // runs the adoption check for this command: it runs here.
    adopt::check(&root)?;
    projectmap::refuse_root(&root)?;
    require_sandbox(allow_unsandboxed, "project accept")?;
    // `migration/`, `migration/tools/` and the tool's folder are real
    // folders before any lock file is made in them.
    accept::check_folders(&root, &id)?;
    // The project lock, then an existing tool's ledger lock (§3.6).
    let _project = WriterLock::acquire_project(&root, "project accept")?;
    let tool_dir = hconfig::tool_dir(&root, &id);
    let _tool = if std::fs::symlink_metadata(tool_dir.join(hconfig::CONFIG_FILE)).is_ok() {
        Some(lock_ledger(
            &Ledger::at(&root, &tool_dir),
            "project accept",
        )?)
    } else {
        None
    };
    // Nothing states how the project is built and the program links with
    // no settings: the build is stated as adding none, as the cockpit's
    // build dialog states it, and the map made again below is the map
    // under it (removed again when the accept does not finish).
    let as_it_builds = accept::as_it_builds(&root, &id);
    if let Some(s) = &as_it_builds {
        state_as_it_builds(&root, s)?;
    }
    let request = accept::Request {
        id: id.clone(),
        keeps,
        run_name,
        run_with,
        stated_now: as_it_builds.is_some(),
    };
    let mut map_written = false;
    let result = accept_stated(
        &root,
        &target,
        &request,
        allow_unsandboxed,
        &mut map_written,
    );
    // The statement goes with an accept that did not finish, unless the
    // map under it is written already (the two then agree).
    if let (Err(_), Some(s), false) = (&result, &as_it_builds, map_written) {
        let _ = std::fs::remove_file(&s.path);
    }
    let closing = result?;
    if let Some(s) = &as_it_builds {
        if report::mode() == report::Mode::Json {
            report::event(&StatedEvent {
                k: "project-build-stated",
                path: projectmap::config::CONFIG_FILE,
                configuration: s.name,
                from: s.from,
                flags: &[],
                by: "accept",
            });
        }
        out(stated_line(&id, s, &target));
    }
    out(closing);
    Ok(0)
}

/// The build statement accept wrote, as the `--json` stream carries it.
#[derive(Serialize)]
struct StatedEvent<'a> {
    k: &'static str,
    path: &'a str,
    configuration: &'a str,
    from: &'a str,
    flags: &'a [String],
    by: &'static str,
}

/// Write `s` (a new file, never over one, never through a link), recorded
/// as the person's statement — as `project map --flags ""` writes it.
fn state_as_it_builds(root: &Path, s: &accept::AsItBuilds) -> Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&s.path)?;
    let written = file
        .write_all(s.text.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(anyhow::Error::from)
        .and_then(|()| harness_core::adopt::record_stated_config(root).map_err(Into::into));
    if written.is_err() {
        let _ = std::fs::remove_file(&s.path);
    }
    written
}

/// The one line on the statement accept wrote: that nothing said how the
/// project is built, what was written, and how to state the build's own
/// flags instead.
fn stated_line(id: &str, s: &accept::AsItBuilds, target: &Path) -> String {
    format!(
        "project accept {id}: nothing said how the project is built, and {id} links with no \
         settings of the project's own, so {} now says the build adds none (configuration {}, \
         no flags); if the project's build passes its own -D or -I flags, state them with \
         `harness project map --target {} --flags \"<flags>\"` and accept again",
        projectmap::config::CONFIG_FILE,
        s.name,
        report::shell_quote(&target.to_string_lossy())
    )
}

/// The accept itself, once any statement is written: prepared, settled,
/// written (the map made again under a statement accept wrote first, then
/// the tool's file; `map_written` says the first was); its closing line
/// returned.
fn accept_stated(
    root: &Path,
    target: &Path,
    request: &accept::Request,
    allow_unsandboxed: bool,
    map_written: &mut bool,
) -> Result<String> {
    let id = &request.id;
    let mut prepared = accept::prepare(root, request)?;
    let json = report::mode() == report::Mode::Json;
    // Each pick in words before anything is written (§3.3: a new file can
    // shift the indexes, so the person reads which file is kept).
    for p in &prepared.picks {
        out(format!("project accept {id}: {}", p.words()));
    }
    for f in &prepared.not_kept {
        out(format!("  {}: alternative not kept", safe_line(f)));
    }
    for set in &prepared.dropped {
        out(format!(
            "project accept {id}: {set} is not reached with these picks; not recorded"
        ));
    }
    // The program is tried before the file is written, inside the sandbox
    // as the whole-program check runs it; never unconfined unless allowed.
    let may_run = harness_oracle::sandbox_mode() != "none" || allow_unsandboxed;
    let settled = accept::settle(root, &mut prepared, may_run)?;
    if let Some(bytes) = &prepared.map_file {
        projectmap::mapfile::write_bytes(root, bytes)?;
        *map_written = true;
    }
    accept::write(root, &prepared)?;
    // The pieces already in Rust, when the check is new or changed: their
    // verdicts were made under the earlier setting.
    let recheck: Vec<String> = match &settled {
        Some(s) if s.changed => pieces_in_rust(root, &hconfig::tool_dir(root, id)),
        _ => Vec::new(),
    };
    if json {
        report::event(&AcceptEvent {
            k: "project-accept",
            id: &prepared.id,
            path: &prepared.rel,
            library: prepared.library,
            replaced: prepared.existed,
            files: prepared
                .shape
                .files
                .iter()
                .map(|(p, _)| p.as_str())
                .collect(),
            configuration: &prepared.shape.name,
            flags: &prepared.shape.flags,
            extra_link_args: &prepared.libs,
            run_name: &prepared.run_name,
            picks: prepared
                .picks
                .iter()
                .map(|p| PickEvent {
                    set: &p.set,
                    definers: &p.definers,
                    keep: &p.keep,
                    by: p.by,
                })
                .collect(),
            not_kept: &prepared.not_kept,
            kept: &prepared.kept,
            dropped: &prepared.dropped,
        });
    }
    if let Some(s) = &settled {
        if json {
            report::event(&trial_event(id, s, &recheck));
        }
        out(trial_line(id, s, &again_command(request, target)));
    }
    let files: Vec<String> = prepared
        .shape
        .files
        .iter()
        .map(|(p, _)| p.clone())
        .collect();
    for line in crate::allow::accept_lines(root, &files) {
        out(format!(
            "project accept {id}: {line}; once there is a plan, `harness allow --target {} \
             --tool {id}` says which piece, what the yes means and what the checks see of it",
            report::shell_quote(&target.to_string_lossy())
        ));
    }
    Ok(closing_line(&prepared, target, settled.as_ref(), &recheck))
}

/// The `whole-program-trial` event of `s`.
fn trial_event<'a>(id: &'a str, s: &'a accept::Settled, recheck: &'a [String]) -> TrialEvent<'a> {
    let (not_tried, runs) = match s.trial.as_ref().map(|t| &t.outcome) {
        Some(Outcome::NotTried(words)) => (Some(words.as_str()), Vec::new()),
        Some(Outcome::Ran(runs)) => (
            None,
            runs.iter()
                .map(|r| TrialRunEvent {
                    sample: &r.sample,
                    ended: r.ending.word(),
                    exit: match r.ending {
                        Ending::Well => Some(0),
                        Ending::Error(code) => Some(code),
                        _ => None,
                    },
                    timeout_secs: match r.ending {
                        Ending::TimedOut { secs } => Some(secs),
                        _ => None,
                    },
                    stdout_bytes: r.stdout_bytes,
                    stderr_first_line: r.stderr_line.as_deref(),
                })
                .collect(),
        ),
        None => (None, Vec::new()),
    };
    TrialEvent {
        k: "whole-program-trial",
        id,
        flags: &s.flags,
        by: if s.person { "person" } else { "accept" },
        tried: s.trial.is_some(),
        not_tried,
        runs,
        same_output: s.trial.as_ref().is_some_and(|t| t.same_output),
        on: s.on,
        changed: s.changed,
        recheck,
    }
}

/// The ids of the tool's pieces accepted in Rust (verified or merged in
/// its plan), in the plan's order; none when it has no plan yet.
fn pieces_in_rust(root: &Path, tool_dir: &Path) -> Vec<String> {
    let ledger = Ledger::at(root, tool_dir);
    let Ok(plan) = Plan::load(&ledger.plan_path()) else {
        return Vec::new();
    };
    plan.units
        .iter()
        .filter(|u| matches!(u.status, UnitStatus::Verified | UnitStatus::Merged))
        .map(|u| u.id.clone())
        .collect()
}

/// The command that accepts the tool again as the person did (the same
/// picks and run name), without `--run-with`: the caller adds it.
fn again_command(request: &accept::Request, target: &Path) -> String {
    let mut cmd = format!(
        "harness project accept {} --target {}",
        request.id,
        report::shell_quote(&target.to_string_lossy())
    );
    for keep in &request.keeps {
        cmd.push_str(&format!(" --keep {}", report::shell_quote(keep)));
    }
    if let Some(name) = &request.run_name {
        cmd.push_str(&format!(" --run-name {}", report::shell_quote(name)));
    }
    cmd
}

/// `flags` as the trial's line says them: `no flags`, else the flags.
fn flags_words(flags: &[String]) -> String {
    if flags.is_empty() {
        "no flags".to_string()
    } else {
        safe_line(&flags.join(" "))
    }
}

/// A sample as the person knows it.
fn sample_words(sample: &str) -> &'static str {
    match sample {
        "sample_text.txt" => "the text sample",
        "sample_rand.bin" => "the random-bytes sample",
        "sample_empty" => "the empty file",
        _ => "a sample",
    }
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What a run printed on stdout: `nothing`, `1 byte`, `30,021 bytes`.
fn bytes_words(n: u64) -> String {
    match n {
        0 => "nothing".to_string(),
        1 => "1 byte".to_string(),
        n => format!("{} bytes", thousands(n)),
    }
}

/// How a run that did not end well ended, in words.
fn bad_ending(e: &Ending) -> String {
    match e {
        Ending::Error(code) => format!("ended with an error (exit {code})"),
        Ending::Crashed => "crashed".to_string(),
        Ending::NotRun => "could not be run or printed too much".to_string(),
        Ending::TimedOut { secs } => format!("did not finish within {secs} seconds"),
        Ending::Well => "ended well".to_string(),
    }
}

/// ` (it said: "…")` from the first of `runs` that printed on stderr.
fn it_said(runs: &[&SampleRun]) -> String {
    runs.iter()
        .find_map(|r| r.stderr_line.as_deref())
        .map(|line| format!(" (it said: \"{line}\")"))
        .unwrap_or_default()
}

/// Whether `runs` may have failed for a file the program tried to write beside
/// its input, as a compressor run without `-c` does: each ended with an error,
/// in the sandbox, which lets the program of this check write none there. What
/// it said is not read for it: its words are its own.
fn may_have_written(runs: &[SampleRun]) -> bool {
    harness_oracle::sandbox_mode() != "none"
        && runs.iter().all(|r| matches!(r.ending, Ending::Error(_)))
}

/// What is said then, at the end of the trial's line.
const IF_IT_WROTE: &str = "If it tried to write a file: in this check it may write none beside \
                           its input, so give the flag that makes it print (often -c).";

/// What the program did in the trial, after "the program": the evidence.
fn evidence(runs: &[SampleRun]) -> String {
    let bad: Vec<&SampleRun> = runs.iter().filter(|r| r.ending != Ending::Well).collect();
    let printed = and_list(
        &runs
            .iter()
            .map(|r| bytes_words(r.stdout_bytes))
            .collect::<Vec<_>>(),
    );
    if let Some(t) = runs
        .iter()
        .find(|r| matches!(r.ending, Ending::TimedOut { .. }))
    {
        return format!(
            "{} on {} and was stopped",
            bad_ending(&t.ending),
            sample_words(&t.sample)
        );
    }
    if bad.is_empty() {
        if runs.iter().all(|r| r.stdout_bytes == 0) {
            return "ended well each time but printed nothing on any sample (the check compares \
                    what the program prints)"
                .to_string();
        }
        return format!("printed {printed}, and ended well each time");
    }
    if bad.len() == runs.len() {
        let first = bad_ending(&bad[0].ending);
        let same = bad
            .iter()
            .all(|r| std::mem::discriminant(&r.ending) == std::mem::discriminant(&bad[0].ending));
        let how = match (&bad[0].ending, same) {
            (Ending::Error(_), true) => "ended with an error each time".to_string(),
            (_, true) => format!("{first} each time"),
            _ => and_list(
                &bad.iter()
                    .map(|r| format!("{} on {}", bad_ending(&r.ending), sample_words(&r.sample)))
                    .collect::<Vec<_>>(),
            ),
        };
        return format!("{how}{}", it_said(&bad));
    }
    let well: Vec<String> = runs
        .iter()
        .filter(|r| r.ending == Ending::Well)
        .map(|r| sample_words(&r.sample).to_string())
        .collect();
    let badly: Vec<String> = bad
        .iter()
        .map(|r| format!("{} on {}", bad_ending(&r.ending), sample_words(&r.sample)))
        .collect();
    format!(
        "printed {printed}; it ended well on {} but {}{}",
        and_list(&well),
        and_list(&badly),
        it_said(&bad)
    )
}

/// The trial's one line: the evidence and what it settled.
fn trial_line(id: &str, s: &accept::Settled, again: &str) -> String {
    let flags = flags_words(&s.flags);
    let Some(trial) = &s.trial else {
        return if s.person {
            format!(
                "project accept {id}: the whole-program check is on with {flags}, written \
                 untried: there is no sandbox here, and the trial would run the project's code \
                 unconfined (pass --allow-unsandboxed to allow that)"
            )
        } else {
            format!(
                "project accept {id}: the program was not tried, since there is no sandbox here \
                 and the trial would run the project's code unconfined, so the whole-program \
                 check is still off: pass --allow-unsandboxed to try it, or say how the program \
                 is run, for example {again} --run-with=<flags>"
            )
        };
    };
    let what = match &trial.outcome {
        Outcome::NotTried(words) => format!(
            "project accept {id}: the program could not be tried with {flags} ({})",
            words
        ),
        Outcome::Ran(runs) => {
            let on = if runs.len() == 3 {
                "the three sample files".to_string()
            } else {
                "the sample files".to_string()
            };
            format!(
                "project accept {id}: run on {on} with {flags}, the program {}",
                evidence(runs)
            )
        }
    };
    // Every run printed the same: every ending was good, and the first run's
    // count is every run's.
    if let (false, true, Outcome::Ran(runs)) = (s.person, trial.same_output, &trial.outcome) {
        return format!(
            "project accept {id}: run on the three sample files with {flags}, the program ended \
             well each time and printed the same {} for each of the three different files, so \
             this does not show that it reads its input (it may have printed its help), and the \
             whole-program check stays off: say how the program is run, for example {again} \
             --run-with=<flags>, or --run-with=\"\" when it takes only the file",
            bytes_words(runs.first().map_or(0, |r| r.stdout_bytes))
        );
    }
    let wrote = match &trial.outcome {
        Outcome::Ran(runs) if may_have_written(runs) => Some(IF_IT_WROTE),
        _ => None,
    };
    let says = trial.says_something();
    match (s.person, says) {
        (false, true) => format!(
            "{what}: the whole-program check is on, the program run with {flags}. If it should \
             be run with flags, accept it again with --run-with."
        ),
        (false, false) => format!(
            "{what}, so the whole-program check is still off: say how the program is run, for \
             example {again} --run-with=<flags>{}",
            wrote.map_or_else(String::new, |w| format!(". {w}"))
        ),
        (true, true) if trial.same_output => format!(
            "{what}: the whole-program check is on with these flags. Note: the program printed \
             the same for each of the three different files, so these runs do not show that it \
             reads its input."
        ),
        (true, true) => format!("{what}: the whole-program check is on with these flags."),
        (true, false) => {
            let warning = match &trial.outcome {
                Outcome::Ran(runs) if runs.iter().all(|r| r.ending == Ending::Well) => {
                    "with these flags the program printed nothing on any sample: the \
                     whole-program check will compare nothing until that changes"
                }
                Outcome::Ran(runs)
                    if runs
                        .iter()
                        .any(|r| matches!(r.ending, Ending::TimedOut { .. })) =>
                {
                    "with these flags the C program does not end in time on every sample, and a \
                     Rust can be compared with it only when it does: no verify can judge one \
                     until that changes"
                }
                Outcome::Ran(_) => {
                    "with these flags the C program does not end well on every sample, and the \
                     whole-program check fails whenever it does not: every verify will be red \
                     until that changes"
                }
                Outcome::NotTried(_) => {
                    "it is written untried, and verify will meet the same problem"
                }
            };
            format!(
                "{what}: the whole-program check is on with these flags. Note: {warning}.{}",
                wrote.map_or_else(String::new, |w| format!(" {w}"))
            )
        }
    }
}

/// What was written and what to do next, in one sentence; when the
/// whole-program check is new or changed and pieces are already in Rust,
/// that they were checked under the earlier setting, and how to re-check.
fn closing_line(
    p: &accept::Prepared,
    target: &Path,
    settled: Option<&accept::Settled>,
    recheck: &[String],
) -> String {
    let flags = if p.shape.flags.is_empty() {
        "no flags".to_string()
    } else {
        format!(
            "flags {}",
            p.shape
                .flags
                .iter()
                .map(|f| safe_line(f))
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    let what = if p.library {
        format!(
            "library, {} file(s), compiled, not linked",
            p.shape.files.len()
        )
    } else {
        format!(
            "{} file(s), linked{}, run as {}",
            p.shape.files.len(),
            if p.libs.is_empty() {
                String::new()
            } else {
                format!(" with {}", p.libs.join(" "))
            },
            safe_line(&p.run_name)
        )
    };
    let mut again = if p.existed {
        "; its ledger (plan, units, verdicts) is kept".to_string()
    } else {
        String::new()
    };
    if !p.kept.is_empty() {
        again.push_str(&format!(
            "; kept from the harness.toml there: {} (its own comments are not carried over)",
            p.kept
                .iter()
                .map(|k| safe_line(k))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let quoted = report::shell_quote(&target.to_string_lossy());
    let mut line = format!(
        "project accept: wrote {} ({what}; configuration {}, {flags}{again}); read it with \
         `cat {}`, then scan it: `harness scan --target {quoted} --tool {}`",
        p.rel,
        safe_line(&p.shape.name),
        p.rel,
        p.id
    );
    if let (Some(s), false) = (settled, recheck.is_empty()) {
        let before = match &p.previous {
            None => "while it was off".to_string(),
            Some(old) => format!("with {}", flags_words(old)),
        };
        let (pieces, how) = match recheck {
            [one] => (
                format!("the piece already in Rust, {one}, was"),
                format!(
                    "re-check it: `harness verify {one} --target {quoted} --tool {}`",
                    p.id
                ),
            ),
            many => (
                format!(
                    "the {} pieces already in Rust ({}) were",
                    many.len(),
                    many.join(", ")
                ),
                format!(
                    "re-check each: `harness verify <piece> --target {quoted} --tool {}`",
                    p.id
                ),
            ),
        };
        line.push_str(&format!(
            "; the whole-program check now runs the program with {}, and {pieces} checked \
             {before}: {how}",
            flags_words(&s.flags),
        ));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(sample: &str, ending: Ending, bytes: u64, line: Option<&str>) -> SampleRun {
        SampleRun {
            sample: sample.into(),
            ending,
            stdout_bytes: bytes,
            stderr_line: line.map(str::to_string),
        }
    }

    #[test]
    fn the_evidence_is_said_in_words() {
        let ok = |b| run("sample_text.txt", Ending::Well, b, None);
        assert_eq!(
            evidence(&[
                ok(30_021),
                run("sample_rand.bin", Ending::Well, 17_871, None),
                run("sample_empty", Ending::Well, 0, None)
            ]),
            "printed 30,021 bytes, 17,871 bytes and nothing, and ended well each time"
        );
        assert_eq!(
            evidence(&[ok(0), run("sample_empty", Ending::Well, 0, None)]),
            "ended well each time but printed nothing on any sample (the check compares what \
             the program prints)"
        );
        assert_eq!(
            evidence(&[
                run("sample_text.txt", Ending::Error(1), 0, Some("Usage: lzg x")),
                run("sample_empty", Ending::Error(1), 0, Some("Usage: lzg x")),
            ]),
            "ended with an error each time (it said: \"Usage: lzg x\")"
        );
        assert_eq!(
            evidence(&[
                ok(5),
                run("sample_rand.bin", Ending::Well, 1, None),
                run("sample_empty", Ending::Error(2), 0, Some("empty"))
            ]),
            "printed 5 bytes, 1 byte and nothing; it ended well on the text sample and the \
             random-bytes sample but ended with an error (exit 2) on the empty file (it said: \
             \"empty\")"
        );
        assert_eq!(
            evidence(&[run(
                "sample_text.txt",
                Ending::TimedOut { secs: 2 },
                0,
                None
            )]),
            "did not finish within 2 seconds on the text sample and was stopped"
        );
    }
}
