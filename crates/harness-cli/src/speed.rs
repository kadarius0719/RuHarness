//! `harness migrate <piece> --steer-speed` (docs/SPEED-BUDGET-DESIGN.md §4):
//! a steer try over the try the piece's Rust in use came from, with a note
//! the harness writes from the stored Speed measurement — and the check, for
//! every steer try, that a direct model connection's reply can hold the
//! piece's two Rust files.

use crate::{hint, model_hint, perf, reply_size};
use anyhow::{bail, Result};
use harness_core::attempts::{self, AttemptRecord, NoTryInUse};
use harness_core::ledger::Ledger;
use harness_core::perf::note::FailedTry;
use harness_core::plan::UnitStatus;
use harness_core::{Facts, TargetContext, Unit};

/// Who asks: a waiting speed try asked the same way is resumed first.
#[derive(Clone, Copy)]
pub(crate) struct Asker<'a> {
    /// The provider profile.
    pub(crate) provider: &'a str,
    /// The model.
    pub(crate) model: &'a str,
    /// The requester label (`chat`), if any.
    pub(crate) requester: Option<&'a str>,
}

impl Asker<'_> {
    /// Whether `r` was asked the way this run asks.
    pub(crate) fn asked_alike(&self, r: &AttemptRecord) -> bool {
        r.provider == self.provider
            && r.model == self.model
            && r.requester.as_deref() == self.requester
    }
}

/// The seed and the note a speed steer try is posed with.
pub(crate) struct Posed {
    /// The try in use (or the one `--from` named).
    pub(crate) from: String,
    /// The note: written now, or the waiting try's stored one.
    pub(crate) note: String,
    /// What the command says before it runs.
    pub(crate) said: String,
    /// Which note of the harness's it is ([`attempts::NOTE_BY`]).
    pub(crate) note_by: &'static str,
}

