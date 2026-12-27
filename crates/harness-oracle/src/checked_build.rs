//! The test program linked with the C and no Rust, built with the memory
//! checker, held to the same test program built without it.
//!
//! The judge's checks with the memory checker say something of a piece's
//! Rust only as long as the C they are built from is the program that Rust
//! replaces. C can know that it is built with the checker and do something
//! else then ([`harness_core::memory_checker`]): zstd puts spare bytes
//! around its working memory, and the run of 2026-12-21 paid for three Rust
//! answers no judge could accept. So:
//!
//! - a test program is accepted only when it ends and prints the same in
//!   both builds ([`held_to_plain`], the last word of the `sanitizers`
//!   check);
//! - when a check with the checker fails at judging, the C is asked before
//!   the Rust is blamed ([`not_the_rust`]). When it is another piece's Rust
//!   that makes it fail, that piece is looked for ([`look_for`]): accepted
//!   Rust was held to the C in the plain build, and most of it never ran
//!   under the checker by itself, so this may be the first sight of a fault
//!   in it. What is said of a piece rests on runs that were made, and made
//!   twice.

use crate::confine::{Confinement, Extras};
use crate::diff_lines;
use crate::exec::RunFailure;
use crate::repeat::Run;
use crate::sanitizers_rust::End;
use harness_core::error::Error;
use harness_core::memory_checker::{self, Switches};
use harness_core::verdict::{
    says_test_varies, Check, BUILD_DEPENDENT_LEAD_IN, CHECKED_DIFFERS_LEAD_IN,
};
use harness_core::{Facts, Plan, TargetContext, Unit};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Said after a pass whose runs matched only with the stand-in for signals
/// silent.
const SIGNALS_NOT_COMPARED: &str =
    "it prints the same as without the memory checker, its signals apart, which the C handles \
     differently there";

/// Where the test program linked with the C differs between its plain run
/// and its run with the memory checker: each differing stream with its
/// line, or how the two ended, both sides on a line of their own; `None`
/// when it does not.
pub(crate) fn difference(plain: &End, checked: &End) -> Option<String> {
    let sides = |plain: &str, checked: &str| {
        format!("\nplain: {plain}\nwith the memory checker: {checked}")
    };
    if let (End::Clean(p), End::Clean(c)) = (plain, checked) {
        let parts: Vec<String> = [
            ("stdout", &p.stdout, &c.stdout),
            ("stderr", &p.stderr, &c.stderr),
        ]
        .into_iter()
        .filter_map(|(stream, a, b)| {
            let d = diff_lines::difference(a, b)?;
            Some(format!("{stream} {}{}", d.at, sides(&d.a, &d.b)))
        })
        .collect();
        return (!parts.is_empty()).then(|| parts.join("\n"));
    }
    (!plain.same_as(checked)).then(|| {
        format!(
            "the run ends differently{}",
            sides(&plain.words(), &checked.words())
        )
    })
}

/// The two builds of the test program linked with the C alone.
pub(crate) struct Builds<'a> {
    /// How they are run.
    pub confined: &'a Confinement<'a>,
    /// Built without the checker.
    pub plain: &'a Path,
    /// Built with it.
    pub checked: &'a Path,
    /// The test program is built with the stand-in for signals.
    pub signals: bool,
}

/// What the C does otherwise under the checker.
enum Differs {
    /// Nothing.
    Not,
    /// Only what it does with signals.
    InSignals,
    /// This.
    So(String),
}

/// Compare the two builds' runs. C that leaves its signal handling out
/// under the checker (zstd does) prints otherwise for that alone, which the
/// judge copes with ([`crate::sanitizers_rust::ask_again_silent`]): both are
/// then run once more with the stand-in silent.
fn differs(builds: &Builds<'_>, plain: &End, checked: &End) -> Result<Differs, Error> {
    let Some(words) = difference(plain, checked) else {
        return Ok(Differs::Not);
    };
    if builds.signals && matches!((plain, checked), (End::Clean(_), End::Clean(_))) {
        let (name, value) = crate::signals::OFF;
        let mut env: Vec<(&str, &std::ffi::OsStr)> = vec![(name, std::ffi::OsStr::new(value))];
        let silent = |bin: &Path, env: &[(&str, &std::ffi::OsStr)]| -> Result<End, Error> {
            let extras = Extras { env, collect: None };
            let (run, _) = builds.confined.run_driver_with(bin, &[], &extras)?;
            Ok(End::of(&run))
        };
        let plain = silent(builds.plain, &env)?;
        env.extend(
            (crate::sanitizers_rust::ENV.iter()).map(|(k, v)| (*k, std::ffi::OsStr::new(*v))),
        );
        if difference(&plain, &silent(builds.checked, &env)?).is_none() {
            return Ok(Differs::InSignals);
        }
    }
    Ok(Differs::So(words))
}

