//! `harness migrate <piece> --steer-speed` (docs/SPEED-BUDGET-DESIGN.md §4):
//! a steer try over the try the piece's Rust in use came from, with a note
//! the harness writes from the stored Speed measurement — and the check, for
//! every steer try, that a direct model connection's reply can hold the
//! piece's two Rust files.

use crate::{hint, perf};
use anyhow::{bail, Result};
use harness_core::attempts::{self, AttemptRecord, NoTryInUse};
use harness_core::ledger::Ledger;
use harness_core::perf::note::FailedTry;
use harness_core::plan::UnitStatus;
use harness_core::{Facts, TargetContext, Unit};

/// Who asks: a waiting speed try asked the same way is resumed first.
pub(crate) struct Asker<'a> {
    /// The provider profile.
    pub(crate) provider: &'a str,
    /// The model.
    pub(crate) model: &'a str,
    /// The requester label (`chat`), if any.
    pub(crate) requester: Option<&'a str>,
}

/// The seed and the note a speed steer try is posed with.
pub(crate) struct Posed {
    /// The try in use (or the one `--from` named).
    pub(crate) from: String,
    /// The note: written now, or the waiting try's stored one.
    pub(crate) note: String,
    /// What the command says before it runs.
    pub(crate) said: String,
}

/// The try a speed steer is seeded from and its note — or the refusal, with
/// its true reason and the way out. Refused when the piece has no Rust in
/// use; when its Rust in use was edited by hand or no try made it; when the
/// try in use cannot be continued (its files gone, or judged against an
/// older test program or C); when `from` is neither that try nor one
/// sharing its Rust; and, for a new note, when the piece has no current
/// measurement or is not surely slower anywhere. A speed try already
/// waiting, seeded from that try, is resumed with its STORED note: a
/// measurement taken in between does not change the request.
pub(crate) fn seed_and_note(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    from: Option<&str>,
    asker: Asker<'_>,
) -> Result<Posed> {
    let id = &unit.id;
    let crate_digest = attempts::unit_crate_digest(ledger, unit)?;
    let in_use = matches!(unit.status, UnitStatus::Verified | UnitStatus::Merged);
    let Some(crate_digest) = crate_digest.filter(|_| in_use) else {
        bail!(
            "{id} has no Rust in use — accept a try first: {} makes one, and accepting it \
             (Accept in the cockpit, or {}) puts it in use; then measure its speed",
            hint(ctx, &format!("migrate {id}")),
            hint(ctx, &format!("promote {id} <try>"))
        );
    };
    let records = attempts::load_unit_attempts(ledger, id)?;
    let (unit_source, driver) = attempts::current_binding(ctx, facts, unit)?;
    let by_hand = |what: &str| -> String {
        // A try a person can still give a note over: finished, bound to
        // today's inputs, with a candidate.
        let seed = records.iter().find(|r| {
            r.stage.is_none()
                && r.outcome != "in-progress"
                && r.unit_source == unit_source
                && r.driver == driver
                && !r.candidate_digest.is_empty()
        });
        match seed {
            Some(r) => format!(
                "{what}. A note can still be given by hand over one of its tries: {}",
                hint(
                    ctx,
                    &format!("migrate {id} --from {} --steer \"<your note>\"", r.id)
                )
            ),
            None => format!("{what}."),
        }
    };
    let found = match attempts::try_in_use(&records, &unit_source, &driver, &crate_digest) {
        Ok(found) => found,
        Err(NoTryInUse::HandEdited(r)) => bail!(by_hand(&format!(
            "{id}'s Rust in use was edited by hand ({}): the harness writes a speed note only \
             over a model's try",
            r.id
        ))),
        Err(NoTryInUse::NoMatch) => bail!(by_hand(&format!(
            "{id}'s Rust in use matches no try (it was changed outside the harness): the \
             harness writes a speed note only over the try the Rust came from"
        ))),
        Err(NoTryInUse::Unbound {
            id: t,
            source_changed,
        }) => bail!(
            "the try {id}'s Rust in use came from, {t}, cannot be continued: it was judged \
             against {} — make a new try first: {}",
            if source_changed {
                "an older version of the piece's C"
            } else {
                "an older test program"
            },
            hint(ctx, &format!("migrate {id}"))
        ),
    };
    let seed: &AttemptRecord = match from {
        None => found.found,
        Some(f) => match found.sharing.iter().find(|r| r.id == f) {
            Some(r) => r,
            None => bail!(
                "--from {}: not the try {id}'s Rust in use came from ({}) — leave --from out, \
                 and the harness finds it",
                harness_core::text::safe_line(&f.chars().take(64).collect::<String>()),
                found
                    .sharing
                    .iter()
                    .map(|r| r.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        },
    };
    let candidate = attempts::attempt_dir(ledger, id, &seed.id).join("candidate");
    if !candidate.join("src/logic.rs").is_file() || !candidate.join("src/ffi.rs").is_file() {
        bail!(
            "the try {id}'s Rust in use came from, {}, cannot be continued: its files are gone \
             ({} has no src/logic.rs and src/ffi.rs)",
            seed.id,
            shown(&ctx.root, &candidate)
        );
    }
    // A speed try already waiting, seeded from this try: its stored note,
    // the same request — the one asked the same way first.
    let mut waiting: Vec<&AttemptRecord> = records
        .iter()
        .filter(|r| {
            r.outcome == "in-progress"
                && r.seeded_from.as_deref() == Some(seed.id.as_str())
                && attempts::speed_note_by(r)
                && r.steer_note.is_some()
        })
        .collect();
    waiting.sort_by_key(|r| {
        let same = r.provider == asker.provider
            && r.model == asker.model
            && r.requester.as_deref() == asker.requester;
        (!same, r.id.clone())
    });
    if let Some(w) = waiting.first() {
        let note = w.steer_note.clone().unwrap_or_default();
        return Ok(Posed {
            said: format!(
                "migrate: resuming {}, waiting to make {id} faster from {} (its note, written \
                 from the Speed measurement, is kept)",
                w.id, seed.id
            ),
            from: seed.id.clone(),
            note,
        });
    }
    let earlier = failed_speed_tries(ledger, id, &records, &seed.id);
    let note = match perf::speed_note(ctx, id, &earlier)? {
        Ok(note) => note,
        Err(why) => bail!(why),
    };
    Ok(Posed {
        said: format!(
            "migrate: making {id} faster from {} with a note written from the Speed measurement \
             ({} bytes)",
            seed.id,
            note.len()
        ),
        from: seed.id.clone(),
        note,
    })
}

/// The finished speed tries seeded from `seed` that did not come back green,
/// in id order, each with what failed: the first failed check of its stored
/// verdict, else its last turn's result, else its outcome.
fn failed_speed_tries(
    ledger: &Ledger,
    unit: &str,
    records: &[AttemptRecord],
    seed: &str,
) -> Vec<FailedTry> {
    let mut out: Vec<FailedTry> = records
        .iter()
        .filter(|r| {
            r.seeded_from.as_deref() == Some(seed)
                && attempts::speed_note_by(r)
                && r.outcome != "in-progress"
                && r.outcome != "green"
        })
        .map(|r| {
            let verdict = attempts::attempt_dir(ledger, unit, &r.id).join("attempt-verdict.json");
            let check = harness_core::Verdict::load(&verdict).ok().and_then(|v| {
                (!v.green)
                    .then(|| v.checks.into_iter().find(|c| !c.passed).map(|c| c.name))
                    .flatten()
            });
            let failed = match (r.outcome.as_str(), check) {
                ("red", Some(name)) => name,
                ("red", None) => r
                    .turns
                    .last()
                    .map_or_else(|| r.outcome.clone(), |t| t.result.clone()),
                (other, _) => other.to_string(),
            };
            FailedTry {
                id: r.id.clone(),
                failed,
            }
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// `Some("speed")` when a hand-given note over `from` is the very note the
/// harness wrote for a speed try of the same seed (a retry of one in its
/// own run shape): the new record stays marked as the harness's.
pub(crate) fn wrote_it(
    ledger: &Ledger,
    unit: &str,
    from: &str,
    note: &str,
) -> Result<Option<&'static str>> {
    let records = attempts::load_unit_attempts(ledger, unit)?;
    Ok(records
        .iter()
        .any(|r| {
            r.seeded_from.as_deref() == Some(from)
                && r.steer_note.as_deref() == Some(note)
                && attempts::speed_note_by(r)
        })
        .then_some(attempts::NOTE_BY_SPEED))
}

/// Refuse, before any model call, a steer try over `seed` through a direct
/// model connection (any provider but the `external` hand-off and `replay`)
/// whose reply cannot hold the piece's two Rust files: their bytes ÷ 3 is
/// more than `max_tokens`. Through `external` nothing is refused (the
/// chat's or the person's answer is not cut).
pub(crate) fn answer_fits(
    ctx: &TargetContext,
    ledger: &Ledger,
    unit: &str,
    seed: &str,
    provider: &str,
    max_tokens: u32,
    stage: Option<&harness_core::config::MigrateSection>,
) -> Result<()> {
    if provider == attempts::EXTERNAL_KIND || provider == "replay" {
        return Ok(());
    }
    if !harness_core::plan::is_clean_segment(seed) {
        return Ok(()); // refused by the steer's own checks, in its words
    }
    let src = attempts::attempt_dir(ledger, unit, seed).join("candidate/src");
    let size = |name: &str| {
        std::fs::symlink_metadata(src.join(name))
            .ok()
            .filter(|m| m.file_type().is_file())
            .map(|m| m.len())
    };
    let (Some(logic), Some(ffi)) = (size("logic.rs"), size("ffi.rs")) else {
        return Ok(()); // no candidate: the steer's own checks say so
    };
    let bytes = logic + ffi;
    let need = bytes.div_ceil(3);
    if need <= u64::from(max_tokens) {
        return Ok(());
    }
    let config = if ctx.tool.is_some() {
        shown(
            &ctx.root,
            &ctx.ledger.join(harness_core::config::CONFIG_FILE),
        )
    } else {
        harness_core::config::CONFIG_FILE.to_string()
    };
    let key = if stage.and_then(|m| m.max_tokens).is_some() {
        "[llm.migrate]".to_string()
    } else {
        "[llm] (or [llm.migrate], for this stage alone)".to_string()
    };
    let limit = harness_core::config::MAX_TOKENS_LIMIT;
    let way = if need <= limit {
        let set = need.div_ceil(1024) * 1024;
        format!(
            "set max_tokens = {} under {key} in {config}, or answer through the hand-off \
             (--provider external)",
            set.min(limit)
        )
    } else {
        format!(
            "that is past the harness's limit of {limit}: answer through the hand-off \
             (--provider external)"
        )
    };
    bail!(
        "the answer would not fit: a steer reply carries {unit}'s two Rust files whole \
         ({bytes} bytes, about {need} tokens), and max_tokens is {max_tokens} — {way}"
    );
}

fn shown(root: &std::path::Path, path: &std::path::Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}
