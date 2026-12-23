//! Runs of a built test program made again and again, and what they say
//! together: a result counts only when it is the same every time.
//!
//! Where a piece's test program runs threads ([`harness_core::threads`]),
//! timing can decide what one run gives, and one run taken as the answer
//! accepts a wrong Rust on a lucky day (zstd's `u-zstdmt_compress`,
//! 2026-12-21). So every kind of run the judge takes an answer from (each
//! build of the test program linked with the C, and with the Rust) is made
//! [`RUNS`] times there, a few at once: a busy machine only makes timing
//! show itself sooner. Nothing is built again.
//!
//! A piece without threads keeps its single run of the C (which its check
//! as a test program ran three times already) and gets one more run of the
//! Rust ([`RUST_RUNS_ALONE`]): cheap, and enough to see an answer that
//! depends on an address or on a hash map's order.

use crate::confine::DriverRun;
use crate::diff_lines;
use crate::exec::RunFailure;
use crate::left;
use crate::pool;
use crate::sanitizers_rust::End;
use harness_core::did_not_end::DidNotEnd;
use harness_core::error::Error;
use harness_core::threads::RUNS;
use harness_core::verdict::{
    Check, FAULT_ON_SOME_RUNS, RUST_VARIES_LEAD_IN, SANITIZERS_RUST_FAULTS, TEST_VARIES_LEAD_IN,
};
use std::cell::Cell;
use std::time::{Duration, Instant};

/// How many times the test program linked with the Rust runs for a piece
/// without threads.
pub(crate) const RUST_RUNS_ALONE: usize = 2;

/// How many rounds of [`RUNS`] the C is run again before a Rust that varies
/// is blamed for it: what the test program prints could vary on the C too,
/// only more rarely.
const ROUNDS_BEFORE_BLAME: usize = 2;

/// The time the repeats of one check of a threaded piece may take, all
/// kinds of run together. Past it, each kind of run is still made
/// [`FEWEST`] times.
const BUDGET: Duration = Duration::from_secs(60);

/// A kind of run is never made fewer times than this for a threaded piece:
/// a result wrong one run in three passes 8 runs four times in a hundred,
/// and the check has several kinds.
const FEWEST: usize = 8;

/// How many runs go at once, at most.
const AT_ONCE: usize = 4;

/// How one run of a test program ended.
pub(crate) type Run = Result<DriverRun, RunFailure>;

/// The repeats of one check: whether the piece's test program may run
/// threads, and the time its repeats took so far.
#[derive(Debug)]
pub(crate) struct Repeats {
    threaded: bool,
    spent: Cell<Duration>,
}

impl Repeats {
    /// The repeats of a check of a piece whose test program may run
    /// threads (`threaded`) or cannot.
    pub(crate) fn new(threaded: bool) -> Repeats {
        Repeats {
            threaded,
            spent: Cell::new(Duration::ZERO),
        }
    }

    /// Every run of one build: `once` made [`RUNS`] times where threads
    /// run, else `alone` times. The first runs alone.
    pub(crate) fn runs(
        &self,
        alone: usize,
        once: &(dyn Fn() -> Result<Run, Error> + Sync),
    ) -> Result<Vec<Run>, Error> {
        let first = once()?;
        self.more(first, alone, once)
    }

    /// `first`, already made, and the runs that go with it, in that order.
    pub(crate) fn more(
        &self,
        first: Run,
        alone: usize,
        once: &(dyn Fn() -> Result<Run, Error> + Sync),
    ) -> Result<Vec<Run>, Error> {
        if !self.threaded {
            let mut runs = vec![first];
            // One cut off is made once more, as where threads run: whichever
            // run a busy moment hits, the two are not alike.
            let wanted = if cut_off(&runs[0]) {
                alone.max(2)
            } else {
                alone
            };
            while runs.len() < wanted {
                runs.push(once()?);
            }
            return Ok(runs);
        }
        let started = Instant::now();
        let before = self.spent.get();
        let runs = repeat(first, RUNS, FEWEST, once, &|| {
            before + started.elapsed() >= BUDGET
        });
        self.spent.set(before + started.elapsed());
        runs
    }

