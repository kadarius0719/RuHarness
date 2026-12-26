//! The proof that a C file cut into parts (`harness_scan::cut_file`) is the
//! same C: a real compiler, and the names in its objects. Used by the test of
//! a small program and by the example that proves a real project
//! (`examples/cut_proof.rs`).

use harness_scan::cut_file::{cut, Cut, Decided, Request};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// One C file of a program and how it is compiled.
#[derive(Clone)]
pub struct CFile {
    pub path: PathBuf,
    pub flags: Vec<String>,
}

/// Compile `file` (or `text_at` in its place) to `out` with `more` flags; what
/// the compiler said.
pub fn compile(file: &CFile, text_at: Option<&Path>, more: &[&str], out: &Path) -> String {
    let mut cc = Command::new("cc");
    cc.args(&file.flags).args(more);
    if text_at.is_some() {
        let folder = file.path.parent().expect("a folder");
        cc.arg("-iquote").arg(folder);
    }
    cc.args(["-c", "-o"])
        .arg(out)
        .arg(text_at.unwrap_or(&file.path));
    let ran = cc.output().expect("cc");
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(ran.status.success(), "{}: {said}", out.display());
    said
}

/// The project's own files `file` includes, directly or not.
pub fn headers(file: &CFile) -> Vec<Vec<u8>> {
    let ran = Command::new("cc")
        .args(&file.flags)
        .arg("-MM")
        .arg(&file.path)
        .output()
        .expect("cc");
    assert!(ran.status.success());
    String::from_utf8_lossy(&ran.stdout)
        .replace("\\\n", " ")
        .split_whitespace()
        .skip(1)
        .filter(|w| Path::new(w) != file.path && !w.ends_with(".json"))
        .map(|h| std::fs::read(h).expect("header"))
        .collect()
}

/// What an object holds: the names other files see, those it takes from
/// elsewhere, and its private data that can change.
#[derive(Default)]
pub struct Names {
    pub defines: BTreeSet<String>,
    pub needs: BTreeSet<String>,
    pub private_data: BTreeSet<String>,
}

pub fn names(object: &Path) -> Names {
    let ran = Command::new("nm").arg(object).output().expect("nm");
    assert!(ran.status.success());
    let mut out = Names::default();
    for line in String::from_utf8_lossy(&ran.stdout).lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (Some(name), Some(kind)) = (words.last(), words.len().checked_sub(2).map(|n| words[n]))
        else {
            continue;
        };
        let name = if cfg!(target_os = "macos") {
            name.strip_prefix('_').unwrap_or(name)
        } else {
            name
        };
        if name.starts_with("ltmp") || name.starts_with("l_") {
            // The assembler's own.
            continue;
        }
        let set = match kind {
            "U" => &mut out.needs,
            "d" | "b" => &mut out.private_data,
            k if k.chars().all(|c| c.is_ascii_uppercase()) => &mut out.defines,
            _ => continue,
        };
        set.insert(name.to_string());
    }
    out
}

/// A file cut, its parts written and compiled, their names compared.
pub struct Proved {
    /// What the cutter gave.
    #[allow(dead_code)]
    pub cut: Cut,
    /// An object for each part.
    pub objects: Vec<PathBuf>,
}

