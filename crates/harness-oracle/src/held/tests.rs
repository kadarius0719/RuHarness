use super::*;
use crate::exec::{groupless_command, scrubbed_command};
use crate::live_runs::{let_go, may_be_written_in};
use crate::sandbox::{
    render_run_profile, render_score_profile, render_scorer_build_profile, ProfileSpec, RunSpec,
};
use crate::testutil::TempDir;
use std::os::unix::fs::OpenOptionsExt;

/// The program under test. `gone`, a named pipe the test reads, is opened
/// before anything else, so that every process the program makes holds it: the
/// pipe is at its end only when all of them are gone. The arguments are how a
/// second process is made, and how the program then ends; it ends only when
/// that process said that it is where it was sent, but for `at-once`. One that
/// `waits`, for its limit, says on the pipe that it does ([`at_its_limit`]).
const PROGRAM: &str = r#"
#include <fcntl.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
static int told[2];
static void hold(void) { /* the last of its line: it says so, and stays */
  alarm(60);
  write(3, "h", 1);
  write(told[1], "h", 1);
  for (;;) pause();
}
static void spawn(char *self, short flags) {
  pid_t pid;
  posix_spawnattr_t how;
  char fd[16];
  char *args[] = {self, "hold", fd, NULL}, *env[] = {NULL};
  snprintf(fd, sizeof fd, "%d", told[1]);
  posix_spawnattr_init(&how);
  posix_spawnattr_setflags(&how, flags);
  if (posix_spawn(&pid, self, NULL, &how, args, env) != 0) _exit(90);
}
int main(int argc, char **argv) {
  char c, *way = argv[1];
  if (strcmp(way, "hold") == 0) {
    told[1] = atoi(argv[2]);
    hold();
  }
  alarm(120);
  int gone = open("gone", O_WRONLY);
  if (argc != 3 || gone < 0 || dup2(gone, 3) != 3 || pipe(told) != 0) _exit(91);
  if (gone != 3) close(gone);
  printf("before\n");
  fflush(stdout);
  if (strcmp(way, "plain") != 0) {
    pid_t pid = 0;
    if (strcmp(way, "vfork") == 0) {
      char fd[16];
      snprintf(fd, sizeof fd, "%d", told[1]);
      pid = vfork();
      if (pid == 0) {
        execl(argv[0], argv[0], "hold", fd, (char *)0);
        _exit(92);
      }
    } else if (strcmp(way, "spawn") == 0) {
      spawn(argv[0], 0);
    } else if (strcmp(way, "spawn-setpgroup") == 0) {
      spawn(argv[0], POSIX_SPAWN_SETPGROUP);
    } else if (strcmp(way, "spawn-setsid") == 0) {
      spawn(argv[0], POSIX_SPAWN_SETSID);
    } else {
      /* Its own folder goes, and a file takes its place, or nothing. */
      char here[1024];
      int none = strcmp(way, "no-folder") == 0, file = strcmp(way, "a-file") == 0;
      if ((none || file) && (getcwd(here, sizeof here) == NULL ||
                             unlink("gone") != 0 || rmdir(here) != 0))
        _exit(88);
      if (file && open(here, O_CREAT | O_WRONLY, 0600) < 0) _exit(89);
      pid = fork();
      if (pid == 0) {
        if (strcmp(way, "setpgid") == 0 && setpgid(0, 0) != 0) _exit(93);
        if ((strcmp(way, "setsid") == 0 || strcmp(way, "at-once") == 0 ||
             none || file) && setsid() < 0) _exit(94);
        /* Each in a session of its own starts the next, and ends. */
        for (int i = 0; strcmp(way, "chain") == 0 && i < 20; i++) {
          if (setsid() < 0) _exit(95);
          pid_t next = fork();
          if (next < 0) _exit(96);
          if (next > 0) _exit(0);
        }
        hold();
      }
    }
    if (pid < 0) _exit(97);
    if (strcmp(way, "at-once") == 0) return 0;
    close(told[1]);
    if (read(told[0], &c, 1) != 1) _exit(98);
  }
  const char *end = argv[2];
  if (end[0] == 's') raise(atoi(end + 1));
  if (strcmp(end, "waits") == 0) for (write(3, "w", 1);;) pause();
  if (strcmp(end, "floods") == 0) for (;;) puts("much too much of it");
  printf("after\n");
  return atoi(end);
}
"#;

const WAYS: [&str; 11] = [
    "plain",
    "fork",
    "vfork",
    "spawn",
    "setpgid",
    "setsid",
    "spawn-setpgroup",
    "spawn-setsid",
    "chain",
    "no-folder",
    "a-file",
];

/// Whose confinement a run gets: a test program's, the scorer's, or that of the
/// scorer's build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Run,
    Score,
    Build,
}

const KINDS: [Kind; 3] = [Kind::Run, Kind::Score, Kind::Build];

/// What is said of a test program's run that may not have ended.
fn may_be_alive() -> &'static str {
    What::TestProgram.may_be_alive()
}

/// Whether this computer has the confinement these tests are about.
fn confined() -> bool {
    sandbox::sandbox_mode() == "sandbox-exec"
}

/// A test's own folder with the program in it, and the host.
struct Lab {
    tmp: TempDir,
    root: PathBuf,
    program: PathBuf,
    host: HostDirs,
}

impl Lab {
    fn new(tag: &str) -> Lab {
        let tmp = TempDir::new(tag);
        let root = tmp.path().canonicalize().expect("canonical");
        let program = built(&root, "program", PROGRAM);
        Lab {
            tmp,
            root,
            program,
            host: HostDirs::from_env().expect("HOME is set"),
        }
    }

    /// A run's folder with the pipe in it.
    fn folder(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        std::fs::create_dir(&dir).expect("a folder");
        let made = Command::new("/usr/bin/mkfifo")
            .arg(dir.join("gone"))
            .status();
        assert!(made.expect("mkfifo starts").success());
        dir
    }

    fn profile(&self, kind: Kind, folder: &Path) -> String {
        let spec = RunSpec {
            host: &self.host,
            target_root: self.tmp.path(),
            bin: &self.program,
            read_files: &[],
            tmpdir: folder,
        };
        let tool = ProfileSpec {
            host: &self.host,
            target_root: self.tmp.path(),
            write_dirs: &self.also(folder),
            write_files: &[],
        };
        match kind {
            Kind::Run => render_run_profile(&spec),
            Kind::Score => render_score_profile(&spec),
            Kind::Build => render_scorer_build_profile(&tool, folder),
        }
        .expect("renders")
    }

    fn fence(&self, kind: Kind, folder: &Path) -> Fence {
        let (profile, also) = (self.profile(kind, folder), self.also(folder));
        match kind {
            Kind::Build => Fence::for_scorer_build(profile, &self.host, folder, &also),
            _ => Fence::new(profile, &self.host, folder),
        }
        .expect("a fence")
    }

    /// What a scorer's build in `folder` may write beside it, as the harness has
    /// it: a target folder that stays. (No test needs it to be there.)
    fn also(&self, folder: &Path) -> [PathBuf; 1] {
        let name = folder.file_name().expect("a name").to_string_lossy();
        [self.root.join(format!("{name}-target"))]
    }

    fn argv(&self, way: &str, end: &str) -> Vec<String> {
        let program = self.program.to_str().expect("UTF-8");
        [program, way, end].map(str::to_string).to_vec()
    }

    /// One run in `folder`, stopped after `secs`.
    fn run(&self, fence: &Fence, way: &str, end: &str, secs: u64) -> Result<Held, Error> {
        let argv = fence.command(&self.argv(way, end)).expect("a command");
        let cmd = groupless_command(&argv, exec::BUILT_ENV, &fence.folder).expect("a command");
        run(fence, cmd, "program", Duration::from_secs(secs), 1 << 20)
    }
}

fn built(root: &Path, name: &str, source: &str) -> PathBuf {
    let (c, bin) = (root.join(format!("{name}.c")), root.join(name));
    std::fs::write(&c, source).expect("written");
    let made = Command::new("cc")
        .args(["-w", "-o"])
        .arg(&bin)
        .arg(&c)
        .status();
    assert!(made.expect("cc starts").success());
    bin
}

/// The reading end of the run's pipe, opened before the run and not waiting:
/// after it, all that was written is read, and then the pipe is at its end
/// (`true`) or some process still holds it (`false`).
struct Gone(File);

impl Gone {
    fn open(folder: &Path) -> Gone {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(folder.join("gone"));
        Gone(file.expect("the pipe"))
    }

    fn read(mut self) -> (Vec<u8>, bool) {
        let mut said = Vec::new();
        let ended = self.0.read_to_end(&mut said).is_ok();
        (said, ended)
    }
}