    /// Whether the C, which gave the same on every one of `runs`, still
    /// does over more rounds: asked before a Rust that varies is blamed.
    /// The words of a test program that varies, `None` when the C is steady.
    /// `rust`: that Rust did not match the C on a run that was not cut off
    /// ([`failed_for_certain`]); then a run of the C that only was cut off
    /// says nothing against it, and the Rust keeps the blame.
    pub(crate) fn c_varies_after_all(
        &self,
        first: &Run,
        checked: bool,
        rust: bool,
        once: &(dyn Fn() -> Result<Run, Error> + Sync),
    ) -> Result<Option<String>, Error> {
        if !self.threaded {
            return Ok(None);
        }
        let runs = repeat(
            clone_of(first),
            1 + ROUNDS_BEFORE_BLAME * RUNS,
            1 + ROUNDS_BEFORE_BLAME * FEWEST,
            once,
            &|| self.spent.get() >= BUDGET,
        )?;
        Ok(on_the_c(&runs, checked, rust))
    }
}

/// [`Repeats::c_varies_after_all`] of the C's `runs`.
fn on_the_c(runs: &[Run], checked: bool, rust: bool) -> Option<String> {
    let only_cut_off = did_not_end("", runs).is_some();
    test_varies(runs, checked).filter(|_| !(rust && only_cut_off))
}

/// One run of the C for the Rust to be held to. One that was cut off
/// ([`cut_off`]) is made once more: a busy machine does that too, and
/// nothing can be held to a run that did not end.
pub(crate) fn to_hold_to(once: &dyn Fn() -> Result<Run, Error>) -> Result<Run, Error> {
    let run = once()?;
    if cut_off(&run) {
        return once();
    }
    Ok(run)
}

/// How the words of a run of the C that did not end well begin.
pub(crate) const C_SIDE_FAILED: &str = "C-side run failed: ";

/// The words of a run of the C that was cut off ([`cut_off`]); `None` for
/// any other. No Rust is held to such a run: every good one would differ
/// from it, and one that was cut off too would match.
pub(crate) fn c_cut_off(c: &Run) -> Option<String> {
    c.as_ref()
        .err()
        .filter(|_| cut_off(c))
        .map(|e| format!("{C_SIDE_FAILED}{e}"))
}

/// Whether every one of `held`, the checks of runs held to the C's run `c`,
/// passed, and `c` ended: runs that were all cut off match one another.
pub(crate) fn all_held(c: &Run, held: &[Check]) -> bool {
    c_cut_off(c).is_none() && held.iter().all(|check| check.passed)
}

/// Whether one of `runs` that did not pass was not merely cut off: it gave
/// something else than the C they are held to, or ended badly by itself.
/// That C, `c`, ended by itself ([`c_cut_off`]).
pub(crate) fn failed_for_certain(c: Option<&Run>, runs: &[Run], passed: &[bool]) -> bool {
    (runs.iter().zip(passed)).any(|(run, passed)| !passed && !merely_cut_off(run, c))
}

/// Whether the last of `runs` had printed something else than one before it
/// when it was stopped ([`printed_otherwise`]).
pub(crate) fn last_printed_otherwise(runs: &[Run]) -> bool {
    runs.split_last().is_some_and(|(last, before)| {
        (before.iter()).any(|ended| printed_otherwise(ended, last, RUNS_OF_ONE).is_some())
    })
}

/// Whether `run` was cut off ([`cut_off`]) and, as far as it got, had printed
/// what `other` did: nothing certain is known of it.
fn merely_cut_off(run: &Run, other: Option<&Run>) -> bool {
    cut_off(run)
        && other
            .and_then(|o| printed_otherwise(o, run, RUNS_OF_ONE))
            .is_none()
}

/// Where `run`, a test program that was stopped at the time limit, had
/// already printed something else than `ended`, a run that ended well: no
/// busy machine does that. `None` when what had arrived is how the other
/// begins, or for any other two.
pub(crate) fn printed_otherwise(
    ended: &Run,
    run: &Run,
    sides: diff_lines::Sides<'_>,
) -> Option<String> {
    match (ended, run) {
        (
            Ok(ended),
            Err(RunFailure::TimedOut {
                by_line: true,
                printed,
                ..
            }),
        ) if !ended.out.stdout.starts_with(printed) => {
            Some(diff_lines::words(&ended.out.stdout, printed, sides))
        }
        _ => None,
    }
}

