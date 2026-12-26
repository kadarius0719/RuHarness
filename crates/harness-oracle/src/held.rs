//! A run of a program that may make a second process: a piece's test program
//! (the run profile), the scorer's runner (the score profile), and the build of
//! the scorer, in which code of the crates it is made of runs (their build
//! scripts and procedural macros; the scorer build's profile). It is started by a
//! launcher of the harness's own (`heldrun.c`), whose end is the run's end: by
//! then every process of the run was ended, and only then the harness reads on,
//! looks at the run's folder and removes it (docs/SCHEMAS.md, "The confinements
//! of what the harness runs").
//!
//! The launcher tells a process of the run from any other by three questions
//! to the system (`testrun.c` says why three): whether it may read an empty
//! folder made for this run, the person's home folder, and an empty folder
//! beside the first. The answers of the run are "yes, no, no". Two lines that
//! this module adds to whatever profile it is given say so ([`Fence::new`]), so
//! one way holds for the three, though the run profile allows only what it names
//! and the two others refuse only what they name. The run's own folder would not
//! do for the first question: the run may take it away, and nobody "may read"
//! what is not there. These two it may not write.

use crate::exec::{self, drain, take, ChildEnd, ChildOutput};
use crate::live_runs::{self, LiveRun, OUTPUTS_END};
use crate::perf::build::Hashed;
use crate::perf::launcher::{built_helper, cache_root, Keeper, OneHelper};
use crate::sandbox::{self, HostDirs};
use harness_core::error::Error;
use harness_core::verdict::SPAWNING;
use std::fs::File;
use std::io::Read;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// The launcher's C.
pub(crate) const HELDRUN_C: &str = concat!(
    include_str!("send_signal.c"),
    include_str!("run_end.c"),
    include_str!("heldrun.c")
);

/// The launcher, as a sentence names it.
const KEEPER: Keeper = Keeper {
    program: "the small helper that runs test programs",
    cannot_keep: "the small helper that runs test programs cannot be kept there",
    folder: "the folder of the small helper that runs test programs",
    lock: "the lock of the small helper that runs test programs",
};

/// How long the launcher may take to start a program, and to end what it left
/// and say so: then it is taken for stuck.
const PATIENCE: Duration = live_runs::TO_END_A_RUN;

/// How often the harness looks at the clock and at how much was printed.
const LOOK: Duration = Duration::from_millis(50);

/// The built launcher, held with a shared lock while it lives.
#[derive(Debug)]
pub(crate) struct Launcher {
    program: Hashed,
    _shared: Option<File>,
}

/// The launchers of this process, by the cache folder they lie in: one, but
/// for the harness's own tests.
static LAUNCHERS: Mutex<Vec<(PathBuf, Arc<Launcher>)>> = Mutex::new(Vec::new());

/// The launcher, built when the cache holds none of this version. There is no
/// other way to run such a program: without it, nothing is run.
fn launcher(host: &HostDirs, what: What) -> Result<Arc<Launcher>, Error> {
    let mut known = LAUNCHERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, launcher)) = known.iter().find(|(at, _)| *at == host.perf_cache) {
        return Ok(Arc::clone(launcher));
    }
    let (program, shared) = cache_root(host, &KEEPER)
        .and_then(|(root, owner)| {
            let what = OneHelper {
                name: "heldrun",
                source: HELDRUN_C,
                folder: "held-runner-",
                keeper: &KEEPER,
            };
            built_helper(&root, owner, &what)
        })
        .map_err(|e| match e {
            Error::Interrupted => e,
            e => Error::Invariant(format!(
                "{}, for {} cannot be made ready: {e}. Put that right, then run this again",
                what.not_done(),
                KEEPER.program
            )),
        })?;
    let launcher = Arc::new(Launcher {
        program,
        _shared: Some(shared),
    });
    known.push((host.perf_cache.clone(), Arc::clone(&launcher)));
    Ok(launcher)
}

/// The folder of one run's two marks, `mine` and `beside`, both empty; removed
/// with the run, and left where the run's own folder is ([`live_runs`]).
#[derive(Debug)]
struct Marks(PathBuf);

impl Marks {
    fn make() -> Result<Marks, Error> {
        let marks = Marks(crate::featuremap::fresh_live_dir(
            "ruharness-marks-",
            "one run",
        )?);
        for dir in [marks.mine(), marks.beside()] {
            std::fs::create_dir(&dir).map_err(|e| Error::io(&dir, e))?;
        }
        Ok(marks)
    }

    /// A process of the run may read it, and none of another run.
    fn mine(&self) -> PathBuf {
        self.0.join("mine")
    }

