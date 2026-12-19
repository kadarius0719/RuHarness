//! Test support: the scratch folders tests make, kept in one list so a test
//! that passes leaves nothing behind and a test that fails keeps what it made.
//!
//! A test helper calls [`register`] with each folder it makes; the folder is
//! listed under the thread that made it. The design rests on this: libtest
//! (Rust 1.94.1, `library/test/src/lib.rs`, `run_test`) runs every test on
//! its own spawned thread, also with `--test-threads=1`, and joins that
//! thread before it reports the test; so no test runs on the main thread,
//! and a thread-local's drop runs at each test's end. There is no exit hook
//! (it would take unsafe code, which the crates forbid): a folder made on
//! a thread that outlives the process is not removed.
//! When that thread ends, its folders are removed, unless the thread
//! panicked: a panic hook, chained once onto the one already there, marks
//! the panicking thread's folders as kept and names them on stderr.
//! `RUHARNESS_KEEP_TEST_FOLDERS=1` keeps every folder. Removal is best
//! effort: read-only parts are made writable first, and what still cannot be
//! removed is left without failing anything.
//!
//! A test that panics on purpose and catches it (or a `#[should_panic]`
//! test) keeps its folders like a failing one; such a test calls
//! [`forget_kept`] at its end.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, Once};
use std::thread::ThreadId;

/// The variable that keeps every test folder.
pub const KEEP_ENV: &str = "RUHARNESS_KEEP_TEST_FOLDERS";

struct Entry {
    path: PathBuf,
    thread: ThreadId,
    kept: bool,
}

static LIST: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

fn list() -> MutexGuard<'static, Vec<Entry>> {
    LIST.lock().unwrap_or_else(|e| e.into_inner())
}

/// The calling thread's guard: dropped when the thread ends.
struct ThreadEnd(ThreadId);

impl Drop for ThreadEnd {
    fn drop(&mut self) {
        let mine: Vec<Entry> = {
            let mut all = list();
            let (mine, rest) = std::mem::take(&mut *all)
                .into_iter()
                .partition(|e| e.thread == self.0);
            *all = rest;
            mine
        };
        if keep_all() {
            return;
        }
        for e in mine.into_iter().filter(|e| !e.kept) {
            remove(&e.path);
        }
    }
}

thread_local! {
    static END: ThreadEnd = ThreadEnd(std::thread::current().id());
}

/// Whether `RUHARNESS_KEEP_TEST_FOLDERS=1` keeps every folder.
pub fn keep_all() -> bool {
    std::env::var_os(KEEP_ENV).is_some_and(|v| v == "1")
}

/// List `path`, a folder the calling thread's test made: removed when the
/// thread ends, kept when it panicked. Returns `path`.
pub fn register(path: impl Into<PathBuf>) -> PathBuf {
    let path = path.into();
    HOOK.call_once(|| {
        let earlier = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            mark_kept();
            earlier(info);
        }));
    });
    END.with(|_| ());
    let thread = std::thread::current().id();
    let mut all = list();
    if !all.iter().any(|e| e.thread == thread && e.path == path) {
        all.push(Entry {
            path: path.clone(),
            thread,
            kept: false,
        });
    }
    path
}

/// The panic hook's part: the panicking thread's folders are kept, and named.
fn mark_kept() {
    let thread = std::thread::current().id();
    let mut all = list();
    for e in all.iter_mut().filter(|e| e.thread == thread && !e.kept) {
        e.kept = true;
        if e.path.exists() {
            eprintln!("kept the failing test's folder: {}", e.path.display());
        }
    }
}

/// For a test that panics on purpose and catches it: its folders are
/// removed at its end after all.
pub fn forget_kept() {
    let thread = std::thread::current().id();
    for e in list().iter_mut().filter(|e| e.thread == thread) {
        e.kept = false;
    }
}

/// For a guard dropped before its thread ends: remove `path` now, unless
/// the thread is panicking (its folders are kept) or every folder is kept.
pub fn remove_unless_failed(path: &Path) {
    if !std::thread::panicking() && !keep_all() {
        remove(path);
    }
}

/// Remove `path` and all it holds, best effort.
/// A file (or a link) is removed itself, never what a link points to.
pub fn remove(path: &Path) {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => {
            make_writable(path);
            let _ = std::fs::remove_dir_all(path);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(path);
        }
        Err(_) => {}
    }
}

/// Give the owner write and search on every folder under `path` (a test may
/// leave one read-only), never following a link.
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
        for entry in entries.flatten() {
            make_writable(&entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ruharness-test-folders-{tag}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        dir
    }

    /// A thread that ends normally takes its folders with it, also a
    /// read-only one; a panicking one keeps them.
    #[test]
    fn a_passing_thread_removes_its_folders_a_failing_one_keeps_them() {
        if keep_all() {
            return;
        }
        let passing = folder("passing");
        let p = passing.clone();
        std::thread::spawn(move || {
            register(&p);
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(p.join("inner"), std::fs::Permissions::from_mode(0o500))
                .unwrap();
        })
        .join()
        .unwrap();
        assert!(!passing.exists(), "a passing thread's folder is removed");

        let failing = folder("failing");
        let f = failing.clone();
        let joined = std::thread::spawn(move || {
            register(&f);
            panic!("failing on purpose");
        })
        .join();
        assert!(joined.is_err());
        let kept = failing.exists();
        remove(&failing);
        assert!(kept, "a failing thread's folder is kept");
    }
}