/// A run that ends at its limit and not by itself: `one` makes it with the limit
/// it is given, and says what the program had written to its pipe, and what else
/// there is to look at. When the limit came before the program had said that it
/// waits (`w`, on a busy computer), the run shows nothing, and is made again with
/// twice the time; one that has not said so in 64 seconds is a failure, for two
/// that never came so far could agree.
fn at_its_limit<T>(mut one: impl FnMut(u64) -> (Vec<u8>, T)) -> T {
    let mut secs = 1;
    loop {
        let (said, out) = one(secs);
        if said.contains(&b'w') {
            return out;
        }
        assert!(secs < 64, "the program never said that it waits: {said:?}");
        secs *= 2;
    }
}

/// A run whose limit came too early is made again, and no other.
#[test]
fn a_run_stopped_before_its_program_waits_is_made_again() {
    let mut limits = Vec::new();
    let last = at_its_limit(|secs| {
        limits.push(secs);
        (if secs < 4 { vec![] } else { b"hw".to_vec() }, secs)
    });
    assert_eq!((last, limits), (4, vec![1, 2, 4]));
}

/// And one that never says so is no run to compare.
#[test]
#[should_panic(expected = "the program never said that it waits")]
fn a_program_that_never_waits_is_a_failure() {
    at_its_limit(|_| (b"h".to_vec(), ()));
}

fn ran(held: Result<Held, Error>) -> (ChildOutput, Record) {
    match held {
        Ok(Held::Ran(out, record)) => (out, record),
        other => panic!("{other:?}"),
    }
}

/// Whichever way a second process is made and wherever it goes, it is gone when
/// the run has ended, in the three profiles; the launcher knows of each that it was
/// made, and searches for nothing when none was. So it is of a scorer's build.
#[test]
fn what_a_program_started_is_gone_when_its_run_has_ended() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-ways");
    for kind in KINDS {
        for way in WAYS {
            let what = format!("{way}, {kind:?}");
            let folder = lab.folder(&format!("{way}-{kind:?}"));
            let gone = Gone::open(&folder);
            let (out, record) = ran(lab.run(&lab.fence(kind, &folder), way, "0", 60));
            assert!(
                matches!(out.end, ChildEnd::Exited(s) if s.success()),
                "{what}: {out:?}"
            );
            assert_eq!(out.stdout, b"before\nafter\n", "{what}");
            let made = way != "plain";
            // The second process was there, and holds nothing any more.
            let said: &[u8] = if made { b"h" } else { b"" };
            assert_eq!(gone.read(), (said.to_vec(), true), "{what}");
            assert_eq!(record.forked, made, "{what}");
            assert_eq!(record.witnessed, made, "{what}");
            assert_eq!(record.lists > 0, made, "{what}: {record:?}");
            assert!(!may_be_written_in(&folder), "{what}");
        }
    }
}

/// A program that ends the moment it has made a process, which leaves for a
/// session of its own: of the program nothing can be asked any more, and what
/// it left is found all the same, for a witness was told for one of the run.
#[test]
fn what_a_program_left_as_it_ended_is_found() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-at-once");
    for i in 0..30 {
        let folder = lab.folder(&format!("run-{i}"));
        let gone = Gone::open(&folder);
        let fence = lab.fence(KINDS[i % 3], &folder);
        let (out, record) = ran(lab.run(&fence, "at-once", "0", 60));
        let ended = matches!(out.end, ChildEnd::Exited(s) if s.success());
        assert!(ended && record.forked && record.witnessed, "{i}: {out:?}");
        // The other had the time to say that it is there, or not.
        assert!(gone.read().1, "{i}: a process is left");
    }
}

/// The whole text a run is given, in the three profiles: what was rendered for it, and
/// two lines more, written out here.
#[test]
fn a_run_is_given_the_rendered_text_and_two_lines() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-text");
    for kind in KINDS {
        let folder = lab.folder(&format!("run-{kind:?}"));
        let rendered = lab.profile(kind, &folder);
        let fence = lab.fence(kind, &folder);
        let marks = fence.marks.0.to_str().expect("UTF-8");
        assert!(marks.starts_with('/') && marks.contains("/ruharness-marks-"));
        let two = format!(
            "(allow file-read-data (literal \"{marks}/mine\"))\n\
             (deny file-read-data (literal \"{marks}/beside\"))\n"
        );
        assert_eq!(fence.profile, format!("{rendered}{two}"), "{kind:?}");
        // And it is this text that the sandbox gets.
        let argv = fence.command(&lab.argv("plain", "0")).expect("a command");
        let at = argv.iter().position(|arg| arg == "-p").expect("a profile");
        assert_eq!(argv[at + 1], fence.profile, "{kind:?}");
    }
}

/// The launcher's text with some of it changed.
fn changed(by: &[(&str, &str)]) -> String {
    by.iter().fold(HELDRUN_C.to_string(), |text, (what, to)| {
        assert_eq!(text.matches(what).count(), 1, "{what}");
        text.replace(what, to)
    })
}

/// The run of `cmd` with one thing more: descriptor 9 of the launcher, and so of
/// all that it starts, is the run's pipe.
fn run_with_the_pipe(lab: &Lab, fence: &Fence) -> Result<Held, Error> {
    let argv = fence.command(&lab.argv("fork", "0")).expect("a command");
    let mut line = ["/bin/sh", "-c", "exec 9>gone \"$@\"", "sh"]
        .map(str::to_string)
        .to_vec();
    line.extend(argv);
    let cmd = groupless_command(&line, exec::BUILT_ENV, &fence.folder).expect("a command");
    run(fence, cmd, "program", Duration::from_secs(60), 1 << 20)
}

/// The witness is gone when the run has ended, as the run's processes are, also
/// one that does not end by itself; and one that does not start is no witness.
/// The program is never given the line of rules that lets the witness start.
#[test]
fn the_witness_is_gone_too() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-witness");
    let (says, ends) = ("if (write(1, \"w\", 1) != 1) return 1;", "/* the end */");
    // It says on the run's pipe that it is there, so that the pipe is seen to be
    // open in it.
    let tells = format!("write(9, \"w\", 1); {says}");
    let telling = changed(&[(says, &tells)]);
    let stays = changed(&[
        (says, &tells),
        (ends, "for (;;) pause();"),
        (
            "#define WITNESS_ENDS_MS 10000",
            "#define WITNESS_ENDS_MS 300",
        ),
    ]);
    let starts_not = changed(&[(says, "write(9, \"w\", 1); return 1;")]);
    for (name, source) in [
        ("as it is", None),
        ("telling", Some(telling)),
        ("staying", Some(stays)),
    ] {
        let folder = lab.folder(name);
        let gone = Gone::open(&folder);
        let fence = match &source {
            Some(source) => with_launcher(&lab, &folder, source),
            None => lab.fence(Kind::Run, &folder),
        };
        let launcher = crate::path_str(&fence.launcher.program.path).expect("UTF-8");
        assert!(fence.witness().expect("a line").contains(launcher));
        assert!(!fence.profile.contains(launcher), "{name}");
        let (_, record) = ran(run_with_the_pipe(&lab, &fence));
        assert!(record.witnessed, "{name}");
        let said: &[u8] = if source.is_some() { b"hw" } else { b"h" };
        assert_eq!(gone.read(), (said.to_vec(), true), "{name}");
    }
    let folder = lab.folder("not started");
    let gone = Gone::open(&folder);
    let fence = with_launcher(&lab, &folder, &starts_not);
    let words = run_with_the_pipe(&lab, &fence).expect_err("no result");
    let words = words.to_string();
    assert!(words.contains("the witness did not start"), "{words}");
    assert!(words.contains(may_be_alive()), "{words}");
    assert_eq!(gone.read(), (b"hw".to_vec(), true));
    let_go(&fence.folders());
}

/// The system has no room for a witness, for a while and for good: it is tried
/// again, and when there never is any the run is the error. The launchers here
/// are told so by a stand-in; no process slot is used up.
#[test]
fn a_witness_waits_for_room_for_a_process() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-room-for-one");
    let (fork, short) = ("pid_t witness = fork();", "#define ROOM_MS 5000");
    let again = "now_ms() < until; witness = fork())";
    let none = "(errno = EAGAIN, -1)";
    let later = changed(&[
        (fork, &format!("int asked = 0; pid_t witness = {none};")),
        (
            again,
            &format!("now_ms() < until; witness = ++asked < 5 ? {none} : fork())"),
        ),
    ]);
    let never = changed(&[
        (fork, &format!("pid_t witness = {none};")),
        (again, &format!("now_ms() < until; witness = {none})")),
        (short, "#define ROOM_MS 300"),
    ]);
    let folder = lab.folder("later");
    let gone = Gone::open(&folder);
    let fence = with_launcher(&lab, &folder, &later);
    let (_, record) = ran(lab.run(&fence, "setsid", "0", 60));
    assert!(record.witnessed);
    assert_eq!(gone.read(), (b"h".to_vec(), true));

    let folder = lab.folder("never");
    let gone = Gone::open(&folder);
    let fence = with_launcher(&lab, &folder, &never);
    let words = lab.run(&fence, "fork", "0", 60).expect_err("no result");
    let words = words.to_string();
    assert!(
        words.contains("the witness could not be started"),
        "{words}"
    );
    assert!(words.contains(may_be_alive()), "{words}");
    assert!(gone.read().1, "its group was ended");
    let_go(&fence.folders());
}