/// Cut `file`, compile it and its parts, and check: no warning the original
/// does not give (with the project's own flags, and with every common one),
/// and the parts' names together are the original's plus those said to have
/// lost `static`.
pub fn prove(file: &CFile, others: &[PathBuf], max_bytes: usize, dir: &Path) -> Proved {
    let stem = file
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("a name");
    let text = std::fs::read(&file.path).expect("the C");
    let headers = headers(file);
    let headers: Vec<&[u8]> = headers.iter().map(Vec::as_slice).collect();
    let mut taken = BTreeSet::new();
    for other in others {
        let held = names(other);
        taken.extend(held.defines);
        taken.extend(held.needs);
    }
    let shown = file.path.to_str().expect("utf-8");
    let began = std::time::Instant::now();
    let done = cut(&Request {
        file: shown,
        text: &text,
        headers: &headers,
        taken: &taken,
        max_bytes,
    })
    .unwrap_or_else(|e| panic!("{shown} is not cut: {e}"));
    println!("{stem}: cut in {:?}", began.elapsed());

    let warnings = |said: &str| -> BTreeSet<String> {
        said.lines()
            .filter(|l| l.contains("warning:"))
            .map(str::to_string)
            .collect()
    };
    let original = dir.join(format!("{stem}.o"));
    let strict = dir.join(format!("{stem}-strict.o"));
    let said = warnings(&compile(file, None, &[], &original));
    let said_strict = warnings(&compile(file, None, &["-Wall", "-Wextra"], &strict));
    let mut parts = Vec::new();
    let mut objects = Vec::new();
    let mut defines = BTreeSet::new();
    let mut private: BTreeMap<String, usize> = BTreeMap::new();
    for (n, part) in done.parts.iter().enumerate() {
        let path = dir.join(format!("{stem}.part{}.c", n + 1));
        std::fs::write(&path, &part.text).expect("written");
        let object = path.with_extension("o");
        let new: Vec<String> = warnings(&compile(file, Some(&path), &[], &object))
            .difference(&said)
            .cloned()
            .collect();
        assert!(new.is_empty(), "part {}: {new:#?}", n + 1);
        let flags = ["-Wall", "-Wextra"];
        let new: Vec<String> = warnings(&compile(file, Some(&path), &flags, &strict))
            .difference(&said_strict)
            .cloned()
            .collect();
        println!(
            "{stem} part {}: {} functions, {} names exported, {} bytes of their own; {} repeated, {} bytes; {} bytes in \
             all; {} warnings of -Wall -Wextra the original does not give {new:?}",
            n + 1,
            part.functions.len(),
            names(&object).defines.len(),
            part.own_bytes,
            part.repeated.len(),
            part.repeated_bytes,
            part.text.len(),
            new.len(),
        );
        let held = names(&object);
        for name in held.defines {
            assert!(defines.insert(name.clone()), "`{name}` is defined twice");
        }
        // Without the optimiser, which merges variables under names of its own.
        compile(file, Some(&path), &["-O0"], &strict);
        for name in names(&strict).private_data {
            *private.entry(name).or_default() += 1;
        }
        parts.push(path);
        objects.push(object);
    }
    for decision in &done.decisions {
        println!("{stem} {decision}");
    }
    private.retain(|_, n| *n > 1);
    assert!(private.is_empty(), "private data in two parts: {private:?}");

    let renamed: BTreeMap<&str, &str> = done
        .decisions
        .iter()
        .filter_map(|d| match &d.what {
            Decided::Renamed(to) => Some((d.name.as_str(), to.as_str())),
            _ => None,
        })
        .collect();
    let lost: BTreeSet<String> = done
        .decisions
        .iter()
        .filter(|d| matches!(d.what, Decided::LostStatic(_) | Decided::Shared(..)))
        .map(|d| {
            renamed
                .get(d.name.as_str())
                .unwrap_or(&d.name.as_str())
                .to_string()
        })
        .collect();
    let was = names(&original).defines;
    let extra: BTreeSet<&String> = defines.difference(&was).collect();
    let gone: Vec<&String> = was.difference(&defines).collect();
    assert!(gone.is_empty(), "no part defines {gone:?}");
    // One the build's `#if`s leave out is said to have lost `static`, and is
    // in no object; nothing else may be new.
    let unsaid: Vec<_> = extra.iter().filter(|n| !lost.contains(**n)).collect();
    assert!(unsaid.is_empty(), "defined and not said: {unsaid:?}");
    let clash: Vec<_> = extra.iter().filter(|n| taken.contains(**n)).collect();
    assert!(clash.is_empty(), "names of two files: {clash:?}");
    println!(
        "{stem}: {} parts; the original exports {} names, the parts {}: {} lost `static` ({} said, \
         the rest not in this build), {} renamed",
        parts.len(),
        was.len(),
        defines.len(),
        extra.len(),
        lost.len(),
        renamed.len()
    );
    Proved { cut: done, objects }
}

/// What a program that has ended left in its folder `dir`, by name: the bytes of
/// each plain file, which is then emptied (nothing is deleted here). Whoever
/// looks is in no confinement and the program was, so nothing is followed: a
/// link, a pipe, a folder or anything else is left as it is, and said; and so is
/// `dir`, or the folder it lies in, when it is no folder any more. The program
/// must have been one process: what still runs could change a file between the
/// look at it and its opening.
pub fn left_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let kind = |path: &Path| std::fs::symlink_metadata(path).map(|meta| meta.file_type());
    let mut left = BTreeMap::new();
    let mut leave = |name: String, what: &str| {
        println!("left as it is, {what}: {name} in {}", dir.display());
        left.insert(name, format!("({what})").into_bytes());
    };
    for folder in dir.parent().into_iter().chain([dir]) {
        if !kind(folder).is_ok_and(|kind| kind.is_dir()) {
            leave("its folder".into(), "no folder any more");
            return left;
        }
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        leave("its folder".into(), "not to be listed");
        return left;
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.expect("entry").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        match kind(&path) {
            Ok(kind) if kind.is_file() => files.push((name.into_owned(), path)),
            Ok(kind) if kind.is_symlink() => leave(name.into_owned(), "a link"),
            Ok(kind) if kind.is_dir() => leave(name.into_owned(), "a folder"),
            Ok(_) => leave(name.into_owned(), "no plain file"),
            Err(_) => leave(name.into_owned(), "not to be looked at"),
        }
    }
    for (name, path) in files {
        left.insert(name, std::fs::read(&path).unwrap_or_default());
        std::fs::File::create(&path).ok();
    }
    left
}

pub fn link(objects: &[PathBuf], out: &Path) {
    let ran = Command::new("cc")
        .arg("-o")
        .arg(out)
        .args(objects)
        .output()
        .expect("cc");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}
