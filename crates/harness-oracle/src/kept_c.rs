//! The C program kept between checks: `migration/build/.c-program/<key>/`.
//!
//! The project's C does not change while its pieces move to Rust, so the
//! whole program's all-C build — every C file's object and the linked
//! program — is kept and taken again by the next check, until anything that
//! could change one compiled part changes. The fingerprint (`<key>`, one
//! for everything) covers:
//! - every compile's and the link's arguments as the build passes them
//!   (the judge's flags, the configuration's, the include folders, each C
//!   file's path, the link arguments), with the output's name left out;
//! - the compiler: everything `cc --version` prints, the `PATH` it is found
//!   on and the folder it starts in;
//! - the sandbox mode;
//! - the bytes of every file of the project (a link by where it points),
//!   but `.git/` and `migration/` — so a header added where an include
//!   would now find it is a new key too.
//!
//! The folder's `complete` file, written last, lists every kept part with
//! its digest, taken right after its build, and every file the compiles
//! read as the compiler lists them (`cc -M`, asked before anything is
//! compiled: the system's headers, the SDK's settings) with its digest,
//! taken before the compiles. A check takes the folder only when every
//! part and every such file still has those bytes; else it builds from
//! nothing. A folder without its `complete` file is never taken.
//!
//! Who can write the folder: no child process of the harness. The objects
//! are compiled where the all-C build always compiled them (the piece's own
//! build folder, `whole_c.obj/`; the real-inputs check's and the export's,
//! [`link_c`]), the program linked where it always was (`whole_c`); the
//! harness itself then moves the folder into place. Kept
//! only where every run of the model's code is confined (the sandbox): a
//! confined run writes files only in its own fresh temporary folder, and no
//! tool profile lists this one. Without the sandbox nothing is kept and every
//! check builds, as before.

use crate::exec::Runner;
use crate::perf::build::{self, AfterLink, Compile, Hashed, How};
use crate::{cc_argv, inside, Base, CcInvocation};
use harness_core::error::Error;
use harness_core::hash;
use harness_core::timings::Stopwatch;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The kept folders' folder, in the ledger's build folder. A unit id cannot
/// start with a dot, so no piece's build folder can take its name.
pub(crate) const KEPT_DIR: &str = ".c-program";
/// The file written last: a folder without it is never taken.
pub(crate) const MARKER: &str = "complete";
/// The linked all-C program, in a kept folder.
pub(crate) const PROGRAM: &str = "program";
/// The marker's first line.
const HEADER: &str = "ruharness-kept-c-program v1";
/// The most a marker may hold.
const MAX_MARKER_BYTES: u64 = 64 << 20;
/// The output name the fingerprint gives every compile.
const OBJECT: &str = "OBJECT";

/// The stretch of the whole-program check that builds the C program.
pub(crate) const PART_BUILT: &str = "build the C program";
/// The stretch that fingerprints the C and checks the kept folder.
pub(crate) const PART_LOOK: &str = "look for the kept C program";
/// The stretch that takes the kept C program.
pub(crate) const PART_KEPT: &str = "use the kept C program";

/// A complete kept folder: its objects, one per C file, each with the
/// digest taken right after its build.
#[derive(Debug)]
pub(crate) struct Kept {
    /// `(C file, its object)`, in the build's file order.
    objects: Vec<(PathBuf, Hashed)>,
    /// The linked all-C program.
    program: Hashed,
}

impl Kept {
    /// The kept object of the C file `c`.
    pub(crate) fn object_of(&self, c: &Path) -> Option<Hashed> {
        self.objects
            .iter()
            .find(|(source, _)| source == c)
            .map(|(_, object)| object.clone())
    }
}

/// What the all-C build is made of.
pub(crate) struct AllC<'a> {
    pub base: &'a Base,
    pub link_args: &'a [String],
    pub runner: &'a Runner,
    /// The ledger's build folder (canonical).
    pub build_root: &'a Path,
    /// The program's C files, in the build's order.
    pub c_files: &'a [PathBuf],
    /// Keep and take the folder: only when every run of the model's code
    /// is confined.
    pub keep: bool,
}

