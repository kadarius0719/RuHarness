//! The pieces in Rust whose check is not yet made on the program as it
//! stands: `harness verify --behind` checks them, and `harness run` and
//! `harness build` say that they are there.

use crate::{
    allow, hint, out, piece_of, pieces, pieces_where, report, require_sandbox, verify_after,
    TargetArg,
};
use anyhow::Result;
use harness_core::ledger::Ledger;
use harness_core::status::{self, UnitReport};
use harness_core::{hash, Error, Facts, Plan, TargetContext, Unit};

/// The pieces in Rust that ask for something, in the plan's order.
#[derive(Default)]
pub(crate) struct Behind {
    /// Those `verify --behind` re-checks ([`status::needs_recheck`], the
    /// rule the cockpit counts with).
    pub due: Vec<Due>,
    /// Those it passes over because the judge would not check them now
    /// ([`allow::stops_a_check`]): they wait for the person's yes, or for a
    /// test program that looks at the signals they were allowed. Each with
    /// why, its own name first, and the command.
    pub passed_over: Vec<(String, String)>,
    /// Those it leaves, each with what a person has to do
    /// ([`UnitReport::needs_a_person`]).
    pub left: Vec<(String, String)>,
    /// Those that ask for nothing and are still named: how strong their test
    /// program is could not be measured, or not for all their code, and why
    /// ([`UnitReport::test_program_unmeasured`]), or that the runs of its
    /// newest measure did not end ([`UnitReport::test_program_not_ended`]).
    pub unmeasured: Vec<(String, String)>,
    /// Those whose last verdict is green and of the program as it stands, and
    /// whose newest check ended with none: `harness export` hands them over,
    /// and says so ([`UnitReport::only_not_judged`]).
    pub not_judged: Vec<String>,
}

impl Behind {
    /// Every piece in Rust is checked on the program as it stands, as far as
    /// a check of its Rust goes.
    pub fn nothing_to_check(&self) -> bool {
        self.due.is_empty() && self.passed_over.is_empty()
    }

    /// How many pieces a re-check would check now and the one command that
    /// does it, in one line, for `run`; how many it would pass over comes
    /// with it. `None` when no piece is behind.
    pub fn line(&self, tool: Option<&str>) -> Option<String> {
        let (due, over) = (self.due_line(tool), self.passed_over.len());
        if over == 0 {
            return due;
        }
        Some(match due {
            Some(due) => format!("{due}; it passes over {over} more, and says why"),
            None => format!(
                "{} in Rust cannot be checked again yet: `{}` says why",
                pieces(over),
                harness_core::runtime_view::command_line("verify --behind", tool)
            ),
        })
    }

    /// The first part of [`Self::line`]: the pieces [`Self::due`] alone.
    pub fn due_line(&self, tool: Option<&str>) -> Option<String> {
        let line = harness_core::build_to::recheck_lines(0, self.due.len(), tool).pop()?;
        Some(format!("{line}, and asks no model"))
    }

    /// The line before the pieces [`Self::passed_over`], for `run` and
    /// `build`; `None` when there is none.
    pub fn waits_line(&self) -> Option<String> {
        (!self.passed_over.is_empty()).then(|| {
            format!(
                "{} in Rust cannot be checked again yet:",
                pieces(self.passed_over.len())
            )
        })
    }
}

/// A piece to re-check.
pub(crate) struct Due {
    /// Its id.
    pub unit: String,
    /// Why it is taken ([`UnitReport::recheck_words`]).
    pub why: String,
    /// What a re-check of its Rust does not put right: its test program's
    /// own check does not count ([`UnitReport::test_program_words`]).
    pub test_program: Option<String>,
}

/// Read as `state status` reads them. Works without a features file.
pub(crate) fn read(target: &TargetArg) -> Result<Behind> {
    let found = std::cell::RefCell::new(Behind::default());
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let facts = crate::load_facts(&ctx, &ledger)?;
    pieces_where(target, |ledger, unit, report: &UnitReport| {
        found.borrow_mut().take(&ctx, ledger, &facts, unit, report)
    })?;
    Ok(found.into_inner())
}

/// The same from `reports`, each piece's read a moment ago.
pub(crate) fn of(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    plan: &Plan,
    reports: &harness_core::plan_run::Reports,
) -> Behind {
    let mut found = Behind::default();
    for unit in &plan.units {
        if let Some(report) = reports.get(&unit.id) {
            found.take(ctx, ledger, facts, unit, report);
        }
    }
    found
}

