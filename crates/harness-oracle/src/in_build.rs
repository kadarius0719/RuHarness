//! Asking the C compiler what a piece's C is in this build: which names it
//! takes from elsewhere, and which functions, helpers and macros take part
//! ([`harness_core::in_build`]).
//!
//! For each of the piece's C files, in the sandbox every compile runs in:
//! 1. `cc -E -dD` with exactly the arguments the judge compiles the file
//!    with. harness-scan reads the functions, the helpers reached and the
//!    macros from that text ([`harness_scan::in_build`]), and what the
//!    macros of the computer's headers stand for that the file's own text
//!    uses;
//! 2. that same text (its `#define` lines taken out) is compiled twice and
//!    each object's undefined symbols are read. Nothing is linked or run.
//!
//! **Why the symbols, and why two objects.** The symbols say what the C
//! takes from elsewhere whatever way the text says it: through a macro, a
//! helper, an address in a table. But at the judge's own level the optimiser
//! has been at work: it makes an `fwrite` or a `puts` of an `fprintf` of a
//! constant text, and takes out a `malloc` whose block nothing reads. So the
//! first object is compiled without it (`-O0 -fno-builtin`): its names are
//! those the C itself uses. The second is the judge's: a name only the first
//! has stands in code the build proves is never reached, and is left out,
//! unless it is one the optimiser may have exchanged (C's output functions,
//! when the judge's object prints at all) or taken out (C's allocator).

use crate::exec::Runner;
use crate::layouts::{already_preprocessed, asking, compile};
use crate::{objsyms, shape, Base, FileArgs};
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::grants::{MEMORY_FNS, STDIO_OUTPUT_FNS};
use harness_core::in_build::{FileName, Helper, InBuild};
use harness_core::plan::Unit;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The folder of the question, under `migration/build/<unit>/`.
const IN_BUILD_DIR: &str = "in-build";

/// What `unit`'s C is in this build. `Ok(None)` when the compiler refuses
/// one of its files, or an object cannot be read. `Err` only when the
/// compiler could not be asked (no `cc`, no sandbox, a time-out).
pub fn in_build(target: &TargetContext, unit: &Unit) -> Result<Option<InBuild>, Error> {
    let (base, runner, dir) = asking(target, unit, IN_BUILD_DIR)?;
    let mut all = Vec::new();
    for (n, rel) in unit.files.iter().filter(|f| f.ends_with(".c")).enumerate() {
        let c = crate::inside(&unit.id, "unit file", &base.root.join(rel), &base.root)?;
        match of_file(&base, &runner, &dir, n, &c)? {
            Some(one) => all.push(one),
            None => return Ok(None),
        }
    }
    Ok(Some(InBuild::merged(all)))
}