/// The all-C program at `out`, as the whole-program check has always built
/// it ([`crate::perf::build::whole_cc_into`]: every C file compiled with its
/// own arguments, one link; a failure is an `Err`), its compiles a few at a
/// time — or the kept one, copied to `out`. `Some(kept)` when the folder is
/// complete for this build now, its objects for the program with the Rust
/// in it to take. Each stretch is timed in `watch`.
pub(crate) fn whole_c(
    all: &AllC<'_>,
    out: &Path,
    watch: &mut Stopwatch,
) -> Result<Option<Kept>, Error> {
    if !all.keep {
        watch.part(PART_BUILT);
        build(all, out, AfterLink::Remove)?;
        return Ok(None);
    }
    watch.part(PART_LOOK);
    let Some(key) = fingerprint(all)? else {
        watch.part(PART_BUILT);
        build(all, out, AfterLink::Remove)?;
        return Ok(None);
    };
    let root = kept_root(all.build_root)?;
    let dir = root.join(folder_name(&key));
    if let Some(kept) = read_kept(&dir, &key, all.c_files)? {
        watch.part(PART_KEPT);
        if take_program(&kept, out)? {
            return Ok(Some(kept));
        }
    }
    watch.part(PART_BUILT);
    remove_entry(&dir)?;
    build_and_keep(all, out, &key, &root, &dir)
}

/// The all-C program linked at `out` exactly as
/// [`crate::perf::build::whole_cc_into`] links it (a failure is an `Err`),
/// for a check that runs the C program but not the whole-program check
/// (the real-inputs check, the export): when the kept folder is complete
/// for this build, every object is taken from it and only the link runs —
/// the objects copied into `<out>.obj/` under the names a build there
/// gives them, so the program is the one a build there links. Otherwise
/// it is built, and kept where `all.keep`, as [`whole_c`] does. `true`
/// when the kept objects were taken.
pub(crate) fn link_c(all: &AllC<'_>, out: &Path) -> Result<bool, Error> {
    let key = match all.keep {
        true => fingerprint(all)?,
        false => None,
    };
    let Some(key) = key else {
        build(all, out, AfterLink::Remove)?;
        return Ok(false);
    };
    let root = kept_root(all.build_root)?;
    let dir = root.join(folder_name(&key));
    match read_kept(&dir, &key, all.c_files)? {
        Some(kept) => {
            let compile = Compile {
                runner: all.runner,
                cflags: &[],
                strict: true,
            };
            let how = How {
                prebuilt: &|c| kept.object_of(c),
                workers: crate::pool::build_workers(),
                objects_after: AfterLink::Remove,
            };
            build::build_program_with(
                &compile,
                all.base,
                all.link_args,
                out,
                all.c_files,
                &|c| all.base.file_args(c),
                &how,
            )?
            .map_err(Error::Invariant)?;
            Ok(true)
        }
        None => {
            remove_entry(&dir)?;
            build_and_keep(all, out, &key, &root, &dir)?;
            Ok(false)
        }
    }
}

/// The folder's name: the fingerprint's first 32 hex digits.
fn folder_name(key: &str) -> String {
    let hex = key.strip_prefix(hash::HASH_PREFIX).unwrap_or(key);
    hex.chars().take(32).collect()
}

/// `<build_root>/.c-program/`, made when missing; a link or a file in its
/// place is removed, never followed.
fn kept_root(build_root: &Path) -> Result<PathBuf, Error> {
    let raw = build_root.join(KEPT_DIR);
    if let Ok(m) = std::fs::symlink_metadata(&raw) {
        if m.file_type().is_symlink() || !m.is_dir() {
            std::fs::remove_file(&raw).map_err(|e| Error::io(&raw, e))?;
        }
    }
    std::fs::create_dir_all(&raw).map_err(|e| Error::io(&raw, e))?;
    inside("whole-program", "kept C program folder", &raw, build_root)
}

