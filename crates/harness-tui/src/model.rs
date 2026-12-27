//! The read model (docs/TUI-DESIGN.md §2): a [`Snapshot`] of a target's
//! ledger, built with harness-core only — the same functions the CLI renders
//! from (`status::unit_report`, `attempts::provenance`,
//! `attempts::current_binding`), so the cockpit never re-implements a hash
//! rule. Rebuilt on demand; never written.

use crate::pairs::{self, FunctionPair};
use harness_core::attempts::{self, AttemptRecord, Authorship, Provenance, Supersession};
use harness_core::error::Error;
use harness_core::facts::Facts;
use harness_core::features::{FeatureSnapshot, FeaturesNow};
use harness_core::ledger::Ledger;
use harness_core::plan::{Plan, Unit};
use harness_core::ruled_out::First;
use harness_core::status::{self, UnitReport};
use harness_core::verdict::Verdict;
use harness_core::TargetContext;
use std::path::{Path, PathBuf};

/// How fresh the fact model is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactsState {
    /// Files the scan recorded.
    pub files: usize,
    /// Of them, files whose hash no longer matches the tree.
    pub stale: usize,
    /// Those files (repo-relative, as the facts record them); a missing file
    /// counts as stale, one the scan recorded as unreadable does not while
    /// it stays so ([`harness_core::features::since_scan`]'s `changed`).
    /// Additive (the cockpit's file tree).
    pub stale_paths: Vec<String>,
}

/// `a-13c941dfff95` → `a-13c9`; samples keep their `.rN`.
pub fn short_id(id: &str) -> String {
    let (base, sample) = match id.split_once(".r") {
        Some((b, n)) => (b, format!(".r{n}")),
        None => (id, String::new()),
    };
    let cut: String = base.chars().take(6).collect();
    format!("{cut}{sample}")
}

/// Why Migrate and Modify are greyed when no provider is allowed — the
/// cockpit's own words, which the Speed advice repeats word for word
/// (docs/PERF-DESIGN.md §10 build note 30).
pub const NO_PROVIDER: &str = "no provider is allowed (start with --provider <name>)";

/// Which recorded attempt produced the unit crate (R-5), by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvenanceView {
    /// None (on a verified unit: "provenance unknown").
    None,
    /// One unassisted model attempt: the pipeline's.
    Pipeline(String),
    /// Several unassisted model attempts share the crate's digest.
    Ambiguous(Vec<String>),
    /// A steer attempt of model-only lineage (guided by a reviewer's note).
    Steered(String),
    /// A chat-requested unseeded attempt (docs/CHAT-PANE-DESIGN.md §4.2):
    /// never unassisted pipeline output.
    Chat(String),
    /// A hand edit: the matched attempt, and the human attempt at the root
    /// of its seed chain (the same id when it is the human attempt itself).
    Human {
        /// The attempt whose candidate is the crate.
        attempt: String,
        /// The human (override) attempt it descends from.
        origin: String,
    },
}

impl ProvenanceView {
    /// The id of the attempt the crate came from, when there is exactly one.
    pub fn attempt(&self) -> Option<&str> {
        match self {
            ProvenanceView::Pipeline(id)
            | ProvenanceView::Steered(id)
            | ProvenanceView::Chat(id)
            | ProvenanceView::Human { attempt: id, .. } => Some(id),
            ProvenanceView::None | ProvenanceView::Ambiguous(_) => None,
        }
    }
}

/// Who authored an attempt's candidate ([`attempts::authorship`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorshipView {
    /// An unseeded model attempt.
    Pipeline,
    /// A steer attempt of model-only lineage.
    Steered,
    /// An unseeded model attempt a chat asked for.
    Chat,
    /// A human attempt, or a steer attempt descending from the one named.
    Human(String),
}

/// One recorded migrate attempt as the cockpit shows it.
#[derive(Debug, Clone)]
pub struct AttemptView {
    /// The record.
    pub record: AttemptRecord,
    /// Made for today's inputs: bound to the CURRENT unit source AND driver
    /// (the R-5 binding — not the status summary's source-only flag), and,
    /// when it has a stored verdict that judged its Rust, judged under the
    /// exported variables the plan lists today. The one gate for Accept,
    /// "change with a note" and the Next line: a try that is not bound is
    /// never offered.
    pub bound: bool,
    /// Bound to today's source and driver, but its stored verdict judged
    /// its Rust under another list of exported variables than the plan's
    /// today (the plan gained, lost or renamed one since): not `bound`, and
    /// tagged `of an older plan` rather than `of older C`.
    pub older_plan: bool,
    /// Its stored verdict (`attempt-verdict.json`), when readable.
    pub verdict: Option<Verdict>,
    /// Its `candidate/` crate, when present.
    pub candidate: Option<PathBuf>,
    /// A human attempt's kept submission (`edit/`, holding `src/logic.rs`
    /// and `src/ffi.rs`) when the judge wrote no candidate.
    pub edit: Option<PathBuf>,
    /// The attempt a `superseded.jsonl` entry names as its successor.
    pub superseded_by: Option<String>,
    /// Who authored it, by its seed lineage.
    pub authorship: AuthorshipView,
    /// A try that ended `blocked`: the model's own reason, from the reply
    /// recorded for its last turn ([`status::blocked_words`]); `None` for
    /// every other try, or when the reply cannot be read.
    pub blocked_reason: Option<String>,
    /// Why its Rust cannot be accepted now, with the way out: it does
    /// something that waits for the person's yes
    /// ([`harness_core::allowed::does_without_a_yes`]), taken back since the
    /// try was made, say. `harness promote` refuses it with the same words.
    pub waits_for_a_yes: Option<String>,
}

impl AttemptView {
    /// A labelled human attempt.
    pub fn is_human(&self) -> bool {
        self.record.provider_kind == attempts::HUMAN_KIND
    }

    /// The last turn's result (`""` when there is none).
    pub fn last_result(&self) -> &str {
        self.record.turns.last().map_or("", |t| t.result.as_str())
    }

    /// The Rust this attempt holds: its candidate, else a human attempt's
    /// kept submission.
    pub fn crate_dir(&self) -> Option<&Path> {
        self.candidate.as_deref().or(self.edit.as_deref())
    }
}

/// The try behind a piece's Rust in use, as harness-core's
/// [`attempts::try_in_use`] finds it: what Make it faster continues
/// (docs/SPEED-BUDGET-DESIGN.md §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    /// The try a speed try is seeded from (the lowest id when several share
    /// the Rust).
    pub found: String,
    /// Every model try whose Rust is the crate, bound to today's inputs.
    pub sharing: Vec<String>,
}

/// Why no try behind a piece's Rust in use can be continued
/// ([`attempts::NoTryInUse`], by id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoInUse {
    /// Its Rust in use is a hand edit (the matched try).
    HandEdited(String),
    /// The try that made it was judged against older inputs.
    Unbound {
        /// That try.
        id: String,
        /// The piece's C changed since (else its test program did).
        source_changed: bool,
    },
    /// No recorded try made it.
    NoMatch,
}

