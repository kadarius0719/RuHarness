//! Promotion of a green migrate attempt into the unit's crate
//! (docs/SCHEMAS.md "Promotion protocol"; docs/CLI-HARDENING.md §2), its
//! crash recovery, the preconditions `migrate` and `promote` share, and the
//! `harness promote` command.
//!
//! ONE marker spans the whole protocol: `units/<id>/.promote-<attempt>/`.
//! It is created when the candidate is staged and removed LAST, after the
//! green tail (verdicts → status → `promoted: true` → `.prev` removed) has
//! completed; every step of the tail is idempotent, so a kill anywhere is
//! re-runnable, and [`recover_promotion`] resolves every marker it finds by
//! EVIDENCE (digests), never by guesswork.

use crate::{out, report, require_sandbox, TargetArg, EXIT_ORACLE_RED};
use anyhow::{bail, Context, Result};
use harness_core::attempts::{self, AttemptRecord};
use harness_core::ledger::Ledger;
use harness_core::test_program::TestProgramState;
use harness_core::traits::OracleStrategy;
use harness_core::{hash, plan, Error, Facts, Plan, TargetContext, Unit, UnitStatus, Verdict};
use std::path::{Path, PathBuf};

/// Prefix of the marker directory (`.promote-<attempt id>`).
const MARKER_PREFIX: &str = ".promote-";

/// How a promotion ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Promotion {
    /// Verified in place; the unit is `verified`.
    Verified,
    /// The in-place verdict was red; everything was rolled back. With what to
    /// do when that was for runs cut off for the first time.
    RolledBack(Option<String>),
}

/// The preconditions `migrate` establishes before running a unit and
/// `promote` re-establishes because the attempt may be older than the
/// tree: the plan's `source_hash` matches the tree, and (R6) a unit with
/// driver-generation history has a `validated` driver — deleting
/// `driver-validation.json` cannot relabel a generated driver as
/// human-written, and one whose strength could not be measured judges no new
/// Rust, whatever the piece's status
/// ([`harness_core::test_program::Check::judges_no_new_rust`]). `what` names
/// the action for the hint.
pub(crate) fn migrate_preconditions(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    what: &str,
) -> Result<()> {
    crate::parts_are_current(ctx)?;
    let closure = facts.include_closure(&unit.files);
    let current = hash::file_set_hash_on_disk(&ctx.root, &closure)?;
    if current != unit.source_hash {
        return Err(Error::Stale {
            subject: format!("unit `{}`", unit.id),
            hint: format!(
                "source changed since planning; run `{}`, then `{}`, review the diff, then \
                 {what}",
                crate::hint(ctx, "scan"),
                crate::hint(ctx, "plan")
            ),
        }
        .into());
    }
    // Asked for its test program, the model answered (about today's C)
    // that none can check it: it stays C, said in one line with the way
    // out — before anything is said of a missing check. The way out is
    // spelled for this target, so it runs as typed.
    if harness_core::status::no_test_possible_now(ledger, unit) {
        let id = &unit.id;
        bail!(harness_core::status::no_test_possible_refusal(id).replace(
            &format!("harness gen-driver {id}"),
            &crate::hint(ctx, &format!("gen-driver {id}"))
        ));
    }
    // The piece holding `main` has no test program to be fresh.
    if !unit.holds_main()
        && (ledger.unit_dir(&unit.id).join("driver-attempts").exists()
            || ledger.driver_validation_path(&unit.id).exists())
    {
        let check = crate::bench::test_program_check(ctx, facts, unit)?;
        if let Some(why) = check.judges_no_new_rust() {
            return Err(Error::Stale {
                subject: format!("the test program of `{}`", unit.id),
                hint: format!("{why}; do that before {what}"),
            }
            .into());
        }
        if check.state != TestProgramState::Ready {
            // One that was accepted leaves its record behind.
            if !ledger.driver_validation_path(&unit.id).exists() {
                bail!(no_test_program_yet(ctx, ledger, &unit.id));
            }
            // Its file or its place in the plan is gone.
            return Err(Error::Stale {
                subject: format!("the test program of `{}`", unit.id),
                hint: format!(
                    "it is no longer there; put it back (git), or make one with `{}`, before \
                     {what}",
                    crate::model_hint(ctx, &format!("gen-driver {}", unit.id))
                ),
            }
            .into());
        }
    }
    Ok(())
}

