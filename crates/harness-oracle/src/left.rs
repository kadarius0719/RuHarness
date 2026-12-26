//! What a scenario run leaves in its folder (2026-11-29): a look at the
//! program's own folder (`<temp dir>/run`) before the run and after it, and
//! the comparison of two such looks. A piece that writes files is checked on
//! the files it writes, not only on what it prints. A unit's test program
//! runs in such a folder too (empty before every run), and what it left is
//! compared the same way, times aside ([`two_run_differences`]).
//!
//! A look walks the folder recursively, never following a link it sees, and
//! opens only what it sees to be a regular file, never a FIFO or a device: per
//! entry its path relative to the folder, its kind, its permission bits, its
//! size, a regular file's content digest (streamed, never held whole), a link's
//! target, and its modification time. Past [`MAX_LEFT_ENTRIES`] entries or
//! [`MAX_LEFT_BYTES`] bytes read, the look is [`Left::TooMuch`].
//!
//! The folder itself is met by the same rule, for a program may write it too
//! and the harness, which looks, is in no confinement: a run that put a link
//! (or a file) in its folder's place, or in that of the temporary folder above
//! it, left that one entry, and what lies behind a link is neither listed nor
//! read. A run that shut either folder, so that the harness cannot look into
//! it, left that one entry too, never nothing. Seeing that a folder is one and
//! going into it are two steps, and so are seeing that a file is one and opening
//! it. Of a file the open neither follows a link nor waits, and the opened
//! handle is asked whether it is the file that was seen ([`open_seen`]): what
//! took its place meanwhile is looked at anew and recorded as what it is.

use harness_core::features::{MAX_LEFT_BYTES, MAX_LEFT_ENTRIES};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::SystemTime;

/// What kind of entry a folder holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A regular file.
    File,
    /// A folder.
    Dir,
    /// A symbolic link (never followed).
    Symlink,
    /// Anything else: a FIFO, a socket, a device (never opened).
    Other,
}

/// One entry of a look at a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Its path relative to the folder, as bytes (`a/b` for one below; empty
    /// for what stands in the folder's own place, `..` in that of the folder
    /// above it).
    pub path: Vec<u8>,
    /// Its kind.
    pub kind: Kind,
    /// Its permission bits (`mode & 0o7777`).
    pub mode: u32,
    /// Its size in bytes: a regular file's length, a link's target's
    /// length; 0 for a folder (its own size is the file system's
    /// bookkeeping, not the program's) and for anything else.
    pub size: u64,
    /// A regular file's content digest; `None` for every other kind and for
    /// a regular file that could not be read (its permissions forbid it).
    pub content: Option<String>,
    /// A link's target, as bytes.
    pub target: Option<Vec<u8>>,
    /// Its modification time (seconds and nanoseconds); `None` where the
    /// platform gives none.
    pub mtime: Option<SystemTime>,
}

impl Entry {
    /// Whether two entries hold the same thing, their modification times
    /// aside: path, kind, permissions, size, contents, link target.
    pub(crate) fn same_but_time(&self, other: &Entry) -> bool {
        self.path == other.path
            && self.kind == other.kind
            && self.mode == other.mode
            && self.size == other.size
            && self.content == other.content
            && self.target == other.target
    }
}

/// A look at a scenario run's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Left {
    /// Every entry, sorted by relative path (bytes).
    Entries(Vec<Entry>),
    /// More than [`MAX_LEFT_ENTRIES`] entries, or more than
    /// [`MAX_LEFT_BYTES`] bytes of regular files to read.
    TooMuch,
}

impl Left {
    /// An empty folder's look.
    #[cfg(test)]
    pub(crate) fn empty() -> Left {
        Left::Entries(Vec::new())
    }

    /// Whether two looks agree on everything but modification times. Two
    /// looks that are both too much agree: nothing of either is compared.
    pub(crate) fn same_but_time(&self, other: &Left) -> bool {
        match (self, other) {
            (Left::Entries(a), Left::Entries(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same_but_time(y))
            }
            (Left::TooMuch, Left::TooMuch) => true,
            _ => false,
        }
    }

