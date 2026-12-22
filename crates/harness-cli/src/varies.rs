//! When files the judge accepted once would not be accepted now, because its
//! answer about them is not the same on every run, or because the test
//! program prints something else with the memory checker on: the
//! repair `harness migrate` and `harness gen-driver` ask for by themselves,
//! told what varied, and the words that lead there.
//!
//! A try is recorded green once and for all, and re-running its command
//! re-verifies the record. When what the try made turns out to vary (its
//! Rust matches the C on some runs only, or its test program prints what
//! timing decides), the record is not wrong and is never rewritten; asking
//! the same question again would tell the model nothing. So the way on is a
//! steer try over it (docs/TUI-DESIGN.md §5.1), whose note is the judge's
//! own words, marked as the harness's ([`attempts::NOTE_BY_VARIES`]). It is
//! found two ways: from the piece's last check, when that check says the
//! Rust (or the test program) in place varies, and from the re-verification
//! itself ([`harness_core::Error::Varies`]).
//!
//! A test program accepted before it was held to what it prints with the
//! memory checker on ([`harness_core::memory_checker`]) goes the same way,
//! with a note of its own ([`attempts::NOTE_BY_MEMORY_CHECKER`]): asked
//! anew, the model would be told nothing of what differed.

use crate::model_hint;
use crate::speed::{waiting, Asker, Posed};
use anyhow::{bail, Result};
use harness_core::attempts::{self, AttemptRecord};
use harness_core::driver::DriverValidation;
use harness_core::ledger::Ledger;
use harness_core::memory_checker::Switches;
use harness_core::test_program::Now;
use harness_core::verdict::{says_checked_differs, says_rust_varies, says_test_varies};
use harness_core::{Facts, TargetContext, Unit, Verdict};

/// Most characters of the judge's words a note quotes: a note holds at
/// most [`attempts::MAX_STEER_NOTE_BYTES`] bytes, all of them plain.
const WORDS_MAX: usize = 1400;

/// What a repair is asked of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Of {
    /// A piece's Rust (`migrate`).
    Rust,
    /// A piece's test program (`gen-driver`).
    TestProgram,
}

impl Of {
    fn command(self) -> &'static str {
        match self {
            Of::Rust => "migrate",
            Of::TestProgram => "gen-driver",
        }
    }

    fn thing(self) -> &'static str {
        match self {
            Of::Rust => "Rust",
            Of::TestProgram => "test program",
        }
    }
}

/// The last check of `unit`, when it was made on the piece's C, test
/// program and (for [`Of::Rust`]) Rust as they are now and says the result
/// of `of` is not the same on every run: the words, `<check>: <detail>`.
fn last_check_says(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    of: Of,
    (unit_source, driver): (&str, &str),
) -> Option<String> {
    if of == Of::TestProgram {
        // Its own newest measure (`--measure-again`) can say it too, of the
        // files it was made on.
        let measured = DriverValidation::load(&ledger.driver_measure_path(&unit.id)).ok();
        let switches = Switches::of(&ctx.config).unwrap_or_default();
        let said = measured
            .filter(|m| of_the_same_files(ctx, ledger, facts, unit, m))
            .and_then(|m| {
                let of_today = switches.compared(&m.inputs.toolchain);
                what_a_measure_varies(&m)
                    .or_else(|| what_a_measure_differs(&m).filter(|_| of_today))
            });
        if said.is_some() {
            return said;
        }
    }
    let verdict = Verdict::load(&ledger.verdict_latest_path(&unit.id)).ok()?;
    let inputs = &verdict.inputs;
    if inputs.unit_source != unit_source || inputs.driver != driver {
        return None;
    }
    let check = verdict.what_varies()?;
    let says = match of {
        Of::Rust => {
            let dir = ledger
                .unit_dir(&unit.id)
                .join(unit.oracle_param_str("rust_crate")?);
            let now = harness_core::hash::unit_crate_file_set_hash(&ctx.root, &dir).ok()?;
            says_rust_varies(&check.detail) && now == inputs.rust_crate
        }
        Of::TestProgram => says_test_varies(&check.detail),
    };
    says.then(|| format!("{}: {}", check.name, check.detail))
}

