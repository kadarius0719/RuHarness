//! A folder of the person's that a command writes into, outside the
//! project: `harness export --to` and `harness build --to` share these
//! rules. The folder must be new, empty, or hold a marker file this same
//! command wrote there before (listing what it wrote); never a link, never
//! inside the project or holding it. A second run removes what the marker
//! lists, and nothing else, before it writes; a file of the person's where
//! the command would write is a refusal, never overwritten.

use harness_core::error::Error;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Finder's folder notes: an otherwise empty folder holding one is empty.
const DS_STORE: &str = ".DS_Store";

/// The words a command's refusals use, so each speaks of itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Words {
    /// The way out, before the kind of folder: "export to" (… an empty
    /// folder).
    pub to: &'static str,
    /// What an earlier run left: "earlier export".
    pub earlier: &'static str,
    /// This run: "this export".
    pub this: &'static str,
}

/// The folder a command writes.
#[derive(Debug)]
pub(crate) struct Destination {
    /// Absolute and resolved (its existing part canonical).
    pub dir: PathBuf,
    /// What the earlier run's marker lists, when the folder holds one.
    pub previous: Option<Vec<String>>,
}

/// Reads a marker's bytes: the files it lists, or why it cannot be read.
pub(crate) type ReadMarker<'a> = &'a dyn Fn(&[u8]) -> Result<Vec<String>, String>;

/// Resolve `to` and refuse a folder the command may not write, in plain
/// words (`Ok(Err)`): inside the project (`root`, canonical), holding it, a
/// link, not a folder, or not empty without the command's own `marker`
/// (one that `read` cannot read too).
pub(crate) fn destination(
    to: &Path,
    root: &Path,
    marker: &str,
    max_marker_bytes: u64,
    read: ReadMarker<'_>,
    words: &Words,
) -> Result<Result<Destination, String>, Error> {
    let shown = to.display();
    let way = words.to;
    let absolute = if to.is_absolute() {
        to.to_path_buf()
    } else {
        let cwd = std::env::current_dir().map_err(|e| Error::io(Path::new("."), e))?;
        cwd.join(to)
    };
    let meta = std::fs::symlink_metadata(&absolute);
    let exists = meta.is_ok();
    if let Ok(meta) = &meta {
        if meta.file_type().is_symlink() {
            return Ok(Err(format!(
                "{shown} is a link: {way} a real folder (where it points, for example)"
            )));
        }
        if !meta.is_dir() {
            return Ok(Err(format!(
                "{shown} is a file, not a folder: {way} a new folder"
            )));
        }
    }
    // The existing part resolved, the part still to make added by name.
    let mut existing = absolute.clone();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let resolved = loop {
        match existing.canonicalize() {
            Ok(canon) => break canon,
            Err(_) => {
                let Some(last) = existing.file_name().map(|n| n.to_os_string()) else {
                    return Ok(Err(format!("{shown} cannot be made: {way} another folder")));
                };
                tail.push(last);
                if !existing.pop() {
                    return Ok(Err(format!("{shown} cannot be made: {way} another folder")));
                }
            }
        }
    };
    let mut dir = resolved;
    for part in tail.iter().rev() {
        dir.push(part);
    }
    if dir.starts_with(root) {
        return Ok(Err(format!(
            "{shown} is inside the project, where the harness reads every file: {way} a folder \
             outside it"
        )));
    }
    if root.starts_with(&dir) {
        return Ok(Err(format!(
            "{shown} holds the project: {way} a folder of its own outside it"
        )));
    }
    if !exists {
        return Ok(Ok(Destination {
            dir,
            previous: None,
        }));
    }
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))? {
        let entry = entry.map_err(|e| Error::io(&dir, e))?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.retain(|n| n != DS_STORE);
    if names.is_empty() {
        return Ok(Ok(Destination {
            dir,
            previous: None,
        }));
    }
    if !names.iter().any(|n| n == marker) {
        return Ok(Err(format!(
            "{shown} is not empty and holds no {}: {way} an empty folder, or to a new one",
            words.earlier
        )));
    }
    let marker_path = dir.join(marker);
    let listed = harness_core::ledger::read_regular(&marker_path, max_marker_bytes)
        .map_err(|e| e.to_string())
        .and_then(|bytes| read(&bytes));
    match listed {
        Ok(files) => Ok(Ok(Destination {
            dir,
            previous: Some(files),
        })),
        Err(why) => Ok(Err(format!(
            "{shown} holds a {marker} that cannot be read ({why}): {way} an empty folder, or to \
             a new one"
        ))),
    }
}

/// What the folder holds at `rel` (relative to `dir`), links never
/// followed: `None` when nothing.
fn entry_kind(dir: &Path, rel: &str) -> Option<std::fs::FileType> {
    std::fs::symlink_metadata(dir.join(rel))
        .ok()
        .map(|m| m.file_type())
}

/// Every folder above `rel` inside the folder (`a`, `a/b` for `a/b/c`).
pub(crate) fn ancestors(rel: &str) -> Vec<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    (1..parts.len()).map(|n| parts[..n].join("/")).collect()
}

