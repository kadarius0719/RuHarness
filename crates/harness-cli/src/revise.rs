//! `harness migrate <piece> --steer-worth-knowing`: a steer try over the try
//! the piece's Rust in use came from, with a note the harness writes from
//! what is worth knowing of that Rust (`harness_core::worth_knowing`: memory
//! it never gives back, state kept once per thread) — the compromises the
//! judge cannot see. Found and resumed as `--steer-speed` is (`speed.rs`).

use crate::speed::{self, Asker, InUse, Posed, Words};
use crate::{model_hint, out};
use anyhow::{bail, Result};
use harness_core::attempts::{self, AttemptRecord};
use harness_core::ledger::Ledger;
use harness_core::worth_knowing;
use harness_core::{Facts, TargetContext, Unit};

/// The try a revision is seeded from and its note — or the refusal. Refused
/// as `--steer-speed` is when there is no try to continue
/// ([`speed::seed_in_use`]), and when the piece's Rust in use holds nothing
/// worth knowing. A revision already waiting, seeded from that try, is
/// resumed with its STORED note, whatever the Rust's notes read now.
pub(crate) fn seed_and_note(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    from: Option<&str>,
    asker: Asker<'_>,
) -> Result<Posed> {
    let id = &unit.id;
    if let Some(kept) = speed::kept(
        ctx,
        ledger,
        facts,
        unit,
        from,
        &asker,
        attempts::NOTE_BY_WORTH_KNOWING,
    )? {
        return Ok(kept);
    }
    let InUse { seed, records } = speed::seed_in_use(
        ctx,
        ledger,
        facts,
        unit,
        from,
        Words {
            then: "",
            note: "its note on what is worth knowing",
        },
    )?;
    if let Some(w) = speed::waiting(&records, &seed.id, &asker, attempts::NOTE_BY_WORTH_KNOWING) {
        let note = w.steer_note.clone().unwrap_or_default();
        return Ok(Posed {
            note_by: attempts::NOTE_BY_WORTH_KNOWING,
            said: format!(
                "migrate: resuming {}, waiting to revise {id}'s Rust from {} (its note, written \
                 from what is worth knowing, is kept)",
                w.id, seed.id
            ),
            from: seed.id.clone(),
            note,
        });
    }
    let notes = worth_knowing::notes_of_unit(ledger, unit);
    let memory_grant = worth_knowing::memory_granted(facts, unit);
    let Some(note) = worth_knowing::revision_note(&notes, memory_grant) else {
        bail!("{}", worth_knowing::no_revision(id, &notes, memory_grant));
    };
    Ok(Posed {
        note_by: attempts::NOTE_BY_WORTH_KNOWING,
        said: format!(
            "migrate: revising {id}'s Rust from {} with a note written from what is worth \
             knowing ({} bytes)",
            seed.id,
            note.len()
        ),
        from: seed.id.clone(),
        note,
    })
}

/// After a green revision (a try whose note the harness wrote from what is
/// worth knowing): what it changed, from the notes of the try it revised
/// and its own candidate's — each kind gone or still there, with its
/// places, and the caution when it no longer keeps memory the Rust it
/// revised kept and its candidate holds no memory module (nothing checked
/// how it gives that memory back). After any other green try seeded from
/// another (a person's own `--steer` note, Make it faster), the same words
/// only when that caution is due: such a note can ask for memory to be
/// given back too. Nothing for a try not seeded from another.
/// `memory_grant`: the piece has the memory grant
/// ([`worth_knowing::memory_granted`]), for what the note asked and so
/// what it can cost.
pub(crate) fn say_what_changed(
    ledger: &Ledger,
    unit: &str,
    memory_grant: bool,
    record: &AttemptRecord,
    candidate: &std::path::Path,
) {
    let Some(seed) = record.seeded_from.as_deref() else {
        return;
    };
    let before =
        worth_knowing::notes_in_crate(&attempts::attempt_dir(ledger, unit, seed).join("candidate"));
    let after = worth_knowing::notes_in_crate(candidate);
    let checked = worth_knowing::crate_holds_cmem(candidate);
    if !attempts::worth_knowing_note_by(record)
        && !worth_knowing::needs_caution(&before, &after, checked)
    {
        return;
    }
    if let Some(words) = worth_knowing::revision_words(&before, &after, checked) {
        out(format!("migrate: {words}"));
    }
    // What the tool's own note asked for can cost something the judge does
    // not measure: said once, before the person accepts the try.
    if attempts::worth_knowing_note_by(record) {
        for cost in worth_knowing::costs(&before, memory_grant) {
            out(format!("migrate: {cost}"));
        }
    }
}

/// The command that asks for a revision of `unit`'s Rust in use, spelled
/// for the target as hints are.
pub(crate) fn command(ctx: &TargetContext, unit: &str) -> String {
    model_hint(ctx, &format!("migrate {unit} --steer-worth-knowing"))
}
