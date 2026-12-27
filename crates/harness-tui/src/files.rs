//! The file tree's states (docs/COCKPIT-WRAPPER-DESIGN.md §2.1, §2.3): which
//! files the scanner reads, and what state each file, function and unit is
//! in — with a glyph AND a word, colour never the only signal.
//!
//! [`walk_tree`] runs on the loader thread (directory entries and metadata
//! only, within [`TREE_LIMITS`]); [`build`] is pure over the snapshot and
//! that walk, and hashes nothing: the snapshot already carries the stale
//! paths and each unit crate's content hash.

use crate::model::{DriverState, ProvenanceView, Snapshot, UnitView};
use harness_core::config::Form;
use harness_core::facts::Facts;
use harness_core::ruled_out::First;
use harness_core::status::VerdictState;
use harness_core::walk::{self, Limits, Why};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The C frontend's extensions (harness-scan reads `*.c` and `*.h`).
pub const C_EXTENSIONS: [&str; 2] = ["c", "h"];

/// The tree's bounds: they bound the listing, not a full count.
pub const TREE_LIMITS: Limits = Limits {
    max_files: Some(20_000),
    max_depth: Some(32),
};

/// What the loader's walk found, repo-relative: the source directory of a
/// folder-form target, the whole project (its `migration/` pruned) for a
/// file-list target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeWalk {
    /// The files listed, repo-relative with `/`, in walk order.
    pub listed: Vec<String>,
    /// Listed files that are not part of this tool (a file-list target): not
    /// listed in its `harness.toml` and not a header the facts record its
    /// files reaching. Empty for a folder-form target.
    pub not_in_tool: BTreeSet<String>,
    /// Files the facts record that the walk did not return and that are
    /// absent (`lstat` says so) — "missing". One present but beyond the
    /// limits is simply not listed.
    pub absent: BTreeSet<String>,
    /// Entries the walk did not list, and why: a FIFO named `a.c`, a link
    /// that leaves the source directory or points nowhere, a folder that
    /// cannot be read. A link inside it is not listed again: its files
    /// appear once, under their real paths.
    pub issues: Vec<(String, Why)>,
    /// Folders skipped by name (a dot-folder) and their matching files.
    pub skipped_folders: Vec<(String, usize)>,
    /// A limit cut the listing short.
    pub truncated: bool,
}

/// `path` relative to `root`, with `/` (the scanner's form); the path
/// itself when it is not under `root`.
fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Walk the target for the tree (on the loader thread): a folder-form
/// target's `source_dir` (`""` is the root); a file-list target's whole
/// project, its `migration/` pruned (no tool's ledger, no map is project C),
/// every file outside the tool marked [`TreeWalk::not_in_tool`]. Before a
/// scan the facts name no headers: only a `.c` outside the list is marked.
pub fn walk_tree(root: &Path, form: &Form, facts: Option<&Facts>) -> TreeWalk {
    let ledger = root.join(harness_core::ledger::MIGRATION_DIR);
    let walked = match form {
        Form::Folder(folder) => {
            let source_dir = match folder.source_dir.as_str() {
                "" => ".",
                dir => dir,
            };
            walk::confined(&root.join(source_dir), &C_EXTENSIONS, TREE_LIMITS)
        }
        Form::FileList(_) => walk::confined_except(
            root,
            &C_EXTENSIONS,
            TREE_LIMITS,
            std::slice::from_ref(&ledger),
        ),
    };
    let listed: Vec<String> = walked.files.iter().map(|p| relative(root, p)).collect();
    let not_in_tool: BTreeSet<String> = match form {
        Form::Folder(_) => BTreeSet::new(),
        Form::FileList(list) => {
            let mut tool: BTreeSet<&str> = list.files.iter().map(|f| f.path.as_str()).collect();
            if let Some(f) = facts {
                tool.extend(f.files.iter().map(|r| r.path.as_str()));
            }
            listed
                .iter()
                .filter(|p| !tool.contains(p.as_str()))
                .filter(|p| facts.is_some() || p.ends_with(".c"))
                .cloned()
                .collect()
        }
    };
    let seen: BTreeSet<&str> = listed.iter().map(String::as_str).collect();
    let absent = facts
        .map(|f| {
            f.files
                .iter()
                .filter(|r| !seen.contains(r.path.as_str()))
                .filter(|r| {
                    matches!(
                        std::fs::symlink_metadata(root.join(&r.path)),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound
                    )
                })
                .map(|r| r.path.clone())
                .collect()
        })
        .unwrap_or_default();
    // The harness's own ledger is not a skipped project folder.
    let ledger = ledger.canonicalize().unwrap_or(ledger);
    TreeWalk {
        not_in_tool,
        absent,
        issues: walked
            .issues
            .iter()
            .map(|i| (relative(root, &i.path), i.why.clone()))
            .collect(),
        skipped_folders: walked
            .skipped_folders
            .iter()
            .filter(|f| f.path != ledger)
            .map(|f| (relative(root, &f.path), f.files))
            .collect(),
        truncated: walked.truncated,
        listed,
    }
}

/// Why a unit needs attention — each a cause the user can fix, named in the
/// View with its next step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// Status and verdict evidence disagree.
    Contradiction,
    /// An Accept (a promotion) was interrupted: the attempt of its marker
    /// (or `legacy`) and the unit — Re-check finishes or undoes it. Worded
    /// as perf words it (`harness_core::perf::accept_interrupted_words`),
    /// without its command: Re-check is the cockpit's act.
    PromotionInterrupted {
        /// The marker's attempt id, or `legacy`.
        attempt: String,
        /// The unit.
        unit: String,
    },
    /// The unit's C changed since it was planned (or since the verdict).
    SourceChanged,
    /// Its C is a part of a file the harness cut, and that part is out of
    /// date ([`harness_core::cut::part_out_of_date`]).
    PartOutOfDate(harness_core::cut::PartOutOfDate),
    /// The verdict no longer matches the crate or driver ("Re-check").
    StaleVerdict,
    /// The recorded check of its test program does not count today
    /// ([`harness_core::test_program::check`]), though its Rust was accepted
    /// by it: why, and what clears it ("Measure its test program again", or
    /// commands only a terminal has).
    TestProgramCheck {
        /// Why it does not count.
        why: String,
        /// What to do about it, with the commands.
        way_out: String,
        /// Measuring it again is what to do.
        measure: bool,
    },
    /// Its newest check ended with no verdict ([`harness_core::not_judged`])
    /// ("Re-check", which says what stands in the way, once that is put
    /// right).
    NotJudged {
        /// That it is so, and why.
        why: String,
        /// The other pieces whose Rust has a part in it.
        pieces: Vec<String>,
    },
    /// Its last check is red only for runs of its Rust that did not end, and
    /// that is not held against it yet ("Re-check")
    /// ([`harness_core::status::UnitReport::rust_only_cut_off`]).
    OnlyCutOff,
    /// The verdict is out of date only because a piece the unit calls
    /// changed — its Rust was accepted, or its code changed since
    /// (docs/BEYOND-LEAVES-DESIGN.md §4) ("Re-check"): which ones, in the
    /// plan's order (empty when the plan cannot say).
    CalleeChanged(Vec<String>),
    /// The verdict is out of date only because the plan changed the list of
    /// exported variables its Rust must define since it was judged
    /// (`exports`, docs/BEYOND-LEAVES-DESIGN.md) ("Re-check"): `gained` when
    /// the plan now lists one the check never looked at, else it dropped
    /// one.
    ExportsChanged {
        /// The plan lists a variable the check did not expect.
        gained: bool,
    },
    /// The crate matches neither a recorded attempt's candidate nor what the
    /// oracle last judged.
    ChangedOutside,
    /// The crate matches no recorded attempt, and there is no verdict to
    /// compare it with (deleted or unreadable): whose code it is cannot be
    /// told (review ENG-11).
    NoEvidence,
    /// The verdict came with the folder: written before the person adopted
    /// it, a claim made elsewhere until a Re-check runs it here
    /// (docs/PROJECT-MAP-DESIGN.md §3.7).
    MadeElsewhere {
        /// The unit.
        unit: String,
    },
}

/// [`Cause::OnlyCutOff`] in a few words.
pub const ONLY_CUT_OFF: &str =
    "a run with its Rust did not end in time, and nothing else was wrong";

impl Cause {
    /// The cause alone, plainly, for the unit's one state line ("needs
    /// attention: it was last checked elsewhere, not in this folder on this computer").
    pub fn lead(&self) -> String {
        match self {
            Cause::Contradiction => "its record and its last check disagree".into(),
            Cause::PromotionInterrupted { .. } => "an Accept was interrupted".into(),
            Cause::SourceChanged => "its C changed since it was planned".into(),
            Cause::PartOutOfDate(part) => part.why.clone(),
            Cause::StaleVerdict => "its last check is out of date".into(),
            Cause::NotJudged { why, .. } => why.clone(),
            Cause::OnlyCutOff => ONLY_CUT_OFF.into(),
            Cause::TestProgramCheck { why, .. } => {
                format!("its test program is out of date: {why}")
            }
            Cause::CalleeChanged(changed) => {
                format!(
                    "its last check is out of date ({})",
                    callee_changed(changed)
                )
            }
            Cause::ExportsChanged { gained } => exports_changed(*gained).into(),
            Cause::ChangedOutside => "its Rust changed outside the harness".into(),
            Cause::NoEvidence => "its last check's record is missing".into(),
            Cause::MadeElsewhere { .. } => {
                "its last check was not made in this folder on this computer".into()
            }
        }
    }

    /// The cause and its action in a few words, for a list of units
    /// ("its last check was not made in this folder on this computer — Re-check with the judge").
    pub fn short(&self) -> String {
        match self {
            Cause::Contradiction => "its record and its last check disagree — Re-check with the judge".into(),
            Cause::PromotionInterrupted { .. } => {
                "an Accept was interrupted — Re-check with the judge".into()
            }
            Cause::SourceChanged => "its C changed since the plan — Refresh the plan".into(),
            Cause::PartOutOfDate(part) if part.kept => {
                "the file its C was cut from changed — press i: its card says what to do".into()
            }
            Cause::PartOutOfDate(part) if part.scan_first => {
                "what its C is compiled with changed — Scan the project again".into()
            }
            Cause::PartOutOfDate(_) => {
                "its C is a part of a file that changed — Refresh the plan".into()
            }
            Cause::StaleVerdict => "its last check is out of date — Re-check with the judge".into(),
            // Which pieces have a part in it is on its own line and card.
            Cause::NotJudged { .. } => format!(
                "{} — press i: its card says what to do",
                harness_core::status::NOT_JUDGED_WORDS
            ),
            Cause::OnlyCutOff => format!("{ONLY_CUT_OFF} — Re-check with the judge"),
            // Its reason is on the piece's own line and card: here it would
            // push what to do off the row.
            Cause::TestProgramCheck { measure: true, .. } => {
                "its test program is out of date — Measure it again".into()
            }
            Cause::TestProgramCheck { .. } => {
                "its test program is out of date — press i: its card says what to do".into()
            }
            Cause::CalleeChanged(changed) => format!(
                "out of date ({}) — Re-check with the judge",
                callee_changed(changed)
            ),
            Cause::ExportsChanged { gained } => {
                format!("{} — Re-check with the judge", exports_changed(*gained))
            }
            Cause::ChangedOutside => {
                "its Rust changed outside the harness — restore it, or record it (harness \
                 override)"
                    .into()
            }
            Cause::NoEvidence => {
                "its last check's record is missing — restore it (git), or record its Rust (harness override)"
                    .into()
            }
            Cause::MadeElsewhere { .. } => {
                "its last check was not made in this folder on this computer — Re-check with the judge".into()
            }
        }
    }

    /// The cause and its next step, in words; `ledger_rel` is the open
    /// ledger (`migration`, or `migration/tools/<id>`), so the commands
    /// named carry its tool.
    pub fn words(&self, ledger_rel: &str) -> String {
        // No command on screen where an act in the cockpit does the same
        // (fix 6 of the newcomer walk): Re-check is on the piece's menu.
        // `harness override` stays: no act does it.
        let _ = ledger_rel;
        match self {
            Cause::Contradiction => {
                "its record and its last check disagree — Re-check with the judge".into()
            }
            Cause::PromotionInterrupted { attempt, .. } => format!(
                "{} was interrupted — Re-check with the judge to finish or undo it",
                if attempt == "legacy" {
                    "an Accept".to_string()
                } else {
                    format!("an Accept of {}", crate::model::short_id(attempt))
                }
            ),
            Cause::SourceChanged => {
                "its C changed since it was planned — scan, refresh the plan, then review its \
                 diff"
                    .into()
            }
            // Its reason is the line above it.
            Cause::PartOutOfDate(part) if part.kept => {
                "press i: its card says what to do about its C".into()
            }
            Cause::PartOutOfDate(part) if part.scan_first => {
                "Scan the project again, then refresh the plan: it checks the parts again".into()
            }
            Cause::PartOutOfDate(_) => "Refresh the plan: the parts are written again".into(),
            Cause::StaleVerdict => "its last check is out of date — Re-check it".into(),
            // Its reason is the line above it.
            Cause::NotJudged { pieces, .. } if pieces.is_empty() => {
                "Re-check it: it says what stands in the way, and judges it once that is gone"
                    .into()
            }
            Cause::NotJudged { pieces, .. } => format!(
                "look at the Rust of {} first, then Re-check it",
                harness_core::memory_checker::some_of(pieces, 3)
            ),
            // Its reason is the line above it.
            Cause::OnlyCutOff => {
                "a busy machine does that too — Re-check it when it has little else to do; no \
                 model is asked"
                    .into()
            }
            // Its reason is the line above it.
            Cause::TestProgramCheck { measure: true, .. } => {
                "Measure its test program again — no model is asked".into()
            }
            Cause::TestProgramCheck { .. } => {
                "press i: its card says what to do about its test program".into()
            }
            Cause::CalleeChanged(changed) => format!(
                "its last check is out of date ({}) — Re-check it",
                callee_changed(changed)
            ),
            Cause::ExportsChanged { gained } => {
                format!("{} — Re-check it", exports_changed(*gained))
            }
            Cause::ChangedOutside => {
                "its Rust changed outside the harness — restore it, or record it with `harness \
                 override` (see Help)"
                    .into()
            }
            Cause::NoEvidence => {
                "its last check's record is missing, so the harness cannot tell whose code its Rust \
                 is — restore that record (git), or record its Rust with `harness override` (see \
                 Help)"
                    .into()
            }
            Cause::MadeElsewhere { .. } => {
                "its last check was not made in this folder on this computer — Re-check with the judge".into()
            }
        }
    }
}

/// Why a verdict is out of date when the plan changed the exported
/// variables its Rust must define (`exports`): `gained` when the plan now
/// lists one the check never looked at, else it no longer lists one the
/// check expected.
pub fn exports_changed(gained: bool) -> &'static str {
    if gained {
        "the plan now lists a shared variable its last check never looked at"
    } else {
        "the plan no longer lists a shared variable its last check expected"
    }
}

