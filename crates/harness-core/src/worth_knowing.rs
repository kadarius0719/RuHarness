//! What a passed check does not say (DECISIONS 2026-12-14, "showing a green
//! verdict's compromises"): the judge compares a piece's C and its Rust from
//! outside — the same exported names, the same output — so a compromise
//! inside the Rust that changes nothing a run can see passes. Some of them
//! the tool can recognise in the source, and says in plain words: memory
//! kept until the program ends where the C gives it back, state kept once
//! per thread where the C keeps one copy, and memory given back by the
//! Rust itself through the harness's module over C's allocator, which the
//! compiler cannot check (noted only on a crate that holds that module).
//! And one thing that is no compromise of the Rust's but a limit of the
//! judge's: what the Rust does when a signal arrives, which no run shows.
//!
//! The notes are derived from the piece's Rust each time they are shown:
//! nothing is stored, a piece with notes is as green as one without, and
//! nothing becomes out of date. [`notes`] is pure (the files' names and
//! texts in, the notes out); [`notes_in_crate`] reads a crate folder's
//! `src/` and calls it.
//!
//! What a revision may be asked for depends on the piece: state kept per
//! thread always; memory kept only on a piece with the memory grant
//! ([`memory_granted`]), whose every new try takes and gives back memory
//! through the harness's module over C's allocator and whose test program
//! the judge also runs under a memory checker. The functions that say it
//! take that as `memory_grant`. Memory given back by the Rust itself is
//! never asked about: it is what such a revision asks for, said so that
//! its trade-off stays visible once accepted.
//!
//! What counts is code: comments (line, block, nested block, doc) and
//! string and character literals (raw, byte and C strings too) are blanked
//! first by [`code_only`], so a comment saying "no `Box::leak` here" is not
//! a finding. No parser: a small exact pass over the characters, then the
//! code's words matched against [`RULES`], one row per thing looked for.

use std::path::Path;

/// The kinds of note: one row of [`KINDS`] each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Memory kept for the life of the program (`Box::leak`, `.leak()`,
    /// `mem::forget`, `ManuallyDrop`).
    KeptMemory,
    /// State kept once per thread (`thread_local!`).
    PerThread,
    /// Memory taken from C's allocator and given back by the piece's own
    /// Rust, through the harness's module (`cmem::finish`,
    /// `release_text`): noted only on a crate that holds that module. Never
    /// revised: the Rust already does what a revision would ask.
    ReleasesMemory,
    /// What happens when a signal arrives, said through the harness's module
    /// (`sys::set_signal`, `sys::raise`): the judge never sends one. Never
    /// revised: there is nothing wrong to mend, only something no test
    /// shows.
    HandlesSignals,
}

/// A kind's words.
struct KindWords {
    /// The kind.
    kind: Kind,
    /// The short form, for one line beside others.
    short: &'static str,
    /// The long form's first sentence, before its places: "Some memory
    /// this Rust takes may never be given back while the program runs".
    lead: &'static str,
    /// The rest of the long form, after the places (and, when no revision
    /// is asked for, before [`Revise::Leave`]'s `long`).
    rest: &'static str,
    /// What the Rust does, for the line that says what a revision changed:
    /// "keeps some memory" ("it still keeps some memory (…)").
    kept: &'static str,
    /// Whether a revision of it is asked for, and its words either way, for
    /// a piece without the memory grant.
    revise: Revise,
    /// The same for a piece with the memory grant ([`memory_granted`]),
    /// when it differs: memory kept is asked about there, since every new
    /// try of such a piece takes and gives back memory through the
    /// harness's module over C's allocator, and the judge runs its test
    /// program under a memory checker. `None`: as `revise`.
    revise_granted: Option<Revise>,
    /// Said after what a revision changed when it no longer does what the
    /// Rust it revised did and nothing checked how it does without
    /// ([`needs_caution`]).
    caution: Option<&'static str>,
    /// Noted only on a crate that holds the harness's memory module (the
    /// files given to [`notes`] hold a top-level `cmem.rs`): its signs are
    /// calls into that module, which mean nothing without it.
    module_only: bool,
    /// Whether [`CLOSING`] is said after its long form: not when its own
    /// last sentence says what the judge did.
    closing: bool,
}

/// What the tool does about a kind when a revision is asked for.
enum Revise {
    /// Asked for: the revision note says it.
    Ask {
        /// The note's paragraph, before its places: "This Rust keeps state
        /// once per thread".
        lead: &'static str,
        /// The note's paragraph, after its places: what the C does and
        /// what to revise.
        rest: &'static str,
        /// The thing, for the hint line when not every note is asked for:
        /// "state kept per thread" ("To ask a model to revise the state
        /// kept per thread: …").
        thing: &'static str,
        /// What the revision can cost, said before it is asked for and
        /// after it is made ([`costs`]): the first revision of state kept
        /// per thread that was run with several threads (cJSON,
        /// 2026-12-15) was correct and twenty times slower than the C
        /// there.
        cost: &'static str,
        /// The same in a few words, for the dialog that asks
        /// ([`costs_short`]).
        cost_short: &'static str,
    },
    /// Never asked for: a memory revision tried on cJSON before the memory
    /// grant passed the judge and broke when the C side freed a string
    /// itself.
    Leave {
        /// The note's paragraph when a kind that is asked for stands
        /// beside it: leave this alone.
        paragraph: &'static str,
        /// Why nothing is asked for, for the refusal: "under its rules the
        /// Rust cannot give memory back the way C does".
        why: &'static str,
        /// The long form's last sentence, after the kind's `rest`: that the
        /// tool offers no revision of it.
        long: &'static str,
    },
    /// Never asked for, and nothing to leave alone: the Rust already does
    /// what a revision would ask (it gives memory back itself). No
    /// paragraph in the revision note, no cost, no caution.
    Already {
        /// What the Rust does already, for the refusal: "gives memory back
        /// itself already".
        done: &'static str,
    },
}

/// What the judge did compare of the signals a piece's Rust handles: the
/// note of them ([`Kind::HandlesSignals`]) says what it did not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum SignalsSeen {
    /// Its test program compared which it sets and what its handlers do
    /// when called; what happens in the middle of its work, nothing did.
    #[default]
    ByItsTestProgram,
    /// The same, but not in the run under the memory checker: the C handles
    /// signals differently when it is built with the checker.
    NotUnderTheChecker,
    /// Nothing did: the piece holds `main` and has no test program.
    NothingOfMain,
    /// Nothing did: the check its Rust was accepted on looked at none.
    Nothing,
}

impl SignalsSeen {
    /// What the check recorded in `verdict` saw of `unit`'s signals. Without
    /// a verdict (a piece judged a moment ago hands its own), what its next
    /// check will see.
    pub fn of(unit: &crate::Unit, verdict: Option<&crate::Verdict>) -> SignalsSeen {
        if unit.holds_main() {
            return SignalsSeen::NothingOfMain;
        }
        match verdict {
            Some(v) if !crate::allowed::signals_were_compared(Some(v)) => SignalsSeen::Nothing,
            Some(v)
                if v.checks
                    .iter()
                    .any(|c| c.detail.contains(NOT_COMPARED_UNDER_THE_CHECKER)) =>
            {
                SignalsSeen::NotUnderTheChecker
            }
            _ => SignalsSeen::ByItsTestProgram,
        }
    }

    /// The note's words after its places.
    fn rest(self) -> String {
        match self {
            SignalsSeen::ByItsTestProgram => SIGNALS_REST.to_string(),
            SignalsSeen::NotUnderTheChecker => format!(
                "{SIGNALS_REST} And in the check under the memory checker what it does with \
                 signals was run but not compared: the C handles them differently when it is \
                 built with the checker."
            ),
            SignalsSeen::NothingOfMain => "No test sends a signal, and this piece holds the \
                 program's main, which is judged by running the whole program: nothing of its \
                 signals was compared with the C, neither which ones it sets nor what its \
                 handlers do. Read them, or try them, before you rely on them."
                .to_string(),
            SignalsSeen::Nothing => "No test sends a signal, and nothing of the signals this Rust \
                 handles was compared with the C. Read its handlers, or try them, before you \
                 rely on them."
                .to_string(),
        }
    }
}

/// What the check of the Rust under the memory checker (`harness_oracle`'s
/// `sanitizers-rust`) says after its own words when it passed without
/// comparing what the piece does with signals. Read back by
/// [`SignalsSeen::of`].
pub const NOT_COMPARED_UNDER_THE_CHECKER: &str =
    "the C handles signals differently when built with the memory checker, so what the Rust does \
     with them was not compared in this check; it ran there all the same, and no memory fault was \
     reported";

/// What no check sees of a signal, as the notes say it.
const SIGNALS_REST: &str =
    "No test sends a signal, so what this Rust does when one arrives in the middle of its work, as \
     when a person presses Ctrl-C, was never compared with the C. Read its handler, or try it, \
     before you rely on it.";

/// Every kind's words, in the order notes are given.
const KINDS: &[KindWords] = &[
    KindWords {
        kind: Kind::KeptMemory,
        short: "keeps some memory until the program ends",
        lead: "Some memory this Rust takes may never be given back while the program runs",
        rest: "C code usually gives memory back with `free`. A program that runs and ends will \
               not notice; one that runs for hours can grow.",
        kept: "keeps some memory",
        revise: Revise::Leave {
            paragraph: "Leave the way this Rust takes, keeps and releases memory exactly as it \
                        is: do not start releasing memory it keeps now.",
            why: "under its rules the Rust cannot give memory back the way C does",
            long: "The tool offers no revision for this yet: under its rules the Rust cannot \
                   give memory back the way C does.",
        },
        revise_granted: Some(Revise::Ask {
            lead: "This Rust keeps memory it takes",
            rest: "The C gives its memory back with `free`, and the C side of the program may \
                   release what this piece hands out, or hand it blocks to release. Revise it so \
                   that memory which crosses the C interface is taken from C's allocator and \
                   given back to it through crate::cmem, as the [MEMORY] section says, and \
                   nothing the C frees is kept.",
            thing: "memory this Rust keeps",
            cost: "worth weighing: the compiler cannot check that each release is right; the \
                   judge runs the test program under a memory checker with the new Rust linked, \
                   which sees what that program does and no more",
            cost_short: "the compiler cannot check each release; a memory checker run does, as \
                         far as the test program reaches",
        }),
        caution: Some(
            "Careful: the judge does not check what happens when the program's C side frees \
             memory this Rust handed it, and a revision that gives memory back has broken \
             exactly there.",
        ),
        module_only: false,
        closing: true,
    },
    KindWords {
        kind: Kind::PerThread,
        short: "keeps some state per thread",
        lead: "Some state in this Rust is kept once per thread",
        rest: "C keeps one copy for the whole program. With one thread there is no difference; \
               with several, each thread sees its own.",
        kept: "keeps state per thread",
        revise: Revise::Ask {
            lead: "This Rust keeps state once per thread",
            rest: "The C keeps one copy for the whole program. Revise it so that this state is \
                   one copy shared by every thread.",
            thing: "state kept per thread",
            cost: "worth weighing: one copy shared by every thread sits behind a lock, so a \
                   program that works on several threads at once can run slower with it",
            cost_short: "with several threads at work at once, the revision can run slower",
        },
        revise_granted: None,
        caution: None,
        module_only: false,
        closing: true,
    },
    KindWords {
        kind: Kind::ReleasesMemory,
        short: "gives memory back itself, which the compiler cannot check",
        lead: "This Rust takes memory from C's allocator and gives it back itself",
        rest: "The compiler cannot check that each release is right. The judge ran the test \
               program under a memory checker with this Rust linked, which sees what that \
               program does and no more.",
        kept: "gives memory back itself",
        revise: Revise::Already {
            done: "gives memory back itself already",
        },
        revise_granted: None,
        caution: None,
        module_only: true,
        closing: false,
    },
    KindWords {
        kind: Kind::HandlesSignals,
        short: "handles signals, which no test sends it",
        lead: "This Rust says what happens when a signal arrives, or raises one",
        rest: SIGNALS_REST,
        kept: "handles signals",
        revise: Revise::Already {
            done: "handles signals, which no test sends it",
        },
        revise_granted: None,
        caution: None,
        module_only: false,
        closing: false,
    },
];