/// [`in_build`] of one C file (`c` canonical), the `n`-th of its piece.
fn of_file(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    n: usize,
    c: &Path,
) -> Result<Option<InBuild>, Error> {
    let args = base.file_args(c)?;
    let as_read = dir.join(format!("{n}-read.i"));
    let asked = base.to_ask(c, dir)?;
    if compile(runner, &args, &["-E", "-dD"], &as_read, &asked)?.is_err() {
        return Ok(None);
    }
    let bytes = std::fs::read(&as_read).map_err(|e| Error::io(&as_read, e))?;
    let bytes = base.read_back(bytes, &asked, c)?;
    let text = String::from_utf8_lossy(&bytes);
    let Some(read) = harness_scan::in_build::read(&text, crate::path_str(c)?) else {
        return Ok(None);
    };

    let written = std::fs::read(c).map_err(|e| Error::io(c, e))?;
    let written = harness_core::sources::strip_comments(&written);
    let written = String::from_utf8_lossy(&written);
    let used = read.names_used(&written);

    let plain = dir.join(format!("{n}.i"));
    crate::write_file(
        &plain,
        harness_scan::in_build::without_macros(&text).as_bytes(),
    )?;
    let as_text = already_preprocessed(&args);
    let object = |name: &str, flags: &[&str]| {
        let object = dir.join(format!("{n}-{name}.o"));
        compiled(runner, &as_text, flags, &plain, &object)
    };
    let Some(judged) = object("judged", &["-c", "-x", "cpp-output"])? else {
        return Ok(None);
    };
    let judged = judged.needs;
    // C that only compiles with the optimiser on (an assembler operand that
    // must be a constant) is told by the judge's object alone.
    let flags = ["-c", "-O0", "-fno-builtin", "-x", "cpp-output"];
    let mut helpers = read.helpers.clone();
    let mut asserting = read.asserting.clone();
    let names = match object("plain", &flags)? {
        Some(plain) => {
            // A helper called only where the C's own text says never (an
            // `if (0)`) is in no object. One the compiler must copy into its
            // callers is in none either, and counts.
            helpers.retain(|(_, name)| {
                let head = read.functions.get(name).map_or("", String::as_str);
                plain.defines.contains(name) || head.contains("always_inline")
            });
            asserting.retain(|name| {
                let head = read.functions.get(name).map_or("", String::as_str);
                plain.defines.contains(name) || head.contains("always_inline")
            });
            let prints = STDIO_OUTPUT_FNS.iter().any(|f| judged.contains(*f));
            let mut names = plain.needs;
            names.retain(|name| {
                let name = name.as_str();
                judged.contains(name)
                    || MEMORY_FNS.contains(&name)
                    || (prints && STDIO_OUTPUT_FNS.contains(&name))
            });
            names
        }
        None => judged,
    };

    let rel = |file: &str| -> Option<String> {
        let canon = Path::new(file).canonicalize().ok()?;
        let rel = canon.strip_prefix(&base.root).ok()?;
        Some(rel.to_str()?.to_string())
    };
    let mut outside = read.outside.clone();
    outside.retain(|name, _| used.contains(name));
    let printed = match asked == c {
        true => Some(text.into_owned()),
        // A part's name is the one its `#line` gives.
        false => preprocessed(runner, &args, c, &dir.join(format!("{n}-own.i")))?,
    };
    let mut marked = args.clone();
    (marked.names).push(format!("-D__FILE__={}", harness_scan::in_build::FILE_MARK));
    let marked = preprocessed(runner, &marked, c, &dir.join(format!("{n}-names.i")))?;
    let (root, own) = (crate::path_str(&base.root)?, crate::path_str(c)?);
    let found = printed.as_ref().and_then(|printed| {
        (marked.and_then(|m| harness_scan::in_build::file_names(printed, Some(&m), root, own)))
            .or_else(|| {
                // The mark could not be put in: what is not found is not told
                // to be absent, in the file or in any it includes.
                let mut seen = harness_scan::in_build::file_names(printed, None, root, own)?;
                let told: BTreeSet<_> = seen.keys().filter_map(|f| rel(f)).collect();
                for file in read.files.iter().map(String::as_str).chain([own]) {
                    let new = rel(file).filter(|f| !told.contains(f));
                    if new.is_some_and(|f| code_names_file(base, &read, &f)) {
                        seen.entry(file.to_string()).or_default();
                    }
                }
                Some(seen)
            })
    });
    let mut file_names: BTreeMap<String, FileName> = BTreeMap::new();
    for (file, is) in found.unwrap_or_default() {
        // The C library's `assert` may hold it too: that is no use of the
        // file's own.
        if let Some(file) = rel(&file).filter(|f| names_file(base, &read, f)) {
            let all = file_names.entry(file).or_default();
            all.names.extend(is.names);
            all.full_path |= is.full_path;
        }
    }
    Ok(Some(InBuild {
        names,
        helpers: helpers
            .into_iter()
            .filter_map(|(file, name)| {
                Some(Helper {
                    header: rel(&file)?,
                    name,
                })
            })
            .collect(),
        functions: read.functions,
        declared: read.declared,
        macros: read.macros,
        files: read.files.iter().filter_map(|f| rel(f)).collect(),
        asserting,
        outside,
        file_names,
    }))
}

/// Whether the text of the project's file `rel` uses `__FILE__`, itself or
/// through a macro of the project.
fn names_file(base: &Base, read: &harness_scan::in_build::Read, rel: &str) -> bool {
    uses(base, read, rel, harness_core::sources::strip_comments)
}

/// [`names_file`] of the file's code alone: a macro only defined there, or an
/// include by that name, is no use.
fn code_names_file(base: &Base, read: &harness_scan::in_build::Read, rel: &str) -> bool {
    uses(base, read, rel, harness_core::sources::without_directives)
}

fn uses(
    base: &Base,
    read: &harness_scan::in_build::Read,
    rel: &str,
    of: impl Fn(&[u8]) -> Vec<u8>,
) -> bool {
    std::fs::read(base.root.join(rel)).is_ok_and(|text| {
        read.names_used(&String::from_utf8_lossy(&of(&text)))
            .contains("__FILE__")
    })
}

/// What the compiler prints of the C file `c` with `args`, through the file
/// `to`; `None` when it refuses.
fn preprocessed(
    runner: &Runner,
    args: &FileArgs,
    c: &Path,
    to: &Path,
) -> Result<Option<String>, Error> {
    if compile(runner, args, &["-E", "-dD"], to, c)?.is_err() {
        return Ok(None);
    }
    let bytes = std::fs::read(to).map_err(|e| Error::io(to, e))?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// What one object says of itself, its names as C writes them.
struct Compiled {
    /// The names it takes from elsewhere.
    needs: BTreeSet<String>,
    /// The names it defines, the ones no other file can see included.
    defines: BTreeSet<String>,
}

/// Compile `input` with `flags` into `object` and read it; `None` when the
/// compiler refuses or the object cannot be read.
fn compiled(
    runner: &Runner,
    args: &FileArgs,
    flags: &[&str],
    input: &Path,
    object: &Path,
) -> Result<Option<Compiled>, Error> {
    if compile(runner, args, flags, object, input)?.is_err() {
        return Ok(None);
    }
    let bytes = std::fs::read(object).map_err(|e| Error::io(object, e))?;
    let (Ok(read), Ok(defined)) = (objsyms::external(&bytes), objsyms::defined(&bytes)) else {
        return Ok(None);
    };
    Ok(Some(Compiled {
        needs: read
            .needs
            .iter()
            .filter(|need| objsyms::identifier_shaped(&need.name))
            .map(|need| objsyms::dollar_base(&need.name).unwrap_or(&need.name))
            .map(|name| shape::as_c_writes(name).to_string())
            .collect(),
        defines: defined.into_iter().map(|d| d.name).collect(),
    }))
}