/// `first` and runs of `once` after it until there are `wanted`, or, once
/// `out_of_time`, at least `fewest`. A run cut off ([`cut_off`]) while
/// others ran beside it may be the machine's doing: it is dropped and the
/// runs go on one at a time. One cut off while alone counts, and one more
/// run says whether it always is.
fn repeat(
    first: Run,
    wanted: usize,
    fewest: usize,
    once: &(dyn Fn() -> Result<Run, Error> + Sync),
    out_of_time: &dyn Fn() -> bool,
) -> Result<Vec<Run>, Error> {
    let mut at_once = pool::workers().min(AT_ONCE);
    let mut runs = vec![first];
    if cut_off(&runs[0]) {
        runs.push(once()?);
        return Ok(runs);
    }
    while runs.len() < wanted && !(runs.len() >= fewest && out_of_time()) {
        let batch = at_once.min(wanted - runs.len());
        let mut results: Vec<Result<Run, Error>> = Vec::new();
        pool::run(
            batch,
            batch,
            &|_| once(),
            &|r| r.is_err(),
            pool::StopAt::Worker,
            |_, r| results.push(r),
        );
        for result in results {
            let run = result?;
            if cut_off(&run) {
                if batch > 1 {
                    at_once = 1;
                    continue;
                }
                runs.push(run);
                return Ok(runs);
            }
            runs.push(run);
        }
    }
    Ok(runs)
}

/// Stopped at the time limit, or never started: what a busy machine does to
/// a program that has nothing wrong with it.
fn cut_off(run: &Run) -> bool {
    run.as_ref().is_err_and(a_cut_off)
}

/// The same of how a run ended.
pub(crate) fn a_cut_off(end: &RunFailure) -> bool {
    matches!(end, RunFailure::TimedOut { .. } | RunFailure::NotStarted(_))
}

/// A copy of `run`, as far as [`same`] and its words read it.
fn clone_of(run: &Run) -> Run {
    match run {
        Ok(r) => Ok(r.clone()),
        Err(e) => Err(e.clone()),
    }
}

/// The runs of `check` that were cut off ([`cut_off`]), when nothing else is
/// wrong with `runs`: every other one ended well, and those all gave the
/// same. `None` when none was.
pub(crate) fn did_not_end(check: &str, runs: &[Run]) -> Option<DidNotEnd> {
    let mut seen = DidNotEnd {
        check: check.to_string(),
        of: runs.len(),
        not_ended: 0,
        secs: 0,
        not_started: 0,
        compiler: false,
    };
    let mut ended: Option<&Run> = None;
    for run in runs {
        match run {
            Err(RunFailure::TimedOut { secs, .. }) => {
                seen.not_ended += 1;
                seen.secs = *secs;
            }
            Err(RunFailure::NotStarted(_)) => seen.not_started += 1,
            Err(RunFailure::Failed(_) | RunFailure::Exited { .. }) => return None,
            Ok(_) if ended.is_some_and(|first| !same(first, run)) => return None,
            Ok(_) => ended = ended.or(Some(run)),
        }
    }
    if runs
        .iter()
        .any(|run| cut_off(run) && !merely_cut_off(run, ended))
    {
        return None;
    }
    (seen.not_ended + seen.not_started > 0).then_some(seen)
}

/// The same of `runs`, which all ended well, when `slow` of them took longer
/// than `limit`; `None` when they did not all give the same, which no busy
/// machine does.
pub(crate) fn took_too_long(
    check: &str,
    runs: &[Run],
    slow: usize,
    limit: Duration,
) -> Option<DidNotEnd> {
    runs.windows(2)
        .all(|two| same(&two[0], &two[1]))
        .then(|| DidNotEnd {
            check: check.to_string(),
            of: runs.len(),
            not_ended: slow,
            secs: limit.as_secs(),
            not_started: 0,
            compiler: false,
        })
}

/// Two runs gave the same result: the same streams and the same files left
/// (times aside), or the same bad end.
pub(crate) fn same(a: &Run, b: &Run) -> bool {
    match (a, b) {
        (Ok(a), Ok(b)) => a.out == b.out && (a.left == b.left || a.left.same_but_time(&b.left)),
        (Err(_), Err(_)) => End::of(a).same_as(&End::of(b)),
        _ => false,
    }
}