/// "a piece it is checked with changed: u-checksum" — which one, when known
/// (docs/BEYOND-LEAVES-DESIGN.md §5: the hint and the card say which). A
/// piece is checked with the pieces it calls and with those its C needs for
/// a variable or a function, so "calls" is not always true. A name that is
/// one of [`harness_core::status::VerdictReport::stale`]'s reasons stands for
/// no piece: its check is out of date for that reason, which is said in the
/// status line's words.
pub fn callee_changed(changed: &[String]) -> String {
    let reason = |c: &&String| crate::fence::STALE_INPUTS.contains(&c.as_str());
    let pieces: Vec<&str> = (changed.iter().filter(|c| !reason(c)))
        .map(String::as_str)
        .collect();
    let mut said: Vec<String> = (changed.iter().filter(reason))
        .map(|c| harness_core::status::stale_words(c).to_string())
        .collect();
    match pieces.as_slice() {
        [] if said.is_empty() => said.push(harness_core::status::CHECKED_WITH_CHANGED.into()),
        [] => {}
        [one] => said.push(format!(
            "{}: {one}",
            harness_core::status::CHECKED_WITH_CHANGED
        )),
        many => said.push(format!(
            "pieces it is checked with changed: {}",
            many.join(", ")
        )),
    }
    said.join(", ")
}

/// "a piece it calls is out of date itself (u-checksum)": said beside a
/// caller's state when an accepted callee's own verdict is not fresh and
/// green (the live proof's first gap), `None` when none is.
pub fn stale_callees_words(stale: &[String]) -> Option<String> {
    match stale {
        [] => None,
        [one] => Some(format!("a piece it calls is out of date itself ({one})")),
        many => Some(format!(
            "pieces it calls are out of date themselves ({})",
            many.join(", ")
        )),
    }
}

/// The callees to name as out of date themselves beside `state`: the
/// unit's [`crate::model::UnitView::stale_callees`], less those its own
/// "a piece it is checked with changed" already names (one sentence per
/// callee), none for the piece holding main, none for a piece whose re-check
/// is due ([`UnitState::RecheckDue`]: [`build`] leaves it so only when each
/// of them is due a re-check too, which its state already says).
pub fn unsure_callees(stale: &[String], state: &UnitState) -> Vec<String> {
    match state {
        UnitState::MovesLast | UnitState::NoTestPossible | UnitState::RecheckDue(_) => Vec::new(),
        UnitState::Attention(Cause::CalleeChanged(changed)) => stale
            .iter()
            .filter(|id| !changed.contains(id))
            .cloned()
            .collect(),
        _ => stale.to_vec(),
    }
}

/// Who a migrated unit's crate is attributed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Unassisted pipeline output.
    Pipeline,
    /// A steer attempt (a reviewer's note guided it).
    Steered,
    /// A steer attempt whose note the harness wrote from the Speed
    /// measurement (Make it faster).
    Faster,
    /// A chat-requested attempt (docs/CHAT-PANE-DESIGN.md §4.2).
    Chat,
    /// A hand edit.
    Human,
}

/// Why the piece holding `main` has no test program: the greyed test
/// program item's reason and the chat's refused ask, in every state.
pub const NO_TEST_PROGRAM_FOR_START: &str =
    "it has no test program: it is checked as the whole program";

/// The row word of the piece holding `main` while it cannot move yet
/// ([`UnitState::MovesLast`]; fix 22 of the newcomer walk: "holds main"
/// was a word the reader could not explain).
pub const MOVES_LAST_WORD: &str = "moves last (the program's start)";

/// The row word of the piece holding `main` once it can move
/// ([`UnitState::LastReady`]).
pub const LAST_READY_WORD: &str = "ready — the last piece";

/// The first sentence of the card of the piece holding `main` while it
/// cannot move yet.
pub const MOVES_LAST_WHY: &str =
    "It holds the program's start: it moves last, when every other piece is in Rust.";

/// The card's sentences of the piece holding `main` once it can move.
pub const LAST_READY_WHY: &str = "It holds the program's start, the last piece. It has no test \
                                  program: its Rust is checked as the whole program against \
                                  the C program.";

/// The row word of a piece that stays C for lack of a test program.
pub const NO_TEST_POSSIBLE_WORD: &str = "stays C (no test found)";

/// The word of a piece whose question the chat is answering.
pub(crate) const CHAT_ANSWERING_WORD: &str = "the chat is answering";
/// The word of a piece whose question waits for the project.
pub(crate) const WAITS_FOR_PROJECT_WORD: &str = "waits for the project";
/// The same between the person's stop of the run and its end.
pub(crate) const RUN_STOPS_WORD: &str = "the run is stopping";

/// The row word of a piece the plan set aside (fix 4 of the newcomer walk:
/// was "blocked").
pub const SET_ASIDE_WORD: &str = "set aside";

/// The row word of a piece in Rust whose check is out of date only because
/// a piece it is checked with changed ([`UnitState::RecheckDue`]).
pub const RECHECK_DUE_WORD: &str = "done · re-check due";

/// What its card says under its state of the piece holding `main` before
/// its Rust is accepted: in [`UnitState::MovesLast`], that it moves last
/// and what is in the way (the pieces still C, by id, at most five then
/// "and N more"; the whole-program check's own refusal, which names the
/// way out); in [`UnitState::LastReady`], that it is the last piece and is
/// checked as the whole program. Nothing for any other piece or state (its
/// card in Rust says nothing about a test program).
///
/// `run_off_tool` is the open tool when the project map made it and its
/// whole-program check is off: the way out is then its run dialog, which
/// Space opens only when the project was `read`.
pub fn program_start_lines(
    unit: &UnitView,
    state: &UnitState,
    run_off_tool: Option<&str>,
    read: bool,
) -> Vec<String> {
    let Some(p) = unit.program_start() else {
        return Vec::new();
    };
    match state {
        UnitState::MovesLast => {
            let mut lines = vec![MOVES_LAST_WHY.to_string()];
            if !p.still_c.is_empty() {
                lines.push(format!("Still C: {}.", p.still_c_named()));
            }
            if p.check_off.is_some() {
                // The core's sentence names a configuration file and its
                // section: the screen says it in plain words.
                lines.push(match run_off_tool {
                    Some(tool) => crate::model::judge_off_line_mapped(tool, read),
                    None => crate::model::JUDGE_OFF_LINE.to_string(),
                });
            }
            lines
        }
        UnitState::LastReady => vec![LAST_READY_WHY.to_string()],
        _ => Vec::new(),
    }
}

/// Why the plan set piece `id` aside (`status = "blocked"`), in the
/// screen's words, from what the plan and the scan say today (fix 4 of the
/// newcomer walk): it is no piece of the program ([`harness_core::program::no_piece`]):
/// its files left the project or belong to other pieces; only some of them
/// belong to another; its functions are private to the files that include
/// them (a header's `static` functions), so they moved with the
/// pieces that use them; else the plan no longer makes it a piece (set
/// aside by hand, or by an older plan).
pub fn set_aside_reason(snapshot: &Snapshot, id: &str) -> String {
    let Some(u) = snapshot.units.iter().find(|u| u.unit.id == id) else {
        return "the plan no longer makes it a piece".into();
    };
    // It is no piece of the program, or a piece no command can move: the
    // core's own words.
    if let Some(why) = u
        .report
        .no_piece
        .as_ref()
        .or(u.report.stands_still.as_ref())
    {
        return why.clone();
    }
    let files = &u.unit.files;
    let taken: Vec<&str> = snapshot
        .units
        .iter()
        .filter(|o| o.unit.id != id && o.report.status != "blocked")
        .filter(|o| o.unit.files.iter().any(|f| files.contains(f)))
        .map(|o| o.unit.id.as_str())
        .collect();
    if let Some(other) = taken.first() {
        return format!("some of its files now belong to {other}");
    }
    if snapshot
        .units
        .iter()
        .any(|o| !o.unit.cut_from.is_empty() && files.contains(&o.unit.cut_from))
    {
        return "its file was too large for one question and is cut into parts".into();
    }
    let Some(facts) = &snapshot.facts else {
        return "the plan no longer makes it a piece".into();
    };
    let exported = facts
        .symbols
        .iter()
        .any(|s| files.contains(&s.file) && s.kind == "function" && s.visibility != "internal");
    if !exported {
        return "its functions moved with the pieces that use them".into();
    }
    "the plan no longer makes it a piece".into()
}

/// What a harness command that holds the ledger is doing to a piece whose
/// records it is writing right now ([`harness_core::status::UnitReport`]'s
/// `write_in_flight`), worked out from the command line it wrote about
/// itself (`promote <unit> <attempt>`, `verify <unit>`, …). Said in the
/// screen's words: the command itself is never shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Busy {
    /// `promote <this piece> <attempt>`: its Accept of that try (the full
    /// attempt id; the screen shows its short form).
    Accepting {
        /// The try being accepted.
        attempt: String,
    },
    /// `verify <this piece>`: its Re-check.
    Rechecking,
    /// `gen-driver <this piece> --measure-again`: its test program run on
    /// copies of the C with bugs planted in them.
    Measuring,
    /// Any other command that names this piece: a harness command is
    /// writing its records.
    Writing,
    /// The cockpit's own Continue of its try, and nobody else is at the
    /// question any more ([`crate::app::App::answer_judged`]): known from the
    /// command the cockpit runs, never from the ledger's lock.
    Judging,
}

/// The word of a piece, and of its try, whose answer the cockpit's own command
/// judges ([`Busy::Judging`]).
pub(crate) const ANSWER_JUDGED_WORD: &str = "being judged";

impl Busy {
    /// The busy state of piece `unit` from the holder's `command` line:
    /// `None` when the command does not name this piece (its second word
    /// is another piece's id, or the line has another shape) — a writer at
    /// work elsewhere explains nothing about this piece, which keeps the
    /// state its records give it. Never panics.
    pub fn of_command(command: &str, unit: &str) -> Option<Busy> {
        let words: Vec<&str> = command.split_whitespace().collect();
        let an_id = |s: &str| {
            s.len() > 2
                && s.starts_with("a-")
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        };
        match words.as_slice() {
            ["promote", u, attempt] if *u == unit && an_id(attempt) => Some(Busy::Accepting {
                attempt: (*attempt).to_string(),
            }),
            ["verify", u] if *u == unit => Some(Busy::Rechecking),
            ["gen-driver", u, "--measure-again"] if *u == unit => Some(Busy::Measuring),
            [_, u, ..] if *u == unit => Some(Busy::Writing),
            _ => None,
        }
    }

    /// What any running harness command is doing, in the screen's words,
    /// from the command line it wrote about itself when it took the lock —
    /// for where the line is not about the selected piece (the summary's
    /// "Busy:", a greyed item's reason). The command itself is never
    /// shown: an odd line is "a harness command is running". Never panics.
    pub fn running_words(command: &str) -> String {
        let words: Vec<&str> = command.split_whitespace().collect();
        let an_id = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        let a_try = |s: &str| s.len() > 2 && s.starts_with("a-") && an_id(s);
        match words.as_slice() {
            ["perf", "run", ..] => "measuring speed".into(),
            ["perf", "save"] => "saving the workloads file".into(),
            ["perf", "init"] => "writing a starter workloads file".into(),
            ["perf", "budget", ..] => "setting the speed budget".into(),
            ["perf", "accept", ..] => "recording a piece's accepted speed".into(),
            ["verify", u] if an_id(u) => format!("re-checking {u}"),
            ["promote", u, attempt] if an_id(u) && a_try(attempt) => {
                format!("accepting a try of {u}")
            }
            ["migrate" | "override", u] if an_id(u) => {
                format!("a try is being made for {u}")
            }
            ["gen-driver", u, "--measure-again"] if an_id(u) => {
                format!("measuring the test program of {u}")
            }
            ["gen-driver", u] if an_id(u) => format!("a test program is being made for {u}"),
            ["drop-try", u] if an_id(u) => format!("a waiting try of {u} is being dropped"),
            ["scan"] => "scanning the project".into(),
            ["plan"] => "refreshing the plan".into(),
            ["detect"] => "finding risky patterns".into(),
            ["features", "save"] => "saving the features file".into(),
            ["features", "map"] => "mapping the features".into(),
            ["features", "init"] => "writing a starter features file".into(),
            ["inputs", "check"] => "checking the whole program on real inputs".into(),
            ["export", ..] => "writing the Rust program to a folder".into(),
            ["build", ..] => "building both programs into a folder".into(),
            ["project", "map"] => "mapping the project".into(),
            ["project", "ask"] => "a model is being asked about the project".into(),
            ["project", "accept"] => "a program is being accepted".into(),
            _ => "a harness command is running".into(),
        }
    }

    /// Its row word.
    pub fn word(&self) -> &'static str {
        match self {
            Busy::Accepting { .. } => "being accepted",
            Busy::Rechecking => "being re-checked",
            Busy::Measuring => "being measured",
            Busy::Writing => "busy",
            Busy::Judging => ANSWER_JUDGED_WORD,
        }
    }

    /// Its word in a narrow pane.
    pub fn short_word(&self) -> &'static str {
        match self {
            Busy::Accepting { .. } => "accepting",
            Busy::Rechecking => "re-checking",
            Busy::Measuring => "measuring",
            Busy::Writing => "busy",
            Busy::Judging => "judging",
        }
    }

    /// Its words where there is room (the View's header).
    pub fn lead(&self) -> String {
        match self {
            Busy::Accepting { attempt } => format!(
                "being accepted — try {} is checked before it becomes this piece's Rust",
                crate::model::short_id(attempt)
            ),
            Busy::Rechecking => "being re-checked".into(),
            Busy::Measuring => "its test program is being measured again".into(),
            Busy::Writing => "busy — a harness command is writing its records".into(),
            Busy::Judging => "the answer to its question is being judged".into(),
        }
    }

    /// Its card's "Now:" clause.
    pub fn now(&self) -> &'static str {
        match self {
            Busy::Accepting { .. } => {
                "it is being accepted — its new Rust is in place and the check result is being \
                 written; this takes a few seconds"
            }
            Busy::Rechecking => {
                "it is being re-checked — the judge is checking its Rust and its result is being \
                 written; this takes a few seconds"
            }
            Busy::Measuring => {
                "its test program is being measured again, on copies of the C with small bugs \
                 planted in them; this can take a few minutes"
            }
            Busy::Writing => "a harness command is writing its records — this takes a few seconds",
            Busy::Judging => "the answer to its question is being judged",
        }
    }

    /// Why the acts that change the piece are greyed meanwhile.
    pub fn grey(&self) -> &'static str {
        match self {
            Busy::Accepting { .. } => "it is being accepted — wait for that to finish",
            Busy::Rechecking => "it is being re-checked — wait for that to finish",
            Busy::Measuring => "its test program is being measured — wait for that to finish",
            Busy::Writing => "a harness command is writing its records — wait for that to finish",
            Busy::Judging => "the answer to its question is being judged — wait for that to finish",
        }
    }

    /// The tool's Next line about piece `unit` meanwhile: nowhere to go.
    pub fn next(&self, unit: &str) -> String {
        match self {
            Busy::Accepting { .. } => format!("{unit} is being accepted — nothing to do"),
            Busy::Rechecking => format!("{unit} is being re-checked — nothing to do"),
            Busy::Measuring => {
                format!("the test program of {unit} is being measured — nothing to do")
            }
            Busy::Writing => {
                format!("a harness command is writing {unit}'s records — nothing to do")
            }
            Busy::Judging => {
                format!("the answer to {unit}'s question is being judged — nothing to do")
            }
        }
    }
}

