//! Child-process discipline for the oracle (docs/SCHEMAS.md "Trust
//! boundaries"). Every child — allowlisted tools and the binaries the oracle
//! just built — is spawned through this module, which guarantees:
//!
//! - an explicit argv (never a shell), working directory pinned by the caller;
//! - a **scrubbed environment**: `env_clear()` plus a fixed list of variables
//!   copied from the parent when set ([`TOOL_ENV`] for tools, [`BUILT_ENV`] —
//!   `PATH` only — for built binaries);
//! - a **wall-clock timeout**: `spawn` + `try_wait` polling + `kill`;
//! - **deadlock-free output capture**: stdout and stderr are drained on
//!   dedicated threads while the parent polls, so a child that prints more
//!   than a pipe buffer can never block against a parent that is waiting;
//! - a **bounded capture**: output past a cap kills the child (a candidate
//!   that prints forever must not exhaust the harness's memory);
//! - an **empty stdin**, unless a scenario gives its input there
//!   ([`ChildStdin`]): then a file, or a pipe fed on a thread of its own that
//!   never outlives the run ([`Feeder`]);
//! - optional wrapping in the sandbox ([`crate::sandbox`]); and a program that
//!   may make a second process there is run by a launcher that ends every
//!   process of the run with it ([`Runner::test_program`]).

use crate::cache_folder;
use crate::held::{self, Fence, Held};
use crate::sandbox;
use harness_core::error::Error;
use harness_core::signal_target::kill_args;
use harness_core::verdict::{SPAWNING, WAITING_FOR};
use std::io::{PipeReader, PipeWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Variables copied from the parent (when set) into tool children. `PATH`
/// is filtered ([`child_path`]); `RUSTUP_TOOLCHAIN` is never copied as it
/// is but pinned ([`pinned_toolchain`]).
pub(crate) const TOOL_ENV: &[&str] = &["PATH", "HOME", "TMPDIR", "CARGO_HOME", "RUSTUP_HOME"];

/// Variables every tool child gets with a fixed value: `SOURCE_DATE_EPOCH`
/// pins `__DATE__`, `__TIME__` and `__TIMESTAMP__`, so two builds of the same
/// C print the same whenever they ran (review M5: the all-C and the mixed
/// whole programs, and the map's plain and probed copies, are separate
/// compiles); `RUSTUP_AUTO_INSTALL=0` makes rustup refuse a toolchain that
/// is not installed instead of downloading it (the sandbox never needs the
/// network, and the harness never installs anything).
pub(crate) const TOOL_FIXED_ENV: &[(&str, &str)] =
    &[("SOURCE_DATE_EPOCH", "0"), ("RUSTUP_AUTO_INSTALL", "0")];

/// Variables copied from the parent (when set) into built binaries (`PATH`
/// filtered by [`child_path`]).
pub(crate) const BUILT_ENV: &[&str] = &["PATH"];

/// The toolchain every tool child is pinned to through `RUSTUP_TOOLCHAIN`
/// (docs/PROJECT-MAP-DESIGN.md §3.7): the value rustup gave the harness when
/// there is one, else `stable` (RuHarness's own `rust-toolchain.toml`'s
/// channel). Set in the child's environment, it outranks every
/// `rust-toolchain.toml`, so a project's own (which could name a `path` to
/// its own `cargo`) is never read.
pub(crate) fn pinned_toolchain() -> std::ffi::OsString {
    std::env::var_os("RUSTUP_TOOLCHAIN")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "stable".into())
}

/// [`TOOL_FIXED_ENV`] and `RUSTUP_TOOLCHAIN=pinned`, then `extra` (which may
/// override them).
fn tool_env<'a>(
    pinned: &'a std::ffi::OsStr,
    extra: &[(&'a str, &'a std::ffi::OsStr)],
) -> Vec<(&'a str, &'a std::ffi::OsStr)> {
    TOOL_FIXED_ENV
        .iter()
        .map(|(k, v)| (*k, std::ffi::OsStr::new(*v)))
        .chain(std::iter::once(("RUSTUP_TOOLCHAIN", pinned)))
        .chain(extra.iter().copied())
        .collect()
}

/// The `PATH` a child gets: the parent's `raw` with only absolute entries
/// outside the project `root` (lexically and once resolved) kept — a
/// relative or empty entry would find the project's own `cc` from a working
/// folder, an entry under the root would find it anywhere. `None` when the
/// parent has no `PATH`; `/usr/bin:/bin` when no entry is left (an empty
/// `PATH` means the working folder to some `execvp`s).
pub(crate) fn child_path(
    raw: Option<std::ffi::OsString>,
    root: &Path,
) -> Option<std::ffi::OsString> {
    let raw = raw?;
    let kept: Vec<PathBuf> = std::env::split_paths(&raw)
        .filter(|p| {
            p.is_absolute()
                && !p.starts_with(root)
                && !p.canonicalize().is_ok_and(|c| c.starts_with(root))
        })
        .collect();
    if kept.is_empty() {
        return Some("/usr/bin:/bin".into());
    }
    // split_paths never yields an entry holding the separator.
    std::env::join_paths(kept).ok()
}

/// The harness's work folder (docs/PROJECT-MAP-DESIGN.md §3.7), made now:
/// [`sandbox::work_root`] of `$HOME`. Every cargo, rustc and compiler child
/// starts there.
pub(crate) fn work_dir() -> Result<PathBuf, Error> {
    let home_raw = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            Error::Invariant("HOME is not set, so the harness has no work folder".into())
        })?;
    let home = home_raw
        .canonicalize()
        .map_err(|e| Error::io(&home_raw, e))?;
    let tmpdir = std::env::var_os("TMPDIR")
        .filter(|v| !v.is_empty())
        .and_then(|v| PathBuf::from(v).canonicalize().ok());
    work_dir_at(&sandbox::work_root(&home), &home, tmpdir.as_deref())
}

/// Make the work folder `dir` (absolute, built from canonical parts) and
/// return it, refusing it when it, or a folder made for it, is a link, and
/// when it lies in a temporary folder (`/tmp`, `/private/var/folders`, or
/// `tmpdir` unless that holds `home`): anyone may make a folder there first.
pub(crate) fn work_dir_at(
    dir: &Path,
    home: &Path,
    tmpdir: Option<&Path>,
) -> Result<PathBuf, Error> {
    let temporary = [
        "/tmp",
        "/private/tmp",
        "/var/folders",
        "/private/var/folders",
    ]
    .iter()
    .map(Path::new)
    .any(|t| dir.starts_with(t))
        || tmpdir.is_some_and(|t| dir.starts_with(t) && !home.starts_with(t));
    if temporary {
        return Err(Error::Invariant(format!(
            "the harness's work folder {} lies in a temporary folder, where anyone may make it \
             first; set HOME to your own home folder",
            dir.display()
        )));
    }
    make_work_dir(dir, home)
}

/// Make `dir` (absolute, from canonical parts) and return it, refusing it
/// when it, or a folder above it that was made for it, is a link. The
/// harness's cache folder, in which it lies, is made where every other user of
/// it has it made ([`cache_folder::make`]), for `home`'s owner.
fn make_work_dir(dir: &Path, home: &Path) -> Result<PathBuf, Error> {
    use std::os::unix::fs::MetadataExt;
    let owner = std::fs::metadata(home)
        .map_err(|e| Error::io(home, e))?
        .uid();
    if let Some(cache) = dir.parent() {
        // A cache folder that is refused is refused to what keeps programs
        // there, when it is asked for; the work folder has the rules below.
        let _ = cache_folder::make(cache, owner);
    }
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let meta = std::fs::symlink_metadata(dir).map_err(|e| Error::io(dir, e))?;
    let canonical = dir.canonicalize().map_err(|e| Error::io(dir, e))?;
    if meta.file_type().is_symlink() || !meta.is_dir() || canonical != dir {
        return Err(Error::Invariant(format!(
            "the harness's work folder {} is a link or passes through one; remove it and the \
             harness makes a real folder there again",
            dir.display()
        )));
    }
    Ok(canonical)
}

/// The one sentence a tool run gives when rustup has no such toolchain
/// (`RUSTUP_AUTO_INSTALL=0` makes it say so instead of downloading one).
pub fn missing_toolchain_sentence(toolchain: &str) -> String {
    format!(
        "the Rust toolchain `{toolchain}` the harness pins its builds to is not installed, and \
         the harness never installs one: install it yourself with `rustup toolchain install \
         {toolchain}`, or run the harness under a toolchain you have"
    )
}

/// The toolchain rustup's `stderr` says is not installed, if it says so.
pub(crate) fn missing_toolchain(stderr: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stderr);
    text.lines().find_map(|line| {
        let rest = line.split("toolchain '").nth(1)?;
        let (name, tail) = rest.split_once('\'')?;
        tail.trim_start()
            .starts_with("is not installed")
            .then(|| name.to_string())
    })
}

/// Default `[oracle] timeout_secs`.
pub(crate) const DEFAULT_TIMEOUT_SECS: u64 = harness_core::config::DEFAULT_RUN_LIMIT_SECS;

/// Default cap on captured bytes per stream (the M0 driver prints ~180KB).
pub(crate) const DEFAULT_MAX_OUTPUT: usize = 64 * 1024 * 1024;

/// How much of a failed child's stderr is quoted in errors and check details.
pub(crate) const STDERR_EXCERPT: usize = 8 * 1024;

/// `try_wait` polling interval of a scenario run, and of a built program where
/// there is no sandbox (in one, [`crate::held`] waits for it). A fixed interval
/// narrows, but does not remove, the chance in whether a forked child that
/// outlives its leader by a few ms is kept: the group is killed at the first
/// poll after the leader exits, and where that exit falls against the 50 ms
/// grid varies run to run (review). Only an unsandboxed run waited for here can
/// fork: macOS's scenario profile denies it.
const POLL: Duration = Duration::from_millis(50);

/// How a run waits for its child: a tool run (the compiler, whose listings
/// end in milliseconds) polls from 1 ms doubling to 8 ms; a built program or
/// a scenario polls every [`POLL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    /// 1 ms, doubling to at most 8 ms.
    Tool,
    /// Every [`POLL`].
    Built,
}

impl Wait {
    fn first(self) -> Duration {
        match self {
            Wait::Tool => Duration::from_millis(1),
            Wait::Built => POLL,
        }
    }

    fn cap(self) -> Duration {
        match self {
            Wait::Tool => Duration::from_millis(8),
            Wait::Built => POLL,
        }
    }
}

/// How long to wait for the reader threads after the child is gone. They
/// normally finish at once (EOF when the child exits); the bound only
/// matters when an orphaned grandchild still holds the pipe open.
pub(crate) const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// Set once the harness is being cancelled (docs/CLI-HARDENING.md §3).
/// Observed at the spawn choke point: no child is spawned after it, and a
/// child that ends after it is reported as [`Error::Interrupted`], never as
/// a [`ChildEnd`] — a SIGKILL the harness sent itself is not evidence.
static CANCELLED: AtomicBool = AtomicBool::new(false);

/// The process groups of every live child (each child leads its own group,
/// so its pid is its pgid), each with its kill order: a perf program's group
/// ([`PROGRAM_FIRST`]) before any other (its launcher's among them;
/// docs/PERF-DESIGN.md build note 7). Spawning happens under this lock, so
/// [`kill_live_process_groups`] — which keeps the lock until the process is
/// gone — can never miss a child that is about to be spawned.
static LIVE: Mutex<std::collections::BTreeSet<(u8, u32)>> =
    Mutex::new(std::collections::BTreeSet::new());

/// The kill order of a perf program's group: before every other.
pub(crate) const PROGRAM_FIRST: u8 = 0;
/// The kill order of every other child's group.
pub(crate) const OTHER: u8 = 1;

