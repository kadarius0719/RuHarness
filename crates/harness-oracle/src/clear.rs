//! Taking away what stands in the place of a folder the harness made, whatever
//! a run or a tool left there (docs/SCHEMAS.md, "The confinements of what the
//! harness runs"). The harness is in no confinement, so it looks without
//! following a link: one at the path itself, or inside the folder there, goes by
//! its name alone. That is so while nobody else writes there. The folders above
//! the path are followed by their names: when a process that is still alive puts
//! a link in the place of one of them, what has the same name behind it is
//! removed (that page's words on the removal; found by reading, not tried).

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

/// Why a folder of the harness's own is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
enum There {
    /// It was left on purpose ([`left_alone`]).
    LeftAlone,
    /// It could not be removed, and the system's word why.
    NotRemoved(String),
}

/// The folders of the harness's own that are still there, to be told.
static STILL_THERE: Mutex<Vec<(PathBuf, There)>> = Mutex::new(Vec::new());

/// [`remove`] where nobody waits for the answer (a guard that goes out of
/// scope): what could not be removed is noted, for [`not_removed`] to say at
/// the command's end. No result of a run hangs on it.
pub(crate) fn remove_or_note(path: &Path) {
    if let Err(e) = remove(path) {
        let why = match &e {
            Error::Io { source, .. } => source.to_string(),
            e => e.to_string(),
        };
        note(path, There::NotRemoved(why));
    }
}

/// Note that `path` was left as it is, for processes of a program that ran
/// there may be there still.
pub(crate) fn left_alone(path: &Path) {
    note(path, There::LeftAlone);
}

/// Whether `path` is noted as left on purpose, and not said yet (tests).
#[cfg(test)]
pub(crate) fn is_left_alone(path: &Path) -> bool {
    let noted = STILL_THERE.lock().unwrap_or_else(|e| e.into_inner());
    noted.contains(&(path.to_path_buf(), There::LeftAlone))
}

fn note(path: &Path, there: There) {
    let mut noted = STILL_THERE.lock().unwrap_or_else(|e| e.into_inner());
    let one = (path.to_path_buf(), there);
    if !noted.contains(&one) {
        noted.push(one);
    }
}

/// The folders of its own that the harness did not remove, for a person to
/// read: a line for those left on purpose, about which there is something to
/// do first, then one for those that could not be removed. Each is said once.
pub fn not_removed() -> Vec<String> {
    let noted = std::mem::take(&mut *STILL_THERE.lock().unwrap_or_else(|e| e.into_inner()));
    words(&noted)
}

fn words(noted: &[(PathBuf, There)]) -> Vec<String> {
    let mut lines = Vec::new();
    // Every one of them is named: a run leaves two, and a person is to find both.
    let left: Vec<String> = (noted.iter())
        .filter(|(_, there)| *there == There::LeftAlone)
        .map(|(path, _)| path.display().to_string())
        .collect();
    // What to do comes before the names: a screen may cut a long line.
    let (what, them) = match left.len() {
        1 => ("a folder was left as it is".to_string(), "it"),
        n => (format!("{n} folders were left as they are"), "them"),
    };
    if !left.is_empty() {
        lines.push(format!(
            "{what}, for processes of a program that ran there may still be running. Restarting \
             the computer ends them; then you can remove {them} yourself: {}",
            left.join(", ")
        ));
    }
    let mut failed = noted.iter().filter_map(|(path, there)| match there {
        There::NotRemoved(why) => Some((path, why)),
        There::LeftAlone => None,
    });
    if let Some((path, why)) = failed.next() {
        let more = match failed.count() {
            0 => String::new(),
            1 => " (and one more)".to_string(),
            n => format!(" (and {n} more)"),
        };
        lines.push(format!(
            "a folder the harness worked in could not be removed: {}{more}: {why}. No result hangs \
             on it, and you can remove it yourself",
            path.display()
        ));
    }
    lines
}