/// The words for a piece whose test program was asked for and never
/// accepted: what became of the tries, and the command that goes on.
fn no_test_program_yet(ctx: &TargetContext, ledger: &Ledger, id: &str) -> String {
    let tries = harness_core::attempts::load_unit_driver_attempts(ledger, id).unwrap_or_default();
    let waiting = tries.iter().any(|a| a.outcome == "in-progress");
    let finished = tries.iter().any(|a| a.outcome != "in-progress");
    let so_far = if waiting {
        " (one was asked for and waits for its answer)"
    } else if finished {
        " (none of the tries at one was accepted)"
    } else {
        ""
    };
    let retry = if finished && !waiting { " --retry" } else { "" };
    format!(
        "piece `{id}` has no test program yet{so_far}, so nothing can check its Rust; make one \
         first: `{}{retry}`",
        crate::model_hint(ctx, &format!("gen-driver {id}"))
    )
}

/// The `(unit_source, driver)` digests of the current tree (the R-5
/// binding; one implementation, in harness-core).
pub(crate) fn current_binding(
    ctx: &TargetContext,
    facts: &Facts,
    unit: &Unit,
) -> Result<(String, String)> {
    // The piece holding `main` has no test program: its attempts bind the
    // fixed value in its place.
    if !unit.holds_main() {
        unit.oracle_param_str("driver")
            .context("unit has no [unit.oracle] driver")?;
    }
    Ok(attempts::current_binding(ctx, facts, unit)?)
}

/// Copy the closed crate file list (Cargo.toml, Cargo.lock, src/**) — never
/// `target/` — from `from` to a fresh `to`.
pub(crate) fn copy_crate_sources(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to.join("src")).context("creating staged crate")?;
    for name in ["Cargo.toml", "Cargo.lock"] {
        let src = from.join(name);
        if src.exists() {
            std::fs::copy(&src, to.join(name)).with_context(|| format!("copying {name}"))?;
        }
    }
    fn copy_tree(from: &Path, to: &Path) -> Result<()> {
        for entry in std::fs::read_dir(from).context("reading candidate src")? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let (src, dst) = (entry.path(), to.join(&name));
            if src.is_dir() {
                std::fs::create_dir_all(&dst)?;
                copy_tree(&src, &dst)?;
            } else {
                std::fs::copy(&src, &dst)?;
            }
        }
        Ok(())
    }
    copy_tree(&from.join("src"), &to.join("src"))
}

/// Refuse a try whose Rust does something that needs the person's yes and
/// has none on this computer now ([`harness_core::allowed`]): one taken back
/// since the try was made, or never said here. Asked by whoever is about to
/// put a try in place, before anything moves.
fn refuse_without_a_yes(
    ctx: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    record: &AttemptRecord,
    candidate: &Path,
) -> Result<()> {
    let why =
        harness_core::allowed::does_without_a_yes(facts, unit, candidate, |c| crate::hint(ctx, c));
    match why {
        Some(why) => bail!(
            "try {} of {} was not accepted, and nothing changed: {why}",
            record.id,
            unit.id
        ),
        None => Ok(()),
    }
}

/// The paths one promotion touches.
struct Paths {
    crate_dir: PathBuf,
    prev: PathBuf,
    marker: PathBuf,
}

fn paths(ledger: &Ledger, unit: &Unit, crate_name: &str, attempt: &str) -> Paths {
    let unit_dir = ledger.unit_dir(&unit.id);
    Paths {
        crate_dir: unit_dir.join(crate_name),
        prev: unit_dir.join(format!(".{crate_name}.prev")),
        marker: unit_dir.join(format!("{MARKER_PREFIX}{attempt}")),
    }
}

/// Undo a swap: remove the promoted crate, restore `.prev` when there is
/// one, remove the marker.
fn rollback(p: &Paths) -> Result<()> {
    if p.crate_dir.exists() {
        std::fs::remove_dir_all(&p.crate_dir).context("removing unverified promoted crate")?;
    }
    if p.prev.exists() {
        std::fs::rename(&p.prev, &p.crate_dir).context("restoring previous crate")?;
    }
    if p.marker.exists() {
        std::fs::remove_dir_all(&p.marker).context("removing promotion marker")?;
    }
    Ok(())
}

