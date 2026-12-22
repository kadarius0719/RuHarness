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
//!   program calls (neither `static` nor `inline`): the program has that
//!   function from this piece. Another piece can own the same header: one
//!   included several times, the functions' names pasted together from
//!   macros, gives each file functions of its own from the same lines, and
//!   a weak function may be defined in many files, of which the linker
//!   keeps one; or
//! - no other C file of the program includes it, by the facts (a header they
//!   do not find this piece including says nothing: it counts as shared).
//!
//! Every other header is shared and gets no bug: its `static inline` helpers
//! are copied into each file that calls them, and are nobody's code in
//! particular. Of its own header, every function the piece's build compiles
//! and its code reaches counts, a `static inline` helper that other pieces
//! copy too among them: the piece is measured on all it takes from there.
//! The rest are not in the program.
//!
//! **When the harness cut the C file into parts** ([`harness_core::cut`]),
//! every part starts with the file's includes, so a header that was the
//! file's own is now read by all of its parts. It is still that file's: the
//! file it was cut from and its other parts are not "another C file". Each
//! of the header's functions is then one part's, as each helper the parts
//! repeat is: the part that compiles it in the form the program calls, else
//! the first part whose code reaches it. So a bug in it is measured once,
//! and the parts together are measured on what the file was measured on.
//!
//! **A header is never changed where it is.** A bug in one is planted in a
//! copy: a folder under the piece's own build folder holds its C file and
//! every project file that one includes, each at its own place, the header
//! changed; the C file is compiled there, its include folders looked up in
//! that folder first. No other piece's build looks there. The folder is
//! tried before any bug is planted ([`try_copies`]), and before a model is
//! asked for a test program: with the files unchanged it must compile, and
//! with a line that stops every compile (`#error`) in the header it must
//! not, or some other copy of the header is the one read. A header whose
//! copy does not pass is left out, with the reason: its code gets no bug,
//! and the rest of the piece is measured without it.

use crate::exec::Runner;
use crate::{Base, FileArgs};
use harness_core::config::TargetContext;
use harness_core::driver::HeaderLeftOut;
use harness_core::error::Error;
use harness_core::plan::Unit;
use harness_core::Facts;
use harness_scan::header_code::HeaderFunction;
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
    /// Every project file the compiler reads for that `.c` file, itself and
    /// this header among them.
    pub read: Vec<ReadFile>,
}

/// A project file the compiler read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ReadFile {
    /// Its repo-relative path.
    pub rel: String,
    /// Where it was asked for, under the project's root: another path than
    /// `rel` for a file reached through a link, and with the `..` it was
    /// asked with.
    pub asked: PathBuf,
}

/// What one of the piece's files compiles out of one header.
#[derive(Default)]
struct Found {
    lines: BTreeSet<u32>,
    exported: bool,
    of: usize,
}

/// Functions written in headers, each with its header (repo-relative).
type HeaderFunctions = Vec<(String, HeaderFunction)>;

/// The functions the C file `c` (canonical) compiles out of the project's
/// headers, and what the preprocessor printed of the file. `None` when the compiler refuses it.
fn compiled_from_headers(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    c: &Path,
) -> Result<Option<(HeaderFunctions, String)>, Error> {
    let Some(text) = crate::validate::preprocessed(base, runner, dir, c, &["-E"])? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&text).into_owned();
    let functions = harness_scan::header_code::functions(&text, crate::path_str(c)?)
        .into_iter()
        .filter_map(|f| Some((rel_of(base, &f.file)?, f)))
        .collect();
    Ok(Some((functions, text)))
}

/// A file as the compiler names it, repo-relative; `None` for one that is
/// not the project's.
fn rel_of(base: &Base, file: &str) -> Option<String> {
    let path = Path::new(file).canonicalize().ok()?;
    Some(path.strip_prefix(&base.root).ok()?.to_str()?.to_string())
}

/// What the other parts of the file `unit` is a part of compile out of
/// headers; nothing for every other piece.
#[derive(Default)]
struct OtherParts {
    /// The file they were all cut from, and each part, `unit`'s included.
    files: Vec<String>,
    /// Each function another part compiles, with its header, and whether
    /// that part comes before `unit`'s.
    functions: Vec<(String, HeaderFunction, bool)>,
}

