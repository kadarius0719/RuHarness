//! Ask for a revision of a piece's Rust from what is worth knowing of it
//! (`harness migrate <piece> --steer-worth-knowing`), mirroring Make it
//! faster ([`super::faster`]): on a piece whose Rust in use holds something
//! the judge cannot see that a revision can be asked for (state kept per
//! thread; memory kept only on a piece with the memory grant, and left as
//! it is elsewhere — [`harness_core::worth_knowing`]), the chat is asked in
//! a plain sentence;
//! it calls `harness_steer` with `worth_knowing: true`, the cockpit shows
//! what runs and runs it on yes. The harness writes the note to the model
//! itself; the Rust in use is unchanged until the new try is accepted.

use super::faster::CHAT_OFF_WAY;
use super::{os, Act, App, Focus, Pending};
use crate::menu::{item, Action, Item};
use crate::model::{short_id, UnitView};

/// The act's label, on a piece's menu.
pub const REVISE: &str = "Ask for a revision of this Rust — ask in chat";

/// Why the item is greyed on a piece whose Rust in use gives memory back
/// itself and holds nothing else worth knowing: nothing to ask a model.
pub const NOTHING_TO_REVISE: &str =
    "this Rust already gives memory back itself: there is nothing to revise";

/// The sentence typed into the chat's input for piece `unit`.
pub fn revise_request(unit: &str) -> String {
    format!("Ask for a revision of {unit}'s Rust, from what is worth knowing of it.")
}