/// The green tail, every step idempotent, in the fixed order: verdicts →
/// status → `promoted: true` → `.prev` → the marker LAST.
fn finish(
    ledger: &Ledger,
    unit: &Unit,
    verdict: &Verdict,
    record: &AttemptRecord,
    p: &Paths,
) -> Result<()> {
    harness_core::not_judged::store_verdict(ledger, &unit.id, verdict)?;
    verdict.store(&ledger.verdict_last_green_path(&unit.id))?;
    harness_core::ledger::write_atomic(
        &ledger.verdict_md_path(&unit.id),
        verdict.render_md().as_bytes(),
    )?;
    plan::set_status(&ledger.plan_path(), &unit.id, UnitStatus::Verified)?;
    if !record.promoted {
        let mut promoted = record.clone();
        promoted.promoted = true;
        promoted.step = attempts::next_step(&ledger.unit_dir(&unit.id));
        promoted.store(&attempts::attempt_dir(ledger, &unit.id, &record.id))?;
    }
    if p.prev.exists() {
        std::fs::remove_dir_all(&p.prev).context("removing previous crate backup")?;
    }
    if p.marker.exists() {
        std::fs::remove_dir_all(&p.marker).context("removing promotion marker")?;
    }
    Ok(())
}

/// Once a try is accepted (its sources are the piece's crate, verified in
/// place): delete the build folder of every try of this piece — the
/// accepted one's too — and keep everything else
/// ([`harness_core::adopt::delete_try_builds`]). One line, prefixed with
/// `command`, says how many tries' builds went; nothing when none did. A
/// folder that cannot be deleted is said in one line and never fails the
/// promotion. The caller holds the writer lock: every command that builds
/// in a try's folder takes it too, so none is building there now.
pub(crate) fn remove_try_builds(ctx: &TargetContext, ledger: &Ledger, unit: &Unit, command: &str) {
    match harness_core::adopt::delete_try_builds(&ledger.unit_dir(&unit.id)) {
        Ok(deleted) if deleted.is_empty() => {}
        Ok(deleted) => out(removed_line(command, deleted.len())),
        Err(e) => {
            let why = match &e {
                Error::Io { path, source } => format!(
                    "{} could not be removed ({source})",
                    path.strip_prefix(&ctx.root).unwrap_or(path).display()
                ),
                other => other.to_string(),
            };
            out(format!(
                "{command}: the tries' build folders were not all removed: {why}; the piece is \
                 accepted all the same"
            ));
        }
    }
}

/// The line [`remove_try_builds`] says when `n` tries' builds went.
fn removed_line(command: &str, n: usize) -> String {
    let (folders, tries) = if n == 1 {
        ("folder", "1 try".to_string())
    } else {
        ("folders", format!("{n} tries"))
    };
    format!(
        "{command}: removed the build {folders} of this piece's {tries} (sources and records stay)"
    )
}

/// Whether the crate on disk is `record`'s candidate (digest match).
fn swapped_in(unit: &Unit, crate_dir: &Path, record: &AttemptRecord) -> bool {
    crate_dir.exists()
        && harness_core::program::crate_digest_of(unit, crate_dir)
            .ok()
            .as_deref()
            == Some(record.candidate_digest.as_str())
}

/// The committed green verdict, when it is bound to the crate on disk.
fn verified_in_place(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &Unit,
    crate_dir: &Path,
) -> Option<Verdict> {
    let v = Verdict::load(&ledger.verdict_latest_path(&unit.id)).ok()?;
    if !v.green {
        return None;
    }
    let now = hash::unit_crate_file_set_hash(&ctx.root, crate_dir).ok()?;
    (now == v.inputs.rust_crate).then_some(v)
}