impl OtherParts {
    fn of(
        target: &TargetContext,
        base: &Base,
        runner: &Runner,
        dir: &Path,
        unit: &Unit,
    ) -> Result<OtherParts, Error> {
        let Some(own) = harness_core::cut::part_of(target, unit) else {
            return Ok(OtherParts::default());
        };
        let mut others = OtherParts {
            files: vec![own.original.clone()],
            functions: Vec::new(),
        };
        for part in harness_core::cut::parts(target).filter(|p| p.original == own.original) {
            others.files.push(part.part.path.clone());
            if part.number == own.number {
                continue;
            }
            let c = base.root.join(&part.part.path);
            let c = c.canonicalize().map_err(|e| Error::io(&c, e))?;
            if let Some((functions, _)) = compiled_from_headers(base, runner, dir, &c)? {
                let before = part.number < own.number;
                (others.functions).extend(functions.into_iter().map(|(rel, f)| (rel, f, before)));
            }
        }
        Ok(others)
    }

    /// Whether the function `f` of the header `rel`, which `unit` compiles,
    /// is another part's to be measured in.
    fn have(&self, rel: &str, f: &HeaderFunction) -> bool {
        !f.exported
            && (self.functions.iter()).any(|(in_header, other, before)| {
                in_header == rel
                    && other.lines.start() == f.lines.start()
                    && (*before || other.exported)
            })
    }

    /// Whether another part compiles a function of the header `rel` in the
    /// form the rest of the program calls.
    fn export_from(&self, rel: &str) -> bool {
        (self.functions.iter()).any(|(in_header, f, _)| in_header == rel && f.exported)
    }
}