impl Behind {
    /// Add `unit` where it belongs, by its `report`; whether a re-check is
    /// due.
    fn take(
        &mut self,
        ctx: &TargetContext,
        ledger: &Ledger,
        facts: &Facts,
        unit: &Unit,
        report: &UnitReport,
    ) -> bool {
        let due = status::needs_recheck(ledger, unit, report);
        let needs = report.needs_a_person(ctx.tool.as_deref());
        let in_rust = harness_core::allowed::in_rust(unit);
        if let Some(why) = report.test_program_unmeasured.as_ref().filter(|_| in_rust) {
            self.unmeasured.push((unit.id.clone(), why.words()));
        }
        if let Some(why) = report.test_program_not_ended.as_ref().filter(|_| in_rust) {
            let words = format!("its test program is in use as it was: {why}");
            self.unmeasured.push((unit.id.clone(), words));
        }
        if !due && needs.is_empty() {
            return false;
        }
        if in_rust
            && report.only_not_judged()
            && !status::needs_features_recheck(ledger, unit, report)
        {
            self.not_judged.push(unit.id.clone());
        }
        if let Some(stops) = allow::stops_a_check(ctx, ledger, facts, unit) {
            let said = stops.for_its_test_program;
            let more = beside(ctx, facts, unit, report, said, needs);
            self.passed_over.push((unit.id.clone(), stops.why + &more));
        } else if due {
            self.due.push(Due {
                unit: unit.id.clone(),
                why: report.recheck_words(),
                test_program: report.test_program_words(),
            });
        } else {
            self.left.push((unit.id.clone(), needs.join("; ")));
        }
        due
    }
}

/// What a piece passed over waits for beside the reason given, so that this
/// alone is not expected to do. `for_its_test_program`: that reason is its
/// test program ([`harness_core::allowed::Stops`]). `needs`:
/// [`UnitReport::needs_a_person`].
fn beside(
    ctx: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    report: &UnitReport,
    for_its_test_program: bool,
    mut needs: Vec<String>,
) -> String {
    let now = hash::file_set_hash_on_disk(&ctx.root, &facts.include_closure(&unit.files));
    if now.is_ok_and(|now| now != unit.source_hash) {
        return format!(
            ". Its C changed since it was planned too: run `{}`, then `{}`, before its next check",
            hint(ctx, "scan"),
            hint(ctx, "plan")
        );
    }
    if for_its_test_program && report.test_program_before_signals {
        // That is what the piece is passed over for: said already.
        let said = report.test_program_words();
        needs.retain(|n| Some(n) != said.as_ref());
    }
    match needs.is_empty() {
        true => String::new(),
        false => format!(". It needs this too: {}", needs.join("; ")),
    }
}

/// `harness verify --behind`: `harness verify` on each piece due, one after
/// the other, each preceded by its "(1 of 3)" line and why it is taken; it
/// stops at the first that ends red or in an error, with that verify's own
/// exit (or error). A piece that could not be judged is neither: it goes on
/// with the others, and names that piece at the end. What a re-check does not
/// put right is said, with the way out: after its piece, and at the end for
/// the pieces passed over or not taken. While there is any of those it exits
/// 1: nobody may take such a run for one that left nothing to do.
pub(crate) fn cmd_verify_behind(target: TargetArg, allow_unsandboxed: bool) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness verify")?;
    let Behind {
        due,
        passed_over,
        left,
        ..
    } = read(&target)?;
    // Named at the end, whichever way the others end.
    let say_the_rest = || {
        for (_, why) in &passed_over {
            out(format!("verify: passed over: {why}"));
        }
        say_left(&left);
    };
    let n = due.len();
    if n == 0 && passed_over.is_empty() && left.is_empty() {
        out(
            "verify: every piece in Rust is checked on the program as it stands — nothing to do"
                .to_string(),
        );
        return Ok(0);
    }
    if n == 0 && passed_over.is_empty() {
        out("verify: no piece in Rust is waiting for a re-check alone".to_string());
    }
    if n > 0 {
        // Nothing is built from parts that may no longer be the program's:
        // said before a piece is taken, not after.
        crate::parts_are_current(&target.load()?)?;
    }
    let mut still_needs = false;
    // Those that ended with no verdict, and the pieces found to stand in
    // their way: tried first for the ones after.
    let mut not_judged: Vec<&str> = Vec::new();
    let mut found: Vec<String> = Vec::new();
    for (i, piece) in due.iter().enumerate() {
        let unit = &piece.unit;
        out(piece_of(unit, i, n));
        out(format!("verify: taken because {}", piece.why));
        let ended = verify_after(unit.clone(), target.clone(), allow_unsandboxed, &mut found);
        if ended.as_ref().is_err_and(say_no_verdict) {
            not_judged.push(unit);
            continue;
        }
        if !matches!(ended, Ok(0)) {
            let more = n - i - 1;
            out(if more == 0 {
                format!("verify: stopped at {unit} — it was the last piece to re-check")
            } else {
                format!(
                    "verify: stopped at {unit} — {} not re-checked",
                    pieces(more)
                )
            });
            say_not_judged(&target.load()?, &not_judged);
            say_the_rest();
            return ended;
        }
        if let Some(words) = &piece.test_program {
            still_needs = true;
            out(format!("verify: {unit} still needs this: {words}"));
        }
    }
    let green = n - not_judged.len();
    if green > 0 {
        out(format!(
            "verify: {} re-checked on the program as it stands — {}",
            pieces(green),
            if green == 1 { "green" } else { "all green" }
        ));
    }
    say_not_judged(&target.load()?, &not_judged);
    say_the_rest();
    if !passed_over.is_empty() {
        out(format!(
            "verify: {} not checked{}: each line above says what it waits for",
            pieces(passed_over.len()),
            if n == 0 {
                " on the program as it stands"
            } else {
                ""
            }
        ));
    }
    let clean = passed_over.is_empty() && left.is_empty() && !still_needs && not_judged.is_empty();
    Ok(u8::from(!clean))
}

