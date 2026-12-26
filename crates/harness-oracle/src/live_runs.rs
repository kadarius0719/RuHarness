//! The runs that end themselves, every process of them: a project's own tests
//! (`own_tests`) and those of [`crate::held`], a piece's test program, the
//! benchmark's scorer and its build. How many are live,
//! for which a signal to the harness waits; and the folders of those whose
//! processes are not known to have ended, which the harness leaves alone
//! (docs/SCHEMAS.md, "The confinements of what the harness runs").
//!
//! Those are the run's own folder, of the scorer's build the two that it may
//! write beside it and that stay from one build to the next, and the folder of
//! the marks by which its processes are told from others: whoever ends the run asks the system about
//! the marks to the end, and of a folder that is not there every process is
//! refused the reading, so nothing would be found any more.

use crate::exec;
use harness_core::error::Error;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a run's helper (`testrun.c`, `heldrun.c`) may take to end a run that
/// it was told to end, and to say so: then it is taken for stuck. This is the one
/// place that says it; its own bounds are in the C texts, and a test reads them
/// there (40 s and 37 s when this was written).
pub(crate) const TO_END_A_RUN: Duration = Duration::from_secs(45);

/// How long the outputs of a run may take to end once its helper said that all its
/// processes are gone: what is still in the pipe is read by then. Long: a busy
/// computer must not make an error of it. Until they end the run is live, for
/// whoever holds one open can only be of the run.
pub(crate) const OUTPUTS_END: Duration = Duration::from_secs(10);

/// How long the harness itself may then take: over a helper that is stuck (one
/// more search for the run's processes), or over what a run printed. Of a project's
/// own tests both may come, and [`OUTPUTS_END`] is counted from before the search.
const TO_TAKE_OVER: Duration = Duration::from_secs(15);

/// How long a stop signal waits for the runs that are live, at most. A run that
/// is ended in the ordinary way is waited for a moment.
const AT_A_STOP: Duration = Duration::from_secs(TO_END_A_RUN.as_secs() + TO_TAKE_OVER.as_secs());

/// How long a stop signal waits before a person is told that it does: longer than
/// the ordinary end of a run takes, shorter than one would wait and wonder.
const TOLD_AFTER: Duration = Duration::from_secs(2);

/// How many runs are live, and the word that one is no more.
struct Count {
    live: Mutex<usize>,
    fewer: Condvar,
}

static LIVE_RUNS: Count = Count::new();