/// Whether piece `unit` has the memory grant as the revision rules read it:
/// its C calls C's allocator ([`crate::grants::memory_grant`]) and it is not
/// the piece holding `main`, which never has the grant. Every new try of
/// such a piece holds the harness's memory module, so the memory its Rust
/// keeps can be asked about.
pub fn memory_granted(facts: &crate::Facts, unit: &crate::Unit) -> bool {
    !unit.holds_main() && crate::grants::memory_grant(facts, unit)
}

/// Whether the crate at `dir` holds the harness's memory module
/// ([`crate::verdict::CMEM_PATH`], a regular file): the judge then ran its
/// test program under a memory checker with that Rust linked, so how it
/// gives memory back was checked as far as that program reaches.
pub fn crate_holds_cmem(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(crate::verdict::CMEM_PATH)).is_ok_and(|m| m.is_file())
}

/// The sentence that closes the long forms wherever they appear.
pub const CLOSING: &str =
    "The judge compares the C and the Rust from outside, so it cannot see this.";

/// Most places a long form names before "and N more".
pub const SHOWN_PLACES: usize = 3;

/// How a matched place is named.
#[derive(Debug, Clone, Copy)]
enum Label {
    /// Always these words.
    Fixed(&'static str),
    /// The path's last name before the match, then these words
    /// (`Box::leak`, `Vec::leak`); the words alone without one.
    AfterName(&'static str),
}

/// One thing looked for: a kind, the code's words in a row, and how a
/// place is named.
struct Rule {
    /// The kind it is a sign of.
    kind: Kind,
    /// The words of code, in a row (`::` is one word).
    words: &'static [&'static str],
    /// How a place is named.
    label: Label,
}

/// What is looked for. One more sign is one more row.
const RULES: &[Rule] = &[
    // `Box::leak(b)`, `Vec::leak(v)`, `String::leak(s)`, `.map(Box::leak)`.
    Rule {
        kind: Kind::KeptMemory,
        words: &["::", "leak"],
        label: Label::AfterName("::leak"),
    },
    // `v.leak()` on a `Vec`, a `String` or a `Box`.
    Rule {
        kind: Kind::KeptMemory,
        words: &[".", "leak", "("],
        label: Label::Fixed(".leak()"),
    },
    // `mem::forget`, `std::mem::forget`, `core::mem::forget`.
    Rule {
        kind: Kind::KeptMemory,
        words: &["mem", "::", "forget"],
        label: Label::Fixed("mem::forget"),
    },
    Rule {
        kind: Kind::KeptMemory,
        words: &["ManuallyDrop"],
        label: Label::Fixed("ManuallyDrop"),
    },
    Rule {
        kind: Kind::PerThread,
        words: &["thread_local", "!"],
        label: Label::Fixed("thread_local!"),
    },
    // `cmem::finish(logic::f(…))` in a wrapper of `ffi.rs`: gives back the
    // blocks the call listed.
    Rule {
        kind: Kind::ReleasesMemory,
        words: &["cmem", "::", "finish", "("],
        label: Label::Fixed("cmem::finish"),
    },
    // `cmem::release_text(&field, …)`, the one release `logic.rs` may do
    // itself (or `release_text(…)` once imported); a `use` of it is not a
    // release.
    Rule {
        kind: Kind::ReleasesMemory,
        words: &["release_text", "("],
        label: Label::Fixed("release_text"),
    },
    // `sys::set_signal(2, …)`, or `set_signal(…)` once imported.
    Rule {
        kind: Kind::HandlesSignals,
        words: &["set_signal", "("],
        label: Label::Fixed("set_signal"),
    },
    Rule {
        kind: Kind::HandlesSignals,
        words: &["sys", "::", "raise", "("],
        label: Label::Fixed("raise"),
    },
];

/// Where a sign was found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The file, as given to [`notes`] (`logic.rs`).
    pub file: String,
    /// Its line, from 1.
    pub line: usize,
    /// What was found there, as code (`Box::leak`).
    pub what: String,
}

/// One note: a kind and every place it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The kind.
    pub kind: Kind,
    /// The places, by file then line.
    pub places: Vec<Place>,
    /// For [`Kind::HandlesSignals`], what the judge compared of it
    /// ([`with_signals_seen`]); the default for every other kind.
    pub signals: SignalsSeen,
}

/// `notes`, the one about signals saying what the judge saw of them.
pub fn with_signals_seen(mut notes: Vec<Note>, seen: SignalsSeen) -> Vec<Note> {
    for note in &mut notes {
        if note.kind == Kind::HandlesSignals {
            note.signals = seen;
        }
    }
    notes
}

impl Kind {
    /// The kind's words.
    fn words(self) -> &'static KindWords {
        KINDS
            .iter()
            .find(|k| k.kind == self)
            // Every kind has its row: the unit test holds it.
            .unwrap_or(&KINDS[0])
    }

    /// The short form: "keeps some memory until the program ends".
    pub fn short(self) -> &'static str {
        self.words().short
    }

    /// What the tool does about it on a piece with the memory grant
    /// (`memory_grant`, [`memory_granted`]) or without.
    fn revise(self, memory_grant: bool) -> &'static Revise {
        let words = self.words();
        match &words.revise_granted {
            Some(granted) if memory_grant => granted,
            _ => &words.revise,
        }
    }

    /// Whether [`CLOSING`] applies to it: the judge cannot see it from
    /// outside. Not memory given back by the Rust itself, whose long form
    /// says what the judge did.
    pub fn closes(self) -> bool {
        self.words().closing
    }

    /// Whether a revision of it can be asked for, on a piece with the
    /// memory grant (`memory_grant`, [`memory_granted`]) or without: state
    /// kept per thread always; memory kept only with the grant (without
    /// it, under the tool's rules the Rust cannot give memory back the way
    /// C does, and a revision that tried passed the judge and broke).
    pub fn can_ask(self, memory_grant: bool) -> bool {
        matches!(self.revise(memory_grant), Revise::Ask { .. })
    }
}

/// What a revision of `notes` can cost, one sentence for each kind a
/// revision is asked for on a piece with the memory grant (`memory_grant`)
/// or without, in the notes' order ("worth weighing: one copy shared by
/// every thread sits behind a lock, so …"): said in the cockpit's dialog
/// before the revision is asked for, and by `harness migrate` after a
/// revision written from these notes passed. Empty when none has a cost to
/// say.
pub fn costs(notes: &[Note], memory_grant: bool) -> Vec<&'static str> {
    notes
        .iter()
        .filter_map(|n| match n.kind.revise(memory_grant) {
            Revise::Ask { cost, .. } => Some(*cost),
            Revise::Leave { .. } | Revise::Already { .. } => None,
        })
        .collect()
}

/// [`costs`] in a few words each, for one line of a dialog ("with several
/// threads at work at once, the revision can run slower").
pub fn costs_short(notes: &[Note], memory_grant: bool) -> Vec<&'static str> {
    notes
        .iter()
        .filter_map(|n| match n.kind.revise(memory_grant) {
            Revise::Ask { cost_short, .. } => Some(*cost_short),
            Revise::Leave { .. } | Revise::Already { .. } => None,
        })
        .collect()
}

/// The cost of every kind a revision can be asked for on a piece with the
/// memory grant (`memory_grant`) or without, whatever the piece holds: for
/// a card that explains the revision in general.
pub fn every_cost(memory_grant: bool) -> Vec<&'static str> {
    KINDS
        .iter()
        .filter_map(|k| match k.kind.revise(memory_grant) {
            Revise::Ask { cost, .. } => Some(*cost),
            Revise::Leave { .. } | Revise::Already { .. } => None,
        })
        .collect()
}

/// Whether there are notes and every one is of a kind whose Rust already
/// does what a revision would ask (it gives memory back itself), on a
/// piece with the memory grant (`memory_grant`) or without: there is
/// nothing to revise, and [`no_revision`] says so.
pub fn nothing_to_revise(notes: &[Note], memory_grant: bool) -> bool {
    !notes.is_empty()
        && notes
            .iter()
            .all(|n| matches!(n.kind.revise(memory_grant), Revise::Already { .. }))
}

/// Whether [`CLOSING`] is said among the long forms of `notes`: when one
/// of them is of a kind the judge cannot see from outside ([`Kind::closes`]).
pub fn says_closing(notes: &[Note]) -> bool {
    notes.iter().any(|n| n.kind.closes())
}

/// Whether any of `notes` is of a kind a revision can be asked for on a
/// piece with the memory grant (`memory_grant`) or without
/// ([`Kind::can_ask`]): [`revision_note`] is `Some` exactly then.
pub fn can_ask(notes: &[Note], memory_grant: bool) -> bool {
    notes.iter().any(|n| n.kind.can_ask(memory_grant))
}

impl Note {
    /// The short form, for one line.
    pub fn short(&self) -> &'static str {
        self.kind.short()
    }

    /// The long form, its places named: "Some memory this Rust takes may
    /// never be given back while the program runs (`Box::leak` at
    /// logic.rs:120). C code usually …". On a piece where no revision of
    /// its kind is asked for (memory kept, without the memory grant,
    /// `memory_grant` false), it ends saying the tool offers none.
    pub fn long(&self, memory_grant: bool) -> String {
        let words = self.kind.words();
        let rest = match self.kind {
            Kind::HandlesSignals => self.signals.rest(),
            _ => words.rest.to_string(),
        };
        let mut long = format!("{} ({}). {rest}", words.lead, places_words(&self.places));
        if let Revise::Leave { long: none, .. } = self.kind.revise(memory_grant) {
            long.push(' ');
            long.push_str(none);
        }
        long
    }
}

/// The places in words: at most [`SHOWN_PLACES`], then "and N more"
/// (`` `Box::leak` at logic.rs:266 and `mem::forget` at logic.rs:460 ``).
pub fn places_words(places: &[Place]) -> String {
    let shown: Vec<String> = places
        .iter()
        .take(SHOWN_PLACES)
        .map(|p| format!("`{}` at {}:{}", p.what, p.file, p.line))
        .collect();
    let more = places.len().saturating_sub(SHOWN_PLACES);
    if more > 0 {
        return format!("{} and {more} more", shown.join(", "));
    }
    and_words(&shown.iter().map(String::as_str).collect::<Vec<_>>())
}

/// The short forms joined, for one line: "keeps some memory until the
/// program ends; keeps some state per thread". Empty without notes.
pub fn short_words(notes: &[Note]) -> String {
    notes.iter().map(Note::short).collect::<Vec<_>>().join("; ")
}

/// The long forms ([`Note::long`], on a piece with the memory grant,
/// `memory_grant`, or without), one per note: those [`CLOSING`] applies to
/// ([`Kind::closes`]), then [`CLOSING`] when there is one, then the others
/// (memory given back by the Rust itself), so that the closing sentence
/// stands right after what it says of; empty without notes.
pub fn long_lines(notes: &[Note], memory_grant: bool) -> Vec<String> {
    let (closed, rest): (Vec<&Note>, Vec<&Note>) = notes.iter().partition(|n| n.kind.closes());
    let mut lines: Vec<String> = closed.iter().map(|n| n.long(memory_grant)).collect();
    if !closed.is_empty() {
        lines.push(CLOSING.to_string());
    }
    lines.extend(rest.iter().map(|n| n.long(memory_grant)));
    lines
}

/// The revision note's first paragraph.
pub const REVISION_OPENING: &str = "The judge passed this Rust, but it differs from the C in \
                                    ways the judge cannot see, since it compares the two from \
                                    outside.";

/// The revision note's last paragraph, always there.
pub const REVISION_CLOSING: &str = "Keep every output identical. Keep to every rule of the \
                                    original request. If a rule makes part of this impossible, \
                                    do as much as the rules allow and say which rule stopped \
                                    which part in a comment at the top of src/logic.rs.";