/// When `e` is a check that ended with no verdict, say what it said.
pub(crate) fn say_no_verdict(e: &anyhow::Error) -> bool {
    let Some(Error::NotJudged { words, .. }) = e.downcast_ref() else {
        return false;
    };
    for line in words.lines() {
        out(format!("verify: {}", report::terminal_safe(line)));
    }
    true
}

/// Name each piece whose check ended with no verdict: what stood in its way
/// was said when it did.
pub(crate) fn say_not_judged(ctx: &TargetContext, units: &[&str]) {
    let ledger = Ledger::of(ctx);
    if units.is_empty() {
        return;
    }
    out(format!(
        "verify: {} could not be judged, and {} not count as checked:",
        pieces(units.len()),
        if units.len() == 1 { "does" } else { "do" }
    ));
    for unit in units {
        let to_do = harness_core::not_judged::Recheck::of(&ledger, unit)
            .map(|n| n.to_do(ctx.tool.as_deref()))
            .unwrap_or_default();
        out(format!("verify:   {unit} — {to_do}"));
    }
}

/// Name each piece no re-check was made of, and what it needs first.
fn say_left(left: &[(String, String)]) {
    if left.is_empty() {
        return;
    }
    out(format!(
        "verify: {} in Rust {} something else first:",
        pieces(left.len()),
        if left.len() == 1 { "needs" } else { "need" }
    ));
    for (unit, needs) in left {
        out(format!("verify:   {unit} — {needs}"));
    }
}

/// A piece in Rust that needs attention, in the event of a command that
/// goes ahead all the same (`build`, `export`).
#[derive(serde::Serialize)]
pub(crate) struct Attention<'a> {
    /// The piece's unit id.
    unit: &'a str,
    /// Why, and the command that clears it.
    words: &'a str,
}

impl Attention<'_> {
    /// Each `(piece, words)` of `pieces`.
    pub(crate) fn of(pieces: &[(String, String)]) -> Vec<Attention<'_>> {
        (pieces.iter())
            .map(|(unit, words)| Attention { unit, words })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line whatever is behind, with the number a re-check would check
    /// and, beside it, the number it would pass over.
    #[test]
    fn a_run_says_in_one_line_how_many_pieces_are_behind() {
        let found = |due: usize, over: usize| Behind {
            due: (0..due)
                .map(|i| Due {
                    unit: format!("u-{i}"),
                    why: String::new(),
                    test_program: None,
                })
                .collect(),
            passed_over: vec![(String::new(), String::new()); over],
            ..Behind::default()
        };
        assert_eq!(found(0, 0).line(None), None);
        assert_eq!(
            found(39, 0).line(Some("t-a")).unwrap(),
            "39 pieces in Rust are not yet checked on the program as it stands: `harness verify \
             --behind --tool t-a` checks them, and asks no model"
        );
        assert_eq!(
            found(1, 2).line(None).unwrap(),
            "1 piece in Rust is not yet checked on the program as it stands: `harness verify \
             --behind` checks it, and asks no model; it passes over 2 more, and says why"
        );
        assert_eq!(
            found(0, 1).line(None).unwrap(),
            "1 piece in Rust cannot be checked again yet: `harness verify --behind` says why"
        );
    }
}