/// Resolve every promotion that was interrupted, by EVIDENCE. Runs in every
/// writing command right after the writer lock. For each marker
/// `.promote-<id>/`: the crate on disk is the attempt's candidate (digest)
/// or not; if not, the old crate is untouched or moved aside — restore
/// `.prev` when the crate is absent and drop the marker; if so, the
/// committed verdict is green and bound to it (the tail was under way —
/// finish it) or it is not (the in-place verify never completed — roll
/// back). A bare `.<crate>.prev` with no marker (the pre-marker protocol)
/// is resolved the same way: the verdict bound to the crate on disk means
/// the promotion had completed and only the backup is stale.
pub(crate) fn recover_promotion(ctx: &TargetContext, ledger: &Ledger, unit: &Unit) -> Result<()> {
    let Some(crate_name) = unit.oracle_param_str("rust_crate") else {
        return Ok(());
    };
    let unit_dir = ledger.unit_dir(&unit.id);
    let mut markers: Vec<String> = match std::fs::read_dir(&unit_dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .filter_map(|e| {
                e.file_name()
                    .to_str()
                    .and_then(|n| n.strip_prefix(MARKER_PREFIX))
                    .map(str::to_string)
            })
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", unit_dir.display())),
    };
    markers.sort();
    for id in &markers {
        let p = paths(ledger, unit, crate_name, id);
        let record = attempts::load_pinned(ledger, &unit.id, id)?;
        match record {
            Some(record) if swapped_in(unit, &p.crate_dir, &record) => {
                match verified_in_place(ctx, ledger, unit, &p.crate_dir) {
                    Some(verdict) => {
                        finish(ledger, unit, &verdict, &record, &p)?;
                        out(format!(
                            "recover: promotion of `{}` (attempt {id}) had verified in place; \
                             finished its bookkeeping",
                            unit.id
                        ));
                        remove_try_builds(ctx, ledger, unit, "recover");
                    }
                    None => {
                        rollback(&p)?;
                        out(format!(
                            "recover: rolled back an interrupted, unverified promotion of `{}` \
                             (attempt {id})",
                            unit.id
                        ));
                    }
                }
            }
            _ => {
                // Killed before or between the renames (or a stale marker
                // whose crate is another promotion's): nothing of this
                // attempt is at the promoted path.
                if !p.crate_dir.exists() && p.prev.exists() {
                    std::fs::rename(&p.prev, &p.crate_dir).context("restoring previous crate")?;
                }
                std::fs::remove_dir_all(&p.marker).context("removing promotion marker")?;
                out(format!(
                    "recover: cleared the staging of an interrupted promotion of `{}` (attempt \
                     {id}); the previous crate is in place",
                    unit.id
                ));
            }
        }
    }
    // Legacy: a backup with no marker.
    let p = paths(ledger, unit, crate_name, "");
    if p.prev.exists() {
        if p.crate_dir.exists() && verified_in_place(ctx, ledger, unit, &p.crate_dir).is_some() {
            std::fs::remove_dir_all(&p.prev).context("finishing promotion cleanup")?;
            out(format!(
                "recover: promotion of `{}` had completed (verdict bound to the crate on disk); \
                 removed the leftover backup",
                unit.id
            ));
            remove_try_builds(ctx, ledger, unit, "recover");
        } else {
            if p.crate_dir.exists() {
                std::fs::remove_dir_all(&p.crate_dir)
                    .context("removing unverified promoted crate")?;
            }
            std::fs::rename(&p.prev, &p.crate_dir).context("restoring previous crate")?;
            out(format!(
                "recover: rolled back an interrupted, unverified promotion of `{}`",
                unit.id
            ));
        }
    }
    Ok(())
}