/// The note `harness migrate <piece> --steer-worth-knowing` gives a model
/// over the try the piece's Rust in use came from: [`REVISION_OPENING`],
/// one paragraph per note a revision can be asked for on a piece with the
/// memory grant (`memory_grant`, [`memory_granted`]) or without
/// ([`Kind::can_ask`]: what the Rust does, its places, what the C does and
/// what to revise — memory kept, with the grant, through the harness's
/// module the request's `[MEMORY]` section describes), one paragraph per
/// other note telling the model to leave that alone, then
/// [`REVISION_CLOSING`]; paragraphs apart by a blank line. `None` without a
/// note a revision can be asked for. Always a steer note
/// ([`crate::attempts::MAX_STEER_NOTE_BYTES`], accepted by
/// [`crate::attempts::note_problem`]): each file name is shown safe and cut
/// to 48 characters, and should the note still not pass, the places are
/// left out.
pub fn revision_note(notes: &[Note], memory_grant: bool) -> Option<String> {
    use crate::attempts::{note_problem, MAX_STEER_NOTE_BYTES};
    if !can_ask(notes, memory_grant) {
        return None;
    }
    let cut = |s: &str| crate::text::safe_line(&s.chars().take(48).collect::<String>());
    let write = |with_places: bool| {
        let mut parts = vec![REVISION_OPENING.to_string()];
        let mut leave = Vec::new();
        for note in notes {
            let (lead, rest) = match *note.kind.revise(memory_grant) {
                Revise::Ask { lead, rest, .. } => (lead, rest),
                Revise::Leave { paragraph, .. } => {
                    leave.push(paragraph.to_string());
                    continue;
                }
                // Nothing to ask and nothing to leave alone.
                Revise::Already { .. } => continue,
            };
            parts.push(if with_places {
                let places: Vec<Place> = note
                    .places
                    .iter()
                    .map(|p| Place {
                        file: cut(&p.file),
                        line: p.line,
                        what: cut(&p.what),
                    })
                    .collect();
                format!("{lead} ({}). {rest}", places_words(&places))
            } else {
                format!("{lead}. {rest}")
            });
        }
        parts.extend(leave);
        parts.push(REVISION_CLOSING.to_string());
        parts.join("\n\n")
    };
    let note = write(true);
    if note_problem(&note, MAX_STEER_NOTE_BYTES, true).is_none() {
        return Some(note);
    }
    Some(write(false))
}

/// Why piece `unit`'s Rust, with these `notes`, has no revision to ask for
/// on a piece with the memory grant (`memory_grant`) or without
/// ([`revision_note`] is `None`): nothing worth knowing in it, only what
/// the tool asks for no revision of, said with why, or only what the Rust
/// already does ([`nothing_to_revise`]). The refusal of
/// `harness migrate <piece> --steer-worth-knowing` and of the cockpit's
/// chat alike.
pub fn no_revision(unit: &str, notes: &[Note], memory_grant: bool) -> String {
    let left: Vec<(&str, &str)> = notes
        .iter()
        .filter_map(|n| {
            let words = n.kind.words();
            match *n.kind.revise(memory_grant) {
                Revise::Leave { why, .. } => Some((words.kept, why)),
                Revise::Ask { .. } | Revise::Already { .. } => None,
            }
        })
        .collect();
    if left.is_empty() {
        if nothing_to_revise(notes, memory_grant) {
            let done: Vec<&str> = notes
                .iter()
                .filter_map(|n| match *n.kind.revise(memory_grant) {
                    Revise::Already { done } => Some(done),
                    Revise::Ask { .. } | Revise::Leave { .. } => None,
                })
                .collect();
            return format!(
                "{unit}'s Rust {}: there is no revision to ask for",
                and_words(&done)
            );
        }
        return format!("nothing worth knowing in {unit}'s Rust: there is no revision to ask for");
    }
    let kept: Vec<&str> = left.iter().map(|(k, _)| *k).collect();
    let why: Vec<&str> = left.iter().map(|(_, w)| *w).collect();
    format!(
        "{unit}'s Rust {}, and the tool asks for no revision of that yet ({}): there is no \
         revision to ask for",
        and_words(&kept),
        why.join("; ")
    )
}

