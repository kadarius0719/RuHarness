//! The judge's one worker pool: jobs `0..jobs` handed out in their order to
//! a few threads, each result given back on the calling thread. Every user
//! keeps its own meaning for a failure on top of it ([`run`] only knows
//! "stop handing out"): the kept C program's compiles and the accepted
//! pieces' builds ([`in_order`]), the trial changes of a test program's
//! check (`validate`), the runs of the real-inputs check (`inputs_check`).

use harness_core::error::Error;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Half the cores this computer has, at least one: how many jobs the
/// judge's pools run at once unless a run sets its own number.
pub(crate) fn workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1))
}

thread_local! {
    static BUILD_JOBS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// How many builds a build on this thread runs at once: the accepted
/// pieces' crates of one check ([`crate::deps::inputs_with`]) and the C
/// files of one program ([`crate::perf::build::build_program`], the
/// trial changes' callee objects). Half the cores; one inside a job of a
/// pool of several workers ([`run`]), so that pools never nest and the
/// judge never runs more than its pool's workers at once; what
/// [`with_build_jobs`] sets.
pub(crate) fn build_workers() -> usize {
    BUILD_JOBS
        .with(std::cell::Cell::get)
        .unwrap_or_else(workers)
}

/// Run `f` with every build on this thread ([`build_workers`]) running
/// `jobs` at a time (1: one after another, in their order, as they always
/// were), in place of half the cores — for tests. A test seam.
#[doc(hidden)]
pub fn with_build_jobs<R>(jobs: usize, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<usize>);
    impl Drop for Restore {
        fn drop(&mut self) {
            BUILD_JOBS.with(|j| j.set(self.0));
        }
    }
    let _restore = Restore(BUILD_JOBS.with(|j| j.replace(Some(jobs.max(1)))));
    f()
}

/// When a result that stops the hand-out stops it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopAt {
    /// At once, by the worker that got it (the next job it would fetch
    /// is never handed out).
    Worker,
    /// When this thread takes it: the workers may have fetched a few more
    /// jobs meanwhile, and those end too.
    Taken,
}

/// Run `one(0..jobs)` on `workers` threads (at least one, at most `jobs`),
/// the jobs handed out in their order; `take` sees each result on this
/// thread with its job number, in the order they finish. A result for
/// which `stops` is true stops the hand-out (`at` says when): every job
/// already handed out still ends and is given to `take`, no other starts.
/// One worker (or one job) runs the jobs on this thread, one after
/// another, and stops right after the first result `stops` marks. On
/// several workers, a build inside a job runs one at a time
/// ([`build_workers`]).
pub(crate) fn run<T: Send>(
    jobs: usize,
    workers: usize,
    one: &(dyn Fn(usize) -> T + Sync),
    stops: &(dyn Fn(&T) -> bool + Sync),
    at: StopAt,
    mut take: impl FnMut(usize, T),
) {
    if workers <= 1 || jobs <= 1 {
        for i in 0..jobs {
            let result = one(i);
            let stop = stops(&result);
            take(i, result);
            if stop {
                return;
            }
        }
        return;
    }
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::channel::<(usize, T)>();
    std::thread::scope(|scope| {
        for _ in 0..workers.min(jobs) {
            let tx = tx.clone();
            let (next, stop) = (&next, &stop);
            scope.spawn(move || {
                BUILD_JOBS.with(|j| j.set(Some(1)));
                loop {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= jobs {
                        break;
                    }
                    let result = one(i);
                    if at == StopAt::Worker && stops(&result) {
                        stop.store(true, Ordering::SeqCst);
                    }
                    if tx.send((i, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (i, result) in rx {
            if at == StopAt::Taken && stops(&result) {
                stop.store(true, Ordering::SeqCst);
            }
            take(i, result);
        }
    });
}

/// Run `one(0..jobs)` on `workers` threads ([`run`]) and give the results
/// in job order. A job that fails (`Ok(Err(words))` or `Err`) stops the
/// hand-out; every job handed out before it still ends. What a failure
/// gives is the first failed job's in job order — as one job after another
/// would give it — an interrupt before anything else. One worker runs the
/// jobs on this thread, one after another.
pub(crate) fn in_order<T: Send>(
    jobs: usize,
    workers: usize,
    one: &(dyn Fn(usize) -> Result<Result<T, String>, Error> + Sync),
) -> Result<Result<Vec<T>, String>, Error> {
    let mut results: Vec<Option<Result<Result<T, String>, Error>>> =
        (0..jobs).map(|_| None).collect();
    run(
        jobs,
        workers,
        one,
        &|result| !matches!(result, Ok(Ok(_))),
        StopAt::Worker,
        |i, result| results[i] = Some(result),
    );
    let mut done = Vec::with_capacity(jobs);
    let mut first_failure: Option<Result<Result<Vec<T>, String>, Error>> = None;
    for result in results {
        match result {
            Some(Ok(Ok(value))) if first_failure.is_none() => done.push(value),
            Some(Ok(Ok(_))) | None => {}
            Some(Err(Error::Interrupted)) => return Err(Error::Interrupted),
            Some(Err(e)) => {
                if first_failure.is_none() {
                    first_failure = Some(Err(e));
                }
            }
            Some(Ok(Err(words))) => {
                if first_failure.is_none() {
                    first_failure = Some(Ok(Err(words)));
                }
            }
        }
    }
    match first_failure {
        Some(failure) => failure,
        None => Ok(Ok(done)),
    }
}
