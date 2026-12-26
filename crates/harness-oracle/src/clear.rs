//! Taking away what stands in the place of a folder the harness made, whatever
//! a run or a tool left there (docs/SCHEMAS.md, "The confinements of what the
//! harness runs"). The harness is in no confinement, so it looks without
//! following a link, and takes away the thing it saw and nothing behind it.

use harness_core::error::Error;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Remove what stands at `path`: a folder with all it holds, folders in it
/// that a program made unreadable or unwritable too; anything else (a file, a
/// link, a pipe, a socket) by its name alone. Nothing there is no error.
pub(crate) fn remove(path: &Path) -> Result<(), Error> {
    let io = |e| Error::io(path, e);
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            make_writable(path);
            std::fs::remove_dir_all(path).map_err(io)
        }
        Ok(_) => std::fs::remove_file(path).map_err(io),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(e)),
    }
}

/// What [`remove_or_note`] could not remove, and why.
static NOT_REMOVED: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

/// [`remove`] where nobody waits for the answer (a guard that goes out of
/// scope): what could not be removed is noted, for [`not_removed`] to say at
/// the command's end. No result of a run hangs on it.
pub(crate) fn remove_or_note(path: &Path) {
    if let Err(e) = remove(path) {
        let why = match &e {
            Error::Io { source, .. } => source.to_string(),
            e => e.to_string(),
        };
        note(path, &why);
    }
}

/// Note that `path` was not removed, and why.
pub(crate) fn note(path: &Path, why: &str) {
    NOT_REMOVED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((path.to_path_buf(), why.to_string()));
}

/// One line on the folders of its own that the harness could not remove, for
/// a person to read; `None` when there is none, or it was said before.
pub fn not_removed() -> Option<String> {
    let noted = std::mem::take(&mut *NOT_REMOVED.lock().unwrap_or_else(|e| e.into_inner()));
    words(&noted)
}

fn words(noted: &[(PathBuf, String)]) -> Option<String> {
    let (path, why) = noted.first()?;
    let more = match noted.len() - 1 {
        0 => String::new(),
        1 => " (and one more)".to_string(),
        n => format!(" (and {n} more)"),
    };
    Some(format!(
        "a folder the harness worked in could not be removed: {}{more}: {why}. No result hangs on \
         it, and you can remove it yourself",
        path.display()
    ))
}

/// Every folder from `path` down readable and writable by its owner, so that
/// it can be emptied. No link is followed: one is no folder, and the right is
/// given to the very folder that was looked at. Best effort.
fn make_writable(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    if meta.mode() & 0o700 != 0o700 {
        open_up(path, &meta);
    }
    for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
        make_writable(&entry.path());
    }
}