    /// No process of a run may read it.
    fn beside(&self) -> PathBuf {
        self.0.join("beside")
    }
}

impl Drop for Marks {
    fn drop(&mut self) {
        crate::featuremap::drop_live_dir(&self.0);
    }
}

/// An error when the folder in which the marks of a run are made, the harness's
/// temporary one, lies in one of `folders`, which the run may write or the
/// harness empties for it: the run could write its own marks, and a folder of
/// the person's could go with what the harness removes. To be asked before
/// anything is removed, made or started.
pub(crate) fn marks_lie_outside(what: What, folders: &[&Path]) -> Result<(), Error> {
    // Where there is none, making the marks says so.
    match std::env::temp_dir().canonicalize() {
        Ok(tmp) => lies_outside(what, &tmp, folders),
        Err(_) => Ok(()),
    }
}

/// Whether `tmp`, whose path holds no link, lies in none of `folders`. Told by
/// the folders themselves: one may have two spellings, and a link in the place
/// of one is not what it leads to.
fn lies_outside(what: What, tmp: &Path, folders: &[&Path]) -> Result<(), Error> {
    let above: Vec<_> = (tmp.ancestors())
        .filter_map(|at| std::fs::symlink_metadata(at).ok())
        .collect();
    for folder in folders {
        let holds = |meta| above.iter().any(|at| crate::confine::same_inode(at, &meta));
        if tmp.starts_with(folder) || std::fs::symlink_metadata(folder).is_ok_and(holds) {
            return Err(Error::Invariant(format!(
                "{}: the temporary folder {} lies in {}, which the run may write or the \
                 harness empties for it. Set TMPDIR to a folder outside {}, then run this again",
                what.not_done(),
                tmp.display(),
                folder.display(),
                folder.display()
            )));
        }
    }
    Ok(())
}

/// What runs in a fence, as the harness's errors say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    /// A piece's test program, or the scorer's runner.
    TestProgram,
    /// The build of the benchmark's scorer.
    ScorerBuild,
}

impl What {
    /// How the harness's words begin when the launcher did not do its part.
    fn running(self) -> &'static str {
        match self {
            What::TestProgram => "running a test program: ",
            What::ScorerBuild => "building the benchmark's scorer: ",
        }
    }

    fn not_done(self) -> &'static str {
        match self {
            What::TestProgram => "no test program was run",
            What::ScorerBuild => "the benchmark's scorer was not built",
        }
    }

    /// Said when processes of the run may be there still.
    fn may_be_alive(self) -> &'static str {
        match self {
            What::TestProgram => {
                "processes the program started may still be running, so nothing is said of this \
                 run and its folder is left as it is; restarting the computer ends them"
            }
            What::ScorerBuild => {
                "processes the build started may still be running, so what was built is not used \
                 by this command, and the folders it could write are left as they are; restart the computer, which \
                 ends them, before you run this again"
            }
        }
    }
}

/// The confinement of one run, and how its processes are told from others.
#[derive(Debug)]
pub(crate) struct Fence {
    launcher: Arc<Launcher>,
    what: What,
    /// What it was given, and two lines more.
    profile: String,
    /// The run's own folder: the only place it may write, but for `also`. It is
    /// new for this run, and goes with it.
    folder: PathBuf,
    /// The folders beside it that the run may write and the harness keeps from
    /// one run to the next: of the scorer's build the target folder and the
    /// cargo home, of any other none.
    also: Vec<PathBuf>,
    /// The person's home folder: a process of the run may not read it, in any of
    /// the three profiles, and a process in no sandbox may.
    home: PathBuf,
    marks: Marks,
}

impl Fence {
    /// `profile`, rendered for a run in `folder`, with two lines more: one
    /// empty folder that it may read, and one that it may not.
    pub(crate) fn new(profile: String, host: &HostDirs, folder: &Path) -> Result<Fence, Error> {
        Fence::around(What::TestProgram, profile, host, folder, &[])
    }

    /// [`Fence::new`] for a build of the benchmark's scorer, `profile` being
    /// [`sandbox::render_scorer_build_profile`]'s: `folder` is the build's own
    /// temporary folder, and it may write the folders `also` too.
    pub(crate) fn for_scorer_build(
        profile: String,
        host: &HostDirs,
        folder: &Path,
        also: &[PathBuf],
    ) -> Result<Fence, Error> {
        Fence::around(What::ScorerBuild, profile, host, folder, also)
    }

