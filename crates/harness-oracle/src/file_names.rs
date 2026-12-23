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
//! C that includes itself by `#include __FILE__`, which finds a file by a
//! full path only, and a project whose `harness.toml` asks for it
//! ([`harness_core::file_names`]). The last is the way on for C that counts
//! on its full path in a way not foreseen here: a failed compile of such a
//! project names the setting ([`FileArgs::way_on`]).

use crate::exec::{ChildEnd, RunOutput, Runner};
use crate::{path_str, Base, ConfigFlag, FileArgs, Layout};
use harness_core::error::Error;
use harness_core::file_names::FOLDER_LEAD_IN;
use harness_core::sources::{by_macro, include_names, names_a_file_in, names_in};
use harness_core::text::{escape_bytes, line_window};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What `__FILE__` is in this project's builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileNames {
    /// The file's path from the project's root.
    FromRoot {
        /// The project's text uses `__FILE__` or `__BASE_FILE__`, or includes
        /// a file by a macro: the shorter name may be why its C does not
        /// compile.
        may_be_why: bool,
    },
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
            FileNames::FromRoot { .. } => vec![format!("-fmacro-prefix-map={}/=", path_str(root)?)],
            FileNames::Full { .. } => Vec::new(),
        })
    }
}

impl Base {
    /// What a record of a check says of the setting: nothing while it is off.
    pub(crate) fn file_names_entry(&self) -> Option<String> {
        (self.full_paths).then(|| harness_core::file_names::ENTRY.to_string())
    }

