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
use harness_core::found_to_vary::Finding;
use harness_core::ledger::Ledger;
use harness_core::test_program::{known_to_vary, Now};
use harness_core::verdict::{
    says_another_run_differs, says_checked_differs, says_only_cut_off, says_rust_only_cut_off,
    says_rust_varies, says_test_varies, VerdictInputs,
};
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

/// What is known against the test program of `unit` in place, of the C and the
/// pieces it is linked with as they are now.
pub(crate) fn known_of_the_test(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
) -> Result<Option<Finding>> {
    let plan = harness_core::Plan::load(&ledger.plan_path())?;
    let lookup = harness_core::deps::Lookup::new(&plan);
    let now = Now::read(ctx, facts, &lookup, unit)?;
    Ok(known_to_vary(ledger, &unit.id, &now)?)
}

/// [`Finding::or_give_longer`] of that; empty where nothing is known.
pub(crate) fn or_give_longer(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
) -> Result<&'static str> {
    let known = known_of_the_test(ctx, ledger, facts, unit)?;
    Ok(known.map_or("", |found| found.or_give_longer()))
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
    now: (&str, &str),
) -> Result<Option<String>> {
    if of == Of::TestProgram {
        // What its own checks found of these files, and its newest measure.
        let plan = harness_core::Plan::load(&ledger.plan_path())?;
        let lookup = harness_core::deps::Lookup::new(&plan);
        let today = Now::read(ctx, facts, &lookup, unit)?;
        if let Some(found) = known_to_vary(ledger, &unit.id, &today)? {
            return Ok(Some(found.words()));
        }
        let measured = DriverValidation::load(&ledger.driver_measure_path(&unit.id)).ok();
        let differs = (measured.filter(|m| today.is_of_these_files(m)))
            .filter(|m| today.switches.compared(&m.inputs.toolchain))
            .and_then(|m| what_a_measure_differs(&m));
        if differs.is_some() {
            return Ok(differs);
        }
    }
    Ok(last_verdict_says(ctx, ledger, unit, of, now))
}

/// The same of the piece's last verdict.
fn last_verdict_says(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &Unit,
    of: Of,
    (unit_source, driver): (&str, &str),
) -> Option<String> {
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
            // Runs only cut off count once the piece's list says they were
            // seen twice; one that cannot be read is said by what judges.
            let holds = !says_only_cut_off(&check.detail)
                || rust_holds(ctx, ledger, unit, inputs).unwrap_or_default();
            says_rust_varies(&check.detail) && now == inputs.rust_crate && holds
        }
        Of::TestProgram => says_test_varies(&check.detail),
    };
    says.then(|| format!("{}: {}", check.name, check.detail))
}

/// Whether the piece's list holds what it knows of the Rust of `unit` in its
/// place against it, judged with `inputs`.
fn rust_holds(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &Unit,
    inputs: &VerdictInputs,
) -> Result<bool> {
    let Some(krate) = unit.oracle_param_str("rust_crate") else {
        return Ok(false);
    };
    let dir = ledger.unit_dir(&unit.id).join(krate);
    let limit = ctx.config.run_limit_secs();
    let known = harness_core::rust_varied::known_of_crate(ledger, &unit.id, &dir, inputs, limit)?;
    Ok(known.is_some())
}

/// `<check>: <detail>` of the failed check of `measure` that says the test
/// program does something else with the memory checker on.
pub(crate) fn what_a_measure_differs(measure: &DriverValidation) -> Option<String> {
    (measure.checks.iter())
        .find(|c| !c.passed && says_checked_differs(&c.detail))
        .map(|c| format!("{}: {}", c.name, c.detail))
}

/// What to do about a finished try that ended red and is checked again: its
/// last reply is not judged on its merits any more, for a check of the same
/// files saw their result vary. `way` asks for something new.
pub(crate) fn held_line(of: Of, way: &str) -> String {
    format!(
        "{}: this reply is not judged again: a check of the same files saw their result vary, \
         which one that passes does not take back while the C, the tools and the pieces beside \
         it are the same. {way}",
        of.command()
    )
}

/// `<detail>` of `<check>: <detail>`.
fn detail_of(words: &str) -> &str {
    words.split_once(": ").map_or(words, |(_, detail)| detail)
}