/// Cancel the harness's children: mark the harness cancelled, then SIGKILL
/// every live process group, returning how many were signalled. The
/// registry lock is deliberately NOT released (the caller terminates the
/// process next), so a spawner arriving later blocks and dies with the
/// process instead of starting a child that would outlive it.
///
/// A run that ends itself is waited for first, a minute at most. `still_ending`
/// is called, once, when one is live after two seconds: the caller may tell a
/// person that it goes on (nothing is printed here). It must not block.
pub fn kill_live_process_groups(still_ending: impl FnOnce()) -> usize {
    CANCELLED.store(true, Ordering::SeqCst);
    // A run of a project's own tests, and one of a test program, ends itself,
    // every process it started with it, now that the harness is cancelled: its
    // helper is no group to kill here, or what left its group would be left
    // behind.
    let held = crate::held::live();
    crate::live_runs::wait_for_all(still_ending);
    let live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(unix)]
    for (_, pgid) in live.iter() {
        kill_process_group(*pgid);
    }
    let n = live.len() + held;
    std::mem::forget(live);
    n
}

/// Whether [`kill_live_process_groups`] has run in this process.
pub fn cancelled() -> bool {
    CANCELLED.load(Ordering::SeqCst)
}

/// A live child's registry entry, removed on drop. Never dropped while
/// the caller holds a [`LiveLock`] (the drop takes the lock).
pub(crate) struct Registered((u8, u32));