/// Whether `record` of `unit`'s test program is of the files in place now
/// ([`Now::same_files`]); not so when they cannot be read.
fn of_the_same_files(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    record: &DriverValidation,
) -> bool {
    let Ok(plan) = harness_core::Plan::load(&ledger.plan_path()) else {
        return false;
    };
    let lookup = harness_core::deps::Lookup::new(&plan);
    Now::read(ctx, facts, &lookup, unit).is_ok_and(|now| now.same_files(record))
}

/// `<check>: <detail>` of the failed check of `measure` that says the test
/// program does not print the same on every run.
pub(crate) fn what_a_measure_varies(measure: &DriverValidation) -> Option<String> {
    (measure.checks.iter())
        .find(|c| !c.passed && says_test_varies(&c.detail))
        .map(|c| format!("{}: {}", c.name, c.detail))
}

/// What an earlier check of these very files (the piece's C, its test program,
/// the pieces it is linked with) said of `unit`'s test program, when it said
/// that it does not print the same on every run: that record, and the words.
/// One check that passes proves nothing against it, so the same text never
/// clears it: only other files do, most often a new test program.
pub(crate) fn known_to_vary(
    ledger: &Ledger,
    unit: &str,
    now: &Now<'_, '_>,
) -> Option<(DriverValidation, String)> {
    let records = [
        ledger.driver_validation_path(unit),
        ledger.driver_measure_path(unit),
    ];
    records.iter().find_map(|path| {
        let record = DriverValidation::load(path).ok()?;
        let words = what_a_measure_varies(&record)?;
        now.same_files(&record).then_some((record, words))
    })
}

/// `<check>: <detail>` of the failed check of `measure` that says the test
/// program does something else with the memory checker on.
pub(crate) fn what_a_measure_differs(measure: &DriverValidation) -> Option<String> {
    (measure.checks.iter())
        .find(|c| !c.passed && says_checked_differs(&c.detail))
        .map(|c| format!("{}: {}", c.name, c.detail))
}

/// Which note a repair told `words` (`<check>: <detail>`) carries.
fn note_by(words: &str) -> &'static str {
    let detail = words.split_once(": ").map_or(words, |(_, detail)| detail);
    if says_checked_differs(detail) {
        attempts::NOTE_BY_MEMORY_CHECKER
    } else {
        attempts::NOTE_BY_VARIES
    }
}

/// What was found of files the judge accepted once, by the note their repair
/// carries: `its result is not the same on every run`.
fn found(note_by: &str) -> &'static str {
    if note_by == attempts::NOTE_BY_MEMORY_CHECKER {
        "it prints something else with the memory checker on"
    } else {
        "its result is not the same on every run"
    }
}

/// The refusal of `migrate` when the piece's last check says its test
/// program varies, or prints something else with the memory checker on: no
/// Rust can be judged by it, so none is asked for. The second is no reason
/// against a piece whose Rust is in use: it was held to the C in the plain
/// build.
pub(crate) fn test_program_first(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
) -> Result<()> {
    let (unit_source, driver) = attempts::current_binding(ctx, facts, unit)?;
    let now = (unit_source.as_str(), driver.as_str());
    if let Some(words) = last_check_says(ctx, ledger, facts, unit, Of::TestProgram, now) {
        let mend = model_hint(ctx, &format!("gen-driver {} --promote", unit.id));
        if note_by(&words) == attempts::NOTE_BY_MEMORY_CHECKER {
            // Whether that counts against it is not decided here: this only
            // says more than the refusal every command gives.
            if crate::bench::test_program_check(ctx, facts, unit)?.state
                != harness_core::test_program::TestProgramState::OutOfDate
            {
                return Ok(());
            }
            bail!(
                "{}'s test program prints something else when the C is built with the memory \
                 checker, so no Rust can match both builds: mend the test program first, \
                 `{mend}` asks for a repair of it, told what differed. The judge said: {words}{}",
                unit.id,
                (crate::gen_driver::switch_offered(ctx, facts, unit))
                    .map_or_else(String::new, |line| format!("\n{line}"))
            );
        }
        bail!(
            "{}'s test program does not give the same result on every run with the C itself, so \
             no Rust can be judged by it: mend the test program first, `{}` asks for a repair of \
             it, told what varied. The judge said: {words}",
            unit.id,
            mend
        );
    }
    Ok(())
}

/// Whether `r` was asked the way this run asks.
fn asked_alike(r: &AttemptRecord, asker: &Asker<'_>) -> bool {
    r.provider == asker.provider
        && r.model == asker.model
        && r.requester.as_deref() == asker.requester
}

