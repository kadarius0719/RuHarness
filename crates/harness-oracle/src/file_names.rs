//! What `__FILE__` is in a build of the project's C.
//!
//! The judge hands the compiler each file by its full path, so `__FILE__`
//! would be the folder the project sits in on this computer: C that prints
//! it (an error message, a failed `assert` on Linux) prints what no Rust can
//! print, and something else on the next computer. So every build whose
//! program is run, or whose code is compared, takes the project's root away
//! ([`FileNames::FromRoot`], `-fmacro-prefix-map=<root>/=`): `__FILE__` is the
//! path from the root, as the original of a part of a cut file is named
//! (`#line`).
//!
//! A copy the harness compiles (a trial change's file, a header's folder, the
//! features map's mirror) lies inside the root, under `migration/`, and still
//! reads the project's own headers: it gets a second flag, its own folder
//! named as the original's. Which of two matching flags counts is not the
//! same in every compiler: clang takes the longest prefix, whatever the order
//! (tried both ways with Apple clang 21), gcc the last one given. The copy's
//! folder is the longer of the two and is always given last, so both take it.
//!
//! Where the flag cannot be used every file keeps its full path
//! ([`FileNames::Full`]): a compiler that does not know it (gcc before 8,
//! clang before 10), a root with `=` in its path (the flag's own separator),
//! and C that includes itself by `#include __FILE__`, which finds a file by a
//! full path only.

use crate::exec::{ChildEnd, Runner};
use crate::{path_str, Base, FileArgs, Layout};
use harness_core::error::Error;
use harness_core::sources::{include_names, includes_by_macro};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What `__FILE__` is in this project's builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileNames {
    /// The file's path from the project's root.
    FromRoot,
    /// The full path the compiler is handed. `copies`: the flag can still
    /// name a copy's folder as the original's.
    Full {
        /// See above.
        copies: bool,
    },
}

impl FileNames {
    /// The flags every compile of the project's C gets.
    pub(crate) fn flags(self, root: &Path) -> Result<Vec<String>, Error> {
        Ok(match self {
            FileNames::FromRoot => vec![format!("-fmacro-prefix-map={}/=", path_str(root)?)],
            FileNames::Full { .. } => Vec::new(),
        })
    }
}

impl Base {
    /// Learn what `__FILE__` is in this project's builds: whether the
    /// compiler takes the flag (asked once for a `PATH`), and whether the C
    /// can do with it. To be called as soon as there is a runner; until then
    /// no compile of the project can be made ([`Base::file_args`]).
    pub(crate) fn learn_file_names(&self, runner: &Runner) -> Result<(), Error> {
        let names = if self.root.to_str().is_none_or(|r| r.contains('=')) || !takes_flag(runner)? {
            FileNames::Full { copies: false }
        } else if self.includes_itself() {
            FileNames::Full { copies: true }
        } else {
            FileNames::FromRoot
        };
        // A second call learns the same.
        let _ = self.file_names.set(names);
        Ok(())
    }

    /// What [`Base::learn_file_names`] learnt.
    pub(crate) fn file_names(&self) -> Result<FileNames, Error> {
        match self.file_names.get() {
            Some(names) => Ok(*names),
            // The crate's own tests build a target without a compiler.
            None if cfg!(test) => Ok(FileNames::Full { copies: false }),
            None => Err(Error::Invariant(
                "internal: the project's C was to be compiled before it was known what __FILE__ \
                 is in it"
                    .into(),
            )),
        }
    }