/// It ends with 3 and leaves a process that stays until something comes on the
/// pipe `until`, says that it heard it, and ends.
const LEAVES: &str = r#"
#include <fcntl.h>
#include <string.h>
#include <unistd.h>
int main(int argc, char **argv) {
  char c;
  int told[2], gone = open("gone", O_WRONLY), until = open("until", O_RDONLY);
  if (gone < 0 || until < 0 || pipe(told) != 0) return 91;
  if (strcmp(argv[1], "plain") != 0) {
    pid_t pid = fork();
    if (pid < 0) return 92;
    if (pid == 0) {
      alarm(60);
      write(told[1], "h", 1);
      if (read(until, &c, 1) == 1) write(gone, "heard", 5);
      _exit(0);
    }
    if (read(told[0], &c, 1) != 1) return 93;
  }
  return 3;
}
"#;

/// Where the system does not give the program's end, it is not known how it
/// ended, nor that its number is still its own: nothing is signalled by it, and
/// the run is no run that ended well. Here the launcher's children are not kept
/// for it when they end.
#[test]
fn an_end_that_is_not_learned_is_an_error_and_nothing_is_signalled() {
    if !confined() {
        return;
    }
    let mut lab = Lab::new("held-unkept");
    lab.program = built(&lab.root, "leaves", LEAVES);
    let source = changed(&[("keep.sa_handler = SIG_DFL", "keep.sa_handler = SIG_IGN")]);
    for way in ["plain", "leaves"] {
        let folder = lab.folder(&format!("run-{way}"));
        let until = folder.join("until");
        let made = Command::new("/usr/bin/mkfifo").arg(&until).status();
        assert!(made.expect("mkfifo starts").success());
        // Open for both, so that no end of it waits for the other.
        let until = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&until);
        let mut until = until.expect("the pipe");
        let gone = Gone::open(&folder);
        let fence = with_launcher(&lab, &folder, &source);
        let words = lab.run(&fence, way, "", 60).expect_err("no result");
        let words = words.to_string();
        assert!(
            words.contains("waiting for the program: No child"),
            "{way}: {words}"
        );
        assert!(words.contains(may_be_alive()), "{way}: {words}");
        assert!(may_be_written_in(&folder), "{way}");
        // What it left was not signalled: it hears the test, and says so.
        std::io::Write::write_all(&mut until, b"x").expect("told");
        let (mut gone, mut said, mut chunk) = (gone.0, Vec::new(), [0u8; 16]);
        loop {
            match gone.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => said.extend_from_slice(&chunk[..n]),
                // Some process holds the pipe still.
                Err(_) => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        let heard: &[u8] = if way == "leaves" { b"heard" } else { b"" };
        assert_eq!(said, heard, "{way}");
        let_go(&fence.folders());
    }
}

/// How the program ends reaches the harness as it does without a launcher,
/// whether or not a process was left behind.
#[test]
fn a_program_s_end_is_told_as_it_was() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-ends");
    let mut ends: Vec<String> = ["0", "1", "77", "255"].map(str::to_string).to_vec();
    // SIGHUP, SIGINT, SIGQUIT, SIGILL, SIGTRAP, SIGABRT, SIGFPE, SIGKILL,
    // SIGBUS, SIGSEGV, SIGPIPE, SIGTERM.
    ends.extend([1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 13, 15].map(|n| format!("s{n}")));
    ends.extend(["waits", "floods"].map(str::to_string));
    for (i, end) in ends.iter().enumerate() {
        let folder = lab.folder(&format!("{i}"));
        // As it was: the same profile, no launcher.
        let as_it_was = |secs| {
            let argv = sandbox::wrap(&lab.profile(Kind::Run, &folder), &lab.argv("plain", end));
            let cmd = scrubbed_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
            let gone = Gone::open(&folder);
            let (limit, wait) = (Duration::from_secs(secs), exec::Wait::Built);
            let out = exec::run_with_timeout(cmd, "program", limit, 1 << 20, false, wait);
            (gone.read().0, out.expect("it runs"))
        };
        let as_it_is = |way: &str, secs| {
            let gone = Gone::open(&folder);
            let run = ran(lab.run(&lab.fence(Kind::Run, &folder), way, end, secs));
            let (said, ended) = gone.read();
            assert!(ended, "{end} after {way}: a process is left");
            (said, run)
        };
        let waits = end == "waits";
        let before = match waits {
            true => at_its_limit(as_it_was),
            false => as_it_was(60).1,
        };
        for way in ["plain", "setsid"] {
            let what = format!("{end} after {way}");
            let (out, record) = match waits {
                true => at_its_limit(|secs| as_it_is(way, secs)),
                false => as_it_is(way, 60).1,
            };
            match (&before.end, &out.end) {
                (ChildEnd::Exited(before), ChildEnd::Exited(now)) => {
                    assert_eq!(before, now, "{what}");
                    assert_eq!(before.code().is_none(), end.starts_with('s'), "{what}");
                    assert_eq!(before.signal(), now.signal(), "{what}");
                }
                (ChildEnd::TimedOut, ChildEnd::TimedOut) => assert_eq!(end, "waits"),
                (ChildEnd::OutputOverflow, ChildEnd::OutputOverflow) => assert_eq!(end, "floods"),
                other => panic!("{what}: {other:?}"),
            }
            if end != "floods" {
                assert_eq!(out.stdout, before.stdout, "{what}");
            }
            assert_eq!(out.stderr, before.stderr, "{what}");
            assert_eq!(record.forked, way == "setsid", "{what}");
        }
    }
}

/// What a program is told when it asks for a process group or a session of its
/// own, for itself and for a child it makes. Of `setpgrp` the answer is shown as
/// a number told from its own.
const GROUPS: &str = r#"
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
static void told(const char *who, const char *what, int answer) {
  int e = errno;
  if (answer == -1) printf("%s: %s: %s\n", who, what, strerror(e));
  else printf("%s: %s: %s\n", who, what, answer == 0 ? "0" : answer == getpid() ? "its number" : "another number");
  fflush(stdout);
}
int main(void) {
  printf("leads its group: %d, its session: %d\n", getpgrp() == getpid(), getsid(0) == getpid());
  told("itself", "setpgid(0, 0)", setpgid(0, 0));
  told("itself", "setpgrp()", setpgrp());
  told("itself", "setsid()", setsid());
  fflush(stdout);
  for (int which = 0; which < 3; which++) {
    pid_t child = fork();
    if (child < 0) return 1;
    if (child == 0) {
      if (which == 0) told("a child", "setpgid(0, 0)", setpgid(0, 0));
      if (which == 1) told("a child", "setpgrp()", setpgrp());
      if (which == 2) told("a child", "setsid()", setsid());
      _exit(0);
    }
    if (waitpid(child, NULL, 0) != child) return 2;
  }
  return 0;
}
"#;

/// The run of the lab's program as it was before there was a launcher: the same
/// profile, and the harness itself starts it. Its group is ended with it.
fn without_a_launcher(
    lab: &Lab,
    kind: Kind,
    folder: &Path,
    args: [&str; 2],
    secs: u64,
) -> ChildOutput {
    let argv = sandbox::wrap(&lab.profile(kind, folder), &lab.argv(args[0], args[1]));
    let cmd = scrubbed_command(&argv, exec::BUILT_ENV, folder).expect("a command");
    let (limit, wait) = (Duration::from_secs(secs), exec::Wait::Built);
    exec::run_with_timeout(cmd, "program", limit, 1 << 20, true, wait).expect("it runs")
}