/// One plan unit.
#[derive(Debug, Clone)]
pub struct UnitView {
    /// The plan entry.
    pub unit: Unit,
    /// `state status`'s report for it.
    pub report: UnitReport,
    /// Its attempts, in the defined order: bound first, then by base id,
    /// each base before its `.rN` samples.
    pub attempts: Vec<AttemptView>,
    /// Where its crate came from.
    pub provenance: ProvenanceView,
    /// The unit crate (`units/<id>/<rust_crate>/`), when it exists.
    pub crate_dir: Option<PathBuf>,
    /// The committed verdict (`oracle-latest.json`), when readable.
    pub verdict: Option<Verdict>,
    /// The unit crate's content digest
    /// ([`harness_core::program::crate_digest_of`]: the piece holding
    /// `main` leaves out the two files the harness writes), when it exists — what provenance and the "known code" test compare.
    /// Additive (the cockpit's file tree).
    pub crate_digest: Option<String>,
    /// Its test program (docs/COCKPIT-WRAPPER-DESIGN.md §9.4).
    pub driver: DriverState,
    /// Its driver-generation attempts (`d-…`), by id: the chat's Continue
    /// of one reads its record here.
    pub driver_attempts: Vec<AttemptRecord>,
    /// The model's own reason, when the piece stays C for lack of a test
    /// program ([`harness_core::status::no_test_possible_reason`]): what its
    /// card says under the state. `None` for every other piece.
    pub no_test_reason: Option<String>,
    /// The try that said so was answered by hand-off: the same question,
    /// asked the same way, finds its recorded answer again.
    pub no_test_by_hand_off: bool,
    /// The pieces it calls, transitively, in the plan's execution order
    /// (docs/BEYOND-LEAVES-DESIGN.md §1): what its test program and its
    /// Rust are checked with, as the program stands.
    pub callees: Vec<String>,
    /// Of them, the ones linked as their accepted Rust whose own verdict is
    /// not fresh and green (missing, out of date or red): a check of this
    /// piece ran against a callee nobody has re-checked (the live proof's
    /// first gap).
    pub stale_callees: Vec<String>,
    /// Its tries in progress, both stages, each with the request it waits
    /// on — read from the try's own record ([`harness_core::waiting`]): a
    /// stray request file never makes a piece wait or names its answer
    /// file.
    pub waiting: Vec<harness_core::waiting::WaitingTry>,
    /// Its C opens files ([`harness_core::grants::file_grant`]): its Rust may
    /// too (DECISIONS 2026-11-28), and so may a test program made for it
    /// since 2026-11-29 ([`UnitView::test_program_files`]).
    pub file_grant: bool,
    /// Its test program's recorded check also compared the files its runs
    /// left in their own folder
    /// ([`harness_core::driver::DriverValidation::looked_at_files`]): true
    /// for a file piece's test program made since test programs may open
    /// files, false for an older one, for a piece with no such record, and
    /// for every piece that opens no files.
    pub test_program_files: bool,
    /// How many small bugs planted in copies of its C its test program
    /// caught ([`harness_core::driver::MutationStats`]), from the validation
    /// record of the test program in place: only when that record is green
    /// and bound to today's C, test program and linked pieces. `None`
    /// without such a record (none, out of date, a test program written by
    /// hand) or when the record has no counts.
    pub test_program_strength: Option<harness_core::driver::MutationStats>,
    /// Whether those counts were measured the old way, before 2026-12-19
    /// ([`harness_core::driver::DriverValidation::measured_the_old_way`]:
    /// 24 bugs drawn whatever was thrown out, none planted in `#if` code).
    /// Such a record stays good; the card says what it is.
    pub test_program_measured_the_old_way: bool,
    /// Why it stays C: its C uses what the rules cannot grant
    /// ([`harness_core::grants::cannot_move_refusal`], the one sentence
    /// `harness migrate` refuses it with). `None` = it can move.
    pub cannot_move: Option<String>,
    /// Why every command that checks it, asks a model about it or accepts Rust
    /// for it refuses: it is no piece of the program
    /// ([`harness_core::program::no_piece_refusal`], their one sentence).
    pub no_piece_refusal: Option<String>,
    /// All that keeps it from moving is the person's yes
    /// ([`harness_core::allowed::waiting`]).
    pub waits_for_a_yes: bool,
    /// Why `harness verify` would not check it now, with the way out
    /// ([`harness_core::allowed::stops_a_check`]).
    pub stops_a_check: Option<String>,
    /// The try behind its Rust in use (verified or merged, with a crate):
    /// found, or why none can be continued. `None` when it has no Rust in
    /// use.
    pub in_use: Option<Result<InUse, NoInUse>>,
    /// The constant tables of its C that the harness copied into its Rust in
    /// use (the crate's `src/tables.rs`, [`tables_in`]). `None` when the
    /// crate has no such file (or no crate).
    pub tables: Option<TablesInUse>,
    /// What its Rust in use holds that its passed checks do not say
    /// ([`harness_core::worth_knowing`]): read from its crate when the
    /// project is read, for a piece accepted in Rust (verified or merged,
    /// its crate present); empty for every other piece. Never stored.
    pub worth_knowing: Vec<harness_core::worth_knowing::Note>,
    /// What the writers of its Rust and its test program in use said of
    /// them ([`harness_core::writer_notes`]), for the same pieces: their own
    /// words, safe to show.
    pub writers_said: Vec<harness_core::writer_notes::Said>,
    /// It has the memory grant as the revision rules read it
    /// ([`harness_core::worth_knowing::memory_granted`]: its C calls C's
    /// allocator, and it does not hold `main`): a revision of the memory
    /// its Rust keeps can be asked for.
    pub memory_grant: bool,
    /// For the piece holding the program's `main` only: what stands in the
    /// way of its moving, read when the project is loaded (DECISIONS
    /// 2026-12-13, "The program's start in Rust"). `None` for every other
    /// piece.
    pub program: Option<ProgramStart>,
}

/// What stands in the way of the piece holding `main`: it moves last, when
/// every other piece is in Rust and the whole-program check (its only
/// judge) is configured — the rules of `harness migrate`, read from the
/// same functions ([`harness_core::program::still_c`],
/// [`harness_core::program::whole_program_off_refusal`]) so the cockpit and
/// the command line never disagree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgramStart {
    /// The other pieces not yet accepted in Rust (blocked ones included),
    /// in the plan's execution order.
    pub still_c: Vec<String>,
    /// The core's refusal while the whole-program check is not configured
    /// (it names the way out), else `None`.
    pub check_off: Option<String>,
}

impl ProgramStart {
    /// Nothing stands in its way: it can move now.
    pub fn can_move(&self) -> bool {
        self.still_c.is_empty() && self.check_off.is_none()
    }

    /// "u-a, u-b, u-c, u-d, u-e and 3 more": the pieces still C, at most
    /// [`harness_core::program::MAX_STILL_C_NAMED`] of them named.
    pub fn still_c_named(&self) -> String {
        let max = harness_core::program::MAX_STILL_C_NAMED;
        let shown: Vec<&str> = self.still_c.iter().take(max).map(String::as_str).collect();
        match self.still_c.len().saturating_sub(max) {
            0 => shown.join(", "),
            more => format!("{} and {more} more", shown.join(", ")),
        }
    }

    /// "3 pieces are still C" (or "1 piece is"), `None` when none is.
    pub fn still_c_count(&self) -> Option<String> {
        match self.still_c.len() {
            0 => None,
            1 => Some("1 piece is still C".into()),
            n => Some(format!("{n} pieces are still C")),
        }
    }

    /// Why it cannot move now, in one short clause for a greyed item or a
    /// refused ask, or `None` when it can: "it moves last: 3 pieces are
    /// still C", else [`JUDGE_OFF`] (the core's own sentence names a
    /// configuration file and section, which the screen does not).
    pub fn why_not(&self) -> Option<String> {
        if let Some(count) = self.still_c_count() {
            return Some(format!("it moves last: {count}"));
        }
        self.check_off.as_ref().map(|_| JUDGE_OFF.to_string())
    }
}

/// Why the piece holding `main` cannot move while its judge, the
/// whole-program check, is not set up: the screen's clause.
pub const JUDGE_OFF: &str = "its judge, the whole-program check, is not set up yet";

/// The card's line for [`JUDGE_OFF`], with the way out.
pub const JUDGE_OFF_LINE: &str = "It cannot move yet: its judge, the whole-program check, is not \
                                  set up for this program. The guide's page on the judge says \
                                  how to set it up; then press g.";

/// The card's line for [`JUDGE_OFF`] in a tool the project map made: the
/// way out is the run dialog, from the Next step or the piece's menu; from
/// the menu alone while the project cannot be read (`read` is `false`),
/// when Space reads it again.
pub fn judge_off_line_mapped(tool: &str, read: bool) -> String {
    let way = if read {
        "press Space (it is also in this piece's menu)"
    } else {
        "it is in this piece's menu"
    };
    format!(
        "It cannot move yet: its judge, the whole-program check, is not set up for this \
         program. {}: {way}.",
        run_step(tool)
    )
}

/// The run step's words: "Say how t-lzg is run" (its dialog asks the
/// flags an accepted program takes, for its whole-program check).
pub fn run_step(id: &str) -> String {
    format!("Say how {} is run", harness_core::text::safe_line(id))
}

impl ProgramStart {
    /// The words for the log and the status line: how many pieces are
    /// still C, else [`JUDGE_OFF`].
    pub fn in_the_way(&self) -> String {
        self.still_c_count()
            .unwrap_or_else(|| JUDGE_OFF.to_string())
    }
}

/// What a piece's Rust in use holds of the tables the harness copied from
/// its C: how many, and how many values in all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TablesInUse {
    /// The tables.
    pub tables: usize,
    /// Their values, summed.
    pub values: usize,
}

/// The most of a crate's `src/tables.rs` the snapshot reads.
const MAX_TABLES_RS_BYTES: u64 = 16 * 1024 * 1024;

/// The tables of `crate_dir/src/tables.rs` (the harness's own file), read
/// from its `pub(crate) static NAME: [ty; N] = [` lines; `None` when there
/// is no such regular file or it cannot be read within the bound.
pub fn tables_in(crate_dir: &Path) -> Option<TablesInUse> {
    let path = crate_dir.join("src/tables.rs");
    let bytes = harness_core::ledger::read_regular(&path, MAX_TABLES_RS_BYTES).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut found = TablesInUse {
        tables: 0,
        values: 0,
    };
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("pub(crate) static ") else {
            continue;
        };
        let Some(n) = rest
            .strip_suffix("] = [")
            .and_then(|head| head.rsplit_once("; "))
            .and_then(|(_, n)| n.parse::<usize>().ok())
        else {
            continue;
        };
        found.tables += 1;
        found.values = found.values.saturating_add(n);
    }
    Some(found)
}