impl Drop for Registered {
    fn drop(&mut self) {
        // After a cancellation the registry stays locked for good (see
        // `kill_live_process_groups`) and the process is on its way out:
        // nothing to unregister.
        if cancelled() {
            return;
        }
        LIVE.lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}

/// The registry, locked: spawn under it and register the child's group, so
/// a cancellation either happened before (nothing is spawned) or finds the
/// group registered.
pub(crate) struct LiveLock(std::sync::MutexGuard<'static, std::collections::BTreeSet<(u8, u32)>>);

/// The registry's lock, also once cancelled: for what ends a run's processes, and
/// is waited for by the cancellation itself before it takes this lock for good.
pub(crate) fn live_lock_to_end_a_run() -> LiveLock {
    LiveLock(LIVE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Take the registry's lock; [`Error::Interrupted`] once cancelled.
pub(crate) fn live_lock() -> Result<LiveLock, Error> {
    let guard = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    if cancelled() {
        return Err(Error::Interrupted);
    }
    Ok(LiveLock(guard))
}

impl LiveLock {
    /// Register `pgid` with its kill `order` ([`PROGRAM_FIRST`] or
    /// [`OTHER`]).
    pub(crate) fn register(&mut self, pgid: u32, order: u8) -> Registered {
        self.0.insert((order, pgid));
        Registered((order, pgid))
    }
}

/// How a child ended.
#[derive(Debug)]
pub(crate) enum ChildEnd {
    /// Exited (or was killed by a signal) on its own.
    Exited(ExitStatus),
    /// Killed by the harness at the wall-clock deadline.
    TimedOut,
    /// Killed by the harness because a stream exceeded the capture cap.
    OutputOverflow,
}

/// A tool's stdout and stderr.
pub(crate) type Streams = (Vec<u8>, Vec<u8>);

/// What a child reads on its stdin.
#[derive(Debug, Default)]
pub(crate) enum ChildStdin {
    /// Nothing: it is at its end from the start.
    #[default]
    Nothing,
    /// This file, from its start and as the harness opened it.
    File(std::fs::File),
    /// These bytes, through a pipe that is closed after the last of them.
    Pipe(Vec<u8>),
}

/// The ends of a child that a scenario may choose; by default, as every other
/// child, it reads nothing and prints to a pipe.
#[derive(Debug, Default)]
pub(crate) struct Ends {
    /// What it reads.
    pub stdin: ChildStdin,
    /// Its stdout, when that is a file of the caller's (who reads it back:
    /// the returned stdout is then empty).
    pub stdout_file: Option<std::fs::File>,
}

/// Feeds a child's stdin through a pipe, on a thread of its own: the harness
/// goes on reading what the child prints and watching the clock, whatever the
/// child reads and when.
///
/// The thread writes the bytes and closes the pipe. A child that stops
/// reading leaves it waiting on a full pipe, so the harness keeps a reading
/// end too, unused while the child runs: dropping the feeder, once the child
/// is gone, reads what is left there and then waits for the thread, which has
/// nothing more to wait for. That holds whatever else still has the pipe open
/// (a process the child started and that outlived it).
struct Feeder {
    /// The harness's own reading end.
    rest: PipeReader,
    /// The thread that writes.
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Feeder {
    /// Write `bytes` to `to`, and close it, on a new thread; `rest` reads the
    /// same pipe.
    fn start(rest: PipeReader, mut to: PipeWriter, bytes: Vec<u8>) -> Feeder {
        let thread = std::thread::spawn(move || {
            // This ends because the pipe is read to its end, by the program
            // or by `Drop`: the harness's own reading end is open until then,
            // whatever the program does with its. Only when `Drop` could not
            // read that end, and gave it up, can the write fail; the program
            // is gone by then, and its result does not hang on it.
            let _ = to.write_all(&bytes);
        });
        Feeder {
            rest,
            thread: Some(thread),
        }
    }
}

impl Drop for Feeder {
    fn drop(&mut self) {
        let mut chunk = [0u8; 64 * 1024];
        loop {
            match self.rest.read(&mut chunk) {
                // The thread closed its end: it wrote everything.
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                // A child may make its stdin non-blocking, and this end is
                // the same open pipe: empty for now, and the thread is about
                // to write or to close.
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                // It cannot be read: the thread is not waited for.
                Err(_) => return,
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A finished child: how it ended plus everything captured.
#[derive(Debug)]
pub(crate) struct ChildOutput {
    /// How the child ended.
    pub end: ChildEnd,
    /// Captured stdout (complete unless the child was killed).
    pub stdout: Vec<u8>,
    /// Captured stderr (complete unless the child was killed).
    pub stderr: Vec<u8>,
}

/// What a built binary that exited cleanly printed. Both streams are the
/// observable behavior of a run: the differential oracle and driver
/// validation compare them together (M4 found a unit reporting on stderr
/// verified while wrong when only stdout was compared).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RunOutput {
    /// Captured stdout.
    pub stdout: Vec<u8>,
    /// Captured stderr.
    pub stderr: Vec<u8>,
}

/// Why a built binary's run is not usable as evidence of success. Always
/// mapped to a failed [`harness_core::verdict::Check`], never a harness error.
#[derive(Debug, Clone)]
pub(crate) enum RunFailure {
    /// The wall-clock timeout expired and the binary was killed. What had
    /// arrived on its stdout by then is said after the normative
    /// `timed out after Ns` (a repair needs to know how far the program got).
    TimedOut {
        /// The configured timeout.
        secs: u64,
        /// How many bytes of stdout had arrived when it was stopped.
        stdout_len: usize,
        /// The last line(s) of them, ready to show ([`output_ending`]):
        /// empty when nothing but blank lines had arrived.
        ending: String,
        /// Its stdout arrived line by line: a unit's test program, which
        /// the harness builds with [`crate::stdout_by_line`] (set by
        /// [`crate::confine::Confinement::run_driver_with`]), so every
        /// complete line it printed had arrived. `false` for the project's
        /// own program, which may hold some of its output back.
        by_line: bool,
        /// The complete lines of its stdout that had arrived, as a clean
        /// run's output reads them: what it printed for certain
        /// ([`crate::repeat::printed_otherwise`]).
        printed: Vec<u8>,
    },
    /// It could not be started: the computer's doing, as a time-out may be.
    NotStarted(String),
    /// It printed more than the cap, or its path cannot be passed on.
    Failed(String),
    /// It ran to its end and ended badly: a non-zero exit or a signal.
    /// Shown as `words`, as a [`RunFailure::Failed`] of the same run was
    /// before (every check's detail keeps its bytes); the rest is kept for
    /// a caller that says how the run ended (`project accept`'s trial).
    Exited {
        /// The words a check shows: the command, its status and the start
        /// of its stderr.
        words: String,
        /// Its exit code; `None` when a signal ended it.
        code: Option<i32>,
        /// How many bytes it printed on stdout.
        stdout_len: usize,
        /// What it printed on stderr.
        stderr: Vec<u8>,
    },
}

impl RunFailure {
    /// This failure of a run of a unit's test program, built with
    /// [`crate::stdout_by_line`]: a time-out's words say that every complete
    /// line it printed had arrived.
    pub(crate) fn of_test_program(self) -> RunFailure {
        match self {
            RunFailure::TimedOut {
                secs,
                stdout_len,
                ending,
                printed,
                ..
            } => RunFailure::TimedOut {
                secs,
                stdout_len,
                ending,
                by_line: true,
                printed,
            },
            other => other,
        }
    }
}

impl std::fmt::Display for RunFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunFailure::TimedOut {
                secs,
                stdout_len,
                ending,
                by_line,
                ..
            } => {
                use harness_core::verdict::{
                    TIMED_OUT_NONE, TIMED_OUT_NONE_ENDS, TIMED_OUT_SOME_ENDS,
                };
                // Always these words first: other code reads them
                // (`doctor::timed_out_secs`, the repair's failure class);
                // every branch below goes on with `; `.
                write!(f, "timed out after {secs}s")?;
                // A C program writing to a pipe holds its output back in a
                // buffer: what arrived is a floor, never the exact spot —
                // unless it is a test program, whose output the harness
                // makes arrive line by line.
                let which = usize::from(*by_line);
                match (*stdout_len, ending.is_empty()) {
                    (0, _) => write!(f, "{TIMED_OUT_NONE}{}", TIMED_OUT_NONE_ENDS[which]),
                    (n, true) => write!(
                        f,
                        "; {n} {} of its output had arrived by then, only blank lines{}",
                        bytes_word(n),
                        TIMED_OUT_SOME_ENDS[which]
                    ),
                    (n, false) => write!(
                        f,
                        "; {n} {} of its output had arrived by then, ending: {ending}{}",
                        bytes_word(n),
                        TIMED_OUT_SOME_ENDS[which]
                    ),
                }
            }
            RunFailure::NotStarted(msg) | RunFailure::Failed(msg) => f.write_str(msg),
            RunFailure::Exited { words, .. } => f.write_str(words),
        }
    }
}

/// Spawns every oracle child with the guarantees in the module docs.
#[derive(Debug, Clone)]
pub(crate) struct Runner {
    /// Working directory of every built program (the target root, or the
    /// folder its run asks for).
    pub cwd: PathBuf,
    /// Working directory of every tool child (`cc`, `cargo`, `rustc`,
    /// `nm`): the harness's work folder ([`work_dir`]), never the project,
    /// so cargo never reads a project's `.cargo/config.toml`. Tools are
    /// given absolute paths only.
    pub work: PathBuf,
    /// The project root: no `PATH` entry under it reaches a child
    /// ([`child_path`]).
    pub root: PathBuf,
    /// The core-owned `[oracle] allowlist` of tool names.
    pub allowlist: Vec<String>,
    /// Wall-clock limit per child.
    pub timeout: Duration,
    /// Capture cap per stream, in bytes.
    pub max_output: usize,
    /// Sandbox profile for tool invocations (`None` = unsandboxed).
    pub tool_profile: Option<String>,
    /// `TMPDIR` for tool children, over the person's (the features map's:
    /// inside its random folder, so a compiler driver's temporaries go with
    /// it on every way out; fix pass 2's check).
    pub tool_tmpdir: Option<PathBuf>,
}

impl Runner {
    /// A runner for the project at `root` (canonical): built programs start
    /// in `root`, tools in the work folder (made now), `PATH` filtered
    /// against `root`, the default output cap, no `TMPDIR` of its own.
    pub(crate) fn new(
        root: &Path,
        allowlist: Vec<String>,
        timeout: Duration,
        tool_profile: Option<String>,
    ) -> Result<Runner, Error> {
        Ok(Runner {
            cwd: root.to_path_buf(),
            work: work_dir()?,
            root: root.to_path_buf(),
            allowlist,
            timeout,
            max_output: DEFAULT_MAX_OUTPUT,
            tool_profile,
            tool_tmpdir: None,
        })
    }

    /// A runner outside any target — the benchmark scorer's builds, the
    /// project map's compiles: one allowlist and one timeout, `read_root`
    /// the sandbox's read root (and the root `PATH` is filtered against),
    /// each call's profile given ([`Runner::tool_with_env`]) or `profile`.
    pub(crate) fn targetless(
        read_root: &Path,
        allowlist: &[&str],
        timeout: Duration,
        profile: Option<String>,
    ) -> Result<Runner, Error> {
        Runner::new(
            read_root,
            allowlist.iter().map(|a| (*a).to_string()).collect(),
            timeout,
            profile,
        )
    }

    /// The project map's runner (docs/PROJECT-MAP-DESIGN.md §3.9): a
    /// [`Runner::targetless`] over `project_root` under the map profile
    /// (when this computer has a sandbox), writing only into `fresh`, which
    /// is also its tools' `TMPDIR`. Both paths canonical.
    pub(crate) fn map(
        project_root: &Path,
        fresh: &Path,
        allowlist: &[&str],
        timeout: Duration,
    ) -> Result<Runner, Error> {
        let profile = match sandbox::sandbox_mode() {
            "sandbox-exec" => Some(sandbox::render_map_profile(&sandbox::MapSpec {
                host: &sandbox::HostDirs::from_env()?,
                project_root,
                fresh,
            })?),
            _ => None,
        };
        let mut runner = Runner::targetless(project_root, allowlist, timeout, profile)?;
        runner.tool_tmpdir = Some(fresh.to_path_buf());
        Ok(runner)
    }

    /// Run an allowlisted tool under the tool sandbox profile. Returns
    /// stdout; a non-zero exit, a timeout, or an overflow is an `Err`.
    pub(crate) fn tool(&self, argv: &[String]) -> Result<Vec<u8>, Error> {
        self.tool_with_profile(argv, self.tool_profile.as_deref())
    }

    /// [`Runner::tool`] with an explicit sandbox profile (the symbol baseline
    /// build uses one whose write set is the baseline dir, not the unit's).
    pub(crate) fn tool_with_profile(
        &self,
        argv: &[String],
        profile: Option<&str>,
    ) -> Result<Vec<u8>, Error> {
        self.tool_with_env(argv, profile, &[])
    }

    /// [`Runner::tool_with_profile`] with `extra_env` set on top of
    /// [`TOOL_ENV`] (the benchmark scorer build pins an empty, harness-owned
    /// `CARGO_HOME`).
    pub(crate) fn tool_with_env(
        &self,
        argv: &[String],
        profile: Option<&str>,
        extra_env: &[(&str, &std::ffi::OsStr)],
    ) -> Result<Vec<u8>, Error> {
        self.tool_output(argv, extra_env, |env, shown| {
            self.spawn_in(
                argv,
                profile,
                TOOL_ENV,
                env,
                shown,
                &self.work,
                false,
                Ends::default(),
                Wait::Tool,
            )
        })
    }

    /// [`Runner::tool_with_env`] for a tool that runs code which is not a
    /// tool's (the build of the benchmark's scorer): in its `fence`, whose
    /// folder is its `TMPDIR`. When this returns, no process of the run is
    /// alive, or it is an error that says that some may be ([`crate::held`]).
    pub(crate) fn tool_in_fence(
        &self,
        argv: &[String],
        fence: &Fence,
        extra_env: &[(&str, &std::ffi::OsStr)],
    ) -> Result<Vec<u8>, Error> {
        let mut extra_env = extra_env.to_vec();
        extra_env.push(("TMPDIR", fence.folder().as_os_str()));
        self.tool_output(argv, &extra_env, |env, shown| {
            let cmd = groupless_command(&fence.command(argv)?, TOOL_ENV, &self.work)?;
            let cmd = self.with_env(cmd, TOOL_ENV, env);
            match held::run(fence, cmd, shown, self.timeout, self.max_output)? {
                Held::Ran(out, _) => Ok(out),
                Held::NotStarted(why) => Err(Error::Invariant(why)),
            }
        })
    }

    /// The output of the allowlisted tool `argv`, which `run` starts, given its
    /// environment beside [`TOOL_ENV`] and its command line for a person.
    fn tool_output(
        &self,
        argv: &[String],
        extra_env: &[(&str, &std::ffi::OsStr)],
        run: impl FnOnce(&[(&str, &std::ffi::OsStr)], &str) -> Result<ChildOutput, Error>,
    ) -> Result<Vec<u8>, Error> {
        let exe = argv
            .first()
            .ok_or_else(|| Error::Invariant("oracle: empty argv".into()))?;
        if !self.allowlist.iter().any(|a| a == exe) {
            return Err(Error::Invariant(format!(
                "executable `{exe}` is not on the [oracle] allowlist in harness.toml"
            )));
        }
        let shown = argv.join(" ");
        let pinned = pinned_toolchain();
        let mut env = tool_env(&pinned, extra_env);
        // It would win over a fence's own: no runner has both, and a fence's
        // profile would not let its tools write there.
        if let Some(tmp) = &self.tool_tmpdir {
            env.push(("TMPDIR", tmp.as_os_str()));
        }
        let out = run(&env, &shown)?;
        match out.end {
            ChildEnd::Exited(status) if status.success() => Ok(out.stdout),
            ChildEnd::Exited(_)
                if matches!(exe.as_str(), "cargo" | "rustc")
                    && missing_toolchain(&out.stderr).is_some() =>
            {
                let name = missing_toolchain(&out.stderr).unwrap_or_default();
                Err(Error::Invariant(missing_toolchain_sentence(&name)))
            }
            ChildEnd::Exited(status) => Err(Error::Invariant(format!(
                "`{shown}` failed ({status}):\n{}",
                stderr_excerpt(&out.stderr)
            ))),
            ChildEnd::TimedOut => Err(Error::Invariant(format!(
                "`{shown}` timed out after {}s",
                self.timeout.as_secs()
            ))),
            ChildEnd::OutputOverflow => Err(Error::Invariant(format!(
                "`{shown}` produced more than {} bytes of output",
                self.max_output
            ))),
        }
    }

    /// Run an allowlisted tool under the tool profile, keeping a tool
    /// FAILURE apart from a harness error: `Ok(Ok(stdout))` on success,
    /// `Ok(Err(text))` when the tool ran and failed (the bounded stderr
    /// excerpt, or the timeout/overflow note — never the command line), and
    /// `Err` only when it could not be run at all (allowlist, spawn). Used
    /// where a compile failure is evidence (a failed check), not an error.
    pub(crate) fn tool_outcome(&self, argv: &[String]) -> Result<Result<Vec<u8>, String>, Error> {
        Ok(self.tool_outcome_both(argv)?.map(|(stdout, _)| stdout))
    }

    /// What [`Runner::tool_outcome`] says of the tool `exe` stopped at the
    /// time limit.
    pub(crate) fn tool_timed_out(&self, exe: &str) -> String {
        format!("{exe} timed out after {}s", self.timeout.as_secs())
    }

    /// [`Runner::tool_outcome`] with the stderr of a run that succeeded
    /// (`cc -H` lists the headers there).
    pub(crate) fn tool_outcome_both(
        &self,
        argv: &[String],
    ) -> Result<Result<Streams, String>, Error> {
        let exe = argv.first().cloned().unwrap_or_default();
        let out = self.tool_run(argv)?;
        Ok(match out.end {
            ChildEnd::Exited(status) if status.success() => Ok((out.stdout, out.stderr)),
            ChildEnd::Exited(status) => Err(format!(
                "{exe} failed ({status}):\n{}",
                stderr_excerpt(&out.stderr)
            )),
            ChildEnd::TimedOut => Err(self.tool_timed_out(&exe)),
            ChildEnd::OutputOverflow => Err(format!(
                "{exe} produced more than {} bytes of output",
                self.max_output
            )),
        })
    }

    /// Run an allowlisted tool under the tool profile and hand back how it
    /// ended with both streams whole (up to the output cap) — a failed
    /// compile's every error line, where [`Runner::tool_outcome`] keeps an
    /// excerpt (docs/FEATURES-PROBE-REDESIGN.md §3.4 step 2). `Err` only when
    /// it could not be run at all (allowlist, spawn, interrupt).
    pub(crate) fn tool_run(&self, argv: &[String]) -> Result<ChildOutput, Error> {
        let exe = argv
            .first()
            .ok_or_else(|| Error::Invariant("oracle: empty argv".into()))?;
        if !self.allowlist.iter().any(|a| a == exe) {
            return Err(Error::Invariant(format!(
                "executable `{exe}` is not on the [oracle] allowlist in harness.toml"
            )));
        }
        let shown = argv.join(" ");
        let pinned = pinned_toolchain();
        let mut env = tool_env(&pinned, &[]);
        if let Some(tmp) = &self.tool_tmpdir {
            env.push(("TMPDIR", tmp.as_os_str()));
        }
        self.spawn_in(
            argv,
            self.tool_profile.as_deref(),
            TOOL_ENV,
            &env,
            &shown,
            &self.work,
            false,
            Ends::default(),
            Wait::Tool,
        )
    }

    /// Run a program that may make a second process, in its `fence`: `bin`
    /// (absolute), exempt from the name allowlist, with only `PATH` and
    /// `extra_env` in its environment. When this returns, no process of the
    /// run is alive ([`crate::held`]); the outer `Err` is a harness fault or
    /// [`Error::Interrupted`], the inner one a program that could not be
    /// started. Without a fence (a computer that has no sandbox, or a run the
    /// person allowed without one) nothing tells a process of the run from
    /// another: what the program leaves behind goes on.
    pub(crate) fn test_program(
        &self,
        bin: &str,
        args: &[&str],
        fence: Option<&Fence>,
        extra_env: &[(&str, &std::ffi::OsStr)],
        cwd: &Path,
    ) -> Result<Result<ChildOutput, String>, Error> {
        let mut argv: Vec<String> = vec![bin.to_string()];
        argv.extend(args.iter().map(|a| (*a).to_string()));
        let shown = argv.join(" ");
        let Some(fence) = fence else {
            return self.unfenced(&argv, None, extra_env, &shown, cwd);
        };
        let cmd = groupless_command(&fence.command(&argv)?, BUILT_ENV, cwd)?;
        let cmd = self.with_env(cmd, BUILT_ENV, extra_env);
        match held::run(fence, cmd, &shown, self.timeout, self.max_output)? {
            Held::Ran(out, _) => Ok(Ok(out)),
            Held::NotStarted(why) => Ok(Err(why)),
        }
    }

    /// [`Runner::test_program`] without a fence.
    fn unfenced(
        &self,
        argv: &[String],
        profile: Option<&str>,
        extra_env: &[(&str, &std::ffi::OsStr)],
        shown: &str,
        cwd: &Path,
    ) -> Result<Result<ChildOutput, String>, Error> {
        let ends = Ends::default();
        let (env, wait) = (BUILT_ENV, Wait::Built);
        match self.spawn_in(argv, profile, env, extra_env, shown, cwd, false, ends, wait) {
            Ok(out) => Ok(Ok(out)),
            Err(Error::Interrupted) => Err(Error::Interrupted),
            Err(e) => Ok(Err(e.to_string())),
        }
    }

    /// Run a binary the oracle just built — by path, exempt from the name
    /// allowlist, with only `PATH` in its environment, under the given
    /// sandbox profile (`None` = unsandboxed). Production runs go through
    /// [`crate::confine::Confinement`], which renders the per-run profile and
    /// temp dir; this raw form is for tests. Returns stdout only; every failure
    /// (including a timeout) is a [`RunFailure`] the caller turns into a
    /// failed check.
    #[cfg(test)]
    pub(crate) fn built_with_profile(
        &self,
        bin: &Path,
        args: &[&str],
        profile: Option<&str>,
    ) -> Result<Vec<u8>, RunFailure> {
        let mut argv: Vec<String> = vec![crate::path_str(bin).expect("UTF-8").to_string()];
        argv.extend(args.iter().map(|a| (*a).to_string()));
        let shown = argv.join(" ");
        let ran = self
            .unfenced(&argv, profile, &[], &shown, &self.cwd)
            .map(|ran| self.usable(ran, &shown, &[]));
        match ran {
            Ok(Ok(out)) => Ok(out.stdout),
            Ok(Err(failure)) => Err(failure),
            Err(e) => Err(RunFailure::Failed(e.to_string())),
        }
    }

    /// [`Runner::test_program`] with what it came to as evidence, both
    /// captured streams when it exited cleanly. `Ok(Err(_))` is evidence — the
    /// run failed, timed out, overflowed, or could not be started; the outer
    /// `Err` is not: the harness was cancelled ([`Error::Interrupted`]), or it
    /// could not end the run for certain.
    pub(crate) fn built_in(
        &self,
        bin: &Path,
        args: &[&str],
        fence: Option<&Fence>,
        extra_env: &[(&str, &std::ffi::OsStr)],
        cwd: &Path,
    ) -> Result<Result<RunOutput, RunFailure>, Error> {
        let Some(bin_str) = bin.to_str() else {
            return Ok(Err(RunFailure::Failed(format!(
                "non-UTF-8 path: {}",
                bin.display()
            ))));
        };
        let shown = [&[bin_str], args].concat().join(" ");
        let ran = self.test_program(bin_str, args, fence, extra_env, cwd)?;
        Ok(self.usable(ran, &shown, extra_env))
    }

    /// What a run of a built program is as evidence.
    fn usable(
        &self,
        ran: Result<ChildOutput, String>,
        shown: &str,
        extra_env: &[(&str, &std::ffi::OsStr)],
    ) -> Result<RunOutput, RunFailure> {
        let out = ran.map_err(RunFailure::NotStarted)?;
        match out.end {
            ChildEnd::Exited(status) if status.success() => Ok(RunOutput {
                stdout: out.stdout,
                stderr: out.stderr,
            }),
            ChildEnd::Exited(status) => Err(RunFailure::Exited {
                words: format!(
                    "`{shown}` failed ({status}):\n{}",
                    stderr_excerpt(&out.stderr)
                ),
                code: status.code(),
                stdout_len: out.stdout.len(),
                stderr: out.stderr,
            }),
            ChildEnd::TimedOut => {
                // The run's own temp dir reads as a clean run's output reads
                // it (`confine::TMPDIR_TOKEN`); every other machine path is
                // scrubbed before the cut, so a cut never leaves half a path.
                let tmpdir = extra_env
                    .iter()
                    .find(|(key, _)| *key == "TMPDIR")
                    .map(|(_, value)| *value);
                Err(RunFailure::TimedOut {
                    secs: self.timeout.as_secs(),
                    stdout_len: out.stdout.len(),
                    ending: output_ending(
                        &out.stdout,
                        tmpdir,
                        &crate::scrub::Scrubber::from_env(&self.root),
                    ),
                    // The run of a test program says so
                    // ([`RunFailure::of_test_program`]).
                    by_line: false,
                    printed: complete_lines(&out.stdout, tmpdir),
                })
            }
            ChildEnd::OutputOverflow => Err(RunFailure::Failed(format!(
                "`{shown}` produced more than {} bytes of output",
                self.max_output
            ))),
        }
    }

    /// Run a built binary like [`Runner::built_in`], but report HOW it
    /// ended instead of treating a non-zero exit as a failure: the benchmark
    /// scorer's runner exits 1 for a failed vector, a normal outcome.
    pub(crate) fn built_status(
        &self,
        bin: &Path,
        args: &[&str],
        fence: Option<&Fence>,
        extra_env: &[(&str, &std::ffi::OsStr)],
    ) -> Result<crate::bench::RunStatus, Error> {
        let out = self
            .test_program(crate::path_str(bin)?, args, fence, extra_env, &self.cwd)?
            .map_err(Error::Invariant)?;
        Ok(match out.end {
            ChildEnd::Exited(status) => match status.code() {
                Some(code) => crate::bench::RunStatus::Exited(code),
                None => crate::bench::RunStatus::Killed,
            },
            ChildEnd::TimedOut => crate::bench::RunStatus::TimedOut,
            ChildEnd::OutputOverflow => crate::bench::RunStatus::Killed,
        })
    }

    /// The command of a child: `argv` in `cwd`, of the harness's environment
    /// only `env_keys` (`PATH` as [`child_path`] gives it), then `extra_env`.
    fn command(
        &self,
        argv: &[String],
        env_keys: &[&str],
        extra_env: &[(&str, &std::ffi::OsStr)],
        cwd: &Path,
    ) -> Result<Command, Error> {
        let cmd = scrubbed_command(argv, env_keys, cwd)?;
        Ok(self.with_env(cmd, env_keys, extra_env))
    }

    /// `cmd` with the `PATH` of a child, when it may have one, and `extra_env`.
    fn with_env(
        &self,
        mut cmd: Command,
        env_keys: &[&str],
        extra_env: &[(&str, &std::ffi::OsStr)],
    ) -> Command {
        if env_keys.contains(&"PATH") {
            if let Some(path) = child_path(std::env::var_os("PATH"), &self.root) {
                cmd.env("PATH", path);
            }
        }
        for (key, value) in extra_env {
            cmd.env(key, value);
        }
        cmd
    }

    /// Start `argv` in the working directory `cwd`, and — for a
    /// scenario run — the child's process group killed as soon as the child
    /// itself has exited (docs/FEATURES-DESIGN.md §4.1 step 5), and the
    /// `ends` it asks for (`stdout = "file"`, `stdin = "file"` or `"pipe"`).
    #[allow(clippy::too_many_arguments)]
    fn spawn_in(
        &self,
        argv: &[String],
        profile: Option<&str>,
        env_keys: &[&str],
        extra_env: &[(&str, &std::ffi::OsStr)],
        shown: &str,
        cwd: &Path,
        kill_group_on_exit: bool,
        ends: Ends,
        wait: Wait,
    ) -> Result<ChildOutput, Error> {
        let full: Vec<String> = match profile {
            Some(p) => sandbox::wrap(p, argv),
            None => argv.to_vec(),
        };
        let cmd = self.command(&full, env_keys, extra_env, cwd)?;
        run_with_timeout_to(
            cmd,
            shown,
            self.timeout,
            self.max_output,
            kill_group_on_exit,
            ends,
            wait,
        )
    }

    /// Run a scenario (docs/FEATURES-DESIGN.md §4): the built binary `bin`
    /// (absolute) with `args`, in `cwd`, with only `PATH` and `extra_env`,
    /// under `profile`; its process group killed once it exits. How it ended
    /// is data, whatever the exit code; the outer `Err` is only
    /// [`Error::Interrupted`] or a spawn that could not happen at all. `ends`
    /// says what it reads on its stdin and where its stdout goes.
    pub(crate) fn scenario(
        &self,
        bin: &Path,
        args: &[&str],
        profile: Option<&str>,
        extra_env: &[(&str, &std::ffi::OsStr)],
        cwd: &Path,
        ends: Ends,
    ) -> Result<ChildOutput, Error> {
        let bin_str = bin
            .to_str()
            .ok_or_else(|| Error::Invariant(format!("non-UTF-8 path: {}", bin.display())))?;
        let mut argv: Vec<String> = vec![bin_str.to_string()];
        argv.extend(args.iter().map(|a| (*a).to_string()));
        let shown = argv.join(" ");
        self.spawn_in(
            &argv,
            profile,
            BUILT_ENV,
            extra_env,
            &shown,
            cwd,
            true,
            ends,
            Wait::Built,
        )
    }
}

/// Stderr as it appears in errors and check details: lossy UTF-8, capped at
/// [`STDERR_EXCERPT`] bytes (keeping the head, where compilers and sanitizers
/// put the primary diagnostic) — a child controls its stderr, and verdict
/// details are committed evidence that must stay small.
pub(crate) fn stderr_excerpt(stderr: &[u8]) -> String {
    if stderr.len() <= STDERR_EXCERPT {
        return String::from_utf8_lossy(stderr).into_owned();
    }
    format!(
        "{}\n… [{} more bytes of stderr omitted]",
        String::from_utf8_lossy(&stderr[..STDERR_EXCERPT]),
        stderr.len() - STDERR_EXCERPT
    )
}

/// At most this many lines end a timed-out run's words ([`output_ending`]).
const ENDING_LINES: usize = 3;

/// At most this many bytes of them, separators included.
const ENDING_BYTES: usize = 240;

/// How many bytes from the end of stdout are looked at for them: far more
/// than [`ENDING_BYTES`], so the lines shown are whole whenever they fit.
const ENDING_WINDOW: usize = 4096;

/// The complete lines of a stopped run's `stdout`, its own temp dir reading
/// as a clean run's output reads it.
fn complete_lines(stdout: &[u8], tmpdir: Option<&std::ffi::OsStr>) -> Vec<u8> {
    let end = stdout
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    match tmpdir {
        Some(tmp) => crate::confine::replace_bytes(
            &stdout[..end],
            tmp.as_encoded_bytes(),
            crate::confine::TMPDIR_TOKEN,
        ),
        None => stdout[..end].to_vec(),
    }
}

/// What a timed-out run's stdout ended with, ready to go into a check's
/// words: its last complete lines (a trailing part line is left out when a
/// whole line came before it; blank lines are skipped), at most
/// [`ENDING_LINES`] of them and [`ENDING_BYTES`] in all, each quoted and
/// joined by ` / `. Lines go whole, the oldest dropped first; a last line
/// too long on its own is cut from the front on a character boundary,
/// marked `…`. The run's temp dir `tmpdir` reads `$TMPDIR` as in a clean
/// run's compared output, `scrubber` takes the machine paths out BEFORE
/// the cut, and every character unsafe to show reads `?`
/// (`harness_core::text::safe_line`): a program controls its output, and
/// these words reach a terminal and a model's prompt. Empty when nothing
/// but blank lines arrived.
pub(crate) fn output_ending(
    stdout: &[u8],
    tmpdir: Option<&std::ffi::OsStr>,
    scrubber: &crate::scrub::Scrubber,
) -> String {
    let whole = match stdout.iter().rposition(|b| *b == b'\n') {
        Some(end) => &stdout[..end],
        None => stdout,
    };
    let start = whole.len().saturating_sub(ENDING_WINDOW);
    let mut window = whole[start..].to_vec();
    if let Some(tmp) = tmpdir {
        window = crate::confine::replace_bytes(
            &window,
            tmp.as_encoded_bytes(),
            crate::confine::TMPDIR_TOKEN,
        );
    }
    let text = scrubber.apply(&String::from_utf8_lossy(&window));
    let mut lines: Vec<&str> = text.split('\n').collect();
    // A window that starts inside the output starts inside a line: that
    // first piece is never shown as a whole line.
    if start > 0 && lines.len() > 1 {
        lines.remove(0);
    }
    let lines: Vec<String> = lines
        .iter()
        .map(|l| harness_core::text::safe_line(l.strip_suffix('\r').unwrap_or(l)))
        .filter(|l| !l.trim().is_empty())
        .collect();
    let quoted = |l: &str| format!("\"{l}\"");
    let mut shown: Vec<String> = Vec::new();
    let mut used = 0usize;
    for line in lines.iter().rev().take(ENDING_LINES) {
        let cost = line.len() + 2 + if shown.is_empty() { 0 } else { 3 };
        if used + cost > ENDING_BYTES {
            break;
        }
        used += cost;
        shown.push(quoted(line));
    }
    if shown.is_empty() {
        let Some(last) = lines.last() else {
            return String::new();
        };
        // Too long on its own: its end, cut on a character boundary.
        let keep = ENDING_BYTES - 2 - "…".len();
        let mut cut = last.len() - keep;
        while !last.is_char_boundary(cut) {
            cut += 1;
        }
        return quoted(&format!("…{}", &last[cut..]));
    }
    shown.reverse();
    shown.join(" / ")
}

/// "byte" or "bytes" for `n`.
fn bytes_word(n: usize) -> &'static str {
    if n == 1 {
        "byte"
    } else {
        "bytes"
    }
}

/// Build a [`Command`] for `argv` with the environment cleared and only
/// `env_keys` copied from the parent (when set), nothing on its stdin, and
/// the working directory pinned to `cwd`. It leads a process group of its own.
pub(crate) fn scrubbed_command(
    argv: &[String],
    env_keys: &[&str],
    cwd: &Path,
) -> Result<Command, Error> {
    let mut cmd = groupless_command(argv, env_keys, cwd)?;
    // Each child leads its own process group (its pgid == its pid). A child
    // that spawns grandchildren cannot then outlive a kill: at the timeout we
    // signal the whole group, so nothing model- or target-derived keeps
    // running after the oracle decides the run is over.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    Ok(cmd)
}

/// [`scrubbed_command`] in the harness's own process group: for the launcher
/// of [`crate::held`] alone, which leaves it at once for a session of its own,
/// and what leads a group cannot.
pub(crate) fn groupless_command(
    argv: &[String],
    env_keys: &[&str],
    cwd: &Path,
) -> Result<Command, Error> {
    let (exe, rest) = argv
        .split_first()
        .ok_or_else(|| Error::Invariant("oracle: empty argv".into()))?;
    let mut cmd = Command::new(exe);
    cmd.args(rest).current_dir(cwd).env_clear();
    for key in env_keys {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.stdin(Stdio::null());
    Ok(cmd)
}

/// Best-effort SIGKILL of the whole process group led by `pgid` (a child
/// spawned with `process_group(0)`), so grandchildren die with the child.
/// Spawned as `/bin/kill -KILL -- -<pgid>`; any failure is ignored (the
/// group may already be gone). A number that names no one group is refused
/// ([`kill_args`]).
#[cfg(unix)]
pub(crate) fn kill_process_group(pgid: u32) {
    let Some(args) = kill_args("KILL", pgid, true) else {
        return;
    };
    let _ = Command::new("/bin/kill")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Best-effort SIGTERM of one process (`/bin/kill -TERM <pid>`; no
/// `unsafe`): perfrun's own end (docs/PERF-DESIGN.md §3.3 step 6). A number
/// that names no one process is refused ([`kill_args`]).
#[cfg(unix)]
pub(crate) fn terminate(pid: u32) {
    let Some(args) = kill_args("TERM", pid, false) else {
        return;
    };
    let _ = Command::new("/bin/kill")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Spawn `cmd`, capture stdout/stderr on reader threads, and poll `try_wait`
/// as `wait` says ([`Wait`]) until exit or `timeout`, killing the child at the deadline
/// (or when a stream exceeds `max_output`). `Err` only for spawn/wait
/// failures; timeouts and overflows are reported in [`ChildOutput::end`].
pub(crate) fn run_with_timeout(
    cmd: Command,
    shown: &str,
    timeout: Duration,
    max_output: usize,
    kill_group_on_exit: bool,
    wait: Wait,
) -> Result<ChildOutput, Error> {
    run_with_timeout_to(
        cmd,
        shown,
        timeout,
        max_output,
        kill_group_on_exit,
        Ends::default(),
        wait,
    )
}

/// [`run_with_timeout`] with the child's `ends`: its stdout a file when one is
/// given (then only stderr is drained, and the returned stdout is empty), its
/// stdin a file or a pipe that a [`Feeder`] fills while the child runs.
fn run_with_timeout_to(
    mut cmd: Command,
    shown: &str,
    timeout: Duration,
    max_output: usize,
    kill_group_on_exit: bool,
    ends: Ends,
    wait: Wait,
) -> Result<ChildOutput, Error> {
    match ends.stdout_file {
        Some(file) => cmd.stdout(Stdio::from(file)),
        None => cmd.stdout(Stdio::piped()),
    };
    cmd.stderr(Stdio::piped());
    let to_feed = match ends.stdin {
        // As `scrubbed_command` left it.
        ChildStdin::Nothing => None,
        ChildStdin::File(file) => {
            cmd.stdin(Stdio::from(file));
            None
        }
        ChildStdin::Pipe(bytes) => Some(bytes),
    };
    // Spawn under the registry lock: a cancellation either happened before
    // (nothing is spawned) or will find this child registered.
    let not_spawned = |e: std::io::Error| Error::Invariant(format!("{SPAWNING}{shown}`: {e}"));
    let (mut child, registered, feeder) = {
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if cancelled() {
            return Err(Error::Interrupted);
        }
        // The pipe is made under the lock too, so that no child started
        // beside this one can take a writing end of it along: the program
        // would then never see its end.
        let pipe = match to_feed {
            Some(bytes) => {
                let (rest, to) = std::io::pipe().map_err(not_spawned)?;
                cmd.stdin(Stdio::from(rest.try_clone().map_err(not_spawned)?));
                Some((rest, to, bytes))
            }
            None => None,
        };
        let child = cmd.spawn().map_err(not_spawned)?;
        let id = child.id();
        live.insert((OTHER, id));
        let feeder = pipe.map(|(rest, to, bytes)| Feeder::start(rest, to, bytes));
        (child, Registered((OTHER, id)), feeder)
    };
    // The child leads its own group (see `scrubbed_command`), so its pid is
    // also its pgid — the group to kill on timeout/overflow.
    #[cfg(unix)]
    let pgid = child.id();

    let overflow = Arc::new(AtomicBool::new(false));
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let stdout_buf = Arc::new(Mutex::new(Vec::new()));
    let stderr_buf = Arc::new(Mutex::new(Vec::new()));
    let mut readers = 0usize;
    if let Some(pipe) = child.stdout.take() {
        drain(pipe, &stdout_buf, max_output, &overflow, done_tx.clone());
        readers += 1;
    }
    if let Some(pipe) = child.stderr.take() {
        drain(pipe, &stderr_buf, max_output, &overflow, done_tx.clone());
        readers += 1;
    }
    drop(done_tx);

    let deadline = Instant::now() + timeout;
    let mut poll = wait.first();
    let end = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // A scenario run leaves nothing behind: whatever the child
                // forked dies now, before the output is drained and before
                // anything it wrote is read back.
                #[cfg(unix)]
                if kill_group_on_exit {
                    kill_process_group(pgid);
                }
                break ChildEnd::Exited(status);
            }
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Invariant(format!("{WAITING_FOR}{shown}`: {e}")));
            }
        }
        let overflowed = overflow.load(Ordering::SeqCst);
        if overflowed || Instant::now() >= deadline {
            // kill() can only fail if the child is already gone; the group
            // kill then reaches any grandchildren it spawned; wait() reaps
            // the child itself so no zombie outlives the oracle.
            let _ = child.kill();
            #[cfg(unix)]
            kill_process_group(pgid);
            let _ = child.wait();
            break if overflowed {
                ChildEnd::OutputOverflow
            } else {
                ChildEnd::TimedOut
            };
        }
        std::thread::sleep(poll);
        poll = (poll * 2).min(wait.cap());
    };
    // A child that ended after the cancellation may have been killed by it:
    // its end is not evidence. Reap anything left and report the interrupt.
    if cancelled() {
        let _ = child.kill();
        #[cfg(unix)]
        kill_process_group(pgid);
        let _ = child.wait();
        drop(registered);
        return Err(Error::Interrupted);
    }
    drop(registered);
    // The child is gone: what it did not read of its stdin goes with it.
    drop(feeder);

    // The readers hit EOF as soon as every write end of the pipes is closed —
    // immediately, unless an orphaned grandchild inherited them. Bound the
    // wait so such a grandchild can never hang the harness; whatever was
    // captured so far is still returned.
    let drain_deadline = Instant::now() + DRAIN_GRACE;
    for _ in 0..readers {
        let left = drain_deadline.saturating_duration_since(Instant::now());
        if done_rx.recv_timeout(left).is_err() {
            break;
        }
    }
    // A reader may flag overflow in the same instant the child exits.
    let end = match end {
        ChildEnd::Exited(_) if overflow.load(Ordering::SeqCst) => ChildEnd::OutputOverflow,
        other => other,
    };
    Ok(ChildOutput {
        end,
        stdout: take(&stdout_buf),
        stderr: take(&stderr_buf),
    })
}

/// Read `pipe` to EOF on a new thread, appending into `buf` (shared so a
/// partial capture survives if the thread is abandoned). Past `cap` bytes the
/// thread raises `overflow` and stops reading.
pub(crate) fn drain<R: Read + Send + 'static>(
    mut pipe: R,
    buf: &Arc<Mutex<Vec<u8>>>,
    cap: usize,
    overflow: &Arc<AtomicBool>,
    done: mpsc::Sender<()>,
) {
    let buf = Arc::clone(buf);
    let overflow = Arc::clone(overflow);
    std::thread::spawn(move || {
        let mut chunk = [0u8; 16 * 1024];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let Ok(mut guard) = buf.lock() else { break };
                    if guard.len() + n > cap {
                        overflow.store(true, Ordering::SeqCst);
                        break;
                    }
                    guard.extend_from_slice(&chunk[..n]);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = done.send(());
    });
}

pub(crate) fn take(buf: &Arc<Mutex<Vec<u8>>>) -> Vec<u8> {
    match buf.lock() {
        Ok(mut guard) => std::mem::take(&mut *guard),
        Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner(timeout: Duration) -> Runner {
        Runner {
            cwd: std::env::temp_dir(),
            work: work_dir().expect("work folder"),
            root: std::env::temp_dir(),
            allowlist: vec!["env".into(), "sh".into(), "sleep".into()],
            timeout,
            max_output: DEFAULT_MAX_OUTPUT,
            tool_profile: None,
            tool_tmpdir: None,
        }
    }

    fn sv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    /// The one function by which the C of the harness sends a signal refuses
    /// what `kill` would read as more than one process, or one group, of ours.
    /// Built with a stand-in in the place of `kill`, which only writes down
    /// what it was asked: nothing is sent, whatever the function does.
    #[test]
    fn no_signal_in_c_goes_to_a_number_that_names_no_one_process() {
        let source = include_str!("send_signal.c");
        assert_eq!(source.matches("return kill(").count(), 1);
        let source = source.replace("return kill(", "return written_down(");
        let main = "#include <stdio.h>
             static int written_down(pid_t to, int sig) { printf(\"%d %d\\n\", (int)to, sig); return 0; }
             int main(void) {
               const pid_t none[] = {0, 1, -1, -2, -70000, -2147483647 - 1};
               for (int i = 0; i < 6; i++)
                 for (int group = 0; group < 2; group++)
                   if (send_signal(none[i], group, SIGKILL) != -1 || errno != EINVAL) return 1;
               return send_signal(70000, 0, SIGTERM) || send_signal(70000, 1, SIGKILL);
             }\n";
        // The stand-in is declared before the function, and defined after it.
        let source = format!(
            "#include <sys/types.h>\nstatic int written_down(pid_t to, int sig);\n{source}{main}"
        );
        let tmp = crate::testutil::TempDir::new("no-signal");
        let (c, bin) = (tmp.path().join("t.c"), tmp.path().join("t"));
        std::fs::write(&c, source).expect("written");
        let built = Command::new("cc").arg("-o").arg(&bin).arg(&c).status();
        assert!(built.expect("cc").success());
        let out = Command::new(&bin).output().expect("runs");
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&out.stdout), "70000 15\n-70000 9\n");
        // And no other line of the harness's C calls `kill`.
        for text in [
            crate::perf::launcher::PERFRUN_C,
            crate::perf::launcher::PERFGO_C,
            crate::own_tests::TESTRUN_C,
            crate::held::HELDRUN_C,
        ] {
            let calls = text
                .match_indices("kill(")
                .filter(|(at, _)| {
                    !text[..*at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                })
                .count();
            assert_eq!(calls, usize::from(text.contains("static int send_signal(")));
        }
    }

    /// Test shorthand for an unsandboxed built-binary run.
    fn built(r: &Runner, bin: &str, args: &[&str]) -> Result<Vec<u8>, RunFailure> {
        r.built_with_profile(Path::new(bin), args, None)
    }

    /// [`built`] for a program at `bin`.
    fn r_built(r: &Runner, bin: &Path) -> Result<Vec<u8>, RunFailure> {
        r.built_with_profile(bin, &[], None)
    }

    fn env_keys(stdout: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(stdout)
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, _)| k.to_string()))
            .collect()
    }

    #[test]
    fn tools_outside_the_allowlist_never_spawn() {
        let err = runner(Duration::from_secs(5))
            .tool(&sv(&["curl", "https://example.com"]))
            .expect_err("curl is not allowlisted");
        assert!(err.to_string().contains("not on the [oracle] allowlist"));
    }

    #[test]
    fn tool_environment_is_scrubbed_to_the_fixed_list() {
        // cargo exports CARGO_MANIFEST_DIR & co. into every test process, so
        // the parent environment provably holds variables outside the list.
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        let out = runner(Duration::from_secs(10))
            .tool(&sv(&["env"]))
            .expect("env runs");
        let keys = env_keys(&out);
        assert!(keys.iter().any(|k| k == "PATH"), "{keys:?}");
        for k in &keys {
            assert!(
                TOOL_ENV.contains(&k.as_str())
                    || TOOL_FIXED_ENV.iter().any(|(f, _)| f == k)
                    || k == "RUSTUP_TOOLCHAIN",
                "leaked variable {k}"
            );
        }
        let text = String::from_utf8_lossy(&out);
        assert!(
            text.lines().any(|l| l == "SOURCE_DATE_EPOCH=0"),
            "builds are dated alike: {text}"
        );
        // The toolchain is pinned, and never installed.
        let pinned = format!("RUSTUP_TOOLCHAIN={}", pinned_toolchain().to_string_lossy());
        assert!(text.lines().any(|l| l == pinned), "{text}");
        assert!(text.lines().any(|l| l == "RUSTUP_AUTO_INSTALL=0"), "{text}");
        assert!(!keys.iter().any(|k| k == "CARGO_MANIFEST_DIR"));
    }

    /// Fix pass 2's check: a runner's own TMPDIR reaches its tools over the
    /// person's.
    #[test]
    fn a_runners_tmpdir_reaches_its_tools() {
        let mut r = runner(Duration::from_secs(10));
        r.tool_tmpdir = Some(PathBuf::from("/nowhere/tmp"));
        let out = r.tool(&sv(&["env"])).expect("env runs");
        let text = String::from_utf8_lossy(&out);
        let tmp: Vec<&str> = text.lines().filter(|l| l.starts_with("TMPDIR=")).collect();
        assert_eq!(tmp, ["TMPDIR=/nowhere/tmp"], "{text}");
    }

    #[test]
    fn built_binaries_get_only_path() {
        assert!(std::env::var_os("HOME").is_some());
        let out = built(&runner(Duration::from_secs(10)), "/usr/bin/env", &[]).expect("env runs");
        assert_eq!(env_keys(&out), vec!["PATH".to_string()]);
    }

    #[test]
    fn sandboxed_children_are_scrubbed_too() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let r = runner(Duration::from_secs(10));
        let out = r
            .built_with_profile(
                Path::new("/usr/bin/env"),
                &[],
                Some("(version 1)(allow default)"),
            )
            .expect("env runs");
        assert_eq!(env_keys(&out), vec!["PATH".to_string()]);
    }