/// Promote `record`'s candidate (at `candidate`) into the unit's crate and
/// verify it IN PLACE; nothing is persisted unless the verdict is green.
/// The caller has taken the writer lock, run [`recover_promotion`], and
/// established the refusals of docs/CLI-HARDENING.md §2. `command` (`migrate`,
/// `promote`) begins the line that says the check's time.
#[allow(clippy::too_many_arguments)]
pub(crate) fn promote_attempt(
    command: &str,
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    oracle: &dyn OracleStrategy,
    unit: &Unit,
    record: &AttemptRecord,
    candidate: &Path,
    features: &harness_core::features::FeatureSnapshot,
) -> Result<Promotion> {
    // Before anything moves: once a try is in place it is the piece's
    // accepted Rust, which no check asks about again.
    refuse_without_a_yes(ctx, facts, unit, record, candidate)?;
    let crate_name = unit
        .oracle_param_str("rust_crate")
        .context("unit has no rust_crate oracle param")?;
    let p = paths(ledger, unit, crate_name, &record.id);
    if p.marker.exists() {
        bail!(
            "harness bug: promotion marker {} exists after recovery",
            p.marker.display()
        );
    }
    let staged = p.marker.join(crate_name);
    copy_crate_sources(candidate, &staged)?;
    if harness_core::program::crate_digest_of(unit, &staged)? != record.candidate_digest {
        std::fs::remove_dir_all(&p.marker).ok();
        bail!("staged candidate digest does not match the attempt record; not promoting");
    }
    // Two renames; the marker stays until the tail is done (recovery
    // resolves a kill anywhere by evidence).
    if p.crate_dir.exists() {
        std::fs::rename(&p.crate_dir, &p.prev).context("moving current crate aside")?;
    }
    std::fs::rename(&staged, &p.crate_dir).context("swapping candidate in")?;

    // What an earlier check of these same files found to vary still holds.
    let earlier = Verdict::load(&ledger.verdict_latest_path(&unit.id)).ok();
    // The judge again, the Rust now in its place: its time said in its own
    // line, as the first check's is (at a terminal only).
    let mut cut_off_once = false;
    let in_place = oracle
        .verify_timed(ctx, unit, features)
        .map(|(verdict, times)| {
            report::human_line(harness_core::timings::line(
                &format!("{command}: the check again, with the Rust in its place"),
                &times,
            ));
            match &earlier {
                Some(earlier) => verdict.keeping_what_varied(earlier),
                None => verdict,
            }
        })
        // So does what any check ever saw of them, whatever became of the
        // try that saw it.
        .and_then(|verdict| {
            let id = Some(record.id.as_str());
            harness_core::rust_varied::held_to_what_varied(
                ledger,
                &unit.id,
                &p.crate_dir,
                id,
                ctx.config.run_limit_secs(),
                verdict,
            )
        })
        .map(|held| {
            if let Some(words) = &held.not_asked {
                out(format!("promote: {words}"));
            }
            cut_off_once = held.cut_off_once;
            held.verdict
        });
    // And, from before there was a list of that, what a check of the try, of
    // another sample of its question, or the repair asked for because of it,
    // keeps: whatever it says, a try it speaks of is not accepted.
    let in_place = match in_place {
        Ok(v) if v.green => match harness_llm::seen_to_vary(ledger, record, (&p.crate_dir, &v)) {
            Ok(Some(words)) => {
                let (name, detail) = words.split_once(": ").unwrap_or(("", &words));
                Ok(
                    v.with_what_an_earlier_check_saw(harness_core::verdict::Check {
                        name: name.into(),
                        passed: false,
                        detail: detail.into(),
                    }),
                )
            }
            Ok(None) => Ok(v),
            Err(e) => Err(e),
        },
        other => other,
    };
    let verdict = match in_place {
        Ok(v) if v.green => v,
        other => {
            rollback(&p)?;
            // The red in-place verdict is NOT stored (SCHEMAS.md "Promotion
            // protocol" (4)): its checks are reported as courtesy — human
            // lines and `check` events — but never a `verdict` line, which
            // names a stored file.
            if let Ok(v) = &other {
                for c in &v.checks {
                    out(format!(
                        "promote: {}",
                        harness_oracle::check_screen_line(
                            c,
                            harness_core::program::accepted_tool(ctx)
                        )
                    ));
                }
                report::checks(&unit.id, v);
            }
            report::event(&report::PromoteEvent {
                k: "promote",
                unit: &unit.id,
                attempt: &record.id,
                result: "rolled-back",
            });
            // Neither green nor red: the try is what it was, and says so.
            if let Err(Error::NotJudged {
                unit: id,
                words,
                pieces,
            }) = other
            {
                return Err(Error::NotJudged {
                    unit: id,
                    words: format!(
                        "{words}\nThe try {} stays as it is, green and not accepted, and {} is \
                         what it was before. Once that is done, `{}` judges it in its place and \
                         accepts it.",
                        record.id,
                        unit.id,
                        crate::hint(ctx, &format!("promote {} {}", unit.id, record.id))
                    ),
                    pieces,
                }
                .into());
            }
            other?; // a harness error surfaces as such; a red verdict falls through
                    // `promote` in either command: it asks no model.
            let again = crate::hint(ctx, &format!("promote {} {}", unit.id, record.id));
            return Ok(Promotion::RolledBack(cut_off_once.then(|| {
                harness_core::rust_varied::while_putting_in_place(&again)
            })));
        }
    };
    finish(ledger, unit, &verdict, record, &p)?;
    report::verdict(&unit.id, &verdict, &ledger.verdict_latest_path(&unit.id));
    report::event(&report::PromoteEvent {
        k: "promote",
        unit: &unit.id,
        attempt: &record.id,
        result: "verified",
    });
    Ok(Promotion::Verified)
}