/// The `sanitizers` check `check` of a test program, whose run was `run`,
/// held to `plain`, the same test program's run without the checker: red
/// where the two differ. A sanitizer's report, a run stopped at the time
/// limit and a result that varies keep their own words.
pub(crate) fn held_to_plain(
    check: Check,
    run: &Run,
    plain: &End,
    builds: &Builds<'_>,
) -> Result<Check, Error> {
    let own_words = harness_core::verdict::says_test_varies(&check.detail)
        || match run {
            Ok(_) => false,
            Err(RunFailure::Exited { stderr, .. }) => crate::sanitizer_words::reported(stderr),
            Err(_) => true,
        };
    if own_words {
        return Ok(check);
    }
    Ok(match differs(builds, plain, &End::of(run))? {
        Differs::Not if check.passed => Check {
            detail: format!("{}, and prints the same as without them", check.detail),
            ..check
        },
        Differs::Not => check,
        Differs::InSignals => Check {
            detail: format!("{}; {SIGNALS_NOT_COMPARED}", check.detail),
            ..check
        },
        Differs::So(words) => Check {
            detail: match check.passed {
                true => format!("{CHECKED_DIFFERS_LEAD_IN}{words}"),
                false => format!("{CHECKED_DIFFERS_LEAD_IN}{words}\n{}", check.detail),
            },
            passed: false,
            ..check
        },
    })
}

/// What a verdict's checks with the memory checker saw of the C alone.
pub(crate) struct Seen<'a> {
    /// The `sanitizers` check: this piece still C, the others as they stand.
    pub check: &'a Check,
    /// How that run ended.
    pub checked: &'a End,
    /// The checker reported a fault in memory in that run.
    pub fault: bool,
    /// How the same test program ended without the checker.
    pub plain: &'a End,
    /// The `sanitizers-rust` check, when the piece's Rust ran there too.
    pub with_the_rust: Option<&'a Check>,
}

/// One run of a program built with the checker.
pub(crate) struct Ran {
    /// Its `sanitizers` check.
    pub check: Check,
    /// How it ended.
    pub end: End,
    /// The checker reported a fault in memory in it
    /// ([`crate::sanitizer_words::memory_fault`]).
    pub fault: bool,
    /// The program.
    pub program: PathBuf,
}

/// The same test program with the checker, this piece still C, linked with
/// other choices among the other pieces' Rust and their C.
pub(crate) trait OtherPieces {
    /// The pieces the failed run linked as Rust, in the plan's order.
    fn as_rust(&self) -> Vec<String>;
    /// Run it with `rust` alone as Rust and every other piece as its C, or
    /// with every piece as its C (`None`). `None` when that program does not
    /// link.
    fn run(&self, rust: Option<&str>) -> Result<Option<Ran>, Error>;
    /// Run `program`, one that is built already, once more.
    fn again(&self, program: &Path) -> Result<Ran, Error>;
}

/// Whose doing a failure with the memory checker on is, when it is not the
/// judged Rust's.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Whose {
    /// The Rust of other pieces.
    OtherRust(Search),
    /// The test program: it prints what such a build changes.
    TestProgram,
    /// The test program fails there, which it did not when it was accepted.
    Changed,
    /// The run with every piece as its C, which would tell, said nothing.
    NotKnown(NotTried),
}

/// Why a program of the search says nothing of its pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NotTried {
    /// The time for new runs was up before it.
    NoTime,
    /// It was not needed: a piece found earlier in this run explains it.
    Found,
    /// It does not link.
    NoLink,
    /// It was stopped at the time limit, or could not be run to an end.
    TimedOut,
    /// It does not give the same result on every run.
    Varied,
}

/// What a run of the search shows of what made it start.
enum Shows {
    /// It does not happen there.
    Not,
    /// It happens there; `true`: and the checker reported a fault in memory.
    Same(bool),
    /// Nothing can be told from it.
    Nothing(NotTried),
}

/// A piece found by the search.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found {
    /// The piece.
    piece: String,
    /// The checker reported a fault in memory with its Rust alone.
    fault: bool,
}

/// What was found out about the other pieces' Rust, one at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Search {
    /// Every piece the failed run linked as Rust.
    linked: Vec<String>,
    /// Those whose Rust alone makes it happen, each seen twice.
    alone: Vec<Found>,
    /// Why each of the others says nothing.
    not_tried: Vec<NotTried>,
    /// What was seen is no failure: the test program prints something else.
    only_prints: bool,
    /// The checker reported a fault in memory in the failed run itself.
    fault: bool,
    /// A program did not do the same when it was run once more: no piece is
    /// named then.
    unsteady: bool,
    /// The piece named was found for another piece earlier in this run, and
    /// tried first.
    earlier: bool,
}

/// No new run is started after this long; one that runs then goes on to its
/// own time limit.
const SEARCH_FOR: Duration = Duration::from_secs(120);

/// The programs a search starts from.
struct Start<'a> {
    /// The one that failed, the pieces as they stand.
    failed: &'a Path,
    /// The one with every piece as its C, where it does not happen.
    as_c: &'a Path,
    /// The checker reported a fault in memory in the failed run.
    fault: bool,
    /// What is seen is a difference in what is printed.
    only_prints: bool,
    /// Pieces found earlier in this run: tried first, and the search ends
    /// at one of them.
    known: &'a [String],
}

