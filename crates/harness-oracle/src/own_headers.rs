//! The code of a piece that is written in the project's headers, and a bug
//! planted in it.
//!
//! Bugs are planted in a piece's `.c` files. zstd's xxhash.c holds no code:
//! it includes xxhash.h, where all of it is, so there was no place for a bug
//! and the strength of its test program was never measured.
//!
//! **Which headers are the piece's own.** The compiler says which functions
//! a C file compiles out of a header, and in which form
//! ([`harness_scan::header_code`]). A header is the piece's when
//! - the piece compiles one of its functions in the form the rest of the
//!   program calls (neither `static` nor `inline`): the linker takes one
//!   definition of it, so no other piece compiles it too; or
//! - no other C file of the program includes it, by the facts (a header they
//!   do not find this piece including says nothing: it counts as shared).
//!
//! Every other header is shared: its `static inline` helpers are copied
//! into each file that calls them, and a bug there would be in all of them.
//! Of its own header, only the functions the piece's build compiles and its
//! code reaches count: the rest are not in the program.
//!
//! **A header is never changed where it is.** A bug in one is planted in a
//! copy: a folder under the piece's own build folder holds its C file and
//! every project file that one includes, each at its own place, the header
//! changed; the C file is compiled there, its include folders looked up in
//! that folder first. No other piece's build looks there. The folder is
//! tried before any bug is planted: with the files unchanged it must
//! compile, and with a line that stops every compile (`#error`) in the
//! header it must not, or some other copy of the header is the one read.

use crate::exec::Runner;
use crate::{Base, FileArgs};
use harness_core::error::Error;
use harness_core::plan::Unit;
use harness_core::Facts;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A header of the project whose code is the piece's own.
#[derive(Debug, Clone)]
pub(crate) struct OwnHeader {
    /// Its repo-relative path.
    pub rel: String,
    /// Its bytes.
    pub bytes: Vec<u8>,
    /// The lines of the piece's functions in it that this build compiles.
    pub lines: BTreeSet<u32>,
    /// Which of the piece's `.c` files compiles it, by its place among them:
    /// the one that compiles the exported form, else the first.
    pub of: usize,
    /// Every project file (repo-relative) the compiler reads for that `.c`
    /// file, itself and this header among them.
    pub read: Vec<String>,
}

/// What one of the piece's files compiles out of one header.
#[derive(Default)]
struct Found {
    lines: BTreeSet<u32>,
    exported: bool,
    of: usize,
}

/// The headers that are `unit`'s own; `unit_c` are its `.c` files
/// (`(repo-relative, canonical)`), `dir` a folder of the build's own. A file the compiler refuses gives none:
/// the checks before this one say so.
pub(crate) fn own_headers(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    facts: &Facts,
    unit: &Unit,
    unit_c: &[(String, PathBuf)],
) -> Result<Vec<OwnHeader>, Error> {
    let mut found: BTreeMap<String, Found> = BTreeMap::new();
    let mut read: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    // A file as the compiler names it, repo-relative; `None` for one that is
    // not the project's.
    let rel_of = |file: &str| -> Option<String> {
        let path = Path::new(file).canonicalize().ok()?;
        Some(path.strip_prefix(&base.root).ok()?.to_str()?.to_string())
    };
    for (of, (_, c)) in unit_c.iter().enumerate() {
        let Some(text) = crate::validate::preprocessed(base, runner, dir, c, &["-E"])? else {
            continue;
        };
        let text = String::from_utf8_lossy(&text);
        let functions: Vec<_> = harness_scan::header_code::functions(&text, crate::path_str(c)?)
            .into_iter()
            .filter_map(|f| {
                let rel = rel_of(&f.file)?;
                (!unit_c.iter().any(|(own, _)| *own == rel)).then_some((rel, f))
            })
            .collect();
        if functions.is_empty() {
            continue;
        }
        let files: BTreeSet<String> = harness_scan::header_code::files_read(&text)
            .iter()
            .filter_map(|f| rel_of(f))
            .collect();
        read.insert(of, files.into_iter().collect());
        // The lines the build keeps, as for a `.c` file.
        let kept = crate::validate::directive_pass_of(base, runner, dir, c)?;
        for (rel, f) in functions {
            let compiled = kept
                .as_ref()
                .and_then(|out| crate::validate::compiled_lines(out, Path::new(&f.file)));
            let lines = f
                .lines
                .clone()
                .filter(|l| compiled.as_ref().is_none_or(|k| k.contains(l)));
            let here = found.entry(rel).or_insert_with(|| Found {
                of,
                ..Found::default()
            });
            if f.exported && !here.exported {
                // The file that compiles the exported form is the header's.
                *here = Found {
                    exported: true,
                    of,
                    lines: if here.of == of {
                        std::mem::take(&mut here.lines)
                    } else {
                        BTreeSet::new()
                    },
                };
            }
            if here.of == of {
                here.lines.extend(lines);
            }
        }
    }
    let mut own = Vec::new();
    for (rel, f) in found {
        if f.lines.is_empty() || !(f.exported || only_this_piece_includes(facts, unit, &rel)) {
            continue;
        }
        let bytes = harness_core::ledger::read_regular(
            &base.root.join(&rel),
            harness_core::sources::MAX_SOURCE_BYTES,
        )?;
        own.push(OwnHeader {
            rel,
            bytes,
            lines: f.lines,
            of: f.of,
            read: read.get(&f.of).cloned().unwrap_or_default(),
        });
    }
    Ok(own)
}