/// Every folder from `path` down readable and writable by its owner, so that
/// it can be emptied. What is a link when it is looked at is no folder, and is
/// not gone into. But a folder is listed by its name, after that look: when a
/// process that is still alive puts a link in its place between the two, the
/// folders in the one it points to are given the right (found by reading, not
/// tried; the page the module names has the words). The right is given to the
/// very folder that was looked at when that can be opened ([`opened_up`]); when
/// it cannot, to whatever has its name by then ([`open_up_by_name`]): a link
/// itself, never what it points to. Best effort. A level at a time, so that a
/// folder is opened up before anything in it is looked for, and those of a level
/// that need a program for it share one. How many were started: no more than
/// there are levels, and one for every [`MOST`] of names.
fn make_writable(path: &Path) -> usize {
    let mut started = 0;
    let mut level = vec![path.to_path_buf()];
    while !level.is_empty() {
        let mut shut = Vec::new();
        level.retain(|path| {
            let Ok(meta) = std::fs::symlink_metadata(path) else {
                return false;
            };
            if meta.is_dir() && meta.mode() & 0o700 != 0o700 && !opened_up(path, &meta) {
                shut.push(path.clone());
            }
            meta.is_dir()
        });
        started += open_up_by_name(&shut);
        level = level
            .iter()
            .flat_map(|path| std::fs::read_dir(path).into_iter().flatten().flatten())
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect();
    }
    started
}

/// Give the folder at `path` (`seen` its `lstat`) its owner's rights, through a
/// handle: whatever has the name by now, it is not touched. `false` when it
/// cannot be opened, for it may not be read.
fn opened_up(path: &Path, seen: &std::fs::Metadata) -> bool {
    let folder = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_NONBLOCK)
        .open(path);
    let Ok(folder) = folder else {
        return false;
    };
    if (folder.metadata()).is_ok_and(|now| crate::confine::same_inode(seen, &now)) {
        let mode = seen.mode() & 0o777 | 0o700;
        let _ = folder.set_permissions(std::fs::Permissions::from_mode(mode));
    }
    true
}

/// The most that the names given to one program may take, in bytes: an eighth
/// of what macOS lets a program be started with.
const MOST: usize = 128 * 1024;

/// `paths`, in order, as many together as [`MOST`] allows.
fn together(paths: &[PathBuf]) -> Vec<&[PathBuf]> {
    let (mut all, mut from, mut taken) = (Vec::new(), 0, 0);
    for (at, path) in paths.iter().enumerate() {
        // The name, its end, and where it is.
        let room = path.as_os_str().len() + 1 + size_of::<usize>();
        if at > from && taken + room > MOST {
            all.push(&paths[from..at]);
            (from, taken) = (at, 0);
        }
        taken += room;
    }
    if from < paths.len() {
        all.push(&paths[from..]);
    }
    all
}

/// The program that gives the folders at `paths` that right by their names. `-h`
/// changes a link itself, never what it points to, and one name that cannot be
/// changed does not keep the others from it.
#[cfg(target_os = "macos")]
fn chmod(paths: &[PathBuf]) -> std::process::Command {
    let mut chmod = std::process::Command::new("/bin/chmod");
    // `--` stands before the right, for behind it `chmod` takes it for a name;
    // from there on nothing is an option, however it begins.
    chmod
        .args(["-h", "--", "u+rwx"])
        .args(paths)
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    chmod
}

/// The same right for folders that cannot be opened, by their names; how many
/// programs that took.
#[cfg(target_os = "macos")]
fn open_up_by_name(paths: &[PathBuf]) -> usize {
    let all = together(paths);
    for paths in &all {
        let _ = chmod(paths).status();
    }
    all.len()
}