/// The pieces among `others` whose Rust makes it happen (`shows`) with every
/// other piece as its C: each is tried, in the plan's order, as long as
/// `time` allows a new run to start. Whatever names a piece is run once more
/// first, and so is the program with every piece as its C.
fn look_for(
    others: &dyn OtherPieces,
    start: &Start<'_>,
    time: Duration,
    shows: &dyn Fn(&Ran) -> Result<Shows, Error>,
) -> Result<Search, Error> {
    let linked = others.as_rust();
    let mut found = Search {
        linked: linked.clone(),
        only_prints: start.only_prints,
        fault: start.fault,
        ..Search::default()
    };
    let clock = Instant::now();
    // The only one is the one: that run was made already.
    if linked.len() > 1 {
        let (known, rest): (Vec<_>, Vec<_>) =
            (linked.iter()).partition(|piece| start.known.contains(piece));
        let all: Vec<&String> = known.into_iter().chain(rest).collect();
        for (at, piece) in all.iter().enumerate() {
            if clock.elapsed() >= time {
                let left = all.len() - at;
                found.not_tried.extend(vec![NotTried::NoTime; left]);
                break;
            }
            let Some(run) = others.run(Some(piece))? else {
                found.not_tried.push(NotTried::NoLink);
                continue;
            };
            match shows(&run)? {
                Shows::Not => {}
                Shows::Nothing(why) => found.not_tried.push(why),
                Shows::Same(fault) => {
                    let Shows::Same(again) = shows(&others.again(&run.program)?)? else {
                        found.unsteady = true;
                        break;
                    };
                    found.alone.push(Found {
                        piece: piece.to_string(),
                        fault: fault || again,
                    });
                    if start.known.contains(piece) {
                        found.earlier = true;
                        let left = all.len() - at - 1;
                        found.not_tried.extend(vec![NotTried::Found; left]);
                        break;
                    }
                }
            }
        }
    }
    // What is said of the pieces together rests on the failed run itself.
    if found.alone.is_empty() && !found.unsteady {
        match shows(&others.again(start.failed)?)? {
            Shows::Same(fault) => found.fault |= fault,
            _ => found.unsteady = true,
        }
    }
    found.unsteady = found.unsteady || !matches!(shows(&others.again(start.as_c)?)?, Shows::Not);
    if found.unsteady {
        found.alone.clear();
    } else if let [one] = linked.as_slice() {
        found.alone.push(Found {
            piece: one.clone(),
            fault: found.fault,
        });
    }
    found.not_tried.sort();
    Ok(found)
}

/// After a failed check with the memory checker on: whether the C, with no
/// Rust of this piece, already fails or prints otherwise there. `None` when
/// it does not, and the Rust is what the failure is about. Else the refusal
/// that says whose doing it is and what to do; it asks no model, and is no
/// verdict. `known`: the pieces such refusals named earlier in this run.
#[allow(clippy::too_many_arguments)]
pub(crate) fn not_the_rust(
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    seen: &Seen<'_>,
    builds: &Builds<'_>,
    others: &dyn OtherPieces,
    known: &[String],
) -> Result<Option<Error>, Error> {
    // A test program that does not give one result has words of its own.
    if says_test_varies(&seen.check.detail) {
        return Ok(None);
    }
    let what = if seen.check.passed {
        match differs(builds, seen.plain, seen.checked)? {
            Differs::Not | Differs::InSignals => return Ok(None),
            Differs::So(words) => words,
        }
    } else {
        seen.check.detail.clone()
    };
    // Whether a run does what was seen: it fails, or, when what was seen is
    // a difference, prints otherwise than the plain build. One stopped at
    // the time limit, which may only be slow, and one that varies say
    // nothing, unless a time-out is what was seen.
    let shows = |ran: &Ran| -> Result<Shows, Error> {
        if ran.check.passed {
            if !seen.check.passed {
                return Ok(Shows::Not);
            }
            let builds = Builds {
                checked: &ran.program,
                ..*builds
            };
            return Ok(match differs(&builds, seen.plain, &ran.end)? {
                Differs::So(_) => Shows::Same(false),
                Differs::Not | Differs::InSignals => Shows::Not,
            });
        }
        if says_test_varies(&ran.check.detail) {
            return Ok(Shows::Nothing(NotTried::Varied));
        }
        Ok(match &ran.end {
            end @ (End::TimedOut | End::NotStarted | End::Failed) if end != seen.checked => {
                Shows::Nothing(NotTried::TimedOut)
            }
            _ => Shows::Same(ran.fault),
        })
    };
    let the_c_alone = match seen.check.passed {
        true => Whose::TestProgram,
        false => Whose::Changed,
    };
    // Does it go away with every other piece as its C?
    let whose = if others.as_rust().is_empty() {
        the_c_alone
    } else {
        match others.run(None)? {
            None => Whose::NotKnown(NotTried::NoLink),
            Some(run) => match shows(&run)? {
                Shows::Same(_) => the_c_alone,
                Shows::Nothing(why) => Whose::NotKnown(why),
                Shows::Not => {
                    let start = Start {
                        failed: builds.checked,
                        as_c: &run.program,
                        fault: seen.fault,
                        only_prints: seen.check.passed,
                        known,
                    };
                    Whose::OtherRust(look_for(others, &start, SEARCH_FOR, &shows)?)
                }
            },
        }
    };
    let pieces = match &whose {
        Whose::OtherRust(found) => found.alone.iter().map(|f| f.piece.clone()).collect(),
        _ => Vec::new(),
    };
    Ok(Some(Error::NotJudged {
        unit: unit.id.clone(),
        words: words(target, facts, unit, &whose, &what, seen.with_the_rust)?,
        pieces,
    }))
}