/// A unit's state (§2.3, first match wins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitState {
    /// `⊘ blocked` (unit rows only).
    Blocked,
    /// `… being accepted` (or `being re-checked`, `busy`): a live harness
    /// command holds the ledger and is writing this piece's records right
    /// now, so it looks inconsistent for a few seconds — not a cause to
    /// fix, and never counted as needing attention. Counted as a piece that
    /// can move and is not done meanwhile.
    Busy(Busy),
    /// 7 `⚠ needs attention`.
    Attention(Cause),
    /// 8 `✗ failing`: the current verdict is red.
    Failing,
    /// 9 `✓ done`: verified or merged, green, fresh, attributed.
    Migrated(Origin),
    /// 10 `✓ done`, verified with no attempt known to have produced it (the
    /// card says "origin not recorded").
    OriginUnknown,
    /// `✓ done · re-check due`: accepted (verified or merged), its last
    /// check green, and out of date ONLY because a piece it is checked with
    /// changed since (which ones, in the plan's order; empty when the plan
    /// cannot say). Nothing is wrong and nothing is the person's to fix: a
    /// Re-check brings it up to date, and a plan run does it by itself at
    /// its end. Counted in Rust, never as needing attention. Any other
    /// cause wins ([`UnitState::Attention`]), and so does a piece it is
    /// checked with that is out of date itself in another way ([`build`]).
    RecheckDue(Vec<String>),
    /// `⚑ waiting for your answer`: pending, an attempt in progress that
    /// stopped at a hand-off (a run of the command line's, or the
    /// cockpit's).
    Waiting,
    /// `⚑ Rust kept, not judged yet`: pending, a try has its answer and the
    /// judge could say nothing of it ([`harness_core::not_judged`]). Nothing
    /// is asked for the piece before that answer is judged.
    Kept,
    /// `⚑ the chat is answering`: a [`UnitState::Waiting`] piece whose open
    /// hand-off the cockpit's chat is answering right now — nothing for the
    /// person to do. Never made by [`unit_state`] (it reads the ledger
    /// only): the app sets it over `Waiting` from the chat's state
    /// (`App::chat_answering`) and back when the chat's turn ends.
    ChatAnswering,
    /// `⚑ waits for the project`: a [`UnitState::Waiting`] piece whose
    /// question goes on only once the project can be read: the chat's answer
    /// to it is kept, or the run of the plan has the piece in hand and waits.
    /// Nothing is the person's to do for the piece. Set like
    /// [`UnitState::ChatAnswering`] (`App::piece_waits_for_project`).
    WaitsForProject,
    /// `⚑ the run is stopping`: the same, once the person stopped the run of
    /// the plan and a read is still on its way (`App::piece_run_stops`).
    RunStops,
    /// `· moves last (the program's start)`: pending, the piece defines the
    /// program's `main` (its plan symbols name it) and cannot move yet: it
    /// moves last, when every other piece is accepted in Rust and the
    /// whole-program check (its only judge) is configured
    /// ([`crate::model::ProgramStart`]). Not counted among the pieces that
    /// can move until then.
    MovesLast,
    /// `◈ ready — the last piece`: pending, the piece holding `main`, every
    /// other piece accepted in Rust and the whole-program check configured,
    /// no try yet: its Rust is next. It has no test program (it is checked
    /// as the whole program), so it never passes through the test-program
    /// states; its tries take the stage words of any piece.
    LastReady,
    /// `· stays C (no test found)`: pending, no test program, and the
    /// newest try at one ended with the model answering, about today's C,
    /// that none can check it
    /// ([`harness_core::status::no_test_possible`]) — it stays C and is not
    /// counted among the pieces that can move, as [`UnitState::MovesLast`]
    /// is not. A test program written since, or a change to its C, makes it
    /// an ordinary piece again.
    NoTestPossible,
    /// 11 `✓? Rust green — accept it`: pending, with a green attempt bound
    /// to today's inputs that waits for Accept (§9.4).
    RustGreen,
    /// 12 `◐ Rust tried`: pending, with an attempt, none green.
    RustTried,
    /// 13 `◈ test program ready`: pending, no attempt, its driver ready.
    TestProgramReady,
    /// 14 `◇ test program out of date`: pending, no attempt, its generated
    /// driver's validation no longer holds — made again before Migrate.
    TestProgramStale,
    /// 15 `◇ no test program`: pending, no attempt, no driver yet.
    NoTestProgram,
    /// Any other combination: the status word.
    Other(String),
}

impl UnitState {
    /// Its glyph (`""` for the fallback, which shows its word alone).
    pub fn glyph(&self) -> &'static str {
        match self {
            UnitState::Blocked => "⊘",
            UnitState::Busy(_) => "…",
            UnitState::Attention(_) => "⚠",
            UnitState::Failing => "✗",
            UnitState::Migrated(_) | UnitState::OriginUnknown | UnitState::RecheckDue(_) => "✓",
            UnitState::RustGreen => "✓?",
            UnitState::RustTried => "◐",
            UnitState::Waiting
            | UnitState::Kept
            | UnitState::ChatAnswering
            | UnitState::WaitsForProject
            | UnitState::RunStops => "⚑",
            UnitState::MovesLast | UnitState::NoTestPossible => "·",
            UnitState::TestProgramReady | UnitState::LastReady => "◈",
            UnitState::TestProgramStale | UnitState::NoTestProgram => "◇",
            // The fallback has no glyph (§2.3): only its word.
            UnitState::Other(_) => "",
        }
    }

    /// Its word.
    pub fn word(&self) -> String {
        match self {
            UnitState::Blocked => SET_ASIDE_WORD.into(),
            UnitState::Busy(b) => b.word().into(),
            UnitState::Attention(_) => "needs attention".into(),
            UnitState::Failing => "failing".into(),
            // Where the Rust came from is the View's to say, not the row's
            // (fix 7 of the newcomer walk: `done (made faster)` read as a
            // state on a piece still slower); only a hand edit is a thing
            // to know at a glance.
            UnitState::Migrated(Origin::Human) => "done (edited by hand)".into(),
            UnitState::Migrated(_) | UnitState::OriginUnknown => "done".into(),
            UnitState::RecheckDue(_) => RECHECK_DUE_WORD.into(),
            UnitState::Waiting => "waiting for your answer".into(),
            UnitState::Kept => "Rust kept, not judged yet".into(),
            UnitState::ChatAnswering => CHAT_ANSWERING_WORD.into(),
            UnitState::WaitsForProject => WAITS_FOR_PROJECT_WORD.into(),
            UnitState::RunStops => RUN_STOPS_WORD.into(),
            // What is in its way is said on its card and in the greyed
            // items, not in the row (the row stays short).
            UnitState::MovesLast => MOVES_LAST_WORD.into(),
            UnitState::LastReady => LAST_READY_WORD.into(),
            UnitState::NoTestPossible => NO_TEST_POSSIBLE_WORD.into(),
            UnitState::RustGreen => "Rust green — accept it".into(),
            UnitState::RustTried => "Rust tried".into(),
            UnitState::TestProgramReady => "test program ready".into(),
            UnitState::TestProgramStale => "test program out of date".into(),
            UnitState::NoTestProgram => "no test program".into(),
            UnitState::Other(status) => status.replace('-', " "),
        }
    }

    /// Its word in a narrow pane (under about 36 columns), when the whole
    /// word does not fit.
    pub fn short_word(&self) -> String {
        match self {
            UnitState::Attention(_) => "attention".into(),
            UnitState::Busy(b) => b.short_word().into(),
            UnitState::Migrated(_) | UnitState::OriginUnknown => "done".into(),
            // Seven letters: it fits beside six of the name in the Files
            // pane at 80 columns, where "re-check due" does not.
            UnitState::RecheckDue(_) => "recheck".into(),
            UnitState::Waiting => "waiting".into(),
            UnitState::Kept => "kept".into(),
            UnitState::ChatAnswering => "in chat".into(),
            UnitState::WaitsForProject | UnitState::RunStops => "waits".into(),
            // Its whole word does not fit beside six letters of its name;
            // what it means does.
            UnitState::MovesLast => "last".into(),
            UnitState::NoTestPossible => "stays C".into(),
            UnitState::RustGreen => "accept?".into(),
            UnitState::RustTried => "tried".into(),
            UnitState::TestProgramReady | UnitState::LastReady => "ready".into(),
            UnitState::TestProgramStale => "outdated".into(),
            UnitState::NoTestProgram => "no test".into(),
            _ => self.word(),
        }
    }

    /// A pending unit before its Rust is accepted: one of the stage words
    /// (no test program … Rust green — accept it), or the piece holding
    /// `main` once it can move.
    pub fn before_rust(&self) -> bool {
        matches!(
            self,
            UnitState::RustGreen
                | UnitState::RustTried
                | UnitState::LastReady
                | UnitState::TestProgramReady
                | UnitState::TestProgramStale
                | UnitState::NoTestProgram
        )
    }

    /// A piece that stays C for now: it holds main and cannot move yet, or
    /// no test program can check it. Neither is counted among the pieces
    /// that can move.
    pub fn stays_c(&self) -> bool {
        matches!(self, UnitState::MovesLast | UnitState::NoTestPossible)
    }

    /// Its Rust is accepted and counted in Rust: done, or done with a
    /// re-check due ([`UnitState::RecheckDue`]).
    pub fn in_rust(&self) -> bool {
        matches!(
            self,
            UnitState::Migrated(_) | UnitState::OriginUnknown | UnitState::RecheckDue(_)
        )
    }

    /// A pending unit whose test program is missing or out of date.
    pub fn needs_test_program(&self) -> bool {
        matches!(self, UnitState::TestProgramStale | UnitState::NoTestProgram)
    }
}

/// A file's state (§2.3): its own, or its owning unit's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileState {
    /// 1 `? missing`: the facts record it, the tree does not have it.
    Missing,
    /// 2 `! changed since scan`.
    Changed,
    /// 3 `+ not scanned yet`.
    New,
    /// 4 `· header`.
    Header,
    /// Owned by a unit (index into the snapshot's units): the unit's state.
    Owned(usize),
    /// 5 `– no exported functions`.
    NoExports,
    /// 6 `○ not in the plan`.
    NotInPlan,
    /// `⊖ not part of this tool`: a project file a file-list target neither
    /// lists nor reaches (greyed; no act takes it).
    NotInTool,
}

/// One function of a file, from the facts' symbol records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionInfo {
    /// Its name.
    pub name: String,
    /// 1-based first line.
    pub line: u32,
    /// Named in its owning unit's `symbols`: it takes the unit's state.
    /// Otherwise it is internal (dim, no glyph).
    pub in_unit: bool,
}

/// One file of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    /// Repo-relative path, `/`-separated (untrusted: display-filtered).
    pub path: String,
    /// Its state.
    pub state: FileState,
    /// The non-blocked unit whose `files` hold it, when one does.
    pub owner: Option<usize>,
    /// Its functions in span order.
    pub functions: Vec<FunctionInfo>,
}

/// One plan unit's derived facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitInfo {
    /// Its state.
    pub state: UnitState,
    /// Its crate is code the harness knows: its content hash equals a
    /// recorded attempt's candidate digest, or its file-set hash equals the
    /// stored verdict's `rust_crate` (what the oracle last judged). Only
    /// then is Re-check offered.
    pub known_code: bool,
    /// It is done, and how strong its test program is could not be measured
    /// ([`harness_core::test_program::Unmeasured`], not one measured in
    /// part): shown as a piece that needs attention wherever pieces are
    /// listed. It is in Rust all the same, so nothing waits for it: only
    /// another harness can clear it.
    pub not_measured: bool,
}

/// Why a piece [`UnitInfo::not_measured`] is listed as needing attention,
/// for its state line.
pub const NOT_MEASURED: &str = "how strong its test program is could not be measured";

/// The same with what to do, for a list of pieces.
pub const NOT_MEASURED_SHORT: &str =
    "how strong its test program is could not be measured, by a fault of the harness — a newer \
     one may: Measure its test program again";

impl UnitInfo {
    /// Its state's glyph and word, as every list of pieces shows them.
    pub fn label(&self) -> (&'static str, String) {
        if self.not_measured {
            ("⚠", "needs attention".into())
        } else {
            (self.state.glyph(), self.state.word())
        }
    }

    /// [`Self::label`]'s word where a row is narrow.
    pub fn short_word(&self) -> String {
        if self.not_measured {
            "attention".into()
        } else {
            self.state.short_word()
        }
    }
}

/// Non-zero counts of the action states and the migrated share of a subtree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rollup {
    /// Files failing.
    pub failing: usize,
    /// Files needing attention.
    pub attention: usize,
    /// Files changed since the scan.
    pub changed: usize,
    /// Files not scanned yet.
    pub new: usize,
    /// Files missing.
    pub missing: usize,
    /// Files migrated (those due a re-check among them).
    pub migrated: usize,
    /// Of the migrated, files whose piece is due a re-check
    /// ([`UnitState::RecheckDue`]): said apart in words, never as needing
    /// attention.
    pub recheck: usize,
    /// Files verified with no recorded origin.
    pub origin_unknown: usize,
    /// Files that can be migrated (owned, or with exports but not planned).
    pub migratable: usize,
    /// `migrated` and `migratable` count pieces, not files: a folder's
    /// pieces that can move, and of them those in Rust (the count every
    /// sentence about moving uses), once there is a plan.
    pub in_pieces: bool,
}

impl Rollup {
    /// `✗2 ⚠1 ✓3/11 (+1 ✓?)`: the non-zero counts; empty when all are zero.
    pub fn text(&self) -> String {
        let mut parts = Vec::new();
        for (glyph, n) in [
            ("✗", self.failing),
            ("⚠", self.attention),
            ("!", self.changed),
            ("+", self.new),
            ("?", self.missing),
        ] {
            if n > 0 {
                parts.push(format!("{glyph}{n}"));
            }
        }
        if self.migratable > 0 {
            parts.push(format!("✓{}/{}", self.migrated, self.migratable));
        }
        if self.origin_unknown > 0 {
            parts.push(format!("(+{} ✓?)", self.origin_unknown));
        }
        parts.join(" ")
    }

