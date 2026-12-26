//! The fresh copy of the project a run is made in.

use crate::exec;
use harness_core::error::Error;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What is left out of the copy, at the top of the project: the harness's
/// own folder, and git's.
pub(crate) const LEFT_OUT: [&str; 2] = [harness_core::ledger::MIGRATION_DIR, ".git"];

/// What a copy held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Copied {
    /// A digest of every entry's path, kind, permissions, size and time (a
    /// link's: where it points): two copies with the same one were made of
    /// the same project.
    pub digest: String,
    /// Entries that are no file, folder or link (a socket, a named pipe, a
    /// device): not copied, project-relative.
    pub skipped: Vec<String>,
}

/// Copy the project at `from` into `to`, a new folder: every file with its
/// permissions and its time (`make` compares times), every folder, every link
/// as the link it is, never what it points to. A lock (Finder's "Locked") is not
/// taken along: the copy is the run's to change and the harness's to remove.
pub(crate) fn copy_project(from: &Path, to: &Path) -> Result<Copied, Error> {
    let mut walk = Walk {
        root: from,
        listing: Vec::new(),
        skipped: Vec::new(),
    };
    walk.folder(from, to, true)?;
    Ok(Copied {
        digest: harness_core::hash::bytes_hash(&walk.listing),
        skipped: walk.skipped,
    })
}

struct Walk<'a> {
    root: &'a Path,
    listing: Vec<u8>,
    skipped: Vec<String>,
}

impl Walk<'_> {
    fn note(&mut self, path: &Path, meta: &std::fs::Metadata, what: &[u8]) {
        use std::os::unix::ffi::OsStrExt;
        let rel = path.strip_prefix(self.root).unwrap_or(path);
        let time = (meta.mtime(), meta.mtime_nsec());
        for part in [
            rel.as_os_str().as_bytes(),
            format!("{:o} {} {time:?}", meta.mode(), meta.len()).as_bytes(),
            what,
        ] {
            self.listing
                .extend_from_slice(&(part.len() as u64).to_le_bytes());
            self.listing.extend_from_slice(part);
        }
    }

    fn folder(&mut self, from: &Path, to: &Path, top: bool) -> Result<(), Error> {
        let meta = std::fs::symlink_metadata(from).map_err(|e| Error::io(from, e))?;
        std::fs::create_dir(to).map_err(|e| Error::io(to, e))?;
        let mut names: Vec<std::ffi::OsString> = Vec::new();
        for entry in std::fs::read_dir(from).map_err(|e| Error::io(from, e))? {
            names.push(entry.map_err(|e| Error::io(from, e))?.file_name());
        }
        names.sort();
        for name in names {
            if exec::cancelled() {
                return Err(Error::Interrupted);
            }
            if top && LEFT_OUT.iter().any(|left| name == *left) {
                continue;
            }
            self.entry(&from.join(&name), &to.join(&name))?;
        }
        if !top {
            self.note(from, &meta, b"folder");
        }
        // Last: a folder the project keeps read-only is filled first, and
        // filling it changes its time.
        set_times(to, meta.modified().ok());
        std::fs::set_permissions(to, std::fs::Permissions::from_mode(meta.mode() & 0o777))
            .map_err(|e| Error::io(to, e))
    }

    fn entry(&mut self, from: &Path, to: &Path) -> Result<(), Error> {
        let meta = std::fs::symlink_metadata(from).map_err(|e| Error::io(from, e))?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            let points: PathBuf = std::fs::read_link(from).map_err(|e| Error::io(from, e))?;
            std::os::unix::fs::symlink(&points, to).map_err(|e| Error::io(to, e))?;
            use std::os::unix::ffi::OsStrExt;
            self.note(from, &meta, points.as_os_str().as_bytes());
        } else if kind.is_dir() {
            self.folder(from, to, false)?;
        } else if kind.is_file() {
            if locked(&meta) {
                copy_bytes(from, to)?;
            } else {
                std::fs::copy(from, to).map_err(|e| Error::io(from, e))?;
            }
            set_times(to, meta.modified().ok());
            // Never the set-user-id bit: the run could not start it anyway.
            std::fs::set_permissions(to, std::fs::Permissions::from_mode(meta.mode() & 0o777))
                .map_err(|e| Error::io(to, e))?;
            self.note(from, &meta, b"file");
        } else {
            let rel = from.strip_prefix(self.root).unwrap_or(from);
            self.skipped.push(rel.display().to_string());
        }
        Ok(())
    }
}

/// Whether the file may not be changed or removed, whatever its permissions:
/// `chflags` `uchg`, `uappnd`, `schg` or `sappnd` (`sys/stat.h`).
#[cfg(target_os = "macos")]
fn locked(meta: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt as _;
    meta.st_flags() & (0x2 | 0x4 | 0x2_0000 | 0x4_0000) != 0
}

#[cfg(not(target_os = "macos"))]
fn locked(_: &std::fs::Metadata) -> bool {
    false
}

/// Copy what the file holds and nothing else of it: [`std::fs::copy`] makes a
/// clone on macOS, and a clone has the lock too.
fn copy_bytes(from: &Path, to: &Path) -> Result<(), Error> {
    let mut held = std::fs::File::open(from).map_err(|e| Error::io(from, e))?;
    let mut made = std::fs::File::create_new(to).map_err(|e| Error::io(to, e))?;
    std::io::copy(&mut held, &mut made).map_err(|e| Error::io(from, e))?;
    Ok(())
}

/// Give the copy the time of what it was copied from. Best effort: an older
/// file system may refuse, and only `make` would notice.
fn set_times(path: &Path, modified: Option<SystemTime>) {
    if let (Some(time), Ok(file)) = (modified, std::fs::File::open(path)) {
        let _ = file.set_modified(time);
    }
}

