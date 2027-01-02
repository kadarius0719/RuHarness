//! Make it faster (docs/SPEED-BUDGET-DESIGN.md §4): on a piece whose Speed
//! row is surely slower than the C, the chat is asked in a plain sentence;
//! it calls `harness_steer` with `speed: true`, and the cockpit shows the
//! person the exact command — `harness migrate <piece> --steer-speed`, which
//! writes the note to the model from the stored Speed rows itself — and runs
//! it on yes. Whether it is offered, and why it is greyed, comes from
//! harness-core's own rules: the note's refusals
//! ([`harness_core::perf::note::NoteRefusal`]) and the try in use
//! ([`harness_core::attempts::try_in_use`], read into
//! [`crate::model::UnitView::in_use`]).

use super::{os, Act, App, Focus, Pending};
use crate::menu::{item, Action, Item};
use crate::model::{short_id, NoInUse, UnitView};
use harness_core::perf::note::{self, NoteRefusal};

/// The act's label, on a piece's menu and on a failed speed try's.
pub const MAKE_FASTER: &str = "Make it faster — ask in chat";

/// Why a chat act is greyed while the chat is off, and how to turn it on,
/// in the cockpit's own words (fix 18 of the newcomer walk).
pub const CHAT_OFF_WAY: &str =
    "the chat is off — to use it, quit (q) and start the cockpit again without --no-chat";

/// Why it is greyed while the piece's rows are out of date: the way out.
pub const FASTER_MEASURE_FIRST: &str =
    "its speed measurement is out of date — Measure this piece's speed first";

/// Why it is greyed when the piece's Rust was edited by hand: the hand
/// edit's own way.
pub const FASTER_HAND_EDITED: &str = "its Rust was edited by hand — a model changes only a \
                                      model's Rust; open its Rust and choose Hand edit";

/// What a failed speed try reads (row, card, the piece's Next line).
pub const FASTER_FAILED: &str =
    "the faster version did not keep the behaviour — the Rust in use is unchanged";

/// The sentence typed into the chat's input for piece `unit`.
pub fn faster_request(unit: &str) -> String {
    format!("Make {unit} faster.")
}

/// What a piece's Rust and Speed rows allow, before the chat, the lock, a
/// question open and a draft are looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Faster {
    /// Not offered: no Rust in use, or no row that was ever surely slower.
    NotOffered,
    /// Offered, from this try (the one the Rust in use came from).
    Ready {
        /// The try the new one is seeded from.
        from: String,
    },
    /// Offered and greyed, with the true reason and the way out.
    Greyed(String),
}

impl App {
    /// Whether Make it faster is offered on `unit`, from which try, or why
    /// it is greyed: the try behind its Rust first (a hand edit is told so
    /// before being sent to measure, as `--steer-speed` refuses), then its
    /// rows. Offered only on a row surely slower ("probably slower" is not
    /// enough to spend a model call on): current, or out of date and slower
    /// when it was measured.
    pub fn faster(&self, unit: &UnitView) -> Faster {
        let id = unit.unit.id.as_str();
        if unit.cannot_move.is_some() {
            return Faster::NotOffered;
        }
        let Some(in_use) = &unit.in_use else {
            return Faster::NotOffered;
        };
        let program = self.speed.program_now();
        let Some(now) = program.units.iter().find(|u| u.id == id) else {
            return Faster::NotOffered;
        };
        let rows = match note::speed_note(now, None, &|_| None, &[]) {
            Ok(_) => None,
            Err(NoteRefusal::NotSlower) => return Faster::NotOffered,
            Err(NoteRefusal::NotMeasured) => {
                let was_slower = self
                    .speed
                    .unit(id)
                    .is_some_and(|u| u.rows.iter().any(|r| r.words.answer == "slower"));
                if !was_slower {
                    return Faster::NotOffered;
                }
                Some(FASTER_MEASURE_FIRST)
            }
        };
        let from = match self.seed_in_use(unit, in_use) {
            Ok(from) => from,
            Err(why) => return Faster::Greyed(why),
        };
        match rows {
            Some(why) => Faster::Greyed(why.into()),
            None => Faster::Ready { from },
        }
    }