/// `a`, `a and b`, `a, b and c`; empty for none.
fn and_words(items: &[&str]) -> String {
    match items.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// What a revision changed, from the notes of the Rust it revised
/// (`before`) and its own (`after`), kind by kind: gone ("no longer keeps
/// state per thread"), then still there ("still keeps some memory
/// (`Box::leak` at logic.rs:348)"), then new ("now keeps …"); the first
/// begins "the revision", the others "it", joined by "; ". When the
/// revision no longer keeps memory the Rust it revised kept and nothing
/// checked how it gives that memory back (`memory_checked` false: its
/// crate does not hold the harness's memory module, [`crate_holds_cmem`]),
/// a caution follows as a sentence of its own ([`needs_caution`]). `None`
/// when neither holds a note.
pub fn revision_words(before: &[Note], after: &[Note], memory_checked: bool) -> Option<String> {
    let find = |notes: &[Note], kind: Kind| notes.iter().find(|n| n.kind == kind).cloned();
    let mut gone = Vec::new();
    let mut still = Vec::new();
    let mut new = Vec::new();
    let mut cautions = Vec::new();
    for k in KINDS {
        match (find(before, k.kind), find(after, k.kind)) {
            (Some(_), None) => {
                gone.push(format!("no longer {}", k.kept));
                if let (Some(caution), false) = (k.caution, memory_checked) {
                    cautions.push(caution);
                }
            }
            (Some(_), Some(a)) => {
                still.push(format!("still {} ({})", k.kept, places_words(&a.places)))
            }
            (None, Some(a)) => new.push(format!("now {} ({})", k.kept, places_words(&a.places))),
            (None, None) => {}
        }
    }
    let items: Vec<String> = gone.into_iter().chain(still).chain(new).collect();
    if items.is_empty() {
        return None;
    }
    let said = items
        .iter()
        .enumerate()
        .map(|(i, item)| format!("{} {item}", if i == 0 { "the revision" } else { "it" }))
        .collect::<Vec<_>>()
        .join("; ");
    Some(if cautions.is_empty() {
        said
    } else {
        format!("{said}. {}", cautions.join(" "))
    })
}

/// Whether [`revision_words`] of `before`, `after` and `memory_checked`
/// carries a caution: the revision no longer keeps memory the Rust it
/// revised kept, and its crate does not hold the harness's memory module
/// (`memory_checked` false), so nothing checked what happens when the C
/// side frees what it hands out. Any try seeded from another can do that —
/// a person's own `--steer` note can ask for it.
pub fn needs_caution(before: &[Note], after: &[Note], memory_checked: bool) -> bool {
    !memory_checked
        && KINDS.iter().any(|k| {
            k.caution.is_some()
                && before.iter().any(|n| n.kind == k.kind)
                && !after.iter().any(|n| n.kind == k.kind)
        })
}

/// The line that closes the long forms after a green `verify`, `migrate`
/// or `promote` of the Rust in use, on a piece with the memory grant
/// (`memory_grant`) or without: the command that asks a model to revise it
/// (`command`, spelled for the target as hints are). "To ask a model to
/// revise this Rust: …" when every note can be asked for; "To ask a model
/// to revise the state kept per thread: …" when only some can; `None` when
/// none can (exactly when [`revision_note`] is `None`).
pub fn ask_line(notes: &[Note], memory_grant: bool, command: &str) -> Option<String> {
    let things: Vec<&str> = notes
        .iter()
        .filter_map(|n| match *n.kind.revise(memory_grant) {
            Revise::Ask { thing, .. } => Some(thing),
            Revise::Leave { .. } | Revise::Already { .. } => None,
        })
        .collect();
    if things.is_empty() {
        return None;
    }
    if things.len() == notes.len() {
        return Some(format!("To ask a model to revise this Rust: {command}"));
    }
    Some(format!(
        "To ask a model to revise the {}: {command}",
        and_words(&things)
    ))
}

/// The modules the harness itself writes into a piece's crate, named from
/// its `src/`: they are never the piece's Rust, so they are never read for
/// notes. `cmem.rs`, over C's allocator, hands a block to the C side with
/// `mem::forget` by design; `sys.rs` is the module over C's own library;
/// `layout.rs` holds the C compiler's sizes and offsets.
pub const HARNESS_MODULES: [&str; 3] = ["sys.rs", MEMORY_MODULE, "layout.rs"];

/// The memory module's name from the crate's `src/`
/// ([`crate::verdict::CMEM_PATH`]).
const MEMORY_MODULE: &str = "cmem.rs";

/// The notes on a piece's Rust: `files` are its source files, each a
/// (relative name, text) pair; the harness's own modules
/// ([`HARNESS_MODULES`]) are passed over, and a kind noted only with the
/// memory module (memory given back by the Rust itself) is noted only when
/// a top-level `cmem.rs` is among them. Kinds in [`KINDS`]' order, each
/// with its places by file and line; nothing for clean code.
pub fn notes(files: &[(String, String)]) -> Vec<Note> {
    let holds_module = files.iter().any(|(name, _)| name == MEMORY_MODULE);
    let mut found: Vec<(Kind, Place)> = Vec::new();
    for (name, text) in files {
        if HARNESS_MODULES.contains(&name.as_str()) {
            continue;
        }
        let code = code_only(text);
        let words = words_of(&code);
        // `raise(6)` once imported. `raise` is a word any Rust may use for
        // something of its own, so it counts only where the file imports
        // the harness's, by the name it gives it.
        let raises = raise_imported_as(&words);
        found.extend(
            (words.iter().enumerate())
                .filter(|(at, (word, _))| {
                    raises.contains(word)
                        && words.get(at + 1).is_some_and(|(next, _)| next == "(")
                        && called_alone(&words, *at)
                })
                .map(|(_, (_, line))| {
                    let place = Place {
                        file: name.clone(),
                        line: *line,
                        what: "raise".to_string(),
                    };
                    (Kind::HandlesSignals, place)
                }),
        );
        for (at, (word, line)) in words.iter().enumerate() {
            for rule in RULES {
                let Some(first) = rule.words.first() else {
                    continue;
                };
                if word != first {
                    continue;
                }
                let matched = rule
                    .words
                    .iter()
                    .enumerate()
                    .all(|(k, w)| words.get(at + k).is_some_and(|(x, _)| x == w));
                if !matched {
                    continue;
                }
                let what = match rule.label {
                    Label::Fixed(w) => w.to_string(),
                    Label::AfterName(w) => match at.checked_sub(1).and_then(|b| words.get(b)) {
                        Some((before, _)) if is_name(before) => format!("{before}{w}"),
                        _ => w.trim_start_matches("::").to_string(),
                    },
                };
                found.push((
                    rule.kind,
                    Place {
                        file: name.clone(),
                        line: *line,
                        what,
                    },
                ));
            }
        }
    }
    KINDS
        .iter()
        .filter(|k| holds_module || !k.module_only)
        .filter_map(|k| {
            let mut places: Vec<Place> = found
                .iter()
                .filter(|(kind, _)| *kind == k.kind)
                .map(|(_, p)| p.clone())
                .collect();
            places.sort();
            places.dedup();
            (!places.is_empty()).then_some(Note {
                kind: k.kind,
                places,
                signals: SignalsSeen::default(),
            })
        })
        .collect()
}

/// The notes on the crate at `dir`: every `.rs` file under its `src/`
/// (never through a link, each at most [`crate::sources::MAX_SOURCE_BYTES`]),
/// named from `src/` (`logic.rs`). A file that cannot be read is passed
/// over: the notes are a courtesy, never a reason to fail.
pub fn notes_in_crate(dir: &Path) -> Vec<Note> {
    notes(&files_of(dir))
}

/// The files [`notes_in_crate`] reads, with their texts.
fn files_of(dir: &Path) -> Vec<(String, String)> {
    let src = dir.join("src");
    let mut files: Vec<(String, String)> = Vec::new();
    let mut stack = vec![(src, String::new())];
    while let Some((folder, prefix)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let rel = format!("{prefix}{name}");
            if kind.is_dir() {
                stack.push((entry.path(), format!("{rel}/")));
            } else if kind.is_file() && name.ends_with(".rs") {
                let Ok(bytes) =
                    crate::ledger::read_regular(&entry.path(), crate::sources::MAX_SOURCE_BYTES)
                else {
                    continue;
                };
                files.push((rel, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
    }
    files.sort();
    files
}

/// The notes on a piece's Rust in use (`units/<id>/<rust_crate>/`), when
/// it has a crate; none otherwise.
pub fn notes_of_unit(ledger: &crate::ledger::Ledger, unit: &crate::Unit) -> Vec<Note> {
    unit.oracle_param_str("rust_crate")
        .map(|name| ledger.unit_dir(&unit.id).join(name))
        .filter(|dir| dir.join("Cargo.toml").is_file())
        .map(|dir| {
            let verdict = crate::Verdict::load(&ledger.verdict_latest_path(&unit.id)).ok();
            with_signals_seen(
                notes_in_crate(&dir),
                SignalsSeen::of(unit, verdict.as_ref()),
            )
        })
        .unwrap_or_default()
}

/// The names the harness's `raise` has alone in the file: each `use` that
/// goes through `sys` and names it (`use crate::sys::raise;`, `use
/// crate::sys::{self, raise as send};`) or takes everything.
fn raise_imported_as(words: &[(String, usize)]) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = words;
    while let Some(at) = rest.iter().position(|(w, _)| w == "use") {
        rest = &rest[at + 1..];
        let end = (rest.iter().position(|(w, _)| w == ";")).unwrap_or(rest.len());
        let import: Vec<&str> = rest[..end].iter().map(|(w, _)| w.as_str()).collect();
        if !import.contains(&"sys") {
            continue;
        }
        for (k, word) in import.iter().enumerate() {
            match *word {
                "*" => names.push("raise".to_string()),
                "raise" if import.get(k + 1) == Some(&"as") => {
                    names.extend(import.get(k + 2).map(|n| n.to_string()));
                }
                "raise" => names.push("raise".to_string()),
                _ => {}
            }
        }
    }
    names
}

/// Whether the word at `at` is called by its own name: not a method, not a
/// path, not a definition.
fn called_alone(words: &[(String, usize)], at: usize) -> bool {
    !at.checked_sub(1)
        .and_then(|b| words.get(b))
        .is_some_and(|(before, _)| matches!(before.as_str(), "." | "::" | "fn"))
}

/// What the Rust of the crate at `dir` does that needs the person's yes
/// ([`crate::allowed`]), each with every place that says so. Read from its
/// text, by names and not by calls: a function handed on as a value or
/// imported under another name is one it can call. For the piece holding
/// `main` nothing reads the compiled program after it, so this errs on the
/// side of asking.
///
/// By the harness's functions: `env_var` and `set_signal` wherever the word
/// stands; `raise`, a word any Rust may use for something of its own, where
/// it is reached through `sys` or another name given to that module; and
/// everything of it taken at once (`use crate::sys::*`) is both. With
/// `through_sys` false these are not looked for: a crate without that module
/// ([`crate::program::SYS_PATH`]) has functions of its own by those names.
///
/// And in Rust written by hand: C's own functions, declared in an `extern`
/// block or named through `libc`, and `std::env`'s variables.
pub fn needs_a_yes(dir: &Path, through_sys: bool) -> Vec<(crate::allowed::Permission, Vec<Place>)> {
    needs_in(files_of(dir), through_sys)
}

/// [`needs_a_yes`] of the crate's files, each a (relative name, text) pair.
fn needs_in(
    files: Vec<(String, String)>,
    through_sys: bool,
) -> Vec<(crate::allowed::Permission, Vec<Place>)> {
    use crate::allowed::{Permission, PERMISSIONS};
    let files = words_of_the_piece(files);
    let texts = || files.iter().map(|(_, words)| words.as_slice());
    let sys = names_of_module(texts(), "sys");
    let env = names_of_module(texts(), "env");
    let mut found: Vec<(Permission, Place)> = Vec::new();
    for (file, words) in &files {
        let mut add = |permission: Permission, line: usize, what: &str| {
            let place = Place {
                file: file.clone(),
                line,
                what: what.to_string(),
            };
            found.push((permission, place));
        };
        for (at, (word, line)) in words.iter().enumerate() {
            match word.as_str() {
                "env_var" if through_sys => add(Permission::Environment, *line, word),
                "set_signal" if through_sys => add(Permission::Signals, *line, word),
                _ => {}
            }
            let before = |back: usize| at.checked_sub(back).map(|b| words[b].0.as_str());
            if let Some(p) = crate::allowed::covered(word) {
                let through = before(1) == Some("::") && before(2) == Some("libc");
                // `fn signal(…) -> …;`: no body, so C's own.
                let ends =
                    || (words[at..].iter()).find(|(word, _)| matches!(word.as_str(), "{" | ";"));
                let declared =
                    before(1) == Some("fn") && ends().is_some_and(|(word, _)| word == ";");
                if through || declared {
                    add(p, *line, word);
                }
            }
        }
        for (word, line) in taken_from(words, &sys).iter().filter(|_| through_sys) {
            match word.as_str() {
                "raise" => add(Permission::Signals, *line, "raise"),
                // `use crate::sys::*`, or a name a macro is given.
                "*" | "$" => {
                    for p in PERMISSIONS {
                        add(p, *line, &format!("sys::{word}"));
                    }
                }
                _ => {}
            }
        }
        for (word, line) in taken_from(words, &env) {
            if matches!(word.as_str(), "var" | "var_os" | "vars" | "vars_os" | "*") {
                add(Permission::Environment, line, &format!("env::{word}"));
            }
        }
    }
    found.sort();
    found.dedup();
    (PERMISSIONS.into_iter())
        .filter_map(|p| {
            let places: Vec<Place> = (found.iter())
                .filter(|(of, _)| *of == p)
                .map(|(_, place)| place.clone())
                .collect();
            (!places.is_empty()).then_some((p, places))
        })
        .collect()
}

/// Whether the file `name` of a crate, from its `src/`, is one the harness
/// writes itself: its modules ([`HARNESS_MODULES`]), the tables, and the
/// program's `main.rs`.
pub fn written_by_the_harness(name: &str) -> bool {
    HARNESS_MODULES.contains(&name) || name == "tables.rs" || name == "main.rs"
}

/// How many times the keyword `unsafe` stands in the code of `text`: not in
/// a comment, a text or a character, and not as part of another name
/// (`unsafe_code`, a lint).
pub fn unsafe_uses(text: &str) -> usize {
    words_of(&code_only(text))
        .iter()
        .filter(|(word, _)| word == "unsafe")
        .count()
}

/// Each of the piece's own files with its words. The harness's are passed
/// over: its modules, and the program's `tables.rs` and `main.rs`, written
/// again before every build, so what a person types there never runs.
fn words_of_the_piece(files: Vec<(String, String)>) -> Vec<(String, Vec<(String, usize)>)> {
    (files.into_iter())
        .filter(|(name, _)| !written_by_the_harness(name))
        .map(|(name, text)| (name, words_of(&code_only(&text))))
        .collect()
}

/// Where the Rust of the crate at `dir` holds one of the three ways round
/// the names [`needs_a_yes`] reads: `link_name`, which gives a function of
/// C's library another name, and a `path` attribute or `include!`, which
/// bring in Rust from a file it does not read. The screen refuses all three
/// in a try, so only a hand edit of the accepted crate brings one in.
pub fn ways_round_the_names(dir: &Path) -> Vec<Place> {
    ways_round_in(files_of(dir))
}

/// [`ways_round_the_names`] of the crate's files.
fn ways_round_in(files: Vec<(String, String)>) -> Vec<Place> {
    let mut found = Vec::new();
    for (file, words) in words_of_the_piece(files) {
        let mut add = |line: usize, what: &str| {
            found.push(Place {
                file: file.clone(),
                line,
                what: what.to_string(),
            });
        };
        // How many brackets are open since an attribute's `#[`: 0 outside
        // one. `link_name` and `path` are words any Rust may use elsewhere.
        let mut open = 0usize;
        for (at, (word, line)) in words.iter().enumerate() {
            let is = |at: usize, what: &str| words.get(at).is_some_and(|(w, _)| w == what);
            let starts = at.checked_sub(1).is_some_and(|b| {
                is(b, "#") || is(b, "!") && b.checked_sub(1).is_some_and(|b| is(b, "#"))
            });
            match word.as_str() {
                "[" if open > 0 || starts => open += 1,
                "]" => open = open.saturating_sub(1),
                "link_name" | "path" if open > 0 && is(at + 1, "=") => {
                    add(*line, &format!("#[{word}]"));
                }
                "include" if is(at + 1, "!") => add(*line, "include!"),
                _ => {}
            }
        }
        // `use std::include as other;`.
        let std = ["std".to_string(), "core".to_string()];
        for (word, line) in taken_from(&words, &std) {
            if word == "include" {
                add(line, "include!");
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// `module`, and every other name a file of the crate gives it (`use
/// crate::sys as s;`, `use crate::sys::{self as s};`), one renamed again too.
fn names_of_module<'a>(
    files: impl Iterator<Item = &'a [(String, usize)]> + Clone,
    module: &str,
) -> Vec<String> {
    let mut names = vec![module.to_string()];
    loop {
        let known = names.len();
        for words in files.clone() {
            for w in words.windows(3) {
                if w[1].0 == "as" && names.contains(&w[0].0) && !names.contains(&w[2].0) {
                    names.push(w[2].0.clone());
                }
            }
            for (at, _) in places_through(words, &names) {
                let renamed = words[at].0 == "self"
                    && words.get(at + 1).is_some_and(|(word, _)| word == "as");
                if let Some((name, _)) = words.get(at + 2).filter(|_| renamed) {
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
            }
        }
        if names.len() == known {
            return names;
        }
    }
}

/// The words `words` reaches through a module known as one of `names`, with
/// their lines.
fn taken_from(words: &[(String, usize)], names: &[String]) -> Vec<(String, usize)> {
    (places_through(words, names).into_iter())
        .map(|(at, line)| (words[at].0.clone(), line))
        .collect()
}

/// Where each word stands that is reached through a module known as one of
/// `names`: after it in a path (`sys::raise`), or anywhere under it in a
/// `use`, its groups included (`use crate::{logic::*, sys::{self, raise}};`
/// reaches `self` and `raise`, and not that `*`).
fn places_through(words: &[(String, usize)], names: &[String]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut in_use = false;
    // Whether the path being read has passed the module, and the same for
    // each group it stands in.
    let mut through = false;
    let mut groups: Vec<bool> = Vec::new();
    for (at, (word, line)) in words.iter().enumerate() {
        if word == "use" {
            (in_use, through) = (true, false);
            groups.clear();
            continue;
        }
        if !in_use {
            let after = at
                .checked_sub(2)
                .map(|b| (&words[b].0, words[b + 1].0.as_str()));
            if after.is_some_and(|(module, then)| then == "::" && names.contains(module)) {
                out.push((at, *line));
            }
            continue;
        }
        match word.as_str() {
            "{" => groups.push(through),
            "}" => through = groups.pop().unwrap_or(false),
            "," => through = groups.last().copied().unwrap_or(false),
            ";" => in_use = false,
            "::" => {}
            _ => {
                if through {
                    out.push((at, *line));
                }
                through |= names.contains(word);
            }
        }
    }
    out
}

/// The notes on a try's Rust (its `candidate` folder), by the verdict
/// recorded beside it.
pub fn notes_of_try(candidate: &Path, unit: &crate::Unit) -> Vec<Note> {
    let verdict = candidate
        .parent()
        .and_then(|dir| crate::Verdict::load(&dir.join("attempt-verdict.json")).ok());
    with_signals_seen(
        notes_in_crate(candidate),
        SignalsSeen::of(unit, verdict.as_ref()),
    )
}

/// A word of code that is a name (`Box`, `leak`).
fn is_name(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

/// A character that continues a name.
fn names(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of `code` (comments and literals already blanked), each with
/// its line: names, `::`, and every other mark on its own.
fn words_of(code: &str) -> Vec<(String, usize)> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if names(c) {
            let start = i;
            while i < chars.len() && names(chars[i]) {
                i += 1;
            }
            // `r#raise` is the name `raise`.
            let raw = chars[start..i] == ['r'] && chars.get(i) == Some(&'#');
            if raw && chars.get(i + 1).is_some_and(|c| names(*c)) {
                i += 1;
                continue;
            }
            out.push((chars[start..i].iter().collect(), line));
        } else if c == ':' && chars.get(i + 1) == Some(&':') {
            out.push(("::".to_string(), line));
            i += 2;
        } else {
            out.push((c.to_string(), line));
            i += 1;
        }
    }
    out
}

/// `src` with every comment (line, block — nested — and doc) and every
/// string and character literal (plain, raw with any number of `#`, byte
/// and C strings, byte characters) blanked: each of their characters a
/// space, each newline kept, so the code keeps its lines and columns. A
/// lifetime (`'a`) or a label (`'outer:`) is code, not a character.
pub fn code_only(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(src.len());
    let blank = |out: &mut String, c: char| out.push(if c == '\n' { '\n' } else { ' ' });
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < n && chars[i] != '\n' {
                blank(&mut out, chars[i]);
                i += 1;
            }
            continue;
        }
        if c == '/' && next == Some('*') {
            let mut depth = 0usize;
            while i < n {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
            }
            continue;
        }
        let after_name = i > 0 && names(chars[i - 1]);
        if !after_name {
            if let Some((open, hashes)) = raw_string_at(&chars, i) {
                // Blank through the opening quote, then up to and through
                // the closing quote and its hashes.
                for &ch in &chars[i..open + 1] {
                    blank(&mut out, ch);
                }
                i = open + 1;
                while i < n {
                    if chars[i] == '"' && (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) {
                        for _ in 0..=hashes {
                            out.push(' ');
                        }
                        i += hashes + 1;
                        break;
                    }
                    blank(&mut out, chars[i]);
                    i += 1;
                }
                continue;
            }
        }
        if c == '"' {
            // A string (a `b` or `c` before it is code, and harmless).
            blank(&mut out, c);
            i += 1;
            while i < n {
                let ch = chars[i];
                blank(&mut out, ch);
                i += 1;
                if ch == '\\' {
                    if let Some(&esc) = chars.get(i) {
                        blank(&mut out, esc);
                        i += 1;
                    }
                } else if ch == '"' {
                    break;
                }
            }
            continue;
        }
        if c == '\'' {
            if next == Some('\\') {
                // An escaped character: `'\n'`, `'\''`, `'\u{1F600}'`.
                blank(&mut out, c);
                blank(&mut out, '\\');
                i += 2;
                if let Some(&esc) = chars.get(i) {
                    blank(&mut out, esc);
                    i += 1;
                }
                while i < n && chars[i] != '\'' && chars[i] != '\n' {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
                if i < n && chars[i] == '\'' {
                    blank(&mut out, '\'');
                    i += 1;
                }
                continue;
            }
            if next.is_some() && next != Some('\n') && chars.get(i + 2) == Some(&'\'') {
                // One character: `'x'`, `'"'`, `'é'`.
                for &ch in &chars[i..i + 3] {
                    blank(&mut out, ch);
                }
                i += 3;
                continue;
            }
            // A lifetime or a label: code.
        }
        out.push(c);
        i += 1;
    }
    out
}

/// At `i`, the start of a raw string (`r"`, `r#"`, `br##"`, `cr"`): the
/// index of its opening quote and its number of `#`; `None` otherwise (a
/// raw name `r#match` is not a string).
fn raw_string_at(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let mut j = i;
    if matches!(chars.get(j), Some('b') | Some('c')) {
        j += 1;
    }
    if chars.get(j) != Some(&'r') {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while chars.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    (chars.get(j) == Some(&'"')).then_some((j, hashes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str, text: &str) -> Vec<Note> {
        notes(&[(name.to_string(), text.to_string())])
    }

    /// What needs a yes is found by its names, however it is reached, with
    /// the line; a word that is something else's is not, nor one in a
    /// comment or a text.
    #[test]
    fn what_needs_a_yes_is_found_by_name_however_it_is_reached() {
        use crate::allowed::Permission;
        let found = |files: &[(&str, &str)], through_sys: bool| -> String {
            let files = files.iter().map(|(n, t)| (n.to_string(), t.to_string()));
            let said = needs_in(files.collect(), through_sys)
                .into_iter()
                .map(|(p, places)| {
                    let word = match p {
                        Permission::Environment => "env",
                        Permission::Signals => "signals",
                    };
                    let at: Vec<String> = (places.iter())
                        .map(|p| format!("{} {}:{}", p.what, p.file, p.line))
                        .collect();
                    format!("{word}: {}", at.join(", "))
                });
            said.collect::<Vec<_>>().join("; ")
        };
        for (text, said) in [
            ("n.and_then(sys::env_var)", "env: env_var ffi.rs:1"),
            (
                "use crate::sys::env_var as read;\nread(n);",
                "env: env_var ffi.rs:1",
            ),
            (
                "use crate::sys::{SignalAction, set_signal as on};",
                "signals: set_signal ffi.rs:1",
            ),
            ("sys::raise(6);", "signals: raise ffi.rs:1"),
            ("let r = crate::sys::raise;", "signals: raise ffi.rs:1"),
            ("crate::sys::r#raise(2);", "signals: raise ffi.rs:1"),
            (
                "use crate::sys as s;\ns::raise(2);",
                "signals: raise ffi.rs:2",
            ),
            (
                "use crate::sys as s;\nuse s as t;\nt::raise(2);",
                "signals: raise ffi.rs:3",
            ),
            (
                "use crate::{logic, sys::{self as s, exit}};\ns::raise(2);",
                "signals: raise ffi.rs:2",
            ),
            (
                "use crate::sys::*;",
                "env: sys::* ffi.rs:1; signals: sys::* ffi.rs:1",
            ),
            (
                "use crate::{logic, sys::{*}};",
                "env: sys::* ffi.rs:1; signals: sys::* ffi.rs:1",
            ),
            (
                "crate::sys::$name(2)",
                "env: sys::$ ffi.rs:1; signals: sys::$ ffi.rs:1",
            ),
            ("std::env::var_os(n);", "env: env::var_os ffi.rs:1"),
            (
                "use std::env::{self as e, args};\ne::var(n);",
                "env: env::var ffi.rs:2",
            ),
            (
                "extern \"C\" {\n fn signal(s: i32, h: usize) -> usize;\n}",
                "signals: signal ffi.rs:2",
            ),
            // Its own, or the harness's for something else.
            ("use crate::{logic::*, sys::{self, exit}, tables::*};", ""),
            ("fn raise(n: i32) {}\nraise(2); self.raise(3);", ""),
            ("// sys::raise, env_var\nlet s = \"set_signal\";", ""),
            ("std::env::args_os();", ""),
        ] {
            assert_eq!(found(&[("ffi.rs", text)], true), said, "{text}");
        }
        // A name given to the module in one file counts in the others.
        let two = [
            ("logic.rs", "pub use crate::sys as c;"),
            ("ffi.rs", "crate::logic::c::raise(2);"),
        ];
        assert_eq!(found(&two, true), "signals: raise ffi.rs:1");
        // The harness's own files are not the piece's Rust.
        for name in ["main.rs", "tables.rs", "sys.rs"] {
            assert_eq!(found(&[(name, "sys::raise(2);")], true), "", "{name}");
        }
        // Without the harness's module those names are the crate's own.
        let own = [("ffi.rs", "env_var(n); set_signal(2); std::env::vars();")];
        assert_eq!(found(&own, false), "env: env::vars ffi.rs:1");
    }

    /// The three ways round the names are found in code, each with its line,
    /// and the same words used for something else are not.
    #[test]
    fn the_ways_round_the_names_are_found() {
        for (text, said) in [
            (
                "extern \"C\" {\n #[link_name = \"signal\"]\n fn on(n: i32);\n}",
                "#[link_name] ffi.rs:2",
            ),
            (
                "#[cfg_attr(all(), link_name = \"raise\")]",
                "#[link_name] ffi.rs:1",
            ),
            ("\n# [ path = \"sys.rs\" ]\nmod s;", "#[path] ffi.rs:2"),
            ("#![r#path = \"x\"]", "#[path] ffi.rs:1"),
            ("\n\ninclude !(\"sys.rs\");", "include! ffi.rs:3"),
            ("std::include!(\"sys.rs\");", "include! ffi.rs:1"),
            ("use std::{fmt, include as i};", "include! ffi.rs:1"),
            // Something else, or no code.
            ("let path = a[0]; let link_name = b[path];", ""),
            ("#[allow(dead_code)]\nlet path = 1;", ""),
            (
                "include(1); include_str!(\"x\"); std::path::Path::new(p);",
                "",
            ),
            (
                "// #[path = \"x\"] include!\nlet s = \"#[link_name = 1] include!(x)\";",
                "",
            ),
        ] {
            let found: Vec<String> = ways_round_in(vec![("ffi.rs".into(), text.into())])
                .iter()
                .map(|p| format!("{} {}:{}", p.what, p.file, p.line))
                .collect();
            assert_eq!(found.join(", "), said, "{text}");
        }
    }

    /// (kind, file:line what) for each place.
    fn places(notes: &[Note]) -> Vec<(Kind, String)> {
        notes
            .iter()
            .flat_map(|n| {
                n.places
                    .iter()
                    .map(move |p| (n.kind, format!("{}:{} {}", p.file, p.line, p.what)))
            })
            .collect()
    }

    #[test]
    fn every_kind_has_its_words() {
        for kind in [
            Kind::KeptMemory,
            Kind::PerThread,
            Kind::ReleasesMemory,
            Kind::HandlesSignals,
        ] {
            assert!(KINDS.iter().any(|k| k.kind == kind), "{kind:?}");
        }
        assert!(RULES.iter().all(|r| !r.words.is_empty()));
        assert_eq!(
            crate::verdict::CMEM_PATH,
            format!("src/{MEMORY_MODULE}"),
            "the module's name is the judge's"
        );
    }

    /// A crate holding the memory module, its Rust giving memory back with
    /// it: `cmem::finish` in four wrappers of `ffi.rs`, `release_text` once
    /// in `logic.rs` (the shape of cJSON's revision of 2026-12-15).
    fn released() -> Vec<(String, String)> {
        let ffi = "use crate::cmem;\n\
                   pub extern \"C\" fn a() -> i32 { cmem::finish(logic::a()) }\n\
                   pub extern \"C\" fn b() -> i32 { cmem::finish(logic::b()) }\n\
                   pub extern \"C\" fn c() -> i32 { cmem :: finish (logic::c()) }\n\
                   pub extern \"C\" fn d() -> i32 { cmem::finish(logic::d()) }\n";
        let logic = "use crate::cmem::{self, release_text};\n\
                     // cmem::finish(...) is the wrapper's, not ours.\n\
                     pub fn e(f: &Field) { cmem::release_text(&f.text, Allocator::C); }\n";
        vec![
            ("cmem.rs".to_string(), "pub fn finish() {}\n".to_string()),
            ("ffi.rs".to_string(), ffi.to_string()),
            ("logic.rs".to_string(), logic.to_string()),
        ]
    }

    /// A Rust that handles signals is noted wherever it does, never the
    /// harness's module itself: with what no test shows, no closing sentence
    /// (it says so itself) and no revision to ask for.
    #[test]
    fn signals_are_noted_with_what_no_test_shows() {
        let sys = "pub fn set_signal(a: i32) {}\n".to_string();
        let logic = "use crate::sys::{self, SignalAction};\n\
                     fn on() { let _ = sys::set_signal(2, SignalAction::Ignore); }\n\
                     fn end() { sys::raise(6); other::raise(1); }\n";
        let imported = "use crate::sys::{self, raise, set_signal};\n\
                        fn raise_it() { raise(6); it.raise(2); other::raise(1); }\n";
        let renamed = "use crate::sys::raise as send;\nfn f() { send(6); }\n";
        let own = "fn raise(n: i32) {}\nfn f() { raise(6); }\n";
        for (text, line) in [(imported, 2), (renamed, 2), (own, 0)] {
            let found = notes(&[("logic.rs".to_string(), text.to_string())]);
            let lines: Vec<usize> = found
                .iter()
                .flat_map(|n| n.places.iter().map(|p| p.line))
                .collect();
            assert_eq!(lines, if line == 0 { vec![] } else { vec![line] }, "{text}");
        }
        let files = [
            ("sys.rs".to_string(), sys),
            ("logic.rs".to_string(), logic.to_string()),
        ];
        let found = notes(&files);
        assert_eq!(
            places(&found),
            [
                (Kind::HandlesSignals, "logic.rs:2 set_signal".to_string()),
                (Kind::HandlesSignals, "logic.rs:3 raise".to_string()),
            ]
        );
        assert_eq!(
            short_words(&found),
            "handles signals, which no test sends it"
        );
        let lines = long_lines(&found, false);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains("No test sends a signal, so what this Rust does when one arrives"),
            "{}",
            lines[0]
        );
        assert!(revision_note(&found, true).is_none());
        assert_eq!(
            no_revision("u-x", &found, false),
            "u-x's Rust handles signals, which no test sends it: there is no revision to ask for"
        );
        assert!(notes(&files[..1]).is_empty());
        // What the judge compared is said as it was.
        for (seen, words) in [
            (
                SignalsSeen::NothingOfMain,
                "judged by running the whole program: nothing of its signals was compared",
            ),
            (
                SignalsSeen::Nothing,
                "nothing of the signals this Rust handles was compared",
            ),
            (
                SignalsSeen::NotUnderTheChecker,
                "in the check under the memory checker what it does with signals was run but not compared",
            ),
        ] {
            let line = with_signals_seen(found.clone(), seen)[0].long(false);
            assert!(line.contains(words), "{line}");
        }
    }

    /// Memory given back by the Rust itself is noted only on a crate that
    /// holds the memory module, at each call that gives memory back; the
    /// same text without the module (or with a `cmem.rs` deeper in `src/`)
    /// gives none.
    #[test]
    fn memory_given_back_is_noted_only_with_the_module() {
        let files = released();
        assert_eq!(
            places(&notes(&files)),
            [
                (Kind::ReleasesMemory, "ffi.rs:2 cmem::finish".to_string()),
                (Kind::ReleasesMemory, "ffi.rs:3 cmem::finish".to_string()),
                (Kind::ReleasesMemory, "ffi.rs:4 cmem::finish".to_string()),
                (Kind::ReleasesMemory, "ffi.rs:5 cmem::finish".to_string()),
                (Kind::ReleasesMemory, "logic.rs:3 release_text".to_string()),
            ]
        );
        assert_eq!(notes(&files[1..]), Vec::new());
        let mut deeper = files[1..].to_vec();
        deeper.push((
            "inner/cmem.rs".to_string(),
            "pub fn finish() {}\n".to_string(),
        ));
        assert_eq!(notes(&deeper), Vec::new());
        // Beside the other kinds, after them; without the module those
        // stay as they were.
        let mut mixed = files.clone();
        mixed.push(("state.rs".to_string(), "thread_local! {}\n".to_string()));
        let found = notes(&mixed);
        assert_eq!(
            found.iter().map(|n| n.kind).collect::<Vec<_>>(),
            [Kind::PerThread, Kind::ReleasesMemory]
        );
        assert_eq!(
            places(&notes(&mixed[1..])),
            [(Kind::PerThread, "state.rs:1 thread_local!".to_string())]
        );
        // And from a crate folder.
        let dir = std::env::temp_dir().join(format!(
            "harness-core-worth-knowing-releases-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        for (name, text) in &files[1..] {
            std::fs::write(dir.join("src").join(name), text).unwrap();
        }
        assert_eq!(notes_in_crate(&dir), Vec::new());
        std::fs::write(dir.join("src/cmem.rs"), &files[0].1).unwrap();
        assert_eq!(notes_in_crate(&dir), notes(&files));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Its words, pinned: the short form, the long form with its places
    /// (three, then how many more), and the closing sentence left out when
    /// it stands alone, said when a note of another kind is beside it.
    #[test]
    fn memory_given_back_is_said_without_the_closing_sentence() {
        let found = notes(&released());
        assert_eq!(
            short_words(&found),
            "gives memory back itself, which the compiler cannot check"
        );
        let long = "This Rust takes memory from C's allocator and gives it back itself \
                    (`cmem::finish` at ffi.rs:2, `cmem::finish` at ffi.rs:3, `cmem::finish` at \
                    ffi.rs:4 and 2 more). The compiler cannot check that each release is right. \
                    The judge ran the test program under a memory checker with this Rust linked, \
                    which sees what that program does and no more.";
        for grant in [false, true] {
            assert_eq!(found[0].long(grant), long);
            assert_eq!(long_lines(&found, grant), [long]);
        }
        assert!(!says_closing(&found));
        let mut files = released();
        files.push(("state.rs".to_string(), "thread_local! {}\n".to_string()));
        let both = notes(&files);
        assert!(says_closing(&both));
        // The closing sentence right after what it says of, then memory
        // given back.
        let lines = long_lines(&both, true);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("Some state in this Rust is kept once per thread"));
        assert_eq!(lines[1], CLOSING);
        assert_eq!(lines[2], long);
        files.push((
            "keep.rs".to_string(),
            "fn f() { Box::leak(b); }\n".to_string(),
        ));
        let three = long_lines(&notes(&files), false);
        assert_eq!(three.len(), 4);
        assert!(three[0].starts_with("Some memory this Rust takes may never be given back"));
        assert!(three[1].starts_with("Some state in this Rust is kept once per thread"));
        assert_eq!(three[2..], [CLOSING.to_string(), long.to_string()]);
        assert_eq!(
            short_words(&both),
            "keeps some state per thread; gives memory back itself, which the compiler cannot \
             check"
        );
    }

    /// Nothing is asked about it: no revision, no paragraph in the note to
    /// a model, no cost, no caution; the refusal says the Rust does it
    /// already; beside state per thread, the hint line names that alone.
    #[test]
    fn memory_given_back_asks_for_nothing() {
        let found = notes(&released());
        let mut files = released();
        files.push(("state.rs".to_string(), "thread_local! {}\n".to_string()));
        let with_threads = notes(&files);
        let threads = notes(&files[3..]);
        let cmd = "harness migrate u-a --steer-worth-knowing";
        for grant in [false, true] {
            assert!(!Kind::ReleasesMemory.can_ask(grant));
            assert!(!can_ask(&found, grant) && can_ask(&with_threads, grant));
            assert!(nothing_to_revise(&found, grant));
            assert!(!nothing_to_revise(&with_threads, grant) && !nothing_to_revise(&[], grant));
            assert_eq!(revision_note(&found, grant), None);
            assert_eq!(ask_line(&found, grant, cmd), None);
            assert!(costs(&found, grant).is_empty() && costs_short(&found, grant).is_empty());
            assert_eq!(costs(&with_threads, grant), costs(&threads, grant));
            // The note to a model is the one of state per thread alone.
            assert_eq!(
                revision_note(&with_threads, grant),
                revision_note(&threads, grant)
            );
            assert_eq!(
                ask_line(&with_threads, grant, cmd).as_deref(),
                Some(
                    "To ask a model to revise the state kept per thread: harness migrate u-a \
                     --steer-worth-knowing"
                )
            );
            assert_eq!(
                no_revision("u-x", &found, grant),
                "u-x's Rust gives memory back itself already: there is no revision to ask for"
            );
            assert!(!needs_caution(&found, &[], false) && !needs_caution(&[], &found, false));
        }
        // No cost of a revision is said for it on a card that explains the
        // revision in general.
        assert_eq!(every_cost(false).len(), 1);
        assert_eq!(every_cost(true).len(), 2);
        // Beside memory kept with the grant: the memory is named alone.
        let mut kept = released();
        kept.push((
            "keep.rs".to_string(),
            "fn f() { Box::leak(b); }\n".to_string(),
        ));
        let kept = notes(&kept);
        assert_eq!(
            ask_line(&kept, true, cmd).as_deref(),
            Some(
                "To ask a model to revise the memory this Rust keeps: harness migrate u-a \
                 --steer-worth-knowing"
            )
        );
        // And without it, the refusal says the memory kept, as before.
        assert_eq!(
            no_revision("u-x", &kept, false),
            "u-x's Rust keeps some memory, and the tool asks for no revision of that yet (under \
             its rules the Rust cannot give memory back the way C does): there is no revision \
             to ask for"
        );
    }

    /// A revision that moved a piece to the memory module (cJSON,
    /// 2026-12-15): before, memory kept and state per thread; after, memory
    /// given back by the Rust itself. Gone first, then new, its places
    /// three at most; no caution, since the new crate holds the module.
    #[test]
    fn a_revision_to_the_module_reads_well() {
        let before = notes(&[(
            "logic.rs".to_string(),
            "thread_local! {}\nfn f() { Box::leak(b); }\n".to_string(),
        )]);
        let after = notes(&released());
        assert_eq!(
            revision_words(&before, &after, true).as_deref(),
            Some(
                "the revision no longer keeps some memory; it no longer keeps state per thread; \
                 it now gives memory back itself (`cmem::finish` at ffi.rs:2, `cmem::finish` at \
                 ffi.rs:3, `cmem::finish` at ffi.rs:4 and 2 more)"
            )
        );
        assert!(!needs_caution(&before, &after, true));
        // Still there in a revision of such a Rust; gone from one that
        // left the module.
        assert_eq!(
            revision_words(&after, &after, true).as_deref(),
            Some(
                "the revision still gives memory back itself (`cmem::finish` at ffi.rs:2, \
                 `cmem::finish` at ffi.rs:3, `cmem::finish` at ffi.rs:4 and 2 more)"
            )
        );
        assert_eq!(
            revision_words(&after, &[], false).as_deref(),
            Some("the revision no longer gives memory back itself")
        );
    }

    #[test]
    fn the_stripper_blanks_comments_and_literals_and_keeps_lines() {
        let src = "let a = 1; // Box::leak here\n\
                   /* outer /* nested Box::leak */ still comment */ let b = 2;\n\
                   /// doc: thread_local!\n\
                   //! inner doc mem::forget\n\
                   /** block doc ManuallyDrop */\n\
                   let s = \"// not a comment\"; let t = \"a \\\" Box::leak\";\n\
                   let r = r#\"raw \"quoted\" Box::leak\"#; let q = r\"C:\\\";\n\
                   let bs = b\"bytes mem::forget\"; let br = br##\"x\"# y\"##;\n\
                   fn f<'a>(x: &'a str) -> char { 'x' }\n\
                   let c = '\\''; let d = '\"'; let e = '\\u{1F600}'; let u = 'é';\n\
                   'outer: loop { break 'outer; }\n\
                   let raw_name = r#match;\n";
        let code = code_only(src);
        assert_eq!(code.lines().count(), src.lines().count());
        for (got, was) in code.lines().zip(src.lines()) {
            assert_eq!(got.chars().count(), was.chars().count(), "{was}");
        }
        for gone in [
            "Box::leak",
            "thread_local",
            "mem::forget",
            "ManuallyDrop",
            "not a comment",
            "quoted",
            "bytes",
            "C:",
            "é",
            "1F600",
        ] {
            assert!(!code.contains(gone), "{gone} left in:\n{code}");
        }
        for kept in [
            "let a = 1;",
            "let b = 2;",
            "let s =",
            "let t =",
            "let q =",
            "let br =",
            "fn f<'a>(x: &'a str) -> char {",
            "let c =",
            "let d =",
            "let e =",
            "'outer: loop { break 'outer; }",
            "let raw_name = r#match;",
        ] {
            assert!(code.contains(kept), "{kept} lost in:\n{code}");
        }
    }

    #[test]
    fn a_string_or_comment_that_never_ends_is_blank_to_the_end() {
        for src in [
            "a /* Box::leak",
            "a \"Box::leak",
            "a r#\"Box::leak\"",
            "a // Box::leak",
        ] {
            let code = code_only(src);
            assert_eq!(code.trim_end(), "a", "{src}");
            assert_eq!(code.chars().count(), src.chars().count(), "{src}");
        }
        assert_eq!(code_only("x '"), "x '");
    }

    #[test]
    fn each_kind_is_found_where_it_is() {
        let src = "use std::mem::ManuallyDrop;\n\
                   fn a() { let n: &'static mut u8 = Box::leak(Box::new(1)); }\n\
                   fn b(v: Vec<u8>) -> &'static [u8] { v.leak() }\n\
                   fn c(s: String) { std::mem::forget(s); }\n\
                   fn d(s: String) { core::mem::forget(s); }\n\
                   fn e(v: Vec<u8>) { let _ = Vec::leak(v); }\n\
                   thread_local! {\n    static X: u8 = 0;\n}\n\
                   fn g(b: Vec<Box<u8>>) { b.into_iter().map(Box::leak).count(); }\n";
        let found = one("logic.rs", src);
        assert_eq!(
            places(&found),
            [
                (Kind::KeptMemory, "logic.rs:1 ManuallyDrop".to_string()),
                (Kind::KeptMemory, "logic.rs:2 Box::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:3 .leak()".to_string()),
                (Kind::KeptMemory, "logic.rs:4 mem::forget".to_string()),
                (Kind::KeptMemory, "logic.rs:5 mem::forget".to_string()),
                (Kind::KeptMemory, "logic.rs:6 Vec::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:10 Box::leak".to_string()),
                (Kind::PerThread, "logic.rs:7 thread_local!".to_string()),
            ]
        );
        // Spaces inside a path change nothing.
        assert_eq!(
            places(&one("x.rs", "let a = Box :: leak(b);\nthread_local !{}\n")),
            [
                (Kind::KeptMemory, "x.rs:1 Box::leak".to_string()),
                (Kind::PerThread, "x.rs:2 thread_local!".to_string()),
            ]
        );
    }

    #[test]
    fn nothing_is_found_in_clean_code_or_in_words_about_it() {
        let src = "// We do not use Box::leak, nor thread_local!.\n\
                   /// Never mem::forget a value here.\n\
                   /* ManuallyDrop? /* no */ */\n\
                   pub fn leak_count(leak: usize) -> usize { leak + 1 }\n\
                   pub fn forget() {}\n\
                   pub fn msg() -> &'static str { \"Box::leak and thread_local! are not used\" }\n\
                   pub fn raw() -> &'static str { r#\"v.leak() \"ManuallyDrop\"\"# }\n\
                   pub struct Leaky { leak: bool }\n\
                   fn f(l: &Leaky) -> bool { l.leak }\n\
                   fn thread_local() {}\n";
        assert_eq!(one("logic.rs", src), Vec::new());
        assert_eq!(short_words(&[]), "");
        assert!(long_lines(&[], false).is_empty() && long_lines(&[], true).is_empty());
    }

    /// The shape of the first Rust written for cJSON: two `Box::leak`, one
    /// `thread_local!` block (lines as in that file).
    #[test]
    fn the_first_cjson_shape() {
        let mut src = String::new();
        for n in 1..=400 {
            src.push_str(&match n {
                113 => "thread_local! {\n".to_string(),
                114 => "    static HOOKS: RefCell<Hooks> = RefCell::new(Hooks::default());\n"
                    .to_string(),
                115 => "}\n".to_string(),
                266 => "            let n: &'static CJson = Box::leak(Box::new(CJson::new()));\n"
                    .to_string(),
                356 => {
                    "            let leaked: &'static mut [u8] = Box::leak(boxed);\n".to_string()
                }
                _ => format!("// line {n}\n"),
            });
        }
        let found = one("logic.rs", &src);
        assert_eq!(
            places(&found),
            [
                (Kind::KeptMemory, "logic.rs:266 Box::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:356 Box::leak".to_string()),
                (Kind::PerThread, "logic.rs:113 thread_local!".to_string()),
            ]
        );
        assert_eq!(
            short_words(&found),
            "keeps some memory until the program ends; keeps some state per thread"
        );
        assert_eq!(
            long_lines(&found, false),
            [
                "Some memory this Rust takes may never be given back while the program runs \
                 (`Box::leak` at logic.rs:266 and `Box::leak` at logic.rs:356). C code usually \
                 gives memory back with `free`. A program that runs and ends will not notice; one \
                 that runs for hours can grow. The tool offers no revision for this yet: under \
                 its rules the Rust cannot give memory back the way C does.",
                "Some state in this Rust is kept once per thread (`thread_local!` at \
                 logic.rs:113). C keeps one copy for the whole program. With one thread there is \
                 no difference; with several, each thread sees its own.",
                "The judge compares the C and the Rust from outside, so it cannot see this.",
            ]
        );
        // With the memory grant a revision of the memory is offered: the
        // sentence that says none is gone, the rest is the same.
        let granted = long_lines(&found, true);
        assert_eq!(
            granted[0],
            "Some memory this Rust takes may never be given back while the program runs \
             (`Box::leak` at logic.rs:266 and `Box::leak` at logic.rs:356). C code usually \
             gives memory back with `free`. A program that runs and ends will not notice; one \
             that runs for hours can grow."
        );
        assert_eq!(granted[1..], long_lines(&found, false)[1..]);
        assert_eq!(found[1].long(true), found[1].long(false));
    }

    /// The shape of its revision: one `Box::leak`, one `std::mem::forget`,
    /// one `thread_local!` left.
    #[test]
    fn the_revised_cjson_shape() {
        let src = "thread_local! {\n    static ERR: Cell<usize> = Cell::new(0);\n}\n\
                   fn node() -> &'static CJson {\n\
                   // Nodes cannot be freed without unsafe: Box::leak, then reused.\n\
                   let n: &'static CJson = Box::leak(Box::new(CJson::new()));\n    n\n}\n\
                   fn give(b: Box<[u8]>) {\n    std::mem::forget(b);\n}\n";
        let found = notes(&[
            ("ffi.rs".to_string(), "pub fn f() {}\n".to_string()),
            ("logic.rs".to_string(), src.to_string()),
        ]);
        assert_eq!(
            places(&found),
            [
                (Kind::KeptMemory, "logic.rs:6 Box::leak".to_string()),
                (Kind::KeptMemory, "logic.rs:10 mem::forget".to_string()),
                (Kind::PerThread, "logic.rs:1 thread_local!".to_string()),
            ]
        );
    }

    /// Which kinds a revision can be asked for: state per thread always;
    /// memory only on a piece with the memory grant.
    #[test]
    fn memory_can_be_asked_for_only_with_the_grant() {
        assert!(Kind::PerThread.can_ask(false) && Kind::PerThread.can_ask(true));
        assert!(!Kind::KeptMemory.can_ask(false));
        assert!(Kind::KeptMemory.can_ask(true));
        let memory = notes(&[(
            "logic.rs".to_string(),
            "fn f() { Box::leak(b); }\n".to_string(),
        )]);
        let threads = notes(&[("logic.rs".to_string(), "thread_local! {}\n".to_string())]);
        assert!(!can_ask(&memory, false) && can_ask(&threads, false) && !can_ask(&[], false));
        assert!(can_ask(&memory, true) && can_ask(&threads, true) && !can_ask(&[], true));
    }

    /// The words of the revision note without the memory grant, pinned:
    /// with both kinds it asks for state per thread only, with its places,
    /// and tells the model to leave memory alone, before the closing
    /// paragraph.
    #[test]
    fn the_revision_note_asks_for_threads_and_leaves_memory_alone() {
        let found = notes(&[(
            "logic.rs".to_string(),
            "thread_local! {}\nfn f() { Box::leak(b); }\nfn g() { std::mem::forget(s); }\n"
                .to_string(),
        )]);
        let note = revision_note(&found, false).unwrap();
        assert_eq!(
            note,
            "The judge passed this Rust, but it differs from the C in ways the judge cannot \
             see, since it compares the two from outside.\n\n\
             This Rust keeps state once per thread (`thread_local!` at logic.rs:1). The C keeps \
             one copy for the whole program. Revise it so that this state is one copy shared by \
             every thread.\n\n\
             Leave the way this Rust takes, keeps and releases memory exactly as it is: do not \
             start releasing memory it keeps now.\n\n\
             Keep every output identical. Keep to every rule of the original request. If a rule \
             makes part of this impossible, do as much as the rules allow and say which rule \
             stopped which part in a comment at the top of src/logic.rs."
        );
        assert!(!note.contains("Box::leak") && !note.contains("released where"));
        assert_eq!(
            crate::attempts::note_problem(&note, crate::attempts::MAX_STEER_NOTE_BYTES, true),
            None
        );
        // State per thread alone: its paragraph alone between the two fixed
        // ones, nothing said of memory, grant or not.
        let one_kind = revision_note(&found[1..], false).unwrap();
        assert!(one_kind.contains("once per thread") && !one_kind.contains("memory"));
        assert_eq!(one_kind.matches("\n\n").count(), 2);
        assert_eq!(revision_note(&found[1..], true), Some(one_kind));
        // Memory alone, or nothing: no note.
        assert_eq!(revision_note(&found[..1], false), None);
        assert_eq!(revision_note(&[], false), None);
        assert_eq!(revision_note(&[], true), None);
    }

    /// The words of the revision note with the memory grant, pinned: the
    /// memory is asked about with its places, through the module the
    /// `[MEMORY]` section describes, and nothing tells the model to leave
    /// it alone.
    #[test]
    fn with_the_grant_the_revision_note_asks_for_the_memory_too() {
        let found = notes(&[(
            "logic.rs".to_string(),
            "thread_local! {}\nfn f() { Box::leak(b); }\nfn g() { std::mem::forget(s); }\n"
                .to_string(),
        )]);
        let memory_paragraph = "This Rust keeps memory it takes (`Box::leak` at logic.rs:2 and \
                                `mem::forget` at logic.rs:3). The C gives its memory back with \
                                `free`, and the C side of the program may release what this \
                                piece hands out, or hand it blocks to release. Revise it so \
                                that memory which crosses the C interface is taken from C's \
                                allocator and given back to it through crate::cmem, as the \
                                [MEMORY] section says, and nothing the C frees is kept.";
        let note = revision_note(&found, true).unwrap();
        assert_eq!(
            note,
            format!(
                "The judge passed this Rust, but it differs from the C in ways the judge cannot \
                 see, since it compares the two from outside.\n\n\
                 {memory_paragraph}\n\n\
                 This Rust keeps state once per thread (`thread_local!` at logic.rs:1). The C \
                 keeps one copy for the whole program. Revise it so that this state is one copy \
                 shared by every thread.\n\n\
                 Keep every output identical. Keep to every rule of the original request. If a \
                 rule makes part of this impossible, do as much as the rules allow and say which \
                 rule stopped which part in a comment at the top of src/logic.rs."
            )
        );
        assert!(!note.contains("Leave the way"), "{note}");
        assert_eq!(
            crate::attempts::note_problem(&note, crate::attempts::MAX_STEER_NOTE_BYTES, true),
            None
        );
        // Memory alone: its paragraph alone between the two fixed ones.
        let memory = revision_note(&found[..1], true).unwrap();
        assert_eq!(
            memory,
            format!(
                "{REVISION_OPENING}\n\n{memory_paragraph}\n\n{REVISION_CLOSING}",
                REVISION_OPENING = REVISION_OPENING,
                REVISION_CLOSING = REVISION_CLOSING
            )
        );
    }

    /// Why there is no revision to ask for: nothing worth knowing, or
    /// memory alone without the grant, said with why.
    #[test]
    fn no_revision_says_why() {
        for grant in [false, true] {
            assert_eq!(
                no_revision("u-x", &[], grant),
                "nothing worth knowing in u-x's Rust: there is no revision to ask for"
            );
        }
        let memory = notes(&[(
            "logic.rs".to_string(),
            "fn f() { Box::leak(b); }\n".to_string(),
        )]);
        assert_eq!(
            no_revision("u-x", &memory, false),
            "u-x's Rust keeps some memory, and the tool asks for no revision of that yet (under \
             its rules the Rust cannot give memory back the way C does): there is no revision \
             to ask for"
        );
    }

    /// The hint line: the whole Rust when every note can be asked for, the
    /// state per thread alone beside memory without the grant, the memory
    /// alone beside nothing else with it, nothing for memory alone without
    /// the grant.
    #[test]
    fn the_hint_line_promises_no_more_than_it_asks() {
        let cmd = "harness migrate u-a --steer-worth-knowing";
        let threads = notes(&[("logic.rs".to_string(), "thread_local! {}\n".to_string())]);
        let memory = notes(&[(
            "logic.rs".to_string(),
            "fn f() { Box::leak(b); }\n".to_string(),
        )]);
        let both = notes(&[(
            "logic.rs".to_string(),
            "thread_local! {}\nfn f() { Box::leak(b); }\n".to_string(),
        )]);
        let whole = "To ask a model to revise this Rust: harness migrate u-a --steer-worth-knowing";
        assert_eq!(ask_line(&threads, false, cmd).as_deref(), Some(whole));
        assert_eq!(
            ask_line(&both, false, cmd).as_deref(),
            Some(
                "To ask a model to revise the state kept per thread: harness migrate u-a \
                 --steer-worth-knowing"
            )
        );
        assert_eq!(ask_line(&memory, false, cmd), None);
        assert_eq!(ask_line(&[], false, cmd), None);
        // With the memory grant every note can be asked for.
        for n in [&threads, &memory, &both] {
            assert_eq!(ask_line(n, true, cmd).as_deref(), Some(whole));
        }
        assert_eq!(ask_line(&[], true, cmd), None);
        // The thing's words, for a line beside a note not asked for (with
        // the grant, memory given back by the Rust itself): the memory this
        // Rust keeps.
        assert!(matches!(
            Kind::KeptMemory.revise(true),
            Revise::Ask {
                thing: "memory this Rust keeps",
                ..
            }
        ));
        for grant in [false, true] {
            for n in [&threads, &memory, &both] {
                assert_eq!(
                    ask_line(n, grant, cmd).is_some(),
                    revision_note(n, grant).is_some()
                );
            }
        }
    }

    /// A file name that would make the note unsafe is shown safe; one that
    /// would make it too long is cut, and past the limit the places are
    /// left out (with both kinds asked for, on a piece with the memory
    /// grant, the cut names can still be too long).
    #[test]
    fn the_revision_note_always_fits_a_steer_note() {
        let place = |file: String, line| Place {
            file,
            line,
            what: "thread_local!".into(),
        };
        let odd = Note {
            kind: Kind::PerThread,
            places: vec![place("a\u{7}b.rs".into(), 1)],
            signals: SignalsSeen::default(),
        };
        let note = revision_note(&[odd], false).unwrap();
        assert!(note.contains("`thread_local!` at a?b.rs:1"), "{note}");
        let long = |kind| Note {
            kind,
            places: (1..=3).map(|n| place("é".repeat(400), n)).collect(),
            signals: SignalsSeen::default(),
        };
        for grant in [false, true] {
            let note =
                revision_note(&[long(Kind::KeptMemory), long(Kind::PerThread)], grant).unwrap();
            assert_eq!(
                crate::attempts::note_problem(&note, crate::attempts::MAX_STEER_NOTE_BYTES, true),
                None
            );
            assert!(note.contains("`thread_local!` at éé"), "{note}");
        }
        let wide = |kind| Note {
            kind,
            places: (1..=3)
                .map(|n| Place {
                    file: "😀".repeat(60),
                    line: n,
                    what: "😀".repeat(60),
                })
                .collect(),
            signals: SignalsSeen::default(),
        };
        let note = revision_note(&[wide(Kind::KeptMemory), wide(Kind::PerThread)], false).unwrap();
        assert_eq!(
            crate::attempts::note_problem(&note, crate::attempts::MAX_STEER_NOTE_BYTES, true),
            None
        );
        assert!(
            note.contains("This Rust keeps state once per thread (`😀"),
            "{note}"
        );
        // Both asked for: too long with every place, so the places are
        // left out and both paragraphs stay.
        let note = revision_note(&[wide(Kind::KeptMemory), wide(Kind::PerThread)], true).unwrap();
        assert_eq!(
            crate::attempts::note_problem(&note, crate::attempts::MAX_STEER_NOTE_BYTES, true),
            None
        );
        assert!(
            note.contains("This Rust keeps memory it takes. The C gives")
                && note.contains("This Rust keeps state once per thread. The C keeps"),
            "{note}"
        );
    }

    /// What a revision changed, pinned: gone, still there, new; the caution
    /// only when memory is no longer kept and nothing checked the releases.
    #[test]
    fn what_a_revision_changed_is_said_kind_by_kind() {
        let both = notes(&[(
            "logic.rs".to_string(),
            "thread_local! {}\nfn f() { Box::leak(b); }\n".to_string(),
        )]);
        let memory = notes(&[(
            "logic.rs".to_string(),
            "\n\n\nfn f() { Box::leak(b); }\n".to_string(),
        )]);
        for checked in [false, true] {
            assert_eq!(
                revision_words(&both, &memory, checked).as_deref(),
                Some(
                    "the revision no longer keeps state per thread; it still keeps some memory \
                     (`Box::leak` at logic.rs:4)"
                )
            );
            assert!(!needs_caution(&both, &memory, checked));
        }
        // Memory no longer kept, nothing checked: the caution, a sentence
        // of its own.
        assert_eq!(
            revision_words(&both, &[], false).as_deref(),
            Some(
                "the revision no longer keeps some memory; it no longer keeps state per thread. \
                 Careful: the judge does not check what happens when the program's C side frees \
                 memory this Rust handed it, and a revision that gives memory back has broken \
                 exactly there."
            )
        );
        assert!(needs_caution(&both, &[], false) && needs_caution(&memory, &[], false));
        // The same with the memory module in the new crate: the judge ran
        // its test program under a memory checker, so no caution.
        assert_eq!(
            revision_words(&both, &[], true).as_deref(),
            Some("the revision no longer keeps some memory; it no longer keeps state per thread")
        );
        assert!(!needs_caution(&both, &[], true) && !needs_caution(&memory, &[], true));
        assert_eq!(
            revision_words(&memory, &both, false).as_deref(),
            Some(
                "the revision still keeps some memory (`Box::leak` at logic.rs:2); it now keeps \
                 state per thread (`thread_local!` at logic.rs:1)"
            )
        );
        assert!(!needs_caution(&memory, &both, false) && !needs_caution(&[], &memory, false));
        assert_eq!(revision_words(&[], &[], false), None);
    }

    /// What a revision can cost: said for the kinds a revision is asked
    /// for — state per thread always, memory with the grant only.
    #[test]
    fn what_a_revision_costs_follows_what_is_asked() {
        let both = notes(&[(
            "logic.rs".to_string(),
            "thread_local! {}\nfn f() { Box::leak(b); }\n".to_string(),
        )]);
        let memory = notes(&[(
            "logic.rs".to_string(),
            "fn f() { Box::leak(b); }\n".to_string(),
        )]);
        let threads_cost = "worth weighing: one copy shared by every thread sits behind a lock, \
                            so a program that works on several threads at once can run slower \
                            with it";
        let memory_cost = "worth weighing: the compiler cannot check that each release is \
                           right; the judge runs the test program under a memory checker with \
                           the new Rust linked, which sees what that program does and no more";
        assert_eq!(costs(&both, false), vec![threads_cost]);
        assert!(costs(&memory, false).is_empty());
        assert!(costs(&[], false).is_empty());
        assert_eq!(
            costs_short(&both, false),
            vec!["with several threads at work at once, the revision can run slower"]
        );
        assert!(costs_short(&memory, false).is_empty());
        assert_eq!(every_cost(false), costs(&both, false));
        // With the memory grant: the memory's cost too, in the notes' order.
        assert_eq!(costs(&both, true), vec![memory_cost, threads_cost]);
        assert_eq!(costs(&memory, true), vec![memory_cost]);
        assert_eq!(
            costs_short(&both, true),
            vec![
                "the compiler cannot check each release; a memory checker run does, as far as \
                 the test program reaches",
                "with several threads at work at once, the revision can run slower"
            ]
        );
        assert_eq!(every_cost(true), costs(&both, true));
    }

    /// The grant as the revision rules read it: the C's allocator calls,
    /// never on the piece holding `main`; and the memory module read from a
    /// crate folder, a regular file only.
    #[test]
    fn the_grant_and_the_module_are_read_as_the_judge_reads_them() {
        use crate::facts::RefRecord;
        let mut facts = crate::Facts::default();
        facts.refs.push(RefRecord {
            from: "f".into(),
            file: "a.c".into(),
            to: "malloc".into(),
            refkind: "call".into(),
            resolved: false,
        });
        let unit = |symbols: &str| -> crate::Unit {
            toml::from_str(&format!(
                "id = \"u-x\"\nstatus = \"pending\"\nfiles = [\"a.c\"]\nsymbols = {symbols}\n"
            ))
            .unwrap()
        };
        assert!(memory_granted(&facts, &unit("[\"f\"]")));
        assert!(!memory_granted(&facts, &unit("[\"f\", \"main\"]")));
        assert!(!memory_granted(&crate::Facts::default(), &unit("[\"f\"]")));
        let dir = std::env::temp_dir().join(format!(
            "harness-core-worth-knowing-cmem-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        assert!(!crate_holds_cmem(&dir));
        std::fs::create_dir_all(dir.join("src/cmem.rs")).unwrap();
        assert!(!crate_holds_cmem(&dir), "a folder is not the module");
        std::fs::remove_dir(dir.join("src/cmem.rs")).unwrap();
        std::fs::write(dir.join("src/cmem.rs"), "// the module\n").unwrap();
        assert!(crate_holds_cmem(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn three_places_then_how_many_more() {
        let p = |line: usize| Place {
            file: "logic.rs".into(),
            line,
            what: "Box::leak".into(),
        };
        assert_eq!(places_words(&[p(1)]), "`Box::leak` at logic.rs:1");
        assert_eq!(
            places_words(&[p(1), p(2), p(3)]),
            "`Box::leak` at logic.rs:1, `Box::leak` at logic.rs:2 and `Box::leak` at logic.rs:3"
        );
        assert_eq!(
            places_words(&[p(1), p(2), p(3), p(4), p(5)]),
            "`Box::leak` at logic.rs:1, `Box::leak` at logic.rs:2, `Box::leak` at logic.rs:3 \
             and 2 more"
        );
    }

    #[test]
    fn a_crate_folder_is_read_from_its_src() {
        let dir =
            std::env::temp_dir().join(format!("harness-core-worth-knowing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/inner")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        std::fs::write(dir.join("src/lib.rs"), "mod inner;\n").unwrap();
        std::fs::write(dir.join("src/inner/mod.rs"), "\nthread_local! {}\n").unwrap();
        std::fs::write(dir.join("src/notes.txt"), "Box::leak\n").unwrap();
        std::fs::write(
            dir.join("build.rs"),
            "fn main() { Box::leak(Box::new(1)); }\n",
        )
        .unwrap();
        let found = notes_in_crate(&dir);
        assert_eq!(
            places(&found),
            [(Kind::PerThread, "inner/mod.rs:2 thread_local!".to_string())]
        );
        assert_eq!(notes_in_crate(&dir.join("nowhere")), Vec::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_harness_modules_are_never_read() {
        // What the harness writes: `cmem.rs` hands a block over with
        // `mem::forget`, and a `sys.rs` holding one too stays unread.
        let forgets = "pub fn into_raw(b: Block) { std::mem::forget(b); }\n";
        let files = [
            ("cmem.rs".to_string(), forgets.to_string()),
            ("sys.rs".to_string(), "thread_local! {}\n".to_string()),
            ("logic.rs".to_string(), "pub fn f() {}\n".to_string()),
        ];
        assert_eq!(notes(&files), Vec::new());
        // The same text in the piece's own Rust is a note, and a module of
        // that name deeper in `src/` is the piece's own.
        let own = [
            ("logic.rs".to_string(), forgets.to_string()),
            ("inner/cmem.rs".to_string(), forgets.to_string()),
        ];
        assert_eq!(
            places(&notes(&own)),
            [
                (Kind::KeptMemory, "inner/cmem.rs:1 mem::forget".to_string()),
                (Kind::KeptMemory, "logic.rs:1 mem::forget".to_string()),
            ]
        );
        // And from a crate folder.
        let dir = std::env::temp_dir().join(format!(
            "harness-core-worth-knowing-own-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/cmem.rs"), forgets).unwrap();
        std::fs::write(dir.join("src/sys.rs"), forgets).unwrap();
        std::fs::write(dir.join("src/logic.rs"), "pub fn f() {}\n").unwrap();
        assert_eq!(notes_in_crate(&dir), Vec::new());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