/// Remove `path`, whatever it is (a link itself, never its target);
/// nothing there is no error.
fn remove_entry(path: &Path) -> Result<(), Error> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path).map_err(|e| Error::io(path, e)),
        Ok(_) => std::fs::remove_file(path).map_err(|e| Error::io(path, e)),
        Err(_) => Ok(()),
    }
}

/// The all-C build at `out`, `objects_after` saying what becomes of
/// `<out>.obj/`: the objects, in file order.
fn build(all: &AllC<'_>, out: &Path, objects_after: AfterLink) -> Result<Vec<Hashed>, Error> {
    let compile = Compile {
        runner: all.runner,
        cflags: &[],
        strict: true,
    };
    let how = How {
        prebuilt: &|_| None,
        workers: crate::pool::build_workers(),
        objects_after,
    };
    build::build_program_with(
        &compile,
        all.base,
        all.link_args,
        out,
        all.c_files,
        &|c| all.base.file_args(c),
        &how,
    )?
    .map_err(Error::Invariant)
}

/// The fingerprint of the all-C build as it would run now (see the module
/// docs); `None` when a file of the project cannot be read.
fn fingerprint(all: &AllC<'_>) -> Result<Option<String>, Error> {
    let cc = all
        .runner
        .tool(&["cc".to_string(), "--version".to_string()])?;
    let mut compiles: Vec<Vec<String>> = Vec::with_capacity(all.c_files.len());
    let c_flag = ["-c".to_string()];
    for c in all.c_files {
        let args = all.base.file_args(c)?;
        compiles.push(cc_argv(&CcInvocation {
            args: &args,
            cflags: &c_flag,
            quiet: true,
            out: Path::new(OBJECT),
            inputs: std::slice::from_ref(c),
            libs: &[],
        })?);
    }
    let link = cc_argv(&CcInvocation {
        args: &all.base.link_file_args(),
        cflags: &[],
        quiet: true,
        out: Path::new(PROGRAM),
        inputs: &[],
        libs: all.link_args,
    })?;
    let Some(files) = project_files(&all.base.root) else {
        return Ok(None);
    };
    let path = crate::exec::child_path(std::env::var_os("PATH"), &all.runner.root)
        .map(|p| p.to_string_lossy().into_owned());
    let doc = serde_json::json!({
        "v": 1,
        "sandbox": crate::sandbox_mode(),
        "cc": String::from_utf8_lossy(&cc),
        "path": path,
        "work": all.runner.work.to_string_lossy(),
        "compiles": compiles,
        "link": link,
        "files": files,
    });
    Ok(Some(hash::bytes_hash(doc.to_string().as_bytes())))
}

/// Every entry under the project `root` (canonical) but `.git/` folders and
/// the ledger (`migration/`), sorted: a file by its bytes' digest, a link by
/// where it points, anything else by its name alone. Links are never
/// followed. `None` when an entry cannot be read.
fn project_files(root: &Path) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(dir) = folders.pop() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
            .ok()?
            .map(|e| e.map(|e| e.path()))
            .collect::<Result<_, _>>()
            .ok()?;
        entries.sort();
        for path in entries {
            let name = path.file_name()?.to_string_lossy().into_owned();
            if name == ".git" || (dir == root && name == harness_core::ledger::MIGRATION_DIR) {
                continue;
            }
            let rel = path.strip_prefix(root).ok()?.to_string_lossy().into_owned();
            let meta = std::fs::symlink_metadata(&path).ok()?;
            let what = if meta.file_type().is_symlink() {
                format!("link {}", std::fs::read_link(&path).ok()?.to_string_lossy())
            } else if meta.is_dir() {
                folders.push(path);
                continue;
            } else if meta.is_file() {
                hash::file_hash(&path).ok()?
            } else {
                "other".to_string()
            };
            out.push((rel, what));
        }
    }
    out.sort();
    Some(out)
}