/// What a piece's Rust allows, before the chat, the lock, a question open
/// and a draft are looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Revision {
    /// Not offered: no Rust in use, or nothing worth knowing in it that a
    /// revision can be asked for.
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
    /// Whether a revision is offered on `unit`, from which try, or why it
    /// is greyed: only when its Rust in use holds something worth knowing
    /// that a revision can be asked for (memory alone is not, unless the
    /// piece has the memory grant), and the try that Rust came from can be
    /// continued (the refusals of `--steer-worth-knowing`, as Make it
    /// faster's). A piece whose Rust in use only gives memory back itself
    /// lists it greyed: that is worth knowing, and there is nothing to ask.
    pub fn revision(&self, unit: &UnitView) -> Revision {
        use harness_core::worth_knowing::{can_ask, nothing_to_revise};
        if unit.cannot_move.is_some() {
            return Revision::NotOffered;
        }
        let Some(in_use) = &unit.in_use else {
            return Revision::NotOffered;
        };
        if nothing_to_revise(&unit.worth_knowing, unit.memory_grant) {
            return Revision::Greyed(NOTHING_TO_REVISE.to_string());
        }
        if !can_ask(&unit.worth_knowing, unit.memory_grant) {
            return Revision::NotOffered;
        }
        match self.seed_in_use(unit, in_use) {
            Ok(from) => Revision::Ready { from },
            Err(why) => Revision::Greyed(why),
        }
    }

    /// The menu's revision item for piece `u`, when it is offered: greyed
    /// by its own rules, a question open on the piece, the chat not
    /// connected, another command holding the lock, or a draft in the chat.
    pub(crate) fn revise_item(&self, u: usize) -> Option<Item> {
        let unit = self.snapshot.units.get(u)?;
        let mut it = item(REVISE, Action::Revise, None);
        it.model = true;
        it.greyed = match self.revision(unit) {
            Revision::NotOffered => return None,
            Revision::Greyed(why) => Some(why),
            Revision::Ready { .. } => None,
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
        .or_else(|| (!self.chat_on).then(|| CHAT_OFF_WAY.to_string()))
        .or_else(|| self.chat_unavailable())
        .or_else(|| self.busy())
        .or_else(|| {
            (!self.chat.input.is_empty())
                .then(|| "the chat has a draft — send or clear it first".to_string())
        });
        Some(it)
    }

    /// The revision's argv: `migrate <unit> --no-promote --provider=<p>
    /// --model=<m> --from=<try in use> --steer-worth-knowing` — `attempt`,
    /// when the chat named one, must share the Rust in use.
    pub(super) fn revise_argv(
        &self,
        unit: &UnitView,
        attempt: Option<&str>,
    ) -> Result<Pending, String> {
        let id = unit.unit.id.as_str();
        let found = match self.revision(unit) {
            Revision::Ready { from } => from,
            // The chat's ask is refused as the command line refuses it.
            Revision::Greyed(_)
                if harness_core::worth_knowing::nothing_to_revise(
                    &unit.worth_knowing,
                    unit.memory_grant,
                ) =>
            {
                return Err(harness_core::worth_knowing::no_revision(
                    id,
                    &unit.worth_knowing,
                    unit.memory_grant,
                ))
            }
            Revision::Greyed(why) => return Err(why),
            Revision::NotOffered if unit.in_use.is_none() => {
                return Err(format!("{id} has no Rust in use — accept a try first"))
            }
            Revision::NotOffered => {
                return Err(harness_core::worth_knowing::no_revision(
                    id,
                    &unit.worth_knowing,
                    unit.memory_grant,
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
            os("--steer-worth-knowing"),
        ];
        Ok(Pending {
            stdin: None,
            act: Act::Revise,
            argv: self.with_sandbox_flag(self.harness_argv(&rest)?),
            label: format!("Ask for a revision of {id}'s Rust"),
            unit: Some(id.to_string()),
            attempt: Some(from),
            cleanup: None,
            expect_attempt: None,
            note: None,
            shown_digest: None,
            chat: None,
        })
    }

    /// The menu's revision item: the sentence typed into the chat's input
    /// (never over a draft), the chat focused — as Make it faster.
    pub(crate) fn chat_revise_item(&mut self) {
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
        self.chat.input.insert(&revise_request(&id));
        self.move_focus(Focus::Chat);
    }

    /// The revision's dialog: what is asked (only what a revision can be
    /// asked for; memory left as it is, when it is, is said so), what each
    /// asked kind can cost in a few words, of which model, and that the
    /// Rust in use stays as it is until the new try is accepted.
    pub(super) fn revise_dialog(&self, p: &Pending, model: String) -> (String, Vec<String>) {
        use harness_core::worth_knowing::{short_words, Kind};
        let unit = p.unit.as_deref().unwrap_or_default();
        let from = p.attempt.as_deref().map(short_id).unwrap_or_default();
        let (notes, grant) = self
            .snapshot
            .unit(unit)
            .map(|u| (u.worth_knowing.clone(), u.memory_grant))
            .unwrap_or_default();
        // What it can cost, in a few words (the card says why).
        let cost: String = harness_core::worth_knowing::costs_short(&notes, grant)
            .into_iter()
            .map(|c| format!(" {}", sentence(c)))
            .collect();
        let (asked, left): (Vec<_>, Vec<_>) =
            notes.into_iter().partition(|n| n.kind.can_ask(grant));
        let what = if asked.is_empty() {
            "what is worth knowing".to_string()
        } else {
            short_words(&asked)
        };
        let memory = if left.iter().any(|n| n.kind == Kind::KeptMemory) {
            " The memory it keeps is left as it is."
        } else {
            ""
        };
        (
            format!("Ask for a revision of {unit}'s Rust?"),
            vec![
                model,
                format!(
                    "A new try of {unit} from {from}, asked to change what the judge cannot see: \
                     it {what}.{memory}{cost} The harness writes the note to the model; the \
                     outputs must stay the same."
                ),
                "The Rust in use stays as it is until you accept the new try; the judge runs \
                 every check again on it first."
                    .into(),
            ],
        )
    }

    /// The revision's card (`i` in its dialog) for piece `unit`: what the
    /// model is told (the memory the Rust keeps asked about, or left as it
    /// is, as the piece's memory grant says), what guards it, what it
    /// costs, what comes after.
    pub(super) fn revise_card(&self, unit: Option<&str>) -> Vec<String> {
        let piece = unit.and_then(|id| self.snapshot.unit(id));
        let grant = piece.is_some_and(|u| u.memory_grant);
        let memory = if grant {
            "Memory the Rust keeps is asked about too: memory that crosses to the C side is then \
             taken from C's own allocator and given back to it, through a module the tool \
             writes, and the judge then also runs the test program under a memory checker with \
             the new Rust linked."
        } else {
            "Memory the Rust keeps is not asked about: the model is told to leave it as it is, \
             since under the tool's rules the Rust cannot give memory back the way C does."
        };
        let mut card: Vec<String> = vec![
            format!(
                "What the model is told: each way this piece's Rust differs from the C that the \
                 judge cannot see and a revision can change, with its places in the code, and \
                 to keep every output identical. {memory} The harness writes that note; the chat \
                 does not word it."
            ),
            "What guards it: the judge runs every check again on the new Rust. A try that does \
             not behave the same is never offered to accept, and the Rust in use stays as it is."
                .into(),
        ];
        // What the judge does not measure: said in full here, in a few
        // words in the dialog. For what this piece's Rust is asked about;
        // for every kind when it holds none (the card of a greyed item).
        let mut costs = piece
            .map(|u| harness_core::worth_knowing::costs(&u.worth_knowing, grant))
            .unwrap_or_default();
        if costs.is_empty() {
            costs = harness_core::worth_knowing::every_cost(grant);
        }
        card.extend(costs.into_iter().map(sentence));
        card.extend([
            "What it costs: one model call, answered here in chat (more turns only if the judge \
             sends it back)."
                .into(),
            "What comes after: a green try waits under the piece's row; accept it to use it, then \
             re-check the pieces that call it — the Worth knowing line then says what is left."
                .into(),
        ]);
        card
    }
}

/// `words` as a sentence of its own: its first letter a capital, a full
/// stop at its end ("worth weighing: … slower with it" → "Worth weighing:
/// … slower with it.").
fn sentence(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