/// The headers that are `unit`'s own; `unit_c` are its `.c` files
/// (`(repo-relative, canonical)`), `dir` a folder of the build's own. A file
/// the compiler refuses gives none: the checks before this one say so.
pub(crate) fn own_headers(
    target: &TargetContext,
    base: &Base,
    runner: &Runner,
    dir: &Path,
    facts: &Facts,
    unit: &Unit,
    unit_c: &[(String, PathBuf)],
) -> Result<Vec<OwnHeader>, Error> {
    let mut found: BTreeMap<String, Found> = BTreeMap::new();
    let mut read: BTreeMap<usize, Vec<ReadFile>> = BTreeMap::new();
    let mut other_parts: Option<OtherParts> = None;
    for (of, (_, c)) in unit_c.iter().enumerate() {
        let Some((mut functions, text)) = compiled_from_headers(base, runner, dir, c)? else {
            continue;
        };
        functions.retain(|(rel, _)| !unit_c.iter().any(|(own, _)| own == rel));
        if functions.is_empty() {
            continue;
        }
        // Read once, and only when there is something to share out.
        if other_parts.is_none() {
            other_parts = Some(OtherParts::of(target, base, runner, dir, unit)?);
        }
        functions.retain(|(rel, f)| !other_parts.as_ref().is_some_and(|o| o.have(rel, f)));
        let files: BTreeSet<ReadFile> = harness_scan::header_code::files_read(&text)
            .iter()
            .filter_map(|f| {
                Some(ReadFile {
                    rel: rel_of(base, f)?,
                    asked: Path::new(f).strip_prefix(&base.root).ok()?.to_path_buf(),
                })
            })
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
    let other_parts = other_parts.unwrap_or_default();
    let mut own = Vec::new();
    for (rel, f) in found {
        let its_own = f.exported
            || other_parts.export_from(&rel)
            || only_this_piece_includes(facts, unit, &other_parts.files, &rel);
        if f.lines.is_empty() || !its_own {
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
/// another, and no other C file of the program does. `parts` are the files
/// that are the same C as a part ([`OtherParts::files`]).
fn only_this_piece_includes(facts: &Facts, unit: &Unit, parts: &[String], header: &str) -> bool {
    let includes =
        |files: &[String]| (facts.include_closure(files).iter()).any(|included| included == header);
    includes(&unit.files)
        && !facts
            .files
            .iter()
            .filter(|f| f.path.ends_with(".c"))
            .filter(|f| !unit.files.contains(&f.path) && !parts.contains(&f.path))
            .any(|f| includes(std::slice::from_ref(&f.path)))
}

/// The headers bugs can be planted in, and those left out.
pub(crate) struct Tried {
    /// Each ready to be changed in a copy.
    pub ready: Vec<InACopy>,
    /// Each whose copy could not be made, or could not be shown to be the
    /// one read.
    pub left_out: Vec<HeaderLeftOut>,
}

/// Try a copy of each of `headers` in a folder of its own under `dir`, for
/// the piece's files `unit_c`. `Err` only when the compiler could not be
/// run at all.
pub(crate) fn try_copies(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    headers: Vec<OwnHeader>,
    unit_c: &[(String, PathBuf)],
) -> Result<Tried, Error> {
    let mut tried = Tried {
        ready: Vec::new(),
        left_out: Vec::new(),
    };
    for (i, header) in headers.into_iter().enumerate() {
        let (c_rel, c) = &unit_c[header.of];
        let file = header.rel.clone();
        match try_copy(
            base,
            runner,
            &dir.join(format!("own-{i}")),
            header,
            c_rel,
            c,
        )? {
            Ok(own) => tried.ready.push(own),
            Err(why) => tried.left_out.push(HeaderLeftOut { file, why }),
        }
    }
    Ok(tried)
}

/// `header`, made ready to be changed in a copy, or why it cannot be.
fn try_copy(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    header: OwnHeader,
    c_rel: &str,
    c: &Path,
) -> Result<Result<InACopy, String>, Error> {
    let copy_of = format!(
        "a copy of {} with the files it includes",
        harness_core::text::safe_line(c_rel)
    );
    let copies = match Copies::of(&base.root, c_rel, &header.read) {
        Ok(copies) => copies,
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Err(_) => return Ok(Err(format!("{copy_of} could not be made"))),
    };
    let mut own = InACopy {
        header,
        copies,
        c: c.to_path_buf(),
        // A compiler that does not know the flag refuses it: then without.
        maps_file: true,
        object: Vec::new(),
    };
    let unchanged = own.header.bytes.clone();
    let mut built = own.compile(base, runner, &dir.join("unchanged"), &unchanged)?;
    if built.is_err() {
        own.maps_file = false;
        built = own.compile(base, runner, &dir.join("unmapped"), &unchanged)?;
    }
    match built {
        Ok((_, object)) => own.object = object,
        Err(why) => return Ok(Err(format!("{copy_of} {why}"))),
    }
    let mut stopped = b"#error planted\n".to_vec();
    stopped.extend_from_slice(&unchanged);
    if own
        .compile(base, runner, &dir.join("stopped"), &stopped)?
        .is_ok()
    {
        return Ok(Err(format!(
            "{copy_of} still reads the header itself, not the one beside it"
        )));
    }
    Ok(Ok(own))
}

/// A header of the piece's own, with what a copy of the C file that
/// compiles it is made of.
pub(crate) struct InACopy {
    /// The header.
    pub header: OwnHeader,
    /// The C file and what it includes.
    copies: Copies,
    /// The C file (canonical), whose own arguments its copy is compiled
    /// with.
    c: PathBuf,
    /// Whether the copy is compiled with its folder named as the project's
    /// in `__FILE__` ([`crate::validate::file_map_flag`]): an older compiler
    /// does not take the flag.
    maps_file: bool,
    /// The object's bytes when nothing is changed.
    pub object: Vec<u8>,
}

impl InACopy {
    /// Compile the C file in `dir` from a copy in which the header holds
    /// `text`: its object and the object's bytes, or why there is none, in
    /// words that follow "a copy of the file".
    pub(crate) fn compile(
        &self,
        base: &Base,
        runner: &Runner,
        dir: &Path,
        text: &[u8],
    ) -> Result<Result<(PathBuf, Vec<u8>), String>, Error> {
        let folder = dir.join("copy");
        let laid_out = std::fs::create_dir_all(&folder)
            .map_err(|e| Error::io(&folder, e))
            .and_then(|()| self.copies.lay_out(&folder, &self.header.rel, text));
        let c = match laid_out {
            Ok(c) => c,
            Err(Error::Interrupted) => return Err(Error::Interrupted),
            Err(_) => return Ok(Err("could not be written".to_string())),
        };
        let args = (self.copies).args(base, &base.file_args(&self.c)?, &folder)?;
        let map: Vec<String> = self
            .maps_file
            .then(|| crate::validate::file_map_flag(&folder, &base.root))
            .flatten()
            .into_iter()
            .collect();
        let object = match crate::validate::compile_object_in(runner, &c, dir, &args, &map)? {
            Ok(object) => object,
            Err(words) => return Ok(Err(does_not_compile(&words))),
        };
        let bytes = std::fs::read(&object).map_err(|e| Error::io(&object, e))?;
        Ok(Ok((object, bytes)))
    }
}

/// `does not compile`, with the compiler's first error where it names one
/// (without the path before it, which is a folder of the harness's).
fn does_not_compile(words: &str) -> String {
    let error = words
        .lines()
        .find_map(|l| l.split_once("error:").map(|(_, said)| said.trim()))
        .filter(|said| !said.is_empty());
    match error {
        Some(said) => {
            let said: String = said.chars().take(ERROR_CHARS).collect();
            format!(
                "does not compile ({})",
                harness_core::text::safe_line(&said)
            )
        }
        None => "does not compile".to_string(),
    }
}

/// How much of the compiler's error is said.
const ERROR_CHARS: usize = 120;

/// A C file and every project file it reads, to lay out in a folder of
/// its own, with the arguments that compile it there.
pub(crate) struct Copies {
    /// The C file's repo-relative path.
    c: String,
    /// Each file with its bytes, the C file included.
    files: Vec<(ReadFile, Vec<u8>)>,
    /// The project's root, canonical.
    root: PathBuf,
}

impl Copies {
    /// The copies for the C file `c`, which reads `read`.
    fn of(root: &Path, c: &str, read: &[ReadFile]) -> Result<Copies, Error> {
        let mut files = Vec::new();
        for file in read {
            let bytes = harness_core::ledger::read_regular(
                &root.join(&file.rel),
                harness_core::sources::MAX_SOURCE_BYTES,
            )?;
            files.push((file.clone(), bytes));
        }
        Ok(Copies {
            c: c.to_string(),
            files,
            root: root.to_path_buf(),
        })
    }

    /// Lay the files out in `folder`, `header` holding `text` in place of
    /// its own; the C file's path there. A file is written at its own place
    /// and where the compiler asked for it, so that one reached through a
    /// link is found again.
    fn lay_out(&self, folder: &Path, header: &str, text: &[u8]) -> Result<PathBuf, Error> {
        for (file, bytes) in &self.files {
            let bytes = if file.rel == header { text } else { bytes };
            let mut places = vec![folder.join(&file.rel)];
            places.extend(asked_in(folder, &file.asked)?);
            for to in places {
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
                }
                std::fs::write(&to, bytes).map_err(|e| Error::io(&to, e))?;
            }
        }
        Ok(folder.join(&self.c))
    }

    /// The C file's own arguments `args`, every folder and configuration
    /// path under the project's root looked up in `folder` first and then
    /// where it is.
    fn args(&self, base: &Base, args: &FileArgs, folder: &Path) -> Result<FileArgs, Error> {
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
        // A part's quoted includes search the folder of the file it was cut
        // from: here, the copy's.
        let quote_first = (args.quote_first.as_deref())
            .map(|dir| there(dir).unwrap_or_else(|| dir.to_path_buf()));
        Ok(FileArgs {
            quote_first,
            flags,
            includes,
        })
    }
}

/// Where `asked`, a path under the project's root as the compiler asked for
/// it, is in `folder`, every folder on the way made: `src/../lib/a.h` needs
/// `src` to be there too. `None` when it leads out of the folder.
fn asked_in(folder: &Path, asked: &Path) -> Result<Option<PathBuf>, Error> {
    use std::path::Component;
    let Some(name) = asked.file_name() else {
        return Ok(None);
    };
    let mut at = folder.to_path_buf();
    let mut depth = 0usize;
    for part in asked.parent().into_iter().flat_map(Path::components) {
        match part {
            Component::CurDir => {}
            Component::Normal(dir) => {
                at.push(dir);
                depth += 1;
                std::fs::create_dir_all(&at).map_err(|e| Error::io(&at, e))?;
            }
            Component::ParentDir if depth > 0 => {
                at.pop();
                depth -= 1;
            }
            _ => return Ok(None),
        }
    }
    Ok(Some(at.join(name)))
}
