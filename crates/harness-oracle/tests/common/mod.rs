//! Shared helpers for the oracle's integration tests.
#![allow(dead_code)]

pub mod two;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A unique scratch directory, removed on drop when the test passes (see
/// [`remove_unless_failed`]).
///
/// Deliberately NOT under the system temp dir: it lives in cargo's
/// `CARGO_TARGET_TMPDIR` (inside the workspace `target/`), i.e. where real
/// targets live — under the user's home and outside every location the
/// sandbox lets children write by default. Only there do the profile's
/// home-read exceptions and write allow-rules actually get exercised; in
/// `/tmp` everything is readable and writable anyway and a broken profile
/// would go unnoticed.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> TempDir {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "ruharness-oracle-it-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        TempDir(dir.canonicalize().expect("canonical temp dir"))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        remove_unless_failed(std::slice::from_ref(&self.0));
    }
}

// ----- scratch folders: removed when the test passes ----------------------
//
// Every folder an integration test makes (here and in harness-cli's tests,
// which include this file) is removed when the test PASSES and kept when it
// FAILS: a failing test's folder is what one reads to understand it.
// `RUHARNESS_KEEP_TEST_FOLDERS=1` keeps every folder, passing tests' too.
// Removal is best effort: folders a test made read-only are made writable
// first, and what still cannot be removed is left — never failing a test
// that passed.

/// The guard of a scratch folder a test made (and of its siblings, added
/// with [`Scratch::also`]): removed on drop by [`remove_unless_failed`].
/// Keep it alive to the end of the test (`let root = scratch(..)`); it
/// derefs to the folder's path.
pub struct Scratch {
    path: PathBuf,
    also: Vec<PathBuf>,
}

impl Scratch {
    /// The guard of `path` (made already, or about to be).
    pub fn new(path: impl Into<PathBuf>) -> Scratch {
        Scratch {
            path: path.into(),
            also: Vec::new(),
        }
    }

    /// Remove `other` too (a sibling such as `<folder>.home`).
    pub fn also(mut self, other: impl Into<PathBuf>) -> Scratch {
        self.also.push(other.into());
        self
    }
}

impl std::ops::Deref for Scratch {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.path
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for Scratch {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let mut paths = vec![self.path.clone()];
        paths.extend(self.also.iter().cloned());
        remove_unless_failed(&paths);
    }
}

/// A pipe with a name that tells each run of a program the harness built, in
/// turn, whether it goes on: the C of [`Turns::c`] waits for one letter, goes
/// on when it is `x`, and never ends otherwise, nor when nothing is said. No
/// clock is asked, so a slow start changes no turn. In a folder of the test's
/// own among the system's temporary ones, since a run may not read the
/// project.
pub struct Turns {
    dir: Scratch,
    /// Open both ways, so nothing waits here, and what no run took yet stays.
    pipe: std::fs::File,
}

impl Turns {
    pub fn new(tag: &str) -> Turns {
        let dir = Scratch::new(std::env::temp_dir().join(format!(
            "ruharness-turns-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        )));
        std::fs::create_dir_all(&*dir).expect("the folder of the turns");
        let path = dir.join("turns");
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.expect("mkfifo").success());
        let pipe = (std::fs::OpenOptions::new().read(true).write(true))
            .open(&path)
            .expect("the pipe");
        Turns { dir, pipe }
    }

    /// The folder: what else the runs are to find goes here.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// What the next runs are told, one letter each.
    pub fn say(&self, turns: &str) {
        std::io::Write::write_all(&mut &self.pipe, turns.as_bytes()).expect("said");
    }

    /// Take back what was said and no run took. No run is waiting.
    pub fn take_back(&self) {
        self.say("e");
        let mut got = [0u8; 1];
        while got != *b"e" {
            std::io::Read::read_exact(&mut &self.pipe, &mut got).expect("taken back");
        }
    }

    /// Statements that wait for this run's turn (`fcntl.h`, `unistd.h`).
    pub fn c(&self) -> String {
        format!(
            "char got = 0;\n  int turn = open(\"{}\", O_RDONLY);\n  \
             if (turn < 0 || read(turn, &got, 1) != 1 || got != 'x') for (;;) sleep(1);\n  \
             close(turn);",
            self.dir.join("turns").display()
        )
    }
}

/// Remove `paths` unless the test is failing (this thread is panicking:
/// they are kept and named on stderr) or `RUHARNESS_KEEP_TEST_FOLDERS=1`.
pub fn remove_unless_failed(paths: &[PathBuf]) {
    if std::thread::panicking() {
        for p in paths.iter().filter(|p| p.exists()) {
            eprintln!("kept the failing test's folder: {}", p.display());
        }
        return;
    }
    if std::env::var_os("RUHARNESS_KEEP_TEST_FOLDERS").is_some_and(|v| v == "1") {
        return;
    }
    for p in paths {
        make_writable(p);
        let _ = std::fs::remove_dir_all(p);
    }
}

/// `path` and every folder under it writable by its owner, so their
/// entries can be removed; links are not followed. Best effort.
fn make_writable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let mode = meta.permissions().mode();
    if mode & 0o700 != 0o700 {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o700));
    }
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            make_writable(&e.path());
        }
    }
}

/// Recursive copy skipping build outputs and VCS data, so the repo's own
/// ledger is never touched by a test.
pub fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("create dst");
    for entry in std::fs::read_dir(src).expect("read src") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "build" || name_str == "target" || name_str == ".git" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir(&from, &to);
        } else {
            std::fs::copy(&from, &to).expect("copy file");
        }
    }
}

pub fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent");
    }
    std::fs::write(path, text).expect("write file");
}