    /// The same counts in words, for the View's title and summary: "1
    /// needs attention · 0 of 13 C files in Rust". Files, not units: a unit
    /// may hold several files, and a file no unit holds yet counts too.
    pub fn words(&self) -> String {
        let mut parts = Vec::new();
        let files = |n: usize| if n == 1 { "file" } else { "files" };
        for (n, one, many) in [
            (self.failing, "failing", "failing"),
            (self.attention, "needs attention", "need attention"),
            (self.recheck, "to re-check", "to re-check"),
            (
                self.changed,
                "changed since the scan",
                "changed since the scan",
            ),
            (self.new, "not scanned yet", "not scanned yet"),
            (self.missing, "missing", "missing"),
        ] {
            if n > 0 {
                parts.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        }
        if self.migratable > 0 && self.in_pieces {
            parts.push(match (self.migrated, self.migratable) {
                (0, 1) => "its one piece that can move is not in Rust yet".to_string(),
                (_, 1) => "its one piece that can move is in Rust".to_string(),
                (1, m) => format!("1 of its {m} pieces that can move is in Rust"),
                (d, m) => format!("{d} of its {m} pieces that can move are in Rust"),
            });
        } else if self.migratable > 0 {
            parts.push(format!(
                "{} of {} C {} in Rust",
                self.migrated,
                self.migratable,
                files(self.migratable)
            ));
        }
        if self.origin_unknown > 0 {
            parts.push(format!(
                "{} more verified, origin not recorded",
                self.origin_unknown
            ));
        }
        parts.join(" · ")
    }
}

/// The tree's facts: files sorted by path, and per-unit states.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Files {
    /// Every file of the tree: the listed ones and the missing ones, by path.
    pub files: Vec<FileInfo>,
    /// Per snapshot unit (same index).
    pub units: Vec<UnitInfo>,
}

impl Files {
    /// The file at `path`.
    pub fn file(&self, path: &str) -> Option<&FileInfo> {
        self.files
            .binary_search_by(|f| f.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.files[i])
    }

    /// The pieces holding a file under `dir` (`""`: every file), by index.
    pub fn pieces_in(&self, dir: &str) -> std::collections::BTreeSet<usize> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        self.files
            .iter()
            .filter(|f| f.path.starts_with(&prefix))
            .filter_map(|f| match f.state {
                FileState::Owned(u) => Some(u),
                _ => None,
            })
            .collect()
    }

    /// The rollup of the files under `dir` (`""`: every file).
    pub fn rollup(&self, dir: &str) -> Rollup {
        let mut r = Rollup::default();
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        for f in self.files.iter().filter(|f| f.path.starts_with(&prefix)) {
            match &f.state {
                FileState::Missing => r.missing += 1,
                FileState::Changed => r.changed += 1,
                FileState::New => r.new += 1,
                FileState::NotInPlan => r.migratable += 1,
                FileState::Owned(u) => {
                    r.migratable += 1;
                    if self.units.get(*u).is_some_and(|i| i.not_measured) {
                        r.attention += 1;
                    }
                    match self.units.get(*u).map(|i| &i.state) {
                        Some(UnitState::Failing) => r.failing += 1,
                        Some(UnitState::Attention(_)) => r.attention += 1,
                        Some(UnitState::Migrated(_)) => r.migrated += 1,
                        Some(UnitState::RecheckDue(_)) => {
                            r.migrated += 1;
                            r.recheck += 1;
                        }
                        Some(UnitState::OriginUnknown) => r.origin_unknown += 1,
                        _ => {}
                    }
                }
                FileState::Header | FileState::NoExports | FileState::NotInTool => {}
            }
        }
        r
    }
}

/// A unit's crate is code the harness knows (see [`UnitInfo::known_code`]).
pub fn known_code(unit: &UnitView) -> bool {
    let Some(digest) = unit.crate_digest.as_deref() else {
        return false;
    };
    let recorded = unit
        .attempts
        .iter()
        .any(|a| !a.record.candidate_digest.is_empty() && a.record.candidate_digest == digest);
    let judged = unit.report.verdict.state == VerdictState::Present
        && unit
            .verdict
            .as_ref()
            .is_some_and(|v| !v.inputs.rust_crate.is_empty())
        && !unit.report.verdict.stale.iter().any(|s| s == "rust-crate");
    recorded || judged
}

/// The plan lists an exported variable of `unit` that its last verdict did
/// not expect (true too when that verdict cannot be read: the plan's list
/// is what is new).
pub fn exports_gained(unit: &UnitView) -> bool {
    let recorded = unit
        .verdict
        .as_ref()
        .map(|v| v.inputs.variables.as_slice())
        .unwrap_or_default();
    unit.unit.variables.iter().any(|n| !recorded.contains(n))
}

/// A GREEN attempt of the unit that can be accepted (the menu's rule).
pub fn acceptable(unit: &UnitView) -> Option<&str> {
    unit.attempts
        .iter()
        .find(|a| {
            a.record.outcome == "green"
                && a.last_result() == "green"
                && a.bound
                && !a.record.promoted
        })
        .map(|a| a.record.id.as_str())
}

/// A try at the unit's test program stopped at a hand-off: the piece
/// waits for an answer, as for a try at its Rust (the whole-journey check,
/// item 7), while a new test program is what it needs
/// ([`UnitView::held_up_by`]).
pub fn driver_waiting(unit: &UnitView) -> bool {
    unit.held_up_by().any(|w| w.is_driver())
}

/// A unit's state (§2.3, first match wins).
pub fn unit_state(unit: &UnitView) -> UnitState {
    let r = &unit.report;
    let status = r.status.as_str();
    if status == "blocked" {
        return UnitState::Blocked;
    }
    // A live writer is writing its records right now: whatever looked
    // inconsistent is that write, not a cause to fix.
    if let Some(busy) = r
        .write_in_flight
        .as_ref()
        .and_then(|holder| Busy::of_command(&holder.command, &unit.unit.id))
    {
        return UnitState::Busy(busy);
    }
    if let Some(id) = &r.promotion_interrupted {
        return UnitState::Attention(Cause::PromotionInterrupted {
            attempt: id.clone(),
            unit: unit.unit.id.clone(),
        });
    }
    // The specific causes first: harness-core also calls a verified unit
    // whose verdict went stale a contradiction. The C changed since planning
    // only while the plan says so: once `plan` re-approved it, a verdict
    // still stale on its source needs a Re-check (review ENG-2).
    let present = r.verdict.state == VerdictState::Present;
    if let Some(part) = &r.part_out_of_date {
        return UnitState::Attention(Cause::PartOutOfDate(part.clone()));
    }
    if !r.source_fresh {
        return UnitState::Attention(Cause::SourceChanged);
    }
    // Its Rust was accepted on the word of a test program whose check does
    // not count today: said before what that Rust's own check says, as the
    // plan run says it.
    if let Some(l) = r
        .test_program_leaning
        .as_ref()
        .filter(|_| matches!(status, "verified" | "merged"))
    {
        return UnitState::Attention(Cause::TestProgramCheck {
            why: l.why.clone(),
            way_out: l.way_out.clone(),
            measure: l.measuring_clears(),
        });
    }
    // A verdict that came with an adopted folder is a claim until it is
    // run here: said before anything it claims.
    if present && r.made_elsewhere {
        return UnitState::Attention(Cause::MadeElsewhere {
            unit: unit.unit.id.clone(),
        });
    }
    if unit.crate_digest.is_some() && !known_code(unit) {
        return UnitState::Attention(if present {
            Cause::ChangedOutside
        } else {
            Cause::NoEvidence
        });
    }
    if present && !r.verdict.stale.is_empty() {
        // Only a re-check is due, and nothing its Rust answers for changed (a
        // piece it is checked with did, its test program was replaced, it was
        // checked on single runs): said so — calmly on an accepted green
        // piece, where nothing is the person's to fix (a Re-check, or a plan
        // run's end, brings it up to date).
        if let Some(n) = &r.not_judged {
            return UnitState::Attention(Cause::NotJudged {
                why: r.stale_in_words(),
                pieces: n.pieces.clone(),
            });
        }
        if r.a_quiet_recheck_is_due() {
            let mut changed = r.changed_callees.clone();
            let named = !changed.is_empty() || r.only_callees_changed();
            changed.extend(
                (r.verdict.stale.iter())
                    .filter(|s| !(named && *s == "dependencies"))
                    .cloned(),
            );
            if matches!(status, "verified" | "merged") && r.verdict.green == Some(true) {
                return UnitState::RecheckDue(changed);
            }
            return UnitState::Attention(Cause::CalleeChanged(changed));
        }
        // Out of date only because the plan changed the variables its Rust
        // must define: said so.
        if r.verdict.stale.iter().all(|s| s == "exports") {
            return UnitState::Attention(Cause::ExportsChanged {
                gained: exports_gained(unit),
            });
        }
        return UnitState::Attention(Cause::StaleVerdict);
    }
    if r.contradiction {
        return UnitState::Attention(Cause::Contradiction);
    }
    if present && r.verdict.green == Some(false) {
        return match r.rust_only_cut_off {
            true => UnitState::Attention(Cause::OnlyCutOff),
            false => UnitState::Failing,
        };
    }
    let done = matches!(status, "verified" | "merged");
    if done && r.fresh_green() {
        return match &unit.provenance {
            ProvenanceView::Pipeline(_) => UnitState::Migrated(Origin::Pipeline),
            ProvenanceView::Steered(_) if unit.made_faster() => UnitState::Migrated(Origin::Faster),
            ProvenanceView::Steered(_) => UnitState::Migrated(Origin::Steered),
            ProvenanceView::Chat(_) => UnitState::Migrated(Origin::Chat),
            ProvenanceView::Human { .. } => UnitState::Migrated(Origin::Human),
            ProvenanceView::None | ProvenanceView::Ambiguous(_) => UnitState::OriginUnknown,
        };
    }
    if status == "pending" {
        // One whose answer is kept is judged before anything is asked.
        if unit.only_kept() {
            return UnitState::Kept;
        }
        // An attempt stopped at a hand-off waits for its answer, not a new
        // attempt (fix pass, item 3).
        if unit.attempts.iter().any(|a| unit.goes_on(a)) || driver_waiting(unit) {
            return UnitState::Waiting;
        }
        // The piece holding `main` moves last: while another piece is
        // still C, or its judge (the whole-program check) is not set up,
        // it waits; then it moves like any piece, with no test program (a
        // piece that calls others moves, its callees linked as the program
        // stands).
        if let Some(p) = unit.program_start() {
            if acceptable(unit).is_some() {
                return UnitState::RustGreen;
            }
            if !p.can_move() {
                return UnitState::MovesLast;
            }
            return if unit.attempts.is_empty() {
                UnitState::LastReady
            } else {
                UnitState::RustTried
            };
        }
        // Asked for its test program, the model answered that none can
        // check it: it stays C until its C changes or a test program
        // appears.
        if unit.no_test_possible() && acceptable(unit).is_none() {
            return UnitState::NoTestPossible;
        }
        return if acceptable(unit).is_some() {
            UnitState::RustGreen
        } else if !unit.attempts.is_empty() {
            UnitState::RustTried
        } else {
            match unit.driver {
                DriverState::Validated => UnitState::TestProgramReady,
                DriverState::Stale => UnitState::TestProgramStale,
                DriverState::None => UnitState::NoTestProgram,
            }
        };
    }
    UnitState::Other(status.to_string())
}

/// `unit` in state `state` as the plan run's one rule reads a piece
/// ([`harness_core::plan_run::plan_run`]): the cockpit's states folded into
/// the rule's, with the step each would take next.
pub fn run_piece(unit: &UnitView, state: &UnitState) -> harness_core::plan_run::Piece {
    use harness_core::plan_run::{Now, Piece, Start, Step};
    let start = unit.program_start().map(|p| Start {
        still_c: p.still_c.clone(),
        check_off: p.check_off.clone(),
    });
    let test_program = Step::TestProgram {
        again: unit.driver == DriverState::Stale,
        earlier_try: unit
            .driver_attempts
            .iter()
            .any(|a| a.outcome != "in-progress"),
    };
    let earlier_try = unit
        .attempts
        .iter()
        .any(|a| a.record.outcome != "in-progress");
    let rust = if start.is_some() {
        Step::Start { earlier_try }
    } else {
        Step::Rust { earlier_try }
    };
    let first = (unit.comes_first()).filter(|_| !harness_core::allowed::in_rust(&unit.unit));
    let next = match first {
        Some(First::Measure) => Step::Measure { then_rust: true },
        _ if unit.rust_next() => rust,
        _ => test_program,
    };
    let now = match state {
        UnitState::Blocked => harness_core::plan_run::set_aside(&unit.report),
        UnitState::Busy(_) => Now::Busy,
        UnitState::Attention(_) | UnitState::Other(_) => Now::NeedsAttention(state.word()),
        UnitState::Failing => Now::Failing,
        UnitState::Migrated(_) | UnitState::OriginUnknown | UnitState::RecheckDue(_) => Now::InRust,
        UnitState::RustGreen => Now::GreenWaits(acceptable(unit).unwrap_or_default().to_string()),
        UnitState::Kept => Now::Kept(
            next,
            (unit.waiting.iter())
                .filter(|w| w.not_judged.is_some())
                .map(|w| harness_core::plan_run::KeptTry::before(w, next, None))
                .collect(),
        ),
        UnitState::Waiting
        | UnitState::ChatAnswering
        | UnitState::WaitsForProject
        | UnitState::RunStops => Now::Waiting(match first {
            Some(First::Measure) => Step::Measure { then_rust: true },
            _ if driver_waiting(unit) => test_program,
            _ => next,
        }),
        UnitState::MovesLast => Now::MovesLast,
        UnitState::NoTestPossible => Now::StaysC,
        // Only what the person does helps: no run asks a model instead.
        UnitState::RustTried
        | UnitState::LastReady
        | UnitState::TestProgramReady
        | UnitState::TestProgramStale
        | UnitState::NoTestProgram
            if first == Some(First::Person) =>
        {
            let words = unit.report.test_program_words();
            Now::NeedsAttention(words.unwrap_or_else(|| state.word()))
        }
        UnitState::RustTried
        | UnitState::LastReady
        | UnitState::TestProgramReady
        | UnitState::TestProgramStale
        | UnitState::NoTestProgram => Now::Next(next),
    };
    Piece {
        id: unit.unit.id.clone(),
        now,
        cannot_move: unit.cannot_move.clone(),
        start,
    }
}

/// Whether a partner in state `s` leaves a piece that is due a re-check
/// calm: the partner is only due a re-check itself, or a harness command is
/// at work on it right now (its own re-check, or its Accept). The second
/// matters for the seconds a Re-check runs: the piece being re-checked is
/// still out of date until its new verdict is written, and without it every
/// piece checked with it would read "needs attention" for those seconds
/// (the third real run, 2026-12-10).
fn partner_is_calm(s: &UnitState) -> bool {
    matches!(s, UnitState::RecheckDue(_) | UnitState::Busy(_))
}

/// Each unit's state ([`unit_state`]), less the calm of
/// [`UnitState::RecheckDue`] where a piece it is checked with, linked as its
/// accepted Rust, is out of date itself in another way (red, its record
/// missing, its own C or Rust changed…): that piece needs attention as it
/// did before. A piece it is checked with that is only due a re-check
/// itself leaves it calm. One pass is enough: the list is transitive.
pub fn unit_states(snapshot: &Snapshot) -> Vec<UnitState> {
    let first: Vec<UnitState> = snapshot.units.iter().map(unit_state).collect();
    let due: BTreeSet<&str> = snapshot
        .units
        .iter()
        .zip(&first)
        .filter(|(_, s)| partner_is_calm(s))
        .map(|(u, _)| u.unit.id.as_str())
        .collect();
    let calm = |id: &str| due.contains(id);
    snapshot
        .units
        .iter()
        .zip(&first)
        .map(|(u, s)| match s {
            UnitState::RecheckDue(changed) if !u.stale_callees.iter().all(|c| calm(c)) => {
                UnitState::Attention(Cause::CalleeChanged(changed.clone()))
            }
            s => s.clone(),
        })
        .collect()
}