    fn around(
        what: What,
        mut profile: String,
        host: &HostDirs,
        folder: &Path,
        also: &[PathBuf],
    ) -> Result<Fence, Error> {
        let mut writes: Vec<&Path> = also.iter().map(PathBuf::as_path).collect();
        if let Ok(folder) = folder.canonicalize() {
            lies_outside(what, &folder, &writes)?;
        }
        writes.push(folder);
        marks_lie_outside(what, &writes)?;
        let launcher = launcher(host, what)?;
        let marks = Marks::make().map_err(|e| match e {
            Error::Interrupted => e,
            e => Error::Invariant(format!(
                "{}the two empty folders beside the run's cannot be made: {e}; nothing was run",
                what.running()
            )),
        })?;
        profile.push_str(&format!(
            "(allow file-read-data (literal {}))\n(deny file-read-data (literal {}))\n",
            sandbox::sbpl_string(&marks.mine())?,
            sandbox::sbpl_string(&marks.beside())?
        ));
        Ok(Fence {
            launcher,
            what,
            profile,
            folder: folder.to_path_buf(),
            also: also.to_vec(),
            home: host.home.clone(),
            marks,
        })
    }

    /// The run's own folder.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// What stays while a process of the run may be alive: every folder it may
    /// write, and the marks by which it is known.
    pub(crate) fn folders(&self) -> Vec<PathBuf> {
        let mut folders = vec![self.folder.clone(), self.marks.0.clone()];
        folders.extend(self.also.iter().cloned());
        folders
    }

    /// What is asked about, as the launcher takes it.
    fn marks(&self) -> [PathBuf; 3] {
        [self.marks.mine(), self.home.clone(), self.marks.beside()]
    }

    /// What the rules of the launcher's witness are more than the run's: the
    /// launcher's own program may start there, for which it must be seen that
    /// it is there; it may not be read. The program under test is never given
    /// this line.
    fn witness(&self) -> Result<String, Error> {
        Ok(format!(
            "(allow process-exec* file-test-existence (literal {}))\n",
            sandbox::sbpl_string(&self.launcher.program.path)?
        ))
    }

    /// The command that runs `argv` in this confinement: the launcher's.
    pub(crate) fn command(&self, argv: &[String]) -> Result<Vec<String>, Error> {
        let mut out = vec![crate::path_str(&self.launcher.program.path)?.to_string()];
        out.push("run".to_string());
        for mark in self.marks() {
            out.push(crate::path_str(&mark)?.to_string());
        }
        out.push(self.witness()?);
        out.extend(sandbox::wrap(&self.profile, argv));
        Ok(out)
    }
}

/// How many runs are live now.
pub(crate) fn live() -> usize {
    LIVE.load(Ordering::SeqCst)
}

static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A run's entry in the count of live ones here, and beside the runs of a
/// project's own tests ([`LiveRun`]), for which a signal to the harness waits:
/// such a run ends itself, all its processes with it, once the harness is
/// cancelled.
struct Going(LiveRun);