/// What the judge has to say of the piece's own Rust in the run with the
/// checker, when that check failed and its words are not about the test
/// program or the C.
fn against_the_rust(check: Option<&Check>) -> Option<&str> {
    check
        .filter(|c| !c.passed)
        .map(|c| c.detail.as_str())
        .filter(|d| !d.starts_with(BUILD_DEPENDENT_LEAD_IN) && !says_test_varies(d))
}

/// What the C says of the checker, as far as the words need it.
struct TheC {
    /// Where the C of these pieces names the checker.
    places: Option<String>,
    /// The switches given already, when the C seems to offer some and every
    /// one of them is given.
    given: Option<String>,
    /// How to give those it seems to offer that are not given yet, with the
    /// lines of C they stand on.
    setting: Option<String>,
    /// What stands around the checker's lines, when no switch is offered.
    around: Option<String>,
}

/// The refusal, in plain words.
fn words(
    target: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    whose: &Whose,
    what: &str,
    with_the_rust: Option<&Check>,
) -> Result<String, Error> {
    let id = &unit.id;
    let command = |c: &str| harness_core::runtime_view::command_line(c, target.tool.as_deref());
    let ledger = harness_core::ledger::Ledger::of(target);
    let plan = harness_core::deps::plan_for(&ledger, unit)?;
    let notice = match (&plan, whose) {
        // Only the C that was in that run counts.
        (Some(plan), Whose::OtherRust(_)) => {
            let mut units = vec![unit];
            units.extend(harness_core::deps::transitive(plan, unit)?);
            memory_checker::notice_of_units(target, facts, &units)
        }
        (Some(plan), _) => memory_checker::notice(target, facts, plan),
        (None, _) => memory_checker::notice_of_unit(target, facts, unit),
    }
    .filter(|n| !n.another_only);
    let switches = Switches::of(&target.config).map_err(Error::InvalidPlan)?;
    let setting = notice
        .as_ref()
        .and_then(|n| n.how_to_give(target, &switches));
    let the_c = TheC {
        places: notice.as_ref().map(memory_checker::Notice::places_words),
        given: (notice.as_ref())
            .filter(|n| n.all_given(&switches))
            .map(|_| switches.words()),
        around: (notice.as_ref())
            .filter(|n| n.offered.is_empty())
            .and_then(memory_checker::Notice::around_words),
        setting,
    };
    let mut said = match against_the_rust(with_the_rust) {
        None => format!("{id}'s Rust was not judged, and nothing is said against it. "),
        Some(_) => format!("{id}'s Rust was not judged. "),
    };
    match whose {
        Whose::OtherRust(found) => said.push_str(&other_rust_words(
            target,
            facts,
            plan.as_ref(),
            found,
            what,
            &the_c,
            &command,
        )?),
        Whose::TestProgram | Whose::Changed | Whose::NotKnown(_) => {
            said.push_str(&match whose {
                Whose::NotKnown(why) => not_known_words(unit, *why, what, &command),
                _ => test_program_words(target, unit, whose, what, &command),
            });
            if let Some(how) = &the_c.setting {
                said.push_str(&format!(
                    " Or, when the C is what does something else there: it seems to offer a switch \
                     against that: {how}."
                ));
            } else if let Some(around) = &the_c.around {
                said.push_str(&format!(
                    " The C names the checker, and offers no switch on the lines that ask for it; \
                     {around}."
                ));
            }
        }
    }
    if let Some(own) = against_the_rust(with_the_rust) {
        said.push_str(&format!(
            "\nWith this piece's own Rust linked, the judge saw this there: {own}\nThat may come \
             from the same cause, or be a fault of this Rust: it is judged for it once the cause \
             above is gone."
        ));
    }
    Ok(said)
}

/// The words when the run with every piece as its C said nothing: whose doing
/// it is stays open, and nobody is named.
fn not_known_words(
    unit: &Unit,
    why: NotTried,
    what: &str,
    command: &dyn Fn(&str) -> String,
) -> String {
    let why = match why {
        NotTried::NoLink => "it could not be built that way",
        NotTried::Varied => "built that way it does not give the same result on every run",
        _ => "built that way it was stopped at the time limit",
    };
    format!(
        "With the memory checker on, and this piece still C, its test program does this already: \
         {what}\nWhether it also does with every other piece as its C is not known: {why}. So \
         nobody can say whose doing it is. `{}` runs the test program with every piece as its C \
         and says what it finds.",
        command(&format!("gen-driver {} --measure-again", unit.id))
    )
}