/// Every file the compiles of the all-C build read, as the compiler lists
/// them (`cc -M` with each compile's arguments, a few at a time), each with
/// its digest taken now, before anything is compiled. `None` when a list
/// cannot be had or read, or a file in it cannot be hashed: then nothing
/// is kept.
fn compiles_read(all: &AllC<'_>) -> Result<Option<Vec<(PathBuf, String)>>, Error> {
    let lists = build::pool(all.c_files.len(), crate::pool::build_workers(), &|i| {
        let c = &all.c_files[i];
        let args = all.base.file_args(c)?;
        let argv = cc_argv(&CcInvocation {
            args: &args,
            cflags: &["-M".to_string()],
            quiet: true,
            out: Path::new("-"),
            inputs: std::slice::from_ref(c),
            libs: &[],
        })?;
        Ok(match all.runner.tool_outcome(&argv)? {
            Ok(stdout) => read_list(&stdout, c).ok_or_else(|| "unreadable list".to_string()),
            Err(words) => Err(words),
        })
    })?;
    let Ok(lists) = lists else {
        return Ok(None);
    };
    let paths: BTreeSet<PathBuf> = lists.into_iter().flatten().collect();
    let mut read = Vec::with_capacity(paths.len());
    for path in paths {
        match hash::file_hash(&path) {
            Ok(digest) => read.push((path, digest)),
            Err(_) => return Ok(None),
        }
    }
    Ok(Some(read))
}

/// The files one `cc -M` list names; `None` unless every one is an
/// absolute path on one line and the compiled file `c` is among them.
fn read_list(stdout: &[u8], c: &Path) -> Option<Vec<PathBuf>> {
    let text = std::str::from_utf8(stdout).ok()?;
    let paths: Vec<PathBuf> = crate::projectmap::dependency_paths(text)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let fine = paths
        .iter()
        .all(|p| p.is_absolute() && !p.to_string_lossy().contains(['\n', '\r']));
    (fine && paths.iter().any(|p| p == c)).then_some(paths)
}

/// Build the all-C program at `out` and keep it in `dir` (under `root`):
/// what the compiles read is listed and hashed first; the objects are
/// compiled into `<out>.obj/` (made fresh) and linked as always; then the
/// program is copied in beside them, the marker written last, the other
/// fingerprints' folders deleted and the folder moved into place. When the
/// compiles' reads cannot be listed, nothing is kept (`None`).
fn build_and_keep(
    all: &AllC<'_>,
    out: &Path,
    key: &str,
    root: &Path,
    dir: &Path,
) -> Result<Option<Kept>, Error> {
    let read = compiles_read(all)?;
    let staging = build::object_folder(out)?;
    remove_entry(&staging)?;
    let staging = build::object_folder(out)?;
    let objects = match read {
        Some(_) => build(all, out, AfterLink::Keep)?,
        None => {
            build(all, out, AfterLink::Remove)?;
            return Ok(None);
        }
    };
    let read = read.unwrap_or_default();
    let program = Hashed::new(out)?;
    let program_copy = staging.join(PROGRAM);
    std::fs::copy(out, &program_copy).map_err(|e| Error::io(&program_copy, e))?;
    if hash::file_hash(&program_copy)? != program.digest {
        remove_entry(&staging)?;
        return Ok(None);
    }
    let mut marker = format!("{HEADER}\nkey {key}\n");
    for object in &objects {
        let name = object
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::Invariant(format!("{}: no name", object.path.display())))?;
        marker.push_str(&format!("part {} {name}\n", object.digest));
    }
    marker.push_str(&format!("part {} {PROGRAM}\n", program.digest));
    for (path, digest) in &read {
        marker.push_str(&format!("read {digest} {}\n", path.to_string_lossy()));
    }
    harness_core::ledger::write_atomic(&staging.join(MARKER), marker.as_bytes())?;
    // The other fingerprints' folders go when this one is made.
    let name = folder_name(key);
    for entry in std::fs::read_dir(root).map_err(|e| Error::io(root, e))? {
        let entry = entry.map_err(|e| Error::io(root, e))?;
        if entry.file_name().to_str() != Some(name.as_str()) {
            remove_entry(&entry.path())?;
        }
    }
    remove_entry(dir)?;
    if std::fs::rename(&staging, dir).is_err() {
        remove_entry(&staging)?;
        return Ok(None);
    }
    let objects = all
        .c_files
        .iter()
        .zip(objects)
        .map(|(c, object)| {
            let name = object.path.file_name().map(|n| n.to_os_string());
            (
                c.clone(),
                Hashed {
                    path: dir.join(name.unwrap_or_default()),
                    digest: object.digest,
                },
            )
        })
        .collect();
    Ok(Some(Kept {
        objects,
        program: Hashed {
            path: dir.join(PROGRAM),
            digest: program.digest,
        },
    }))
}