/// What a set of runs held to a rule says.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Together {
    /// Every run passed.
    Passed,
    /// Every run failed, the same way: the first one's words are all there
    /// is to say.
    FailedAlike,
    /// Some passed and some did not, or none passed but not all in the
    /// same way.
    Varies {
        /// How many failed.
        failed: usize,
        /// The first that failed and was not merely cut off ([`cut_off`]),
        /// since that says more; else the first that failed.
        example: usize,
    },
}

/// `runs` judged together: `passed[i]` says whether run `i` passed, held to
/// the C's run `c`.
pub(crate) fn together(c: Option<&Run>, runs: &[Run], passed: &[bool]) -> Together {
    let failed = passed.iter().filter(|p| !**p).count();
    let Some(first) = passed.iter().position(|p| !p) else {
        return Together::Passed;
    };
    if failed == runs.len() && runs.iter().all(|r| same(r, &runs[0])) {
        return Together::FailedAlike;
    }
    let example = (first..runs.len())
        .find(|&i| !passed[i] && !merely_cut_off(&runs[i], c))
        .unwrap_or(first);
    Together::Varies { failed, example }
}

/// The words of a Rust whose result varies: on how many of its `of` runs
/// it did not match, that the C gave one result on all of its `c_runs`
/// (when there were several), what that points at, and then `example`, the
/// words of one run that did not match. A memory fault keeps its own words
/// first, as every reader of them expects.
pub(crate) fn rust_varies(
    threaded: bool,
    failed: usize,
    of: usize,
    c_runs: usize,
    example: &str,
) -> String {
    let count = if failed == of {
        format!("all {of} runs differed from the C, and not all in the same way")
    } else {
        format!(
            "{failed} of {of} runs did not match the C, and the other {} did",
            of - failed
        )
    };
    let points_at = if threaded {
        "Nothing was changed between the runs, which points at timing between threads: something \
         the Rust does in another order than the C, or without a lock or a wait the C has"
    } else {
        "Nothing was changed between the runs, which points at something that is not the same \
         from run to run: an address, the order of a hash map, the time, or memory read before \
         it was written"
    };
    if let Some((fault, rest)) = SANITIZERS_RUST_FAULTS.iter().find_map(|f| {
        example
            .strip_prefix(f)
            .and_then(|r| r.strip_prefix(" ("))
            .map(|r| (f, r))
    }) {
        return format!("{fault} ({FAULT_ON_SOME_RUNS}{count}. {points_at}. The report: {rest}");
    }
    let c = if c_runs > 1 {
        format!("; the C gave the same result on each of its {c_runs} runs")
    } else {
        String::new()
    };
    format!("{RUST_VARIES_LEAD_IN}{count}{c}. {points_at}. One run that did not match: {example}")
}

/// Two runs of the same program, as a difference between them is said.
const RUNS_OF_ONE: diff_lines::Sides<'static> = diff_lines::Sides {
    a: "most runs",
    b: "one run",
};

/// The words of a test program linked with the C whose `runs` are not all
/// the same, `None` when they are: on how many of how many runs, and the
/// first difference of one of them from what most runs gave. `checked`:
/// these runs were made with the memory checker on.
pub(crate) fn test_varies(runs: &[Run], checked: bool) -> Option<String> {
    let agree = |i: usize| runs.iter().filter(|r| same(r, &runs[i])).count();
    // What most runs gave; the earliest when several were as common.
    let (usual, most) = (0..runs.len())
        .map(|i| (i, agree(i)))
        .fold((0, 0), |best, now| if now.1 > best.1 { now } else { best });
    let odd = || runs.iter().filter(|r| !same(r, &runs[usual]));
    let odd = (odd().find(|r| !merely_cut_off(r, Some(&runs[usual])))).or(odd().next())?;
    let of = runs.len();
    let count = if most == 1 {
        format!("no two of {of} runs agreed")
    } else {
        format!("{} of {of} runs differed from the others", of - most)
    };
    let with = if checked {
        " with the memory checker on"
    } else {
        ""
    };
    Some(format!(
        "{TEST_VARIES_LEAD_IN}{count}{with}, and nothing was changed between them, so timing \
         between threads decides part of what it gives. It must print only what is the same \
         whichever thread runs first. The first difference: {}",
        difference(&runs[usual], odd)
    ))
}