/// `harness promote <UNIT> <ATTEMPT>`: the explicit act that Accept is.
pub(crate) fn cmd_promote(
    unit_id: String,
    attempt_id: String,
    target: TargetArg,
    replace: bool,
    allow_unsandboxed: bool,
) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness promote")?;
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = crate::lock_ledger(&ledger, &format!("promote {unit_id} {attempt_id}"))?;
    let plan_doc = Plan::load(&ledger.plan_path())?;
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid; fix it before promoting")?;
    let unit = plan_doc.unit(&unit_id)?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    // Accepted, a unit that is no piece would be one again until the next
    // plan, and its crate would go into the program. Before the recovery,
    // which can accept it too.
    crate::may_be_accepted_first(&ctx, &facts, &plan_doc, unit)?;
    recover_promotion(&ctx, &ledger, unit)?;

    // 1–3: the record, by id, and what it claims.
    let record = attempts::load_pinned(&ledger, &unit_id, &attempt_id)?
        .with_context(|| format!("unit `{unit_id}` has no attempt `{attempt_id}`"))?;
    if let Some(stage) = &record.stage {
        bail!(
            "attempt {attempt_id} is a `{stage}` attempt; `harness promote` takes migrate \
             attempts (drivers: `harness gen-driver --promote`)"
        );
    }
    if record.outcome != "green" {
        bail!(
            "attempt {attempt_id} is `{}`, not green; only a green attempt can be promoted",
            record.outcome
        );
    }
    if record.turns.last().is_none_or(|t| t.result != "green") || record.candidate_digest.is_empty()
    {
        bail!("attempt {attempt_id} claims green but its last turn or candidate digest says otherwise; refusing");
    }
    if record.promoted && !replace {
        bail!("attempt {attempt_id} is already promoted — pass --replace to promote it again");
    }
    // 4: the preconditions migrate had, re-established.
    migrate_preconditions(&ctx, &ledger, &facts, unit, "promoting")?;
    // 5: the record is bound to the CURRENT inputs (R-5 provenance).
    let (unit_source, driver) = current_binding(&ctx, &facts, unit)?;
    if record.unit_source != unit_source || record.driver != driver {
        let moved = if record.unit_source != unit_source {
            "unit source"
        } else {
            "driver"
        };
        return Err(Error::Stale {
            subject: format!("attempt {attempt_id}"),
            hint: format!(
                "it is bound to superseded inputs (its {moved} is not the current one); make a \
                 new try against today's files: `{}`",
                crate::model_hint(&ctx, &format!("migrate {unit_id} --no-promote"))
            ),
        }
        .into());
    }
    // 6: the candidate is intact.
    let attempt_dir = attempts::attempt_dir(&ledger, &unit_id, &attempt_id);
    let candidate = attempt_dir.join("candidate");
    if !candidate.is_dir() {
        bail!("attempt {attempt_id} has no candidate/ to promote (pruned?)");
    }
    if harness_core::program::crate_digest_of(unit, &candidate)? != record.candidate_digest {
        bail!("attempt {attempt_id}: candidate/ does not match the record's digest; refusing");
    }
    // 7: a verified unit is replaced only on request.
    if matches!(unit.status, UnitStatus::Verified | UnitStatus::Merged) && !replace {
        bail!(
            "unit `{unit_id}` is already {} — pass --replace to replace its crate",
            unit.status.as_str()
        );
    }

    let oracle = crate::oracle_for(unit, &ledger);
    // The person's features, once for this command (docs/FEATURES-DESIGN.md
    // §2.2).
    let features = harness_core::features::FeatureSnapshot::load(&ctx);
    crate::announce_features(&features);
    match promote_attempt(
        "promote", &ctx, &ledger, &facts, &*oracle, unit, &record, &candidate, &features,
    )? {
        Promotion::Verified => {
            out(format!(
                "promote: {unit_id} attempt {attempt_id} promoted and verified — status set to \
                 verified"
            ));
            // Before the notes about the Rust, which close what is said.
            remove_try_builds(&ctx, &ledger, unit, "promote");
            crate::say_worth_knowing(
                "promote",
                &harness_core::worth_knowing::notes_of_unit(&ledger, unit),
                harness_core::worth_knowing::memory_granted(&facts, unit),
                Some(&crate::revise::command(&ctx, &unit_id)),
                &harness_core::writer_notes::of_unit(&ledger, unit),
            );
            Ok(0)
        }
        Promotion::RolledBack(again) => {
            out(format!(
                "promote: {unit_id} attempt {attempt_id} did not verify in place — rolled back"
            ));
            if let Some(words) = again {
                out(format!("promote: {words}"));
            }
            Ok(EXIT_ORACLE_RED)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line after an accepted try: one try or several, the command's
    /// own prefix.
    #[test]
    fn the_removed_line_counts_the_tries() {
        assert_eq!(
            removed_line("promote", 1),
            "promote: removed the build folder of this piece's 1 try (sources and records stay)"
        );
        assert_eq!(
            removed_line("migrate", 3),
            "migrate: removed the build folders of this piece's 3 tries (sources and records stay)"
        );
    }
}