/// Whose test program must change, and how: one the harness wrote is
/// measured again, one written by hand is the person's to edit.
fn test_program_words(
    target: &TargetContext,
    unit: &Unit,
    whose: &Whose,
    what: &str,
    command: &dyn Fn(&str) -> String,
) -> String {
    let ledger = harness_core::ledger::Ledger::of(target);
    let by_hand = harness_core::driver::written_by_hand(&ledger, unit);
    let measure = command(&format!("gen-driver {} --measure-again", unit.id));
    // One the harness wrote whose record is gone cannot be measured before
    // that is put right.
    let gone = harness_core::test_program::record_gone(&ledger, &unit.id, target.tool.as_deref());
    let first = gone.map_or_else(String::new, |l| format!(" But first: {}.", l.words()));
    let edit = |path: &str| {
        format!(
            "It was written by hand ({}), so it is yours to edit: take out what it prints that \
             such a build changes (a size, an address, a count of bytes the C keeps)",
            harness_core::text::safe_line(path)
        )
    };
    match (whose, by_hand) {
        (Whose::Changed, None) => format!(
            "With the memory checker on, its test program fails with every piece as C, so with no \
             Rust at all: {what}\nIt did not when it was accepted: something changed since, or it \
             does not happen on every run. Run `{measure}`.{first}"
        ),
        (Whose::Changed, Some(path)) => format!(
            "With the memory checker on, its test program fails with every piece as C, so with no \
             Rust at all: {what}\nSo it is the test program that is wrong there, or the C. The \
             test program was written by hand ({}), so it is yours to mend where the lines above \
             point to it.",
            harness_core::text::safe_line(&path)
        ),
        (_, by_hand) => format!(
            "Its test program prints something else when the C is built with the memory checker, \
             with no Rust linked at all: {what}\nNo Rust can match both, so the test program is \
             what must change{}",
            match by_hand {
                None => format!(
                    ": run `{measure}`, which measures it by this rule and says what to do \
                     next.{first}"
                ),
                Some(path) => format!(". {}.", edit(&path)),
            }
        ),
    }
}

/// `A`, `A and B`, `A, B and C`: all of `names`.
fn all_of(names: &[String]) -> String {
    memory_checker::some_of(names, names.len())
}

/// How many pieces were tried, and each reason why one was not, with how
/// many: " 1 of the 4 pieces linked as Rust was tried; 2 were not (…), 1 was
/// not (…)."; empty when all were.
fn not_tried_words(found: &Search) -> String {
    let mut parts: Vec<String> = Vec::new();
    for why in [
        NotTried::NoTime,
        NotTried::Found,
        NotTried::NoLink,
        NotTried::TimedOut,
        NotTried::Varied,
    ] {
        let n = found.not_tried.iter().filter(|w| **w == why).count();
        let words = match why {
            NotTried::NoTime => format!(
                "no new try is started after {} seconds",
                SEARCH_FOR.as_secs()
            ),
            NotTried::Found => "one was found earlier in this run".into(),
            NotTried::NoLink => "the program does not link".into(),
            NotTried::TimedOut => "the program was stopped at its time limit, which says \
                                   nothing"
                .into(),
            NotTried::Varied => "the program does not give the same result on every run".into(),
        };
        if n > 0 {
            let were = if n == 1 { "was" } else { "were" };
            parts.push(format!("{n} {were} not ({words})"));
        }
    }
    let tried = found.linked.len() - found.not_tried.len();
    match parts.is_empty() {
        true => String::new(),
        false => format!(
            " {tried} of the {} pieces linked as Rust {} tried; {}.",
            found.linked.len(),
            if tried == 1 { "was" } else { "were" },
            parts.join(", ")
        ),
    }
}