/// A unit's test program (its differential driver), as `harness gen-driver`
/// leaves it (docs/COCKPIT-WRAPPER-DESIGN.md §9.4): the plan's
/// `[unit.oracle]` (kind, driver, rust_crate) and the driver's validation
/// record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverState {
    /// No `[unit.oracle]` of the differential kind with a driver and a
    /// crate name, or its driver file is missing.
    None,
    /// The driver exists and the judge takes it: a generated one with a
    /// green validation of today's C and driver, or one written by hand (no
    /// validation record and no generation attempts — `migrate`'s own rule).
    Validated,
    /// A generated driver whose validation is missing, red or of other
    /// inputs: `migrate` refuses it until it is made again.
    Stale,
}

impl DriverState {
    /// Its word for the chat (`harness_unit`'s `driver`).
    pub fn word(self) -> &'static str {
        match self {
            DriverState::None => "none",
            DriverState::Validated => "validated",
            DriverState::Stale => "stale",
        }
    }
}

impl From<harness_core::test_program::TestProgramState> for DriverState {
    fn from(state: harness_core::test_program::TestProgramState) -> DriverState {
        use harness_core::test_program::TestProgramState;
        match state {
            TestProgramState::None => DriverState::None,
            TestProgramState::Ready => DriverState::Validated,
            TestProgramState::OutOfDate => DriverState::Stale,
        }
    }
}

impl UnitView {
    /// It holds the program's `main`: it moves last and has no test
    /// program (its Rust is judged as the whole program).
    pub fn program_start(&self) -> Option<&ProgramStart> {
        self.program.as_ref()
    }

    /// It is a piece of the program, not a unit the plan keeps although its
    /// C is no longer its own ([`harness_core::program::no_piece`]).
    pub fn is_piece(&self) -> bool {
        self.report.no_piece.is_none()
    }

    /// Its Rust is the next step: its test program is ready, or it is the
    /// piece holding `main`, which needs none.
    pub fn rust_next(&self) -> bool {
        self.driver == DriverState::Validated || self.program.is_some()
    }

    /// It stays C for lack of a test program
    /// ([`harness_core::status::no_test_possible`], as its report says it)
    /// and has none today: asked for one, the model answered that none can
    /// check it.
    pub fn no_test_possible(&self) -> bool {
        self.report.no_test_possible && self.driver == DriverState::None
    }

    /// The unfinished try `a` goes on: it waits for an answer, or its answer
    /// for the judge. One whose kept answer is of C that was changed since
    /// does not ([`harness_core::waiting::waiting_of`]).
    pub fn goes_on(&self, a: &AttemptView) -> bool {
        a.record.outcome == "in-progress" && self.waiting.iter().any(|w| w.record.id == a.record.id)
    }

    /// What became of the question or the answer of its try `id`, when it
    /// never finished and nothing waits for it
    /// ([`harness_core::status::UnitReport::tries_left`]).
    pub fn left(&self, id: &str) -> Option<&str> {
        let left = self.report.tries_left.iter().find(|t| t.attempt == id)?;
        Some(&left.words)
    }

    /// Whether `a` is a try at the C the plan has the piece at.
    pub fn of_todays_c(&self, a: &AttemptView) -> bool {
        a.record.unit_source == self.unit.source_hash
    }

    /// A new test program is what it needs next, not the one in place
    /// measured again.
    fn new_test_program_next(&self) -> bool {
        self.driver != DriverState::Validated && self.comes_first() != Some(First::Measure)
    }

    /// The waiting tries it goes no further before
    /// ([`harness_core::waiting::WaitingTry::holds_up`], the rule `harness
    /// run` goes by): not a question about a test program that counts today.
    pub fn held_up_by(&self) -> impl Iterator<Item = &harness_core::waiting::WaitingTry> {
        let new_one = self.new_test_program_next();
        self.waiting.iter().filter(move |w| w.holds_up(new_one))
    }

    /// It waits for the judge alone: every try it goes no further before has
    /// its answer, kept until the judge can judge it, and no question is open.
    pub fn only_kept(&self) -> bool {
        let mut waiting = self.held_up_by().peekable();
        waiting.peek().is_some() && waiting.all(|w| w.not_judged.is_some())
    }

    /// Its Rust came from a steered try whose note the harness wrote from
    /// the Speed measurement ([`harness_core::attempts::speed_note_by`]):
    /// its words read "(made faster)" where a hand-noted try's read
    /// "(steered)".
    pub fn made_faster(&self) -> bool {
        match &self.provenance {
            ProvenanceView::Steered(id) => self
                .attempt(id)
                .is_some_and(|a| harness_core::attempts::speed_note_by(&a.record)),
            _ => false,
        }
    }

    /// The attempt with `id`.
    pub fn attempt(&self, id: &str) -> Option<&AttemptView> {
        self.attempts.iter().find(|a| a.record.id == id)
    }

