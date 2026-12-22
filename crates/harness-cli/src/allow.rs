//! `harness allow [<UNIT> [<WHAT>]]` — the person's yes to what a piece's
//! Rust may do beyond what follows from its C ([`harness_core::allowed`]).
//! Without `--yes` it only shows: which pieces need one, or for one piece
//! what the yes means and what the checks see of it. With `--yes` it is
//! written into the piece's entry of the plan and into this computer's own
//! record, outside the project ([`harness_core::adopt::say_yes`]: a yes that
//! came with a project does not count), and nothing else changes: no map, no
//! scan, no new plan, no other piece.
//!
//! No model and no agent may say this yes: the command is no act of the chat
//! nor of the agent server.

use crate::{hint, lock_ledger, model_hint, out, TargetArg};
use anyhow::{bail, Result};
use harness_core::allowed::{self, Permission, Standing, PERMISSIONS};
use harness_core::ledger::Ledger;
use harness_core::text::safe_line;
use harness_core::{adopt, plan, Facts, Plan, TargetContext, Unit, Verdict};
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
    // A yes that would change nothing is not taken: what is in the way comes
    // before the card, and nothing is recorded.
    let held = (!take_back && !chosen.is_empty())
        .then(|| harness_core::grants::held_whatever_is_allowed(&facts, unit))
        .flatten();
    if let Some(why) = &held {
        if yes {
            bail!("a yes would not help here, so nothing was recorded: {why}");
        }
        out(format!("allow: a yes would not help here: {why}"));
    }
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
            let in_plan = plan::allow(&ledger.plan_path(), &unit_id, p, false)?;
            let here = adopt::say_yes(&ledger.plan_path(), &unit_id, p, false)?;
            out(if in_plan || here {
                let accepted = if allowed::in_rust(unit) {
                    "; its Rust already accepted stays in use, and `harness verify` does not \
                     check it again while it does that and you have not allowed it"
                } else {
                    ""
                };
                format!(
                    "allow: taken back — {unit_id}'s Rust may no longer do what \"{word}\" \
                     allowed{accepted}"
                )
            } else {
                format!("allow: {unit_id} was not allowed that; nothing changed")
            });
            continue;
        }
        for line in allowed::card(&ctx.root, &facts, unit, p) {
            out(format!("allow: {line}"));
        }
        let standing = allowed::standing(unit, p);
        if standing == Standing::SaidElsewhere && !yes {
            out(format!("allow: {}", allowed::SAID_ELSEWHERE_WORDS));
        }
        if held.is_some() {
            out("allow: nothing is recorded".to_string());
        } else if standing == Standing::Said {
            out(format!("allow: you have allowed this for {unit_id}"));
        } else if yes {
            let _lock = lock_ledger(&ledger, &format!("allow {unit_id}"))?;
            // This computer's record first: a yes in the plan alone would
            // look like one that came with the project.
            adopt::say_yes(&ledger.plan_path(), &unit_id, p, true)?;
            plan::allow(&ledger.plan_path(), &unit_id, p, true)?;
            out(format!(
                "allow: recorded — {unit_id} may do this. To take it back: `{}`",
                hint(&ctx, &format!("allow {unit_id} {word} --take-back"))
            ));
            out(format!("allow: {}", next(&ctx, &ledger, unit, p)));
        } else {
            out(format!(
                "allow: nothing is recorded yet: {}. To allow it for {unit_id}: `{}`",
                allowed::PERSONS_YES_WORDS,
                hint(&ctx, &format!("allow {unit_id} {word} --yes"))
            ));
        }
    }
    Ok(0)
}