/// The words when the Rust of other pieces makes the test program fail: which
/// pieces, what may be behind it as far as the runs showed it, and what
/// helps.
fn other_rust_words(
    target: &TargetContext,
    facts: &Facts,
    plan: Option<&Plan>,
    found: &Search,
    what: &str,
    the_c: &TheC,
    command: &dyn Fn(&str) -> String,
) -> Result<String, Error> {
    let does = match found.only_prints {
        true => "prints something else than without it",
        false => "fails",
    };
    let mut said = format!(
        "With the memory checker on, and this piece still C, its test program {does} already: \
         {what}\n"
    );
    if found.unsteady {
        said.push_str(
            "It does not happen on every run: run once more, the programs did not do the same, \
             so no piece is named. Judge it again; if it comes back each time, the pieces are \
             tried again.",
        );
        return Ok(said);
    }
    said.push_str(
        "With every other piece as its C too it does not, so the Rust of another piece has a \
         part in it. ",
    );
    let left = not_tried_words(found);
    let alone: Vec<String> = found.alone.iter().map(|f| f.piece.clone()).collect();
    let fault = match found.alone.is_empty() {
        true => found.fault,
        false => found.alone.iter().all(|f| f.fault),
    };
    // Those with whose Rust one was reported, when it is not all of them.
    let faulty: Vec<String> = (found.alone.iter())
        .filter(|f| f.fault)
        .map(|f| f.piece.clone())
        .collect();
    let (whose_rust, more_than_one) = match alone.as_slice() {
        [one] if found.linked.len() == 1 => {
            said.push_str(&format!("The only one linked as Rust is {one}."));
            (format!("{one}'s Rust"), false)
        }
        [one] => {
            said.push_str(&format!(
                "It is {one}{}: with its Rust alone, and every other piece as its C, the test \
                 program {does}.{left}",
                match found.earlier {
                    true => ", which was found earlier in this run too",
                    false => "",
                }
            ));
            (format!("{one}'s Rust"), false)
        }
        [] if found.not_tried.is_empty() => {
            said.push_str(&format!(
                "None of them does it alone, so it takes several together. Linked as Rust \
                 were {}.",
                all_of(&found.linked)
            ));
            ("the Rust of one of them".to_string(), true)
        }
        [] => {
            said.push_str(&format!(
                "None of those tried does it alone.{left} It is one that was not tried, or \
                 several together. Linked as Rust were {}.",
                all_of(&found.linked)
            ));
            ("the Rust of one of them".to_string(), true)
        }
        many => {
            said.push_str(&format!(
                "Each of {} does it alone: with its Rust, and every other piece as its C, the test \
                 program {does}.{left}",
                all_of(many)
            ));
            ("the Rust of each of them".to_string(), true)
        }
    };
    let config = memory_checker::config_rel(target);
    // A fault in memory is spoken of only where the checker reported one.
    let wrong = "does something wrong with memory, which only the checker shows";
    let or_the_c = "or the C uses more of a block than that Rust gave it; the lines above say \
                    which function did it";
    let (its_rust, not_known) = match fault {
        true => (format!("{whose_rust} {wrong}"), String::new()),
        false => (
            format!("{whose_rust} does something else than its C there"),
            {
                let ends = match found.only_prints {
                    true => "prints something else",
                    false => "ends otherwise",
                };
                // The run quoted above is another one than those of the
                // pieces alone, and may hold a report.
                let its_own = !found.alone.is_empty() && found.linked.len() > 1;
                match (faulty.is_empty(), its_own) {
                    (true, false) => format!(
                        "\nThe checker reported no fault in memory there: with {whose_rust} the \
                         test program {ends}, and the cause is not known."
                    ),
                    (true, true) => format!(
                        "\nWith {whose_rust} alone the checker reported no fault in memory: the \
                         test program {ends}, and the cause is not known."
                    ),
                    (false, _) => format!(
                        "\nWith {}'s Rust alone the checker reported a fault in memory; with that \
                         of the others it reported none: the test program {ends}, and the cause \
                         is not known.",
                        all_of(&faulty)
                    ),
                }
            },
        ),
    };
    let both = |places: &str| {
        format!(
            "{not_known}\nTwo things can be behind it. The C names the checker ({places}), so it \
             may do something else when it is built with it, which no Rust can know of; or \
             {its_rust}."
        )
    };
    match (&the_c.places, &the_c.given, &the_c.setting) {
        (None, ..) if fault => said.push_str(&format!(
            "\nNo C in that run names the checker, so {whose_rust} probably {wrong}, {or_the_c}."
        )),
        (None, ..) => said.push_str(&format!("{not_known} No C in that run names the checker.")),
        (_, Some(given), _) if fault => said.push_str(&format!(
            "\nThe builds with the memory checker are given {given} already, and the C seems to \
             offer no other switch, so {whose_rust} probably {wrong}, {or_the_c}."
        )),
        (_, Some(given), _) => said.push_str(&format!(
            "{not_known} The builds with the memory checker are given {given} already, and the C \
             seems to offer no other switch."
        )),
        (Some(places), None, Some(how)) => said.push_str(&format!(
            "{} The C seems to offer a switch against the first: {how}. If the same is said with \
             it, the first is not what is behind it.",
            both(places)
        )),
        (Some(places), None, None) => said.push_str(&format!(
            "{} {} A switch you know of goes under [oracle] in {config} as {} = [\"NAME\"].",
            both(places),
            match &the_c.around {
                Some(around) => format!(
                    "The C offers no switch against the first on the lines that ask for the \
                     checker; {around}."
                ),
                None => "Nothing in the C seems to offer a switch against the first.".to_string(),
            },
            memory_checker::SETTING
        )),
    }
    if more_than_one {
        said.push_str(&format!(
            "\n`{}` checks one of them by itself, and may pass: its own test program may not \
             reach the fault.",
            command("verify <piece>")
        ));
    } else if let [one] = alone.as_slice() {
        said.push_str(&format!(
            "\n`{}` checks it by itself, and may pass: its own test program may not reach the \
             fault.",
            command(&format!("verify {one}"))
        ));
        if let Some(ask) = plan.and_then(|p| p.unit(one).ok()).and_then(|u| {
            let attempt = made_by(target, facts, u)?;
            Some(format!(
                "{} {}",
                command(&format!(
                    "migrate {one} --from {attempt} --steer \"<what was seen>\" --promote"
                )),
                harness_core::runtime_view::MODEL_FLAGS
            ))
        }) {
            said.push_str(&format!(
                " `{ask}` asks a model for another Rust of it, told in your words what was seen \
                 here."
            ));
        }
    }
    Ok(said)
}