#[cfg(not(target_os = "macos"))]
fn open_up_by_name(paths: &[PathBuf]) -> usize {
    for path in paths {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    0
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
            assert!(!opened_up(&link, &seen), "a link is not opened");
            open_up_by_name(std::slice::from_ref(&link));
            assert_eq!(mode(&kept), before);
        }
        // Another folder in its place is not given them either.
        std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o577)).expect("mode");
        let seen = std::fs::symlink_metadata(tmp.path()).expect("there");
        assert!(opened_up(&kept, &seen));
        assert_eq!(mode(&kept), 0o577);
    }

    /// How many programs the removal starts does not grow with how many folders
    /// a run shut: those of one level share one, and a name among them that
    /// cannot be changed, or is a link by now, is no hindrance to the others.
    #[cfg(target_os = "macos")]
    #[test]
    fn folders_that_were_shut_share_one_program() {
        let tmp = TempDir::new("clear-many");
        let run = tmp.path().join("run");
        let shut = |dir: &Path| {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o000)).expect("mode");
        };
        for (folders, starts) in [(0, 0), (1, 1), (150, 1)] {
            std::fs::create_dir(&run).expect("folder");
            for i in 0..folders {
                let dir = run.join(format!("shut-{i}"));
                std::fs::create_dir(&dir).expect("folder");
                shut(&dir);
            }
            assert_eq!(make_writable(&run), starts, "{folders}");
            remove(&run).expect("removed");
        }
        // Shut ones in shut ones: a level at a time, for nothing in them can be
        // seen before.
        for i in 0..50 {
            let dir = run.join(format!("shut-{i}"));
            std::fs::create_dir_all(dir.join("in/it")).expect("folders");
            for dir in [dir.join("in/it"), dir.join("in"), dir] {
                shut(&dir);
            }
        }
        shut(&run);
        assert_eq!(make_writable(&run), 4);
        assert_eq!(mode(&run.join("shut-49/in/it")), 0o700);
        // A name that is not there, and one that is a link by now.
        let kept = tmp.path().join("kept");
        std::fs::create_dir(&kept).expect("folder");
        std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o077)).expect("mode");
        let link = run.join("link");
        std::os::unix::fs::symlink(&kept, &link).expect("link");
        let last = run.join("shut-0");
        shut(&last);
        let names = [run.join("not-there"), link, last.clone()];
        assert_eq!(open_up_by_name(&names), 1);
        assert_eq!((mode(&last), mode(&kept)), (0o700, 0o077));
        remove(&run).expect("removed");
    }

    /// A name that begins as an option does is a name.
    #[cfg(target_os = "macos")]
    #[test]
    fn no_name_is_taken_for_an_option() {
        let tmp = TempDir::new("clear-names");
        let names = ["-R", "-h", "--", "plain"].map(PathBuf::from);
        for name in &names {
            let dir = tmp.path().join(name);
            std::fs::create_dir_all(dir.join("in it")).expect("folders");
            for dir in [dir.join("in it"), dir] {
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o077))
                    .expect("mode");
            }
        }
        let done = chmod(&names).current_dir(tmp.path()).status();
        assert!(done.expect("it starts").success());
        for name in &names {
            let dir = tmp.path().join(name);
            assert_eq!((mode(&dir), mode(&dir.join("in it"))), (0o777, 0o077));
        }
    }

    /// No program is given more names than it can be started with, and every
    /// name is given to one.
    #[test]
    fn names_are_given_out_in_parts() {
        assert!(together(&[]).is_empty());
        let paths: Vec<PathBuf> = (0..1000)
            .map(|i| PathBuf::from(format!("/{i:0999}")))
            .collect();
        let parts = together(&paths);
        assert_eq!(parts.concat(), paths);
        // 1000 bytes, and 9 more, each.
        assert_eq!(parts.len(), 1000usize.div_ceil(MOST / 1009));
        for part in parts {
            assert!(part.len() * 1009 <= MOST && !part.is_empty());
        }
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
        let noted = STILL_THERE.lock().expect("no panic").clone();
        assert!(noted.iter().any(|(path, there)| {
            let why = "Permission denied";
            path == &stays && matches!(there, There::NotRemoved(w) if w.starts_with(why))
        }));
        assert!(words(&[]).is_empty());
        let one = |n: u8| {
            let why = "Permission denied".to_string();
            (PathBuf::from(format!("/t/r{n}")), There::NotRemoved(why))
        };
        assert_eq!(
            words(&[one(1)]),
            [
                "a folder the harness worked in could not be removed: /t/r1: Permission denied. No \
                 result hangs on it, and you can remove it yourself"
            ]
        );
        assert!(words(&[one(1), one(2)])[0].contains("/t/r1 (and one more): "));
        assert!(words(&[one(1), one(2), one(3)])[0].contains("/t/r1 (and 2 more): "));
    }

    /// A folder left on purpose has words of its own, which say what to do before
    /// it is removed; whatever else was noted, before or after, they come first,
    /// and each such folder is named.
    #[test]
    fn a_folder_left_on_purpose_is_said_in_words_of_its_own() {
        let left = |n: u8| (PathBuf::from(format!("/t/left{n}")), There::LeftAlone);
        let failed = (
            PathBuf::from("/t/r1"),
            There::NotRemoved("Permission denied".into()),
        );
        assert_eq!(
            words(&[left(1)]),
            [
                "a folder was left as it is, for processes of a program that ran there may still \
                 be running. Restarting the computer ends them; then you can remove it yourself: \
                 /t/left1"
            ]
        );
        let both = words(&[failed.clone(), left(1), failed, left(2)]);
        assert_eq!(both.len(), 2);
        assert_eq!(
            both[0],
            "2 folders were left as they are, for processes of a program that ran there may still \
             be running. Restarting the computer ends them; then you can remove them yourself: \
             /t/left1, /t/left2"
        );
        assert!(both[1].starts_with("a folder the harness worked in could not be removed: /t/r1 "));
    }
}
