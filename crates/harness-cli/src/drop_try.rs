//! `harness drop-try <UNIT>` — the way out of a hand-off nobody answers
//! (docs/SCHEMAS.md "Tries set aside"): the unit's tries in progress, both
//! stages, are set aside under `units/<id>/dropped/` with the request each
//! waits on, so the piece no longer waits. Nothing is deleted; the answered
//! turns stay where a new try of the same question replays them. Always
//! allowed: the cockpit decides when to offer it.

use crate::{lock_ledger, out, TargetArg};
use anyhow::{bail, Result};
use harness_core::ledger::Ledger;
use harness_core::waiting;
use harness_core::Plan;

/// `harness drop-try`.
pub(crate) fn cmd_drop_try(
    unit_id: String,
    attempt: Option<String>,
    target: TargetArg,
) -> Result<u8> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, &format!("drop-try {unit_id}"))?;
    let plan_doc = Plan::load(&ledger.plan_path())?;
    let unit = plan_doc.unit(&unit_id)?;
    let all = waiting::waiting_tries(&ledger, &unit.id)?;
    let chosen: Vec<&waiting::WaitingTry> = match &attempt {
        Some(id) => {
            if !harness_core::plan::is_clean_segment(id) {
                bail!("{id:?} is not an attempt id");
            }
            let found: Vec<_> = all.iter().filter(|w| &w.record.id == id).collect();
            if found.is_empty() {
                bail!("drop-try: {unit_id} has no try {id} waiting — nothing to drop");
            }
            found
        }
        None => all.iter().collect(),
    };
    if chosen.is_empty() {
        bail!("drop-try: {unit_id} has no try waiting — nothing to drop");
    }
    let left = all.len() - chosen.len();
    let shown = |p: &std::path::Path| p.strip_prefix(&ctx.root).unwrap_or(p).display().to_string();
    let last = chosen.len() - 1;
    for (i, w) in chosen.into_iter().enumerate() {
        let d = waiting::drop_try(&ledger, w)?;
        let turns = match d.turns {
            0 => "no turn yet".to_string(),
            1 => "1 turn".to_string(),
            n => format!("{n} turns"),
        };
        let question = if d.requests.is_empty() {
            "no unanswered question found"
        } else {
            "its unanswered question with it"
        };
        let end = match (i == last, left) {
            (false, _) => String::new(),
            (true, 0) => "; the piece is no longer waiting".to_string(),
            (true, 1) => "; 1 other try still waits".to_string(),
            (true, n) => format!("; {n} other tries still wait"),
        };
        out(format!(
            "drop-try: {unit_id} — try {} of its {} set aside in {} ({turns}, {question}){end}",
            d.id,
            if d.driver { "test program" } else { "Rust" },
            shown(&d.to),
        ));
    }
    Ok(0)
}