    /// Learn what `__FILE__` is in this project's builds: whether the
    /// compiler takes the flag (asked once for a `PATH`), and whether the C
    /// can do with it. To be called as soon as there is a runner; until then
    /// no compile of the project can be made ([`Base::file_args`]).
    pub(crate) fn learn_file_names(&self, runner: &Runner) -> Result<(), Error> {
        let names = if self.root.to_str().is_none_or(|r| r.contains('=')) || !takes_flag(runner)? {
            FileNames::Full { copies: false }
        } else if self.full_paths {
            FileNames::Full { copies: true }
        } else {
            match self.names_itself() {
                NamesItself::Includes => FileNames::Full { copies: true },
                NamesItself::Somehow => FileNames::FromRoot { may_be_why: true },
                NamesItself::Nowhere => FileNames::FromRoot { may_be_why: false },
            }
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
        // The original is compiled the same way, and says what there is to say.
        let mut args = args.harness_written();
        let (from, to) = (path_str(copy)?, path_str(original)?);
        let named = match self.file_names()? {
            FileNames::FromRoot { .. } => {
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

    /// What the C files of the program, and the project files they can reach,
    /// do with `__FILE__` and `__BASE_FILE__`. One includes itself by the name,
    /// or by a macro one of them or the configuration defines with it, through
    /// as many macros as there are. Read from the text, every branch of every
    /// `#if`; an include is looked up in every folder any file of the program
    /// searches.
    fn names_itself(&self) -> NamesItself {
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
        let mut macros: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut somehow = false;
        for flag in &self.flags {
            if let ConfigFlag::Plain(flag) = flag {
                somehow = somehow || names_a_file_in(flag.as_bytes());
                let define = flag.strip_prefix("-D").and_then(|d| d.split_once('='));
                if let Some((name, value)) = define {
                    let name = name.split('(').next().unwrap_or(name).to_string();
                    let names = names_in(value.as_bytes());
                    macros.entry(name).or_default().extend(names);
                }
            }
        }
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
            let read = by_macro(&text);
            somehow = somehow || read.names_a_file || !read.included.is_empty();
            included.extend(read.included);
            for (name, names) in read.defined {
                macros.entry(name).or_default().extend(names);
            }
            for (name, _) in include_names(&text) {
                let own = path.parent().map(Path::to_path_buf);
                waiting.extend(
                    (own.iter().chain(&folders))
                        .map(|dir| dir.join(&name))
                        .filter(|p| p.is_file()),
                );
            }
        }
        // From the included names through what each macro is written with.
        let mut waiting: Vec<String> = included.into_iter().collect();
        while let Some(name) = waiting.pop() {
            if name == "__FILE__" || name == "__BASE_FILE__" {
                return NamesItself::Includes;
            }
            // Each macro once: a second time it is gone.
            waiting.extend(macros.remove(&name).into_iter().flatten());
        }
        match somehow {
            true => NamesItself::Somehow,
            false => NamesItself::Nowhere,
        }
    }
}

/// What a project's C does with its own files' names ([`Base::names_itself`]).
enum NamesItself {
    /// It includes a file by one: only the full path finds it.
    Includes,
    /// It uses one, or includes a file by a macro.
    Somehow,
    /// Neither.
    Nowhere,
}

/// What the check of a test program says when its output holds the project's
/// folder: what was printed, and where. Whoever printed it (the piece's C,
/// the C of a piece linked with it, the test program itself), the output then
/// depends on where the project sits. `None` when it does not hold it.
///
/// `root` has its links resolved, as the builds name it. A path to the folder
/// that is spelled through a link, in a `-D` flag for example, is not found.
pub(crate) fn folder_printed(root: &Path, out: &RunOutput) -> Option<String> {
    let is_name = |b: &u8| b.is_ascii_alphanumeric() || !b.is_ascii() || b"._-".contains(b);
    // `/work` in `/data/work` is another folder; a longer root is itself
    // wherever it stands, also right behind a word (`-I/home/me/tool`).
    let of_its_own = |before: &[u8], root: &[u8], after: &[u8]| {
        let short = root.iter().filter(|b| **b == b'/').count() == 1;
        let more = after.iter().take_while(|b| is_name(b)).count();
        let more = after[..more].iter().any(|b| !b".-".contains(b));
        let within = short && before.last().is_some_and(is_name);
        !(more || within)
    };
    let root = root.to_str()?.trim_end_matches('/').as_bytes();
    for (stream, bytes) in [("stdout", &out.stdout), ("stderr", &out.stderr)] {
        for (n, line) in bytes.split(|&b| b == b'\n').enumerate() {
            let at = (line.windows(root.len().max(1)).enumerate()).find(|(at, w)| {
                let after = at + root.len();
                root.len() > 1 && *w == root && of_its_own(&line[..*at], root, &line[after..])
            });
            if let Some((at, _)) = at {
                let shown = [&line[..at], b"<target>", &line[at + root.len()..]].concat();
                let shown = line_window(&shown, at, escape_bytes);
                return Some(format!(
                    "{FOLDER_LEAD_IN}, on {stream} at line {}: \"{shown}\" (<target> is the \
                     folder)",
                    n + 1
                ));
            }
        }
    }
    None
}

/// Whether the compiler `runner` finds takes the flag, asked once for each
/// `PATH`: a process meets one compiler a `PATH`. Only a compiler that ends by
/// itself with an error, and takes the same line without the flag, says that
/// it does not know it. One stopped from outside is asked once more, and then
/// it is an `Err`; so is one that refuses the line without the flag too, with
/// its words. Neither is remembered: the next build asks again.
fn takes_flag(runner: &Runner) -> Result<bool, Error> {
    static ASKED: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());
    let path = crate::exec::child_path(std::env::var_os("PATH"), &runner.root)
        .map_or_else(String::new, |p| p.to_string_lossy().into_owned());
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(takes) = asked.get(&path) {
        return Ok(*takes);
    }
    let takes = match probe(runner, Some("-fmacro-prefix-map=/ruharness/="))? {
        Probe::Taken => true,
        Probe::Refused(_) => match probe(runner, None)? {
            Probe::Taken => false,
            Probe::Refused(words) => return Err(does_not_work(&words)),
        },
    };
    asked.insert(path, takes);
    Ok(takes)
}

/// What a compiler that ended by itself says to an empty file.
enum Probe {
    Taken,
    /// Its words.
    Refused(String),
}

/// Have the compiler preprocess an empty file, with `flag` or without; once
/// more when it was stopped from outside, since that says nothing of it.
fn probe(runner: &Runner, flag: Option<&str>) -> Result<Probe, Error> {
    let argv: Vec<String> = (["cc"].into_iter().chain(flag))
        .chain(["-E", "-x", "c", "/dev/null"])
        .map(str::to_string)
        .collect();
    let mut ended = String::new();
    for _ in 0..2 {
        let ran = runner.tool_run(&argv)?;
        let said = String::from_utf8_lossy(&ran.stderr);
        ended = match ran.end {
            ChildEnd::Exited(status) if status.success() => return Ok(Probe::Taken),
            ChildEnd::Exited(status) if crate::cut::stopped(status, &said) => {
                format!("it was stopped ({status})")
            }
            ChildEnd::Exited(status) => {
                return Ok(Probe::Refused(format!(
                    "cc failed ({status}):\n{}",
                    crate::exec::stderr_excerpt(&ran.stderr)
                )))
            }
            ChildEnd::TimedOut => return Err(Error::Invariant(runner.tool_timed_out("cc"))),
            ChildEnd::OutputOverflow => "it printed too much".to_string(),
        };
    }
    Err(does_not_work(&ended))
}

fn does_not_work(words: &str) -> Error {
    Error::Invariant(format!(
        "the C compiler does not work here, asked to preprocess an empty file: {words}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projects_folder_is_found_in_an_output() {
        let run = |stdout: &str, stderr: &str| RunOutput {
            stdout: stdout.into(),
            stderr: stderr.into(),
        };
        let said = |stderr: &str| folder_printed(Path::new("/private/p"), &run("one\n", stderr));
        let words = said("a\nat /private/p/src/x.c:9\n").expect("found");
        assert!(harness_core::file_names::says_the_folder(&words), "{words}");
        assert!(
            words.contains("on stderr at line 2: \"at <target>/src/x.c:9\""),
            "{words}"
        );
        assert!(!words.contains("/private/p"), "{words}");
        for its_own in ["-I/private/p/inc", "in /private/p.", "in /private/p: no"] {
            assert!(said(its_own).is_some(), "{its_own}");
        }
        // Another folder, and no folder.
        for other in ["/private/pq/x", "/private/p.old", "/p/x", "src/x.c", ""] {
            assert_eq!(said(other), None, "{other}");
        }
        let short = |stdout: &str| folder_printed(Path::new("/p"), &run(stdout, ""));
        assert!(short("in /p/x\n").is_some());
        assert_eq!(short("a/p/x"), None);
        assert_eq!(folder_printed(Path::new("/"), &run("a / b", "")), None);
    }
}