/// The folder `dir` when it is complete for `key` and `c_files`: its marker
/// there, for this key, listing every object under the name the build
/// gives it and the program, each with its bytes as built, and every file
/// the compiles read with the bytes it had. `None` otherwise — a folder to
/// build again from nothing.
fn read_kept(dir: &Path, key: &str, c_files: &[PathBuf]) -> Result<Option<Kept>, Error> {
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return Ok(None);
    }
    let marker = dir.join(MARKER);
    if !std::fs::symlink_metadata(&marker).is_ok_and(|m| m.is_file()) {
        return Ok(None);
    }
    let Ok(bytes) = harness_core::ledger::read_regular(&marker, MAX_MARKER_BYTES) else {
        return Ok(None);
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(None);
    };
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) || lines.next() != Some(&format!("key {key}")) {
        return Ok(None);
    }
    let mut expected: Vec<String> = Vec::with_capacity(c_files.len() + 1);
    for (i, c) in c_files.iter().enumerate() {
        expected.push(build::object_name(i, c)?);
    }
    expected.push(PROGRAM.to_string());
    let mut parts: Vec<Hashed> = Vec::with_capacity(expected.len());
    let mut reads = 0usize;
    for line in lines {
        let Some((kind, rest)) = line.split_once(' ') else {
            return Ok(None);
        };
        let Some((digest, name)) = rest.split_once(' ') else {
            return Ok(None);
        };
        let path = match kind {
            "part" if reads == 0 && expected.get(parts.len()).map(String::as_str) == Some(name) => {
                dir.join(name)
            }
            "read" if parts.len() == expected.len() => {
                reads += 1;
                PathBuf::from(name)
            }
            _ => return Ok(None),
        };
        // A part is a file of the folder itself, never a link.
        if kind == "part" && !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            return Ok(None);
        }
        if hash::file_hash(&path).ok().as_deref() != Some(digest) {
            return Ok(None);
        }
        if kind == "part" {
            parts.push(Hashed {
                path,
                digest: digest.to_string(),
            });
        }
    }
    let Some(program) = parts.pop().filter(|_| parts.len() == c_files.len()) else {
        return Ok(None);
    };
    Ok(Some(Kept {
        objects: c_files.iter().cloned().zip(parts).collect(),
        program,
    }))
}

/// Copy the kept program to `out` (whatever is there removed first, a
/// link never followed): `false` when the copy is not the program as built.
fn take_program(kept: &Kept, out: &Path) -> Result<bool, Error> {
    remove_entry(out)?;
    std::fs::copy(&kept.program.path, out).map_err(|e| Error::io(out, e))?;
    Ok(hash::file_hash(out)? == kept.program.digest)
}

#[cfg(test)]
mod tests;
