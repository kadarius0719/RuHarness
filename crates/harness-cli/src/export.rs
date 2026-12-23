//! `harness export [--to <dir>] [--name <name>]` (docs/SCHEMAS.md "`harness
//! export`"): once every piece and the program's start are in Rust, the
//! program as a cargo workspace of its own in `<dir>`, outside the project,
//! built and compared with the C program first. It changes nothing in the
//! project or its ledger but its own scratch folder and, once the folder is
//! written, its record (`<ledger>/export.json`), which the next export
//! defaults to.

use crate::{lock_ledger, out, report, require_sandbox, TargetArg, EXIT_ORACLE_RED};
use anyhow::{bail, Result};
use harness_core::export as ex;
use harness_core::ledger::Ledger;
use harness_oracle::{ExportOutcome, ExportRequest};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// `harness export`: without `--to`, into the folder of the last export
/// (its record, `<ledger>/export.json`) while that folder is still there
/// with its marker, refused with what to type when there is no record or
/// the folder is gone; without `--name`, the last export's name, else the
/// oracle's rule (the stem of the file holding `main`). An explicit value
/// always wins, and the new record replaces the old.
pub(crate) fn cmd_export(
    target: TargetArg,
    to: Option<&Path>,
    name: Option<&str>,
    allow_unsandboxed: bool,
) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness export")?;
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, "export")?;
    let record = ex::load_record(&ledger);
    let to: PathBuf = match (to, &record) {
        (Some(to), _) => to.to_path_buf(),
        // A record that came with an adopted folder names the original's
        // folder, which may be another project's on this computer: never
        // written into unasked (`state status` says the same).
        (None, Some(record)) if ex::written_elsewhere(&ctx) => bail!(
            "export: the program was written to {} on another computer, before you adopted \
             this folder: say where to write it here: --to <folder>",
            harness_core::text::safe_line(&record.to)
        ),
        // The recorded folder is used only while it is still there with
        // this program's marker: a record whose folder is gone (deleted,
        // moved, or written on another computer: the ledger travels with
        // the project) must not decide where files are written.
        (None, Some(record)) if ex::marker_there(Path::new(&record.to), &record.name) => {
            PathBuf::from(&record.to)
        }
        (None, Some(record)) => bail!(
            "export: the folder the program was written to is no longer there ({}): say \
             where to write it now: --to <folder>",
            harness_core::text::safe_line(&record.to)
        ),
        (None, None) => {
            let root = ctx.root.canonicalize().unwrap_or_else(|_| ctx.root.clone());
            bail!(
                "export: {}",
                ex::no_folder_refusal(ex::proposed_folder(&root).as_deref())
            );
        }
    };
    let name = name.or(record.as_ref().map(|r| r.name.as_str()));
    let outcome = harness_oracle::export(&ctx, &ExportRequest { to: &to, name }, &mut Progress)?;
    match outcome {
        ExportOutcome::Refused(why) => bail!("export: {why}"),
        ExportOutcome::Failed(failed) => {
            for check in &failed.checks {
                out(format!(
                    "export: {}",
                    harness_oracle::check_screen_line(
                        check,
                        harness_core::program::accepted_tool(&ctx)
                    )
                ));
                check_event(check);
            }
            report::event(&FailedEvent {
                k: "export-failed",
                words: &failed.words,
            });
            out(format!("export: {}", failed.words));
            Ok(EXIT_ORACLE_RED)
        }
        ExportOutcome::Written(done) => {
            for check in &done.checks {
                out(format!(
                    "export: {}",
                    harness_oracle::check_screen_line(
                        check,
                        harness_core::program::accepted_tool(&ctx)
                    )
                ));
                check_event(check);
            }
            if done.replaced > 0 {
                out(format!(
                    "export: removed the {} file{} of the earlier export first",
                    done.replaced,
                    if done.replaced == 1 { "" } else { "s" }
                ));
            }
            let dir = done.dir.display().to_string();
            report::event(&WrittenEvent {
                k: "export",
                dir: &dir,
                name: &done.name,
                pieces: done.pieces,
                files: &done.files,
                replaced: done.replaced,
                attention: crate::behind::Attention::of(&done.attention),
            });
            for (unit, words) in &done.attention {
                out(format!("export: {unit}: {words}"));
            }
            let linked = done.made_elsewhere.iter().filter_map(|(_, w)| w.as_ref());
            let here = done.made_elsewhere.len() - linked.clone().count();
            let lines = harness_core::build_to::recheck_lines(here, 0, ctx.tool.as_deref());
            for line in lines.iter().chain(linked) {
                out(format!("export: {line}"));
            }
            if done.worth_knowing > 0 {
                out(format!(
                    "export: {} worth knowing (what the checks cannot see); the README \
                     lists {} under Worth knowing",
                    if done.worth_knowing == 1 {
                        "1 piece has something".to_string()
                    } else {
                        format!("{} pieces have something", done.worth_knowing)
                    },
                    if done.worth_knowing == 1 {
                        "it"
                    } else {
                        "them"
                    }
                ));
            }
            if done.writers_said > 0 {
                out(format!(
                    "export: the README also quotes what the writers of {} said they had to \
                     guess: their own words, which no check looked at",
                    if done.writers_said == 1 {
                        "1 piece".to_string()
                    } else {
                        format!("{} pieces", done.writers_said)
                    }
                ));
            }
            out(format!(
                "export: wrote {dir}: {} as a Rust program, {} piece{} and its start. Build it \
                 there with: cargo build --release",
                done.name,
                done.pieces,
                if done.pieces == 1 { "" } else { "s" }
            ));
            out(format!("export: {}", done.reaches));
            Ok(0)
        }
    }
}

/// One `export-check` event per sample check (events mode only).
fn check_event(check: &harness_core::verdict::Check) {
    report::event(&CheckEvent {
        k: "export-check",
        name: &check.name,
        passed: check.passed,
        detail: &check.detail,
    });
}

/// Progress: one line per step.
struct Progress;

impl harness_oracle::ExportProgress for Progress {
    fn message(&mut self, text: &str) {
        out(format!("export: {text}"));
    }
}

/// `export-check`: one sample check of the exported program.
#[derive(Serialize)]
struct CheckEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// The check's name (`whole-program:<sample>`).
    name: &'a str,
    /// It passed.
    passed: bool,
    /// What it found.
    detail: &'a str,
}

/// `export-failed`: the export did not build or did not behave like the C
/// program; nothing was written.
#[derive(Serialize)]
struct FailedEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// What failed, in plain words.
    words: &'a str,
}

/// `export`: the folder was written.
#[derive(Serialize)]
struct WrittenEvent<'a> {
    /// The event kind.
    k: &'static str,
    /// The folder, absolute.
    dir: &'a str,
    /// The program's name.
    name: &'a str,
    /// How many pieces besides the program's start.
    pieces: usize,
    /// Every file written, relative to the folder (the marker aside).
    files: &'a [String],
    /// How many files of an earlier export were removed first.
    replaced: usize,
    /// Pieces whose test program's own check does not count today.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attention: Vec<crate::behind::Attention<'a>>,
}