/// Of a process group and a session a program is told with the launcher what it
/// is told without: it leads a group and no session, `setpgid(0, 0)` says 0,
/// `setpgrp()` its number, `setsid()` is refused, and a child it makes may have
/// any of the three.
#[test]
fn a_program_leads_a_group_and_no_session_as_it_did() {
    if !confined() {
        return;
    }
    let mut lab = Lab::new("held-groups");
    lab.program = built(&lab.root, "groups", GROUPS);
    let folder = lab.folder("run");
    let before = without_a_launcher(&lab, Kind::Run, &folder, ["", ""], 60);
    let (now, _) = ran(lab.run(&lab.fence(Kind::Run, &folder), "", "", 60));
    let told = "leads its group: 1, its session: 0\n\
                itself: setpgid(0, 0): 0\n\
                itself: setpgrp(): its number\n\
                itself: setsid(): Operation not permitted\n\
                a child: setpgid(0, 0): 0\n\
                a child: setpgrp(): its number\n\
                a child: setsid(): its number\n";
    for (which, out) in [("before", &before), ("now", &now)] {
        let ended = matches!(out.end, ChildEnd::Exited(s) if s.success());
        assert!(ended, "{which}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), told, "{which}");
        assert!(out.stderr.is_empty(), "{which}: {out:?}");
    }
}

/// `itself <signal>`: it says on its pipe that it is about to, sends itself a stop
/// signal, and says so when it goes on.
/// `child <signal>`: its child does, and it says what `waitpid` told of that.
const STOPS: &str = r#"
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
int main(int argc, char **argv) {
  int gone = open("gone", O_WRONLY), sig = atoi(argv[2]), status;
  if (gone < 0) return 91;
  alarm(120);
  printf("before\n");
  fprintf(stderr, "and here\n");
  fflush(stdout);
  if (strcmp(argv[1], "itself") == 0) {
    write(gone, "w", 1);
    raise(sig);
    printf("it went on\n");
    return 0;
  }
  pid_t pid = fork();
  if (pid < 0) return 92;
  if (pid == 0) {
    raise(sig);
    _exit(5);
  }
  if (waitpid(pid, &status, WUNTRACED) != pid) return 93;
  if (WIFSTOPPED(status)) printf("its child stopped: %d\n", WSTOPSIG(status) == sig);
  else printf("its child did not stop: %d\n", status);
  return 0;
}
"#;

/// SIGTSTP, SIGTTIN and SIGTTOU stop a program, and a child it made, with the
/// launcher as without: a program that stops itself is stopped until its limit,
/// and one whose child stops sees that. (In a group whose every parent is in
/// another session the system drops these signals.) What is stopped is gone
/// with the run.
#[test]
fn a_program_that_stops_is_stopped_as_it_was() {
    if !confined() {
        return;
    }
    let mut lab = Lab::new("held-stops");
    lab.program = built(&lab.root, "stops", STOPS);
    let one = |who: &str, name: &str, sig: i32| {
        let what = format!("{who}, {name}");
        let folder = lab.folder(&format!("{who}-{name}"));
        let sig = sig.to_string();
        let as_it_was = |secs| {
            let pipe = Gone::open(&folder);
            let out = without_a_launcher(&lab, Kind::Run, &folder, [who, &sig], secs);
            (pipe.read().0, out)
        };
        let as_it_is = |secs| {
            let pipe = Gone::open(&folder);
            let run = ran(lab.run(&lab.fence(Kind::Run, &folder), who, &sig, secs));
            let (said, ended) = pipe.read();
            assert!(ended, "{what}: a process is left");
            (said, run)
        };
        let (before, (now, record)) = match who {
            "itself" => (at_its_limit(as_it_was), at_its_limit(as_it_is)),
            _ => (as_it_was(60).1, as_it_is(60).1),
        };
        assert_eq!(record.forked, who == "child", "{what}");
        for (which, out) in [("before", &before), ("now", &now)] {
            let said = String::from_utf8_lossy(&out.stdout);
            if who == "itself" {
                assert!(
                    matches!(out.end, ChildEnd::TimedOut),
                    "{what}, {which}: {out:?}"
                );
                assert_eq!(said, "before\n", "{what}, {which}");
            } else {
                let ended = matches!(out.end, ChildEnd::Exited(s) if s.success());
                assert!(ended, "{what}, {which}: {out:?}");
                assert_eq!(said, "before\nits child stopped: 1\n", "{what}, {which}");
            }
            assert_eq!(out.stderr, b"and here\n", "{what}, {which}");
        }
    };
    std::thread::scope(|all| {
        for (name, sig) in [("SIGTSTP", 18), ("SIGTTIN", 21), ("SIGTTOU", 22)] {
            for who in ["itself", "child"] {
                let one = &one;
                all.spawn(move || one(who, name, sig));
            }
        }
    });
}

/// It opens the terminal, reads and writes nothing, and says what it was told.
const TERMINAL: &str = r#"
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
int main(void) {
  int how[] = {O_RDONLY, O_WRONLY, O_RDWR};
  const char *name[] = {"reading", "writing", "both"};
  for (int i = 0; i < 3; i++) {
    int fd = open("/dev/tty", how[i] | O_NOCTTY);
    printf("for %s: %s\n", name[i], fd >= 0 ? "it is open" : strerror(errno));
  }
  return 0;
}
"#;

/// The harness of the test below, whose terminal is one that `script` made. It
/// does nothing when it is run as a test of its own.
#[test]
fn the_harness_with_a_terminal() {
    if std::env::var_os("RUHARNESS_HELD_TERMINAL").is_none() {
        return;
    }
    let mut lab = Lab::new("held-terminal");
    lab.program = built(&lab.root, "terminal", TERMINAL);
    let free = Command::new(&lab.program).output().expect("it runs");
    // In no sandbox: the terminal is there.
    let all = |answer: &str| {
        format!("for reading: {answer}\nfor writing: {answer}\nfor both: {answer}\n")
    };
    assert_eq!(String::from_utf8_lossy(&free.stdout), all("it is open"));
    for kind in KINDS {
        let folder = lab.folder(&format!("run-{kind:?}"));
        let before = without_a_launcher(&lab, kind, &folder, ["", ""], 60);
        let (now, _) = ran(lab.run(&lab.fence(kind, &folder), "", "", 60));
        let refused = all("Operation not permitted");
        for (which, out) in [("before", before), ("now", now)] {
            let said = String::from_utf8_lossy(&out.stdout);
            assert_eq!(said, refused, "{which}, {kind:?}");
            assert!(out.stderr.is_empty(), "{which}, {kind:?}");
        }
    }
}

/// A program that opens the terminal of whoever started the harness is refused
/// in the same words with the launcher as without, in the three profiles, though the
/// launcher's session has no terminal.
#[test]
fn the_terminal_answers_as_it_did() {
    if !confined() {
        return;
    }
    let mut script = Command::new("/usr/bin/script")
        .args(["-q", "/dev/null"])
        .arg(std::env::current_exe().expect("this program"))
        .args([
            "--exact",
            "held::tests::the_harness_with_a_terminal",
            "--nocapture",
        ])
        .env("RUHARNESS_HELD_TERMINAL", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("it starts");
    let stdin = script.stdin.take();
    let mut said = String::new();
    let mut out = script.stdout.take().expect("a pipe");
    out.read_to_string(&mut said).expect("read");
    drop(stdin);
    assert!(script.wait().expect("it ended").success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

/// The harness of the test below: it makes one run that does not end by
/// itself. It does nothing when it is run as a test of its own.
#[test]
fn the_harness_that_is_ended() {
    let Some(folder) = std::env::var_os("RUHARNESS_HELD_TEST") else {
        return;
    };
    let folder = PathBuf::from(folder);
    let root = folder.parent().expect("a folder").to_path_buf();
    let lab = Lab {
        program: root.join("program"),
        // Not used: the lab is the parent's.
        tmp: TempDir::new("held-inner"),
        root,
        host: HostDirs::from_env().expect("HOME is set"),
    };
    // What the command's signal handler does, when the test says so.
    std::thread::spawn(|| {
        let mut word = String::new();
        if std::io::stdin().read_line(&mut word).is_ok() && word == "stop\n" {
            let ended = exec::kill_live_process_groups(|| ());
            std::process::exit(if ended == 1 { 7 } else { 8 });
        }
    });
    let kind = match std::env::var_os("RUHARNESS_HELD_BUILD") {
        Some(_) => Kind::Build,
        None => Kind::Run,
    };
    let ran = lab.run(&lab.fence(kind, &folder), "setsid", "waits", 600);
    panic!("the run ended: {ran:?}");
}

/// The harness told to stop by a signal, and ended by SIGKILL, which nothing in
/// it can see: the program and what left its group end all the same, before the
/// harness goes on in the first case, and for the launcher watches the harness
/// in the second.
#[test]
fn a_run_ends_with_its_harness() {
    if !confined() {
        return;
    }
    for kind in [Kind::Run, Kind::Build] {
        for killed in [true, false] {
            end_a_harness(kind, killed);
        }
    }
}

fn end_a_harness(kind: Kind, killed: bool) {
    let lab = Lab::new("held-killed");
    let folder = lab.folder("run");
    // What the ended harness could not remove goes with this test's folder.
    let its_tmp = lab.root.join("tmp");
    std::fs::create_dir(&its_tmp).expect("a folder");
    let mut harness = Command::new(std::env::current_exe().expect("this program"));
    if kind == Kind::Build {
        harness.env("RUHARNESS_HELD_BUILD", "1");
    }
    let mut harness = harness
        .args(["--exact", "held::tests::the_harness_that_is_ended"])
        .env("RUHARNESS_HELD_TEST", &folder)
        .env("TMPDIR", &its_tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("it starts");
    // A watchdog, for a pipe that would never end.
    let (done, wait) = mpsc::channel();
    let pipe = folder.join("gone");
    std::thread::spawn(move || {
        // Opened when the program has opened its end; the second process then
        // says that it is there, and the program that it waits.
        let mut file = File::open(pipe).expect("the pipe");
        let mut said = [0u8; 2];
        file.read_exact(&mut said).expect("read");
        let _ = done.send(said.len());
        let mut rest = Vec::new();
        let _ = done.send(file.read_to_end(&mut rest).expect("read"));
    });
    let long = Duration::from_secs(50);
    let there = wait.recv_timeout(long);
    if killed {
        harness.kill().expect("it is there");
    } else {
        let mut stdin = harness.stdin.take().expect("a pipe");
        std::io::Write::write_all(&mut stdin, b"stop\n").expect("told");
    }
    let code = harness.wait().expect("it ended").code();
    assert_eq!(there, Ok(2), "the second process was there");
    // One run was counted, and had ended before the harness went on.
    assert_eq!(code, (!killed).then_some(7));
    assert_eq!(wait.recv_timeout(long), Ok(0), "all of them are gone");
}

/// A fence around `lab`'s program with another launcher than its own.
fn with_launcher(lab: &Lab, folder: &Path, source: &str) -> Fence {
    let mut fence = lab.fence(Kind::Run, folder);
    let program = built(&lab.root, "stand-in", source);
    fence.launcher = Arc::new(Launcher {
        program: Hashed::new(&program).expect("hashed"),
        _shared: None,
    });
    fence
}

/// A launcher that says nothing, ends without its record, or says what cannot be
/// read: never a run that ended, always an error that says that processes may
/// be alive, and the run's folder is left alone, that of its marks too.
#[test]
fn a_launcher_that_does_not_answer_is_an_error_and_the_folder_stays() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-silent");
    let silent = "alarm(60); for (;;) pause();".to_string();
    let says = |record: &str| {
        let record = record.replace('\n', "\\n");
        format!("const char *s = \"{record}\"; write(0, s, strlen(s));")
    };
    let sources = [
        silent,
        String::new(),
        says("started\nended\nstatus 0\nend\n"),
        says("started\nended\nstatus 0\nforked 1\nwitness 1\nlists 9\nleft 2\nend\n"),
    ]
    .map(|body| {
        // Asked to sweep, it cannot either.
        format!(
            "#include <string.h>\n#include <unistd.h>\n\
             int main(int c, char **v) {{ if (c == 5) return 1; {body} return 0; }}"
        )
    });
    for (i, source) in sources.iter().enumerate() {
        let folder = lab.folder(&format!("run-{i}"));
        let fence = with_launcher(&lab, &folder, source);
        let argv = fence.command(&lab.argv("plain", "0")).expect("a command");
        let cmd = groupless_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
        let limit = Duration::from_secs(60);
        // The first never speaks, however long it is waited for; the others are
        // given the time that a new program takes to start on a busy computer.
        let patience = match i {
            0 => Duration::from_millis(300),
            _ => PATIENCE,
        };
        let patience = (patience, OUTPUTS_END);
        let ran = run_live(&fence, cmd, "program", limit, 1 << 20, patience);
        let words = ran.expect_err("not a run").to_string();
        assert!(words.starts_with("running a test program: "), "{words}");
        assert!(words.contains(may_be_alive()), "{i}: {words}");
        let what = [
            "did not answer in time",
            "did not answer in time",
            "cannot be read",
            "2 process(es)",
        ];
        assert!(words.contains(what[i]), "{i}: {words}");
        assert!(may_be_written_in(&folder) && may_be_written_in(&lab.root));
        crate::featuremap::drop_live_dir(&folder);
        assert!(folder.join("gone").exists(), "the folder is left as it is");
        // Whatever makes the harness leave the one makes it leave the other.
        let (folders, marks) = (fence.folders(), fence.marks.0.clone());
        assert!(may_be_written_in(&marks));
        drop(fence);
        assert!(marks.join("mine").exists() && marks.join("beside").exists());
        // This test knows that nothing ran there.
        let_go(&folders);
        crate::featuremap::drop_live_dir(&marks);
        assert!(!marks.exists());
    }
}

/// Of a scorer's build it is said in words of its own, and all it could write is
/// left as it is and named: its temporary folder, the folders that stay from one
/// build to the next, and the marks.
#[test]
fn a_build_that_may_be_alive_keeps_all_it_could_write() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-build-silent");
    let folder = lab.folder("run");
    let mut fence = lab.fence(Kind::Build, &folder);
    let program = built(&lab.root, "stand-in", "int main(void) { return 0; }");
    fence.launcher = Arc::new(Launcher {
        program: Hashed::new(&program).expect("hashed"),
        _shared: None,
    });
    let ran = lab.run(&fence, "plain", "0", 60);
    let words = ran.expect_err("not a run").to_string();
    let begins = "building the benchmark's scorer: ";
    assert!(words.starts_with(begins), "{words}");
    assert!(
        words.contains(What::ScorerBuild.may_be_alive()) && !words.contains("test program: "),
        "{words}"
    );
    let [target] = lab.also(&folder);
    let folders = fence.folders();
    assert_eq!(
        folders,
        [&folder, &fence.marks.0, &target].map(Clone::clone)
    );
    assert!(folders.iter().all(|dir| may_be_written_in(dir)));
    assert!(crate::clear::is_left_alone(&target));
    let marks = fence.marks.0.clone();
    drop(fence);
    crate::featuremap::drop_live_dir(&folder);
    for dir in [&folder, &marks] {
        assert!(dir.is_dir() && crate::clear::is_left_alone(dir));
    }
    // This test knows that nothing ran there.
    let_go(&folders);
    crate::featuremap::drop_live_dir(&marks);
    assert!(!marks.exists());

    // Without the launcher there is no build, and it is said of the build.
    let mut host = lab.host.clone();
    host.perf_cache = PathBuf::from("/private/tmp/ruharness-no-such/Caches/ruharness/perf");
    let refused = Fence::for_scorer_build(String::new(), &host, &folder, &[]);
    let words = refused.expect_err("refused").to_string();
    assert!(words.contains("scorer was not built, for "), "{words}");
    assert!(!words.contains("no test program"), "{words}");
}

/// No run is given a fence that would let it write its own marks, or whose own
/// temporary folder lies in a folder that stays: nothing is started.
#[test]
fn marks_that_a_run_could_write_are_an_error() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-in-the-way");
    let folder = lab.folder("run");
    let tmp = std::env::temp_dir().canonicalize().expect("there");
    let build = |folder: &Path, also: &Path| {
        Fence::for_scorer_build(String::new(), &lab.host, folder, &[also.to_path_buf()])
    };
    for (refused, begins, at, within) in [
        (
            Fence::new(String::new(), &lab.host, &tmp),
            "no test program was run",
            &tmp,
            &tmp,
        ),
        (
            build(&folder, &tmp),
            "the benchmark's scorer was not built",
            &folder,
            &tmp,
        ),
        (
            build(&tmp, &lab.root),
            "the benchmark's scorer was not built",
            &tmp,
            &tmp,
        ),
        (
            build(&folder, &lab.root),
            "the benchmark's scorer was not built",
            &folder,
            &lab.root,
        ),
    ] {
        let words = refused.expect_err("refused").to_string();
        let (at, within) = (at.display(), within.display());
        let said = format!("{begins}: the temporary folder {at} lies in {within}, ");
        assert!(words.contains(&said), "{words}");
        let way = format!("Set TMPDIR to a folder outside {within}, then run this again");
        assert!(words.contains(&way), "{words}");
    }
    // Told by the folder itself, whatever its path is spelled like; a link that
    // leads to it is not the folder.
    let link = lab.root.join("link");
    std::os::unix::fs::symlink(&folder, &link).expect("link");
    let (what, inner) = (What::ScorerBuild, folder.join("inner"));
    std::fs::create_dir(&inner).expect("a folder");
    let spelled = lab.root.join("link/../run");
    assert!(lies_outside(what, &inner, &[&spelled]).is_err());
    assert!(lies_outside(what, &inner, &[&link]).is_ok());
    assert!(lies_outside(what, &folder, &[&inner]).is_ok());
}

/// It asks the system, of itself, whether it may write the folders it is given,
/// and does no more there. Of each name in the file `names` it asks of the
/// folder it lies in, then tries to make it, and to take the folder away. Then
/// it tries to give a file of its folder a second name there, and its own program
/// file, which lies outside. Last, it starts the program it is given first.
const TOUCHES: &str = r#"
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
int sandbox_check(pid_t pid, const char *operation, int type, ...);
extern const int SANDBOX_CHECK_NO_REPORT;
static const char *told(int answer) { return answer < 0 ? strerror(errno) : "yes"; }
static const char *asked(const char *there) {
  int no = sandbox_check(getpid(), "file-write-create", 1 | SANDBOX_CHECK_NO_REPORT, there);
  return no ? "no" : "yes";
}
int main(int argc, char **argv) {
  for (int i = 2; i < argc; i++) printf("%s", asked(argv[i]));
  puts(" of the shared ones");
  FILE *names = fopen("names", "r");
  char name[1024], folder[1024];
  while (names != NULL && fgets(name, sizeof name, names) != NULL) {
    name[strcspn(name, "\n")] = 0;
    strcpy(folder, name);
    *strrchr(folder, '/') = 0;
    printf("asked %s, ", asked(folder));
    int made = open(name, O_CREAT | O_EXCL | O_WRONLY, 0600);
    printf("a file: %s, ", told(made));
    /* What it could make goes with the test's folder; of a folder that is not
       empty the refusal is another. */
    printf("the folder: %s\n", told(rmdir(folder)));
  }
  printf("second names: %s, ", told(link("names", "names-too")));
  printf("%s\n", told(link(argv[0], "program-too")));
  fflush(stdout);
  execl(argv[1], argv[1], (char *)0);
  printf("set-id: %s\n", strerror(errno));
  return 0;
}
"#;

/// A scorer's build may write its own temporary folder and the folders that are
/// kept for it, and nothing in the folder that its temporary one and the marks
/// lie in: so it cannot take away the marks by which it is known, nor leave
/// something for a later start in a folder that others share. The system is
/// asked, and it is tried, on folders of this test and on the marks of its own
/// run; of the folders this computer shares it is only asked. No file outside its
/// folders gets a second name in them, and no program that changes its user
/// starts.
#[test]
fn a_scorer_s_build_writes_its_own_folders_and_no_shared_one() {
    if !confined() {
        return;
    }
    let mut lab = Lab::new("held-touches");
    lab.program = built(&lab.root, "touches", TOUCHES);
    // This test's own program, made to change its user (to the same one).
    let set_id = built(&lab.root, "set-id", "int main(void) { return 0; }");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o4755);
    std::fs::set_permissions(&set_id, mode).expect("its mode");
    let folder = lab.folder("run");
    let [target] = lab.also(&folder);
    let shared = lab.root.join("shared");
    for dir in [&target, &shared, &shared.join("empty")] {
        std::fs::create_dir(dir).expect("a folder");
    }
    let fence = lab.fence(Kind::Build, &folder);
    let names = [
        folder.join("new"),
        target.join("new"),
        fence.marks.mine().join("new"),
        fence.marks.beside().join("new"),
        fence.marks.0.join("new"),
        shared.join("empty/new"),
    ]
    .map(|name| format!("{}\n", name.display()));
    std::fs::write(folder.join("names"), names.concat()).expect("written");
    let person_s = std::env::temp_dir().canonicalize().expect("there");
    let (tmp, folders) = (Path::new("/private/tmp"), Path::new("/private/var/folders"));
    let argv = [&lab.program, &set_id, &person_s, tmp, folders]
        .map(|p: &Path| p.to_str().expect("UTF-8").to_string());
    let argv = fence.command(&argv).expect("a command");
    let cmd = groupless_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
    let limit = Duration::from_secs(60);
    let (out, _) = ran(run(&fence, cmd, "program", limit, 1 << 20));
    let not = "Operation not permitted";
    let own = "asked yes, a file: yes, the folder: Directory not empty\n";
    let no = format!("asked no, a file: {not}, the folder: {not}\n");
    let second = format!("second names: yes, {not}\n");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("nonono of the shared ones\n{own}{own}{no}{no}{no}{no}{second}set-id: {not}\n")
    );
    assert!(fence.marks.mine().is_dir() && fence.marks.beside().is_dir());
}