/// Whether, by the facts, `unit` includes `header`, directly or through
/// another, and no other C file of the program does.
fn only_this_piece_includes(facts: &Facts, unit: &Unit, header: &str) -> bool {
    let includes =
        |files: &[String]| (facts.include_closure(files).iter()).any(|included| included == header);
    includes(&unit.files)
        && !facts
            .files
            .iter()
            .filter(|f| f.path.ends_with(".c") && !unit.files.contains(&f.path))
            .any(|f| includes(std::slice::from_ref(&f.path)))
}

/// A C file and every project file it reads, to lay out in a folder of
/// its own, with the arguments that compile it there.
pub(crate) struct Copies {
    /// The C file's repo-relative path.
    c: String,
    /// `(repo-relative, bytes)` of each file, the C file included.
    files: Vec<(String, Vec<u8>)>,
    /// The project's root, canonical.
    root: PathBuf,
}

impl Copies {
    /// The copies for the C file `c`, which reads `read` (repo-relative).
    pub(crate) fn of(root: &Path, c: &str, read: &[String]) -> Result<Copies, Error> {
        let mut files = Vec::new();
        for rel in read {
            let bytes = harness_core::ledger::read_regular(
                &root.join(rel),
                harness_core::sources::MAX_SOURCE_BYTES,
            )?;
            files.push((rel.clone(), bytes));
        }
        Ok(Copies {
            c: c.to_string(),
            files,
            root: root.to_path_buf(),
        })
    }

    /// Lay the files out in `folder`, `header` holding `text` in place of
    /// its own; the C file's path there.
    pub(crate) fn lay_out(
        &self,
        folder: &Path,
        header: &str,
        text: &[u8],
    ) -> Result<PathBuf, Error> {
        for (rel, bytes) in &self.files {
            let to = folder.join(rel);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
            }
            let bytes = if rel == header { text } else { bytes };
            std::fs::write(&to, bytes).map_err(|e| Error::io(&to, e))?;
        }
        Ok(folder.join(&self.c))
    }

    /// The C file's own arguments `args`, every folder and configuration
    /// path under the project's root looked up in `folder` first and then
    /// where it is.
    pub(crate) fn args(
        &self,
        base: &Base,
        args: &FileArgs,
        folder: &Path,
    ) -> Result<FileArgs, Error> {
        let there = |p: &Path| p.strip_prefix(&self.root).ok().map(|rel| folder.join(rel));
        let mut includes = Vec::new();
        for dir in &args.includes {
            includes.extend(there(dir));
            includes.push(dir.clone());
        }
        let mut flags = Vec::new();
        if !args.flags.is_empty() {
            let copied = base.flags_mapped(&|p| {
                Ok(there(p)
                    .filter(|to| p.is_dir() || to.is_file())
                    .unwrap_or_else(|| p.to_path_buf()))
            })?;
            for (copy, own) in copied.into_iter().zip(&args.flags) {
                // A folder: the copy's, then its own. A file read in before
                // the C (`-include`) is read once.
                let folder = copy != *own && !own.starts_with("-include");
                flags.push(copy);
                if folder {
                    flags.push(own.clone());
                }
            }
        }
        Ok(FileArgs {
            quote_first: None,
            flags,
            includes,
        })
    }
}
