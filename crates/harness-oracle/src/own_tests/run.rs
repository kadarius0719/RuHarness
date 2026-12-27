//! One confined run: the helper (`testrun.c`), its start, what it printed and
//! how it ended.

use super::log::{Log, MAX_LOG_BYTES};
use crate::exec;
use crate::live_runs::{self, LiveRun, OUTPUTS_END};
use crate::perf::build::Hashed;
use crate::perf::launcher::{built_helper, cache_root, Keeper, OneHelper};
use crate::sandbox::HostDirs;
use harness_core::error::Error;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The helper's C.
pub(crate) const TESTRUN_C: &str = concat!(
    include_str!("../send_signal.c"),
    include_str!("../run_end.c"),
    include_str!("testrun.c")
);
/// The folder of the built helper in the harness's private cache begins so,
/// the hash of its source and its compiler after it.
const HELPER_DIR: &str = "own-tests-runner-";
/// The helper, as a sentence names it.
const HELPER: Keeper = Keeper {
    program: "the small helper that runs your tests",
    cannot_keep: "the small helper that runs your tests cannot be kept there",
    folder: "the folder of the small helper that runs your tests",
    lock: "the lock of the small helper that runs your tests",
};

/// Said when neither the helper nor a second try could tell that all of a
/// run's processes are gone.
const LEFT_BEHIND: &str = "running your tests: the helper ended before it said how the run ended, \
                           and processes your tests started may still run: nothing is known of \
                           the run, and restarting the computer ends them";

/// How long after the limit the helper may take to kill what is left and
/// say so, before the harness takes over.
const HELPER_MARGIN: Duration = Duration::from_secs(60);

/// What `/bin/sh -c` runs in the confinement: each line in a shell of its
/// own, in order, the test command last; how each ended is said on descriptor
/// 3, which the lines themselves do not get. `$0` is how many lines come
/// before the test command: one of them that does not end with 0 ends it all.
///
/// The lines get the run's whole environment through this shell, so a name of
/// its own would hide the person's: each is longer than a name a suite's `env`
/// may set ([`harness_core::own_tests::MAX_NAME_BYTES`]).
const DRIVER: &str = r#"printf 'begin\n' >&3
ruharness_own_tests_number_of_this_line=0
for ruharness_own_tests_text_of_this_line do
  /bin/sh -c "$ruharness_own_tests_text_of_this_line" 3>&-
  ruharness_own_tests_code_of_this_line=$?
  printf 'line %s %s\n' "$ruharness_own_tests_number_of_this_line" "$ruharness_own_tests_code_of_this_line" >&3
  if [ "$ruharness_own_tests_number_of_this_line" -lt "$0" ] && [ "$ruharness_own_tests_code_of_this_line" -ne 0 ]; then exit 0; fi
  ruharness_own_tests_number_of_this_line=$((ruharness_own_tests_number_of_this_line+1))
done
"#;

/// The built helper, held with a shared lock while it lives.
#[derive(Debug)]
pub(crate) struct Helper {
    testrun: Hashed,
    _shared: File,
}

/// The helper, built when the cache holds none of this version. It runs
/// outside the sandbox (it is what puts a run into it), so it is built from
/// the harness's own source by a compiler that belongs to the system and that by
/// its mode only the system or an administrator's account may write, and kept
/// where no tool and no run may write ([`cache_root`]).
pub(crate) fn helper(host: &HostDirs) -> Result<Helper, Error> {
    cache_root(host, &HELPER)
        .and_then(|(root, owner)| helper_in(&root, owner))
        .map_err(|e| match e {
            Error::Interrupted => e,
            e => Error::Invariant(format!(
                "no test was run, for {} cannot be made ready: {e}. Put that right, then run this \
                 again",
                HELPER.program
            )),
        })
}

/// [`helper`] in the resolved, private cache root `root`. Of its other versions
/// the newest stays, and any that a run holds; the rest go, as perf's launchers
/// do.
fn helper_in(root: &Path, owner: u32) -> Result<Helper, Error> {
    let what = OneHelper {
        name: "testrun",
        source: TESTRUN_C,
        folder: HELPER_DIR,
        keeper: &HELPER,
    };
    let (testrun, shared) = built_helper(root, owner, &what)?;
    Ok(Helper {
        testrun,
        _shared: shared,
    })
}

/// One run.
pub(crate) struct RunSpec<'a> {
    pub helper: &'a Helper,
    /// `sandbox::render_own_tests_profile`.
    pub profile: &'a str,
    /// The run's own folder, which only this run may read, and an empty
    /// folder in the same place, which it may not: how the helper tells the
    /// run's processes from any other ([`Marks`]).
    pub folder: &'a Path,
    pub beside: &'a Path,
    /// The copy's top folder.
    pub cwd: &'a Path,
    /// The whole environment of the lines.
    pub env: &'a BTreeMap<String, String>,
    /// The lines before the test command.
    pub first: &'a [String],
    /// The test command.
    pub run: &'a str,
    pub limit: Duration,
}