/// Where the suite is the person's home folder, or holds it, the run may read
/// what is in it, and its processes are told from others all the same.
#[test]
fn a_build_in_the_home_folder_is_told_from_others() {
    if !confined() {
        return;
    }
    let mut lab = Lab::new("held-home");
    // This test's own folder stands in for the home folder.
    lab.host.home = lab.root.clone();
    let folder = lab.folder("run");
    let gone = Gone::open(&folder);
    let fence = lab.fence(Kind::Build, &folder);
    assert_eq!(fence.home, lab.tmp.path());
    let (out, record) = ran(lab.run(&fence, "setsid", "0", 60));
    assert_eq!(
        out.stdout,
        b"before
after
"
    );
    assert!(record.witnessed);
    assert_eq!(gone.read(), (b"h".to_vec(), true));
}

/// While a run is live nothing that its end depends on is removed: neither its
/// own folder nor that of its two marks, about which its launcher asks to the
/// end. When it has ended both go. The launcher here is a stand-in that says no
/// more, until this test lets it.
#[test]
fn a_live_run_keeps_its_folder_and_its_marks() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-kept");
    let source = r#"
        #include <fcntl.h>
        #include <string.h>
        #include <unistd.h>
        int main(void) {
          const char *s = "started\nended\nstatus 0\nforked 0\nwitness 0\nlists 0\nleft 0\nend\n";
          char c;
          int here = open("gone", O_WRONLY), until = open("until", O_RDONLY);
          if (here < 0 || until < 0 || write(here, "h", 1) != 1) return 1;
          read(until, &c, 1);
          write(0, s, strlen(s));
          return 0;
        }"#;
    let folder = lab.folder("run");
    let made = Command::new("/usr/bin/mkfifo")
        .arg(folder.join("until"))
        .status();
    assert!(made.expect("mkfifo starts").success());
    // Open for both, so that no end of a pipe waits for the other.
    let pipe = |name: &str| {
        let mut how = std::fs::OpenOptions::new();
        let pipe = how.read(true).write(true).open(folder.join(name));
        pipe.expect("the pipe")
    };
    let (mut here, mut until) = (pipe("gone"), pipe("until"));
    let fence = with_launcher(&lab, &folder, source);
    let marks = fence.marks.0.clone();
    std::thread::scope(|all| {
        let done = here.try_clone().expect("the pipe");
        let (lab, fence) = (&lab, &fence);
        let ran = all.spawn(move || {
            let ran = lab.run(fence, "plain", "0", 60);
            let _ = std::io::Write::write_all(&mut &done, b"e");
            ran
        });
        let mut said = [0u8; 1];
        here.read_exact(&mut said).expect("the pipe");
        assert_eq!(&said, b"h", "the launcher runs");
        // What the stop handler does with each folder it knows.
        for dir in [&folder, &marks] {
            assert!(may_be_written_in(dir), "{}", dir.display());
            crate::featuremap::drop_live_dir(dir);
            assert!(crate::clear::is_left_alone(dir), "{}", dir.display());
        }
        let there = [
            marks.join("mine"),
            marks.join("beside"),
            folder.join("gone"),
        ]
        .map(|p| p.exists());
        std::io::Write::write_all(&mut until, b"x").expect("told");
        assert_eq!(there, [true; 3]);
        ran.join().expect("no panic").expect("it ended");
    });
    assert!(!may_be_written_in(&folder) && !may_be_written_in(&marks));
    drop(fence);
    crate::featuremap::drop_live_dir(&folder);
    assert!(!marks.exists() && !folder.exists());
}