/// The refusal when the folder holds something of its own where the
/// command would write (`new`): a file the earlier run did not list, or a
/// link or a file where a folder goes. `None` when the way is clear.
pub(crate) fn collision(
    dest: &Destination,
    new: &BTreeSet<String>,
    to: &Path,
    words: &Words,
) -> Option<String> {
    let listed: BTreeSet<&str> = dest
        .previous
        .as_ref()
        .map(|files| files.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let (way, this, earlier) = (words.to, words.this, words.earlier);
    for rel in new {
        for folder in ancestors(rel) {
            match entry_kind(&dest.dir, &folder) {
                None => break,
                Some(t) if t.is_dir() => {}
                Some(_) if listed.contains(folder.as_str()) => break,
                Some(_) => {
                    return Some(format!(
                        "{} holds {folder}, which is not a folder, where {this} writes {rel}: \
                         move it away, or {way} another folder",
                        to.display()
                    ))
                }
            }
        }
        if entry_kind(&dest.dir, rel).is_some() && !listed.contains(rel.as_str()) {
            return Some(format!(
                "{} holds {rel}, which {this} would write and the {earlier} did not: move it \
                 away, or {way} another folder",
                to.display()
            ));
        }
    }
    None
}

/// Remove the files the earlier run listed (a file or a link, never
/// through a link: a listed path under a folder that is now a link is left
/// alone), then each folder they leave empty, then the `marker`; the count
/// of files removed.
pub(crate) fn remove_previous(dest: &Destination, marker: &str) -> Result<usize, Error> {
    let Some(files) = &dest.previous else {
        return Ok(0);
    };
    let mut removed = 0;
    let mut folders: BTreeSet<String> = BTreeSet::new();
    for rel in files {
        let real_folders = ancestors(rel)
            .iter()
            .all(|f| entry_kind(&dest.dir, f).is_some_and(|t| t.is_dir()));
        if !real_folders {
            continue;
        }
        match entry_kind(&dest.dir, rel) {
            Some(t) if !t.is_dir() => {
                let path = dest.dir.join(rel);
                std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
                removed += 1;
                folders.extend(ancestors(rel));
            }
            _ => {}
        }
    }
    // Deepest first; a folder that still holds something stays.
    let mut folders: Vec<String> = folders.into_iter().collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.matches('/').count()));
    for folder in folders {
        let path = dest.dir.join(&folder);
        if entry_kind(&dest.dir, &folder).is_some_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir(&path);
        }
    }
    let marker_path = dest.dir.join(marker);
    std::fs::remove_file(&marker_path).map_err(|e| Error::io(&marker_path, e))?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: Words = Words {
        to: "write it to",
        earlier: "earlier write",
        this: "this write",
    };

    fn read(bytes: &[u8]) -> Result<Vec<String>, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "not text".to_string())?;
        Ok(text.lines().map(str::to_string).collect())
    }

    /// A folder of this test's own under the workspace's `target/`.
    fn scratch(tag: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../target/tmp/out-folder-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    #[test]
    fn the_folders_above_a_file() {
        assert_eq!(ancestors("a/b/c"), ["a", "a/b"]);
        assert!(ancestors("a").is_empty());
    }

    #[test]
    fn a_folder_is_new_empty_or_holds_the_marker_and_a_second_run_removes_only_its_own() {
        let base = scratch("rules");
        let root = base.join("project");
        std::fs::create_dir_all(root.join("migration")).unwrap();
        let dest_of = |p: &Path| destination(p, &root, ".mark", 1 << 20, &read, &WORDS).unwrap();

        // Inside the project (its migration/ too), or holding it: refused.
        for inside in [root.join("migration/out"), root.join("out")] {
            let words = dest_of(&inside).unwrap_err();
            assert!(words.contains("is inside the project"), "{words}");
            assert!(
                words.ends_with("write it to a folder outside it"),
                "{words}"
            );
        }
        assert!(dest_of(&base).unwrap_err().contains("holds the project"));

        // New, then empty: fine, nothing earlier.
        let out = base.join("out");
        assert!(dest_of(&out).unwrap().previous.is_none());
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(DS_STORE), b"").unwrap();
        assert!(dest_of(&out).unwrap().previous.is_none());

        // A foreign file: refused, in the command's own words.
        std::fs::write(out.join("theirs.txt"), b"x").unwrap();
        assert_eq!(
            dest_of(&out).unwrap_err(),
            format!(
                "{} is not empty and holds no earlier write: write it to an empty folder, or \
                 to a new one",
                out.display()
            )
        );

        // With the marker: what it lists is replaced, the rest stays.
        std::fs::create_dir_all(out.join("a/lib")).unwrap();
        std::fs::write(out.join("a/lib/x.a"), b"x").unwrap();
        std::fs::write(out.join("a/p"), b"p").unwrap();
        std::fs::write(out.join(".mark"), b"a/lib/x.a\na/p\n").unwrap();
        let dest = dest_of(&out).unwrap();
        let new: BTreeSet<String> = ["a/p".to_string(), "a/lib/y.a".to_string()].into();
        assert_eq!(collision(&dest, &new, &out, &WORDS), None);
        let mine: BTreeSet<String> = ["theirs.txt".to_string()].into();
        assert_eq!(
            collision(&dest, &mine, &out, &WORDS).unwrap(),
            format!(
                "{} holds theirs.txt, which this write would write and the earlier write did \
                 not: move it away, or write it to another folder",
                out.display()
            )
        );
        assert_eq!(remove_previous(&dest, ".mark").unwrap(), 2);
        assert!(!out.join("a").exists(), "emptied folders go");
        assert!(!out.join(".mark").exists());
        assert!(out.join("theirs.txt").is_file(), "the person's file stays");

        // A marker that cannot be read: refused.
        std::fs::write(out.join(".mark"), [0xff, 0xfe]).unwrap();
        assert!(dest_of(&out)
            .unwrap_err()
            .contains("holds a .mark that cannot be read (not text)"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
