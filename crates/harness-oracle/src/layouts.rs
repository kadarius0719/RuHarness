//! Asking the C compiler for the layouts of the types a piece's C uses:
//! sizes, alignments and field offsets in this build.
//!
//! For each of the piece's C files, in the sandbox every compile runs in:
//! 1. `cc -E` with exactly the arguments the file is compiled with (its
//!    `-D` flags decide what a struct holds), into a file;
//! 2. harness-scan reads that text, chooses the types and appends one
//!    constant per number ([`harness_scan::layouts`]);
//! 3. `cc -S -O0` of the result, and the constants' values are read back
//!    from the assembly. Nothing is linked and nothing is run.
//!
//! A line the compiler refuses is left out and the rest asked again. The
//! level is no part of a layout, so the second compile takes the fast one;
//! the first keeps the judge's own, since a header may ask `__OPTIMIZE__`.

use crate::exec::{ChildEnd, Runner};
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::{Base, CcInvocation, FileArgs};
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::layouts::Layouts;
use harness_core::plan::Unit;
use harness_scan::layouts::{merged, wanted, Probe};
use std::path::{Path, PathBuf};

/// The probe's folder, under `migration/build/<unit>/`.
const LAYOUTS_DIR: &str = "layouts";

/// How often one file's probe is compiled at most. A try names the first
/// lines the compiler refuses (clang stops at 20 errors, gcc names all), so
/// a piece with nothing refused takes one and nearly every other takes two.
const TRIES: usize = 16;

/// The layouts of the types `unit`'s C files use, in this build. `Ok(None)`
/// when the compiler refuses one of the files itself; `Ok` with no types
/// when there is nothing to say. `Err` only when the compiler could not be
/// asked (no `cc`, no sandbox, a time-out).
pub fn layouts(target: &TargetContext, unit: &Unit) -> Result<Option<Layouts>, Error> {
    let (base, runner, dir) = asking(target, unit, LAYOUTS_DIR)?;
    let mut all = Vec::new();
    for (n, rel) in unit.files.iter().filter(|f| f.ends_with(".c")).enumerate() {
        let c = crate::inside(&unit.id, "unit file", &base.root.join(rel), &base.root)?;
        match of_file(&base, &runner, &dir, n, &c)? {
            Some(one) => all.push(one),
            None => return Ok(None),
        }
    }
    Ok(Some(merged(all)))
}

/// What asking the compiler about `unit`'s C takes: the target resolved, the
/// sandboxed runner, and the folder `name` under `migration/build/<unit>/`,
/// made fresh, the only one the compiler may write.
pub(crate) fn asking(
    target: &TargetContext,
    unit: &Unit,
    name: &str,
) -> Result<(Base, Runner, PathBuf), Error> {
    let base = Base::new(target, unit, &["cc"])?;
    let (_, build) = base.build_dirs(&unit.id)?;
    let raw = build.join(name);
    if raw.exists() {
        let canon = crate::inside(&unit.id, "question dir", &raw, &build)?;
        std::fs::remove_dir_all(&canon).map_err(|e| Error::io(&canon, e))?;
    }
    std::fs::create_dir_all(&raw).map_err(|e| Error::io(&raw, e))?;
    let dir = crate::inside(&unit.id, "question dir", &raw, &build)?;
    let profile = match sandbox::sandbox_mode() {
        "sandbox-exec" => Some(sandbox::render_profile(&ProfileSpec {
            host: &HostDirs::from_env()?,
            target_root: &base.root,
            toolchain: true,
            write_dirs: std::slice::from_ref(&dir),
            write_files: &[],
        })?),
        _ => None,
    };
    let runner = Runner::new(&base.root, base.allowlist.clone(), base.timeout, profile)?;
    base.learn_file_names(&runner)?;
    Ok((base, runner, dir))
}

/// [`layouts`] of one C file (`c` canonical), the `n`-th of its piece.
fn of_file(
    base: &Base,
    runner: &Runner,
    dir: &Path,
    n: usize,
    c: &Path,
) -> Result<Option<Layouts>, Error> {
    let args = base.file_args(c)?;
    let as_read = dir.join(format!("{n}.i"));
    let asked = base.to_ask(c, dir)?;
    if let Err(_refused) = compile(runner, &args, &["-E"], &as_read, &asked)? {
        return Ok(None);
    }
    let bytes = std::fs::read(&as_read).map_err(|e| Error::io(&as_read, e))?;
    let bytes = base.read_back(bytes, &asked, c)?;
    let text = String::from_utf8_lossy(&bytes);
    let asked = wanted(&text, crate::path_str(c)?);
    if asked.is_empty() {
        return Ok(Some(Layouts::default()));
    }

    let args = already_preprocessed(&args);
    let mut probe = Probe::new(&text, asked);
    let probe_c = dir.join(format!("{n}-probe.i"));
    let assembly = dir.join(format!("{n}-probe.s"));
    for _ in 0..TRIES {
        crate::write_file(&probe_c, probe.text().as_bytes())?;
        let flags = ["-S", "-O0", "-x", "cpp-output"];
        match compile(runner, &args, &flags, &assembly, &probe_c)? {
            Ok(()) => {
                let bytes = std::fs::read(&assembly).map_err(|e| Error::io(&assembly, e))?;
                return Ok(Some(probe.read(&String::from_utf8_lossy(&bytes))));
            }
            Err(stderr) => {
                if !probe.refuse(&stderr) {
                    return Ok(None);
                }
            }
        }
    }
    Ok(None)
}

/// `args` for a text that is preprocessed: what only the preprocessor reads
/// is left out (`-include` would add its file a second time).
pub(crate) fn already_preprocessed(args: &FileArgs) -> FileArgs {
    FileArgs {
        flags: args
            .flags
            .iter()
            .filter(|f| {
                !["-D", "-U", "-I", "-i"]
                    .iter()
                    .any(|preprocessor| f.starts_with(preprocessor))
            })
            .cloned()
            .collect(),
        ..FileArgs::default()
    }
}

/// Run `cc` with `flags`: `Ok(Err(stderr))`, whole, when it ran and
/// refused; a time-out is an `Err`, since it says nothing of the C.
pub(crate) fn compile(
    runner: &Runner,
    args: &FileArgs,
    flags: &[&str],
    out: &Path,
    input: &Path,
) -> Result<Result<(), String>, Error> {
    let cflags: Vec<String> = flags.iter().map(|f| (*f).to_string()).collect();
    let argv = crate::cc_argv(&CcInvocation {
        args,
        cflags: &cflags,
        quiet: true,
        out,
        inputs: &[PathBuf::from(input)],
        libs: &[],
    })?;
    let ran = runner.tool_run(&argv)?;
    match ran.end {
        ChildEnd::Exited(status) if status.success() => Ok(Ok(())),
        ChildEnd::Exited(_) => Ok(Err(String::from_utf8_lossy(&ran.stderr).into_owned())),
        ChildEnd::TimedOut | ChildEnd::OutputOverflow => Err(Error::Invariant(format!(
            "asking the C compiler about {}: it did not finish within {}s, or printed too much",
            harness_core::text::safe_line(&input.display().to_string()),
            runner.timeout.as_secs()
        ))),
    }
}