/// The launcher says that all are gone, and one that has the program's output
/// open is there: it can only be of the run, so nothing is said of the run and
/// its folder stays. Here it is the launcher's own, which ends when this test
/// closes its pipe.
#[test]
fn an_output_that_does_not_end_is_a_process_of_the_run() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-output");
    for (other, name) in [(2, "output"), (1, "errors")] {
        let source = format!(
            r#"
            #include <fcntl.h>
            #include <string.h>
            #include <unistd.h>
            int main(void) {{
              const char *s = "started\nended\nstatus 0\nforked 0\nwitness 0\nlists 0\nleft 0\nend\n";
              char c;
              int until = open("gone", O_RDONLY);
              pid_t pid = until < 0 ? -1 : fork();
              if (pid < 0) return 1;
              if (pid == 0) {{
                close(0);
                close({other});
                read(until, &c, 1);
                _exit(0);
              }}
              write(0, s, strlen(s));
              return 0;
            }}"#
        );
        let folder = lab.folder(name);
        // Open for both, so that no end of it waits for the other.
        let pipe = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(folder.join("gone"))
            .expect("the pipe");
        let fence = with_launcher(&lab, &folder, &source);
        let argv = fence.command(&lab.argv("plain", "0")).expect("a command");
        let cmd = groupless_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
        let (limit, patience) = (Duration::from_secs(60), (PATIENCE, Duration::from_secs(1)));
        let ran = run_live(&fence, cmd, "program", limit, 1 << 20, patience);
        let words = ran.expect_err("not a run").to_string();
        assert!(
            words.contains("the program's output open"),
            "{name}: {words}"
        );
        assert!(words.contains(may_be_alive()), "{name}: {words}");
        assert!(may_be_written_in(&folder), "{name}");
        crate::featuremap::drop_live_dir(&folder);
        assert!(folder.join("gone").exists(), "the folder is left as it is");
        let_go(&fence.folders());
        drop(pipe);
    }
}