impl Posed {
    /// The steer it is posed with (`varies.rs`).
    pub(crate) fn steer(&self) -> harness_llm::SteerArgs<'_> {
        harness_llm::SteerArgs {
            from: &self.from,
            note: &self.note,
            note_by: Some(self.note_by),
        }
    }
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
    if let Some(kept) = kept(
        ctx,
        ledger,
        facts,
        unit,
        from,
        &asker,
        attempts::NOTE_BY_SPEED,
    )? {
        return Ok(kept);
    }
    let InUse { seed, records } = seed_in_use(
        ctx,
        ledger,
        facts,
        unit,
        from,
        Words {
            then: "; then measure its speed",
            note: "a speed note",
        },
    )?;
    // A speed try already waiting, seeded from this try: its stored note,
    // the same request — the one asked the same way first.
    if let Some(w) = waiting(&records, &seed.id, &asker, attempts::NOTE_BY_SPEED) {
        let note = w.steer_note.clone().unwrap_or_default();
        return Ok(Posed {
            note_by: attempts::NOTE_BY_SPEED,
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
        note_by: attempts::NOTE_BY_SPEED,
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

/// The words a refusal of [`seed_in_use`] changes by the note asked for.
pub(crate) struct Words<'a> {
    /// After "has no Rust in use — accept a try first: …": what comes next
    /// ("; then measure its speed"), or nothing.
    pub(crate) then: &'a str,
    /// The note the harness writes ("a speed note"), in "the harness
    /// writes <it> only over a model's try".
    pub(crate) note: &'a str,
}

/// The try a harness-written steer note is posed over, and the piece's
/// records.
pub(crate) struct InUse {
    /// The try the piece's Rust in use came from (or the one `--from`
    /// named, sharing its Rust), its candidate's two files present.
    pub(crate) seed: AttemptRecord,
    /// Every record of the piece.
    pub(crate) records: Vec<AttemptRecord>,
}

/// The try a harness-written steer note is seeded from — or the refusal,
/// with its true reason and the way out. Refused when the piece has no Rust
/// in use; when its Rust in use was edited by hand or no try made it; when
/// the try in use cannot be continued (its files gone, or judged against an
/// older test program or C); when `from` is neither that try nor one
/// sharing its Rust.
pub(crate) fn seed_in_use(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    from: Option<&str>,
    words: Words<'_>,
) -> Result<InUse> {
    let id = &unit.id;
    let crate_digest = attempts::unit_crate_digest(ledger, unit)?;
    let in_use = matches!(unit.status, UnitStatus::Verified | UnitStatus::Merged);
    let Some(crate_digest) = crate_digest.filter(|_| in_use) else {
        bail!(
            "{id} has no Rust in use — accept a try first: {} makes one, and accepting it \
             (Accept in the cockpit, or {}) puts it in use{}",
            model_hint(ctx, &format!("migrate {id}")),
            hint(ctx, &format!("promote {id} <try>")),
            words.then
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
                model_hint(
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
            "{id}'s Rust in use was edited by hand ({}): the harness writes {} only over a \
             model's try",
            r.id, words.note
        ))),
        Err(NoTryInUse::NoMatch) => bail!(by_hand(&format!(
            "{id}'s Rust in use matches no try (it was changed outside the harness): the \
             harness writes {} only over the try the Rust came from",
            words.note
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
            model_hint(ctx, &format!("migrate {id}"))
        ),
    };
    let seed: AttemptRecord = match from {
        None => found.found.clone(),
        Some(f) => match found.sharing.iter().find(|r| r.id == f) {
            Some(r) => (*r).clone(),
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
    Ok(InUse { seed, records })
}

/// The try of `asker` whose answer is kept ([`harness_core::not_judged`]) and
/// whose note the harness wrote this way (`note_by`): it is judged before
/// another is asked for, whatever Rust is in use by now. `from` narrows it to
/// the try it began from.
pub(crate) fn kept(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    unit: &Unit,
    from: Option<&str>,
    asker: &Asker<'_>,
    note_by: &str,
) -> Result<Option<Posed>> {
    let (unit_source, driver) = attempts::current_binding(ctx, facts, unit)?;
    let found = harness_core::not_judged::kept(ledger, &unit.id)?
        .into_iter()
        .map(|(record, _)| record)
        .filter(|r| attempts::harness_note_by(r) == Some(note_by) && asker.asked_alike(r))
        .filter(|r| r.unit_source == unit_source && r.driver == driver)
        .filter(|r| from.is_none() || r.seeded_from.as_deref() == from)
        .find(|r| harness_core::waiting::kept_pairs(ledger, r).is_some());
    Ok(found.and_then(|r| {
        Some(Posed {
            note_by: attempts::harness_note_by(&r)?,
            said: format!(
                "migrate: going on with {}, made from {} with a note the harness wrote",
                r.id,
                r.seeded_from.as_deref()?
            ),
            from: r.seeded_from?,
            note: r.steer_note?,
        })
    }))
}

/// A steer try already waiting, seeded from `seed`, whose note the harness
/// wrote the same way (`note_by`): the one asked the same way first, then
/// the lowest id. It is resumed with its STORED note.
pub(crate) fn waiting<'r>(
    records: &'r [AttemptRecord],
    seed: &str,
    asker: &Asker<'_>,
    note_by: &str,
) -> Option<&'r AttemptRecord> {
    let mut waiting: Vec<&AttemptRecord> = records
        .iter()
        .filter(|r| {
            r.outcome == "in-progress"
                && r.seeded_from.as_deref() == Some(seed)
                && attempts::harness_note_by(r) == Some(note_by)
                && r.steer_note.is_some()
        })
        .collect();
    waiting.sort_by_key(|r| (!asker.asked_alike(r), r.id.clone()));
    waiting.first().copied()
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

/// The harness's mark (`speed`, `worth-knowing`) when a hand-given note over
/// `from` is the very note the harness wrote for a steer try of the same
/// seed (a retry of one in its own run shape): the new record stays marked
/// as the harness's.
pub(crate) fn wrote_it(
    ledger: &Ledger,
    unit: &str,
    from: &str,
    note: &str,
) -> Result<Option<&'static str>> {
    let records = attempts::load_unit_attempts(ledger, unit)?;
    Ok(records.iter().find_map(|r| {
        (r.seeded_from.as_deref() == Some(from) && r.steer_note.as_deref() == Some(note))
            .then(|| attempts::harness_note_by(r))
            .flatten()
    }))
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
    if !harness_core::config::harness_calls_the_model(provider) {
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
    let need = reply_size::tokens_at_most(bytes);
    if need <= u64::from(max_tokens) {
        return Ok(());
    }
    let reply_size::Setting {
        table: key,
        file: config,
    } = reply_size::setting(ctx, "migrate", stage);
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