/// The three paths the helper asks the system about, to tell a process of the
/// run in the folder `run` from any other (`testrun.c` says why three).
struct Marks {
    /// In the run's folder: a process of the run may read it.
    inside: PathBuf,
    /// The folder the run's folder lies in: it may not read that.
    outside: PathBuf,
    /// An empty folder beside the run's: nor that, while a program in some
    /// other sandbox that may read `inside` may read this too. It must be
    /// there: nobody "may read" what is not.
    beside: PathBuf,
}

impl Marks {
    fn of(run: &Path, beside: &Path) -> Marks {
        Marks {
            inside: run.join(super::PROGRAM_DIR),
            outside: run.parent().unwrap_or(Path::new("/Users")).to_path_buf(),
            beside: beside.to_path_buf(),
        }
    }

    /// As `testrun` takes them.
    fn args(&self) -> [&Path; 3] {
        [&self.inside, &self.outside, &self.beside]
    }
}

/// How the lines ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum End {
    /// The test command, with this code.
    Command(i32),
    /// Line `at` of `first` did not end with 0.
    First { at: usize, code: i32 },
    /// The time was up while the test command ran.
    Limit,
    /// The time was up while line `at` of `first` ran: the test command was
    /// not started.
    FirstLimit { at: usize },
    /// The confinement did not start the shell.
    NotStarted,
}

/// A run made.
#[derive(Debug)]
pub(crate) struct Ran {
    pub end: End,
    pub took: Duration,
    pub log: Vec<u8>,
    pub cut: bool,
}

/// Make one run. When it returns, every process it started is gone, or it is
/// an error that says so.
pub(crate) fn run(spec: &RunSpec<'_>) -> Result<Ran, Error> {
    let ran = run_live(spec, &|log, wait| log.recv_timeout(wait).ok());
    if exec::cancelled() {
        live_runs::wait_for_the_harness_to_end();
        return Err(Error::Interrupted);
    }
    ran
}

/// [`run`]; `hear` waits for what the run printed, so long at most, until the
/// output ended.
fn run_live(
    spec: &RunSpec<'_>,
    hear: &dyn Fn(&mpsc::Receiver<Log>, Duration) -> Option<Log>,
) -> Result<Ran, Error> {
    let internal = |what: &str, e: std::io::Error| {
        Error::Invariant(format!("running your tests: {what}: {e}"))
    };
    if spec.helper.testrun.check().is_err() {
        return Err(Error::Invariant(format!(
            "running your tests: {} changed after it was built ({}): run this again, and it is \
             built anew",
            HELPER.program,
            spec.helper.testrun.path.display()
        )));
    }
    let (ours, theirs) = UnixStream::pair().map_err(|e| internal("a socket pair", e))?;
    let limit_ms = u64::try_from(spec.limit.as_millis()).unwrap_or(u64::MAX / 4);
    let marks = Marks::of(spec.folder, spec.beside);
    let mut cmd = Command::new(&spec.helper.testrun.path);
    cmd.arg("run")
        .arg(spec.profile)
        .args(marks.args())
        .arg(limit_ms.to_string())
        .arg(spec.cwd)
        // The lines' environment is set inside the confinement: nothing of it
        // reaches the helper, which is outside.
        .args(["/usr/bin/env", "-i"])
        .args(
            spec.env
                .iter()
                .map(|(name, value)| format!("{name}={value}")),
        )
        .args(["/bin/sh", "-c", DRIVER])
        .arg(spec.first.len().to_string())
        .args(spec.first)
        .arg(spec.run)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(theirs)))
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let folders = vec![spec.folder.to_path_buf(), spec.beside.to_path_buf()];
    let mut live = LiveRun::enter(folders)?;
    let mut child = cmd
        .spawn()
        .map_err(|e| internal("starting the helper", e))?;
    live.ended = false;
    // The harness's copy of the helper's end closes with it, so the socket
    // ends when the helper does.
    drop(cmd);
    let (log_done, log_read) = mpsc::channel();
    if let Some(mut pipe) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut log = Log::new(MAX_LOG_BYTES);
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => log.push(&chunk[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = log_done.send(log);
        });
    }
    let record = record(ours, spec.limit.saturating_add(HELPER_MARGIN));
    let output_until = Instant::now() + OUTPUTS_END;
    let mut swept = true;
    if record.is_none() {
        // The helper ended, or is stuck, without its record: end it, and what
        // it would have ended.
        exec::kill_process_group(child.id());
        let _ = child.wait();
        swept = Command::new(&spec.helper.testrun.path)
            .arg("sweep")
            .args(marks.args())
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
    }
    let _ = child.wait();
    // The run is live until its output has ended, too: every process that could
    // write to it is said to be gone, so whoever holds it can only be of the run.
    let none_left = swept && record.as_deref().is_none_or(none_left);
    let log = none_left
        .then(|| {
            let wait = output_until.saturating_duration_since(Instant::now());
            hear(&log_read, wait)
        })
        .flatten();
    live.ended = log.is_some();
    drop(live);
    if !swept {
        return Err(Error::Invariant(LEFT_BEHIND.into()));
    }
    let record = record.ok_or_else(|| {
        Error::Invariant(
            "running your tests: the helper ended before it said how the run ended, so nothing \
             is known of it: run this again"
                .into(),
        )
    })?;
    let record = parse_record(&record, spec.first.len())
        .map_err(|why| Error::Invariant(format!("running your tests: {why}")))?;
    let log =
        log.ok_or_else(|| Error::Invariant("running your tests: their output did not end".into()))?;
    let (log, cut) = log.finish();
    Ok(Ran {
        end: record.0,
        took: record.1,
        log,
        cut,
    })
}