    /// Add to `hasher` what a run changed in its folder, times aside:
    /// `self` is the look after it, `before` the one before it. Every entry
    /// that is new or not as it was (path, kind, permissions, size, contents,
    /// link target), and how many of the old ones are gone (how many, not
    /// which: the input's own name is not something the run chose).
    ///
    /// `beside` are the names of the files that stood beside the input: which
    /// of those are gone is the run's doing, and is added.
    pub(crate) fn hash_changes(&self, before: &Left, beside: &[String], hasher: &mut impl Hasher) {
        let (Left::Entries(after), Left::Entries(before)) = (self, before) else {
            "too much".hash(hasher);
            return;
        };
        for e in after
            .iter()
            .filter(|e| !before.iter().any(|b| b.same_but_time(e)))
        {
            e.path.hash(hasher);
            format!("{:?}", e.kind).hash(hasher);
            e.mode.hash(hasher);
            e.size.hash(hasher);
            e.content.hash(hasher);
            e.target.hash(hasher);
        }
        let gone = || {
            before
                .iter()
                .filter(|b| !after.iter().any(|a| a.path == b.path))
        };
        gone().count().hash(hasher);
        for e in gone().filter(|e| beside.iter().any(|name| name.as_bytes() == e.path)) {
            e.path.hash(hasher);
        }
    }

    /// How many entries of `self` (the look after a run) are new or changed
    /// against `before` (the look before it), times included; a look that is
    /// too much counts one past the cap.
    pub(crate) fn changed_from(&self, before: &Left) -> u64 {
        match (self, before) {
            (Left::Entries(after), Left::Entries(before)) => {
                after.iter().filter(|e| !before.contains(e)).count() as u64
            }
            _ => MAX_LEFT_ENTRIES as u64 + 1,
        }
    }
}

/// `looks`, each of a run that started from `before`, without what was there
/// before and no run touched: every entry that each of them holds as it was,
/// its time included. What one run changed or took away stays in all of them,
/// so that they still differ by it. A look that is too much changes nothing.
pub(crate) fn touched<const N: usize>(before: &Left, looks: [&Left; N]) -> [Left; N] {
    let entries = |look: &Left| match look {
        Left::Entries(e) => Some(e.clone()),
        Left::TooMuch => None,
    };
    let (Some(before), Some(all)) = (
        entries(before),
        looks.iter().map(|l| entries(l)).collect::<Option<Vec<_>>>(),
    ) else {
        return looks.map(Left::clone);
    };
    let untouched = |e: &Entry| before.contains(e) && all.iter().all(|look| look.contains(e));
    looks.map(|look| match look {
        Left::Entries(e) => Left::Entries(e.iter().filter(|e| !untouched(e)).cloned().collect()),
        Left::TooMuch => Left::TooMuch,
    })
}

/// Look at `dir` (see the module's doc). What is in it and cannot be read is
/// recorded as far as it can be (a folder without its entries, a file without
/// its digest), never an error: both sides of a comparison meet the same rule.
/// Where `dir`, or the folder it lies in, is none but a link, a file or the
/// like, or is one that cannot be looked into, that is the one entry; where
/// nothing is, there is no entry, as in an empty folder.
pub(crate) fn look(dir: &Path) -> Left {
    let mut entries = Vec::new();
    let mut budget = MAX_LEFT_BYTES;
    if look_at(dir, &mut entries, &mut budget).is_err() {
        return Left::TooMuch;
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Left::Entries(entries)
}

/// [`look`]'s entries. The run may write both folders, `dir` and the one above
/// it, and none higher.
fn look_at(dir: &Path, out: &mut Vec<Entry>, budget: &mut u64) -> Result<(), TooMuch> {
    let above = dir.parent().map(|above| (above, &b".."[..]));
    for (path, rel) in above.into_iter().chain([(dir, &b""[..])]) {
        // The folder above is only gone through; `dir` is listed too.
        let listed = || path != dir || std::fs::read_dir(path).is_ok();
        if !(is_real_folder(path) && enters(path) && listed()) {
            return match std::fs::symlink_metadata(path) {
                Ok(meta) => entry(path, rel, &meta, out, budget).map(|_| ()),
                Err(_) => Ok(()),
            };
        }
    }
    walk(dir, &[], out, budget)
}

/// Whether a folder itself stands at `path`, not a link to one: what the
/// harness, which is in no confinement, asks before it reads what a run left in
/// a folder that the run could write, the folder itself included.
pub(crate) fn is_real_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Whether what is in the folder `path` can be asked about by name.
fn enters(path: &Path) -> bool {
    std::fs::symlink_metadata(path.join(".")).is_ok()
}

/// The cap was passed.
struct TooMuch;

/// Add the entries under `dir` (whose path relative to the top is `rel`) to
/// `out`, depth first; `Err` once past a cap.
fn walk(dir: &Path, rel: &[u8], out: &mut Vec<Entry>, budget: &mut u64) -> Result<(), TooMuch> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    let mut names: Vec<std::ffi::OsString> =
        read.filter_map(|e| e.ok()).map(|e| e.file_name()).collect();
    names.sort();
    for name in names {
        if out.len() >= MAX_LEFT_ENTRIES {
            return Err(TooMuch);
        }
        let path = dir.join(&name);
        let mut entry_rel = rel.to_vec();
        if !entry_rel.is_empty() {
            entry_rel.push(b'/');
        }
        entry_rel.extend_from_slice(name.as_encoded_bytes());
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if entry(&path, &entry_rel, &meta, out, budget)? == Kind::Dir {
            walk(&path, &entry_rel, out, budget)?;
        }
    }
    Ok(())
}