    /// `args` for a compile of a copy in the folder `copy` of what lies in
    /// the project's folder `original` (both canonical): `__FILE__` is what
    /// it is in the original. To be called last: the flag it adds must come
    /// after every other of its kind.
    pub(crate) fn args_of_copy(
        &self,
        args: &FileArgs,
        copy: &Path,
        original: &Path,
    ) -> Result<FileArgs, Error> {
        let mut args = args.clone();
        let (from, to) = (path_str(copy)?, path_str(original)?);
        let named = match self.file_names()? {
            FileNames::FromRoot => {
                let rel = original.strip_prefix(&self.root).unwrap_or(original);
                match path_str(rel)? {
                    "" => Some(format!("{from}/=")),
                    rel => Some(format!("{from}/={rel}/")),
                }
            }
            FileNames::Full { copies: true } => Some(format!("{from}={to}")),
            FileNames::Full { copies: false } => None,
        };
        // The flag's separator is its first `=`.
        if let Some(named) = named.filter(|_| !from.contains('=')) {
            args.names.push(format!("-fmacro-prefix-map={named}"));
        }
        Ok(args)
    }

    /// Whether a C file of the program, or a project file it can reach,
    /// includes a file by `__FILE__`: `#include __FILE__`, or by a macro one
    /// of them defines as it. Read from the text, every branch of every `#if`; an include is looked
    /// up in every folder any file of the program searches.
    fn includes_itself(&self) -> bool {
        let mut folders: BTreeSet<PathBuf> = self.include_flag_folders().into_iter().collect();
        let mut waiting: Vec<PathBuf> = self.forced_includes();
        match &self.layout {
            Layout::Folder {
                source_dir,
                include_dirs,
            } => {
                folders.insert(source_dir.clone());
                folders.extend(include_dirs.iter().cloned());
                let entries = std::fs::read_dir(source_dir).into_iter().flatten();
                waiting.extend(
                    (entries.flatten().map(|e| e.path()))
                        .filter(|p| p.extension().is_some_and(|e| e == "c")),
                );
            }
            Layout::FileList { files } => {
                for file in files {
                    folders.extend(file.includes.iter().cloned());
                    folders.extend(file.part.iter().map(|p| p.folder.clone()));
                    waiting.push(file.path.clone());
                }
            }
        }
        let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
        let mut included: BTreeSet<String> = BTreeSet::new();
        let mut stands_for_it: BTreeSet<String> = BTreeSet::from(["__FILE__".to_string()]);
        while let Some(path) = waiting.pop() {
            let Ok(path) = path.canonicalize() else {
                continue;
            };
            if !path.starts_with(&self.root) || !seen.insert(path.clone()) {
                continue;
            }
            let limit = harness_core::sources::MAX_SOURCE_BYTES;
            let Ok(text) = harness_core::ledger::read_regular(&path, limit) else {
                continue;
            };
            let (by_macro, defined) = includes_by_macro(&text);
            included.extend(by_macro);
            stands_for_it.extend(defined);
            for (name, _) in include_names(&text) {
                let own = path.parent().map(Path::to_path_buf);
                waiting.extend(
                    (own.iter().chain(&folders))
                        .map(|dir| dir.join(&name))
                        .filter(|p| p.is_file()),
                );
            }
        }
        !included.is_disjoint(&stands_for_it)
    }
}

/// Whether the compiler `runner` finds takes the flag, asked once for each
/// `PATH`: a process meets one compiler a `PATH`.
fn takes_flag(runner: &Runner) -> Result<bool, Error> {
    static ASKED: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());
    let path = crate::exec::child_path(std::env::var_os("PATH"), &runner.root)
        .map_or_else(String::new, |p| p.to_string_lossy().into_owned());
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(takes) = asked.get(&path) {
        return Ok(*takes);
    }
    let argv = [
        "cc",
        "-fmacro-prefix-map=/ruharness/=",
        "-E",
        "-x",
        "c",
        "/dev/null",
    ];
    let ran = runner.tool_run(&argv.map(str::to_string))?;
    let takes = match ran.end {
        ChildEnd::Exited(status) => status.success(),
        // It says nothing of the flag, and a build without it is another
        // program: better none.
        ChildEnd::TimedOut => return Err(Error::Invariant(runner.tool_timed_out("cc"))),
        ChildEnd::OutputOverflow => false,
    };
    asked.insert(path, takes);
    Ok(takes)
}