/// The states of every file, function and unit (see the module docs).
pub fn build(snapshot: &Snapshot, walk: &TreeWalk) -> Files {
    let units: Vec<UnitInfo> = snapshot
        .units
        .iter()
        .zip(unit_states(snapshot))
        .map(|(u, state)| UnitInfo {
            not_measured: matches!(state, UnitState::Migrated(_) | UnitState::OriginUnknown)
                && u.is_noted(),
            state,
            known_code: known_code(u),
        })
        .collect();
    // file → its non-blocked owner (the first in plan order).
    let mut owners: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, u) in snapshot.units.iter().enumerate() {
        if u.report.status == "blocked" {
            continue;
        }
        for f in &u.unit.files {
            owners.entry(f.as_str()).or_insert(i);
        }
    }
    let facts = snapshot.facts.as_ref();
    let recorded: BTreeSet<&str> = facts
        .map(|f| f.files.iter().map(|r| r.path.as_str()).collect())
        .unwrap_or_default();
    // Changed since the scan: a changed or gone record, and a recorded file
    // whose includes now land elsewhere (the core's rule counts it there).
    let mut stale: BTreeSet<&str> = snapshot
        .facts_state
        .as_ref()
        .map(|s| s.stale_paths.iter().map(String::as_str).collect())
        .unwrap_or_default();
    stale.extend(
        snapshot
            .unrecorded
            .iter()
            .map(String::as_str)
            .filter(|p| recorded.contains(p)),
    );
    let unseen: BTreeSet<&str> = snapshot
        .unrecorded
        .iter()
        .map(String::as_str)
        .filter(|p| !recorded.contains(p))
        .collect();
    // Functions per file, in span order.
    let mut functions: BTreeMap<&str, Vec<(u32, &str, bool)>> = BTreeMap::new();
    if let Some(facts) = facts {
        for s in facts.symbols.iter().filter(|s| s.kind == "function") {
            functions.entry(s.file.as_str()).or_default().push((
                s.span.0,
                s.name.as_str(),
                s.visibility == "public",
            ));
        }
    }
    let mut paths: BTreeSet<&str> = walk.listed.iter().map(String::as_str).collect();
    paths.extend(walk.absent.iter().map(String::as_str));
    let files = paths
        .into_iter()
        .map(|path| {
            let owner = owners.get(path).copied();
            let mut fns = functions.get(path).cloned().unwrap_or_default();
            fns.sort();
            // Before the one-row-per-name cut: a public definition in any
            // `#if` branch makes the file export (review NEW-11).
            let public = fns.iter().any(|(_, _, public)| *public);
            // One row per name: the scanner records each `#if` branch's
            // definition (review ENG-7); the first span stands for them.
            let mut named = BTreeSet::new();
            fns.retain(|(_, name, _)| named.insert(*name));
            let state = if walk.absent.contains(path) {
                FileState::Missing
            } else if unseen.contains(path) {
                // A file a scan would add (a file-list tool's new file, or a
                // header an include now reaches): part of the tool, not
                // scanned yet — never "changed".
                FileState::New
            } else if walk.not_in_tool.contains(path) {
                FileState::NotInTool
            } else if stale.contains(path) {
                FileState::Changed
            } else if facts.is_none()
                && path.ends_with(".h")
                && snapshot
                    .target
                    .files()
                    .is_some_and(|list| list.iter().all(|f| f.path != path))
            {
                // Before a file-list tool's first scan nothing says which
                // headers its files reach: a header it does not list is
                // shown neutrally, neither new nor outside, until the scan
                // decides.
                FileState::Header
            } else if !recorded.contains(path) {
                if facts.is_none() {
                    // Before any scan, every file is not scanned yet.
                    FileState::New
                } else {
                    // Scanned, unrecorded, and not one the core's rule says
                    // a scan would add (`unseen` above): the scan leaves it
                    // out, so it is not part of the tool.
                    FileState::NotInTool
                }
            } else if let Some(u) = owner {
                // A file owned by a unit takes its owner's state — a header
                // in a unit's files too (review ENG-12).
                FileState::Owned(u)
            } else if path.ends_with(".h") {
                FileState::Header
            } else if !public {
                FileState::NoExports
            } else {
                FileState::NotInPlan
            };
            let unit_symbols: BTreeSet<&str> = owner
                .and_then(|u| snapshot.units.get(u))
                .map(|u| u.unit.symbols.iter().map(String::as_str).collect())
                .unwrap_or_default();
            FileInfo {
                path: path.to_string(),
                state,
                owner,
                functions: fns
                    .into_iter()
                    .map(|(line, name, _)| FunctionInfo {
                        name: name.to_string(),
                        line,
                        in_unit: unit_symbols.contains(name),
                    })
                    .collect(),
            }
        })
        .collect();
    Files { files, units }
}

/// The tree's mark for a project file the open tool does not list: a mark
/// of its own (the Features legend's `◌` means "still all C"),
/// listed in the help's States.
pub const NOT_IN_TOOL: &str = "⊖";