/// The helper's record, to its `end` line; `None` when there is none in
/// `limit`, or the helper ended without it. Once the harness is cancelled the
/// helper is told to stop, and still says when it has.
fn record(mut socket: UnixStream, limit: Duration) -> Option<String> {
    const MAX: usize = 4096;
    let mut until = Instant::now().checked_add(limit);
    let mut told = false;
    let mut got = Vec::new();
    let mut chunk = [0u8; 512];
    let _ = socket.set_read_timeout(Some(Duration::from_millis(50)));
    while !(got == b"end\n" || got.ends_with(b"\nend\n")) {
        if exec::cancelled() && !told {
            told = true;
            let _ = socket.shutdown(Shutdown::Write);
            until = Some(Instant::now() + live_runs::TO_END_A_RUN);
        }
        if got.len() > MAX || until.is_some_and(|until| Instant::now() >= until) {
            return None;
        }
        match socket.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => got.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return None,
        }
    }
    String::from_utf8(got).ok()
}

/// Whether the helper's record says that no process of the run is left: it said
/// so, or the run was never begun.
fn none_left(text: &str) -> bool {
    let mut lines = text.lines().rev();
    lines
        .find(|line| line.starts_with("left ") || line.starts_with("error "))
        .is_some_and(|line| line == "left 0" || line.starts_with("error "))
}