    #[test]
    fn large_output_on_both_streams_cannot_deadlock() {
        // ~1.3MB on stdout and on stderr — far beyond a 64KB pipe buffer.
        let script = "i=0; while [ $i -lt 20000 ]; do \
                      echo 'oooooooooooooooooooooooooooooooooooooooooooooooooooooooooooooooo'; \
                      echo 'eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee' >&2; \
                      i=$((i+1)); done";
        let cmd = scrubbed_command(&sv(&["sh", "-c", script]), TOOL_ENV, &std::env::temp_dir())
            .expect("command");
        let out = run_with_timeout(
            cmd,
            "sh",
            Duration::from_secs(60),
            DEFAULT_MAX_OUTPUT,
            false,
            Wait::Tool,
        )
        .expect("runs");
        assert!(matches!(out.end, ChildEnd::Exited(s) if s.success()));
        assert_eq!(out.stdout.len(), 20000 * 65);
        assert_eq!(out.stderr.len(), 20000 * 65);
    }

    #[test]
    fn a_tool_timeout_is_an_error() {
        let started = Instant::now();
        let err = runner(Duration::from_secs(1))
            .tool(&sv(&["sleep", "30"]))
            .expect_err("must time out");
        assert!(err.to_string().contains("timed out after 1s"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// What a timed-out run that printed nothing says after its seconds.
    const NONE_ARRIVED: &str = "; none of its output had arrived by then (a program holds some \
                                output back, so it may have printed a little)";

    /// `body` (the inside of `main`, with `<stdio.h>` included) built by
    /// `cc` into `dir`.
    fn c_program(dir: &Path, body: &str) -> PathBuf {
        let src = dir.join("forever.c");
        std::fs::write(
            &src,
            format!("#include <stdio.h>\nstatic volatile unsigned long spin;\nint main(void) {{\n{body}\n}}\n"),
        )
        .expect("source");
        let bin = dir.join("forever");
        let status = Command::new("cc")
            .arg("-o")
            .arg(&bin)
            .arg(&src)
            .status()
            .expect("cc runs");
        assert!(status.success(), "the program compiles");
        bin
    }

    /// The cJSON cold run (2026-12-14): a test program that went round for
    /// ever said only "timed out after 120s". Now it says how many bytes of
    /// its output had arrived, and how they ended.
    #[test]
    fn a_timed_out_run_says_how_far_its_output_had_got() {
        let tmp = crate::testutil::TempDir::new("exec-forever");
        let bin = c_program(
            tmp.path(),
            "printf(\"start\\n\");\nprintf(\"nest n=64 obj=1 len=385 ok=1\\n\");\n\
             printf(\"part\");\nfflush(stdout);\nfor (;;) spin++;",
        );
        let failure = r_built(&runner(Duration::from_secs(1)), &bin).expect_err("must time out");
        assert!(matches!(
            failure,
            RunFailure::TimedOut {
                secs: 1,
                stdout_len: 39,
                ..
            }
        ));
        // The part line after the last whole one is left out.
        assert_eq!(
            failure.to_string(),
            "timed out after 1s; 39 bytes of its output had arrived by then, ending: \"start\" / \
             \"nest n=64 obj=1 len=385 ok=1\" (a program holds some output back, so it had got \
             at least that far)"
        );
    }

    #[test]
    fn a_timed_out_run_that_printed_nothing_says_so() {
        let tmp = crate::testutil::TempDir::new("exec-silent");
        let bin = c_program(tmp.path(), "for (;;) spin++;");
        let failure = r_built(&runner(Duration::from_secs(1)), &bin).expect_err("must time out");
        assert_eq!(
            failure.to_string(),
            format!("timed out after 1s{NONE_ARRIVED}")
        );
    }

    /// A program controls its output: a control character never reaches a
    /// terminal or a prompt raw, a machine path is scrubbed, and a very long
    /// last line is cut from the front.
    #[test]
    fn a_timed_out_runs_ending_is_cut_and_made_safe() {
        let tmp = crate::testutil::TempDir::new("exec-unsafe");
        let home = std::env::var("HOME").expect("HOME is set");
        let bin = c_program(
            tmp.path(),
            &format!(
                "printf(\"one\\n\");\nprintf(\"bell\\a and esc\\033[31m red\\n\");\n\
                 printf(\"at {home}/secret/file\\n\");\nfflush(stdout);\nfor (;;) spin++;"
            ),
        );
        let text = r_built(&runner(Duration::from_secs(1)), &bin)
            .expect_err("must time out")
            .to_string();
        assert!(
            text.contains(
                "ending: \"one\" / \"bell? and esc?[31m red\" / \"at <home>/secret/file\""
            ),
            "{text}"
        );
        assert!(!text.contains(&home), "{text}");
        assert!(!text.chars().any(|c| c.is_control()), "{text}");

        let long = c_program(
            tmp.path(),
            "printf(\"short\\n\");\nfor (int i = 0; i < 100; i++) printf(\"word%02d \", i);\n\
             printf(\"END\\n\");\nfflush(stdout);\nfor (;;) spin++;",
        );
        let failure = r_built(&runner(Duration::from_secs(1)), &long).expect_err("must time out");
        let RunFailure::TimedOut { ending, .. } = &failure else {
            panic!("{failure}");
        };
        assert!(ending.starts_with("\"…"), "{ending}");
        assert!(ending.ends_with("word99 END\""), "{ending}");
        assert!(ending.len() <= ENDING_BYTES, "{}", ending.len());
        assert!(!ending.contains("short"), "{ending}");
    }

    #[test]
    fn an_ending_keeps_whole_lines_and_at_most_three() {
        let scrub = crate::scrub::Scrubber::from_env(Path::new("/nowhere/at/all"));
        let five = b"a\nb\n\n  \nc\nd\ne\n";
        assert_eq!(output_ending(five, None, &scrub), "\"c\" / \"d\" / \"e\"");
        // Only a part line: it is all there is to show.
        assert_eq!(output_ending(b"part", None, &scrub), "\"part\"");
        assert_eq!(output_ending(b"\n\n", None, &scrub), "");
        // Whole lines that do not all fit: the oldest go, never half a line.
        let a = "a".repeat(150);
        let b = "b".repeat(100);
        let both = format!("{a}\n{b}\n");
        assert_eq!(
            output_ending(both.as_bytes(), None, &scrub),
            format!("\"{b}\"")
        );
        // A run's temp dir reads as in a clean run's output.
        let tmp = std::ffi::OsStr::new("/var/run-tmp-x");
        assert_eq!(
            output_ending(b"wrote /var/run-tmp-x/out\n", Some(tmp), &scrub),
            "\"wrote $TMPDIR/out\""
        );
        // A multibyte last line is cut on a character boundary.
        let wide = "é".repeat(200);
        let cut = output_ending(format!("{wide}\n").as_bytes(), None, &scrub);
        assert!(cut.starts_with("\"…é"), "{cut}");
        assert!(cut.len() <= ENDING_BYTES, "{}", cut.len());
    }

    #[test]
    fn a_built_binary_timeout_is_a_run_failure_with_the_normative_detail() {
        let started = Instant::now();
        let failure = built(&runner(Duration::from_secs(1)), "/bin/sleep", &["30"])
            .expect_err("must time out");
        assert!(matches!(failure, RunFailure::TimedOut { secs: 1, .. }));
        assert_eq!(
            failure.to_string(),
            format!("timed out after 1s{NONE_ARRIVED}")
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn timeouts_kill_sandboxed_children_as_well() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let r = runner(Duration::from_secs(1));
        let started = Instant::now();
        let failure = r
            .built_with_profile(
                Path::new("/bin/sleep"),
                &["30"],
                Some("(version 1)(allow default)"),
            )
            .expect_err("must time out");
        assert_eq!(
            failure.to_string(),
            format!("timed out after 1s{NONE_ARRIVED}")
        );
        // sandbox-exec execs in place, so kill() reaches the real child and
        // the pipes close at once — well inside the drain grace.
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn an_orphaned_grandchild_holding_the_pipe_cannot_hang_the_harness() {
        // The shell exits at once; its backgrounded sleep inherits stdout.
        let started = Instant::now();
        let out = runner(Duration::from_secs(20))
            .tool(&sv(&["sh", "-c", "sleep 15 & echo started"]))
            .expect("the shell itself succeeds");
        assert_eq!(String::from_utf8_lossy(&out).trim(), "started");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn non_zero_exit_reports_status_and_stderr() {
        let err = runner(Duration::from_secs(10))
            .tool(&sv(&["sh", "-c", "echo boom >&2; exit 3"]))
            .expect_err("exit 3");
        let text = err.to_string();
        assert!(text.contains("boom"), "{text}");
        assert!(text.contains('3'), "{text}");

        let failure = built(
            &runner(Duration::from_secs(10)),
            "/bin/sh",
            &["-c", "exit 4"],
        )
        .expect_err("exit 4");
        assert!(matches!(
            failure,
            RunFailure::Exited {
                code: Some(4),
                stdout_len: 0,
                ..
            }
        ));
    }

    #[test]
    fn quoted_stderr_is_capped() {
        assert_eq!(stderr_excerpt(b"short"), "short");
        let long = vec![b'x'; STDERR_EXCERPT + 100];
        let text = stderr_excerpt(&long);
        assert!(text.starts_with("xxxx"));
        assert!(
            text.ends_with("[100 more bytes of stderr omitted]"),
            "{text}"
        );
        assert!(text.len() < STDERR_EXCERPT + 100);

        // End to end: a chatty failing child cannot bloat the failure text.
        let script =
            "i=0; while [ $i -lt 2000 ]; do echo 0123456789012345678901234567890123456789 >&2; \
                      i=$((i+1)); done; exit 1";
        let failure = built(&runner(Duration::from_secs(30)), "/bin/sh", &["-c", script])
            .expect_err("exit 1");
        assert!(failure.to_string().len() < STDERR_EXCERPT + 4096);
        assert!(failure.to_string().contains("more bytes of stderr omitted"));
    }

    /// A child that writes past the cap and then goes quiet — sleeping, or
    /// ignoring SIGPIPE and writing on — ends as an overflow at once, never
    /// at the deadline (docs/FEATURES-PROBE-REDESIGN.md §4, the runner).
    #[test]
    fn an_overflow_ends_the_run_even_when_the_child_goes_quiet() {
        for (script, wait) in [
            ("head -c 3000000 /dev/zero; sleep 60", Wait::Tool),
            ("head -c 3000000 /dev/zero; sleep 60", Wait::Built),
            (
                "trap '' PIPE; while :; do echo xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx 2>/dev/null; done",
                Wait::Built,
            ),
        ] {
            let cmd = scrubbed_command(&sv(&["sh", "-c", script]), TOOL_ENV, &std::env::temp_dir())
                .expect("command");
            let started = Instant::now();
            let out =
                run_with_timeout(cmd, "sh", Duration::from_secs(60), 1024 * 1024, false, wait)
                    .expect("runs");
            assert!(
                matches!(out.end, ChildEnd::OutputOverflow),
                "{script}: {:?}",
                out.end
            );
            assert!(started.elapsed() < Duration::from_secs(20), "{script}");
        }
    }

    #[test]
    fn runaway_output_is_cut_off() {
        let mut r = runner(Duration::from_secs(30));
        r.max_output = 1024 * 1024;
        let started = Instant::now();
        let failure = built(&r, "/usr/bin/yes", &[]).expect_err("yes never stops");
        assert!(
            failure.to_string().contains("more than 1048576 bytes"),
            "{failure}"
        );
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    /// A timeout kills the child's whole process group, not just the child:
    /// a shell-free C fixture forks a grandchild, both sleep well past the
    /// 1s deadline, and both pids are gone shortly after — proof the group
    /// kill reached the grandchild the plain `kill()` would have orphaned.
    #[cfg(unix)]
    #[test]
    fn a_timeout_kills_the_whole_process_group() {
        let tmp = crate::testutil::TempDir::new("pgkill");
        let src = tmp.path().join("forker.c");
        std::fs::write(
            &src,
            "#include <stdio.h>\n#include <unistd.h>\n\
             int main(int argc, char **argv) {\n\
               (void)argv;\n\
               if (argc > 1) return 0;\n\
               pid_t c = fork();\n\
               if (c == 0) { sleep(30); return 0; }\n\
               printf(\"%d %d\\n\", (int)getpid(), (int)c);\n\
               fflush(stdout);\n\
               sleep(30);\n\
               return 0;\n\
             }\n",
        )
        .expect("write fixture source");
        let bin = tmp.path().join("forker");
        let built = Command::new("cc")
            .arg("-o")
            .arg(&bin)
            .arg(&src)
            .status()
            .expect("cc runs");
        assert!(built.success(), "fixture must compile");
        // The first exec of a freshly linked binary can take seconds under
        // load (the system checks it): warm it once, so the timed run's
        // second is the program's own (check 7: this test's flake).
        let warm = Command::new(&bin).arg("warm").status().expect("warm run");
        assert!(warm.success());

        let bin_str = bin.to_str().expect("utf-8 bin path");
        let cmd = scrubbed_command(&sv(&[bin_str]), BUILT_ENV, tmp.path()).expect("command");
        let started = Instant::now();
        let out = run_with_timeout(
            cmd,
            "forker",
            Duration::from_secs(1),
            DEFAULT_MAX_OUTPUT,
            false,
            Wait::Built,
        )
        .expect("runs");
        assert!(matches!(out.end, ChildEnd::TimedOut), "{:?}", out.end);
        assert!(started.elapsed() < Duration::from_secs(10));

        let text = String::from_utf8_lossy(&out.stdout);
        let mut ids = text.split_whitespace();
        let parent: i32 = ids.next().and_then(|s| s.parse().ok()).expect("parent pid");
        let child: i32 = ids.next().and_then(|s| s.parse().ok()).expect("child pid");
        assert!(wait_until_gone(parent), "parent {parent} still alive");
        assert!(wait_until_gone(child), "grandchild {child} still alive");
    }

    /// `kill -0 <pid>` succeeds only while the process exists (and is not yet
    /// reaped); poll briefly so a just-signalled grandchild has time to go.
    #[cfg(unix)]
    /// The body of the cancellation scenario. The cancellation state is
    /// process-global, so this runs in a CHILD test process (re-exec'd by
    /// the test below with `RUHARNESS_CANCEL_TEST` set) and is a no-op
    /// otherwise.
    #[test]
    fn cancel_scenario_child_body() {
        if std::env::var_os("RUHARNESS_CANCEL_TEST").is_none() {
            return;
        }
        let worker = std::thread::spawn(|| {
            runner(Duration::from_secs(60)).tool(&sv(&["sh", "-c", "sleep 30"]))
        });
        let pgid = loop {
            if let Some((_, p)) = LIVE.lock().unwrap().iter().next().copied() {
                break p;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        println!("pgid={pgid}");
        assert_eq!(kill_live_process_groups(|| ()), 1);
        assert!(cancelled());
        // The run reports the interrupt — never a ChildEnd of a child the
        // harness itself killed.
        let result = worker.join().unwrap();
        assert!(matches!(result, Err(Error::Interrupted)), "{result:?}");
        // A spawner arriving after the cancellation never spawns: it blocks
        // on the registry, which stays locked until the process dies.
        let late = std::thread::spawn(|| {
            runner(Duration::from_secs(60)).tool(&sv(&["sh", "-c", "sleep 30"]))
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!late.is_finished(), "a late spawner must block, not run");
        println!("cancel-ok");
        std::process::exit(0);
    }

    #[test]
    fn a_cancellation_interrupts_the_run_kills_the_group_and_blocks_later_spawns() {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "exec::tests::cancel_scenario_child_body",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("RUHARNESS_CANCEL_TEST", "1")
            .output()
            .expect("re-exec the test binary");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "child test process failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(stdout.contains("cancel-ok"), "{stdout}");
        // libtest prints its own "test … ..." prefix on the same line.
        let at = stdout.find("pgid=").expect("the child printed its pgid");
        let pgid: i32 = stdout[at + 5..]
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            wait_until_gone(pgid),
            "the cancelled child's group survived"
        );
    }

    fn wait_until_gone(pid: i32) -> bool {
        for _ in 0..100 {
            let alive = Command::new("/bin/kill")
                .arg("-0")
                .arg(pid.to_string())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !alive {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// The tool profile a test runs cargo under: the production one, when
    /// this computer has the sandbox.
    fn toolchain_profile(root: &Path) -> Option<String> {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return None;
        }
        let host = sandbox::HostDirs::from_env().expect("HOME set");
        Some(
            sandbox::render_profile(&sandbox::ProfileSpec {
                host: &host,
                target_root: root,
                write_dirs: &[],
                write_files: &[],
            })
            .expect("profile renders"),
        )
    }

    /// docs/PROJECT-MAP-DESIGN.md §3.7 and §4: a project's
    /// `.cargo/config.toml` (here a `target-dir` elsewhere and a
    /// `rustc-wrapper` that leaves a mark) and its `rust-toolchain.toml` (a
    /// `path` to nowhere) are never read: cargo starts in the work folder,
    /// with the manifest given absolute and the toolchain pinned.
    #[test]
    fn cargo_never_reads_a_projects_config_or_toolchain_file() {
        let tmp = crate::testutil::TempDir::new("project-config");
        let root = tmp.path();
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let elsewhere = root.join("elsewhere");
        let marker = root.join("wrapper-ran");
        put(
            "Cargo.toml",
            "[package]\nname = \"scratch\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        );
        put("src/lib.rs", "\n");
        put(
            ".cargo/config.toml",
            &format!(
                "[build]\ntarget-dir = \"{}\"\nrustc-wrapper = \"{}\"\n",
                elsewhere.display(),
                root.join("wrap.sh").display()
            ),
        );
        put(
            "wrap.sh",
            &format!("#!/bin/sh\ntouch '{}'\nexec \"$@\"\n", marker.display()),
        );
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(root.join("wrap.sh"), std::fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        put(
            "rust-toolchain.toml",
            &format!(
                "[toolchain]\npath = \"{}\"\n",
                root.join("nowhere").display()
            ),
        );
        let runner = Runner::new(
            root,
            vec!["cargo".into()],
            Duration::from_secs(120),
            toolchain_profile(root),
        )
        .expect("runner");
        let manifest = root.join("Cargo.toml");
        let out = runner
            .tool(&sv(&[
                "cargo",
                "metadata",
                "--offline",
                "--no-deps",
                "--format-version",
                "1",
                "--manifest-path",
                manifest.to_str().unwrap(),
            ]))
            .expect("cargo metadata runs with the pinned toolchain");
        let meta: serde_json::Value = serde_json::from_slice(&out).expect("json");
        assert_eq!(
            meta["target_directory"].as_str(),
            Some(root.join("target").to_str().unwrap()),
            "cargo's own target dir, not the project config's"
        );
        assert!(!marker.exists(), "the project's rustc-wrapper ran");
        assert!(!elsewhere.exists());
    }

    /// `RUSTUP_AUTO_INSTALL=0` is in every tool child's environment (the
    /// scrub test), so a toolchain that is not installed is refused in one
    /// sentence, never installed. Simulated with a name no channel has.
    #[test]
    fn a_missing_toolchain_is_refused_in_one_sentence() {
        let rustup = Command::new("rustup")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !rustup.is_ok_and(|s| s.success()) {
            return; // rustc is not rustup's here: there is nothing to pin.
        }
        let tmp = crate::testutil::TempDir::new("no-toolchain");
        let runner = Runner::new(
            tmp.path(),
            vec!["rustc".into()],
            Duration::from_secs(60),
            toolchain_profile(tmp.path()),
        )
        .expect("runner");
        let err = runner
            .tool_with_env(
                &sv(&["rustc", "-V"]),
                runner.tool_profile.as_deref(),
                &[(
                    "RUSTUP_TOOLCHAIN",
                    std::ffi::OsStr::new("ruharness-no-such-toolchain"),
                )],
            )
            .expect_err("no such toolchain");
        assert_eq!(
            err.to_string(),
            "the Rust toolchain `ruharness-no-such-toolchain` the harness pins its builds to is \
             not installed, and the harness never installs one: install it yourself with \
             `rustup toolchain install ruharness-no-such-toolchain`, or run the harness under a \
             toolchain you have"
        );
    }

    #[test]
    fn a_childs_path_keeps_absolute_entries_outside_the_project_only() {
        let tmp = crate::testutil::TempDir::new("child-path");
        let root = tmp.path().join("project");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let link = tmp.path().join("into-project");
        std::os::unix::fs::symlink(root.join("bin"), &link).unwrap();
        let raw = format!(
            "rel/bin::/usr/bin:.:{}:{}:/bin",
            root.join("bin").display(),
            link.display()
        );
        assert_eq!(
            child_path(Some(raw.into()), &root),
            Some("/usr/bin:/bin".into())
        );
        assert_eq!(child_path(None, &root), None);
        assert_eq!(
            child_path(Some(root.join("bin").into_os_string()), &root),
            Some("/usr/bin:/bin".into()),
            "nothing left: the system's folders, never an empty PATH"
        );
    }

    /// Live: a project `cc` on the harness's `PATH` (inside the root, and
    /// reachable by an empty and a `.` entry) never runs; the system's does.
    /// `PATH` is the process's, so the body runs in a child test process.
    #[test]
    fn project_cc_child_body() {
        let Some(root) = std::env::var_os("RUHARNESS_PATH_TEST") else {
            return;
        };
        let root = PathBuf::from(root);
        let runner =
            Runner::new(&root, vec!["cc".into()], Duration::from_secs(60), None).expect("runner");
        let out = runner
            .tool(&sv(&["cc", "--version"]))
            .expect("the system's cc runs");
        println!(
            "cc-said={}",
            String::from_utf8_lossy(&out).lines().next().unwrap_or("")
        );
        let built = runner.built_in(Path::new("/usr/bin/env"), &[], None, &[], &runner.cwd);
        let env = built.expect("not interrupted").expect("env runs");
        let text = String::from_utf8_lossy(&env.stdout).into_owned();
        println!(
            "built-path={}",
            text.lines().find(|l| l.starts_with("PATH=")).unwrap_or("")
        );
        std::process::exit(0);
    }

    #[test]
    fn a_project_cc_on_the_path_never_runs() {
        let tmp = crate::testutil::TempDir::new("project-cc");
        let root = tmp.path().to_path_buf();
        let marker = root.join("project-cc-ran");
        let fake = format!("#!/bin/sh\ntouch '{}'\necho fake-cc\n", marker.display());
        for dir in [root.join("bin"), root.clone()] {
            std::fs::create_dir_all(&dir).unwrap();
            let cc = dir.join("cc");
            std::fs::write(&cc, &fake).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&cc, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!("{}::.:/usr/bin:/bin", root.join("bin").display());
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "exec::tests::project_cc_child_body",
                "--nocapture",
                "--test-threads=1",
            ])
            .current_dir(&root)
            .env("PATH", &path)
            .env("RUHARNESS_PATH_TEST", &root)
            .output()
            .expect("re-exec the test binary");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!marker.exists(), "the project's cc ran: {stdout}");
        assert!(!stdout.contains("cc-said=fake-cc"), "{stdout}");
        assert!(stdout.contains("cc-said="), "{stdout}");
        assert!(stdout.contains("built-path=PATH=/usr/bin:/bin"), "{stdout}");
    }

    /// The work folder is made at each run and refused when it is a link
    /// (or passes through one), or lies in a temporary folder.
    #[test]
    fn the_work_folder_is_refused_when_it_is_a_link() {
        let tmp = crate::testutil::TempDir::new("work-link");
        let real = tmp.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = tmp.path().join("work");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let home = tmp.path();
        let err = make_work_dir(&link, home).expect_err("a link").to_string();
        assert!(err.contains("is a link or passes through one"), "{err}");
        let through = tmp.path().join("cache-link");
        std::os::unix::fs::symlink(&real, &through).unwrap();
        let err = make_work_dir(&through.join("ruharness/work"), home)
            .expect_err("through a link")
            .to_string();
        assert!(err.contains("is a link or passes through one"), "{err}");
        // A real folder is made, and made again when it is gone.
        let fresh = tmp.path().join("caches/ruharness/work");
        assert_eq!(make_work_dir(&fresh, home).unwrap(), fresh);
        // What it lies in is the harness's cache folder, private as it is for
        // everything else that is kept there.
        let cache = std::fs::metadata(fresh.parent().unwrap()).unwrap();
        let mode = std::os::unix::fs::MetadataExt::mode(&cache);
        assert_eq!(mode & 0o777, 0o700);
        std::fs::remove_dir(&fresh).unwrap();
        assert_eq!(make_work_dir(&fresh, home).unwrap(), fresh);
        // Never in a temporary folder.
        let home = Path::new("/Users/u");
        for dir in [
            "/private/tmp/u/Library/Caches/ruharness/work",
            "/private/var/folders/xy/T/ruharness/work",
        ] {
            let err = work_dir_at(Path::new(dir), home, None)
                .expect_err(dir)
                .to_string();
            assert!(err.contains("lies in a temporary folder"), "{err}");
        }
        let err = work_dir_at(
            Path::new("/Volumes/scratch/ruharness/work"),
            home,
            Some(Path::new("/Volumes/scratch")),
        )
        .expect_err("under TMPDIR")
        .to_string();
        assert!(err.contains("lies in a temporary folder"), "{err}");
        // Production's: under the home folder, a real folder, every run.
        let work = work_dir().expect("the work folder");
        assert!(work.ends_with("ruharness/work"), "{}", work.display());
        assert!(std::fs::symlink_metadata(&work).unwrap().is_dir());
    }

    /// Every tool child starts in the work folder; a built program keeps
    /// the folder its run asks for (the runner's `cwd`).
    #[test]
    fn tools_start_in_the_work_folder_and_built_programs_where_asked() {
        let tmp = crate::testutil::TempDir::new("cwds");
        let r = Runner::new(tmp.path(), vec!["sh".into()], Duration::from_secs(20), None)
            .expect("runner");
        let out = r.tool(&sv(&["sh", "-c", "pwd -P"])).expect("sh runs");
        assert_eq!(
            String::from_utf8_lossy(&out).trim(),
            r.work.to_str().unwrap()
        );
        assert_eq!(r.work, work_dir().unwrap());
        let out = built(&r, "/bin/pwd", &["-P"]).expect("pwd runs");
        assert_eq!(
            String::from_utf8_lossy(&out).trim(),
            tmp.path().to_str().unwrap()
        );
    }

    #[test]
    fn spawn_failure_of_a_built_binary_is_a_run_failure() {
        let failure = built(
            &runner(Duration::from_secs(5)),
            "/nonexistent/ruharness-bin",
            &[],
        )
        .expect_err("cannot spawn");
        assert!(failure.to_string().contains("spawning"), "{failure}");
        // Said of a Rust that varies, it is told apart from a run that ended.
        let said = |example: &str| {
            let words = crate::repeat::rust_varies(false, 1, 2, 1, example);
            harness_core::verdict::says_rust_only_cut_off(&words)
        };
        let slow = RunFailure::TimedOut {
            secs: 5,
            stdout_len: 0,
            ending: String::new(),
            by_line: true,
            printed: Vec::new(),
        };
        // As this module says it when the end of a run cannot be waited for.
        let unknown = Error::Invariant(format!("{WAITING_FOR}drv`: no child"));
        let unknown = RunFailure::NotStarted(unknown.to_string());
        for cut_off in [&failure, &slow, &unknown] {
            assert!(said(&format!("candidate run failed: {cut_off}")));
            assert!(said(&format!("C-side run failed: {cut_off}")));
        }
        assert!(said(&format!("the run with the memory checker on {slow}")));
        for ended in [
            "candidate run failed: `drv` failed (signal: 9)",
            "candidate run failed: `drv` produced more than 9 bytes of output",
            "outputs differ (lens 1 vs 1): \"timed out after 5s\"",
        ] {
            assert!(!said(ended), "{ended}");
        }
    }

    /// The tool profile lets the toolchain read CARGO_HOME — except the
    /// registry credentials stored there.
    #[test]
    fn sandboxed_tools_cannot_read_cargo_credentials() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let tmp = crate::testutil::TempDir::new("creds");
        let fake_cargo_home = tmp.path().join("cargo-home");
        std::fs::create_dir_all(&fake_cargo_home).expect("fake CARGO_HOME");
        std::fs::write(
            fake_cargo_home.join("credentials.toml"),
            "token = \"s3cret\"\n",
        )
        .expect("credentials");
        std::fs::write(fake_cargo_home.join("config.toml"), "# plain config\n").expect("config");
        let mut host = sandbox::HostDirs::from_env().expect("HOME set");
        host.cargo_home = Some(fake_cargo_home.clone());
        let profile = sandbox::render_profile(&sandbox::ProfileSpec {
            host: &host,
            target_root: tmp.path(),
            write_dirs: &[],
            write_files: &[],
        })
        .expect("profile renders");
        let mut r = runner(Duration::from_secs(20));
        r.allowlist.push("cat".into());
        r.tool_profile = Some(profile);

        let creds = fake_cargo_home.join("credentials.toml");
        let err = r
            .tool(&sv(&["cat", creds.to_str().expect("utf-8")]))
            .expect_err("credentials must be unreadable");
        assert!(err.to_string().contains("Operation not permitted"), "{err}");
        let config = fake_cargo_home.join("config.toml");
        let out = r
            .tool(&sv(&["cat", config.to_str().expect("utf-8")]))
            .expect("the rest of CARGO_HOME stays readable");
        assert_eq!(String::from_utf8_lossy(&out), "# plain config\n");
    }

    /// Behavioural proof of the run profile, hermetic: the network probe
    /// targets a listener this test owns on loopback, and every denial is
    /// paired with the same action succeeding unsandboxed, so a pass can
    /// never be vacuous.
    #[test]
    fn sandbox_denies_network_home_reads_and_stray_writes() {
        if sandbox::sandbox_mode() != "sandbox-exec" {
            return;
        }
        let host = sandbox::HostDirs::from_env().expect("HOME set");
        let tmp = crate::testutil::TempDir::new("sbx");
        let own = tmp.path().canonicalize().expect("tmp");
        let open = runner(Duration::from_secs(20));
        let boxed = runner(Duration::from_secs(20));
        // The program is the only one its run may start.
        let boxed_built = |bin: &str, args: &[&str]| {
            let profile = sandbox::render_run_profile(&sandbox::RunSpec {
                host: &host,
                target_root: Path::new("/nonexistent-target"),
                bin: Path::new(bin),
                read_files: &[],
                tmpdir: &own,
            })
            .expect("profile renders");
            boxed.built_with_profile(Path::new(bin), args, Some(profile.as_str()))
        };

        // Reads under the home directory are denied. The unsandboxed control
        // lists a directory under HOME with nothing privacy-protected in it
        // (the toolchain's), never HOME itself: `ls` stats every entry, and
        // stat-ing ~/Music or a network share mounted in HOME makes macOS
        // prompt for Apple Music / network-volume access on the user's
        // machine. Without one, `ls -d` stats HOME alone.
        let probe_dir = [host.cargo_home.as_ref(), host.rustup_home.as_ref()]
            .into_iter()
            .flatten()
            .find(|dir| dir.starts_with(&host.home) && dir.is_dir())
            .cloned();
        let (flag, target) = match &probe_dir {
            Some(dir) => ("-1", dir.to_str().expect("utf-8 probe dir").to_string()),
            None => ("-d", host.home.to_str().expect("utf-8 home").to_string()),
        };
        built(&open, "/bin/ls", &[flag, &target]).expect("readable unsandboxed");
        let failure = boxed_built("/bin/ls", &[flag, &target])
            .expect_err("reads under HOME must be denied in the sandbox");
        assert!(
            failure.to_string().contains("Operation not permitted"),
            "{failure}"
        );

        // Writes are confined to the run's temp dir. The probe dir is the test binary's
        // own directory — writable, and not a temp dir on a normal checkout.
        let exe_dir = std::env::current_exe()
            .expect("test exe")
            .parent()
            .expect("exe has a parent")
            .canonicalize()
            .expect("exe dir resolves");
        let in_temp = exe_dir.starts_with("/private/tmp")
            || exe_dir.starts_with("/private/var/folders")
            || host.tmpdir.as_ref().is_some_and(|t| exe_dir.starts_with(t));
        if !in_temp {
            let probe = exe_dir.join(format!("ruharness-sbx-probe-{}", std::process::id()));
            let probe_str = probe.to_str().expect("utf-8 probe");
            let denied = boxed_built("/usr/bin/touch", &[probe_str]);
            let created = probe.exists();
            let _ = std::fs::remove_file(&probe);
            assert!(denied.is_err() && !created, "stray write was not denied");
            built(&open, "/usr/bin/touch", &[probe_str]).expect("the same write works unsandboxed");
            let _ = std::fs::remove_file(&probe);
        }
        let ok = own.join("probe");
        boxed_built("/usr/bin/touch", &[ok.to_str().expect("utf-8 temp")])
            .expect("the run's temp dir stays writable in the sandbox");
        assert!(ok.exists());

        // Network is denied — even loopback, to a port that is listening.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("addr").port().to_string();
        let nc = ["-z", "-w", "5", "127.0.0.1", port.as_str()];
        built(&open, "/usr/bin/nc", &nc).expect("loopback connect works unsandboxed");
        let failure =
            boxed_built("/usr/bin/nc", &nc).expect_err("network must be denied in the sandbox");
        assert!(
            matches!(
                failure,
                RunFailure::NotStarted(_) | RunFailure::Failed(_) | RunFailure::Exited { .. }
            ),
            "{failure}"
        );
    }
}