impl Going {
    fn enter(fence: &Fence) -> Result<Going, Error> {
        let run = LiveRun::enter(fence.folders())?;
        LIVE.fetch_add(1, Ordering::SeqCst);
        Ok(Going(run))
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What the launcher said of a run that it ended. (What is not the status is
/// read by the tests alone.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Record {
    /// How the program ended, as `waitpid` gives it.
    pub status: i32,
    /// Whether it ever made a process.
    pub forked: bool,
    /// Whether, when it did, a process in the run's own rules was told for one
    /// of the run before any was looked for.
    pub witnessed: bool,
    /// How many lists of processes were made to find what it left.
    pub lists: u32,
}

/// How a run came out. (The record is read by the tests alone.)
#[derive(Debug)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Held {
    Ran(ChildOutput, Record),
    /// No program was started, for a reason of the computer's.
    NotStarted(String),
}

/// Make the run `cmd` ([`Fence::command`], its folder and its environment set,
/// by [`exec::groupless_command`])
/// and give back how the program ended, as [`exec::run_with_timeout`] would.
/// When this returns no process of the run is alive, or it is an error that
/// says that some may be. `shown` is the program's own command line.
pub(crate) fn run(
    fence: &Fence,
    cmd: Command,
    shown: &str,
    timeout: Duration,
    max_output: usize,
) -> Result<Held, Error> {
    let patience = (PATIENCE, OUTPUTS_END);
    let ran = run_live(fence, cmd, shown, timeout, max_output, patience);
    // The run's own folder and its marks are said to be left when they are not
    // removed; these nobody removes now.
    for dir in fence.also.iter().filter(|_| ran.is_err()) {
        if live_runs::may_be_written_in(dir) {
            crate::clear::left_alone(dir);
        }
    }
    if exec::cancelled() {
        live_runs::wait_for_the_harness_to_end();
        return Err(Error::Interrupted);
    }
    ran
}

fn run_live(
    fence: &Fence,
    mut cmd: Command,
    shown: &str,
    timeout: Duration,
    max_output: usize,
    (patience, outputs_end): (Duration, Duration),
) -> Result<Held, Error> {
    let fault = |why: String| Error::Invariant(format!("{}{why}", fence.what.running()));
    let may_be_alive = fence.what.may_be_alive();
    if fence.launcher.program.check().is_err() {
        LAUNCHERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(_, kept)| !Arc::ptr_eq(kept, &fence.launcher));
        return Err(fault(format!(
            "{} changed after it was built ({}), so nothing was run: run this again, and it is \
             built anew",
            KEEPER.program,
            fence.launcher.program.path.display()
        )));
    }
    let mut going = Going::enter(fence)?;
    let (mut child, ours) = {
        // Under the lock, as every program is started: none that is started
        // beside this one takes an end of the socket along.
        let _live = exec::live_lock()?;
        let (ours, theirs) =
            UnixStream::pair().map_err(|e| fault(format!("a socket: {e}; nothing was run")))?;
        cmd.stdin(Stdio::from(std::os::fd::OwnedFd::from(theirs)))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        match cmd.spawn() {
            Ok(child) => (child, ours),
            Err(e) => return Ok(Held::NotStarted(format!("{SPAWNING}{shown}`: {e}"))),
        }
    };
    going.0.ended = false;
    // The harness's copy of the launcher's end closes with it, so the socket
    // ends when the launcher does.
    drop(cmd);
    let overflow = Arc::new(AtomicBool::new(false));
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let [out, err] = [(); 2].map(|()| Arc::new(Mutex::new(Vec::new())));
    if let Some(pipe) = child.stdout.take() {
        drain(pipe, &out, max_output, &overflow, done_tx.clone());
    }
    if let Some(pipe) = child.stderr.take() {
        drain(pipe, &err, max_output, &overflow, done_tx.clone());
    }
    drop(done_tx);

    let (said, stopped) = listen(ours, timeout, patience, &overflow);
    if said.is_none() {
        // It is stuck, or ended without its record: end it, and what can still
        // be found of the run. Its number is its own: it was not waited for.
        // By that number first: whatever becomes of the rest, the wait ends.
        let _ = child.kill();
        exec::kill_process_group(child.id());
        let _ = child.wait();
        let mut sweep = Command::new(&fence.launcher.program.path);
        sweep
            .arg("sweep")
            .args(fence.marks())
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Under the lock, as every program is started; waited for without it.
        let started = {
            let _live = exec::live_lock_to_end_a_run();
            sweep.spawn()
        };
        let _ = started.and_then(|mut sweep| sweep.wait());
    }
    let _ = child.wait();
    let Some(said) = said else {
        return Err(fault(format!(
            "{} ended, or did not answer in time, before it said how the run ended; {may_be_alive}",
            KEEPER.program
        )));
    };
    let record = match parse(&said) {
        Said::Record { record, ended } => {
            // Only a process of the run can hold what the launcher and the
            // program had of the outputs: whoever keeps one open is one.
            let until = Instant::now() + outputs_end;
            let ends = (0..2).all(|_| {
                let left = until.saturating_duration_since(Instant::now());
                done_rx.recv_timeout(left).is_ok()
            });
            if !ends {
                return Err(fault(format!(
                    "every process of the run was said to have ended, and something still holds \
                     the program's output open; {may_be_alive}"
                )));
            }
            going.0.ended = true;
            if !ended && stopped.is_none() {
                return Err(fault(
                    "the run was stopped from outside: run this again".to_string(),
                ));
            }
            record
        }
        Said::Unstarted(why) => {
            going.0.ended = true;
            return Ok(Held::NotStarted(format!("{SPAWNING}{shown}`: {why}")));
        }
        Said::Fault { why, alive } => {
            going.0.ended = !alive;
            let more = if alive {
                may_be_alive
            } else {
                "nothing was run"
            };
            return Err(fault(format!("{why}; {more}")));
        }
        Said::Left(n) => {
            return Err(fault(format!(
                "{n} process(es) the program started could not be ended; {may_be_alive}"
            )))
        }
        Said::Nothing => {
            return Err(fault(format!(
                "what {} said of the run cannot be read; {may_be_alive}",
                KEEPER.program
            )))
        }
    };
    let end = match stopped {
        Some(Stopped::Limit) => ChildEnd::TimedOut,
        // A reader may see too much in the very moment the program ends.
        _ if overflow.load(Ordering::SeqCst) => ChildEnd::OutputOverflow,
        _ => ChildEnd::Exited(ExitStatus::from_raw(record.status)),
    };
    let output = ChildOutput {
        end,
        stdout: take(&out),
        stderr: take(&err),
    };
    Ok(Held::Ran(output, record))
}