impl Count {
    const fn new() -> Count {
        Count {
            live: Mutex::new(0),
            fewer: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, usize> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn one_fewer(&self) {
        *self.lock() -= 1;
        self.fewer.notify_all();
    }

    /// Wait until none is live, for `most` at most; `still` is called, once, when
    /// one is live after `told_after`. Not under the lock: a run may end meanwhile.
    fn wait(&self, told_after: Duration, most: Duration, still: impl FnOnce()) {
        let until = Instant::now() + most;
        let wait = |long: Duration| {
            let ended = self.fewer.wait_timeout_while(self.lock(), long, |n| *n > 0);
            let (live, _) = ended.unwrap_or_else(|e| e.into_inner());
            *live == 0
        };
        if !wait(told_after.min(most)) {
            still();
            wait(until.saturating_duration_since(Instant::now()));
        }
    }
}

/// The folders of runs whose processes are not known to have ended, those now
/// running and those of which it could not be said, and how many such runs have
/// each.
static NOT_ENDED: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

fn not_ended() -> MutexGuard<'static, BTreeMap<PathBuf, usize>> {
    NOT_ENDED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a run whose processes are not known to have ended has one of its
/// folders at `dir` or in it (its own, that of its marks, and of the scorer's
/// build the two that stay): the harness must leave it alone.
pub(crate) fn may_be_written_in(dir: &Path) -> bool {
    not_ended().keys().any(|run| run.starts_with(dir))
}

/// A run whose processes are not known to have ended has these folders.
fn keep(folders: &[PathBuf]) {
    let mut kept = not_ended();
    for folder in folders {
        *kept.entry(folder.clone()).or_default() += 1;
    }
}

/// One such run fewer has them: it ended, or it never began.
pub(crate) fn let_go(folders: &[PathBuf]) {
    let mut kept = not_ended();
    for folder in folders {
        if let Some(runs) = kept.get_mut(folder) {
            *runs -= 1;
            if *runs == 0 {
                kept.remove(folder);
            }
        }
    }
}

/// Wait until no run is live, at most [`AT_A_STOP`]: the signal handler's part,
/// once the harness is cancelled (which every live run sees, and none starts
/// after). The folders are removed after it, when nothing writes there any more;
/// those of a run that is live even then are not ([`may_be_written_in`]).
/// `still` is called, once, when that takes longer than [`TOLD_AFTER`]; the wait
/// goes on when it returns.
pub(crate) fn wait_for_all(still: impl FnOnce()) {
    LIVE_RUNS.wait(TOLD_AFTER, AT_A_STOP, still);
}

/// Where a cancelled run's own thread stays: the signal handler removes the
/// folders and ends the process, and this thread must not end it first, while
/// another run is waited for. Bounded, for a caller that has no such handler.
pub(crate) fn wait_for_the_harness_to_end() {
    std::thread::sleep(AT_A_STOP + Duration::from_secs(5));
}

/// A live run.
pub(crate) struct LiveRun {
    folders: Vec<PathBuf>,
    /// Nothing of the run can be alive: none was started, or all ended.
    pub ended: bool,
}

impl LiveRun {
    /// A run that has `folders`, and of which nothing was started yet.
    /// [`Error::Interrupted`] once cancelled; asked under the lock, so the
    /// signal handler either sees this run or ran before it.
    pub(crate) fn enter(folders: Vec<PathBuf>) -> Result<LiveRun, Error> {
        let mut live = LIVE_RUNS.lock();
        if exec::cancelled() {
            return Err(Error::Interrupted);
        }
        *live += 1;
        keep(&folders);
        Ok(LiveRun {
            folders,
            ended: true,
        })
    }
}

impl Drop for LiveRun {
    fn drop(&mut self) {
        // First, for whoever waits for the run removes its folders next.
        if self.ended {
            let_go(&self.folders);
        }
        LIVE_RUNS.one_fewer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bound `name` as the C text defines it, in milliseconds.
    fn bound(source: &str, name: &str) -> Duration {
        let line = format!("#define {name} ");
        let mut found = source.lines().filter_map(|l| l.strip_prefix(&line));
        let ms = found.next().expect(name).trim().parse().expect("a number");
        assert_eq!(found.next(), None, "{name}");
        Duration::from_millis(ms)
    }

    /// Every bound a helper's text has, for one that is added there must be
    /// added here.
    fn bounds(source: &str) -> Vec<&str> {
        let names = source.lines().filter_map(|l| l.strip_prefix("#define "));
        let names = names.filter_map(|l| l.split(' ').next());
        let mut names: Vec<_> = names.filter(|n| n.ends_with("_MS")).collect();
        names.sort_unstable();
        names
    }

    /// A helper that is not stuck has ended a run before it is taken for stuck,
    /// and a stop signal waits for that and for what the harness does after it.
    /// The bounds are read where they are, in the C texts.
    #[test]
    fn a_stop_waits_as_long_as_a_run_s_helper_may_take() {
        let held = crate::held::HELDRUN_C;
        // The group, the witness (room for it, its start, its end), the search.
        let once = [
            "GROUP_MS",
            "ROOM_MS",
            "SWEEP_MS",
            "WITNESS_ENDS_MS",
            "WITNESS_MS",
        ];
        assert_eq!(bounds(held), once);
        let held: Duration = once.iter().map(|name| bound(held, name)).sum();
        let own = crate::own_tests::TESTRUN_C;
        assert_eq!(bounds(own), ["CANARY_MS", "SWEEP_MS"]);
        let search = bound(own, "SWEEP_MS");
        // Told to stop while it proves its answers: a process of its own is
        // found, searched for and waited for; then the run it begins is ended at
        // once, and searched for.
        let own = bound(own, "CANARY_MS") + search * 3;
        for (name, sum) in [("heldrun", held), ("testrun", own)] {
            let room = Duration::from_secs(5);
            assert!(sum + room <= TO_END_A_RUN, "{name}: {sum:?}");
        }
        // One search after a helper that is stuck, and what a run printed.
        assert!(search < TO_TAKE_OVER && OUTPUTS_END < TO_TAKE_OVER);
    }

    /// Whoever waits for a live run is told of it once, after the delay and not
    /// before, and waits on; for a run that ends before, nothing is told.
    #[test]
    fn a_wait_is_told_once_and_only_when_it_is_long() {
        const LONG: Duration = Duration::from_secs(600);
        let delay = Duration::from_millis(100);
        let runs = Count::new();
        let told = std::cell::Cell::new(0);
        let tell = || told.set(told.get() + 1);
        // None is live.
        runs.wait(Duration::ZERO, LONG, tell);
        assert_eq!(told.get(), 0);
        // One that ends before the delay is over: it is waited for, no longer.
        *runs.lock() = 1;
        std::thread::scope(|all| {
            all.spawn(|| runs.one_fewer());
            runs.wait(LONG, LONG, tell);
        });
        assert_eq!((*runs.lock(), told.get()), (0, 0));
        // Two that end only after it was told: one end is not enough.
        *runs.lock() = 2;
        let began = Instant::now();
        std::thread::scope(|all| {
            runs.wait(delay, LONG, || {
                tell();
                assert!(began.elapsed() >= delay, "{:?}", began.elapsed());
                all.spawn(|| (runs.one_fewer(), runs.one_fewer()));
            });
        });
        assert_eq!((*runs.lock(), told.get()), (0, 1));
        // One that does not end: told once, and the wait has its bound.
        *runs.lock() = 1;
        runs.wait(Duration::ZERO, delay, tell);
        assert_eq!((*runs.lock(), told.get()), (1, 2));
        assert!(TOLD_AFTER < AT_A_STOP);
    }

    /// The folders of a run stay until every run that has them has ended.
    #[test]
    fn a_folder_is_let_go_when_no_run_has_it() {
        let folder = PathBuf::from("/t/live-runs/run");
        let above = Path::new("/t/live-runs");
        keep(std::slice::from_ref(&folder));
        keep(std::slice::from_ref(&folder));
        let_go(std::slice::from_ref(&folder));
        assert!(may_be_written_in(&folder) && may_be_written_in(above));
        assert!(!may_be_written_in(&folder.join("in it")));
        let_go(std::slice::from_ref(&folder));
        assert!(!may_be_written_in(above));
        let_go(&[folder]);
    }
}