/// Where `odd` first differs from `usual`, two runs of one program.
fn difference(usual: &Run, odd: &Run) -> String {
    for (ended, stopped) in [(usual, odd), (odd, usual)] {
        let sides = diff_lines::Sides {
            a: "a run that ended",
            b: "that run",
        };
        if let (Err(e), Some(differs)) = (stopped, printed_otherwise(ended, stopped, sides)) {
            return format!(
                "one run was stopped, and what it had printed differs, {differs} ({e})"
            );
        }
    }
    let (Ok(a), Ok(b)) = (usual, odd) else {
        let ended = |run: &Run| match run {
            Err(e) => format!("{} ({e})", End::of(run).words()),
            Ok(_) => End::of(run).words(),
        };
        return format!("most runs {}, one run {}", ended(usual), ended(odd));
    };
    if a.out.stdout != b.out.stdout {
        return diff_lines::words(&a.out.stdout, &b.out.stdout, RUNS_OF_ONE);
    }
    if a.out.stderr != b.out.stderr {
        return format!(
            "on stderr, {}",
            diff_lines::words(&a.out.stderr, &b.out.stderr, RUNS_OF_ONE)
        );
    }
    format!(
        "one run left other files than most runs: {}",
        left::two_run_differences(&a.left, &b.left).join("; ")
    )
}