/// Add what stands at `path` (`meta` its `lstat`, `rel` its path relative to
/// the top) to `out`, and say what it is; `Err` once past the cap of bytes.
fn entry(
    path: &Path,
    rel: &[u8],
    meta: &std::fs::Metadata,
    out: &mut Vec<Entry>,
    budget: &mut u64,
) -> Result<Kind, TooMuch> {
    let file_type = meta.file_type();
    let mut opened = None;
    if file_type.is_file() {
        opened = open_seen(path, meta);
        if opened.is_none() {
            // It cannot be read, or something else has its name by now.
            if let Ok(now) = std::fs::symlink_metadata(path) {
                if !now.is_file() {
                    return entry(path, rel, &now, out, budget);
                }
            }
        }
    }
    let kind = if file_type.is_symlink() {
        Kind::Symlink
    } else if file_type.is_dir() {
        Kind::Dir
    } else if file_type.is_file() {
        Kind::File
    } else {
        Kind::Other
    };
    let (size, content, target) = match kind {
        Kind::File => {
            if meta.len() > *budget {
                return Err(TooMuch);
            }
            let content = opened.map_or(Ok(None), |file| digest(file, budget))?;
            (meta.len(), content, None)
        }
        Kind::Symlink => match std::fs::read_link(path) {
            Ok(to) => {
                let bytes = to.as_os_str().as_encoded_bytes().to_vec();
                (bytes.len() as u64, None, Some(bytes))
            }
            Err(_) => (0, None, None),
        },
        Kind::Dir | Kind::Other => (0, None, None),
    };
    out.push(Entry {
        path: rel.to_vec(),
        kind,
        mode: mode(meta),
        size,
        content,
        target,
        mtime: meta.modified().ok(),
    });
    Ok(kind)
}

/// The plain file at `path`, open for reading, when it is still the one that
/// `seen`, its `lstat`, told of. The open follows no link and waits for
/// nothing, not for the writer of a named pipe either; what was opened is asked
/// of the handle, whatever has the name by then. `None` for anything else, and
/// for a file that may not be read.
pub(crate) fn open_seen(path: &Path, seen: &std::fs::Metadata) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .ok()?;
    let now = file.metadata().ok()?;
    (now.is_file() && crate::confine::same_inode(seen, &now)).then_some(file)
}

/// The content digest of `file`; `None` when it cannot be read. The bytes
/// read come off `budget`.
fn digest(file: std::fs::File, budget: &mut u64) -> Result<Option<String>, TooMuch> {
    let mut limited = std::io::Read::take(file, budget.saturating_add(1));
    let Ok((hash, read)) = harness_core::hash::reader_hash(&mut limited) else {
        return Ok(None);
    };
    if read > *budget {
        return Err(TooMuch);
    }
    *budget -= read;
    Ok(Some(hash))
}