    /// Its tries as a person lists them, newest first (fix 8 of the
    /// newcomer walk): by the order their records say they were made in
    /// ([`AttemptRecord::began`]). Among those from before that was kept, the
    /// ones made for today's C first, then a try made from another
    /// ([`AttemptRecord::seeded_from`]), or one that superseded another,
    /// before it, then the later sample, then by id. Never by a file's time,
    /// which a copy of the project changes: what a card says of the last try
    /// goes by this order.
    pub fn tries_newest_first(&self) -> Vec<&AttemptView> {
        // A try's generation: one past the try it was made from and past
        // every try it superseded — both came before it. Relaxed at most
        // once per try, so a cycle in damaged records cannot loop.
        let n = self.attempts.len();
        let mut gen = vec![0usize; n];
        let index = |id: &str| self.attempts.iter().position(|a| a.record.id == id);
        for _ in 0..n {
            let mut changed = false;
            for (i, a) in self.attempts.iter().enumerate() {
                let mut g = gen[i];
                if let Some(s) = a.record.seeded_from.as_deref().and_then(index) {
                    g = g.max(gen[s] + 1);
                }
                for (j, b) in self.attempts.iter().enumerate() {
                    if b.superseded_by.as_deref() == Some(a.record.id.as_str()) {
                        g = g.max(gen[j] + 1);
                    }
                }
                if g != gen[i] && g <= n {
                    gen[i] = g;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut out: Vec<(&AttemptView, usize)> = self.attempts.iter().zip(gen).collect();
        out.sort_by_key(|(a, generation)| {
            let id = a.record.id.clone();
            let sample = attempts::sample_of(&id);
            std::cmp::Reverse((a.record.began, a.bound, *generation, sample, id))
        });
        out.into_iter().map(|(a, _)| a).collect()
    }

    /// The refusal when `id` names no try of this piece (a chat named one
    /// it does not have — not one that was there and is gone): its tries by
    /// their short ids, in the order the screen lists them.
    pub fn no_such_try(&self, id: &str) -> String {
        let piece = &self.unit.id;
        if self.attempts.is_empty() {
            return format!("{piece} has no tries yet");
        }
        let tries: Vec<String> = self
            .attempts
            .iter()
            .map(|a| short_id(&a.record.id))
            .collect();
        format!("{piece} has no try {id} — its tries: {}", tries.join(", "))
    }

    /// The full id of the try a chat named: `id` itself when it is one of
    /// this piece's tries (or test-program tries), else the one try whose
    /// id starts with it — the screen shows short ids (`a-7ce6`), so a chat
    /// asked about one may pass it. `None` when no try or more than one
    /// starts with it.
    pub fn full_attempt_id(&self, id: &str) -> Option<&str> {
        let mut ids = self
            .attempts
            .iter()
            .map(|a| a.record.id.as_str())
            .chain(self.driver_attempts.iter().map(|r| r.id.as_str()));
        if let Some(exact) = ids.clone().find(|have| *have == id) {
            return Some(exact);
        }
        // A prefix shorter than the screen's short id names nothing.
        if id.len() < 6 {
            return None;
        }
        let first = ids.find(|have| have.starts_with(id))?;
        ids.all(|have| !have.starts_with(id)).then_some(first)
    }

    /// The driver-generation attempt with `id`.
    pub fn driver_attempt(&self, id: &str) -> Option<&AttemptRecord> {
        self.driver_attempts.iter().find(|r| r.id == id)
    }

    /// The tries whose Rust is the piece's Rust in use (the one a new try
    /// is seeded from first): empty when none can be continued.
    pub fn in_use_tries(&self) -> Vec<&str> {
        match &self.in_use {
            Some(Ok(u)) => std::iter::once(u.found.as_str())
                .chain(
                    u.sharing
                        .iter()
                        .map(String::as_str)
                        .filter(|s| *s != u.found),
                )
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Its test program's check counts, and is a note that it could not be
    /// measured ([`harness_core::test_program::Unmeasured::is_a_note`]).
    pub fn is_noted(&self) -> bool {
        (self.report.test_program_unmeasured.as_ref()).is_some_and(|u| u.is_a_note())
    }

    /// What comes before any other Rust of it, as an act of the screen,
    /// while its test program judges none (the one rule the commands refuse
    /// by, [`harness_core::status::UnitReport::judges_no_new_rust`]).
    pub fn before_new_rust(&self) -> Option<&'static str> {
        Some(match self.comes_first()? {
            First::NewTestProgram => "Make the test program again",
            First::Measure => "Measure its test program again",
            First::Person => "see its card (i)",
        })
    }

    /// [`Self::before_new_rust`], as the one rule `harness run` goes by too
    /// ([`harness_core::ruled_out::Leaning::comes_first`]).
    pub fn comes_first(&self) -> Option<First> {
        self.report.judges_no_new_rust()?;
        let in_rust = harness_core::allowed::in_rust(&self.unit);
        Some(match &self.report.test_program_leaning {
            Some(l) => l.comes_first(in_rust),
            // A note that nobody could measure it: only of a piece in Rust.
            None => First::Measure,
        })
    }

    /// Why no other Rust can be made or accepted for it, and what to do
    /// first ([`Self::before_new_rust`]), in the screen's words.
    pub fn no_new_rust(&self) -> Option<String> {
        let first = self.before_new_rust()?;
        let why = match self.is_noted() {
            true => crate::files::NOT_MEASURED,
            false => "its test program is out of date",
        };
        let stays = match harness_core::allowed::in_rust(&self.unit) {
            true => ", so its Rust stays as it is",
            false => "",
        };
        Some(format!("{why}{stays} — {first} first"))
    }

    /// A try seeded from the Rust in use: a new round over it.
    fn over_in_use(&self, a: &AttemptView) -> bool {
        a.record
            .seeded_from
            .as_deref()
            .is_some_and(|s| self.in_use_tries().contains(&s))
    }

    /// The green try waiting on a piece that already has Rust in use: a
    /// finished green try, bound to today's inputs, not in use, whose Rust
    /// waits for no yes, seeded from the try in use — a speed try first (docs/SPEED-BUDGET-DESIGN.md §4).
    /// None while no other Rust can be accepted ([`Self::no_new_rust`]).
    pub fn changed_try(&self) -> Option<&AttemptView> {
        if self.no_new_rust().is_some() {
            return None;
        }
        let mut found: Vec<&AttemptView> = self
            .attempts
            .iter()
            .filter(|a| {
                a.record.outcome == "green"
                    && a.last_result() == "green"
                    && a.bound
                    && !a.record.promoted
                    && a.waits_for_a_yes.is_none()
                    && self.over_in_use(a)
            })
            .collect();
        found.sort_by_key(|a| !attempts::speed_note_by(&a.record));
        found.first().copied()
    }

    /// The last round to make it faster failed: a finished speed try over
    /// the Rust in use that did not come back green, with no green one
    /// waiting and none in progress — the one shown (the first listed).
    pub fn failed_speed_try(&self) -> Option<&AttemptView> {
        let speed = |a: &&AttemptView| attempts::speed_note_by(&a.record) && self.over_in_use(a);
        if self.changed_try().is_some()
            || self.no_new_rust().is_some()
            || self
                .attempts
                .iter()
                .filter(speed)
                .any(|a| a.record.outcome == "in-progress")
        {
            return None;
        }
        self.attempts
            .iter()
            .filter(speed)
            .find(|a| a.record.outcome != "green")
    }

    /// A try that was accepted and has been replaced since: an earlier Rust
    /// of this piece (its accepted mark stays on its record). Only said
    /// while the Rust in use is one the harness recorded.
    pub fn earlier_rust(&self, a: &AttemptView) -> bool {
        let known = matches!(
            self.in_use,
            Some(Ok(_)) | Some(Err(NoInUse::HandEdited(_))) | Some(Err(NoInUse::Unbound { .. }))
        );
        known
            && a.record.promoted
            && !self.in_use_tries().contains(&a.record.id.as_str())
            && self
                .crate_digest
                .as_deref()
                .is_some_and(|d| a.record.candidate_digest != d)
    }
}

/// A target's ledger, read.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The target root.
    pub root: PathBuf,
    /// The target's ledger folder (`migration/`, or a mapped tool's
    /// `migration/tools/<id>/`).
    pub ledger_dir: PathBuf,
    /// The fact model, when `harness scan` has run.
    pub facts: Option<Facts>,
    /// Its freshness.
    pub facts_state: Option<FactsState>,
    /// Files a scan would record otherwise that are not changed records: a
    /// C file the facts lack (a folder target's walk or a file-list
    /// target's list finds it), or a file-list target's recorded one whose
    /// includes now land elsewhere
    /// ([`harness_core::features::since_scan`]'s `unrecorded`). Never
    /// counted as changed: [`Snapshot::since_scan`] counts them.
    pub unrecorded: Vec<String>,
    /// The plan's units, in plan order (empty without facts or a plan).
    pub units: Vec<UnitView>,
    /// Why there are no units, when there are none.
    pub note: Option<String>,
    /// The person's features, read once per load (docs/FEATURES-DESIGN.md
    /// §2.2, §8.1): a bad file is a value, never a failed read.
    pub features: FeatureSnapshot,
    /// Today's feature digests (`None` without a features file).
    pub features_now: Option<FeaturesNow>,
    /// `[target]` as configured: the run name and the form — the folder
    /// (`source_dir`) or the listed files.
    pub target: harness_core::config::TargetSection,
    /// The file name the program runs under in a scenario.
    pub program_name: String,
    /// perf's files and today's inputs (docs/PERF-DESIGN.md §3.11).
    pub perf: crate::perfread::PerfRead,
    /// A mapped tool's "project changed" notice, in words
    /// (docs/PROJECT-MAP-DESIGN.md §3.7): a notice, never staleness.
    pub project_notice: Option<String>,
    /// The real-inputs check: its report, whether it is up to date, and
    /// whether it can run ([`crate::inputs::read`]).
    pub inputs: crate::inputs::InputsRead,
    /// The finished program written to a folder of its own: where, and
    /// whether that folder is up to date ([`crate::rust_program::read`]).
    pub rust_program: crate::rust_program::ProgramRead,
    /// What the project's own tests found ([`crate::own_tests::read`]).
    pub own_tests: crate::own_tests::OwnTestsRead,
}

impl Snapshot {
    /// Read the ledger of the target at `target`.
    pub fn load(target: &Path) -> Result<Snapshot, Error> {
        Snapshot::open(target, None)
    }

    /// The target's ledger.
    pub fn ledger(&self) -> Ledger {
        Ledger::at(&self.root, &self.ledger_dir)
    }

    /// What holds the write of the finished program back today
    /// ([`status::holds_the_write_back`]), the real inputs' report read only
    /// where it tells how the program does here and now
    /// ([`crate::inputs::InputsRead::fresh`]).
    pub fn held_back(&self) -> Vec<status::HeldBack> {
        status::holds_the_write_back(self.inputs.fresh(), &self.own_tests.own)
    }

    /// The ledger folder relative to the root, `/`-joined (`migration`, or
    /// `migration/tools/<id>`), for the words that name its files.
    pub fn ledger_rel(&self) -> String {
        match self.ledger_dir.strip_prefix(&self.root) {
            Ok(rel) => rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/"),
            Err(_) => harness_core::ledger::MIGRATION_DIR.to_string(),
        }
    }

    /// `harness <cmd>` as a hint for this target spells it: with `--tool`
    /// when a mapped tool is open (and `--target` when the cockpit was
    /// started on another folder), so it runs as printed.
    pub fn hint(&self, cmd: &str) -> String {
        harness_core::runtime_view::command_line_for(cmd, &self.ledger_rel())
    }

    /// Read the ledger of the target `--target <target> [--tool <tool>]`
    /// names, either form.
    pub fn open(target: &Path, tool: Option<&str>) -> Result<Snapshot, Error> {
        let ctx = TargetContext::open(target, tool)?;
        let ledger = Ledger::of(&ctx);
        let features = FeatureSnapshot::load(&ctx);
        let now = crate::own_tests::PiecesNow::new();
        let inputs = crate::inputs::read(&ctx, &ledger, &features, &now);
        let own_tests = crate::own_tests::read(&ctx, &ledger, &now);
        let mut snapshot = Snapshot {
            root: ctx.root.clone(),
            ledger_dir: ctx.ledger.clone(),
            facts: None,
            facts_state: None,
            unrecorded: Vec::new(),
            units: Vec::new(),
            note: None,
            features,
            features_now: None,
            target: ctx.config.target.clone(),
            program_name: harness_core::features::program_name(&ctx.config),
            perf: crate::perfread::PerfRead::default(),
            project_notice: harness_core::ledger::project_changed_notice(&ctx),
            inputs,
            rust_program: crate::rust_program::read(&ctx),
            own_tests,
        };
        // perf's files: the live lock holder read here (as `unit_report`
        // does) — while a perf run holds it no input is hashed.
        let holder = status::live_holder(&ledger).ok().flatten();
        let holder_command = holder.as_ref().map(|h| h.command.clone());
        let perf_units: Vec<(String, Option<String>)> = Plan::load(&ledger.plan_path())
            .map(|p| {
                p.units
                    .iter()
                    .map(|u| {
                        (
                            u.id.clone(),
                            u.oracle_param_str("rust_crate").map(str::to_string),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        snapshot.perf = crate::perfread::read(&ledger, &perf_units, holder_command.as_deref());
        let facts = match Facts::load(&ledger.facts_path()) {
            Ok(f) => f,
            Err(e) if e.is_not_found() => {
                snapshot.note = Some(format!("no facts — run `{}`", snapshot.hint("scan")));
                return Ok(snapshot);
            }
            Err(e) => return Err(e),
        };
        // The command line's own rule (one function for both sides).
        let since = harness_core::features::since_scan(&ctx, &facts);
        snapshot.unrecorded = since.unrecorded;
        snapshot.facts_state = Some(FactsState {
            files: facts.files.len(),
            stale: since.changed.len(),
            stale_paths: since.changed,
        });
        let has_workloads = !matches!(
            snapshot.perf.workloads,
            Ok(harness_core::perf::workloads::WorkloadsState::NoFile)
        );
        let plan = match Plan::load(&ledger.plan_path()) {
            Ok(p) => p,
            Err(e) if e.is_not_found() => {
                // The C alone is measured from day one, before a plan
                // (docs/PERF-DESIGN.md §3.6): its rows are judged too.
                if has_workloads {
                    snapshot.perf.program_now =
                        Some(harness_core::features::program_digest_now(&ctx, &facts));
                }
                snapshot.note = Some(no_plan(&snapshot.ledger_rel()));
                snapshot.facts = Some(facts);
                return Ok(snapshot);
            }
            Err(e) => return Err(e),
        };
        let now = FeaturesNow::compute(&ctx, &facts, &snapshot.features);
        // One look-up of the plan for every piece: each id found, the order
        // worked out and each piece's digest hashed once per reading.
        let lookup = harness_core::deps::Lookup::new(&plan);
        for unit in &plan.units {
            snapshot.units.push(unit_view(
                &ctx,
                &ledger,
                &facts,
                &lookup,
                unit,
                now.as_ref(),
            )?);
        }
        link_callees(&lookup, &mut snapshot.units);
        // The program's digest for perf's currency: the features' when
        // computed, else hashed here — only with a workloads file.
        if has_workloads {
            snapshot.perf.program_now = Some(match &now {
                Some(n) => n.program.clone(),
                None => harness_core::features::program_digest_now(&ctx, &facts),
            });
        }
        snapshot.features_now = now;
        snapshot.facts = Some(facts);
        Ok(snapshot)
    }

    /// The unit with `id`.
    pub fn unit(&self, id: &str) -> Option<&UnitView> {
        self.units.iter().find(|u| u.unit.id == id)
    }

    /// The function pairs of `unit` against `crate_dir` (the unit crate, or
    /// an attempt's `candidate/`).
    pub fn pairs(&self, unit: &UnitView, crate_dir: Option<&Path>) -> Vec<FunctionPair> {
        match &self.facts {
            Some(facts) => pairs::pairs(&self.root, facts, &unit.unit, crate_dir),
            None => Vec::new(),
        }
    }
}

/// Each unit's callees and, of them, the accepted ones whose own verdict
/// is not fresh and green ([`UnitView::stale_callees`]). A plan whose
/// order cannot be computed leaves both empty.
fn link_callees(lookup: &harness_core::deps::Lookup<'_>, units: &mut [UnitView]) {
    let lists: Vec<Vec<String>> = lookup
        .plan()
        .units
        .iter()
        .map(|u| {
            harness_core::deps::transitive_in(lookup, u)
                .map(|deps| deps.into_iter().map(|d| d.id.clone()).collect())
                .unwrap_or_default()
        })
        .collect();
    let unsure: std::collections::HashSet<String> = units
        .iter()
        .filter(|u| {
            matches!(u.report.status.as_str(), "verified" | "merged")
                && u.crate_dir.is_some()
                && !u.report.fresh_green()
        })
        .map(|u| u.unit.id.clone())
        .collect();
    for (view, list) in units.iter_mut().zip(lists) {
        view.stale_callees = list
            .iter()
            .filter(|id| unsure.contains(id.as_str()))
            .cloned()
            .collect();
        view.callees = list;
    }
}

/// What the scan is behind on, as the cockpit counts it
/// ([`Snapshot::since_scan`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SinceScan {
    /// Files the scan recorded that changed or are gone since — with those
    /// whose bytes are the same but whose includes now land elsewhere.
    pub changed: usize,
    /// Files the scan has never seen that a scan would add, as the core's
    /// rule finds them.
    pub new: usize,
}

impl SinceScan {
    /// Both, counted: 0 is a scan that is current.
    pub fn total(self) -> usize {
        self.changed + self.new
    }
}

impl Snapshot {
    /// What the scan is behind on (`None` before any scan): the core's rule
    /// alone (the command line's count,
    /// [`harness_core::features::since_scan`]), for a folder project as for
    /// a file-list one — the cockpit keeps no count of its own.
    pub fn since_scan(&self) -> Option<SinceScan> {
        let state = self.facts_state.as_ref()?;
        let recorded: std::collections::BTreeSet<&str> = self
            .facts
            .as_ref()
            .map(|f| f.files.iter().map(|r| r.path.as_str()).collect())
            .unwrap_or_default();
        let seen = self
            .unrecorded
            .iter()
            .filter(|p| recorded.contains(p.as_str()))
            .count();
        Some(SinceScan {
            changed: state.stale + seen,
            new: self.unrecorded.len() - seen,
        })
    }
}

impl Snapshot {
    /// How many pieces the program has: every unit of the plan but those
    /// whose C is no longer their own ([`UnitView::is_piece`]).
    pub fn piece_count(&self) -> usize {
        self.units.iter().filter(|u| u.is_piece()).count()
    }

    /// The pieces of the program as it stands, counted as `harness state
    /// status` counts them ([`harness_core::status::program_line`]).
    pub fn counted(&self) -> harness_core::build_to::Pieces {
        let counts = |u: &&UnitView| {
            harness_core::status::counts_as_piece(&u.unit, u.report.no_test_possible)
        };
        let of = self.units.iter().filter(counts).count();
        harness_core::build_to::Pieces {
            in_rust: self.inputs.in_rust,
            of,
            stay_c: self.piece_count().saturating_sub(of),
        }
    }

    /// The units' indices in the plan's execution order (leaves first), the
    /// plan's own order when it cannot be computed.
    pub fn execution_order(&self) -> Vec<usize> {
        let plan = Plan {
            schema_version: 1,
            target: String::new(),
            units: self.units.iter().map(|u| u.unit.clone()).collect(),
        };
        // Each id to its first index, as a walk of the units finds it.
        let mut index: std::collections::HashMap<&str, usize> =
            std::collections::HashMap::with_capacity(self.units.len());
        for (i, v) in self.units.iter().enumerate() {
            index.entry(v.unit.id.as_str()).or_insert(i);
        }
        match plan.execution_order() {
            Ok(order) => order
                .iter()
                .filter_map(|u| index.get(u.id.as_str()).copied())
                .collect(),
            Err(_) => (0..self.units.len()).collect(),
        }
    }
}

/// [`Snapshot::note`] when the plan file does not exist, for the ledger at
/// `ledger_rel`: the command spelled for its tool.
pub fn no_plan(ledger_rel: &str) -> String {
    format!(
        "no plan — run `{}`",
        harness_core::runtime_view::command_line_for("plan", ledger_rel)
    )
}

/// `(base id, sample number)`: `<base>` is sample 1, `<base>.r<N>` sample N.
fn sample_key(id: &str) -> (&str, u32) {
    match id.rsplit_once(".r") {
        Some((base, n)) => match n.parse::<u32>() {
            Ok(n) if n >= 2 => (base, n),
            _ => (id, 1),
        },
        None => (id, 1),
    }
}

fn unit_view(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    lookup: &harness_core::deps::Lookup<'_>,
    unit: &Unit,
    features: Option<&FeaturesNow>,
) -> Result<UnitView, Error> {
    let plan = lookup.plan();
    let report = status::unit_report_in(ctx, ledger, facts, lookup, unit, features)?;
    let records = attempts::load_unit_attempts(ledger, &unit.id)?;
    // A source or driver deleted since the scan binds nothing — as `state
    // status` reads it ("unreadable") — rather than making the whole ledger
    // unreadable: the cockpit shows the file missing. (With the source
    // unbound no attempt is bound whatever the driver's hash, so both are
    // set alike.)
    let now = harness_core::test_program::Now::read(ctx, facts, lookup, unit)?;
    let (unit_source, driver) = (now.unit_source.clone(), now.driver.clone());
    let crate_digest = attempts::unit_crate_digest(ledger, unit)?;
    let authorship = |r: &AttemptRecord| match attempts::authorship(&records, r) {
        Authorship::Pipeline => AuthorshipView::Pipeline,
        Authorship::Steered => AuthorshipView::Steered,
        Authorship::Chat => AuthorshipView::Chat,
        Authorship::Human(origin) => AuthorshipView::Human(origin.id.clone()),
    };
    let provenance =
        match attempts::provenance(&records, &unit_source, &driver, crate_digest.as_deref()) {
            Provenance::None => ProvenanceView::None,
            Provenance::Pipeline(r) => ProvenanceView::Pipeline(r.id.clone()),
            Provenance::Steered(r) => ProvenanceView::Steered(r.id.clone()),
            Provenance::Chat(r) => ProvenanceView::Chat(r.id.clone()),
            Provenance::Human(r) => ProvenanceView::Human {
                attempt: r.id.clone(),
                origin: match authorship(r) {
                    AuthorshipView::Human(origin) => origin,
                    _ => r.id.clone(),
                },
            },
            Provenance::Ambiguous(rs) => {
                ProvenanceView::Ambiguous(rs.iter().map(|r| r.id.clone()).collect())
            }
        };
    // The try behind the Rust in use, by harness-core's rule (what
    // `harness migrate --steer-speed` seeds from).
    let in_use = crate_digest
        .as_deref()
        .filter(|_| matches!(report.status.as_str(), "verified" | "merged"))
        .map(
            |digest| match attempts::try_in_use(&records, &unit_source, &driver, digest) {
                Ok(t) => Ok(InUse {
                    found: t.found.id.clone(),
                    sharing: t.sharing.iter().map(|r| r.id.clone()).collect(),
                }),
                Err(attempts::NoTryInUse::HandEdited(r)) => Err(NoInUse::HandEdited(r.id.clone())),
                Err(attempts::NoTryInUse::Unbound { id, source_changed }) => {
                    Err(NoInUse::Unbound {
                        id: id.to_string(),
                        source_changed,
                    })
                }
                Err(attempts::NoTryInUse::NoMatch) => Err(NoInUse::NoMatch),
            },
        );
    let authored: Vec<AuthorshipView> = records.iter().map(authorship).collect();
    // A malformed superseded.jsonl is shown as absent here; `bench check`
    // reports it.
    let supersessions: Vec<Supersession> =
        attempts::load_supersessions(ledger, &unit.id).unwrap_or_default();
    let mut views: Vec<AttemptView> = records
        .into_iter()
        .zip(authored)
        .map(|(record, authorship)| {
            let dir = attempts::attempt_dir(ledger, &unit.id, &record.id);
            let candidate = dir.join("candidate");
            let edit = dir.join(attempts::HUMAN_EDIT_DIR);
            let verdict = Verdict::load(&dir.join("attempt-verdict.json")).ok();
            // Judged before the plan gave the piece another list of exported
            // variables: green then says nothing of a variable it never
            // looked at (a try with no stored verdict keeps the old rule).
            let older_plan = verdict
                .as_ref()
                .is_some_and(|v| v.inputs.exports_differ(&unit.variables));
            let same_inputs = record.unit_source == unit_source && record.driver == driver;
            AttemptView {
                waits_for_a_yes: harness_core::allowed::does_without_a_yes(
                    facts,
                    unit,
                    &candidate,
                    |c| harness_core::runtime_view::command_line(c, ctx.tool.as_deref()),
                ),
                bound: same_inputs && !older_plan,
                older_plan: same_inputs && older_plan,
                verdict,
                candidate: candidate.join("Cargo.toml").is_file().then_some(candidate),
                edit: (record.provider_kind == attempts::HUMAN_KIND
                    && edit.join("src/logic.rs").is_file())
                .then_some(edit),
                superseded_by: supersessions
                    .iter()
                    .find(|s| s.stage == "migrate" && s.attempt == record.id)
                    .map(|s| s.superseded_by.clone()),
                authorship,
                blocked_reason: (record.outcome == "blocked")
                    .then(|| {
                        let key = &record.turns.last()?.request_key;
                        let dir = harness_core::waiting::traces_dir(ledger, &record);
                        let (_, reply) = harness_core::traces::load_recorded(&dir, key).ok()?;
                        status::blocked_words(&reply.text)
                    })
                    .flatten(),
                record,
            }
        })
        .collect();
    views.sort_by(|a, b| {
        let (ab, an) = sample_key(&a.record.id);
        let (bb, bn) = sample_key(&b.record.id);
        (!a.bound, ab, an).cmp(&(!b.bound, bb, bn))
    });
    let crate_dir = unit
        .oracle_param_str("rust_crate")
        .map(|name| ledger.unit_dir(&unit.id).join(name))
        .filter(|dir| dir.join("Cargo.toml").is_file());
    // A driver attempt that cannot be read is not shown, as a malformed
    // superseded.jsonl is not: `bench check` reports it.
    let driver_attempts = attempts::load_unit_driver_attempts(ledger, &unit.id).unwrap_or_default();
    let records: Vec<AttemptRecord> = views.iter().map(|a| a.record.clone()).collect();
    let accepted = matches!(
        unit.status,
        harness_core::UnitStatus::Verified | harness_core::UnitStatus::Merged
    );
    let writers_said = match accepted {
        true => harness_core::writer_notes::of_what_is_in_use(
            (&records, crate_digest.as_deref()),
            (&driver_attempts, Some(&driver)),
        ),
        false => Vec::new(),
    };
    let today = (unit_source.as_str(), driver.as_str());
    let waiting = harness_core::waiting::waiting_of(ledger, &records, &driver_attempts, today);
    let no_test_by_hand_off = report.no_test_possible
        && harness_core::status::newest_on_todays_c(unit, &driver_attempts)
            .is_some_and(|said| said.provider_kind == attempts::EXTERNAL_KIND);
    let no_test_reason = report
        .no_test_possible
        .then(|| harness_core::status::no_test_possible_reason(ledger, unit))
        .flatten();
    // The test program's record, read once: what judges whether the test
    // program in place is ready, whether it looked at files, and how many
    // planted bugs it caught.
    let validation =
        harness_core::driver::DriverValidation::load(&ledger.driver_validation_path(&unit.id)).ok();
    // The one answer everyone asks: the command line's too.
    let driver_now: DriverState = harness_core::test_program::check(
        ledger,
        unit,
        &now,
        validation.as_ref(),
        ctx.tool.as_deref(),
    )
    .state
    .into();
    // Its planted-bug counts only when the record is that of the test
    // program in place: green and bound to today's C, test program and
    // linked pieces (never an older or a merely recorded one).
    let in_place = validation
        .as_ref()
        .filter(|v| driver_now == DriverState::Validated && v.green && now.describes(v));
    let test_program_strength = in_place.and_then(|v| v.mutation.clone());
    let test_program_measured_the_old_way = in_place.is_some_and(|v| v.measured_the_old_way());
    Ok(UnitView {
        unit: unit.clone(),
        report,
        attempts: views,
        provenance,
        crate_dir: crate_dir.clone(),
        verdict: Verdict::load(&ledger.verdict_latest_path(&unit.id)).ok(),
        crate_digest,
        driver: driver_now,
        test_program_strength,
        test_program_measured_the_old_way,
        callees: Vec::new(),
        stale_callees: Vec::new(),
        driver_attempts,
        waiting,
        no_test_reason,
        no_test_by_hand_off,
        file_grant: harness_core::grants::file_grant(facts, unit),
        test_program_files: validation.as_ref().is_some_and(|v| v.looked_at_files()),
        cannot_move: harness_core::grants::cannot_move_refusal_in(facts, unit, ctx.tool.as_deref()),
        no_piece_refusal: harness_core::program::no_piece_refusal(ctx, facts, plan, unit),
        stops_a_check: harness_core::allowed::stops_a_check(
            &ctx.root,
            ledger,
            facts,
            unit,
            |c| harness_core::runtime_view::command_line(c, ctx.tool.as_deref()),
            |c| harness_core::runtime_view::command_line(c, ctx.tool.as_deref()),
        )
        .map(|stops| stops.why),
        waits_for_a_yes: harness_core::program::no_piece(Some(facts), plan, unit).is_none()
            && !harness_core::allowed::waiting(facts, unit).is_empty()
            && harness_core::grants::held_whatever_is_allowed(facts, unit).is_none(),
        in_use,
        tables: crate_dir.as_deref().and_then(tables_in),
        writers_said,
        worth_knowing: crate_dir
            .as_deref()
            .filter(|_| accepted)
            .map(|dir| {
                use harness_core::worth_knowing::{notes_in_crate, with_signals_seen, SignalsSeen};
                let verdict = Verdict::load(&ledger.verdict_latest_path(&unit.id)).ok();
                with_signals_seen(notes_in_crate(dir), SignalsSeen::of(unit, verdict.as_ref()))
            })
            .unwrap_or_default(),
        memory_grant: harness_core::worth_knowing::memory_granted(facts, unit),
        program: if unit.holds_main()
            && harness_core::program::no_piece(Some(facts), plan, unit).is_none()
        {
            Some(ProgramStart {
                still_c: harness_core::program::still_c(ledger, plan, unit)?,
                check_off: harness_core::program::whole_program_off_refusal(ctx, &unit.id),
            })
        } else {
            None
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairs::{CSide, RustNote};

    fn repo() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_read_scalefactors_case_reads_as_the_ledger_says() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let root =
            repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib");
        let snap = Snapshot::load(&root).unwrap();
        assert_eq!(snap.facts_state.as_ref().unwrap().stale, 0);
        let unit = snap.unit("u-lib").expect("u-lib");
        assert_eq!(
            unit.provenance,
            ProvenanceView::Pipeline("a-13c941dfff95".into())
        );
        let old = unit
            .attempt("a-28d8ddc411f9")
            .expect("the superseded attempt");
        assert_eq!(old.superseded_by.as_deref(), Some("a-13c941dfff95"));
        // Bound attempts first.
        let first_unbound = unit.attempts.iter().position(|a| !a.bound);
        if let Some(i) = first_unbound {
            assert!(unit.attempts[i..].iter().all(|a| !a.bound));
        }
        let pairs = snap.pairs(unit, unit.crate_dir.as_deref());
        let p = pairs
            .iter()
            .find(|p| p.symbol == "read_scalefactors")
            .expect("the exported symbol");
        assert!(matches!(&p.c, CSide::Source(s) if s.lines[0].contains("read_scalefactors")));
        assert!(p.rust.shim.as_ref().unwrap().file.ends_with("ffi.rs"));
        assert!(p.rust.logic.is_some(), "{:?}", p.rust);
    }

    /// A chat that names a try the piece never had is told the piece's
    /// tries by their short ids, in the order the screen lists them — or
    /// that it has none yet; never that the try "is gone".
    #[test]
    fn a_try_a_piece_never_had_is_named_with_its_tries() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let snap = Snapshot::load(&repo().join("targets/zopfli")).unwrap();
        let unit = snap.unit("u001-katajainen").expect("u001");
        assert!(unit.attempts.len() > 1);
        let listed: Vec<String> = unit
            .attempts
            .iter()
            .map(|a| short_id(&a.record.id))
            .collect();
        assert_eq!(
            unit.no_such_try("a-zzzz"),
            format!(
                "u001-katajainen has no try a-zzzz — its tries: {}",
                listed.join(", ")
            )
        );
        let none = snap.unit("u-cache").expect("u-cache");
        assert!(none.attempts.is_empty());
        assert_eq!(none.no_such_try("a-zzzz"), "u-cache has no tries yet");
    }

    #[test]
    fn the_zopfli_m0_crate_has_an_inline_ffi_module_and_no_provenance() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let root = repo().join("targets/zopfli");
        let snap = Snapshot::load(&root).unwrap();
        let unit = snap.unit("u001-katajainen").expect("u001");
        assert_eq!(unit.provenance, ProvenanceView::None);
        let pairs = snap.pairs(unit, unit.crate_dir.as_deref());
        let p = pairs
            .iter()
            .find(|p| p.symbol == "ZopfliLengthLimitedCodeLengths")
            .expect("the exported symbol");
        assert_eq!(p.rust.shim.as_ref().unwrap().file, "src/lib.rs");
        assert_eq!(
            p.rust.logic.as_ref().unwrap().name,
            "length_limited_code_lengths"
        );
        // An internal symbol pairs with the function of its name, if any.
        for p in pairs.iter().filter(|p| !p.public) {
            assert!(p.rust.shim.is_none());
            assert!(p.rust.logic.is_some() || p.rust.note == Some(RustNote::NotFound));
        }
    }

    /// The read model refuses a ledger made elsewhere with the CLI's
    /// sentence (docs/PROJECT-MAP-DESIGN.md §3.7), and so does a read.
    #[test]
    fn a_ledger_made_elsewhere_is_refused_by_the_read_model() {
        let tmp =
            std::env::temp_dir().join(format!("harness-tui-elsewhere-{}", std::process::id()));
        crate::testutil::register(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);
        copy(&repo().join("targets/zopfli"), &tmp);
        harness_core::adopt::testing::adoption_file();
        let err = Snapshot::load(&tmp).unwrap_err();
        let head = format!(
            "{}: this folder already holds migration results made elsewhere (11 units, 1 \
             verified)",
            tmp.canonicalize().unwrap().display()
        );
        assert_eq!(
            err.to_string(),
            format!("{head}: to trust them here, add `--adopt` once")
        );
        // The cockpit names only its own way.
        assert_eq!(
            crate::load::read(&tmp).unwrap_err(),
            format!(
                "{head}: to trust them here, start the cockpit in a terminal and answer its \
                 question"
            )
        );
        harness_core::adopt::testing::adopt(&tmp);
        Snapshot::load(&tmp).unwrap();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_c_file_edited_after_the_scan_is_never_sliced() {
        let tmp = std::env::temp_dir().join(format!("harness-tui-stale-{}", std::process::id()));
        crate::testutil::register(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);
        copy(&repo().join("targets/zopfli"), &tmp);
        harness_core::adopt::testing::adopt(&tmp);
        let snap = Snapshot::load(&tmp).unwrap();
        let unit = snap.unit("u001-katajainen").unwrap().clone();
        let before = snap.pairs(&unit, None);
        let file = match &before[0].c {
            CSide::Source(s) => s.file.clone(),
            other => panic!("{other:?}"),
        };
        // Lines inserted above every function: the span would now be wrong.
        let path = tmp.join(&file);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("/* a */\n/* b */\n{text}")).unwrap();
        let snap = Snapshot::load(&tmp).unwrap();
        assert!(snap.facts_state.as_ref().unwrap().stale >= 1);
        let after = snap.pairs(&unit, None);
        assert_eq!(after[0].c, CSide::StaleFacts { file });
        assert_eq!(after[0].rust.note, Some(RustNote::NoCrate));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn copy(src: &Path, dst: &Path) {
        std::fs::create_dir_all(dst).unwrap();
        for entry in std::fs::read_dir(src).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            if name == "build" || name == "target" {
                continue;
            }
            let (from, to) = (entry.path(), dst.join(&name));
            if from.is_dir() {
                copy(&from, &to);
            } else {
                std::fs::copy(&from, &to).unwrap();
            }
        }
    }

    /// A source deleted since the scan binds nothing — it never makes the
    /// ledger unreadable.
    #[test]
    fn a_deleted_source_binds_nothing_and_the_ledger_still_reads() {
        let tmp = std::env::temp_dir().join(format!("harness-tui-deleted-{}", std::process::id()));
        crate::testutil::register(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);
        copy(
            &repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib"),
            &tmp,
        );
        std::fs::remove_file(tmp.join("test_case/include/lib.h")).unwrap();
        harness_core::adopt::testing::adopt(&tmp);
        let snap = Snapshot::load(&tmp).expect("the ledger still reads");
        let unit = snap.unit("u-lib").unwrap();
        assert!(unit.attempts.iter().all(|a| !a.bound));
        assert_eq!(unit.provenance, ProvenanceView::None);
        assert!(snap
            .facts_state
            .as_ref()
            .unwrap()
            .stale_paths
            .contains(&"test_case/include/lib.h".to_string()));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// The folder of a piece the plan no longer holds (one whose call circle
    /// was cut apart keeps its folder) makes no row and no error.
    #[test]
    fn a_piece_folder_the_plan_does_not_name_is_no_row() {
        let tmp = std::env::temp_dir().join(format!("harness-tui-left-{}", std::process::id()));
        crate::testutil::register(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);
        copy(
            &repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib"),
            &tmp,
        );
        let units = tmp.join("migration/units");
        copy(&units.join("u-lib"), &units.join("u-lib-other"));
        harness_core::adopt::testing::adopt(&tmp);
        let snap = Snapshot::load(&tmp).expect("the ledger still reads");
        let ids: Vec<&str> = snap.units.iter().map(|u| u.unit.id.as_str()).collect();
        assert_eq!(ids, ["u-lib"]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Review ENG-10: only a MISSING input binds nothing; any other read
    /// error still fails the read (the cockpit keeps its last snapshot).
    #[test]
    fn an_unreadable_source_still_fails_the_read() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = std::env::temp_dir().join(format!("harness-tui-eacces-{}", std::process::id()));
        crate::testutil::register(&tmp);
        let _ = std::fs::remove_dir_all(&tmp);
        copy(
            &repo().join("targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib"),
            &tmp,
        );
        // Listed in the test process's own adoption file: the copy reads, and
        // is not refused as made elsewhere.
        harness_core::adopt::testing::adopt(&tmp);
        assert!(Snapshot::load(&tmp).is_ok(), "the copy reads");
        let h = tmp.join("test_case/include/lib.h");
        std::fs::set_permissions(&h, std::fs::Permissions::from_mode(0o000)).unwrap();
        let result = Snapshot::load(&tmp);
        std::fs::set_permissions(&h, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = result.expect_err("a permission error is not a missing file");
        assert!(
            matches!(&err, harness_core::Error::Io { path, source }
                if path.ends_with("test_case/include/lib.h")
                    && source.kind() == std::io::ErrorKind::PermissionDenied),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sample_keys_order_bases_before_their_samples() {
        assert_eq!(sample_key("a-1"), ("a-1", 1));
        assert_eq!(sample_key("a-1.r2"), ("a-1", 2));
        assert_eq!(sample_key("a-1.rx"), ("a-1.rx", 1));
    }

    /// A mapped tool's "project changed" notice (docs/PROJECT-MAP-DESIGN.md
    /// §3.7): computed from the map file's digests, absent on a
    /// hand-written tool with no `map`.
    #[test]
    fn the_read_model_carries_the_project_changed_notice() {
        let tmp = std::env::temp_dir().join(format!(
            "harness-tui-notice-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        crate::testutil::register(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let tmp = tmp.canonicalize().unwrap();
        std::fs::write(tmp.join("a.c"), "int a(void) { return 1; }\n").unwrap();
        let tool = |id: &str, map: &str| {
            let dir = harness_core::config::tool_dir(&tmp, id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("harness.toml"),
                format!(
                    "schema_version = 2\n[target]\nname = \"a\"\nfiles = [{{ path = \"a.c\" }}]\n\
                     configuration = {{ name = \"plain\", from = \"stated\", flags = [] }}\n{map}"
                ),
            )
            .unwrap();
        };
        let digest = |c: char| format!("blake3:{}", c.to_string().repeat(64));
        tool(
            "t-a",
            &format!(
                "map = {{ root_hash = \"{}\", inputs_hash = \"{}\" }}\n",
                digest('a'),
                digest('b')
            ),
        );
        tool("t-hand", "");
        harness_core::adopt::testing::adopt(&tmp);
        let notice = |id: &str| Snapshot::open(&tmp, Some(id)).unwrap().project_notice;
        assert!(notice("t-a").unwrap().starts_with("no map written yet"));
        assert_eq!(notice("t-hand"), None);
        let map = |root: char| {
            std::fs::create_dir_all(tmp.join("migration/map")).unwrap();
            std::fs::write(
                tmp.join(harness_core::ledger::PROJECT_MAP_FILE),
                format!(
                    "{{\"root_hash\": \"{}\", \"inputs_hash\": \"{}\"}}\n",
                    digest(root),
                    digest('b')
                ),
            )
            .unwrap();
        };
        map('a');
        assert_eq!(notice("t-a"), None);
        map('c');
        assert_eq!(
            notice("t-a").as_deref(),
            Some(
                "the project changed since this tool was accepted: run `harness project map`, \
                 then `accept` again"
            )
        );
        assert_eq!(notice("t-hand"), None);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// The cockpit reads "has the C changed since the scan" by the command
    /// line's rule (the core's `since_scan`): a file-list tool whose file was
    /// unreadable at the scan and still is reads as scanned and current; a
    /// new file its list names reads as needing a scan — "not scanned yet",
    /// never "changed". Drawn at 80 columns; `RUHARNESS_SHOW_DRAWINGS=1`
    /// prints it.
    #[test]
    fn the_cockpit_reads_a_changed_c_as_the_command_line_does() {
        use crate::app::{tests::HARNESS, App, Config, LayoutMode};
        use crate::testutil::LZG_TOOL;
        use std::os::unix::fs::PermissionsExt;
        let open = |root: &Path| {
            let read = crate::load::read_tool(root, Some(LZG_TOOL)).unwrap();
            App::new(
                Config {
                    target: root.to_path_buf(),
                    tool: Some(LZG_TOOL.into()),
                    harness: Some(PathBuf::from(HARNESS)),
                    allow_unsandboxed: false,
                    layout: LayoutMode::Auto,
                    providers: vec!["external".into()],
                },
                read,
            )
        };
        let ledger = |root: &Path| harness_core::config::tool_dir(root, LZG_TOOL);

        // (a) src/tools/lzg.c unreadable at the scan, and still unreadable;
        // no plan yet (a plan's piece holding an unreadable file fails the
        // whole read, `an_unreadable_source_still_fails_the_read`): the
        // cockpit must let the plan be made, as the command line does.
        let t = crate::testutil::file_list_tool("since-scan-unreadable");
        std::fs::remove_file(ledger(&t.0).join("plan.toml")).unwrap();
        let facts_path = ledger(&t.0).join("facts.jsonl");
        let mut facts = Facts::load(&facts_path).unwrap();
        for f in facts
            .files
            .iter_mut()
            .filter(|f| f.path == "src/tools/lzg.c")
        {
            f.hash = harness_core::sources::UNREADABLE_HASH.into();
        }
        facts.store(&facts_path).unwrap();
        let lzg = t.0.join("src/tools/lzg.c");
        std::fs::set_permissions(&lzg, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&lzg).is_err() {
            let app = open(&t.0);
            let state = app.snapshot.facts_state.clone().expect("scanned");
            assert_eq!((state.stale, state.stale_paths.len()), (0, 0));
            assert!(app.snapshot.unrecorded.is_empty());
            let since = app.snapshot.since_scan().unwrap();
            assert_eq!(since.total(), 0, "{since:?}");
            let next = app.next_step().map(|a| a.text).unwrap_or_default();
            assert_eq!(next, "Make the plan");
        } // run as root: nothing is unreadable
        std::fs::set_permissions(&lzg, std::fs::Permissions::from_mode(0o644)).unwrap();

        // (d) A new file the tool's list names, which the facts lack.
        let t = crate::testutil::file_list_tool("since-scan-new");
        std::fs::write(
            t.0.join("src/lib/extra.c"),
            "int extra(void) { return 4; }\n",
        )
        .unwrap();
        let toml = ledger(&t.0).join("harness.toml");
        let text = std::fs::read_to_string(&toml).unwrap();
        std::fs::write(
            &toml,
            text.replace(
                "{ path = \"src/tools/lzg.c\"",
                "{ path = \"src/lib/extra.c\" },\n{ path = \"src/tools/lzg.c\"",
            ),
        )
        .unwrap();
        let mut app = open(&t.0);
        assert_eq!(app.snapshot.unrecorded, ["src/lib/extra.c"]);
        assert_eq!(app.snapshot.facts_state.as_ref().unwrap().stale, 0);
        assert_eq!(
            app.files.file("src/lib/extra.c").map(|f| &f.state),
            Some(&crate::files::FileState::New)
        );
        let since = app.snapshot.since_scan().unwrap();
        assert_eq!((since.changed, since.new), (0, 1));
        let next = app.next_step().unwrap();
        assert_eq!(next.text, "1 file not scanned yet — Scan the project again");
        let screen = crate::view::tests::text(&crate::view::tests::render(&mut app, 80, 24));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("===== a new listed file at 80 columns =====\n{screen}");
        }
        assert!(
            screen.contains("1 file not scanned yet — Scan the project again"),
            "{screen}"
        );
        assert!(!screen.contains("changed since the scan"), "{screen}");

        // A header an include now finds first (a folder put before the
        // old one): no file's bytes changed, the header is outside the list
        // — yet a scan would record otherwise, so the cockpit says so.
        let t = crate::testutil::file_list_tool("since-scan-header");
        std::fs::create_dir_all(t.0.join("src/alt")).unwrap();
        std::fs::write(
            t.0.join("src/alt/lzg.h"),
            "unsigned lzg_encode(unsigned n);\n",
        )
        .unwrap();
        let toml = ledger(&t.0).join("harness.toml");
        let text = std::fs::read_to_string(&toml).unwrap();
        std::fs::write(
            &toml,
            text.replace(
                "{ path = \"src/tools/lzg.c\", include_dirs = [\"src/include\"] }",
                "{ path = \"src/tools/lzg.c\", include_dirs = [\"src/alt\", \"src/include\"] }",
            ),
        )
        .unwrap();
        let app = open(&t.0);
        assert_eq!(
            app.snapshot.unrecorded,
            ["src/alt/lzg.h", "src/tools/lzg.c"]
        );
        assert_eq!(
            app.files.file("src/alt/lzg.h").map(|f| &f.state),
            Some(&crate::files::FileState::New)
        );
        let since = app.snapshot.since_scan().unwrap();
        assert_eq!((since.changed, since.new), (1, 1));
        assert_eq!(
            app.next_step().unwrap().text,
            "2 files changed or new since the scan — Scan the project again"
        );
        // The recorded file whose include now lands elsewhere is changed
        // on the tree and in the summary line, as in the count above.
        assert_eq!(
            app.files.file("src/tools/lzg.c").map(|f| &f.state),
            Some(&crate::files::FileState::Changed)
        );
        let mut app = app;
        app.select(crate::tree::Selection::Project);
        let screen = crate::view::tests::text(&crate::view::tests::render(&mut app, 80, 24));
        if std::env::var_os("RUHARNESS_SHOW_DRAWINGS").is_some() {
            eprintln!("===== an include that lands elsewhere at 80 columns =====\n{screen}");
        }
        assert!(
            screen.contains("4 files scanned · 1 changed · 1 new"),
            "{screen}"
        );
    }
}