/// Give the folder at `path` (`seen` its `lstat`) its owner's rights.
fn open_up(path: &Path, seen: &std::fs::Metadata) {
    let mode = seen.mode() & 0o777 | 0o700;
    let folder = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_NONBLOCK)
        .open(path);
    if let Ok(folder) = folder {
        // Through the handle: whatever has the name by now, it is not touched.
        if (folder.metadata()).is_ok_and(|now| crate::confine::same_inode(seen, &now)) {
            let _ = folder.set_permissions(std::fs::Permissions::from_mode(mode));
        }
        return;
    }
    // A folder that may not be read cannot be opened. By its name then: `-h`
    // changes a link itself, never what it points to.
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/bin/chmod")
        .args(["-h", &format!("{mode:o}")])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    #[cfg(not(target_os = "macos"))]
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn mode(path: &Path) -> u32 {
        std::fs::symlink_metadata(path).expect("there").mode() & 0o777
    }

    /// Whatever stands in the folder's place goes, and nothing behind a link
    /// is touched, its permissions neither.
    #[test]
    fn whatever_stands_in_a_folder_s_place_goes_and_no_link_is_followed() {
        let tmp = TempDir::new("clear");
        // Reached by name through a link, `077` would become `777`.
        let kept = tmp.path().join("kept");
        std::fs::create_dir(&kept).expect("folder");
        std::fs::write(kept.join("f"), "stays").expect("file");
        let closed = kept.join("closed");
        std::fs::create_dir(&closed).expect("folder");
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o077)).expect("mode");
        let link = |to: &Path, at: &Path| std::os::unix::fs::symlink(to, at).expect("link");
        type Makes<'a> = &'a dyn Fn(&Path);
        let makes: [(&str, Makes<'_>); 8] = [
            ("nothing", &|_| {}),
            ("a file", &|at| std::fs::write(at, "x").expect("file")),
            ("a pipe", &|at| {
                let made = std::process::Command::new("/usr/bin/mkfifo")
                    .arg(at)
                    .status();
                assert!(made.expect("mkfifo starts").success());
            }),
            ("a socket", &|at| {
                // A socket's path must be a short one, so it is moved there.
                let short = std::env::temp_dir().join(format!("s{}", std::process::id()));
                drop(std::os::unix::net::UnixListener::bind(&short).expect("bound"));
                std::fs::rename(&short, at).expect("moved");
            }),
            ("a link to a folder", &|at| link(&kept, at)),
            ("a link to nothing", &|at| link(Path::new("none"), at)),
            ("a folder", &|at| {
                std::fs::create_dir_all(at.join("a/b")).expect("folders");
                std::fs::write(at.join("a/b/f"), "x").expect("file");
                link(&kept, &at.join("a/link"));
                link(&closed, &at.join("a/b/link"));
            }),
            ("closed folders", &|at| {
                for (dir, mode) in [("a/b", 0o500), ("a", 0o000), ("c", 0o077), ("", 0o300)] {
                    std::fs::create_dir_all(at.join(dir).join("in")).expect("folders");
                    std::fs::write(at.join(dir).join("f"), "x").expect("file");
                    link(&kept, &at.join(dir).join("link"));
                    std::fs::set_permissions(at.join(dir), std::fs::Permissions::from_mode(mode))
                        .expect("mode");
                }
            }),
        ];
        for (what, make) in makes {
            let at = tmp.path().join("run");
            make(&at);
            let removed = remove(&at).map_err(|e| e.to_string());
            assert_eq!(removed, Ok(()), "{what}");
            assert!(std::fs::symlink_metadata(&at).is_err(), "{what} is gone");
            let text = std::fs::read_to_string(kept.join("f")).expect("whole");
            assert_eq!((text.as_str(), mode(&closed)), ("stays", 0o077), "{what}");
        }
    }

    /// A link that came into a closed folder's place after the look: neither
    /// way of giving the rights goes through it.
    #[test]
    fn rights_are_given_to_no_folder_behind_a_link() {
        let tmp = TempDir::new("clear-rights");
        let (kept, link) = (tmp.path().join("kept"), tmp.path().join("link"));
        std::fs::create_dir(&kept).expect("folder");
        std::os::unix::fs::symlink(&kept, &link).expect("link");
        // One that can be opened, and one that cannot.
        for before in [0o577, 0o077] {
            std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(before)).expect("mode");
            let seen = std::fs::symlink_metadata(&kept).expect("there");
            open_up(&link, &seen);
            assert_eq!(mode(&kept), before);
        }
        // Another folder in its place is not given them either.
        std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o577)).expect("mode");
        let seen = std::fs::symlink_metadata(tmp.path()).expect("there");
        open_up(&kept, &seen);
        assert_eq!(mode(&kept), 0o577);
    }

    /// What cannot be removed is said, in one line.
    #[test]
    fn what_could_not_be_removed_is_said_in_one_line() {
        // A folder whose own folder may not be written stays, and is noted.
        let tmp = TempDir::new("clear-stays");
        let (shut, stays) = (tmp.path().join("shut"), tmp.path().join("shut/stays"));
        std::fs::create_dir_all(&stays).expect("folders");
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o500)).expect("mode");
        remove_or_note(&stays);
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).expect("mode");
        let noted = NOT_REMOVED.lock().expect("no panic").clone();
        assert!(noted
            .iter()
            .any(|(path, why)| path == &stays && why.contains("denied")));
        assert_eq!(words(&[]), None);
        let one = (PathBuf::from("/t/r1"), "Permission denied".to_string());
        let line = words(std::slice::from_ref(&one)).expect("said");
        assert_eq!(
            line,
            "a folder the harness worked in could not be removed: /t/r1: Permission denied. No \
             result hangs on it, and you can remove it yourself"
        );
        assert!(words(&[one.clone(), one.clone()])
            .expect("said")
            .contains("/t/r1 (and one more): "));
        assert!(words(&[one.clone(), one.clone(), one])
            .expect("said")
            .contains("/t/r1 (and 2 more): "));
    }
}