    /// The try a model's new try of `unit` is seeded from — the one its
    /// Rust in use came from — or why there is none to continue, with the
    /// way out (`--steer-speed`'s and `--steer-worth-knowing`'s refusals).
    pub(crate) fn seed_in_use(
        &self,
        unit: &UnitView,
        in_use: &Result<crate::model::InUse, NoInUse>,
    ) -> Result<String, String> {
        if let Some(why) = unit.no_new_rust() {
            return Err(why);
        }
        let id = unit.unit.id.as_str();
        let cmd = harness_core::runtime_view::command_line_for(
            &format!("migrate {id} --no-promote"),
            &self.snapshot.ledger_rel(),
        );
        let from = match in_use {
            Err(NoInUse::HandEdited(_)) => return Err(FASTER_HAND_EDITED.into()),
            Err(NoInUse::NoMatch) => {
                return Err(
                    "its Rust matches no try the harness recorded — record it or restore it \
                     first (see Help)"
                        .into(),
                )
            }
            Err(NoInUse::Unbound {
                id: t,
                source_changed,
            }) => {
                return Err(format!(
                    "the try its Rust came from ({}) was judged against {} — it cannot be \
                     continued; a new try of the piece is needed first: run {cmd}",
                    short_id(t),
                    if *source_changed {
                        "an older version of its C"
                    } else {
                        "an older test program"
                    }
                ))
            }
            Ok(u) => u.found.clone(),
        };
        let files = unit
            .attempt(&from)
            .and_then(|a| a.candidate.as_ref())
            .is_some_and(|c| c.join("src/logic.rs").is_file() && c.join("src/ffi.rs").is_file());
        if !files {
            return Err(format!(
                "the try its Rust came from ({}) cannot be continued: its files are gone — a new \
                 try of the piece is needed first: run {cmd}",
                short_id(&from)
            ));
        }
        Ok(from)
    }

    /// The menu's Make it faster item for piece `u`, when it is offered:
    /// greyed by its own rules, a question open on the piece, the chat not
    /// connected, another command holding the lock, or a draft in the chat.
    pub(crate) fn faster_item(&self, u: usize) -> Option<Item> {
        let unit = self.snapshot.units.get(u)?;
        let id = unit.unit.id.as_str();
        let mut it = item(MAKE_FASTER, Action::MakeFaster, None);
        it.model = true;
        it.greyed = match self.faster(unit) {
            Faster::NotOffered => return None,
            Faster::Greyed(why) => Some(why),
            Faster::Ready { .. } => None,
        }
        .or_else(|| {
            (!unit.waiting.is_empty()).then(|| {
                "a question is open on it — answer it first (open its waiting try), or drop the \
                 waiting try"
                    .to_string()
            })
        })
        .or_else(|| {
            self.config
                .providers
                .is_empty()
                .then(|| crate::model::NO_PROVIDER.to_string())
        })
        .or_else(|| self.faster_chat_off(id))
        .or_else(|| self.chat_unavailable())
        .or_else(|| self.busy())
        .or_else(|| {
            (!self.chat.input.is_empty())
                .then(|| "the chat has a draft — send or clear it first".to_string())
        });
        Some(it)
    }

    /// With the chat off: why, and how to turn it on (fix 18 of the
    /// newcomer walk: no command line on screen).
    pub(crate) fn faster_chat_off(&self, _unit: &str) -> Option<String> {
        (!self.chat_on).then(|| CHAT_OFF_WAY.to_string())
    }

