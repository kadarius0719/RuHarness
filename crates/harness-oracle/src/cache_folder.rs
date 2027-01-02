//! The harness's own folder among the person's caches: `ruharness`, in
//! `~/Library/Caches` (the work folder is in `~/.cache` elsewhere than on
//! macOS). The work folder lies in it ([`crate::exec::work_dir`]), and beside
//! that the small programs the harness builds for itself and runs outside the
//! sandbox ([`crate::perf::launcher::cache_root`]), which nobody else may
//! change: so it is private. Whoever needs it first has it made here, private
//! from the start. (Until 2027-01-01 the work folder, which comes first in
//! nearly every command, made it with the usual mode, 755, and the programs
//! were then refused there: on a new home folder nothing could be run.)
//!
//! One that such a run left is closed to others and used. Nothing in it needs
//! a look before that: by its mode nobody but its owner (and the system's
//! administrator) could put anything there, and only the owner could have
//! changed the mode. What is used from it has its own checks all the same: the
//! folder of the built programs must itself be the person's and private, and a
//! program's bytes must match the hash kept beside it. One that others can write is refused,
//! and is to be removed rather than closed: what they may have put there would
//! stay.

use harness_core::error::Error;
use std::fs::{DirBuilder, Metadata, OpenOptions, Permissions};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// How a folder that may be used stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stands {
    /// Nobody but its owner may even look into it.
    Private,
    /// Others may read it and nobody else may write it: [`make`] makes it
    /// private.
    ReadByOthers,
}

/// How the folder at `path` stands, `seen` being what `lstat` (or its open
/// handle) says of it. `Err` when it may not be used: it is a link or no
/// folder, `owner` (the person: whose the home folder is) does not own it, or
/// others may write it. Nothing is changed.
pub(crate) fn stands(path: &Path, seen: &Metadata, owner: u32) -> Result<Stands, Error> {
    let others = seen.mode() & 0o077;
    let (wrong, remove) = if seen.file_type().is_symlink() {
        ("is a link".to_string(), "remove the link")
    } else if !seen.is_dir() {
        ("is not a folder".to_string(), "remove it")
    } else if seen.uid() != owner {
        ("is not yours".to_string(), "remove it")
    } else if others & 0o022 != 0 {
        let mode = seen.mode() & 0o777;
        (
            format!("can be written by others than you (its mode is {mode:03o})"),
            "remove it",
        )
    } else if others == 0 {
        return Ok(Stands::Private);
    } else {
        return Ok(Stands::ReadByOthers);
    };
    Err(Error::Invariant(format!(
        "{} {wrong}, and the harness keeps programs of its own only in a real folder that nobody \
         else can change: {remove}, and the harness makes a new folder there (it keeps nothing in \
         it that it cannot make again)",
        path.display()
    )))
}

/// The folder at `path`, private: made when missing (and what it lies in, with
/// the usual mode), and closed to others when they could read it and no more.
/// Any other is refused ([`stands`]).
pub(crate) fn make(path: &Path, owner: u32) -> Result<(), Error> {
    let io = |e| Error::io(path, e);
    if let Some(above) = path.parent() {
        std::fs::create_dir_all(above).map_err(|e| Error::io(above, e))?;
    }
    match DirBuilder::new().mode(0o700).create(path) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(io(e)),
        _ => {}
    }
    let seen = std::fs::symlink_metadata(path).map_err(io)?;
    if stands(path, &seen, owner)? == Stands::ReadByOthers {
        // Through a handle, and asked again of it: whatever has the name by
        // now, only a folder that may be used is changed.
        let folder = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_NONBLOCK)
            .open(path)
            .map_err(io)?;
        stands(path, &folder.metadata().map_err(io)?, owner)?;
        folder
            .set_permissions(Permissions::from_mode(0o700))
            .map_err(io)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn mode(path: &Path) -> u32 {
        std::fs::symlink_metadata(path).expect("there").mode() & 0o777
    }

    fn owner(path: &Path) -> u32 {
        std::fs::metadata(path).expect("there").uid()
    }

    /// Made private, what it lies in as ever; one that others could only read
    /// is closed to them, with what is in it; a private one is left alone.
    #[test]
    fn it_is_private_from_the_start_or_made_so() {
        let tmp = TempDir::new("cache-folder");
        let path = tmp.path().join("Caches/ruharness");
        let me = owner(tmp.path());
        make(&path, me).expect("made");
        assert_eq!(mode(&path), 0o700);
        for left in [0o755, 0o750, 0o711, 0o700] {
            std::fs::write(path.join("in it"), "kept").expect("written");
            std::fs::set_permissions(&path, Permissions::from_mode(left)).expect("mode");
            make(&path, me).expect("used");
            assert_eq!(mode(&path), 0o700, "{left:o}");
            let kept = std::fs::read_to_string(path.join("in it")).expect("there");
            assert_eq!(kept, "kept");
        }
    }

    /// What may not be used is named whole, with what to do, and not touched.
    #[test]
    fn what_others_could_have_changed_is_refused() {
        let tmp = TempDir::new("cache-folder-refused");
        let path = tmp.path().join("ruharness");
        let me = owner(tmp.path());
        let refused = |owner| make(&path, owner).expect_err("refused").to_string();
        let words = |wrong: &str, remove: &str| {
            format!(
                "{} {wrong}, and the harness keeps programs of its own only in a real folder \
                 that nobody else can change: {remove}, and the harness makes a new folder there \
                 (it keeps nothing in it that it cannot make again)",
                path.display()
            )
        };
        std::fs::create_dir(&path).expect("folder");
        for left in [0o775, 0o757, 0o720, 0o702] {
            std::fs::set_permissions(&path, Permissions::from_mode(left)).expect("mode");
            let wrong = format!("can be written by others than you (its mode is {left:o})");
            assert_eq!(refused(me), words(&wrong, "remove it"));
            assert_eq!(mode(&path), left);
        }
        for left in [0o755, 0o700] {
            std::fs::set_permissions(&path, Permissions::from_mode(left)).expect("mode");
            assert_eq!(refused(me + 1), words("is not yours", "remove it"));
            assert_eq!(mode(&path), left);
        }
        // A link to a folder that would do, and to nothing.
        let real = tmp.path().join("real");
        std::fs::rename(&path, &real).expect("moved");
        std::fs::set_permissions(&real, Permissions::from_mode(0o755)).expect("mode");
        for to in [real.clone(), tmp.path().join("nothing")] {
            std::os::unix::fs::symlink(&to, &path).expect("link");
            assert_eq!(refused(me), words("is a link", "remove the link"));
            std::fs::remove_file(&path).expect("removed");
        }
        assert_eq!(mode(&real), 0o755);
        assert!(!tmp.path().join("nothing").exists());
        std::fs::write(&path, "").expect("a file");
        assert_eq!(refused(me), words("is not a folder", "remove it"));
    }
}