/// Why the harness told the launcher to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stopped {
    Limit,
    TooMuch,
    Cancelled,
}

/// Hear the launcher out to its `end` line, and tell it to stop (by closing
/// this side of the socket) at the program's limit, when it printed too much
/// or once the harness is cancelled. The limit runs from `started` to `ended`.
/// `None` when it ended without its record or took longer than `patience` over
/// its own work.
fn listen(
    mut socket: UnixStream,
    timeout: Duration,
    patience: Duration,
    overflow: &AtomicBool,
) -> (Option<String>, Option<Stopped>) {
    const MAX: usize = 4096;
    let mut got = Vec::new();
    let mut chunk = [0u8; 512];
    let mut stopped = None;
    // Whose time it is: the launcher's until `started`, the program's until
    // `ended` or a stop, then the launcher's again.
    let mut patience_ends = Some(Instant::now() + patience);
    let mut limit = None;
    let (mut started, mut ended) = (false, false);
    let has = |got: &[u8], line: &str| got.split(|b| *b == b'\n').any(|l| l == line.as_bytes());
    while !got.ends_with(b"\nend\n") {
        if !started && has(&got, "started") {
            started = true;
            patience_ends = None;
            limit = Some(Instant::now() + timeout);
        }
        if !ended && has(&got, "ended") {
            ended = true;
            limit = None;
            patience_ends.get_or_insert(Instant::now() + patience);
        }
        let now = Instant::now();
        if stopped.is_none() {
            stopped = if exec::cancelled() {
                Some(Stopped::Cancelled)
            } else if ended {
                None
            } else if overflow.load(Ordering::SeqCst) {
                Some(Stopped::TooMuch)
            } else if limit.is_some_and(|limit| now >= limit) {
                Some(Stopped::Limit)
            } else {
                None
            };
            if stopped.is_some() {
                let _ = socket.shutdown(Shutdown::Write);
                patience_ends = Some(now + patience);
                limit = None;
            }
        }
        if got.len() > MAX || patience_ends.is_some_and(|ends| now >= ends) {
            return (None, stopped);
        }
        let wait = limit.map_or(LOOK, |limit| limit.saturating_duration_since(now).min(LOOK));
        let _ = socket.set_read_timeout(Some(wait.max(Duration::from_millis(1))));
        match socket.read(&mut chunk) {
            Ok(0) => return (None, stopped),
            Ok(n) => got.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return (None, stopped),
        }
    }
    (String::from_utf8(got).ok(), stopped)
}

/// What the launcher's lines say.
#[derive(Debug, PartialEq, Eq)]
enum Said {
    Record {
        record: Record,
        ended: bool,
    },
    /// So many processes of the run could not be ended.
    Left(u32),
    Unstarted(String),
    Fault {
        why: String,
        alive: bool,
    },
    /// Nothing that can be read: never taken for a run that ended.
    Nothing,
}

fn parse(text: &str) -> Said {
    let (mut status, mut forked, mut witness) = (None, None, None);
    let (mut lists, mut left) = (None, None);
    let (mut fault, mut alive, mut ended) = (None, false, false);
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "unstarted" => return Said::Unstarted(rest.to_string()),
            "error" => fault = Some(rest.to_string()),
            "alive" => alive = true,
            "ended" => ended = true,
            "started" | "end" => {}
            "status" => status = rest.parse::<i32>().ok(),
            "forked" => forked = rest.parse::<u8>().ok().filter(|n| *n < 2),
            "witness" => witness = rest.parse::<u8>().ok().filter(|n| *n < 2),
            "lists" => lists = rest.parse::<u32>().ok(),
            "left" => left = rest.parse::<u32>().ok(),
            _ => return Said::Nothing,
        }
    }
    if let Some(why) = fault {
        return Said::Fault { why, alive };
    }
    // What a run left is known only by answers that a witness proved.
    let forked = forked.filter(|_| forked == witness);
    match (status, forked, lists, left) {
        (Some(status), Some(forked), Some(lists), Some(0)) => Said::Record {
            record: Record {
                status,
                forked: forked == 1,
                witnessed: forked == 1,
                lists,
            },
            ended,
        },
        (_, _, _, Some(n)) if n > 0 => Said::Left(n),
        _ => Said::Nothing,
    }
}

#[cfg(test)]
mod tests;