/// The questions must tell the run from every other process, and the launcher
/// makes sure of it: without the folder beside the run's nothing is started; and
/// where a process in the run's rules answers as none of the run would, the
/// group of a program that made one is ended, but nothing is signalled on such
/// answers, whether the program ended at once or had to be stopped.
#[test]
fn nothing_is_said_of_a_run_whose_processes_are_not_told_from_others() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-marks");
    let folder = lab.folder("no-beside");
    let fence = lab.fence(Kind::Run, &folder);
    std::fs::remove_dir(fence.marks.beside()).expect("it was empty");
    let words = lab.run(&fence, "fork", "0", 60).expect_err("not run");
    let words = words.to_string();
    assert!(words.contains("the empty folder beside"), "{words}");
    assert!(words.ends_with("; nothing was run"), "{words}");
    assert!(!may_be_written_in(&folder));

    // The score profile without the added lines may read that folder.
    for end in ["0", "waits"] {
        let folder = lab.folder(&format!("no-line-{end}"));
        let one = |secs| {
            let mut fence = lab.fence(Kind::Score, &folder);
            fence.profile = lab.profile(Kind::Score, &folder);
            let gone = Gone::open(&folder);
            let run = lab.run(&fence, "fork", end, secs);
            let (said, ended) = gone.read();
            assert!(ended, "{end}: its group was ended");
            let kept = may_be_written_in(&folder);
            if kept {
                let_go(&fence.folders());
            }
            (said, (run, kept))
        };
        let (run, kept) = match end {
            "waits" => at_its_limit(one),
            _ => one(60).1,
        };
        let words = run.expect_err("no result").to_string();
        assert!(words.contains("not told from others"), "{end}: {words}");
        assert!(words.contains(may_be_alive()), "{end}: {words}");
        assert!(kept, "{end}");
    }
    // One that makes no process is not asked about.
    let folder = lab.folder("no-line-plain");
    let mut fence = lab.fence(Kind::Score, &folder);
    fence.profile = lab.profile(Kind::Score, &folder);
    let _gone = Gone::open(&folder);
    let (_, record) = ran(lab.run(&fence, "plain", "0", 60));
    assert!(!record.forked && record.lists == 0);
}

/// It asks one more sandbox for itself, for nobody else, and says what it was
/// told and whether it may still read a file the second one refuses.
const SECOND: &str = r#"
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
int sandbox_init(const char *profile, uint64_t flags, char **why);
int main(void) {
  char *why = NULL;
  const char *second = "(version 1)(allow default)(deny file-read* (literal \"/private/etc/hosts\"))";
  int first = open("/private/etc/hosts", O_RDONLY) >= 0;
  int told = sandbox_init(second, 0, &why), e = errno;
  printf("%d: %s; it could read: %d, and can: %d\n", told, told == 0 ? "" : why ? why : strerror(e),
         first, open("/private/etc/hosts", O_RDONLY) >= 0);
  return 0;
}
"#;

/// What the telling of a run's processes rests on: none of them can put itself
/// into a second sandbox, under which its answers would be others. In no
/// sandbox the same program is given one, so the refusal is the rules'.
#[test]
fn no_process_of_a_run_can_enter_a_second_sandbox() {
    if !confined() {
        return;
    }
    let mut lab = Lab::new("held-second");
    lab.program = built(&lab.root, "second", SECOND);
    let free = Command::new(&lab.program).output().expect("it runs");
    let given = "0: ; it could read: 1, and can: 0\n";
    assert_eq!(String::from_utf8_lossy(&free.stdout), given);
    for kind in KINDS {
        let folder = lab.folder(&format!("run-{kind:?}"));
        let (out, _) = ran(lab.run(&lab.fence(kind, &folder), "", "", 60));
        let refused = "-1: Operation not permitted; it could read: 1, and can: 1\n";
        assert_eq!(String::from_utf8_lossy(&out.stdout), refused, "{kind:?}");
    }
}

/// The harness of the test below: with room for one more open file, a run needs
/// a socket's two ends. It does nothing when it is run as a test of its own.
#[test]
fn the_harness_without_room_for_a_socket() {
    if std::env::var_os("RUHARNESS_HELD_SOCKET").is_none() {
        return;
    }
    let lab = Lab::new("held-room");
    let folder = lab.folder("run");
    let fence = lab.fence(Kind::Run, &folder);
    let mut open: Vec<File> = std::iter::from_fn(|| File::open("/dev/null").ok()).collect();
    assert!(open.pop().is_some());
    let words = lab.run(&fence, "plain", "0", 60).expect_err("not run");
    drop(open);
    let words = words.to_string();
    assert!(words.contains("a socket: "), "{words}");
    assert!(words.contains("; nothing was run"), "{words}");
    assert!(!may_be_written_in(&folder), "nothing of it is alive");
}

/// A run for which the harness cannot make its socket was never started: it is
/// not kept as one that may be alive.
#[test]
fn a_run_without_a_socket_is_none_that_may_be_alive() {
    if !confined() {
        return;
    }
    let test = "held::tests::the_harness_without_room_for_a_socket";
    let out = Command::new("/bin/sh")
        .args(["-c", "ulimit -n 64 && exec \"$@\"", "sh"])
        .arg(std::env::current_exe().expect("this program"))
        .args(["--exact", test])
        .env("RUHARNESS_HELD_SOCKET", "1")
        .output()
        .expect("it starts");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

/// The harness of the test below, whose temporary folder is not there. It does
/// nothing when it is run as a test of its own.
#[test]
fn the_harness_without_a_temporary_folder() {
    if std::env::var_os("RUHARNESS_HELD_NO_TMP").is_none() {
        return;
    }
    let host = HostDirs::from_env().expect("HOME is set");
    let words = Fence::new(String::new(), &host, Path::new("/private/tmp/x"))
        .expect_err("refused")
        .to_string();
    let begins = "running a test program: the two empty folders beside the run's cannot be made: ";
    assert!(words.starts_with(begins), "{words}");
    assert!(words.ends_with("; nothing was run"), "{words}");
}

/// Where the two folders that tell a run from others cannot be made, the error
/// begins and ends as every other of its kind.
#[test]
fn without_its_marks_no_test_program_is_run() {
    if !confined() {
        return;
    }
    // Built here, where there is a temporary folder.
    launcher(
        &HostDirs::from_env().expect("HOME is set"),
        What::TestProgram,
    )
    .expect("the launcher");
    let tmp = TempDir::new("held-no-tmp");
    let test = "held::tests::the_harness_without_a_temporary_folder";
    let out = Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", test])
        .env("RUHARNESS_HELD_NO_TMP", "1")
        .env("TMPDIR", tmp.path().join("not-there"))
        .output()
        .expect("it starts");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

/// Where the launcher cannot be made, no test program runs, and it is said why.
#[test]
fn without_its_launcher_no_test_program_is_run() {
    if !confined() {
        return;
    }
    let mut host = HostDirs::from_env().expect("HOME is set");
    host.perf_cache = PathBuf::from("/private/tmp/ruharness-no-such/Caches/ruharness/perf");
    let words = Fence::new(String::new(), &host, Path::new("/private/tmp/x"))
        .expect_err("refused")
        .to_string();
    assert!(words.contains("no test program was run"), "{words}");
    assert!(words.contains("inside a temporary folder"), "{words}");
    assert!(words.contains("Put that right"), "{words}");
}

/// What makes the work folder ready in every command, in a home of a test's own:
/// it comes before the launcher, as in the first command on a new computer.
fn the_work_folder(host: &HostDirs) -> Result<PathBuf, Error> {
    exec::work_dir_at(&host.work, &host.home, None)
}

fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path).expect("there");
    meta.mode() & 0o777
}

/// In a new home folder the work folder is made first, and the launcher can be
/// made ready after it: what holds them both is private from the start.
#[test]
fn in_a_new_home_the_launcher_is_ready_after_the_work_folder() {
    let Some(home) = TempDir::a_home("held-new").filter(|_| confined()) else {
        return;
    };
    let host = HostDirs::of_a_new_home(home.path());
    let cache = host.perf_cache.parent().expect("the cache folder");
    let work = the_work_folder(&host).expect("the work folder");
    assert_eq!(work.parent(), Some(cache));
    let launcher = launcher(&host, What::TestProgram).expect("the launcher");
    assert!(launcher.program.path.starts_with(&host.perf_cache));
    assert!(launcher.program.check().is_ok());
    assert_eq!((mode(cache), mode(&host.perf_cache)), (0o700, 0o700));
    // And the work folder again, as the next command has it.
    assert_eq!(the_work_folder(&host).expect("again"), work);
}