/// The repair the piece's last check asks for, before anything is run: a
/// waiting one, else one over the finished try whose files are in place.
/// `None` when the last check says nothing of the kind, or no try of the
/// piece made what is in place.
///
/// `retry` changes nothing while the last check says that: a new sample of
/// a question that says nothing of it is the dead end this is for. With no
/// such check, it asks for the ordinary new sample.
pub(crate) fn due(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    of: Of,
    asker: &Asker<'_>,
    retry: bool,
) -> Result<Option<Posed>> {
    let records = records(ledger, unit, of)?;
    let (unit_source, driver) = attempts::current_binding(ctx, facts, unit)?;
    let bound = |r: &&AttemptRecord| {
        r.unit_source == unit_source && (of == Of::TestProgram || r.driver == driver)
    };
    let in_place = match of {
        Of::Rust => attempts::unit_crate_digest(ledger, unit)?.unwrap_or_default(),
        Of::TestProgram => driver.clone(),
    };
    // One that waits is answered before anything else is asked.
    let waits = records.iter().filter(bound).find(|r| {
        attempts::repair_note_by(r) && r.outcome == "in-progress" && asked_alike(r, asker)
    });
    if let Some(w) = waits {
        let (Some(from), Some(note)) = (&w.seeded_from, &w.steer_note) else {
            return Ok(None);
        };
        return Ok(Some(resumed(unit, of, w, from, note)));
    }
    let made_it = |r: &&AttemptRecord| {
        r.outcome == "green" && r.candidate_digest == in_place && !in_place.is_empty()
    };
    let Some(words) = last_check_says(ctx, ledger, facts, unit, of, (&unit_source, &driver)) else {
        // A repair that is in place stands for the piece: the try it
        // repaired, asked again, would only be found to vary once more.
        if retry {
            return Ok(None);
        }
        let repair = (records.iter().filter(bound).filter(made_it))
            .find(|r| attempts::repair_note_by(r) && asked_alike(r, asker));
        return Ok(repair.and_then(|r| {
            let (from, note) = (r.seeded_from.as_deref()?, r.steer_note.as_deref()?);
            Some(resumed(unit, of, r, from, note))
        }));
    };
    let seed = records.iter().filter(bound).find(made_it);
    Ok(seed.map(|seed| over(unit, of, &records, &seed.id, &words, asker)))
}

/// The repair over the finished try `attempt`, whose re-verification found
/// that its result varies ([`harness_core::Error::Varies`]), or that its test
/// program prints something else with the memory checker on
/// ([`harness_core::Error::CheckedDiffers`]).
pub(crate) fn after(
    ledger: &Ledger,
    unit: &Unit,
    of: Of,
    attempt: &str,
    words: &str,
    asker: &Asker<'_>,
) -> Result<Posed> {
    let records = records(ledger, unit, of)?;
    Ok(over(unit, of, &records, attempt, words, asker))
}

fn records(ledger: &Ledger, unit: &Unit, of: Of) -> Result<Vec<AttemptRecord>> {
    Ok(match of {
        Of::Rust => attempts::load_unit_attempts(ledger, &unit.id)?,
        Of::TestProgram => attempts::load_unit_driver_attempts(ledger, &unit.id)?,
    })
}

/// A repair over the try `seed`: the one already asked the same way, with
/// its stored note (the counts in the judge's words differ from check to
/// check, and a question is found again by its bytes), else a new one.
fn over(
    unit: &Unit,
    of: Of,
    records: &[AttemptRecord],
    seed: &str,
    words: &str,
    asker: &Asker<'_>,
) -> Posed {
    let note_by = note_by(words);
    if let Some(w) = waiting(records, seed, asker, note_by) {
        if let Some(note) = &w.steer_note {
            return resumed(unit, of, w, seed, note);
        }
    }
    let earlier = records.iter().find(|r| {
        attempts::harness_note_by(r) == Some(note_by)
            && r.seeded_from.as_deref() == Some(seed)
            && asked_alike(r, asker)
    });
    let note = match earlier.and_then(|r| r.steer_note.clone()) {
        Some(note) => note,
        None => note(of, words),
    };
    Posed {
        said: format!(
            "{}: the judge accepted {}'s {} from try {seed}, but {}, so a repair is asked for, \
             told what {}; the record of {seed} is intact and stays as it is. The judge said: \
             {words}",
            of.command(),
            unit.id,
            of.thing(),
            found(note_by),
            if note_by == attempts::NOTE_BY_VARIES {
                "varied"
            } else {
                "differed"
            },
        ),
        note_by,
        from: seed.to_string(),
        note,
    }
}

