//! One confined run: the helper (`testrun.c`), its start, what it printed and
//! how it ended.

use super::log::{Log, MAX_LOG_BYTES};
use crate::exec;
use crate::perf::build::Hashed;
use crate::perf::launcher::{cache_root, compile, find_compiler, lock_file, remove_stale};
use crate::sandbox::HostDirs;
use harness_core::error::Error;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The helper's C.
const TESTRUN_C: &str = include_str!("testrun.c");
/// The folder of the built helper in the harness's private cache begins so,
/// the hash of its source and its compiler after it.
const HELPER_DIR: &str = "own-tests-runner-";
const HASHES_FILE: &str = "hashes";
/// The helper, as a sentence names it.
const WHOSE: &str = "the small helper that runs your tests";

/// How long after the limit the helper may take to kill what is left and
/// say so, before the harness takes over.
const HELPER_MARGIN: Duration = Duration::from_secs(60);

/// What `/bin/sh -c` runs in the confinement: each line in a shell of its
/// own, in order, the test command last; how each ended is said on descriptor
/// 3, which the lines themselves do not get. `$0` is how many lines come
/// before the test command: one of them that does not end with 0 ends it all.
const DRIVER: &str = r#"printf 'begin\n' >&3
n=0
for line do
  /bin/sh -c "$line" 3>&-
  s=$?
  printf 'line %s %s\n' "$n" "$s" >&3
  if [ "$n" -lt "$0" ] && [ "$s" -ne 0 ]; then exit 0; fi
  n=$((n+1))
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
/// the harness's own source by a compiler only the system may change, and
/// kept where no tool and no run may write ([`cache_root`]).
pub(crate) fn helper(host: &HostDirs) -> Result<Helper, Error> {
    let (root, owner) = cache_root(host)
        .map_err(|e| Error::Invariant(format!("{WHOSE} cannot be kept in its folder: {e}")))?;
    helper_in(&root, owner)
}

/// [`helper`] in the resolved, private cache root `root`. Its earlier
/// versions go, as perf's launchers do ([`remove_stale`]).
fn helper_in(root: &Path, owner: u32) -> Result<Helper, Error> {
    let compiler = find_compiler()?;
    let mut framed = Vec::new();
    for part in [
        TESTRUN_C,
        &compiler.clang.to_string_lossy(),
        &compiler.sdk.to_string_lossy(),
        &compiler.version,
    ] {
        framed.extend_from_slice(&(part.len() as u64).to_le_bytes());
        framed.extend_from_slice(part.as_bytes());
    }
    let digest = harness_core::hash::bytes_hash(&framed);
    let hex = digest.trim_start_matches(harness_core::hash::HASH_PREFIX);
    let dir = root.join(format!("{HELPER_DIR}{}", &hex[..16]));
    let exclusive = lock_file(&root.join(".lock"), true)?;
    let built = std::fs::read_to_string(dir.join(HASHES_FILE))
        .ok()
        .and_then(|text| {
            let hashed = Hashed {
                path: dir.join("testrun"),
                digest: text.trim().to_string(),
            };
            hashed.check().is_ok().then_some(hashed)
        });
    let testrun = match built {
        Some(testrun) => testrun,
        None => {
            if dir.exists() {
                std::fs::remove_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
            }
            let [testrun] = compile(&dir, &compiler, owner, [("testrun", TESTRUN_C)], WHOSE)?;
            harness_core::ledger::write_atomic(&dir.join(HASHES_FILE), testrun.digest.as_bytes())?;
            testrun
        }
    };
    let shared = lock_file(&dir.join(".lock"), false)?;
    remove_stale(root, &dir, HELPER_DIR);
    drop(exclusive);
    Ok(Helper {
        testrun,
        _shared: shared,
    })
}

/// How many runs are live, and the end of one.
static LIVE_RUNS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

/// Wait until no run is live, at most as long as a run may take to end
/// itself: the signal handler's part, once the harness is cancelled (which
/// every live run sees, and none starts after). The scratch folder is removed
/// after it, when nothing writes there any more.
pub(crate) fn wait_for_live_runs() {
    let live = LIVE_RUNS.0.lock().unwrap_or_else(|e| e.into_inner());
    let _ = LIVE_RUNS
        .1
        .wait_timeout_while(live, Duration::from_secs(25), |live| *live > 0);
}

/// A live run's entry in [`LIVE_RUNS`].
struct Live;