    /// Make it faster's argv: `migrate <unit> --no-promote --provider=<p>
    /// --model=<m> --from=<try in use> --steer-speed` — `attempt`, when the
    /// chat named one, must share the Rust in use. Refused by the piece's own
    /// rules ([`App::faster`]).
    pub(super) fn faster_argv(
        &self,
        unit: &UnitView,
        attempt: Option<&str>,
    ) -> Result<Pending, String> {
        let id = unit.unit.id.as_str();
        let found = match self.faster(unit) {
            Faster::Ready { from } => from,
            Faster::Greyed(why) => return Err(why),
            Faster::NotOffered if unit.in_use.is_none() => {
                return Err(format!(
                    "{id} has no Rust in use — accept a try first, then measure its speed"
                ))
            }
            Faster::NotOffered => {
                return Err(format!(
                    "{id} is not slower than the C on any workload measured now — there is \
                     nothing to make faster"
                ))
            }
        };
        let from = match attempt {
            None => found,
            Some(a) if unit.in_use_tries().contains(&a) => a.to_string(),
            Some(a) => {
                return Err(format!(
                    "{a} is not the try {id}'s Rust in use came from ({}) — leave `from` out, \
                     and the harness finds it",
                    unit.in_use_tries().join(", ")
                ))
            }
        };
        let provider = self
            .config
            .providers
            .first()
            .ok_or(crate::model::NO_PROVIDER)?;
        let rest = vec![
            os("migrate"),
            os(id),
            self.target_arg(),
            os("--no-promote"),
            os(format!("--provider={provider}")),
            os(format!("--model={}", self.migrate_model)),
            os(format!("--from={from}")),
            os("--steer-speed"),
        ];
        Ok(Pending {
            stdin: None,
            accept: None,
            act: Act::MakeFaster,
            argv: self.with_sandbox_flag(self.harness_argv(&rest)?),
            label: format!("Make {id} faster"),
            unit: Some(id.to_string()),
            attempt: Some(from),
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        })
    }

    /// The menu's Make it faster: the sentence typed into the chat's input
    /// (never over a draft), the chat focused — as Make the test program.
    pub(crate) fn chat_faster_item(&mut self) {
        if !self.chat.input.is_empty() {
            self.say("the chat has a draft — send or clear it first");
            self.move_focus(Focus::Chat);
            return;
        }
        let Some(id) = self
            .owning_unit(&self.selection)
            .and_then(|u| self.snapshot.units.get(u))
            .map(|u| u.unit.id.clone())
        else {
            return;
        };
        self.chat.input.insert(&faster_request(&id));
        self.move_focus(Focus::Chat);
    }

    /// Make it faster's dialog: what runs, in the screen's words.
    pub(super) fn faster_dialog(&self, p: &Pending, model: String) -> (String, Vec<String>) {
        let unit = p.unit.as_deref().unwrap_or_default();
        let from = p.attempt.as_deref().map(short_id).unwrap_or_default();
        (
            format!("Make {unit} faster from {from}?"),
            vec![
                model,
                format!(
                    "A new try of {unit} from {from}, changed with a note the harness writes from \
                     the Speed measurement: the measured numbers, nothing else."
                ),
                "The judge runs every check again on it; it is never accepted by itself. Can \
                 take minutes."
                    .into(),
            ],
        )
    }

    /// Make it faster's card (`i` in its dialog): what the model is told,
    /// what guards it, what it costs, what comes after.
    pub(super) fn faster_card(&self) -> Vec<String> {
        vec![
            "What the model is told: the numbers Speed measured for this piece — each workload, \
             how much slower, the instructions and cycles of the C and the Rust, the memory — \
             and nothing else. The harness writes that note; the chat does not word it."
                .into(),
            "What guards it: the judge runs every check again on the new Rust. A try that does \
             not behave the same is never offered to accept, and the Rust in use stays as it is."
                .into(),
            "What it costs: one model call, answered here in chat (more turns only if the judge \
             sends it back)."
                .into(),
            "What comes after: accept the faster try, re-check the pieces that call it, then \
             measure this piece's speed again — the Next line names each in turn."
                .into(),
        ]
    }
}