/// What a passing check says of its repeats, after its own words; nothing
/// for a single run.
pub(crate) fn passed_tail(runs: usize) -> String {
    if runs > 1 {
        format!(", the same on each of {runs} runs")
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::RunOutput;
    use crate::left::Left;
    use harness_core::verdict::{says_only_cut_off, says_rust_varies, says_test_varies};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn printed(out: &str) -> Run {
        Ok(DriverRun {
            out: RunOutput {
                stdout: out.as_bytes().to_vec(),
                stderr: Vec::new(),
            },
            left: Left::empty(),
        })
    }

    fn stopped() -> Run {
        Err(RunFailure::TimedOut {
            secs: 5,
            stdout_len: 0,
            ending: String::new(),
            by_line: true,
            printed: Vec::new(),
        })
    }

    /// Where threads run, every kind of run is made [`RUNS`] times; where
    /// none run, as often as the caller says; and a first run stopped at the
    /// time limit is made once more in both, never again and again.
    #[test]
    fn how_many_times_a_program_is_run() {
        let made = AtomicUsize::new(0);
        let once = || {
            made.fetch_add(1, Ordering::SeqCst);
            Ok(printed("x\n"))
        };
        assert_eq!(Repeats::new(true).runs(1, &once).unwrap().len(), RUNS);
        assert_eq!(made.swap(0, Ordering::SeqCst), RUNS);
        let alone = Repeats::new(false);
        assert_eq!(alone.runs(1, &once).unwrap().len(), 1);
        assert_eq!(alone.runs(RUST_RUNS_ALONE, &once).unwrap().len(), 2);
        assert_eq!(made.swap(0, Ordering::SeqCst), 3);
        let slow = || {
            made.fetch_add(1, Ordering::SeqCst);
            Ok(stopped())
        };
        for alone in [1, RUST_RUNS_ALONE] {
            assert_eq!(Repeats::new(false).runs(alone, &slow).unwrap().len(), 2);
            assert_eq!(Repeats::new(true).runs(alone, &slow).unwrap().len(), 2);
        }
        assert_eq!(made.load(Ordering::SeqCst), 8);
    }

    /// A run that printed a wrong line and was then stopped gave another
    /// result: no busy machine does that. One whose lines are how the others
    /// begin was only cut off.
    #[test]
    fn a_wrong_line_before_the_time_limit_is_a_result() {
        let hung = |lines: &str| {
            Err(RunFailure::TimedOut {
                secs: 5,
                stdout_len: lines.len(),
                ending: String::new(),
                by_line: true,
                printed: lines.as_bytes().to_vec(),
            })
        };
        let c = || printed("a\nb\n");
        for (lines, certain) in [("", false), ("a\n", false), ("a\nx\n", true)] {
            let runs = [c(), c(), hung(lines)];
            assert_eq!(did_not_end("", &runs).is_none(), certain, "{lines:?}");
            let words = test_varies(&runs, false).expect("they differ");
            assert!(says_test_varies(&words));
            assert_eq!(says_only_cut_off(&words), !certain, "{words}");
            assert_eq!(
                words.contains(
                    "one run was stopped, and what it had printed differs, at line 2, after \
                     \"a\": a run that ended printed \"b\", that run \"x\" (timed out after 5s"
                ),
                certain,
                "{words}"
            );
            // The Rust the same: it is what the check shows, and a run of the
            // C that is cut off later takes no blame off it.
            let (c, rust) = (c(), [hung(""), hung(lines), c()]);
            let passed = [false, false, true];
            assert_eq!(failed_for_certain(Some(&c), &rust, &passed), certain);
            assert_eq!(
                together(Some(&c), &rust, &passed),
                Together::Varies {
                    failed: 2,
                    example: usize::from(certain)
                }
            );
        }
    }

    /// Without threads, a busy moment that cuts one of the two runs of the
    /// Rust off reads the same whichever of them it hits.
    #[test]
    fn a_cut_off_first_run_reads_as_a_cut_off_second_one() {
        let said = |cut: usize| {
            let made = AtomicUsize::new(0);
            let runs = Repeats::new(false)
                .runs(RUST_RUNS_ALONE, &|| {
                    Ok(match made.fetch_add(1, Ordering::SeqCst) {
                        n if n == cut => stopped(),
                        _ => printed("x\n"),
                    })
                })
                .unwrap();
            let passed: Vec<bool> = runs.iter().map(Result::is_ok).collect();
            match together(None, &runs, &passed) {
                Together::Varies { failed, .. } => (runs.len(), failed),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(said(0), (2, 1));
        assert_eq!(said(0), said(1));
    }

    /// Runs cut off are told apart only when nothing else is wrong: the
    /// others ended well and agree. A program that printed too much was not
    /// cut off by the computer.
    #[test]
    fn only_runs_cut_off_are_told_apart() {
        use harness_core::verdict::says_only_cut_off;
        let seen = |runs: &[Run]| {
            let seen = did_not_end("determinism", runs).map(|d| (d.not_ended, d.not_started, d.of));
            // The words of a result that varies tell them apart too: a record
            // an earlier harness made holds nothing else.
            if let Some(words) = test_varies(runs, false) {
                assert_eq!(says_only_cut_off(&words), seen.is_some(), "{words}");
            }
            seen
        };
        let unstarted = || Err(RunFailure::NotStarted("cannot spawn: busy".into()));
        let too_much = || {
            Err(RunFailure::Failed(
                "`drv` produced more than 9 bytes of output".into(),
            ))
        };
        let crashed = || {
            Err(RunFailure::Exited {
                words: "`drv` failed (signal: 9)".into(),
                code: None,
                stdout_len: 0,
                stderr: Vec::new(),
            })
        };
        let x = || printed("x\n");
        assert_eq!(seen(&[stopped()]), Some((1, 0, 1)));
        assert_eq!(seen(&[x(), stopped()]), Some((1, 0, 2)));
        assert_eq!(seen(&[stopped(), x()]), Some((1, 0, 2)));
        assert_eq!(seen(&[x(), x(), stopped()]), Some((1, 0, 3)));
        assert_eq!(seen(&[x(), x(), unstarted()]), Some((0, 1, 3)));
        assert_eq!(seen(&[unstarted(), x()]), Some((0, 1, 2)));
        assert_eq!(seen(&[x(), printed("y\n")]), None);
        assert_eq!(seen(&[x(), printed("y\n"), stopped()]), None);
        for wrong in [crashed(), too_much()] {
            assert_eq!(seen(&[x(), clone_of(&wrong)]), None);
            assert_eq!(seen(&[stopped(), wrong]), None);
        }
    }

    /// A Rust that did something else on some runs keeps the blame when all
    /// that is seen of the C, asked again, is a run that was cut off: the C
    /// gave one result on every run that ended.
    #[test]
    fn a_cut_off_run_of_the_c_does_not_clear_a_rust_that_varies() {
        let x = || printed("x\n");
        let c = [x(), x(), stopped()];
        let blamed = |rust: &[Run], passed: &[bool]| {
            on_the_c(&c, false, failed_for_certain(None, rust, passed)).is_none()
        };
        assert!(blamed(&[x(), printed("y\n")], &[true, false]));
        let crashed = Err(RunFailure::Exited {
            words: "`drv` failed (signal: 9)".into(),
            code: None,
            stdout_len: 0,
            stderr: Vec::new(),
        });
        assert!(blamed(&[x(), crashed], &[true, false]));
        // Cut off as the C was: nothing is known of either.
        assert!(!blamed(&[x(), stopped()], &[true, false]));
        // The C itself gave two results: no Rust is to blame.
        assert!(on_the_c(&[x(), printed("y\n")], false, true).is_some());
    }

    /// A run of the C that was cut off is made once more, and no Rust is held
    /// to one that did not end: a good Rust would be blamed for it.
    #[test]
    fn no_rust_is_held_to_a_run_of_the_c_that_was_cut_off() {
        let unstarted = || Err(RunFailure::NotStarted("cannot spawn: busy".into()));
        for cut_off in [stopped, unstarted] {
            let made = AtomicUsize::new(0);
            let busy_once = || {
                Ok(match made.fetch_add(1, Ordering::SeqCst) {
                    0 => cut_off(),
                    _ => printed("x\n"),
                })
            };
            let c = to_hold_to(&busy_once).unwrap();
            assert!(c.is_ok() && c_cut_off(&c).is_none());
            assert_eq!(made.load(Ordering::SeqCst), 2);
            let c = to_hold_to(&|| Ok(cut_off())).unwrap();
            let words = c_cut_off(&c).expect("cut off both times");
            assert!(words.starts_with(C_SIDE_FAILED), "{words}");
            // A Rust that was cut off too matches it, and has not passed.
            let passed = |c: &Run| {
                let check = Check {
                    name: "d".into(),
                    passed: true,
                    detail: String::new(),
                };
                all_held(c, &[check])
            };
            assert!(passed(&printed("x\n")) && !passed(&c));
        }
        let made = AtomicUsize::new(0);
        let steady = || {
            made.fetch_add(1, Ordering::SeqCst);
            Ok(printed("x\n"))
        };
        assert!(to_hold_to(&steady).unwrap().is_ok());
        assert_eq!(made.load(Ordering::SeqCst), 1);
        // One that ended badly by itself is what it is.
        let too_much = Err(RunFailure::Failed("`drv` produced too much".into()));
        assert_eq!(c_cut_off(&too_much), None);
    }

    /// The run that is quoted says the most: one that ended, not one that was
    /// only cut off before it.
    #[test]
    fn the_run_quoted_is_one_that_was_not_cut_off() {
        let quoted = |runs: &[Run], passed: &[bool]| match together(None, runs, passed) {
            Together::Varies { example, .. } => example,
            other => panic!("{other:?}"),
        };
        let x = || printed("x\n");
        let y = || printed("y\n");
        assert_eq!(quoted(&[stopped(), y()], &[false, false]), 1);
        assert_eq!(quoted(&[x(), stopped(), y()], &[true, false, false]), 2);
        assert_eq!(quoted(&[stopped(), x()], &[false, true]), 0);
        assert_eq!(quoted(&[y(), stopped()], &[false, false]), 0);
        // What the check says of a Rust whose first run was cut off.
        let runs = [stopped(), y()];
        let held = runs
            .each_ref()
            .map(|rust| crate::driver_check("d", &x(), rust));
        let example = quoted(&runs, &[false, false]);
        let words = rust_varies(false, 2, 2, 1, &held[example].detail);
        assert!(
            words.contains("\"x\"") && words.contains("\"y\"") && !words.contains("timed out"),
            "{words}"
        );
    }

    /// Runs that took too long are a note only when they all gave the same.
    #[test]
    fn slow_runs_that_differ_are_a_result_at_once() {
        let limit = Duration::from_secs(60);
        let x = || printed("x\n");
        let seen = |runs: &[Run]| took_too_long("determinism", runs, 1, limit);
        assert_eq!(
            seen(&[x(), x(), x()]).map(|n| n.words()).as_deref(),
            Some("1 of 3 runs did not end within 60 seconds")
        );
        assert_eq!(seen(&[x(), printed("y\n"), x()]), None);
    }

    /// Out of time, each kind of run is still made [`FEWEST`] times.
    #[test]
    fn a_spent_budget_leaves_the_fewest_runs() {
        let repeats = Repeats::new(true);
        repeats.spent.set(BUDGET);
        let runs = repeats.runs(1, &|| Ok(printed("x\n"))).unwrap();
        assert!((FEWEST..FEWEST + AT_ONCE).contains(&runs.len()));
    }

    /// A run stopped, or never started, while others ran beside it is made
    /// again alone, and only that one counts.
    #[test]
    fn a_time_out_among_others_is_the_machines_doing() {
        cut_off_among_others(stopped);
        cut_off_among_others(|| Err(RunFailure::NotStarted("cannot spawn: busy".into())));
    }

    fn cut_off_among_others(cut_off: fn() -> Run) {
        let n = AtomicUsize::new(0);
        let runs = repeat(
            printed("x\n"),
            RUNS,
            FEWEST,
            &|| {
                Ok(
                    if n.fetch_add(1, Ordering::SeqCst) == 0 && pool::workers() > 1 {
                        cut_off()
                    } else {
                        printed("x\n")
                    },
                )
            },
            &|| false,
        )
        .unwrap();
        assert_eq!(runs.len(), RUNS);
        assert!(runs.iter().all(Result::is_ok));
    }

    #[test]
    fn a_test_program_that_varies_is_said_with_its_count_and_difference() {
        let runs = [
            printed("a\nallocs=18\n"),
            printed("a\nallocs=16\n"),
            printed("a\nallocs=16\n"),
        ];
        let words = test_varies(&runs, false).expect("it varies");
        assert_eq!(
            words,
            "the test program does not give the same result on every run with the C itself: 1 of \
             3 runs differed from the others, and nothing was changed between them, so timing \
             between threads decides part of what it gives. It must print only what is the same \
             whichever thread runs first. The first difference: at line 2, after \"a\": most \
             runs printed \"allocs=16\", one run \"allocs=18\""
        );
        assert!(says_test_varies(&words) && !says_rust_varies(&words));
        assert_eq!(test_varies(&runs[1..], false), None);
        let words = test_varies(&[printed("1"), printed("2")], true).expect("it varies");
        assert!(
            words.contains("no two of 2 runs agreed with the memory checker on"),
            "{words}"
        );
        let words = test_varies(&[printed("1"), printed("1"), stopped()], false).unwrap();
        assert!(
            words.contains("most runs exited 0, one run timed out (timed out after 5s"),
            "{words}"
        );
    }

    #[test]
    fn a_rust_that_varies_is_said_with_its_count() {
        let runs = [printed("a"), printed("b"), printed("a")];
        assert_eq!(
            together(None, &runs, &[true, false, true]),
            Together::Varies {
                failed: 1,
                example: 1
            }
        );
        assert_eq!(together(None, &runs, &[true; 3]), Together::Passed);
        assert_eq!(
            together(None, &[printed("b"), printed("b")], &[false; 2]),
            Together::FailedAlike
        );
        assert_eq!(
            together(None, &runs, &[false; 3]),
            Together::Varies {
                failed: 3,
                example: 0
            }
        );
        let words = rust_varies(true, 1, 20, 60, "outputs differ (lens 1 vs 1)");
        assert_eq!(
            words,
            "the Rust does not give the same result on every run: 1 of 20 runs did not match \
             the C, and the other 19 did; the C gave the same result on each of its 60 runs. \
             Nothing was changed between the runs, which points at timing between threads: \
             something the Rust does in another order than the C, or without a lock or a wait \
             the C has. One run that did not match: outputs differ (lens 1 vs 1)"
        );
        assert!(says_rust_varies(&words) && !says_test_varies(&words));
        // A memory fault's words stay first, for those who read them.
        let fault = format!("{} (ERROR: x)", SANITIZERS_RUST_FAULTS[1]);
        let words = rust_varies(true, 2, 20, 20, &fault);
        assert!(
            words.starts_with(
                "memory was used after it was given back (on some runs only: 2 of 20 runs"
            ) && words.ends_with("The report: ERROR: x)"),
            "{words}"
        );
        assert!(says_rust_varies(&words));
        // Without threads, nothing is said of threads or of the C's runs.
        let words = rust_varies(false, 2, 2, 1, "x");
        assert!(
            words.contains("all 2 runs differed from the C, and not all in the same way.")
                && !words.contains("thread"),
            "{words}"
        );
    }
}
