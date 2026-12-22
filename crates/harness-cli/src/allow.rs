//! `harness allow [<UNIT> [<WHAT>]]` — the person's yes to what a piece's
//! Rust may do beyond what follows from its C ([`harness_core::allowed`]).
//! Without `--yes` it only shows: which pieces need one, or for one piece
//! what the yes means and what the checks see of it. With `--yes` it is
//! written into the piece's entry of the plan, and nothing else changes: no
//! map, no scan, no new plan, no other piece.
//!
//! No model and no agent may say this yes: the command is no act of the chat
//! nor of the agent server.

use crate::{hint, lock_ledger, out, TargetArg};
use anyhow::{bail, Result};
use harness_core::allowed::{self, Permission, PERMISSIONS};
use harness_core::ledger::Ledger;
use harness_core::text::safe_line;
use harness_core::{plan, Plan};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// `harness allow`.
pub(crate) fn cmd_allow(
    unit_id: Option<String>,
    what: Option<String>,
    yes: bool,
    take_back: bool,
    target: TargetArg,
) -> Result<u8> {
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let plan_doc = Plan::load(&ledger.plan_path())?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    let Some(unit_id) = unit_id else {
        return list(&ctx, &plan_doc, &facts);
    };
    let unit = plan_doc.unit(&unit_id)?;
    let needed = allowed::needed(&facts, unit);
    let chosen: Vec<Permission> = match &what {
        Some(word) => {
            let Some(p) = Permission::from_word(word) else {
                bail!(
                    "{word:?} is not something that can be allowed: say {}",
                    PERMISSIONS.map(Permission::word).join(" or ")
                );
            };
            if !take_back && !needed.iter().any(|(n, _)| *n == p) {
                bail!(
                    "{unit_id}'s C does not need that: nothing in it {} — nothing to allow",
                    p.does()
                );
            }
            vec![p]
        }
        None if yes || take_back => {
            bail!(
                "say what: `{}`",
                hint(
                    &ctx,
                    &format!(
                        "allow {unit_id} <{}>",
                        PERMISSIONS.map(Permission::word).join("|")
                    )
                )
            )
        }
        None => needed.iter().map(|(p, _)| *p).collect(),
    };
    if chosen.is_empty() {
        out(format!(
            "allow: {unit_id} needs no permission from you: what its Rust may use follows from \
             its C"
        ));
        return Ok(0);
    }
    for p in chosen {
        let word = p.word();
        if take_back {
            let _lock = lock_ledger(&ledger, &format!("allow {unit_id}"))?;
            out(if plan::allow(&ledger.plan_path(), &unit_id, p, false)? {
                format!(
                    "allow: taken back — {unit_id}'s Rust may no longer do what \"{word}\" \
                     allowed; Rust of it already accepted stays, and fails when it is verified \
                     again"
                )
            } else {
                format!("allow: {unit_id} was not allowed that; nothing changed")
            });
            continue;
        }
        for line in allowed::card(&ctx.root, &facts, unit, p) {
            out(format!("allow: {line}"));
        }
        let had = unit.allowed.iter().any(|w| w == word);
        if had {
            out(format!("allow: you have allowed this for {unit_id}"));
        } else if yes {
            let _lock = lock_ledger(&ledger, &format!("allow {unit_id}"))?;
            plan::allow(&ledger.plan_path(), &unit_id, p, true)?;
            out(format!(
                "allow: recorded — {unit_id} may do this. To take it back: `{}`",
                hint(&ctx, &format!("allow {unit_id} {word} --take-back"))
            ));
        } else {
            out(format!(
                "allow: nothing is recorded yet. To allow it for {unit_id}: `{}`",
                hint(&ctx, &format!("allow {unit_id} {word} --yes"))
            ));
        }
    }
    Ok(0)
}

/// What `harness project accept` says of a tool whose compiled files `files`
/// do something that needs the person's yes: one line for each such thing,
/// with the files that do it and, for the environment, the variables their
/// text names; for signals, that no test sends one. Read from the map the accept was made from; nothing when it
/// cannot be read (accept has just read it).
pub(crate) fn accept_lines(root: &Path, files: &[String]) -> Vec<String> {
    let Ok(Some(built)) = harness_core::planner::built_symbols(root) else {
        return Vec::new();
    };
    PERMISSIONS
        .iter()
        .filter_map(|p| {
            let doing: Vec<String> = files
                .iter()
                .filter(|f| {
                    built
                        .needed
                        .get(*f)
                        .is_some_and(|names| names.iter().any(|n| p.covers().contains(&n.as_str())))
                })
                .cloned()
                .collect();
            if doing.is_empty() {
                return None;
            }
            let named = match p {
                Permission::Environment => {
                    let read = allowed::variables_read(root, &doing, &included(root, &doing));
                    format!(": {}", read.words())
                }
                Permission::Signals => String::new(),
            };
            let shown: Vec<String> = doing.iter().map(|f| safe_line(f)).collect();
            Some(format!(
                "its C {}{named} (in {}). A piece that does stays in C until you allow it{}",
                p.does(),
                shown.join(", "),
                match p {
                    Permission::Environment => "",
                    Permission::Signals =>
                        ", and no test the judge runs ever sends a signal: what a piece's Rust \
                         does when one arrives is never compared",
                }
            ))
        })
        .collect()
}

/// The project's own files the files `of` include, directly or not, as the
/// map has them.
fn included(root: &Path, of: &[String]) -> Vec<String> {
    let map: serde_json::Value =
        match std::fs::read(root.join(harness_core::ledger::PROJECT_MAP_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        {
            Some(map) => map,
            None => return Vec::new(),
        };
    let mut includes: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for file in map["files"].as_array().into_iter().flatten() {
        if let Some(path) = file["path"].as_str() {
            let named = file["includes"].as_array().into_iter().flatten();
            includes.insert(path, named.filter_map(|i| i.as_str()).collect());
        }
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut next: Vec<&str> = of.iter().map(String::as_str).collect();
    while let Some(file) = next.pop() {
        for i in includes.get(file).into_iter().flatten() {
            if seen.insert(i) {
                next.push(i);
            }
        }
    }
    seen.into_iter().map(str::to_string).collect()
}

/// The lines `harness plan` prints for the pieces that wait for the
/// person's yes.
pub(crate) fn waiting_lines(
    ctx: &harness_core::TargetContext,
    plan_doc: &Plan,
    facts: &harness_core::Facts,
) -> Vec<String> {
    plan_doc
        .units
        .iter()
        .filter(|unit| !allowed::waiting(facts, unit).is_empty())
        .flat_map(|unit| {
            allowed::status_lines(facts, unit, |c| hint(ctx, c))
                .into_iter()
                .map(|line| format!("{}: {line}", unit.id))
        })
        .collect()
}

/// Every piece whose C needs a permission, one line each.
fn list(
    ctx: &harness_core::TargetContext,
    plan_doc: &Plan,
    facts: &harness_core::Facts,
) -> Result<u8> {
    let mut any = false;
    for unit in &plan_doc.units {
        for line in allowed::status_lines(facts, unit, |c| hint(ctx, c)) {
            any = true;
            out(format!("allow: {}: {line}", unit.id));
        }
    }
    if !any {
        out("allow: no piece needs a permission from you".to_string());
    }
    Ok(0)
}