/// The try the Rust of `unit` in use came from, when a note can be given
/// over it.
fn made_by(target: &TargetContext, facts: &Facts, unit: &Unit) -> Option<String> {
    use harness_core::attempts;
    let ledger = harness_core::ledger::Ledger::of(target);
    let digest = attempts::unit_crate_digest(&ledger, unit).ok()??;
    let records = attempts::load_unit_attempts(&ledger, &unit.id).ok()?;
    let (unit_source, driver) = attempts::current_binding(target, facts, unit).ok()?;
    let found = attempts::try_in_use(&records, &unit_source, &driver, &digest).ok()?;
    Some(found.found.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Pieces linked as Rust, and what each one's program does, run by run
    /// (the last goes on): `f` fails with a fault in memory reported, `x`
    /// fails without, `.` ends well, `t` is stopped at the time limit, `v`
    /// varies; one with no letter does not link. `failed` and `as_c` are the
    /// programs the search starts from. What was run is written down.
    struct Pieces {
        linked: Vec<String>,
        does: std::collections::BTreeMap<&'static str, &'static str>,
        ran: RefCell<Vec<String>>,
    }

    impl Pieces {
        fn ran(&self, name: &str) -> Option<Ran> {
            let does = self.does.get(name).copied().unwrap_or(".");
            let before = self.ran.borrow().iter().filter(|r| *r == name).count();
            let last = does.len().checked_sub(1)?;
            let does = does.as_bytes()[before.min(last)];
            self.ran.borrow_mut().push(name.to_string());
            Some(Ran {
                check: Check {
                    name: "sanitizers".into(),
                    passed: does == b'.',
                    detail: match does {
                        b'v' => format!("{}x", harness_core::verdict::TEST_VARIES_LEAD_IN),
                        _ => String::new(),
                    },
                },
                end: match does {
                    b't' => End::TimedOut,
                    _ => End::Exited {
                        code: Some(1),
                        stdout_len: 0,
                    },
                },
                fault: does == b'f',
                program: PathBuf::from(name),
            })
        }
    }

    impl OtherPieces for Pieces {
        fn as_rust(&self) -> Vec<String> {
            self.linked.clone()
        }
        fn run(&self, rust: Option<&str>) -> Result<Option<Ran>, Error> {
            Ok(self.ran(rust.expect("one piece")))
        }
        fn again(&self, program: &Path) -> Result<Ran, Error> {
            Ok(self.ran(&program.display().to_string()).expect("built"))
        }
    }

    fn pieces(linked: &[&str], does: &[(&'static str, &'static str)]) -> Pieces {
        Pieces {
            linked: linked.iter().map(|s| s.to_string()).collect(),
            does: does.iter().copied().chain([("failed", "f")]).collect(),
            ran: RefCell::default(),
        }
    }

    fn search(pieces: &Pieces, time: Duration, known: &[&str]) -> Search {
        let known: Vec<String> = known.iter().map(|s| s.to_string()).collect();
        let start = Start {
            failed: Path::new("failed"),
            as_c: Path::new("as_c"),
            fault: false,
            only_prints: false,
            known: &known,
        };
        look_for(pieces, &start, time, &|ran| {
            Ok(match (ran.check.passed, &ran.end) {
                (true, _) => Shows::Not,
                _ if says_test_varies(&ran.check.detail) => Shows::Nothing(NotTried::Varied),
                (_, End::TimedOut) => Shows::Nothing(NotTried::TimedOut),
                _ => Shows::Same(ran.fault),
            })
        })
        .expect("search")
    }

    fn found(piece: &str, fault: bool) -> Found {
        Found {
            piece: piece.into(),
            fault,
        }
    }

    #[test]
    fn each_piece_is_tried_alone_in_the_plans_order_until_the_time_is_up() {
        let all = pieces(&["u-a", "u-b", "u-c"], &[("u-b", "f"), ("u-c", "x")]);
        let got = search(&all, SEARCH_FOR, &[]);
        assert_eq!(got.alone, [found("u-b", true), found("u-c", false)]);
        assert!(got.not_tried.is_empty() && !got.unsteady);
        // Each found one is run twice, and so is the program with the C.
        assert_eq!(
            *all.ran.borrow(),
            ["u-a", "u-b", "u-b", "u-c", "u-c", "as_c"]
        );

        // No time: nothing is started, and it is said how many were not.
        let late = pieces(&["u-a", "u-b", "u-c"], &[("u-b", "f")]);
        let got = search(&late, Duration::ZERO, &[]);
        assert_eq!(got.alone, []);
        assert_eq!(got.not_tried, [NotTried::NoTime; 3]);
        assert_eq!(*late.ran.borrow(), ["failed", "as_c"]);

        // The only one is it: the program that failed is run once more.
        let one = pieces(&["u-a"], &[]);
        assert_eq!(
            search(&one, Duration::ZERO, &[]).alone,
            [found("u-a", true)]
        );
        assert_eq!(*one.ran.borrow(), ["failed", "as_c"]);

        // A program that does not link says nothing of its piece.
        let odd = pieces(&["u-a", "u-b"], &[("u-a", "")]);
        let got = search(&odd, SEARCH_FOR, &[]);
        assert_eq!(
            (got.alone.len(), got.not_tried),
            (0, vec![NotTried::NoLink])
        );
    }

    /// One stopped at the time limit may only be slow, and one that varies
    /// says nothing: neither is held against a piece.
    #[test]
    fn a_time_out_and_a_varying_run_count_as_not_tried() {
        let odd = pieces(&["u-a", "u-b", "u-c"], &[("u-a", "t"), ("u-c", "v")]);
        let got = search(&odd, SEARCH_FOR, &[]);
        assert_eq!(got.alone, []);
        assert_eq!(got.not_tried, [NotTried::TimedOut, NotTried::Varied]);
    }

    /// Whatever names a piece has to repeat: the piece's own program, the
    /// one that failed, and the one with every piece as its C.
    #[test]
    fn what_does_not_repeat_names_no_piece() {
        for does in [
            &[("u-b", "f.")][..],
            &[("u-b", "ft")],
            &[("failed", ".")],
            &[("u-b", "f"), ("as_c", "f")],
            &[("as_c", "t")],
        ] {
            let mut all = pieces(&["u-a", "u-b"], &[]);
            all.does.extend(does.iter().copied());
            let got = search(&all, SEARCH_FOR, &[]);
            assert!(got.unsteady && got.alone.is_empty(), "{does:?}: {got:?}");
        }
        let one = pieces(&["u-a"], &[]);
        let mut one = one;
        one.does.insert("failed", ".");
        let got = search(&one, SEARCH_FOR, &[]);
        assert!(got.unsteady && got.alone.is_empty(), "{got:?}");
    }

    /// A piece found earlier in the run is tried first, and the search ends
    /// at it; when it is not the one here, every other is tried.
    #[test]
    fn a_piece_found_earlier_in_the_run_is_tried_first() {
        let all = pieces(&["u-a", "u-b", "u-c"], &[("u-c", "f")]);
        let got = search(&all, SEARCH_FOR, &["u-c", "u-z"]);
        assert_eq!(got.alone, [found("u-c", true)]);
        assert!(got.earlier);
        assert_eq!(got.not_tried, [NotTried::Found; 2]);
        assert_eq!(*all.ran.borrow(), ["u-c", "u-c", "as_c"]);

        let all = pieces(&["u-a", "u-b", "u-c"], &[("u-b", "f")]);
        let got = search(&all, SEARCH_FOR, &["u-c"]);
        assert_eq!(got.alone, [found("u-b", true)]);
        assert!(!got.earlier && got.not_tried.is_empty());
    }

    /// How many were tried and how many not is said beside what was found.
    #[test]
    fn a_search_cut_short_says_so() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let root = std::env::temp_dir();
        let config =
            toml::from_str("schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n")
                .expect("config");
        let target = TargetContext::folder_form(root, config);
        let the_c = TheC {
            places: None,
            given: None,
            setting: None,
            around: None,
        };
        let words_of = |found: &Search, the_c: &TheC| {
            let command = |c: &str| format!("harness {c}");
            other_rust_words(
                &target,
                &Facts::default(),
                None,
                found,
                "x",
                the_c,
                &command,
            )
            .expect("words")
        };
        let words = |alone: &[&str], tried: usize| {
            let found = Search {
                linked: ["u-a", "u-b", "u-c"].map(String::from).into(),
                alone: alone.iter().map(|s| found(s, true)).collect(),
                not_tried: vec![NotTried::NoTime; 3 - tried],
                fault: true,
                ..Search::default()
            };
            words_of(&found, &the_c)
        };
        let none = words(&[], 2);
        assert!(
            none.contains(
                "None of those tried does it alone. 2 of the 3 pieces linked as Rust were \
                 tried; 1 was not (no new try is started after 120 seconds). It is one that was \
                 not tried, or several together. Linked as Rust were u-a, u-b and u-c."
            ),
            "{none}"
        );
        let one = words(&["u-b"], 2);
        assert!(
            one.contains("It is u-b: ")
                && one.contains("2 of the 3 pieces linked as Rust were tried"),
            "{one}"
        );
        let two = words(&["u-b", "u-c"], 3);
        assert!(
            two.contains("Each of u-b and u-c does it alone") && !two.contains("tried"),
            "{two}"
        );

        // One had a fault in memory reported with it alone, one had not: each
        // is said, and no more.
        let mixed = Search {
            linked: ["u-a", "u-b"].map(String::from).into(),
            alone: vec![found("u-a", true), found("u-b", false)],
            fault: true,
            ..Search::default()
        };
        let says = words_of(&mixed, &the_c);
        assert!(
            says.contains(
                "With u-a's Rust alone the checker reported a fault in memory; with that of the \
                 others it reported none: the test program ends otherwise, and the cause is not \
                 known."
            ) && !says.contains("probably")
                && !says.contains("reported no fault"),
            "{says}"
        );
        let mixed = Search {
            alone: vec![found("u-b", false)],
            ..mixed
        };
        let says = words_of(&mixed, &the_c);
        assert!(
            says.contains("With u-b's Rust alone the checker reported no fault in memory: "),
            "{says}"
        );

        // What is said of the cause needs the checker's own report of a
        // fault in memory, and "probably" needs that the C explains nothing.
        let one = |fault: bool| Search {
            linked: vec!["u-a".into()],
            alone: vec![found("u-a", fault)],
            fault,
            ..Search::default()
        };
        let probably = "u-a's Rust probably does something wrong with memory, which only the \
                        checker shows, or the C uses more of a block than that Rust gave it; the \
                        lines above say which function did it.";
        let says = words_of(&one(true), &the_c);
        assert!(
            says.contains(&format!(
                "No C in that run names the checker, so {probably}"
            )),
            "{says}"
        );
        let says = words_of(&one(false), &the_c);
        assert!(
            says.contains(
                "The checker reported no fault in memory there: with u-a's Rust the test program \
                 ends otherwise, and the cause is not known. No C in that run names the checker."
            ) && !says.contains("probably")
                && !says.contains("wrong with memory"),
            "{says}"
        );
        let given = TheC {
            places: Some("a.h line 1".into()),
            given: Some("NO_MARKS".into()),
            ..the_c
        };
        let says = words_of(&one(true), &given);
        assert!(
            says.contains(&format!(
                "are given NO_MARKS already, and the C seems to offer no other switch, so \
                 {probably}"
            )),
            "{says}"
        );
        assert!(!words_of(&one(false), &given).contains("probably"));
        let unsteady = Search {
            unsteady: true,
            alone: Vec::new(),
            ..one(true)
        };
        let says = words_of(&unsteady, &given);
        assert!(
            says.contains("It does not happen on every run") && !says.contains("u-a"),
            "{says}"
        );
    }
}