impl Live {
    /// [`Error::Interrupted`] once cancelled; asked under the lock, so the
    /// signal handler either sees this run or ran before it.
    fn enter() -> Result<Live, Error> {
        let mut live = LIVE_RUNS.0.lock().unwrap_or_else(|e| e.into_inner());
        if exec::cancelled() {
            return Err(Error::Interrupted);
        }
        *live += 1;
        Ok(Live)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        *LIVE_RUNS.0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        LIVE_RUNS.1.notify_all();
    }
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
    /// The time was up.
    Limit,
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
    let ran = run_live(spec);
    if exec::cancelled() {
        // The signal handler removes the scratch folder and ends the process:
        // this thread must not end it first. Bounded, for a caller that has
        // no such handler.
        std::thread::sleep(Duration::from_secs(30));
        return Err(Error::Interrupted);
    }
    ran
}

fn run_live(spec: &RunSpec<'_>) -> Result<Ran, Error> {
    let internal = |what: &str, e: std::io::Error| {
        Error::Invariant(format!("running your tests: {what}: {e}"))
    };
    spec.helper.testrun.check()?;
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
    let live = Live::enter()?;
    let mut child = cmd
        .spawn()
        .map_err(|e| internal("starting the helper", e))?;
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
    if record.is_none() {
        // The helper ended, or is stuck, without its record: end it, and what
        // it would have ended.
        exec::kill_process_group(child.id());
        let _ = child.wait();
        let _ = Command::new(&spec.helper.testrun.path)
            .arg("sweep")
            .args(marks.args())
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.wait();
    drop(live);
    let record = record.ok_or_else(|| {
        Error::Invariant(
            "running your tests: the helper ended before it said how the run ended, so nothing \
             is known of it: run this again"
                .into(),
        )
    })?;
    let record = parse_record(&record, spec.first.len())
        .map_err(|why| Error::Invariant(format!("running your tests: {why}")))?;
    // Every process that could write to it is gone.
    let log = log_read
        .recv_timeout(Duration::from_secs(30))
        .map_err(|_| Error::Invariant("running your tests: their output did not end".into()))?;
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
            until = Some(Instant::now() + Duration::from_secs(15));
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

/// What `text` says of a run with `first` lines before its command, or why it
/// says nothing.
fn parse_record(text: &str, first: usize) -> Result<(End, Duration), String> {
    let mut begun = false;
    let mut codes: Vec<i32> = Vec::new();
    let (mut shell, mut ended, mut ms, mut left) = (None, None, None, None);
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
            ["error", ..] => {
                return Err(format!(
                    "the helper could not make the confinement: {}",
                    line.trim_start_matches("error ")
                ))
            }
            _ => return Err(broken()),
        }
    }
    let (Some(shell), Some(ended), Some(ms), Some(left)) = (shell, ended, ms, left) else {
        return Err(broken());
    };
    if left > 0 {
        return Err(format!(
            "{left} process(es) your tests started could not be stopped: nothing is said of this \
             run, and restarting the computer ends them"
        ));
    }
    let end = match (ended.as_str(), codes.as_slice()) {
        ("limit", _) => End::Limit,
        ("by-itself", _) if !begun => End::NotStarted,
        ("by-itself", codes) if codes.len() > first => End::Command(codes[first]),
        ("by-itself", codes) => match codes.iter().position(|code| *code != 0) {
            Some(at) => End::First {
                at,
                code: codes[at],
            },
            // The shell itself was ended (a test may kill its parents): the
            // line it was running did not end with 0.
            None if shell != 0 && codes.len() == first => End::Command(shell),
            None if shell != 0 => End::First {
                at: codes.len(),
                code: shell,
            },
            None => return Err(broken()),
        },
        _ => return Err("the run was stopped from outside: run this again".to_string()),
    };
    Ok((end, Duration::from_millis(ms.max(0) as u64)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf::launcher::private_dir;
    use crate::sandbox::{render_own_tests_profile, OwnTestsSpec};
    use crate::testutil::TempDir;
    use std::os::unix::fs::MetadataExt;

    /// The helper, built in a private cache root of the test's own.
    fn test_helper(tmp: &TempDir) -> (Helper, PathBuf) {
        let root = tmp.path().join("cache");
        let owner = std::fs::metadata(tmp.path()).expect("meta").uid();
        private_dir(&root, owner).expect("private root");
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
        private_dir(&root, owner).expect("private root");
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
            ("begin\nline 0 0\n", "limit", 137, End::Limit),
            ("", "limit", 137, End::Limit),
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
                "error a process of the run was not found, or not killed\nend\n".to_string(),
                "the helper could not make the confinement: a process of the run was not found, \
                 or not killed",
            ),
        ] {
            assert_eq!(parse_record(&text, 1), Err(why.to_string()), "{text}");
        }
    }
}