/// Empty and remove the folder `dir`, folders a test made unwritable too.
pub(crate) fn remove(dir: &Path) -> Result<(), Error> {
    if std::fs::symlink_metadata(dir).is_err() {
        return Ok(());
    }
    make_writable(dir);
    std::fs::remove_dir_all(dir).map_err(|e| Error::io(dir, e))
}

/// `path` and every folder under it readable and writable by its owner; a link
/// that is there when it is looked at is not followed. A process that outlived
/// the run could put one there after the look (docs/SCHEMAS.md, "The
/// confinements of what the harness runs"). Best effort.
fn make_writable(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    if meta.mode() & 0o700 != 0o700 {
        let mode = std::fs::Permissions::from_mode(meta.mode() & 0o777 | 0o700);
        let _ = std::fs::set_permissions(path, mode);
    }
    for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
        make_writable(&entry.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        std::fs::write(path, text).expect("written");
    }

    #[test]
    fn a_copy_keeps_times_permissions_and_links_and_leaves_two_folders_out() {
        let tmp = TempDir::new("own-tests-copy");
        let (from, to) = (tmp.path().join("p"), tmp.path().join("c"));
        write(&from.join("src/a.c"), "a");
        write(&from.join("t.sh"), "#!/bin/sh\n");
        write(&from.join("migration/plan.toml"), "x");
        write(&from.join(".git/HEAD"), "x");
        write(&from.join("sub/migration/kept"), "x");
        write(&from.join("ro/f"), "x");
        write(&tmp.path().join("outside"), "secret");
        std::os::unix::fs::symlink("../outside", from.join("out")).expect("link");
        std::os::unix::fs::symlink("nowhere", from.join("broken")).expect("link");
        // A named pipe, not a socket: a socket's path may not be a long one.
        let made = std::process::Command::new("/usr/bin/mkfifo")
            .arg(from.join("pipe"))
            .status();
        assert!(made.expect("mkfifo starts").success());
        let old = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        for (path, mode) in [("t.sh", 0o755), ("src/a.c", 0o444), ("ro", 0o555)] {
            let path = from.join(path);
            set_times(&path, Some(old));
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).expect("mode");
        }

        let copied = copy_project(&from, &to).expect("copied");
        assert_eq!(copied.skipped, ["pipe"]);
        for gone in ["migration", ".git", "pipe"] {
            assert!(!to.join(gone).exists(), "{gone}");
        }
        for (path, mode) in [("t.sh", 0o755), ("src/a.c", 0o444), ("ro", 0o555)] {
            let meta = std::fs::metadata(to.join(path)).expect("there");
            assert_eq!(meta.mode() & 0o777, mode, "{path}");
            assert_eq!(meta.modified().expect("time"), old, "{path}");
        }
        assert!(to.join("sub/migration/kept").is_file() && to.join("ro/f").is_file());
        for (link, points) in [("out", "../outside"), ("broken", "nowhere")] {
            let points_to = std::fs::read_link(to.join(link)).expect("a link");
            assert_eq!(points_to, Path::new(points));
        }

        // The same project gives the same digest; one changed file another.
        remove(&to).expect("removed, its read-only folder too");
        assert!(!to.exists());
        let again = copy_project(&from, &to).expect("copied");
        assert_eq!(again.digest, copied.digest);
        remove(&to).expect("removed");
        write(&from.join("t.sh"), "#!/bin/sh\nx\n");
        let changed = copy_project(&from, &to).expect("copied");
        assert_ne!(changed.digest, copied.digest);
    }

    /// Unlocks everything under a test's own folder, passed or failed (a copy
    /// too that has a lock after all), so that nothing locked stays behind.
    #[cfg(target_os = "macos")]
    struct Unlocks<'a>(&'a Path);

    #[cfg(target_os = "macos")]
    impl Drop for Unlocks<'_> {
        fn drop(&mut self) {
            // `-R` follows no link.
            let _ = std::process::Command::new("/usr/bin/chflags")
                .args(["-R", "nouchg"])
                .arg(self.0)
                .status();
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_locked_file_is_copied_without_its_lock() {
        let tmp = TempDir::new("own-tests-locked");
        let (from, to) = (tmp.path().join("p"), tmp.path().join("c"));
        write(&from.join("docs/kept.txt"), "what it holds");
        write(&from.join("shut/f"), "x");
        let file = from.join("docs/kept.txt");
        let old = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        set_times(&file, Some(old));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o750)).expect("mode");
        let _unlocks = Unlocks(tmp.path());
        for path in [&file, &from.join("shut")] {
            let made = std::process::Command::new("/usr/bin/chflags")
                .arg("uchg")
                .arg(path)
                .status();
            assert!(made.expect("chflags starts").success());
            assert!(locked(&std::fs::metadata(path).expect("there")));
        }

        copy_project(&from, &to).expect("copied");
        let copy = to.join("docs/kept.txt");
        let meta = std::fs::metadata(&copy).expect("there");
        assert_eq!(
            std::fs::read_to_string(&copy).expect("reads"),
            "what it holds"
        );
        assert_eq!(meta.mode() & 0o777, 0o750);
        assert_eq!(meta.modified().expect("time"), old);
        for path in [&copy, &to.join("shut"), &to.join("shut/f")] {
            assert!(
                !locked(&std::fs::metadata(path).expect("there")),
                "{path:?}"
            );
        }
        remove(&to).expect("removed");
        assert!(!to.exists());
        // The project's own stay locked.
        assert!(locked(&std::fs::metadata(&file).expect("there")));
    }
}