/// A cache folder that an earlier harness left open to be read is closed by
/// whichever comes first, and the launcher is ready, what was there kept.
#[test]
fn a_cache_folder_left_readable_is_closed_and_used() {
    use std::os::unix::fs::PermissionsExt;
    for work_first in [true, false] {
        let Some(home) = TempDir::a_home("held-left").filter(|_| confined()) else {
            return;
        };
        let host = HostDirs::of_a_new_home(home.path());
        let cache = host.perf_cache.parent().expect("the cache folder");
        // As it was made before: the work folder and all above it at once.
        std::fs::create_dir_all(&host.work).expect("folders");
        std::fs::write(host.work.join("left"), "kept").expect("written");
        std::fs::set_permissions(cache, std::fs::Permissions::from_mode(0o755)).expect("mode");
        if work_first {
            the_work_folder(&host).expect("the work folder");
            assert_eq!(mode(cache), 0o700);
        }
        launcher(&host, What::TestProgram).expect("the launcher");
        assert_eq!((mode(cache), mode(&host.perf_cache)), (0o700, 0o700));
        assert!(host.work.join("left").exists());
    }
}

/// One that others can write, or a link in its place, is refused to the
/// launcher, named whole, with what to do; nothing in it is used or changed.
/// The work folder's own rules are as they were: it may lie in the first, and
/// not behind the second.
#[test]
fn a_cache_folder_others_could_have_changed_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let Some(home) = TempDir::a_home("held-refused").filter(|_| confined()) else {
        return;
    };
    let host = HostDirs::of_a_new_home(home.path());
    let cache = host.perf_cache.parent().expect("the cache folder");
    let words = || {
        let refused = launcher(&host, What::TestProgram).expect_err("refused");
        refused.to_string()
    };
    let begins = format!(
        "no test program was run, for the small helper that runs test programs cannot be made \
         ready: {} ",
        cache.display()
    );
    std::fs::create_dir_all(cache).expect("folder");
    std::fs::set_permissions(cache, std::fs::Permissions::from_mode(0o775)).expect("mode");
    the_work_folder(&host).expect("as it was");
    let said = words();
    let wrong = format!("{begins}can be written by others than you (its mode is 775), ");
    assert!(said.starts_with(&wrong), "{said}");
    assert!(
        said.contains(": remove it, and the harness makes"),
        "{said}"
    );
    assert_eq!(mode(cache), 0o775);
    assert!(!host.perf_cache.exists());

    let elsewhere = home.path().join("elsewhere");
    std::fs::rename(cache, &elsewhere).expect("moved");
    std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o755)).expect("mode");
    std::os::unix::fs::symlink(&elsewhere, cache).expect("link");
    let work = the_work_folder(&host).expect_err("refused").to_string();
    assert!(work.contains("is a link or passes through one"), "{work}");
    let said = words();
    let wrong = format!("{begins}is a link, ");
    assert!(said.starts_with(&wrong), "{said}");
    assert!(said.contains(": remove the link, and"), "{said}");
    assert_eq!(mode(&elsewhere), 0o755);
    assert!(!elsewhere.join("perf").exists());

    // What the words say to do is enough.
    std::fs::remove_file(cache).expect("the link removed");
    launcher(&host, What::TestProgram).expect("the launcher");
}

/// A launcher changed after it was built is not run, and is built anew.
#[test]
fn a_changed_launcher_is_not_run() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-changed");
    let folder = lab.folder("run");
    let fence = with_launcher(&lab, &folder, "int main(void) { return 0; }");
    std::fs::write(&fence.launcher.program.path, "other").expect("written");
    let words = lab.run(&fence, "plain", "0", 60).expect_err("not run");
    assert!(words.to_string().contains("changed after it was built"));
    assert!(!may_be_written_in(&folder));
}

/// The record is read strictly: what is missing or strange is no run.
#[test]
fn a_record_is_read_strictly() {
    let whole = "started\nended\nstatus 11\nforked 1\nwitness 1\nlists 9\nleft 0\nend\n";
    let record = Record {
        status: 11,
        forked: true,
        witnessed: true,
        lists: 9,
    };
    let ended = true;
    assert_eq!(parse(whole), Said::Record { record, ended });
    let not = whole.replace("ended\n", "");
    let ended = false;
    assert_eq!(parse(&not), Said::Record { record, ended });
    for line in [
        "status 11\n",
        "forked 1\n",
        "witness 1\n",
        "lists 9\n",
        "left 0\n",
    ] {
        assert_eq!(parse(&whole.replace(line, "")), Said::Nothing, "{line}");
        let word = line.split(' ').next().expect("a word");
        let odd = whole.replace(line, &format!("{word} -\n"));
        assert_eq!(parse(&odd), Said::Nothing, "{line}");
    }
    assert_eq!(parse(&whole.replace("left 0", "left 3")), Said::Left(3));
    assert_eq!(parse("started\nstrange 1\nend\n"), Said::Nothing);
    assert_eq!(
        parse("unstarted fork: no more\nend\n"),
        Said::Unstarted("fork: no more".into())
    );
    for (alive, line) in [(false, ""), (true, "alive\n")] {
        let why = "kqueue: x".to_string();
        let text = format!("error kqueue: x\n{line}end\n");
        assert_eq!(parse(&text), Said::Fault { why, alive });
    }
}

/// It only asks. A child of its own ended and was waited for, so nobody has its
/// number (or a new process has it by now, which is of no run). On macOS 27.0.1
/// `sandbox_check` said 1 to every question about it, "may not": the two
/// refusals are as the run's, and what it may read tells it from the run.
#[test]
fn a_process_that_has_ended_is_not_of_the_run() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-ended");
    let main = r#"
        #include <stdio.h>
        #include <sys/wait.h>
        int main(int argc, char **argv) {
          const struct marks m = {argv[1], argv[2], argv[3]};
          int type = FILTER_PATH | SANDBOX_CHECK_NO_REPORT;
          pid_t pid = fork();
          if (pid == 0) _exit(0);
          if (pid < 0 || waitpid(pid, NULL, 0) != pid) return 1;
          printf("%d %d %d: %d\n", sandbox_check(pid, "file-read-data", type, m.inside),
                 sandbox_check(pid, "file-read-data", type, m.outside),
                 sandbox_check(pid, "file-read-data", type, m.beside), answers_as_the_run(pid, &m));
          return 0;
        }
    "#;
    let source = format!(
        "{}{}{main}",
        include_str!("../send_signal.c"),
        include_str!("../run_end.c")
    );
    let fence = lab.fence(Kind::Run, &lab.folder("run"));
    let out = Command::new(built(&lab.root, "ended", &source))
        .args(fence.marks())
        .output()
        .expect("it runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.ends_with(": 0\n"), "{said}");
}

/// The questions with a stand-in for the system, which asks and signals
/// nothing: only a process that answers "no, no, yes, no" is of the run. One
/// that puts itself into another sandbox while it is asked is not, whichever
/// question that falls before; and neither is a number that was the run's and
/// is given to a process in no sandbox meanwhile.
#[test]
fn a_process_that_enters_another_sandbox_meanwhile_is_not_of_the_run() {
    let tmp = TempDir::new("held-questions");
    // In the place of the system's own: the answers for what is asked about,
    // from question `turn` on those of the second sandbox.
    let stand_in = r#"
        #include <stdio.h>
        #include <string.h>
        static const int SANDBOX_CHECK_NO_REPORT = 0;
        static int answers[2][3], turn, asked;
        static int sandbox_check(int pid, const char *what, int type, const char *path) {
          return answers[asked++ >= turn][strcmp(path, "outside") == 0 ? 1 : strcmp(path, "beside") == 0 ? 2 : 0];
        }
    "#;
    let source = include_str!("../run_end.c");
    let from = source.find("extern int sandbox_check").expect("there");
    let to = source.find("#define FILTER_PATH").expect("there");
    let main = r#"
        int main(void) {
          const struct marks m = {"inside", "outside", "beside"};
          /* No sandbox, the run's, and another program's, as which a process that
             has ended answers too; 0 is "it may". */
          const int none[] = {0, 0, 0}, run[] = {0, 1, 1}, other[] = {1, 1, 1};
          const int *const from[] = {none, none, none, run, other}, *const to[] = {none, run, other, none, none};
          for (int i = 0; i < 5; i++) {
            for (turn = 0; turn < 5; turn++) {
              memcpy(answers[0], from[i], sizeof none);
              memcpy(answers[1], to[i], sizeof none);
              asked = 0;
              printf("%d", answers_as_the_run(2, &m));
            }
            printf(" ");
          }
          return 0;
        }
    "#;
    let source = format!(
        "{}{}{stand_in}{}{main}",
        include_str!("../send_signal.c"),
        &source[..from],
        &source[to..]
    );
    let out = Command::new(built(tmp.path(), "questions", &source))
        .output()
        .expect("it runs");
    // Into the run's own: of the run from the first question on; later it is
    // found in the next list. Into another's: never. The run's number given
    // away: of the run only when that comes after the last question. One that
    // nobody had, given away: never.
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(said, "00000 10000 00000 00001 00000 ");
}