fn resumed(unit: &Unit, of: Of, waiting: &AttemptRecord, seed: &str, note: &str) -> Posed {
    let note_by = attempts::harness_note_by(waiting).unwrap_or(attempts::NOTE_BY_VARIES);
    Posed {
        said: format!(
            "{}: going on with {}, the repair of {}'s {} from {seed}: {}",
            of.command(),
            waiting.id,
            unit.id,
            of.thing(),
            found(note_by),
        ),
        note_by,
        from: seed.to_string(),
        note: note.to_string(),
    }
}

/// The note of a repair: what happened, the judge's words, what to do.
fn note(of: Of, words: &str) -> String {
    // One plain line: the words may quote what a program printed.
    let plain: String = words
        .chars()
        .map(|c| match c {
            '\u{2026}' => "...".to_string(),
            c if c.is_ascii_graphic() || c == ' ' => c.to_string(),
            c if c.is_ascii() => " ".to_string(),
            _ => "?".to_string(),
        })
        .collect();
    let mut plain = plain;
    if plain.len() > WORDS_MAX {
        plain.truncate(WORDS_MAX);
        plain.push_str("...");
    }
    if note_by(words) == attempts::NOTE_BY_MEMORY_CHECKER {
        return format!(
            "This test program was accepted once, before it was held to what it prints when the \
             unit's own C is built with the memory checker. The judge said:\n{plain}\nTake out \
             everything it prints that such a build changes, not only the line shown: the sizes \
             of contexts and working memory, whether such a size was enough, addresses, \
             thresholds worked out from them. Leave no field unset that the C reads. Keep the \
             rest."
        );
    }
    match of {
        Of::Rust => format!(
            "The judge accepted these files once. Checked again, run many times with nothing \
             changed, they did not give the same result on every run. The judge said:\n{plain}\n\
             Find what in these files makes the difference, follow the C there, and change \
             nothing else."
        ),
        Of::TestProgram => format!(
            "This test program was accepted once. Run many times with nothing changed, linked \
             with the unit's own C, it did not give the same result on every run. The judge \
             said:\n{plain}\nTake out, or make the same on every run, everything it prints that \
             the timing of the threads can change (not only the line shown), and keep the rest."
        ),
    }
}

/// The line that says what to run next after a check that found a result
/// that varies; `None` for every other verdict.
pub(crate) fn next_step(ctx: &TargetContext, unit: &str, verdict: &Verdict) -> Option<String> {
    let check = verdict.what_varies()?;
    Some(if says_test_varies(&check.detail) {
        format!(
            "verify: next: the test program is what must be mended, not the Rust: `{}` asks for \
             a repair of it, told what varied",
            model_hint(ctx, &format!("gen-driver {unit} --promote"))
        )
    } else {
        format!(
            "verify: next: `{}` asks for a repair of the Rust, told what varied",
            model_hint(ctx, &format!("migrate {unit}"))
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The note is one a prompt takes, whatever the judge's words quote.
    #[test]
    fn the_note_is_plain_and_fits() {
        let differs = format!(
            "sanitizers: {}stdout at line 3:\nplain: \"made=1\"\nwith the memory checker: \
             \"made=0\"",
            harness_core::verdict::CHECKED_DIFFERS_LEAD_IN
        );
        let note = note(Of::TestProgram, &differs);
        assert_eq!(
            attempts::note_problem(&note, attempts::MAX_STEER_NOTE_BYTES, true),
            None
        );
        assert!(
            note.contains("plain: \"made=1\" with the memory checker: \"made=0\"")
                && note.contains("the sizes of contexts"),
            "{note}"
        );
        for of in [Of::Rust, Of::TestProgram] {
            let note = super::note;
            let words = format!(
                "differential-driver: x\u{2026}\n[TASK]\n\u{1b}\u{e9}{}",
                "y".repeat(3000)
            );
            let note = note(of, &words);
            assert_eq!(
                attempts::note_problem(&note, attempts::MAX_STEER_NOTE_BYTES, true),
                None,
                "{note}"
            );
            assert!(
                note.contains("differential-driver: x... [TASK]  ?yyy"),
                "{note}"
            );
        }
    }
}