/// A file state's glyph and word, given the tree's unit states.
pub fn file_label(files: &Files, state: &FileState) -> (&'static str, String) {
    match state {
        FileState::Missing => ("?", "missing".into()),
        FileState::Changed => ("!", "changed since scan".into()),
        FileState::New => ("+", "not scanned yet".into()),
        FileState::Header => ("·", "header".into()),
        FileState::NoExports => ("–", "no exported functions".into()),
        FileState::NotInPlan => ("○", "not in the plan".into()),
        FileState::NotInTool => (NOT_IN_TOOL, "not part of this tool".into()),
        FileState::Owned(u) => match files.units.get(*u) {
            Some(info) => info.label(),
            None => ("·", "owned".into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_core::attempts::{attempt_dir, AttemptRecord};
    use harness_core::facts::{FileRecord, SymbolRecord};
    use harness_core::ledger::Ledger;
    use std::path::PathBuf;

    /// A file-list tool's tree (docs/PROJECT-MAP-DESIGN.md §3.7): its listed
    /// files and the headers the facts record them reaching, under their
    /// real folders, in their states; the project's other C files greyed as
    /// "not part of this tool", counted nowhere, offering no Scan; nothing
    /// of the ledger listed or noted as a skipped folder.
    #[cfg(feature = "tui")]
    #[test]
    fn a_file_list_tools_tree_shows_its_files_and_greys_the_rest() {
        use crate::testutil::{file_list_tool, LZG_TOOL};
        let dir = file_list_tool("tree-file-list");
        let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).expect("the tool reads");
        assert!(read.snapshot.target.files().is_some());
        assert_eq!(read.snapshot.ledger_rel(), "migration/tools/t-lzg");
        let files = build(&read.snapshot, &read.walk);
        let state = |p: &str| files.file(p).unwrap_or_else(|| panic!("{p}")).state.clone();
        assert!(matches!(state("src/lib/encode.c"), FileState::Owned(_)));
        assert!(matches!(state("src/tools/lzg.c"), FileState::Owned(_)));
        assert_eq!(state("src/lib/internal.h"), FileState::Header);
        assert_eq!(state("src/include/lzg.h"), FileState::Header);
        for outside in ["src/include/unused.h", "src/other/decode.c"] {
            assert_eq!(state(outside), FileState::NotInTool, "{outside}");
            assert_eq!(
                file_label(&files, &state(outside)),
                (NOT_IN_TOOL, "not part of this tool".to_string())
            );
        }
        assert!(
            files.files.iter().all(|f| !f.path.starts_with("migration")),
            "{:?}",
            files.files
        );
        assert!(read.walk.skipped_folders.is_empty(), "{:?}", read.walk);
        // Counted nowhere: two files to migrate, none new.
        assert_eq!(files.rollup("").text(), "✓0/2");
        assert_eq!(files.rollup("src/other").text(), "");
    }

    /// Before a file-list tool's first scan nothing says which headers its
    /// files reach: the headers it does not list are shown neutrally —
    /// neither "not scanned yet" (counted as new) nor outside the tool —
    /// and a `.c` it does not list is outside it already.
    #[cfg(feature = "tui")]
    #[test]
    fn before_a_scan_a_tools_headers_are_shown_neutrally() {
        use crate::testutil::{file_list_tool, LZG_TOOL};
        let dir = file_list_tool("tree-unscanned");
        let ledger = dir.0.join("migration/tools").join(LZG_TOOL);
        std::fs::remove_file(ledger.join("facts.jsonl")).unwrap();
        std::fs::remove_file(ledger.join("plan.toml")).unwrap();
        let read = crate::load::read_tool(&dir.0, Some(LZG_TOOL)).expect("the tool reads");
        assert!(read.snapshot.facts.is_none());
        let files = build(&read.snapshot, &read.walk);
        let state = |p: &str| files.file(p).unwrap_or_else(|| panic!("{p}")).state.clone();
        for header in [
            "src/include/lzg.h",
            "src/include/unused.h",
            "src/lib/internal.h",
        ] {
            assert_eq!(state(header), FileState::Header, "{header}");
        }
        assert_eq!(state("src/lib/encode.c"), FileState::New);
        assert_eq!(state("src/other/decode.c"), FileState::NotInTool);
        // Only the two listed files are new.
        assert_eq!(files.rollup("").new, 2);
    }

    /// The interrupted-Accept words are perf's, without the command perf
    /// names (docs/PERF-DESIGN.md §3.2): Re-check is the cockpit's own act
    /// (fix 6 of the newcomer walk), and no cause's words name a command a
    /// cockpit act does — only `harness override`, which none does.
    #[test]
    fn an_interrupted_accept_reads_as_perf_reads_it() {
        let cause = Cause::PromotionInterrupted {
            attempt: "a-1234".into(),
            unit: "u001".into(),
        };
        assert_eq!(
            cause.words("migration"),
            "an Accept of a-1234 was interrupted — Re-check with the judge to finish or undo it"
        );
        assert!(
            harness_core::perf::accept_interrupted_words("a-1234", "u001", None)
                .starts_with("an Accept of a-1234 was interrupted — Re-check u001")
        );
        assert_eq!(
            Cause::Contradiction.words("migration/tools/t-lzg"),
            "its record and its last check disagree — Re-check with the judge"
        );
        let made = Cause::MadeElsewhere {
            unit: "u-lorem".into(),
        };
        assert_eq!(
            made.words("migration/tools/t-lz4cli"),
            "its last check was not made in this folder on this computer — Re-check with the judge"
        );
        for c in [
            Cause::Contradiction,
            cause,
            Cause::SourceChanged,
            Cause::StaleVerdict,
            Cause::CalleeChanged(vec!["u-a".into()]),
            made,
        ] {
            let w = c.words("migration/tools/t-lzg");
            assert!(!w.contains("harness "), "{w}");
        }
    }

    const CASE: &str = "targets/tractor/cases/Hidden-Tests/B01_organic/read_scalefactors_lib";
    const LIB_C: &str = "test_case/src/lib.c";
    const LIB_H: &str = "test_case/include/lib.h";

    /// A scratch copy of a committed target (build products left out),
    /// removed on drop.
    struct Copy(PathBuf);

    impl Copy {
        fn of(rel: &str, tag: &str) -> Copy {
            fn copy(src: &Path, dst: &Path) {
                std::fs::create_dir_all(dst).unwrap();
                for entry in std::fs::read_dir(src).unwrap() {
                    let entry = entry.unwrap();
                    let name = entry.file_name();
                    if name == "target" || name == "build" || name == ".lock" {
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
            let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
            let dst = std::env::temp_dir()
                .join(format!("harness-tui-files-{tag}-{}", std::process::id()));
            crate::testutil::register(&dst);
            let _ = std::fs::remove_dir_all(&dst);
            copy(&repo.join(rel), &dst);
            Copy(dst.canonicalize().unwrap())
        }

        fn read(&self) -> (Snapshot, Files) {
            harness_core::adopt::testing::adopt(&self.0);
            let read = crate::load::read(&self.0).unwrap_or_else(|e| panic!("{e}"));
            let files = build(&read.snapshot, &read.walk);
            (read.snapshot, files)
        }

        fn state(&self, path: &str) -> FileState {
            self.read()
                .1
                .file(path)
                .unwrap_or_else(|| panic!("{path} not in the tree"))
                .state
                .clone()
        }

        fn unit(&self, id: &str) -> UnitInfo {
            let (snap, files) = self.read();
            let i = snap.units.iter().position(|u| u.unit.id == id).unwrap();
            files.units[i].clone()
        }

        /// `id`'s test program as `harness gen-driver --measure-again`
        /// leaves it: its record made on the project as it is now.
        fn test_program_measured(&self, id: &str) {
            harness_core::adopt::testing::adopt(&self.0);
            let ctx = harness_core::TargetContext::load(&self.0).unwrap();
            let ledger = Ledger::new(&self.0);
            let facts = Facts::load(&ledger.facts_path()).unwrap();
            let plan = harness_core::Plan::load(&ledger.plan_path()).unwrap();
            let unit = plan.units.iter().find(|u| u.id == id).unwrap();
            let lookup = harness_core::deps::Lookup::new(&plan);
            let now = harness_core::test_program::Now::read(&ctx, &facts, &lookup, unit).unwrap();
            let path = ledger.driver_validation_path(id);
            let mut record = harness_core::driver::DriverValidation::load(&path).unwrap();
            record.inputs.unit_source = now.unit_source;
            record.inputs.dependencies = now.dependencies.unwrap();
            record.store(&path).unwrap();
        }

        fn write(&self, rel: &str, text: &str) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn edit(&self, rel: &str, f: impl FnOnce(String) -> String) {
            let p = self.0.join(rel);
            let text = std::fs::read_to_string(&p).unwrap();
            std::fs::write(p, f(text)).unwrap();
        }

        fn record(&self, unit: &str, id: &str, f: impl FnOnce(&mut AttemptRecord)) {
            let dir = attempt_dir(&Ledger::new(&self.0), unit, id);
            let mut r = AttemptRecord::load(&dir).unwrap();
            f(&mut r);
            r.store(&dir).unwrap();
        }

        /// Record `rel` in the facts as the scanner would (its current hash),
        /// with `symbols` as (name, visibility, first line).
        fn scanned(&self, rel: &str, symbols: &[(&str, &str, u32)]) {
            let path = Ledger::new(&self.0).facts_path();
            let mut facts = Facts::load(&path).unwrap();
            facts.files.push(FileRecord {
                path: rel.into(),
                hash: harness_core::hash::file_hash(&self.0.join(rel)).unwrap(),
                includes: vec![],
            });
            facts.files.sort_by(|a, b| a.path.cmp(&b.path));
            for (name, visibility, line) in symbols {
                facts.symbols.push(SymbolRecord {
                    name: (*name).into(),
                    kind: "function".into(),
                    file: rel.into(),
                    visibility: (*visibility).into(),
                    signature: format!("int {name}(void)"),
                    span: (*line, *line + 1),
                });
            }
            facts.store(&path).unwrap();
        }
    }

    impl Drop for Copy {
        fn drop(&mut self) {
            harness_core::test_folders::remove_unless_failed(&self.0);
        }
    }

    /// A verdict that came with an adopted folder is marked made elsewhere,
    /// with the Re-check (and the command) that makes it here; once a
    /// verdict is written here after the adoption, the mark is gone.
    #[test]
    fn an_adopted_verdict_is_made_elsewhere_until_it_is_run_here() {
        let t = Copy::of(CASE, "made-elsewhere");
        harness_core::adopt::testing::adoption_file();
        std::thread::sleep(std::time::Duration::from_millis(20));
        harness_core::adopt::adopt(&t.0).unwrap();
        let (snap, files) = t.read();
        let id = snap.units[0].unit.id.clone();
        assert!(snap.units[0].report.made_elsewhere);
        let cause = Cause::MadeElsewhere { unit: id.clone() };
        assert_eq!(files.units[0].state, UnitState::Attention(cause.clone()));
        // The needs-attention list's words: the cause and the action.
        assert_eq!(
            cause.short(),
            "its last check was not made in this folder on this computer — Re-check with the judge"
        );
        // No command and no bracket (fix 6 of the newcomer walk).
        assert_eq!(
            cause.words("migration"),
            "its last check was not made in this folder on this computer — Re-check with the judge"
        );
        // Written here, after the adoption: no longer a claim, though it says
        // the same.
        let verdict = Ledger::new(&t.0).verdict_latest_path(&id);
        std::fs::write(&verdict, std::fs::read(&verdict).unwrap()).unwrap();
        harness_core::adopt::made_here(&t.0, &verdict).unwrap();
        assert_eq!(t.unit(&id).state, UnitState::Migrated(Origin::Pipeline));
    }

    /// The tractor case: its unit is migrated by the pipeline; its file takes
    /// the unit's state; the header is a header; the exported function is
    /// in the unit, the static one internal.
    #[test]
    fn the_tractor_case_is_migrated() {
        let t = Copy::of(CASE, "tractor");
        let (_, files) = t.read();
        assert_eq!(files.units[0].state, UnitState::Migrated(Origin::Pipeline));
        assert!(files.units[0].known_code);
        let lib = files.file(LIB_C).unwrap();
        assert_eq!(lib.state, FileState::Owned(0));
        assert_eq!(file_label(&files, &lib.state), ("✓", "done".into()));
        let fns: Vec<(&str, bool)> = lib
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f.in_unit))
            .collect();
        assert_eq!(
            fns,
            [
                ("test_case/src/lib.c::get_bits", false),
                ("read_scalefactors", true)
            ]
        );
        assert_eq!(files.file(LIB_H).unwrap().state, FileState::Header);
        assert_eq!(files.rollup("").text(), "✓1/1");
    }

    /// The piece holding `main` (DECISIONS 2026-12-13, "The program's start
    /// in Rust"): it moves last while another piece is still C or its judge
    /// is not set up; then it is ready, with no test program; then its
    /// tries take the stage words of any piece, and accepted it is done.
    #[test]
    fn the_program_start_moves_last_then_like_any_piece() {
        let t = Copy::of("targets/zopfli", "start-states");
        let (snap, files) = t.read();
        // Without the whole-program check, the core's own refusal is kept.
        t.edit("harness.toml", |s| {
            s.replace("[oracle.whole_program]", "[oracle.not_whole]")
        });
        let (off, _) = t.read();
        let refusal = off
            .unit("u-zopfli_bin")
            .and_then(|u| u.program_start()?.check_off.clone())
            .expect("the check is off");
        assert!(
            refusal.starts_with("u-zopfli_bin cannot move yet: it is judged as the whole program"),
            "{refusal}"
        );
        let i = snap
            .units
            .iter()
            .position(|u| u.unit.id == "u-zopfli_bin")
            .unwrap();
        let main = &snap.units[i];
        // As loaded: every other piece is still C (the same list the
        // command line refuses with), the whole-program check is set up.
        let p = main.program_start().expect("it holds main");
        assert_eq!(p.still_c.len(), 9, "{p:?}");
        assert!(p.still_c.contains(&"u-cache".to_string()), "{p:?}");
        assert!(!p.still_c.contains(&"u001-katajainen".to_string()));
        assert_eq!(p.check_off, None);
        assert_eq!(files.units[i].state, UnitState::MovesLast);
        assert!(snap
            .units
            .iter()
            .filter(|u| u.unit.id != "u-zopfli_bin")
            .all(|u| u.program_start().is_none()));
        let with = |still: &[&str], off: Option<&str>| {
            let mut u = main.clone();
            u.program = Some(crate::model::ProgramStart {
                still_c: still.iter().map(|s| s.to_string()).collect(),
                check_off: off.map(str::to_string),
            });
            u
        };
        // A: another piece still C — or only that one, which stays C for
        // good (no test found): the start cannot move after it either.
        assert_eq!(unit_state(&with(&["u-cache"], None)), UnitState::MovesLast);
        // A: every other piece in Rust, the whole-program check off.
        let off = with(&[], Some("u-zopfli_bin cannot move yet: …"));
        assert_eq!(unit_state(&off), UnitState::MovesLast);
        // B: nothing in its way, no try yet; never a test-program state.
        let ready = with(&[], None);
        assert_eq!(unit_state(&ready), UnitState::LastReady);
        assert!(UnitState::LastReady.before_rust());
        assert!(!UnitState::LastReady.needs_test_program());
        assert!(!UnitState::LastReady.stays_c());
        assert!(UnitState::MovesLast.stays_c());
        // Its tries: one from the scale-factors fixture, made the start's.
        let (lib, _) = Copy::of(crate::testutil::READ_SCALEFACTORS, "start-try").read();
        let mut a = lib.units[0].attempts[0].clone();
        a.bound = true;
        a.record.promoted = false;
        let tried = |outcome: &str, result: &str| {
            let mut u = ready.clone();
            let mut a = a.clone();
            a.record.outcome = outcome.into();
            if let Some(t) = a.record.turns.last_mut() {
                t.result = result.into();
            }
            if outcome == "in-progress" {
                u.waiting = vec![harness_core::waiting::WaitingTry {
                    unjudged: false,
                    record: a.record.clone(),
                    dir: Default::default(),
                    traces: Default::default(),
                    request: None,
                    written: None,
                    not_judged: None,
                    beyond: None,
                }];
            }
            u.attempts = vec![a];
            u
        };
        assert_eq!(unit_state(&tried("in-progress", "")), UnitState::Waiting);
        assert_eq!(unit_state(&tried("red", "red")), UnitState::RustTried);
        assert_eq!(unit_state(&tried("green", "green")), UnitState::RustGreen);
        // A green try waiting for Accept is said so even while it cannot
        // move (as before).
        let mut green_a = tried("green", "green");
        green_a.program = with(&["u-cache"], None).program;
        assert_eq!(unit_state(&green_a), UnitState::RustGreen);
        // Failing: its last check red.
        let mut failing = tried("red", "red");
        failing.report.verdict.state = harness_core::status::VerdictState::Present;
        failing.report.verdict.green = Some(false);
        assert_eq!(unit_state(&failing), UnitState::Failing);
        // C: accepted, its check green and fresh — done like any piece, its
        // check out of date only because another piece changed: re-check.
        let mut done = ready.clone();
        done.report.status = "verified".into();
        done.report.verdict.state = harness_core::status::VerdictState::Present;
        done.report.verdict.green = Some(true);
        assert_eq!(unit_state(&done), UnitState::OriginUnknown);
        assert!(unit_state(&done).in_rust());
        done.report.verdict.stale = vec!["dependencies".into()];
        done.report.changed_callees = vec!["u-cache".into()];
        assert_eq!(
            unit_state(&done),
            UnitState::RecheckDue(vec!["u-cache".into()])
        );
        assert_eq!(
            callee_changed(&["u-cache".to_string()]),
            "a piece it is checked with changed: u-cache"
        );
    }

    /// The card's lines under the state of the piece holding `main`: in A
    /// the pieces still C, five then "and N more", or the core's own
    /// refusal for the check that is not set up; in B the last piece,
    /// checked as the whole program; nothing once it is in Rust.
    #[test]
    fn the_start_card_says_what_is_in_its_way() {
        let (snap, _) = Copy::of("targets/zopfli", "start-card").read();
        let main = snap.unit("u-zopfli_bin").unwrap();
        let lines = program_start_lines(main, &UnitState::MovesLast, None, true);
        assert_eq!(
            lines,
            [
                MOVES_LAST_WHY.to_string(),
                format!(
                    "Still C: {} and 4 more.",
                    main.program_start().unwrap().still_c[..5].join(", ")
                )
            ]
        );
        let mut off = main.clone();
        off.program = Some(crate::model::ProgramStart {
            still_c: Vec::new(),
            check_off: Some(
                "u-zopfli_bin cannot move yet: it is judged as the whole program, and the \
                 whole-program check is not configured for this target (add \
                 [oracle.whole_program] args = [...] to harness.toml)"
                    .into(),
            ),
        });
        let lines = program_start_lines(&off, &UnitState::MovesLast, None, true);
        assert_eq!(lines.len(), 2, "{lines:?}");
        // In plain words: no file or section name on the screen.
        assert_eq!(lines[1], crate::model::JUDGE_OFF_LINE, "{lines:?}");
        assert!(!lines[1].contains("harness.toml"), "{lines:?}");
        assert_eq!(
            off.program_start().unwrap().why_not().as_deref(),
            Some(crate::model::JUDGE_OFF)
        );
        assert_eq!(
            program_start_lines(main, &UnitState::LastReady, None, true),
            [LAST_READY_WHY.to_string()]
        );
        assert!(program_start_lines(main, &UnitState::OriginUnknown, None, true).is_empty());
        let other = snap.unit("u-cache").unwrap();
        assert!(program_start_lines(other, &UnitState::MovesLast, None, true).is_empty());
    }

    /// zopfli: u001 (the M0 layout; the source moved on) is verified with no
    /// recorded origin — and its crate is known through the verdict's
    /// `rust_crate`, so Re-check stays available; 10 units are planned; one
    /// unit owns 3 files; headers are headers.
    #[test]
    fn zopfli_reads_as_its_ledger_says() {
        let t = Copy::of("targets/zopfli", "zopfli");
        let (snap, files) = t.read();
        let u001 = snap
            .units
            .iter()
            .position(|u| u.unit.id == "u001-katajainen")
            .unwrap();
        assert_eq!(files.units[u001].state, UnitState::OriginUnknown);
        assert!(
            files.units[u001].known_code,
            "Re-check through the verdict's rust_crate"
        );
        let planned = files
            .units
            .iter()
            .filter(|u| u.state == UnitState::NoTestProgram)
            .count();
        assert_eq!(planned, 9);
        // Only the piece holding main waits (it moves last); the pieces that call others
        // move (docs/BEYOND-LEAVES-DESIGN.md §5).
        let stays: Vec<&str> = files
            .units
            .iter()
            .zip(&snap.units)
            .filter(|(i, _)| i.state == UnitState::MovesLast)
            .map(|(_, u)| u.unit.id.as_str())
            .collect();
        assert_eq!(stays, ["u-zopfli_bin"]);
        let three = snap
            .units
            .iter()
            .position(|u| u.unit.files.len() == 3)
            .expect("a 3-file piece");
        for f in &snap.units[three].unit.files {
            assert_eq!(files.file(f).unwrap().state, FileState::Owned(three), "{f}");
        }
        assert_eq!(
            files.file("src/zopfli/cache.h").unwrap().state,
            FileState::Header
        );
        assert_eq!(files.rollup("").text(), "✓0/13 (+1 ✓?)");
        assert_eq!(files.rollup("src/zopfli").text(), "✓0/13 (+1 ✓?)");
    }

    /// Rules 1–3: a deleted file is missing, an edited `.c` and an edited
    /// header are changed since the scan, a new file is not scanned yet. The
    /// conflict: a header edit also makes the unit's verdict stale — the
    /// file says changed, the unit needs attention (its C changed).
    #[test]
    fn missing_changed_and_new_files() {
        let t = Copy::of(CASE, "fresh");
        t.write("test_case/src/new.c", "int fresh(void) { return 1; }\n");
        assert_eq!(t.state("test_case/src/new.c"), FileState::New);
        t.edit(LIB_H, |s| format!("{s}\n/* edited */\n"));
        assert_eq!(t.state(LIB_H), FileState::Changed);
        assert_eq!(
            t.unit("u-lib").state,
            UnitState::Attention(Cause::SourceChanged)
        );
        t.edit(LIB_C, |s| format!("/* edited */\n{s}"));
        assert_eq!(t.state(LIB_C), FileState::Changed);
        std::fs::remove_file(t.0.join(LIB_H)).unwrap();
        assert_eq!(t.state(LIB_H), FileState::Missing);
        let (_, files) = t.read();
        assert_eq!(files.rollup("").text(), "!1 +1 ?1");
    }

    /// Rules 5 and 6: a scanned `.c` with no public function is never
    /// planned; one with a public function that no unit holds is not in the
    /// plan.
    #[test]
    fn static_only_and_unowned_files() {
        let t = Copy::of(CASE, "unowned");
        t.write(
            "test_case/src/helpers.c",
            "static int h(void) { return 0; }\n",
        );
        t.write("test_case/src/extra.c", "int extra(void) { return 0; }\n");
        t.scanned(
            "test_case/src/helpers.c",
            &[("test_case/src/helpers.c::h", "internal", 1)],
        );
        t.scanned("test_case/src/extra.c", &[("extra", "public", 1)]);
        let (_, files) = t.read();
        assert_eq!(
            files.file("test_case/src/helpers.c").unwrap().state,
            FileState::NoExports
        );
        assert_eq!(
            files.file("test_case/src/extra.c").unwrap().state,
            FileState::NotInPlan
        );
        assert_eq!(files.rollup("").text(), "✓1/2");
    }

    /// No facts: every listed file is not scanned yet and there are no
    /// units. No plan: a public `.c` is not in the plan.
    #[test]
    fn no_facts_and_no_plan() {
        let t = Copy::of(CASE, "noplan");
        std::fs::remove_file(t.0.join("migration/plan.toml")).unwrap();
        assert_eq!(t.state(LIB_C), FileState::NotInPlan);
        assert_eq!(t.state(LIB_H), FileState::Header);
        std::fs::remove_file(t.0.join("migration/facts.jsonl")).unwrap();
        let (snap, files) = t.read();
        assert!(snap.units.is_empty());
        assert_eq!(files.file(LIB_C).unwrap().state, FileState::New);
        assert_eq!(files.file(LIB_H).unwrap().state, FileState::New);
    }

    /// Rule 8: a red verdict on a unit `verify` demoted to in-progress is
    /// failing.
    #[test]
    fn a_red_verdict_is_failing() {
        let t = Copy::of(CASE, "red");
        let v = t.0.join("migration/units/u-lib/oracle-latest.json");
        let mut verdict = harness_core::verdict::Verdict::load(&v).unwrap();
        verdict.green = false;
        verdict.checks[0].passed = false;
        std::fs::write(&v, serde_json::to_vec_pretty(&verdict).unwrap()).unwrap();
        t.edit("migration/plan.toml", |s| {
            s.replace("status = \"verified\"", "status = \"in-progress\"")
        });
        assert_eq!(t.unit("u-lib").state, UnitState::Failing);
        assert_eq!(t.state(LIB_C), FileState::Owned(0));
        assert_eq!(t.read().1.rollup("").text(), "✗1 ✓0/1");
    }

    /// Rules 11 to 15 (§9.4): a pending unit says its stage — a green attempt
    /// that waits for Accept, attempts none of which waits, and with none its
    /// test program: ready (a fresh green validation), out of date (the
    /// driver changed since), or none (no driver file, or no
    /// `[unit.oracle]`).
    #[test]
    fn pending_units_say_their_stage() {
        let t = Copy::of(CASE, "tried");
        std::fs::remove_file(t.0.join("migration/units/u-lib/oracle-latest.json")).unwrap();
        t.edit("migration/plan.toml", |s| {
            s.replace("status = \"verified\"", "status = \"pending\"")
        });
        std::fs::remove_dir_all(t.0.join("migration/units/u-lib/u_lib_rs")).unwrap();
        // Its green attempt was promoted once: none waits for Accept.
        assert_eq!(t.unit("u-lib").state, UnitState::RustTried);
        assert_eq!(t.unit("u-lib").state.word(), "Rust tried");
        // Un-promoted, it waits for the person.
        let attempts = t.0.join("migration/units/u-lib/attempts");
        for e in std::fs::read_dir(&attempts).unwrap() {
            let f = e.unwrap().path().join("attempt.json");
            let s = std::fs::read_to_string(&f).unwrap();
            std::fs::write(&f, s.replace("\"promoted\": true", "\"promoted\": false")).unwrap();
        }
        assert_eq!(t.unit("u-lib").state, UnitState::RustGreen);
        assert_eq!(
            (t.unit("u-lib").state.glyph(), t.unit("u-lib").state.word()),
            ("✓?", "Rust green — accept it".to_string())
        );
        std::fs::remove_dir_all(&attempts).unwrap();
        // Its test program passed before it was held to what it prints with
        // the memory checker on: measured again first, with no model.
        let (snap, files) = t.read();
        assert_eq!(snap.units[0].driver, DriverState::Stale);
        assert_eq!(files.units[0].state, UnitState::TestProgramStale);
        assert_eq!(snap.units[0].comes_first(), Some(First::Measure));
        crate::app::asks::tests::test_program_checked_today(&t.0, "u-lib");
        let (snap, files) = t.read();
        assert_eq!(snap.units[0].comes_first(), None);
        assert_eq!(snap.units[0].driver, DriverState::Validated);
        assert_eq!(files.units[0].state, UnitState::TestProgramReady);
        assert_eq!(files.units[0].state.word(), "test program ready");
        // The driver changed since its validation: out of date, and measured
        // again first, as the words say, since that asks no model.
        let driver = t.0.join("migration/units/u-lib/driver.c");
        let text = std::fs::read_to_string(&driver).unwrap();
        std::fs::write(&driver, format!("{text}\n/* changed */\n")).unwrap();
        let unit = &t.read().0.units[0];
        assert_eq!(unit.driver, DriverState::Stale);
        assert_eq!(unit.comes_first(), Some(First::Measure));
        assert_eq!(t.unit("u-lib").state, UnitState::TestProgramStale);
        // No driver file: none.
        std::fs::remove_file(&driver).unwrap();
        assert_eq!(t.read().0.units[0].driver, DriverState::None);
        assert_eq!(t.unit("u-lib").state, UnitState::NoTestProgram);
        assert_eq!(t.unit("u-lib").state.word(), "no test program");
        // A hand-written driver (no validation, no generation attempts) is
        // ready; without `[unit.oracle]` there is none whatever the files.
        std::fs::write(&driver, &text).unwrap();
        std::fs::remove_file(t.0.join("migration/units/u-lib/driver-validation.json")).unwrap();
        std::fs::remove_dir_all(t.0.join("migration/units/u-lib/driver-attempts")).unwrap();
        assert_eq!(t.read().0.units[0].driver, DriverState::Validated);
        t.edit("migration/plan.toml", |s| {
            s.replace("kind = \"c-abi-differential\"", "kind = \"golden\"")
        });
        assert_eq!(t.read().0.units[0].driver, DriverState::None);
    }

    /// CHK-11: a blocked unit shows ⊘ on its row; a file it held that a new
    /// unit also holds belongs to the non-blocked one.
    #[test]
    fn a_blocked_units_file_belongs_to_the_non_blocked_owner() {
        let t = Copy::of(CASE, "blocked");
        t.edit("migration/plan.toml", |s| {
            let s = s.replace("status = \"verified\"", "status = \"blocked\"");
            format!(
                "{s}\n[[unit]]\nid = \"u-new\"\nstatus = \"pending\"\nfiles = [\"{LIB_C}\"]\n\
                 source_hash = \"blake3:00\"\nsymbols = [\"read_scalefactors\"]\ninterface = []\n\
                 depends_on = []\ntest_strategy = \"\"\ndone_criteria = \"\"\n"
            )
        });
        let (snap, files) = t.read();
        assert_eq!(files.units[0].state, UnitState::Blocked);
        let new = snap
            .units
            .iter()
            .position(|u| u.unit.id == "u-new")
            .unwrap();
        assert_eq!(files.file(LIB_C).unwrap().owner, Some(new));
    }

    /// Rule 10 and CHK-2: a merged unit whose crate no attempt bound to the
    /// current inputs produced is verified with no recorded origin — and not
    /// counted as migrated; its crate is still code the oracle judged.
    #[test]
    fn a_merged_unit_with_no_attributable_attempt_is_origin_unknown() {
        let t = Copy::of(CASE, "merged");
        t.edit("migration/plan.toml", |s| {
            s.replace("status = \"verified\"", "status = \"merged\"")
        });
        for id in ["a-13c941dfff95", "a-28d8ddc411f9", "a-d2e5513cdfa6"] {
            t.record("u-lib", id, |r| {
                r.candidate_digest = "blake3:elsewhere".into()
            });
        }
        let u = t.unit("u-lib");
        assert_eq!(u.state, UnitState::OriginUnknown);
        assert!(
            u.known_code,
            "judged by the oracle (the verdict's rust_crate)"
        );
        assert_eq!(t.read().1.rollup("").text(), "✓0/1 (+1 ✓?)");
        // The same counts in words, for the View (files, not units).
        assert_eq!(
            t.read().1.rollup("").words(),
            "0 of 1 C file in Rust · 1 more verified, origin not recorded"
        );
    }

    /// A verdict out of date only because a piece the unit calls changed
    /// says so, with Re-check as its step (docs/BEYOND-LEAVES-DESIGN.md §4):
    /// here the plan learns that u-lib calls a new piece, so the verdict
    /// (which linked none) no longer matches the program as it stands.
    #[test]
    fn a_verdict_out_of_date_because_a_callee_changed_says_so() {
        let t = Copy::of(CASE, "callee-changed");
        t.write("test_case/src/dep.c", "int dep(void) { return 1; }\n");
        t.scanned("test_case/src/dep.c", &[("dep", "public", 1)]);
        t.edit("migration/plan.toml", |s| {
            format!(
                "{}\n[[unit]]\nid = \"u-dep\"\nstatus = \"pending\"\n\
                 files = [\"test_case/src/dep.c\"]\nsymbols = [\"dep\"]\n",
                s.replace("depends_on = []", "depends_on = [\"u-dep\"]")
            )
        });
        t.test_program_measured("u-lib");
        let (snap, files) = t.read();
        let i = snap
            .units
            .iter()
            .position(|u| u.unit.id == "u-lib")
            .unwrap();
        assert_eq!(snap.units[i].report.verdict.stale, ["dependencies"]);
        // u-lib is accepted and its last check green: nothing is wrong, a
        // re-check is due — which piece changed is said
        // (docs/BEYOND-LEAVES-DESIGN.md §5).
        assert_eq!(
            files.units[i].state,
            UnitState::RecheckDue(vec!["u-dep".into()])
        );
        let cause = Cause::CalleeChanged(vec!["u-dep".into()]);
        assert_eq!(
            cause.short(),
            "out of date (a piece it is checked with changed: u-dep) — Re-check with the judge"
        );
        assert_eq!(
            cause.lead(),
            "its last check is out of date (a piece it is checked with changed: u-dep)"
        );
        assert_eq!(
            Cause::CalleeChanged(vec!["u-a".into(), "u-b".into()]).lead(),
            "its last check is out of date (pieces it is checked with changed: u-a, u-b)"
        );
        assert_eq!(
            crate::next::cause_action(&cause),
            Some(crate::menu::Action::Act(crate::app::Act::Verify))
        );
        // u-lib calls u-dep; u-dep is pending, so its own verdict is no
        // concern of u-lib's (its C is what u-lib is checked with).
        assert_eq!(snap.units[i].callees, ["u-dep"]);
        assert!(snap.units[i].stale_callees.is_empty());
    }

    /// An accepted green piece whose ONLY cause is that a piece it is
    /// checked with changed is `✓ done · re-check due`: counted in Rust,
    /// never as needing attention, said apart in words. Red, not accepted,
    /// or with a second cause, it needs attention as before; so it does
    /// when a piece it is checked with is out of date itself in another way.
    #[test]
    fn an_accepted_green_piece_whose_partner_changed_is_due_a_recheck() {
        let t = Copy::of(CASE, "recheck-due");
        t.write("test_case/src/dep.c", "int dep(void) { return 1; }\n");
        t.scanned("test_case/src/dep.c", &[("dep", "public", 1)]);
        t.edit("migration/plan.toml", |s| {
            format!(
                "{}\n[[unit]]\nid = \"u-dep\"\nstatus = \"pending\"\n\
                 files = [\"test_case/src/dep.c\"]\nsymbols = [\"dep\"]\n",
                s.replace("depends_on = []", "depends_on = [\"u-dep\"]")
            )
        });
        let lib = |snap: &Snapshot| {
            snap.units
                .iter()
                .position(|u| u.unit.id == "u-lib")
                .unwrap()
        };
        // Its test program's own check comes first, in the words of the
        // status line and of every command.
        assert!(
            matches!(t.unit("u-lib").state, UnitState::Attention(Cause::TestProgramCheck { why, .. })
                if why == "the pieces it is linked with changed since it was checked: u-dep")
        );
        t.test_program_measured("u-lib");
        let (snap, files) = t.read();
        let i = lib(&snap);
        let due = UnitState::RecheckDue(vec!["u-dep".into()]);
        assert_eq!(files.units[i].state, due);
        assert_eq!(
            (due.glyph(), due.word().as_str()),
            ("✓", "done · re-check due")
        );
        assert!(due.in_rust());
        // Counted in Rust (✓1 of the 2 files that can move), never in ⚠
        // (the ⚠1 is u-dep's own, a piece added by hand to the plan); said
        // apart in words.
        let dep = snap
            .units
            .iter()
            .position(|u| u.unit.id == "u-dep")
            .unwrap();
        assert!(
            matches!(files.units[dep].state, UnitState::Attention(_)),
            "{:?}",
            files.units[dep].state
        );
        let r = files.rollup("");
        assert_eq!((r.attention, r.migrated, r.recheck), (1, 1, 1));
        assert_eq!(r.text(), "⚠1 ✓1/2");
        assert_eq!(
            r.words(),
            "1 needs attention · 1 to re-check · 1 of 2 C files in Rust"
        );
        // The words for the cause.
        assert_eq!(
            callee_changed(&["u-html".into()]),
            "a piece it is checked with changed: u-html"
        );
        assert_eq!(
            callee_changed(&["u-html".into(), "u-utf8".into()]),
            "pieces it is checked with changed: u-html, u-utf8"
        );
        assert_eq!(callee_changed(&[]), "a piece it is checked with changed");

        // A piece it is checked with, accepted and out of date itself in
        // another way (here: red), takes the calm away; one only due a
        // re-check itself does not.
        let mut other = snap.clone();
        let dep = other
            .units
            .iter()
            .position(|u| u.unit.id == "u-dep")
            .unwrap();
        other.units[i].stale_callees = vec!["u-dep".into()];
        other.units[dep].report.status = "verified".into();
        // Added by hand, its plan records no source hash: made fresh here.
        other.units[dep].report.source_fresh = true;
        other.units[dep].report.verdict = harness_core::status::VerdictReport {
            state: VerdictState::Present,
            green: Some(false),
            stale: Vec::new(),
        };
        assert_eq!(
            unit_states(&other)[i],
            UnitState::Attention(Cause::CalleeChanged(vec!["u-dep".into()]))
        );
        other.units[dep].report.verdict = harness_core::status::VerdictReport {
            state: VerdictState::Present,
            green: Some(true),
            stale: vec!["dependencies".into()],
        };
        assert!(matches!(unit_states(&other)[dep], UnitState::RecheckDue(_)));
        assert_eq!(unit_states(&other)[i], due);

        // Not accepted: needs attention, as before.
        let mut pending = snap.clone();
        pending.units[i].report.status = "pending".into();
        assert_eq!(
            unit_state(&pending.units[i]),
            UnitState::Attention(Cause::CalleeChanged(vec!["u-dep".into()]))
        );

        // Red: needs attention, as before.
        t.edit("migration/units/u-lib/oracle-latest.json", |s| {
            s.replacen("\"green\": true", "\"green\": false", 1)
        });
        let (snap, files) = t.read();
        assert_eq!(
            files.units[lib(&snap)].state,
            UnitState::Attention(Cause::CalleeChanged(vec!["u-dep".into()]))
        );
        assert_eq!(files.rollup("").text(), "⚠2 ✓0/2");
        t.edit("migration/units/u-lib/oracle-latest.json", |s| {
            s.replacen("\"green\": false", "\"green\": true", 1)
        });
        assert_eq!(t.read().1.units[i].state, due);

        // A second cause wins: its Rust changed outside the harness.
        t.edit("migration/units/u-lib/u_lib_rs/src/logic.rs", |s| {
            format!("{s}\n// by someone\n")
        });
        assert_eq!(
            t.read().1.units[i].state,
            UnitState::Attention(Cause::ChangedOutside)
        );
    }

    /// The live proof's first gap: a piece whose callee is linked as its
    /// accepted Rust while that callee's own verdict is red (or out of
    /// date) is told so — its check ran against Rust nobody has re-checked.
    #[test]
    fn a_callee_out_of_date_itself_is_named_on_its_caller() {
        let t = Copy::of(CASE, "callee-unsure");
        t.write("test_case/src/dep.c", "int dep(void) { return 1; }\n");
        t.scanned("test_case/src/dep.c", &[("dep", "public", 1)]);
        t.edit("migration/plan.toml", |s| {
            format!(
                "{s}\n[[unit]]\nid = \"u-caller\"\nstatus = \"pending\"\n\
                 files = [\"test_case/src/dep.c\"]\nsymbols = [\"dep\"]\n\
                 depends_on = [\"u-lib\"]\n"
            )
        });
        let caller = |snap: &Snapshot| {
            snap.units
                .iter()
                .find(|u| u.unit.id == "u-caller")
                .cloned()
                .unwrap()
        };
        // u-lib is accepted and fresh green: nothing to say.
        let (snap, _) = t.read();
        assert_eq!(caller(&snap).callees, ["u-lib"]);
        assert!(caller(&snap).stale_callees.is_empty());
        // Its verdict red: said on the caller.
        t.edit("migration/units/u-lib/oracle-latest.json", |s| {
            s.replacen("\"green\": true", "\"green\": false", 1)
        });
        let (snap, _) = t.read();
        assert_eq!(caller(&snap).stale_callees, ["u-lib"]);
        assert_eq!(
            stale_callees_words(&caller(&snap).stale_callees).as_deref(),
            Some("a piece it calls is out of date itself (u-lib)")
        );
        // A pending callee's verdict is no concern: its C is linked.
        t.edit("migration/plan.toml", |s| {
            s.replacen("status = \"verified\"", "status = \"pending\"", 1)
        });
        let (snap, _) = t.read();
        assert!(caller(&snap).stale_callees.is_empty());
    }

    /// Rule 7, SAFE-4: a crate edited outside the harness matches neither a
    /// recorded candidate nor what the oracle last judged — it needs
    /// attention, and it is not code the harness knows.
    #[test]
    fn a_crate_edited_outside_the_harness_needs_attention() {
        let t = Copy::of(CASE, "outside");
        t.edit("migration/units/u-lib/u_lib_rs/src/logic.rs", |s| {
            format!("{s}\n// by someone\n")
        });
        let u = t.unit("u-lib");
        assert_eq!(u.state, UnitState::Attention(Cause::ChangedOutside));
        assert!(!u.known_code);
        // Put back as it was: known again.
        t.edit("migration/units/u-lib/u_lib_rs/src/logic.rs", |s| {
            s.replace("\n// by someone\n", "")
        });
        assert!(t.unit("u-lib").known_code);
    }

    /// Review ENG-2: once `plan` re-approved a unit's changed C, a verdict
    /// still stale on its source asks for a Re-check, not a scan.
    #[test]
    fn a_reapproved_source_asks_for_a_recheck() {
        let t = Copy::of(CASE, "reapproved");
        t.edit(LIB_C, |s| format!("{s}/* edited */\n"));
        assert_eq!(
            t.unit("u-lib").state,
            UnitState::Attention(Cause::SourceChanged)
        );
        // What `scan` then `plan` do: the facts and the plan take the new
        // hashes; the verdict stays stale on its source.
        let path = Ledger::new(&t.0).facts_path();
        let mut facts = Facts::load(&path).unwrap();
        for f in facts.files.iter_mut() {
            f.hash = harness_core::hash::file_hash(&t.0.join(&f.path)).unwrap();
        }
        facts.store(&path).unwrap();
        let closure = facts.include_closure(&[LIB_C.to_string()]);
        let now = harness_core::hash::file_set_hash_on_disk(&t.0, &closure).unwrap();
        t.edit("migration/plan.toml", |s| {
            let start = s.find("source_hash = \"").unwrap() + "source_hash = \"".len();
            let end = start + s[start..].find('"').unwrap();
            format!("{}{now}{}", &s[..start], &s[end..])
        });
        t.test_program_measured("u-lib");
        assert_eq!(
            t.unit("u-lib").state,
            UnitState::Attention(Cause::StaleVerdict)
        );
    }

    /// A piece in Rust whose test program's check does not count any more:
    /// the cockpit says what the status line and the commands say, with the
    /// act that clears it, and never "done".
    #[test]
    fn a_test_program_check_that_no_longer_counts_is_said_as_everywhere() {
        let t = Copy::of(CASE, "test-program-check");
        let path = "migration/units/u-lib/driver-validation.json";
        t.edit(path, |s| {
            let start = s.find("\"unit_source\": \"").unwrap() + "\"unit_source\": \"".len();
            let end = start + s[start..].find('"').unwrap();
            format!("{}blake3:other{}", &s[..start], &s[end..])
        });
        assert_eq!(
            t.read()
                .0
                .units
                .iter()
                .find(|u| u.unit.id == "u-lib")
                .unwrap()
                .driver,
            crate::model::DriverState::Stale
        );
        let state = t.unit("u-lib").state;
        let UnitState::Attention(cause @ Cause::TestProgramCheck { measure: true, .. }) = state
        else {
            panic!("{state:?}");
        };
        assert_eq!(
            cause.lead(),
            "its test program is out of date: it was checked on other C than the piece has now"
        );
        assert_eq!(
            cause.short(),
            "its test program is out of date — Measure it again"
        );
    }

    /// A live writer at work on a piece (`write_in_flight`) is said as what
    /// it does, never as needing attention: over a stale, a contradictory
    /// and a plain green report alike.
    /// A partner being re-checked (or only due a re-check) keeps a piece
    /// that is due a re-check calm; a failing one, or one that needs
    /// attention, does not.
    #[test]
    fn a_partner_being_re_checked_keeps_a_due_piece_calm() {
        let busy = Busy::of_command("verify u-node", "u-node").expect("busy");
        assert!(partner_is_calm(&UnitState::Busy(busy)));
        assert!(partner_is_calm(&UnitState::RecheckDue(vec![
            "u-html".into()
        ])));
        assert!(!partner_is_calm(&UnitState::Failing));
        assert!(!partner_is_calm(&UnitState::Attention(
            Cause::CalleeChanged(vec!["u-html".into()])
        )));
        assert!(!partner_is_calm(&UnitState::Migrated(Origin::Human)));
    }

    #[test]
    fn a_piece_being_written_is_busy_not_needing_attention() {
        let t = Copy::of(CASE, "busy");
        let (snap, _) = t.read();
        let clean = snap.units.iter().find(|u| u.unit.id == "u-lib").unwrap();
        assert!(matches!(unit_state(clean), UnitState::Migrated(_)));
        let holder = |command: &str| harness_core::ledger::Holder {
            pid: 1,
            command: command.into(),
            started: "2026-11-29T00:00:00Z".into(),
        };
        let accepting = holder("promote u-lib a-75060e53adfc");
        let mut stale = clean.clone();
        stale.report.verdict.stale = vec!["features".into()];
        assert_eq!(
            unit_state(&stale),
            UnitState::Attention(Cause::StaleVerdict)
        );
        let mut contradictory = clean.clone();
        contradictory.report.contradiction = true;
        assert_eq!(
            unit_state(&contradictory),
            UnitState::Attention(Cause::Contradiction)
        );
        // Red only for runs that did not end: to check again, not failing.
        let mut red = clean.clone();
        red.report.status = "pending".into();
        red.report.verdict.green = Some(false);
        assert_eq!(unit_state(&red), UnitState::Failing);
        red.report.rust_only_cut_off = true;
        assert_eq!(unit_state(&red), UnitState::Attention(Cause::OnlyCutOff));
        assert_eq!(
            crate::next::cause_action(&Cause::OnlyCutOff),
            Some(crate::menu::Action::Act(crate::app::Act::Verify))
        );
        for mut u in [stale, contradictory, clean.clone()] {
            u.report.write_in_flight = Some(accepting.clone());
            let s = unit_state(&u);
            assert_eq!(
                s,
                UnitState::Busy(Busy::Accepting {
                    attempt: "a-75060e53adfc".into()
                })
            );
            assert_eq!(s.glyph(), "…");
            assert_eq!(s.word(), "being accepted");
        }
        // A writer at work on another piece explains nothing here: a piece
        // that is out of date stays so, said as needing attention.
        let mut elsewhere = clean.clone();
        elsewhere.report.verdict.stale = vec!["features".into()];
        elsewhere.report.write_in_flight = Some(holder("verify u-other"));
        assert_eq!(
            unit_state(&elsewhere),
            UnitState::Attention(Cause::StaleVerdict)
        );
        // Blocked still comes first.
        let mut blocked = clean.clone();
        blocked.report.status = "blocked".into();
        blocked.report.write_in_flight = Some(accepting);
        assert_eq!(unit_state(&blocked), UnitState::Blocked);
    }

    /// The holder's command line says which: this piece's Accept, its
    /// Re-check, or another command that names it; a command about another
    /// piece is not about this one.
    #[test]
    fn a_busy_piece_says_what_is_writing_it() {
        // Any command, in the screen's words where it is not about the
        // selected piece: never the command itself.
        for (line, words) in [
            ("perf run", "measuring speed"),
            ("perf run --target .", "measuring speed"),
            ("verify u-lib", "re-checking u-lib"),
            (
                "promote u-lz4io a-75060e53adfc",
                "accepting a try of u-lz4io",
            ),
            ("migrate u-lib", "a try is being made for u-lib"),
            ("override u-lib", "a try is being made for u-lib"),
            ("gen-driver u-lib", "a test program is being made for u-lib"),
            ("drop-try u-lib", "a waiting try of u-lib is being dropped"),
            ("scan", "scanning the project"),
            ("plan", "refreshing the plan"),
            ("detect", "finding risky patterns"),
            ("perf save", "saving the workloads file"),
            ("perf init", "writing a starter workloads file"),
            ("features save", "saving the features file"),
            ("features map", "mapping the features"),
            ("features init", "writing a starter features file"),
            ("project map", "mapping the project"),
            ("project ask", "a model is being asked about the project"),
            ("project accept", "a program is being accepted"),
            // Odd lines: no piece, a try that is no try, junk, nothing.
            ("verify", "a harness command is running"),
            ("promote u-lib u-other", "a harness command is running"),
            ("verify `rm -rf`", "a harness command is running"),
            ("verify u-lib extra", "a harness command is running"),
            (
                "gen-driver u-lib --measure-again",
                "measuring the test program of u-lib",
            ),
            ("gen-driver u-lib --missed", "a harness command is running"),
            ("observe", "a harness command is running"),
            ("bench boundary", "a harness command is running"),
            ("", "a harness command is running"),
            ("\u{1b}[31m", "a harness command is running"),
        ] {
            let said = Busy::running_words(line);
            assert_eq!(said, words, "{line:?}");
            assert!(!said.contains('`'), "{said}");
        }
        let accept = Busy::of_command("promote u-lz4io a-75060e53adfc", "u-lz4io").expect("busy");
        assert_eq!(accept.word(), "being accepted");
        assert_eq!(
            accept.lead(),
            "being accepted — try a-7506 is checked before it becomes this piece's Rust"
        );
        assert_eq!(
            accept.now(),
            "it is being accepted — its new Rust is in place and the check result is being \
             written; this takes a few seconds"
        );
        assert_eq!(
            accept.grey(),
            "it is being accepted — wait for that to finish"
        );
        let verify = Busy::of_command("verify u-lz4io", "u-lz4io").expect("busy");
        assert_eq!(verify, Busy::Rechecking);
        assert_eq!(verify.word(), "being re-checked");
        assert_eq!(verify.lead(), "being re-checked");
        let other = Busy::of_command("migrate u-lz4io", "u-lz4io").expect("busy");
        assert_eq!(other, Busy::Writing);
        assert_eq!(other.word(), "busy");
        assert_eq!(
            other.lead(),
            "busy — a harness command is writing its records"
        );
        // An odd line that still names this piece is the third case; a
        // line that names another piece, or none, is not about it. Never a
        // panic.
        for odd in [
            "promote u-lz4io",
            "promote u-lz4io a-",
            "promote u-lz4io a-75?0",
            "promote u-lz4io a-7506 extra",
            "promote\tu-lz4io\t\u{fffd}",
        ] {
            assert_eq!(
                Busy::of_command(odd, "u-lz4io"),
                Some(Busy::Writing),
                "{odd:?}"
            );
        }
        for elsewhere in [
            "",
            "   ",
            "promote",
            "verify",
            "promote u-other a-75060e53adfc",
            "verify u-other",
            "a very long line ?????????????????????????????????????????????????????????????",
        ] {
            assert_eq!(
                Busy::of_command(elsewhere, "u-lz4io"),
                None,
                "{elsewhere:?}"
            );
        }
        for b in [&accept, &verify, &other] {
            for words in [
                b.word().to_string(),
                b.lead(),
                b.now().into(),
                b.grey().into(),
            ] {
                assert!(
                    !words.contains("promote") && !words.contains('`'),
                    "{words}"
                );
            }
        }
    }

    /// Review ENG-7: a function defined in two `#if` branches is one row.
    #[test]
    fn a_function_defined_twice_is_one_row() {
        let t = Copy::of(CASE, "dupfn");
        t.write("test_case/src/dup.c", "static int g(void) { return 0; }\n");
        t.scanned(
            "test_case/src/dup.c",
            &[
                ("test_case/src/dup.c::g", "internal", 1),
                ("test_case/src/dup.c::g", "internal", 3),
            ],
        );
        let (_, files) = t.read();
        assert_eq!(
            files.file("test_case/src/dup.c").unwrap().functions.len(),
            1
        );
    }

    /// Review ENG-11: a missing verdict is not "changed outside the harness"
    /// — the cause says what is missing.
    #[test]
    fn a_missing_verdict_is_named_as_such() {
        let t = Copy::of("targets/zopfli", "noverdict");
        std::fs::remove_file(t.0.join("migration/units/u001-katajainen/oracle-latest.json"))
            .unwrap();
        assert_eq!(
            t.unit("u001-katajainen").state,
            UnitState::Attention(Cause::NoEvidence)
        );
    }

    /// Review ENG-12: a header in a unit's files takes its owner's state.
    #[test]
    fn an_owned_header_takes_its_owners_state() {
        let t = Copy::of(CASE, "ownedh");
        t.edit("migration/plan.toml", |s| {
            s.replace(
                "files = [\"test_case/src/lib.c\"]",
                "files = [\"test_case/src/lib.c\", \"test_case/include/lib.h\"]",
            )
        });
        assert_eq!(t.state(LIB_H), FileState::Owned(0));
    }

    /// Second fix pass, NEW-11: a public definition in any `#if` branch
    /// makes the file export, whichever branch comes first.
    #[test]
    fn a_later_public_branch_still_exports() {
        let t = Copy::of(CASE, "laterpublic");
        t.write("test_case/src/br.c", "static int f(void) { return 0; }\n");
        t.scanned(
            "test_case/src/br.c",
            &[("f", "internal", 1), ("f", "public", 3)],
        );
        assert_eq!(t.state("test_case/src/br.c"), FileState::NotInPlan);
    }

    /// The tree's limits bound the listing and say so; the facts' files
    /// beyond the limit are not called missing.
    #[test]
    fn more_than_the_limit_is_truncated_not_missing() {
        let t = Copy::of(CASE, "limit");
        let gen = t.0.join("test_case/a_gen");
        std::fs::create_dir_all(&gen).unwrap();
        for i in 0..20_001 {
            std::fs::File::create(gen.join(format!("f{i:05}.c"))).unwrap();
        }
        harness_core::adopt::testing::adopt(&t.0);
        let read = crate::load::read(&t.0).unwrap();
        assert!(read.walk.truncated);
        assert_eq!(read.walk.listed.len(), 20_000);
        // lib.c sorts after a_gen/: beyond the limit, present — not missing.
        assert!(!read.walk.absent.contains(LIB_C));
        let files = build(&read.snapshot, &read.walk);
        assert!(files.file(LIB_C).is_none());
    }
}