#[cfg(unix)]
fn mode(meta: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn mode(meta: &std::fs::Metadata) -> u32 {
    if meta.permissions().readonly() {
        0o444
    } else {
        0o644
    }
}

/// How the files a candidate run left differ from the C side's, in the
/// harness's own words (never a name, never the program's bytes): `c` and
/// `c2` are the two C runs' looks after the run (equal but for times — the
/// C side was stable), `mixed` the candidate's. Empty when they agree:
/// everything but times, and each entry's time where the two C runs agree
/// on it (a time the program sets itself; "now" is never compared).
pub(crate) fn differences(c: &Left, c2: &Left, mixed: &Left) -> Vec<String> {
    let (c, c2) = match (c, c2) {
        (Left::Entries(c), Left::Entries(c2)) => (c, c2),
        _ => return vec!["internal: the C side's files were not usable".into()],
    };
    let mixed = match mixed {
        Left::Entries(m) => m,
        Left::TooMuch => return vec!["candidate run failed: left more files than the cap".into()],
    };
    entry_differences(c, mixed, Some(c2.as_slice()))
}

/// How the files a second run left (`b`) differ from a first run's (`a`),
/// modification times aside, in the words of [`differences`] (an entry by
/// its position, never its name; no time, no path): the evidence of a test
/// program whose runs leave other files (the same on every run of the
/// harness, so it can be fed back to the model). Empty when they agree. A
/// look that is too much on either side is [`too_much_words`].
pub(crate) fn two_run_differences(a: &Left, b: &Left) -> Vec<String> {
    match (a, b) {
        (Left::Entries(a), Left::Entries(b)) => entry_differences(a, b, None),
        _ => vec![too_much_words()],
    }
}

/// The words for a test program's run that left more than a look reads.
pub(crate) fn too_much_words() -> String {
    format!(
        "the test program left more files than the limit of {MAX_LEFT_ENTRIES}, or more than {} \
         MiB",
        MAX_LEFT_BYTES >> 20
    )
}

/// What a passing comparison of two runs adds for the files they left:
/// nothing when they left none (a detail reads as it always has), else
/// `"; N files identical"` (`"; 1 file identical"`).
pub(crate) fn identical_files_tail(left: &Left) -> String {
    match left {
        Left::Entries(e) if e.is_empty() => String::new(),
        Left::Entries(e) => format!(
            "; {} {} identical",
            e.len(),
            if e.len() == 1 { "file" } else { "files" }
        ),
        Left::TooMuch => String::new(),
    }
}

/// The words shared by [`differences`] and [`two_run_differences`]: how
/// `b` differs from `a`; with `times` (a second look of `a`'s side), each
/// entry's modification time too where `a` and `times` agree on it.
fn entry_differences(a: &[Entry], b: &[Entry], times: Option<&[Entry]>) -> Vec<String> {
    let (c, mixed) = (a, b);
    if c.len() != mixed.len() {
        return vec![format!(
            "files left differ ({} vs {})",
            c.len(),
            mixed.len()
        )];
    }
    if c.iter().zip(mixed).any(|(a, b)| a.path != b.path) {
        return vec!["files left differ (other names)".into()];
    }
    let of = c.len();
    // With times, as many entries as the second look holds (it holds as
    // many: the side was stable).
    let compared = times.map_or(of, |t| t.len().min(of));
    let mut out = Vec::new();
    let mut more = 0usize;
    for (i, (a, b)) in c.iter().zip(mixed).take(compared).enumerate() {
        let mut aspects: Vec<String> = Vec::new();
        if a.kind != b.kind {
            aspects.push("kind".into());
        } else {
            if a.size != b.size || a.content != b.content || a.target != b.target {
                aspects.push(format!("contents (sizes {} vs {})", a.size, b.size));
            }
            if a.mode != b.mode {
                aspects.push(format!("permissions ({:o} vs {:o})", a.mode, b.mode));
            }
            if let Some(a2) = times.and_then(|t| t.get(i)) {
                if a.mtime == a2.mtime && a.mtime != b.mtime {
                    aspects.push("modification time".into());
                }
            }
        }
        if aspects.is_empty() {
            continue;
        }
        if out.len() < 3 {
            out.push(format!(
                "file {} of {of} differs: {}",
                i + 1,
                aspects.join(", ")
            ));
        } else {
            more += 1;
        }
    }
    if more > 0 {
        out.push(format!("and {more} more"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::os::unix::fs::PermissionsExt;

    fn entries(left: &Left) -> &[Entry] {
        match left {
            Left::Entries(e) => e,
            Left::TooMuch => panic!("too much"),
        }
    }

    #[test]
    fn a_look_records_files_folders_and_links_without_following_them() {
        let tmp = TempDir::new("left-look");
        let dir = tmp.path();
        std::fs::write(dir.join("b.txt"), b"hello").unwrap();
        std::fs::set_permissions(dir.join("b.txt"), std::fs::Permissions::from_mode(0o640))
            .unwrap();
        std::fs::create_dir(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/inner"), b"").unwrap();
        // A link to a file outside: recorded as a link, its target's bytes
        // never read.
        std::os::unix::fs::symlink("/etc/hosts", dir.join("c-link")).unwrap();
        std::os::unix::fs::symlink(".", dir.join("d-loop")).unwrap();
        let left = look(dir);
        let e = entries(&left);
        let paths: Vec<&[u8]> = e.iter().map(|e| e.path.as_slice()).collect();
        assert_eq!(
            paths,
            [&b"a"[..], b"a/inner", b"b.txt", b"c-link", b"d-loop"],
            "sorted by path, a folder's entries under it"
        );
        assert_eq!(e[0].kind, Kind::Dir);
        assert_eq!(e[0].size, 0);
        assert_eq!(e[1].kind, Kind::File);
        assert_eq!(e[1].content, Some(harness_core::hash::bytes_hash(b"")));
        assert_eq!(e[2].mode, 0o640);
        assert_eq!(e[2].size, 5);
        assert_eq!(e[2].content, Some(harness_core::hash::bytes_hash(b"hello")));
        assert_eq!(e[3].kind, Kind::Symlink);
        assert_eq!(e[3].target.as_deref(), Some(&b"/etc/hosts"[..]));
        assert_eq!(e[3].content, None, "a link is never followed");
        assert_eq!(e[4].kind, Kind::Symlink, "a link to a folder is not walked");
        assert!(e[2].mtime.is_some());
        assert_eq!(look(dir), left, "the same folder looks the same");
    }

    /// A run may write its own folder, the folder itself included: one that put
    /// a link there, or in the place of the temporary folder above it, is not
    /// followed. The link is the one entry; nothing behind it is.
    #[test]
    fn a_link_in_the_folder_s_own_place_is_recorded_and_never_followed() {
        use std::os::unix::fs::symlink;
        let tmp = TempDir::new("left-top");
        let (elsewhere, runs) = (tmp.path().join("elsewhere"), tmp.path().join("runs"));
        for dir in [elsewhere.join("run"), runs.join("own"), runs.join("bare")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(elsewhere.join("run/file"), b"not the run's to read").unwrap();
        // A link in the place of the folder, and one in that of the folder above.
        symlink(elsewhere.join("run"), runs.join("own/run")).unwrap();
        symlink(&elsewhere, runs.join("moved")).unwrap();
        for (dir, path, target) in [
            (runs.join("own/run"), &b""[..], elsewhere.join("run")),
            (runs.join("moved/run"), b"..", elsewhere.clone()),
        ] {
            let left = look(&dir);
            let e = entries(&left);
            assert_eq!(e.len(), 1, "{e:?}");
            assert_eq!((e[0].path.as_slice(), e[0].kind), (path, Kind::Symlink));
            let to = target.as_os_str().as_encoded_bytes();
            assert_eq!(e[0].target.as_deref(), Some(to));
            assert_eq!(e[0].content, None);
            assert!(!left.same_but_time(&Left::empty()));
        }
        // A file there is an entry like any other; nothing there is none.
        std::fs::write(runs.join("bare/run"), b"x").unwrap();
        let left = look(&runs.join("bare/run"));
        assert_eq!(entries(&left).len(), 1);
        assert_eq!(entries(&left)[0].kind, Kind::File);
        assert_eq!(look(&runs.join("own/none")), Left::empty());
        assert_eq!(look(&runs.join("none/run")), Left::empty());
        // And the folder itself, where it is one, is no entry.
        std::fs::create_dir(runs.join("own/empty")).unwrap();
        assert_eq!(look(&runs.join("own/empty")), Left::empty());
    }

    /// A folder that cannot be looked into is not an empty one: a run that shut
    /// its own folder, or the temporary folder above it, left that one entry,
    /// with the permissions it gave it, whatever it may hold.
    #[test]
    fn a_folder_that_was_shut_is_recorded_as_shut() {
        let tmp = TempDir::new("left-shut");
        let above = tmp.path().join("above");
        let dir = above.join("run");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("file"), b"x").unwrap();
        let shut = |path: &Path, mode| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let open = look(&dir);
        assert_eq!(entries(&open).len(), 1);
        // Neither listed nor entered; listed and not entered; entered and not
        // listed. Of the folder above only entering it is asked.
        for (path, mode, rel) in [
            (&dir, 0o000, &b""[..]),
            (&dir, 0o400, b""),
            (&dir, 0o100, b""),
            (&above, 0o000, b".."),
            (&above, 0o400, b".."),
        ] {
            shut(path, mode);
            let left = look(&dir);
            shut(path, 0o700);
            let e = entries(&left);
            assert_eq!(e.len(), 1, "{mode:o}: {e:?}");
            assert_eq!((e[0].path.as_slice(), e[0].kind), (rel, Kind::Dir));
            assert_eq!((e[0].mode, &e[0].content), (mode, &None));
            assert!(!left.same_but_time(&open) && !left.same_but_time(&Left::empty()));
            assert_eq!(
                differences(&Left::empty(), &Left::empty(), &left),
                ["files left differ (0 vs 1)"]
            );
        }
        shut(&above, 0o100);
        let left = look(&dir);
        shut(&above, 0o700);
        assert_eq!(left, open, "nothing of the folder is hidden");
    }

    #[test]
    fn a_fifo_is_recorded_and_never_opened() {
        let tmp = TempDir::new("left-fifo");
        let fifo = tmp.path().join("pipe");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo runs");
        assert!(made.success());
        // Opening a FIFO with no writer blocks for ever: a watchdog ends the
        // test instead of hanging it.
        let (done, wait) = std::sync::mpsc::channel();
        let dir = tmp.path().to_path_buf();
        std::thread::spawn(move || {
            let _ = done.send(look(&dir));
        });
        let left = match wait.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok(left) => left,
            Err(_) => {
                eprintln!("a look opened a FIFO");
                std::process::exit(1);
            }
        };
        let e = entries(&left);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].kind, Kind::Other);
        assert_eq!(e[0].content, None);
    }

    /// Something that took a file's name after the look at it: the open does
    /// not wait for a pipe's writer and follows no link, and what is there is
    /// recorded as what it is.
    #[test]
    fn what_took_a_file_s_place_after_the_look_is_recorded_as_what_it_is() {
        let tmp = TempDir::new("left-swap");
        let file = tmp.path().join("file");
        std::fs::write(&file, "seen").expect("written");
        let seen = std::fs::symlink_metadata(&file).expect("there");
        let (pipe, link) = (tmp.path().join("pipe"), tmp.path().join("link"));
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.expect("mkfifo runs").success());
        std::os::unix::fs::symlink(&file, &link).expect("link");
        let folder = tmp.path().to_path_buf();
        // As above: a watchdog, for an open that waits would never come back.
        let (done, wait) = std::sync::mpsc::channel();
        let ask = seen.clone();
        std::thread::spawn(move || {
            let now = |path: &Path| {
                let (mut out, mut budget) = (Vec::new(), MAX_LEFT_BYTES);
                let _ = entry(path, b"x", &ask, &mut out, &mut budget);
                out
            };
            let read = |path: &Path| crate::confine::read_seen(path, &ask, 100);
            let _ = done.send((
                [&pipe, &link, &folder].map(|p| now(p)),
                read(&pipe),
                read(&link),
            ));
        });
        let Ok((looks, pipe, link)) = wait.recv_timeout(std::time::Duration::from_secs(10)) else {
            eprintln!("an open waited for a pipe");
            std::process::exit(1);
        };
        let kinds = looks.map(|e| (e.len(), e[0].kind, e[0].content.clone()));
        assert_eq!(
            kinds,
            [
                (1, Kind::Other, None),
                (1, Kind::Symlink, None),
                (1, Kind::Dir, None)
            ]
        );
        // A record read back by that name: no record, as with a link there.
        assert_eq!(pipe, crate::confine::Collected::Invalid);
        assert_eq!(link, crate::confine::Collected::Invalid);
        assert_eq!(
            crate::confine::read_seen(&file, &seen, 100),
            crate::confine::Collected::Bytes(b"seen".to_vec())
        );
    }

    #[test]
    fn past_a_cap_a_look_is_too_much() {
        let tmp = TempDir::new("left-caps");
        let dir = tmp.path();
        for i in 0..MAX_LEFT_ENTRIES {
            std::fs::write(dir.join(format!("f{i:02}")), b"x").unwrap();
        }
        assert_eq!(
            entries(&look(dir)).len(),
            MAX_LEFT_ENTRIES,
            "the cap itself"
        );
        std::fs::write(dir.join("one-more"), b"x").unwrap();
        assert_eq!(look(dir), Left::TooMuch);

        // Bytes: a sparse file just past the budget (no disk taken).
        let tmp = TempDir::new("left-bytes");
        let big = std::fs::File::create(tmp.path().join("big")).unwrap();
        big.set_len(MAX_LEFT_BYTES + 1).unwrap();
        assert_eq!(look(tmp.path()), Left::TooMuch);
        big.set_len(16).unwrap();
        assert_eq!(entries(&look(tmp.path())).len(), 1);
    }

    #[test]
    fn an_unreadable_file_is_recorded_without_its_digest() {
        let tmp = TempDir::new("left-unreadable");
        let path = tmp.path().join("locked");
        std::fs::write(&path, b"abc").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let left = look(tmp.path());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let e = entries(&left);
        assert_eq!((e[0].mode, e[0].size, e[0].content.clone()), (0, 3, None));
    }

    fn file(path: &str, bytes: &[u8], mode: u32, secs: u64) -> Entry {
        Entry {
            path: path.as_bytes().to_vec(),
            kind: Kind::File,
            mode,
            size: bytes.len() as u64,
            content: Some(harness_core::hash::bytes_hash(bytes)),
            target: None,
            mtime: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)),
        }
    }

    #[test]
    fn every_difference_has_its_words() {
        let c = Left::Entries(vec![
            file("in.txt", b"input", 0o644, 0),
            file("out", &[b'x'; 100], 0o640, 5),
            file("z", b"", 0o644, 7),
        ]);
        // The second C run: `out` written "now" (another time), `z` set.
        let mut c2 = c.clone();
        if let Left::Entries(e) = &mut c2 {
            e[1].mtime = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(6));
        }
        assert!(differences(&c, &c2, &c).is_empty());
        let with = |f: &dyn Fn(&mut Vec<Entry>)| {
            let mut m = c.clone();
            if let Left::Entries(e) = &mut m {
                f(e);
            }
            differences(&c, &c2, &m).join("; ")
        };
        assert_eq!(
            with(&|e| e[1] = file("out", b"", 0o640, 5)),
            "file 2 of 3 differs: contents (sizes 100 vs 0)"
        );
        assert_eq!(
            with(&|e| e[1].content = Some("blake3:other".into())),
            "file 2 of 3 differs: contents (sizes 100 vs 100)"
        );
        assert_eq!(
            with(&|e| e[1].mode = 0o644),
            "file 2 of 3 differs: permissions (640 vs 644)"
        );
        assert_eq!(
            with(&|e| e[1].kind = Kind::Dir),
            "file 2 of 3 differs: kind"
        );
        assert_eq!(
            with(&|e| e[1].mtime = None),
            "",
            "a time the two C runs disagree on is not compared"
        );
        assert_eq!(
            with(&|e| e[0].mtime = None),
            "file 1 of 3 differs: modification time"
        );
        assert_eq!(
            with(&|e| {
                e[0].mode = 0o600;
                e[0].mtime = None;
            }),
            "file 1 of 3 differs: permissions (644 vs 600), modification time"
        );
        assert_eq!(with(&|e| e.truncate(2)), "files left differ (3 vs 2)");
        assert_eq!(
            with(&|e| e[2].path = b"y".to_vec()),
            "files left differ (other names)"
        );
        assert_eq!(
            differences(&c, &c2, &Left::TooMuch),
            ["candidate run failed: left more files than the cap"]
        );
        // At most three files, then a count.
        let many: Vec<Entry> = (0..6)
            .map(|i| file(&format!("f{i}"), b"a", 0o644, 1))
            .collect();
        let other: Vec<Entry> = (0..6)
            .map(|i| file(&format!("f{i}"), b"b", 0o644, 1))
            .collect();
        let (many, other) = (Left::Entries(many), Left::Entries(other));
        assert_eq!(
            differences(&many, &many, &other).join("; "),
            "file 1 of 6 differs: contents (sizes 1 vs 1); file 2 of 6 differs: contents (sizes \
             1 vs 1); file 3 of 6 differs: contents (sizes 1 vs 1); and 3 more"
        );
    }

    /// Two runs of a test program: the words of `differences`, by position,
    /// with no time compared; a look that is too much on either side is the
    /// limit's words.
    #[test]
    fn two_runs_are_described_in_the_same_words_without_times() {
        let one = Left::Entries(vec![
            file("in.txt", b"input", 0o644, 0),
            file("out", &[b'x'; 100], 0o640, 5),
            file("z", b"", 0o644, 7),
        ]);
        assert!(two_run_differences(&one, &one).is_empty());
        let with = |f: &dyn Fn(&mut Vec<Entry>)| {
            let mut m = one.clone();
            if let Left::Entries(e) = &mut m {
                f(e);
            }
            two_run_differences(&one, &m).join("; ")
        };
        assert_eq!(
            with(&|e| e[1] = file("out", b"", 0o640, 5)),
            "file 2 of 3 differs: contents (sizes 100 vs 0)"
        );
        assert_eq!(
            with(&|e| e[0].mtime = None),
            "",
            "a time is never compared between two runs"
        );
        assert_eq!(
            with(&|e| e[2].mode = 0o600),
            "file 3 of 3 differs: permissions (644 vs 600)"
        );
        assert_eq!(with(&|e| e.truncate(1)), "files left differ (3 vs 1)");
        assert_eq!(
            with(&|e| e[2].path = b"secret-name".to_vec()),
            "files left differ (other names)",
            "no name is shown"
        );
        let limit = "the test program left more files than the limit of 64, or more than 256 MiB";
        assert_eq!(two_run_differences(&one, &Left::TooMuch), [limit]);
        assert_eq!(two_run_differences(&Left::TooMuch, &one), [limit]);
        assert_eq!(too_much_words(), limit);
    }

    #[test]
    fn a_passing_comparison_counts_the_files_left_only_when_there_are_some() {
        assert_eq!(identical_files_tail(&Left::empty()), "");
        assert_eq!(
            identical_files_tail(&Left::Entries(vec![file("a", b"x", 0o644, 1)])),
            "; 1 file identical"
        );
        assert_eq!(
            identical_files_tail(&Left::Entries(vec![
                file("a", b"x", 0o644, 1),
                file("b", b"y", 0o644, 1)
            ])),
            "; 2 files identical"
        );
    }

    /// What stood beside an input and no run touched is told of in no words;
    /// what one of them changed, took away or put in its place is.
    #[test]
    fn what_no_run_touched_is_not_told_of() {
        let (input, dict) = (file("in", b"i", 0o644, 0), file("dict", b"d", 0o644, 0));
        let out = |bytes: &[u8]| file("out", bytes, 0o644, 9);
        let before = Left::Entries(vec![dict.clone(), input.clone()]);
        let with = |more: &[Entry]| Left::Entries(more.to_vec());
        let plain = with(&[dict.clone(), input.clone(), out(b"o")]);
        let [a, b] = touched(&before, [&plain, &plain]);
        assert_eq!((a, b), (with(&[out(b"o")]), with(&[out(b"o")])));
        let words = |one: &Left, other: &Left| {
            let [one, other] = touched(&before, [one, other]);
            two_run_differences(&one, &other).join("; ")
        };
        assert_eq!(
            words(&plain, &with(&[dict.clone(), input.clone(), out(b"")])),
            "file 1 of 1 differs: contents (sizes 1 vs 0)"
        );
        let gone = with(&[input.clone(), out(b"o")]);
        assert_eq!(words(&plain, &gone), "files left differ (2 vs 1)");
        assert_eq!(words(&gone, &gone), "");
        let rewritten = with(&[file("dict", b"dd", 0o644, 9), input.clone(), out(b"o")]);
        assert_eq!(
            words(&plain, &rewritten),
            "file 1 of 2 differs: contents (sizes 1 vs 2)"
        );
        // Written over with the same bytes: the run did that too.
        let same = with(&[file("dict", b"d", 0o644, 9), input.clone()]);
        assert_eq!(
            touched(&before, [&same]),
            [with(&[file("dict", b"d", 0o644, 9)])]
        );
        assert_eq!(
            touched(&before, [&Left::TooMuch, &plain]),
            [Left::TooMuch, plain.clone()]
        );
    }

    #[test]
    fn looks_agree_without_times_and_count_what_changed() {
        let before = Left::Entries(vec![file("in", b"i", 0o644, 0)]);
        let after = Left::Entries(vec![
            file("in", b"i", 0o644, 0),
            file("out", b"o", 0o644, 9),
        ]);
        assert_eq!(after.changed_from(&before), 1);
        assert_eq!(before.changed_from(&before), 0);
        assert_eq!(
            Left::TooMuch.changed_from(&before),
            MAX_LEFT_ENTRIES as u64 + 1
        );
        let mut later = after.clone();
        if let Left::Entries(e) = &mut later {
            e[1].mtime = None;
        }
        assert!(after.same_but_time(&later));
        assert_ne!(after, later);
        assert!(!after.same_but_time(&before));
        assert!(!after.same_but_time(&Left::TooMuch));
    }
}