/// Which note a repair told `words` (`<check>: <detail>`) carries.
fn note_by(words: &str) -> &'static str {
    if says_checked_differs(detail_of(words)) {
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

/// How the test program of `unit` in place is mended, in words that follow a
/// comma: by a repair told what `did` (`varied`, `differed`) when a try of the
/// harness made it, as [`due`] looks for one. A text a person edited is of no
/// try, so the command asks the ordinary question; one a person wrote, the
/// command never replaces.
pub(crate) fn how_to_mend(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    did: &str,
) -> Result<String> {
    if let Some(path) = harness_core::driver::written_by_hand(ledger, unit) {
        return Ok(format!(
            "by hand, as it was written: edit it in {}, since the harness never replaces one a \
             person wrote",
            harness_core::text::safe_line(&path)
        ));
    }
    let (unit_source, driver) = attempts::current_binding(ctx, facts, unit)?;
    let of_a_try = (records(ledger, unit, Of::TestProgram)?.iter())
        .any(|r| r.unit_source == unit_source && made(r, &driver));
    let ask = model_hint(ctx, &format!("gen-driver {} --promote", unit.id));
    Ok(if of_a_try {
        format!("`{ask}` asks for a repair of it, told what {did}")
    } else {
        format!(
            "`{ask}` asks for a new one; no try of the harness made the text in place, so the \
             question says nothing of what {did} in it"
        )
    })
}

/// [`harness_core::found_to_vary::to_mend`] of `unit`, as `migrate` says it
/// after the judge found it: by what is known of the test program now. With
/// a linked piece in Rust that is nothing, since the fault may be that one's.
pub(crate) fn to_mend(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    plan: &harness_core::Plan,
    unit: &Unit,
) -> Result<String> {
    let lookup = harness_core::deps::Lookup::new(plan);
    let now = Now::read(ctx, facts, &lookup, unit)?;
    Ok(match known_to_vary(ledger, &unit.id, &now)? {
        Some(found) => format!(
            "The test program is what must be mended, not the Rust: {}{}",
            how_to_mend(ctx, ledger, facts, unit, "varied")?,
            found.or_give_longer()
        ),
        None => format!(
            "It was linked with Rust of other pieces: `{}` measures it with the C of every piece, \
             and asks no model; if that passes, their Rust is the suspect",
            crate::hint(ctx, &format!("gen-driver {} --measure-again", unit.id))
        ),
    })
}

/// Whether the finished try `r` made the text or the Rust of `digest`.
fn made(r: &AttemptRecord, digest: &str) -> bool {
    r.outcome == "green" && r.candidate_digest == digest && !digest.is_empty()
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
    if let Some(words) = last_check_says(ctx, ledger, facts, unit, Of::TestProgram, now)? {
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
                 checker, so no Rust can match both builds: mend the test program first, {}. The \
                 judge said: {words}{}",
                unit.id,
                how_to_mend(ctx, ledger, facts, unit, "differed")?,
                (crate::gen_driver::switch_offered(ctx, facts, unit))
                    .map_or_else(String::new, |line| format!("\n{line}"))
            );
        }
        bail!(
            "{}'s test program does not give the same result on every run with the C itself, so \
             no Rust can be judged by it: mend the test program first, {}{}. The judge said: {words}",
            unit.id,
            how_to_mend(ctx, ledger, facts, unit, "varied")?,
            or_give_longer(ctx, ledger, facts, unit)?
        );
    }
    Ok(())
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
    // One that waits is answered before anything else is asked, and one whose
    // answer is kept is judged before that.
    let waits = (records.iter().filter(bound))
        .filter(|r| {
            attempts::repair_note_by(r) && r.outcome == "in-progress" && asker.asked_alike(r)
        })
        .min_by_key(|r| {
            let dir = attempts::attempt_dir(ledger, &unit.id, &r.id);
            harness_core::not_judged::NotJudged::of(&dir).is_none() || of == Of::TestProgram
        });
    if let Some(w) = waits {
        let (Some(from), Some(note)) = (&w.seeded_from, &w.steer_note) else {
            return Ok(None);
        };
        return Ok(Some(resumed(unit, of, w, from, note)));
    }
    let made_it = |r: &&AttemptRecord| made(r, &in_place);
    let Some(words) = last_check_says(ctx, ledger, facts, unit, of, (&unit_source, &driver))?
    else {
        // A repair that is in place stands for the piece: the try it
        // repaired, asked again, would only be found to vary once more.
        if retry {
            return Ok(None);
        }
        let repair = (records.iter().filter(bound).filter(made_it))
            .find(|r| attempts::repair_note_by(r) && asker.asked_alike(r));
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

/// Most repairs one command goes on to by itself, each over a finished try
/// that was found to vary. Each is of another try than the one before, so
/// this only stops a chain nobody would have made.
pub(crate) const MOST_REPAIRS: usize = 8;

/// The finished try whose re-verification found that its result varies, or
/// that its test program prints something else with the memory checker on,
/// and the judge's words.
pub(crate) fn of_a_finished_try<T>(
    run: &Result<T, harness_core::Error>,
) -> Option<(String, String)> {
    match run {
        Err(
            harness_core::Error::Varies { attempt, words }
            | harness_core::Error::CheckedDiffers { attempt, words },
        ) => Some((attempt.clone(), words.clone())),
        _ => None,
    }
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
            && asker.asked_alike(r)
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

/// The end of a note that asks for one change of a piece's Rust. Rust accepted
/// before the request had a rule lacks what the rule asks for (the layout line
/// after each `#[repr(C)]` struct, asked for since 2026-12-21), and the reply
/// is held to every rule of its request, so what a rule asks for is part of
/// the change.
const NOTHING_ELSE: &str = "and change nothing else, except what the rules of this request ask \
                            for and these files do not have: they can be older than a rule, and \
                            your reply is held to all of them.";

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
        Of::Rust if says_rust_only_cut_off(detail_of(words)) => format!(
            "The judge accepted these files once. Checked again, twice in a row a run with them \
             did not end in time, where the C's ended. The judge said:\n{plain}\nFind what in \
             these files waits for something that does not come, goes on for ever, or takes far \
             longer than the C, follow the C there, {NOTHING_ELSE}"
        ),
        Of::Rust => format!(
            "The judge accepted these files once. Checked again, run many times with nothing \
             changed, they did not give the same result on every run. The judge said:\n{plain}\n\
             Find what in these files makes the difference, follow the C there, {NOTHING_ELSE}"
        ),
        Of::TestProgram if says_another_run_differs(detail_of(words)) => format!(
            "This test program was accepted once. Run again with nothing changed, linked with \
             the unit's own C, it did not do the same. The judge said:\n{plain}\nTake out, or \
             make the same on every run, everything it prints or leaves in a file that can \
             change from run to run (not only what is shown): an address, memory nobody set, \
             the time, a random name. Keep the rest."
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
/// that varies; `None` for every other verdict, one that is red for something
/// certain beside runs that were only cut off included.
pub(crate) fn next_step(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    verdict: &Verdict,
) -> Result<Option<String>> {
    // Beside what varies for certain: a verdict that passed and is held to runs
    // of the test program that were only cut off, twice in a row, says those.
    let held_to = || {
        let mut failed = verdict.checks.iter().filter(|c| !c.passed);
        failed.find(|c| says_test_varies(&c.detail))
    };
    let Some(check) = verdict.what_varies().or_else(held_to) else {
        return Ok(None);
    };
    if says_rust_only_cut_off(&check.detail) {
        // Another check failed for certain: a red as any other, which no check
        // again will change.
        if !harness_core::rust_varied::only_the_rust_cut_off(verdict) {
            return Ok(None);
        }
        let verify = crate::hint(ctx, &format!("verify {}", unit.id));
        if !rust_holds(ctx, ledger, unit, &verdict.inputs)? {
            return Ok(Some(format!(
                "verify: next: a run with this Rust did not end in time or \
                 could not be started, which a busy machine does too: `{verify}` checks it again, \
                 best when the machine has little else to do; a second time in a row, it counts"
            )));
        }
        return Ok(Some(format!(
            "verify: next: twice in a row a run with this Rust did not end \
             within {} seconds or could not be started. If it only needs longer, raise \
             `timeout_secs` under [oracle] in {}, and `{verify}` checks it again; else `{}` asks \
             for a repair of the Rust, told what varied",
            ctx.config.run_limit_secs(),
            crate::reply_size::config_file(ctx),
            model_hint(ctx, &format!("migrate {}", unit.id))
        )));
    }
    Ok(Some(if says_test_varies(&check.detail) {
        format!(
            "verify: next: the test program is what must be mended, not the Rust: {}{}",
            how_to_mend(ctx, ledger, facts, unit, "varied")?,
            or_give_longer(ctx, ledger, facts, unit)?
        )
    } else {
        format!(
            "verify: next: `{}` asks for a repair of the Rust, told what varied",
            model_hint(ctx, &format!("migrate {}", unit.id))
        )
    }))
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
        // What a piece without threads varies by is no thread's timing.
        let printed = format!(
            "determinism: run 2 {} (lens 9 vs 9)",
            harness_core::verdict::ANOTHER_RUN_PRINTS_OTHERWISE
        );
        assert_eq!(note_by(&printed), attempts::NOTE_BY_VARIES);
        let note = super::note(Of::TestProgram, &printed);
        assert!(
            note.contains("an address") && !note.contains("threads"),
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
            // Accepted Rust can be older than a rule of the request, which
            // its repair is held to all the same.
            assert_eq!(
                note.contains("change nothing else, except what the rules of this request ask for"),
                of == Of::Rust,
                "{note}"
            );
        }
    }
}
