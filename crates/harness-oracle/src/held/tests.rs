use super::*;
use crate::exec::scrubbed_command;
use crate::sandbox::{render_run_profile, render_score_profile, RunSpec};
use crate::testutil::TempDir;
use std::os::unix::fs::OpenOptionsExt;

/// The program under test. `gone`, a named pipe the test reads, is opened
/// before anything else, so that every process the program makes holds it: the
/// pipe is at its end only when all of them are gone. The arguments are how a
/// second process is made, and how the program then ends; it ends only when
/// that process said that it is where it was sent, but for `at-once`.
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
  alarm(60);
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
  if (strcmp(end, "waits") == 0) for (;;) pause();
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

    fn profile(&self, score: bool, folder: &Path) -> String {
        let spec = RunSpec {
            host: &self.host,
            target_root: self.tmp.path(),
            bin: &self.program,
            read_files: &[],
            tmpdir: folder,
        };
        match score {
            true => render_score_profile(&spec),
            false => render_run_profile(&spec),
        }
        .expect("renders")
    }

    fn fence(&self, score: bool, folder: &Path) -> Fence {
        Fence::new(self.profile(score, folder), &self.host, folder).expect("a fence")
    }

    fn argv(&self, way: &str, end: &str) -> Vec<String> {
        let program = self.program.to_str().expect("UTF-8");
        [program, way, end].map(str::to_string).to_vec()
    }

    /// One run in `folder`, stopped after `secs`.
    fn run(&self, fence: &Fence, way: &str, end: &str, secs: u64) -> Result<Held, Error> {
        let argv = fence.command(&self.argv(way, end)).expect("a command");
        let cmd = scrubbed_command(&argv, exec::BUILT_ENV, &fence.folder).expect("a command");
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

fn ran(held: Result<Held, Error>) -> (ChildOutput, Record) {
    match held {
        Ok(Held::Ran(out, record)) => (out, record),
        other => panic!("{other:?}"),
    }
}

/// Whichever way a second process is made and wherever it goes, it is gone when
/// the run has ended, in both profiles; the launcher knows of each that it was
/// made, and searches for nothing when none was.
#[test]
fn what_a_program_started_is_gone_when_its_run_has_ended() {
    if !confined() {
        return;
    }
    let lab = Lab::new("held-ways");
    for score in [false, true] {
        for way in WAYS {
            let what = format!("{way}, score {score}");
            let folder = lab.folder(&format!("{way}-{score}"));
            let gone = Gone::open(&folder);
            let (out, record) = ran(lab.run(&lab.fence(score, &folder), way, "0", 60));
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
    for i in 0..20 {
        let folder = lab.folder(&format!("run-{i}"));
        let gone = Gone::open(&folder);
        let fence = lab.fence(i % 2 == 1, &folder);
        let (out, record) = ran(lab.run(&fence, "at-once", "0", 60));
        let ended = matches!(out.end, ChildEnd::Exited(s) if s.success());
        assert!(ended && record.forked && record.witnessed, "{i}: {out:?}");
        // The other had the time to say that it is there, or not.
        assert!(gone.read().1, "{i}: a process is left");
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
    let cmd = scrubbed_command(&line, exec::BUILT_ENV, &fence.folder).expect("a command");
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
        ("#define WITNESS_MS 10000", "#define WITNESS_MS 3000"),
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
            None => lab.fence(false, &folder),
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
    assert!(words.contains(MAY_BE_ALIVE), "{words}");
    assert_eq!(gone.read(), (b"hw".to_vec(), true));
    NOT_ENDED.lock().expect("no panic").remove(&folder);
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
        assert!(words.contains(MAY_BE_ALIVE), "{way}: {words}");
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
        NOT_ENDED.lock().expect("no panic").remove(&folder);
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
        let secs = if end == "waits" { 1 } else { 60 };
        let folder = lab.folder(&format!("{i}"));
        // As it was: the same profile, no launcher.
        let argv = sandbox::wrap(&lab.profile(false, &folder), &lab.argv("plain", end));
        let cmd = scrubbed_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
        let gone = Gone::open(&folder);
        let secs_limit = Duration::from_secs(secs);
        let wait = exec::Wait::Built;
        let before = exec::run_with_timeout(cmd, "program", secs_limit, 1 << 20, false, wait)
            .expect("it runs");
        drop(gone);
        for way in ["plain", "setsid"] {
            let what = format!("{end} after {way}");
            let gone = Gone::open(&folder);
            let (out, record) = ran(lab.run(&lab.fence(false, &folder), way, end, secs));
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
            assert!(gone.read().1, "{what}: a process is left");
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

/// What a program that asks for a group or a session of its own is told
/// otherwise since the launcher starts it. It leads a session, and of such a
/// process `setpgid(0, 0)` is refused; before, it led a group, and that call
/// changed nothing and said 0. `setpgrp()` says its number, as it did, and
/// `setsid()` is refused, as it was. A child it makes may have either, as
/// before.
#[test]
fn a_program_is_told_that_it_may_not_make_a_group_of_its_own() {
    if !confined() {
        return;
    }
    let mut lab = Lab::new("held-groups");
    lab.program = built(&lab.root, "groups", GROUPS);
    let folder = lab.folder("run");
    // As it was: the same profile, no launcher.
    let argv = sandbox::wrap(&lab.profile(false, &folder), &lab.argv("", ""));
    let cmd = scrubbed_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
    let (limit, wait) = (Duration::from_secs(60), exec::Wait::Built);
    let before =
        exec::run_with_timeout(cmd, "program", limit, 1 << 20, false, wait).expect("it runs");
    let (now, _) = ran(lab.run(&lab.fence(false, &folder), "", "", 60));
    for out in [&before, &now] {
        let ended = matches!(out.end, ChildEnd::Exited(s) if s.success());
        assert!(ended, "{out:?}");
    }
    let refused = "Operation not permitted";
    // What is told of its session, and of `setpgid(0, 0)`: all that differs.
    let told = |its_session: u8, group: &str| {
        format!(
            "leads its group: 1, its session: {its_session}\n\
             itself: setpgid(0, 0): {group}\n\
             itself: setpgrp(): its number\n\
             itself: setsid(): {refused}\n\
             a child: setpgid(0, 0): 0\n\
             a child: setpgrp(): its number\n\
             a child: setsid(): its number\n"
        )
    };
    assert_eq!(String::from_utf8_lossy(&before.stdout), told(0, "0"));
    assert_eq!(String::from_utf8_lossy(&now.stdout), told(1, refused));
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
            let ended = exec::kill_live_process_groups();
            std::process::exit(if ended == 1 { 7 } else { 8 });
        }
    });
    let ran = lab.run(&lab.fence(false, &folder), "setsid", "waits", 600);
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
    for killed in [true, false] {
        end_a_harness(killed);
    }
}

fn end_a_harness(killed: bool) {
    let lab = Lab::new("held-killed");
    let folder = lab.folder("run");
    // What the ended harness could not remove goes with this test's folder.
    let its_tmp = lab.root.join("tmp");
    std::fs::create_dir(&its_tmp).expect("a folder");
    let mut harness = Command::new(std::env::current_exe().expect("this program"))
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
        // says that it is there.
        let mut file = File::open(pipe).expect("the pipe");
        let mut said = [0u8; 1];
        let _ = done.send(file.read(&mut said).expect("read"));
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
    assert_eq!(there, Ok(1), "the second process was there");
    // One run was counted, and had ended before the harness went on.
    assert_eq!(code, (!killed).then_some(7));
    assert_eq!(wait.recv_timeout(long), Ok(0), "all of them are gone");
}

/// A fence around `lab`'s program with another launcher than its own.
fn with_launcher(lab: &Lab, folder: &Path, source: &str) -> Fence {
    let mut fence = lab.fence(false, folder);
    let program = built(&lab.root, "stand-in", source);
    fence.launcher = Arc::new(Launcher {
        program: Hashed::new(&program).expect("hashed"),
        _shared: None,
    });
    fence
}

/// A launcher that says nothing, ends without its record, or says what cannot be
/// read: never a run that ended, always an error that says that processes may
/// be alive, and the run's folder is left alone.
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
        let cmd = scrubbed_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
        let (limit, short) = (Duration::from_secs(60), Duration::from_millis(300));
        let patience = (short, OUTPUTS_END);
        let ran = run_live(&fence, cmd, "program", limit, 1 << 20, patience);
        let words = ran.expect_err("not a run").to_string();
        assert!(words.starts_with("running a test program: "), "{words}");
        assert!(words.contains(MAY_BE_ALIVE), "{i}: {words}");
        assert_eq!(words.contains("2 process(es)"), i == 3, "{words}");
        assert!(may_be_written_in(&folder) && may_be_written_in(&lab.root));
        crate::featuremap::drop_live_dir(&folder);
        assert!(folder.join("gone").exists(), "the folder is left as it is");
        // This test knows that nothing ran there.
        NOT_ENDED.lock().expect("no panic").remove(&folder);
    }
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
        let cmd = scrubbed_command(&argv, exec::BUILT_ENV, &folder).expect("a command");
        let (limit, patience) = (Duration::from_secs(60), (PATIENCE, Duration::from_secs(1)));
        let ran = run_live(&fence, cmd, "program", limit, 1 << 20, patience);
        let words = ran.expect_err("not a run").to_string();
        assert!(
            words.contains("the program's output open"),
            "{name}: {words}"
        );
        assert!(words.contains(MAY_BE_ALIVE), "{name}: {words}");
        assert!(may_be_written_in(&folder), "{name}");
        crate::featuremap::drop_live_dir(&folder);
        assert!(folder.join("gone").exists(), "the folder is left as it is");
        NOT_ENDED.lock().expect("no panic").remove(&folder);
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
    let fence = lab.fence(false, &folder);
    std::fs::remove_dir(fence.marks.beside()).expect("it was empty");
    let words = lab.run(&fence, "fork", "0", 60).expect_err("not run");
    let words = words.to_string();
    assert!(words.contains("the empty folder beside"), "{words}");
    assert!(words.ends_with("; nothing was run"), "{words}");
    assert!(!may_be_written_in(&folder));

    // The score profile without the added lines may read that folder.
    for (end, secs) in [("0", 60), ("waits", 1)] {
        let folder = lab.folder(&format!("no-line-{end}"));
        let mut fence = lab.fence(true, &folder);
        fence.profile = lab.profile(true, &folder);
        let gone = Gone::open(&folder);
        let words = lab.run(&fence, "fork", end, secs).expect_err("no result");
        let words = words.to_string();
        assert!(words.contains("not told from others"), "{end}: {words}");
        assert!(words.contains(MAY_BE_ALIVE), "{end}: {words}");
        assert!(gone.read().1, "{end}: its group was ended");
        assert!(may_be_written_in(&folder));
        NOT_ENDED.lock().expect("no panic").remove(&folder);
    }
    // One that makes no process is not asked about.
    let folder = lab.folder("no-line-plain");
    let mut fence = lab.fence(true, &folder);
    fence.profile = lab.profile(true, &folder);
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
    for score in [false, true] {
        let folder = lab.folder(&format!("run-{score}"));
        let (out, _) = ran(lab.run(&lab.fence(score, &folder), "", "", 60));
        let refused = "-1: Operation not permitted; it could read: 1, and can: 1\n";
        assert_eq!(String::from_utf8_lossy(&out.stdout), refused, "{score}");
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
    let fence = lab.fence(false, &folder);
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
    let fence = lab.fence(false, &lab.folder("run"));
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