/// What `text` says of a run with `first` lines before its command, or why it
/// says nothing.
fn parse_record(text: &str, first: usize) -> Result<(End, Duration), String> {
    let mut begun = false;
    let mut codes: Vec<i32> = Vec::new();
    let (mut shell, mut ended, mut ms, mut left) = (None, None, None, None);
    let mut lost = None;
    let broken = || "the helper's record cannot be read".to_string();
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |word: &str| word.parse::<i64>().map_err(|_| broken());
        match words.as_slice() {
            ["begin"] => begun = true,
            ["line", at, code] if number(at)? == codes.len() as i64 => {
                codes.push(number(code)? as i32)
            }
            ["shell", code] => shell = Some(number(code)? as i32),
            ["ended", how] => ended = Some(how.to_string()),
            ["ms", n] => ms = Some(number(n)?),
            ["left", n] => left = Some(number(n)?),
            ["end"] => {}
            ["lost", ..] => lost = Some(line.trim_start_matches("lost ")),
            ["error", ..] => {
                return Err(format!(
                    "the helper could not make the confinement: {}",
                    line.trim_start_matches("error ")
                ))
            }
            _ => return Err(broken()),
        }
    }
    let left = left.ok_or_else(broken)?;
    if left > 0 {
        return Err(format!(
            "{left} process(es) your tests started could not be stopped: nothing is said of this \
             run, and restarting the computer ends them"
        ));
    }
    if let Some(why) = lost {
        return Err(format!(
            "how they ended could not be learned ({why}), so nothing is said of this run: run \
             this again"
        ));
    }
    let (Some(shell), Some(ended), Some(ms)) = (shell, ended, ms) else {
        return Err(broken());
    };
    let by_itself = match ended.as_str() {
        "by-itself" => true,
        "limit" => false,
        _ => return Err("the run was stopped from outside: run this again".to_string()),
    };
    // The lines that ended are said as they ended, also when the time was up
    // just after; the time is charged to the line that was running.
    let failed = codes.iter().take(first).position(|code| *code != 0);
    let end = match (codes.get(first), failed) {
        _ if !begun => End::NotStarted,
        (Some(code), _) => End::Command(*code),
        (None, Some(at)) => End::First {
            at,
            code: codes[at],
        },
        (None, None) if !by_itself && codes.len() == first => End::Limit,
        (None, None) if !by_itself => End::FirstLimit { at: codes.len() },
        // The shell itself was ended (a test may kill its parents): the line
        // it was running did not end with 0.
        (None, None) if shell != 0 && codes.len() == first => End::Command(shell),
        (None, None) if shell != 0 => End::First {
            at: codes.len(),
            code: shell,
        },
        (None, None) => return Err(broken()),
    };
    Ok((end, Duration::from_millis(ms.max(0) as u64)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf::launcher::private_dir;
    use crate::sandbox::{render_own_tests_profile, OwnTestsSpec, ACTS_REFUSED};
    use crate::testutil::TempDir;
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;

    /// The helper, built in a private cache root of the test's own.
    fn test_helper(tmp: &TempDir) -> (Helper, PathBuf) {
        let root = tmp.path().join("cache");
        let owner = std::fs::metadata(tmp.path()).expect("meta").uid();
        private_dir(&root, owner, &HELPER).expect("private root");
        (helper_in(&root, owner).expect("the helper"), root)
    }

    /// A `sleep` in the sandbox `profile`, once it is in it.
    fn asleep(profile: &str) -> std::process::Child {
        let mut child = Command::new("/usr/bin/sandbox-exec")
            .args(["-p", profile, "/bin/sh", "-c", "echo in; exec sleep 600"])
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .expect("starts");
        let mut said = [0u8; 3];
        let out = child.stdout.as_mut().expect("piped");
        out.read_exact(&mut said).expect("it says so");
        assert_eq!(&said, b"in\n");
        child
    }

    /// A program of the person's in some other sandbox, which may read what
    /// lies in the temporary folder but not that folder itself, is not the
    /// run's; what is in the run's own sandbox is.
    #[test]
    fn a_program_in_another_sandbox_is_not_taken_for_the_run() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-marks");
        let (helper, _) = test_helper(&tmp);
        // Both folders are the test's own: no other program's rules name them.
        let above = tmp.path().join("above");
        let (folder, beside) = (above.join("r1"), above.join("beside"));
        std::fs::create_dir_all(folder.join(super::super::PROGRAM_DIR)).expect("folders");
        std::fs::create_dir(&beside).expect("folder");
        let host = HostDirs::from_env().expect("HOME is set");
        let ours = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: &tmp.path().join("project"),
            run: &folder,
        })
        .expect("renders");
        // Nothing runs when the neighbour is not there to ask about.
        let made = run(&RunSpec {
            helper: &helper,
            profile: &ours,
            folder: &folder,
            beside: &above.join("not-there"),
            cwd: &folder,
            env: &BTreeMap::new(),
            first: &[],
            run: "true",
            limit: Duration::from_secs(60),
        });
        assert_eq!(
            made.expect_err("refused").to_string(),
            "running your tests: the helper could not make the confinement: the empty folder \
             beside the run's cannot be read"
        );
        let theirs = format!(
            "(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* \
             (literal \"/dev/null\"))(deny file-read-data (literal \"{}\"))",
            above.display()
        );
        let (mut ours, mut theirs) = (asleep(&ours), asleep(&theirs));
        let marks = Marks::of(&folder, &beside);
        let swept = Command::new(&helper.testrun.path)
            .arg("sweep")
            .args(marks.args())
            .stdin(Stdio::null())
            .status()
            .expect("starts");
        // Both are this test's own children: ended here, whatever was found.
        let theirs_before = theirs.try_wait().expect("asked");
        let _ = (theirs.kill(), theirs.wait());
        let ours_before = ours.try_wait().expect("asked");
        let _ = (ours.kill(), ours.wait());
        assert!(swept.success());
        assert_eq!(theirs_before, None, "the other program was killed");
        assert!(ours_before.is_some(), "the run's own was left");
    }

    /// Told to stop before its command has begun: the command, not yet in a
    /// group nor in the confinement, is ended all the same. No luck is needed:
    /// the harness's end of the socket is closed from the start, so the helper
    /// is told at its first look, and in this build of it the command begins
    /// two seconds late, long after the sweep found nothing.
    #[test]
    fn a_run_told_to_stop_as_it_starts_does_not_run_on() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-stop");
        let late = tmp.path().join("testrun");
        let source = tmp.path().join("testrun.c");
        std::fs::write(&source, TESTRUN_C).expect("written");
        let built = Command::new("/usr/bin/cc")
            .args(["-DTESTRUN_LATE_MS=2000", "-o"])
            .arg(&late)
            .arg(&source)
            .status();
        assert!(built.expect("cc").success());
        let (folder, beside) = (tmp.path().join("r1"), tmp.path().join("beside"));
        for dir in [super::super::PROGRAM_DIR, "project", "home", "tmp"] {
            std::fs::create_dir_all(folder.join(dir)).expect("folders");
        }
        std::fs::create_dir(&beside).expect("folder");
        let host = HostDirs::from_env().expect("HOME is set");
        let profile = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: &tmp.path().join("outside"),
            run: &folder,
        })
        .expect("renders");
        let (ours, theirs) = UnixStream::pair().expect("a socket pair");
        drop(ours);
        let ended = Command::new(&late)
            .arg("run")
            .arg(&profile)
            .args(Marks::of(&folder, &beside).args())
            .arg("120000")
            .arg(folder.join("project"))
            .args(["/bin/sh", "-c", "echo ran > ran"])
            .stdin(Stdio::from(std::os::fd::OwnedFd::from(theirs)))
            .stdout(Stdio::null())
            .status()
            .expect("starts");
        assert_eq!(ended.code(), Some(0), "the proof held, and a run was begun");
        assert!(!folder.join("project/ran").exists(), "the command ran on");
    }

    /// What a run's command is told of its children's end: 0 is the system's own
    /// way, 1 that they are not kept.
    const KEPT: &str = r#"
        #include <signal.h>
        #include <stdio.h>
        int main(void) {
          struct sigaction now;
          sigaction(SIGCHLD, 0, &now);
          printf("children: %d\n", now.sa_handler == SIG_IGN);
          return 3;
        }
    "#;

    /// Where the system does not give the end of a run's shell, nothing is said
    /// of the run: here the helper's children are not kept for it, from its
    /// proof on, when they end. What the run left is ended all the same. And
    /// whoever started the harness so that children are not kept changes
    /// nothing: the helper keeps its own, and the command is told what it
    /// always was.
    #[test]
    fn an_end_that_is_not_learned_is_an_error() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-unkept");
        let (helper, _) = test_helper(&tmp);
        let build = |name: &str, source: &str, at: &Path| {
            let (c, bin) = (tmp.path().join(format!("{name}.c")), at.join(name));
            std::fs::write(&c, source).expect("written");
            let built = Command::new("/usr/bin/cc")
                .arg("-o")
                .arg(&bin)
                .arg(&c)
                .status();
            assert!(built.expect("cc").success());
            bin
        };
        let with = |testrun: &Path| Helper {
            testrun: Hashed::new(testrun).expect("hashed"),
            _shared: File::open(testrun).expect("opened"),
        };
        let (folder, beside) = (tmp.path().join("r1"), tmp.path().join("beside"));
        let project = folder.join("project");
        for dir in [super::super::PROGRAM_DIR, "project", "home", "tmp"] {
            std::fs::create_dir_all(folder.join(dir)).expect("folders");
        }
        std::fs::create_dir(&beside).expect("folder");
        build("kept", KEPT, &project);
        let host = HostDirs::from_env().expect("HOME is set");
        let profile = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: &tmp.path().join("outside"),
            run: &folder,
        })
        .expect("renders");
        let made = |helper: &Helper, line: &str| {
            run(&RunSpec {
                helper,
                profile: &profile,
                folder: &folder,
                beside: &beside,
                cwd: &project,
                env: &BTreeMap::new(),
                first: &[],
                run: line,
                limit: Duration::from_secs(60),
            })
            .map(|ran| (ran.end, String::from_utf8_lossy(&ran.log).into_owned()))
            .map_err(|e| e.to_string())
        };
        let as_ever = Ok((End::Command(3), "children: 0\n".to_string()));
        assert_eq!(made(&helper, "./kept"), as_ever);

        let proved = "  if (pipe(status) != 0) return fail(\"pipe\");";
        assert_eq!(TESTRUN_C.matches(proved).count(), 1);
        let source = TESTRUN_C.replace(proved, &format!("  signal(SIGCHLD, SIG_IGN);\n{proved}"));
        let unkept = build("testrun", &source, tmp.path());
        // What the command leaves holds this pipe, as the command does.
        let gone = project.join("gone");
        let pipe = Command::new("/usr/bin/mkfifo").arg(&gone).status();
        assert!(pipe.expect("mkfifo starts").success());
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut gone = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(gone)
            .expect("the pipe");
        assert_eq!(
            made(
                &with(&unkept),
                "exec 9>gone; echo in >&9; sleep 600 & ./kept"
            ),
            Err(
                "running your tests: how they ended could not be learned (No child processes), \
                 so nothing is said of this run: run this again"
                    .to_string()
            )
        );

        let mut said = Vec::new();
        assert!(gone.read_to_end(&mut said).is_ok(), "a process is left");
        assert_eq!(said, b"in\n", "it had the pipe");

        let script = tmp.path().join("unkept");
        let real = helper.testrun.path.display();
        let text = format!("#!/bin/sh\ntrap '' CHLD\nexec '{real}' \"$@\"\n");
        std::fs::write(&script, text).expect("written");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).expect("mode");
        assert_eq!(made(&with(&script), "./kept"), as_ever);
    }

    /// A helper that ends without its record: when a second search says that none
    /// of the run is left its two folders may go, and when it cannot, both stay.
    #[test]
    fn a_run_not_known_to_have_ended_keeps_its_folders() {
        let tmp = TempDir::new("own-tests-kept");
        for (name, code) in [("found-none", 0), ("could-not", 1)] {
            let helper = tmp.path().join(name);
            let text = format!("#!/bin/sh\n[ \"$1\" = sweep ] && exit {code}\nexit 9\n");
            std::fs::write(&helper, text).expect("written");
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700))
                .expect("mode");
            let helper = Helper {
                testrun: Hashed::new(&helper).expect("hashed"),
                _shared: File::open(&helper).expect("opened"),
            };
            let folders = ["run", "beside"].map(|dir| tmp.path().join(format!("{name}-{dir}")));
            for dir in &folders {
                std::fs::create_dir(dir).expect("folder");
            }
            let words = run(&RunSpec {
                helper: &helper,
                profile: "",
                folder: &folders[0],
                beside: &folders[1],
                cwd: tmp.path(),
                env: &BTreeMap::new(),
                first: &[],
                run: "true",
                limit: Duration::from_secs(60),
            })
            .expect_err("no record")
            .to_string();
            assert_eq!(words.contains("may still run"), code == 1, "{words}");
            for dir in &folders {
                assert_eq!(live_runs::may_be_written_in(dir), code == 1, "{name}");
                crate::featuremap::drop_live_dir(dir);
                assert_eq!(dir.exists(), code == 1, "{name}");
            }
            if code == 1 {
                live_runs::let_go(&folders);
            }
        }
    }

    /// The helper says that all are gone, and something holds the run's output
    /// open: until it ends the run is live and its two folders are kept, and when
    /// it does not end in time, they stay. The helper here is a stand-in, and what
    /// holds the output its own, which ends when this test writes to its pipe.
    #[test]
    fn a_run_is_live_until_its_output_has_ended() {
        let tmp = TempDir::new("own-tests-output");
        for ends in [true, false] {
            let [folder, beside, until, script] = ["run", "beside", "until", "helper"]
                .map(|n| tmp.path().join(format!("{n}-{ends}")));
            for dir in [&folder, &beside] {
                std::fs::create_dir(dir).expect("folder");
            }
            let made = Command::new("/usr/bin/mkfifo").arg(&until).status();
            assert!(made.expect("mkfifo starts").success());
            // Open for both, so that no end of it waits for the other.
            let mut both = std::fs::OpenOptions::new();
            let mut pipe = both.read(true).write(true).open(&until).expect("the pipe");
            let text = format!(
                "#!/bin/sh\n{{ read line; echo late; }} <'{}' &\nprintf '{}' >&0\n",
                until.display(),
                "begin\\nline 0 0\\nshell 0\\nended by-itself\\nms 5\\nleft 0\\nend\\n"
            );
            std::fs::write(&script, text).expect("written");
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))
                .expect("mode");
            let helper = Helper {
                testrun: Hashed::new(&script).expect("hashed"),
                _shared: File::open(&script).expect("opened"),
            };
            let spec = RunSpec {
                helper: &helper,
                profile: "",
                folder: &folder,
                beside: &beside,
                cwd: tmp.path(),
                env: &BTreeMap::new(),
                first: &[],
                run: "true",
                limit: Duration::from_secs(60),
            };
            let kept = || [&folder, &beside].map(|dir| live_runs::may_be_written_in(dir));
            let waited = std::cell::Cell::new(false);
            let ran = run_live(&spec, &|log, wait| {
                waited.set(true);
                assert!(wait <= OUTPUTS_END);
                // What the stop handler does with each folder, meanwhile.
                assert_eq!(kept(), [true; 2]);
                for dir in [&folder, &beside] {
                    crate::featuremap::drop_live_dir(dir);
                    assert!(dir.exists(), "{}", dir.display());
                }
                assert!(log.try_recv().is_err(), "something holds it");
                if !ends {
                    return None;
                }
                (&pipe).write_all(b"\n").expect("told");
                log.recv().ok()
            });
            assert!(waited.get());
            assert_eq!(kept(), [!ends; 2]);
            if ends {
                let ran = ran.expect("a run");
                assert_eq!((ran.end, ran.log), (End::Command(0), b"late\n".to_vec()));
            } else {
                let words = ran.expect_err("no result").to_string();
                assert_eq!(words, "running your tests: their output did not end");
                pipe.write_all(b"\n").expect("told");
                live_runs::let_go(&[folder, beside]);
            }
        }
    }

    /// A helper whose file is not as it was built is built anew, but its folder is
    /// left alone while a run holds it.
    #[test]
    fn a_changed_helper_in_use_is_not_taken_away() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-in-use");
        let (held, root) = test_helper(&tmp);
        let owner = std::fs::metadata(tmp.path()).expect("meta").uid();
        let program = held.testrun.path.clone();
        std::fs::write(&program, "other").expect("written");
        assert_eq!(
            helper_in(&root, owner).expect_err("refused").to_string(),
            "the small helper that runs your tests is in use by another run and needs building \
             anew — wait for that run to finish"
        );
        assert_eq!(std::fs::read(&program).expect("it is there"), b"other");
        drop(held);
        let anew = helper_in(&root, owner).expect("built anew");
        assert_eq!(anew.testrun.path, program);
        assert!(anew.testrun.check().is_ok());
    }

    /// Before every run the system is asked whether a process of the run may
    /// take control of another, in every kind, and nothing is run unless the
    /// answer is no. ASKED only: trying it could put macOS's password dialog on
    /// the person's screen.
    #[test]
    fn nothing_runs_when_one_process_could_take_control_of_another() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-control");
        let (helper, _) = test_helper(&tmp);
        let (folder, beside) = (tmp.path().join("r1"), tmp.path().join("beside"));
        std::fs::create_dir_all(folder.join(super::super::PROGRAM_DIR)).expect("folders");
        std::fs::create_dir(&beside).expect("folder");
        let host = HostDirs::from_env().expect("HOME is set");
        let whole = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: &tmp.path().join("project"),
            run: &folder,
        })
        .expect("renders");
        let made = |profile: &str| {
            run(&RunSpec {
                helper: &helper,
                profile,
                folder: &folder,
                beside: &beside,
                cwd: &folder,
                env: &BTreeMap::new(),
                first: &[],
                run: "echo ran",
                limit: Duration::from_secs(60),
            })
            .map(|ran| (ran.end, String::from_utf8_lossy(&ran.log).into_owned()))
            .map_err(|e| e.to_string())
        };
        assert_eq!(
            made(&whole),
            Ok((End::Command(0), "ran\n".to_string())),
            "the whole profile is proved"
        );
        for act in [
            "mach-priv-task-port",
            "mach-task-name",
            "mach-task-inspect",
            "mach-task-read",
            "mach-task-special-port-get",
            "mach-task-special-port-set",
            "mach-task-exception-port-set",
            "system-suspend-resume",
        ] {
            let rule = format!("(allow {act})\n");
            assert_eq!(
                made(&format!("{whole}{rule}")),
                Err(
                    "running your tests: the helper could not make the confinement: a program of \
                     your tests could ask for control of another one, and macOS might then ask \
                     you for your password"
                        .to_string()
                ),
                "{rule}"
            );
        }
        // A macOS that does not know a rule's name starts nothing in it.
        assert_eq!(
            made(&format!("{whole}(deny no-such-operation)\n")),
            Err(
                "running your tests: the helper could not make the confinement: the confinement \
                 did not start a program (this macOS may not know one of its rules)"
                    .to_string()
            )
        );
        // With nothing beside the run to ask about, no sweep says it is done.
        for (beside, done) in [(beside.clone(), true), (tmp.path().join("no"), false)] {
            let swept = Command::new(&helper.testrun.path)
                .arg("sweep")
                .args(Marks::of(&folder, &beside).args())
                .stdin(Stdio::null())
                .status()
                .expect("starts");
            assert_eq!(swept.success(), done, "{}", beside.display());
        }
        // A helper that is not the one that was built is not started.
        std::fs::OpenOptions::new()
            .append(true)
            .open(&helper.testrun.path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, b"x"))
            .expect("changed");
        assert_eq!(
            made(&whole),
            Err(format!(
                "running your tests: the small helper that runs your tests changed after it was \
                 built ({}): run this again, and it is built anew",
                helper.testrun.path.display()
            ))
        );
    }

    /// The system's own answer about every act the profile refuses, asked of a
    /// process in it: none is let through. A profile's version brings
    /// allowances of its own, which `(deny default)` leaves open; a later macOS
    /// may bring more. ASKED only, never tried. (What is refused but for one
    /// shape is answered "no" too: that shape is held by the pinned text.)
    #[test]
    fn the_system_says_no_to_every_act_the_profile_refuses() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-acts");
        let folder = tmp.path().join("r1");
        std::fs::create_dir(&folder).expect("folder");
        let host = HostDirs::from_env().expect("HOME is set");
        let profile = render_own_tests_profile(&OwnTestsSpec {
            host: &host,
            target_root: &tmp.path().join("project"),
            run: &folder,
        })
        .expect("renders");
        let mut held = asleep(&profile);
        // Without a filter the call takes no further argument.
        let asks = "import ctypes, sys\nc = ctypes.CDLL(None)\n\
                    quiet = ctypes.c_int.in_dll(c, 'SANDBOX_CHECK_NO_REPORT').value\n\
                    ask = lambda n: c.sandbox_check(int(sys.argv[1]), n.encode(), quiet)\n\
                    print(' '.join(n for n in sys.argv[2:] if ask(n) != 1))\n";
        let asked = Command::new("/usr/bin/python3")
            .args(["-c", asks, &held.id().to_string(), "file-read-data"])
            .args(ACTS_REFUSED.split(' '))
            .output();
        let _ = (held.kill(), held.wait());
        let asked = asked.expect("python3");
        // Reading is let through but for some folders: the question works.
        assert_eq!(
            String::from_utf8_lossy(&asked.stdout),
            "file-read-data\n",
            "{asked:?}"
        );
    }

    /// The cache is perf's too, but no refusal of this command speaks of perf.
    #[test]
    fn a_helper_that_cannot_be_kept_is_named_with_what_to_do() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-words");
        let mut host = HostDirs::from_env().expect("HOME is set");
        host.home = tmp.path().join("home");
        std::fs::create_dir(&host.home).expect("folder");
        host.perf_cache = host.home.join("Library/Caches/ruharness/perf");
        assert_eq!(
            helper(&host).expect_err("refused").to_string(),
            "no test was run, for the small helper that runs your tests cannot be made ready: \
             your home folder is inside a temporary folder, which every build tool may write — \
             the small helper that runs your tests cannot be kept there. Put that right, then \
             run this again"
        );
        let owner = std::fs::metadata(tmp.path()).expect("meta").uid();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&host.home, &link).expect("link");
        for words in [
            private_dir(&link, owner, &HELPER)
                .expect_err("a link")
                .to_string(),
            crate::perf::launcher::lock_file(&link, true, &HELPER)
                .expect_err("a folder")
                .to_string(),
        ] {
            assert!(!words.contains("perf"), "{words}");
        }
        assert_eq!(
            private_dir(&link, owner, &HELPER)
                .expect_err("a link")
                .to_string(),
            format!(
                "{}: the folder of the small helper that runs your tests must be a private \
                 folder of yours (no link)",
                link.display()
            )
        );
    }

    /// No name of the shell text is one a suite's `env` may set.
    #[test]
    fn the_shell_text_has_no_name_a_person_may_use() {
        let mut names = 0;
        for word in DRIVER.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.starts_with("ruharness") {
                assert!(
                    word.len() > harness_core::own_tests::MAX_NAME_BYTES,
                    "{word}"
                );
                names += 1;
            }
        }
        // Three names, in ten places: every `$` and every assignment is one of them, `$0`,
        // `$?` or `$((`.
        assert_eq!(names, 10, "{DRIVER}");
        let dollars = DRIVER.matches('$').count();
        let known = DRIVER.matches("$ruharness").count()
            + DRIVER.matches("$0").count()
            + DRIVER.matches("$?").count()
            + DRIVER.matches("$((").count();
        assert_eq!(dollars, known, "{DRIVER}");
    }

    /// An earlier helper goes once a newer one stands, but never one a run
    /// holds, and the newest other stays, as perf's launchers do.
    #[test]
    fn earlier_helpers_go_but_never_one_in_use() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let tmp = TempDir::new("own-tests-stale");
        let root = tmp.path().join("cache");
        let owner = std::fs::metadata(tmp.path()).expect("meta").uid();
        private_dir(&root, owner, &HELPER).expect("private root");
        let others = [
            "own-tests-runner-aaaa",
            "own-tests-runner-bbbb",
            "own-tests-runner-dddd",
            "perf-launcher-1-aaaa",
            "perf-launcher-1-bbbb",
        ];
        let start = std::time::SystemTime::now() - Duration::from_secs(3600);
        for (i, name) in others.iter().enumerate() {
            let dir = root.join(name);
            std::fs::create_dir(&dir).expect("folder");
            std::fs::write(dir.join(".lock"), "").expect("lock");
            File::open(&dir)
                .and_then(|f| f.set_modified(start + Duration::from_secs(60 * i as u64)))
                .expect("mtime");
        }
        let left = |name: &str| root.join(name).exists();
        let held = File::open(root.join("own-tests-runner-aaaa/.lock")).expect("open");
        held.lock_shared().expect("a run holds it");
        // Built, the others looked at.
        let (helper, _) = test_helper(&tmp);
        assert!(!left("own-tests-runner-bbbb"), "removed");
        for kept in ["own-tests-runner-aaaa", "own-tests-runner-dddd"] {
            assert!(left(kept), "{kept} is kept");
        }
        // Found this time, and the lock of the oldest is free.
        drop(held);
        let (again, _) = test_helper(&tmp);
        assert_eq!(again.testrun.path, helper.testrun.path);
        assert!(!left("own-tests-runner-aaaa"), "removed once free");
        assert!(left("own-tests-runner-dddd"), "the newest other is kept");
        assert!(left("perf-launcher-1-aaaa") && left("perf-launcher-1-bbbb"));
        assert!(helper.testrun.path.is_file());
    }

    #[test]
    fn a_record_is_read_strictly_and_never_as_a_pass_it_does_not_hold() {
        let tail = |how: &str, shell: i32, left: i32| {
            format!("shell {shell}\nended {how}\nms 1500\nleft {left}\nend\n")
        };
        let took = Duration::from_millis(1500);
        for (said, how, shell, end) in [
            (
                "begin\nline 0 0\nline 1 0\n",
                "by-itself",
                0,
                End::Command(0),
            ),
            (
                "begin\nline 0 0\nline 1 7\n",
                "by-itself",
                0,
                End::Command(7),
            ),
            (
                "begin\nline 0 2\n",
                "by-itself",
                0,
                End::First { at: 0, code: 2 },
            ),
            // The shell was killed while the command, or the line, ran.
            ("begin\nline 0 0\n", "by-itself", 137, End::Command(137)),
            ("begin\n", "by-itself", 137, End::First { at: 0, code: 137 }),
            ("", "by-itself", 71, End::NotStarted),
            // The time is charged to the line it ran out in.
            ("begin\nline 0 0\n", "limit", 137, End::Limit),
            ("begin\n", "limit", 137, End::FirstLimit { at: 0 }),
            ("", "limit", 137, End::NotStarted),
            // A line that had ended by then is said as it ended.
            ("begin\nline 0 0\nline 1 7\n", "limit", 137, End::Command(7)),
            (
                "begin\nline 0 2\n",
                "limit",
                137,
                End::First { at: 0, code: 2 },
            ),
        ] {
            let text = format!("{said}{}", tail(how, shell, 0));
            assert_eq!(parse_record(&text, 1), Ok((end, took)), "{text}");
        }
        for (text, why) in [
            (
                format!("begin\nline 0 0\n{}", tail("by-itself", 0, 0)),
                "the helper's record cannot be read",
            ),
            (
                format!("begin\nline 1 0\n{}", tail("by-itself", 0, 0)),
                "the helper's record cannot be read",
            ),
            (
                "begin\nline 0 0\nend\n".to_string(),
                "the helper's record cannot be read",
            ),
            (
                format!("begin\nline 0 0\nline 1 0\n{}", tail("stopped", 0, 0)),
                "the run was stopped from outside: run this again",
            ),
            (
                format!("begin\nline 0 0\nline 1 0\n{}", tail("by-itself", 0, 2)),
                "2 process(es) your tests started could not be stopped: nothing is said of this \
                 run, and restarting the computer ends them",
            ),
            (
                "lost No child processes\nleft 0\nend\n".to_string(),
                "how they ended could not be learned (No child processes), so nothing is said of \
                 this run: run this again",
            ),
            (
                "lost No child processes\nend\n".to_string(),
                "the helper's record cannot be read",
            ),
            (
                "error a process of the run was not found, or not killed\nend\n".to_string(),
                "the helper could not make the confinement: a process of the run was not found, \
                 or not killed",
            ),
        ] {
            assert_eq!(parse_record(&text, 1), Err(why.to_string()), "{text}");
        }
        for (text, none) in [
            ("begin\nline 0 0\nleft 0\nend\n", true),
            ("lost No child processes\nleft 0\nend\n", true),
            ("error fork: no more\nend\n", true),
            ("begin\nleft 2\nend\n", false),
            ("begin\nend\n", false),
        ] {
            assert_eq!(none_left(text), none, "{text}");
        }
    }
}