/// What comes after a yes: the piece's next command.
fn next(ctx: &TargetContext, ledger: &Ledger, unit: &Unit, p: Permission) -> String {
    let id = &unit.id;
    let accepted = allowed::in_rust(unit);
    if unit.holds_main() {
        return match accepted {
            true => format!("next: `{}`", hint(ctx, &format!("verify {id}"))),
            false => format!(
                "next: `{}`, once every other piece is in Rust",
                model_hint(ctx, &format!("migrate {id}"))
            ),
        };
    }
    let checked =
        harness_core::driver::DriverValidation::load(&ledger.driver_validation_path(id)).ok();
    // One that is replaced is said to be: it never is without `--promote`.
    let make = model_hint(
        ctx,
        &match checked {
            Some(_) => format!("gen-driver {id} --promote"),
            None => format!("gen-driver {id}"),
        },
    );
    let made_before = p == Permission::Signals
        && !(checked.as_ref())
            .is_some_and(harness_core::driver::DriverValidation::looked_at_signals);
    let again = if accepted {
        hint(ctx, &format!("verify {id}"))
    } else {
        model_hint(ctx, &format!("migrate {id}"))
    };
    match (&checked, made_before) {
        (Some(_), true) => format!(
            "next: `{make}`: its test program was made before this and looks at none of its \
             signals, so it is out of date. Then `{again}`"
        ),
        (None, _) if !accepted => format!("next: `{make}` makes its test program"),
        (None, true) => format!("next: `{make}` makes its test program, then `{again}`"),
        _ => format!("next: `{again}`"),
    }
}

/// Refuse to judge a piece whose Rust does something that needs the person's
/// yes and has none on this computer, before anything is run: the verdict
/// and the piece's status stay what they are. The judge itself refuses such
/// Rust too (`capabilities`), and that red would take a piece that works out
/// of the program.
pub(crate) fn before_verify(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
) -> Result<()> {
    let id = &unit.id;
    let stays = if allowed::in_rust(unit) {
        ", and its Rust stays in use"
    } else {
        ""
    };
    let crate_dir = (unit.oracle_param_str("rust_crate"))
        .map(|name| ledger.unit_dir(id).join(name))
        .filter(|dir| dir.is_dir());
    let uses = crate_dir
        .map(|dir| harness_core::worth_knowing::needs_a_yes(&dir))
        .unwrap_or_default();
    for (p, names) in allowed::waiting(facts, unit) {
        if !uses.contains(&p) {
            continue;
        }
        let why = match allowed::standing(unit, p) {
            Standing::SaidElsewhere => allowed::SAID_ELSEWHERE_WORDS,
            _ => "you have not allowed it",
        };
        bail!(
            "{id} was not checked{stays}: its Rust {}, as its C does ({}), and {why}. `{}` shows \
             what that means and what the checks see of it",
            p.does(),
            names.join(", "),
            hint(ctx, &format!("allow {id} {}", p.word()))
        );
    }
    let old = harness_core::driver::DriverValidation::load(&ledger.driver_validation_path(id))
        .is_ok_and(|v| !v.looked_at_signals());
    if old && harness_core::grants::CheckedUnder::of(facts, unit).signals {
        bail!(
            "{id} was not checked{stays}: its test program was made before you allowed it to \
             handle signals, and looks at none of them. Make it again first: `{}`",
            model_hint(ctx, &format!("gen-driver {id} --promote"))
        );
    }
    Ok(())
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
        // Those a yes, or something else, stands in the way of: not a piece
        // accepted before anyone was asked, which its status line tells of.
        .filter(|unit| {
            !allowed::waiting(facts, unit).is_empty()
                && harness_core::grants::cannot_move_refusal(facts, unit).is_some()
        })
        .flat_map(|unit| {
            allowed::status_lines(facts, unit, None, |c| hint(ctx, c))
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
    let ledger = Ledger::of(ctx);
    for unit in &plan_doc.units {
        let verdict = Verdict::load(&ledger.verdict_latest_path(&unit.id)).ok();
        for line in allowed::status_lines(facts, unit, verdict.as_ref(), |c| hint(ctx, c)) {
            any = true;
            out(format!("allow: {}: {line}", unit.id));
        }
    }
    if !any {
        out("allow: no piece needs a permission from you".to_string());
    }
    Ok(0)
}
