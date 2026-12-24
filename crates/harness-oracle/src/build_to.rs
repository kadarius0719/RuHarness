//! `harness build --to <folder>` (docs/SCHEMAS.md "`harness build --to`"):
//! the all-C program and the program as it stands, built exactly as the
//! real-inputs check builds them ([`crate::inputs_check::build_two`], the
//! same code), and every Rust piece's static library, copied into a folder
//! of the person's: `c/<name>`, `as-it-stands/<name>` and
//! `as-it-stands/lib/`, with a marker ([`harness_core::build_to`]).
//!
//! It compiles and links only: nothing is run. The folder follows the
//! rules `harness export --to` follows ([`crate::out_folder`]): checked
//! before anything is built, and written only once both programs are
//! built, the marker last. Unlike the real-inputs check, it builds even
//! when no piece is in Rust (the two programs are then the same C).

use crate::inputs_check::{build_two, InputsProgress, TwoBuilt};
use crate::out_folder;
use crate::scrub::Scrubber;
use harness_core::build_to::{self as bt, Marker};
use harness_core::config::TargetContext;
use harness_core::error::Error;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The command's scratch folder under the ledger's `build/`: a dotted name,
/// so no unit id can be it (as `.inputs-check` and `.export`).
pub const BUILD_TO_BUILD_DIR: &str = ".build-to";

/// How the folder rules speak of this command.
const WORDS: out_folder::Words = out_folder::Words {
    to: "write them to",
    earlier: "earlier harness build",
    this: "this build",
};

/// What the person asked for.
#[derive(Debug, Clone, Copy)]
pub struct BuildToRequest<'a> {
    /// The folder to write (`--to`), as given.
    pub to: &'a Path,
}

/// What the command came to.
#[derive(Debug)]
pub enum BuildToOutcome {
    /// Nothing was written; the sentence says why and the way out.
    Refused(String),
    /// The folder was written.
    Written(Box<BuiltPrograms>),
}

/// The folder as written.
#[derive(Debug, Clone)]
pub struct BuiltPrograms {
    /// The folder, absolute and resolved.
    pub dir: PathBuf,
    /// The programs' file name.
    pub name: String,
    /// The all-C program.
    pub c: PathBuf,
    /// The program as it stands.
    pub as_it_stands: PathBuf,
    /// The static libraries in `as-it-stands/lib/`, in the order to link
    /// them: `(unit id, file name)`. A piece whose crate did not build as a
    /// library of its own has none, in the program cargo builds too, where
    /// it is Rust.
    pub libraries: Vec<(String, String)>,
    /// The pieces in Rust in the program as it stands, in the plan's order
    /// (the program's start included once it is in Rust).
    pub in_rust: Vec<String>,
    /// How many pieces the plan holds.
    pub pieces: usize,
    /// Accepted pieces whose Rust does not build now: their C was used.
    /// None when cargo built the program: every piece in it is Rust.
    pub fell_back: Vec<String>,
    /// The program as it stands was built by cargo from the start's crate.
    pub start_in_rust: bool,
    /// How many files of an earlier run were removed first.
    pub replaced: usize,
    /// Every file written, relative to the folder, sorted (the marker
    /// aside).
    pub files: Vec<String>,
}

/// Build the two programs of `target` into `request.to`; see the module.
/// Every error, and every word that came from a tool, is scrubbed of this
/// machine's paths.
pub fn build_to(
    target: &TargetContext,
    request: &BuildToRequest<'_>,
    progress: &mut dyn InputsProgress,
) -> Result<BuildToOutcome, Error> {
    let scrubber = Scrubber::from_env(&target.root);
    build_inner(target, request, progress, &scrubber).map_err(|e| scrubber.scrub_error(e))
}

/// The folder's rules for this command, its marker read as this
/// command's ([`Marker::parse`]).
fn destination(to: &Path, root: &Path) -> Result<Result<out_folder::Destination, String>, Error> {
    out_folder::destination(
        to,
        root,
        bt::MARKER_FILE,
        bt::MAX_MARKER_BYTES,
        &|bytes| Marker::parse(bytes).map(|m| m.files),
        &WORDS,
    )
}

/// The body of [`build_to`].
fn build_inner(
    target: &TargetContext,
    request: &BuildToRequest<'_>,
    progress: &mut dyn InputsProgress,
    scrubber: &Scrubber,
) -> Result<BuildToOutcome, Error> {
    let root = target
        .root
        .canonicalize()
        .map_err(|e| Error::io(&target.root, e))?;

    // 1. The folder, before anything is built.
    let dest = match destination(request.to, &root)? {
        Ok(dest) => dest,
        Err(words) => return Ok(BuildToOutcome::Refused(words)),
    };

    // 2. The two programs, exactly as the real-inputs check builds them.
    let two = match build_two(target, BUILD_TO_BUILD_DIR, false, progress)? {
        TwoBuilt::Refused(why) => return Ok(BuildToOutcome::Refused(why)),
        TwoBuilt::Built(two) => two,
    };
    if let Err(words) = &two.mixed {
        return Ok(BuildToOutcome::Refused(format!(
            "the program as it stands does not build, so nothing was written: {}",
            scrubber.apply(words)
        )));
    }
    let libraries: Vec<(String, PathBuf)> = two.libraries();
    let own_names: Vec<(String, String)> = libraries
        .iter()
        .map(|(unit, lib)| {
            let name = lib
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (unit.clone(), name)
        })
        .collect();
    let names = bt::library_names(&own_names);
    let files = bt::files(&two.name, &names);

    // 3. The folder's own files are never overwritten.
    let new: BTreeSet<String> = files.iter().cloned().collect();
    if let Some(words) = out_folder::collision(&dest, &new, request.to, &WORDS) {
        return Ok(BuildToOutcome::Refused(words));
    }

    // 4. Written: an earlier run's files out, the new ones in, the marker
    // last.
    let replaced = out_folder::remove_previous(&dest, bt::MARKER_FILE)?;
    let c = dest.dir.join(bt::C_DIR).join(&two.name);
    let as_it_stands = dest.dir.join(bt::AS_IT_STANDS_DIR).join(&two.name);
    crate::features::place(&two.c_bin, &c)?;
    crate::features::place(&two.m_bin, &as_it_stands)?;
    let lib_dir = dest.dir.join(bt::AS_IT_STANDS_DIR).join(bt::LIB_DIR);
    for ((_, lib), name) in libraries.iter().zip(&names) {
        crate::features::place(lib, &lib_dir.join(name))?;
    }
    let marker = Marker {
        schema: bt::SCHEMA_NAME.to_string(),
        schema_version: bt::SCHEMA_VERSION,
        written_at: harness_core::ledger::now_utc(),
        tool: target.tool.clone(),
        program: two.name.clone(),
        link_order: names.clone(),
        files: files.clone(),
    };
    let marker_path = dest.dir.join(bt::MARKER_FILE);
    std::fs::write(&marker_path, marker.to_bytes()?).map_err(|e| Error::io(&marker_path, e))?;

    let dir = dest.dir.canonicalize().unwrap_or(dest.dir);
    let pieces = harness_core::Plan::load(
        &harness_core::ledger::Ledger::of_under(target, root.clone()).plan_path(),
    )
    .map(|p| p.units.len())
    .unwrap_or(two.pieces.len());
    Ok(BuildToOutcome::Written(Box::new(BuiltPrograms {
        c: dir.join(bt::C_DIR).join(&two.name),
        as_it_stands: dir.join(bt::AS_IT_STANDS_DIR).join(&two.name),
        dir,
        name: two.name.clone(),
        libraries: libraries
            .into_iter()
            .map(|(unit, _)| unit)
            .zip(names)
            .collect(),
        in_rust: two
            .pieces
            .iter()
            .filter(|p| p.in_use == "rust")
            .map(|p| p.unit.clone())
            .collect(),
        pieces,
        fell_back: two
            .pieces
            .iter()
            .filter(|p| p.in_use == "c")
            .map(|p| p.unit.clone())
            .collect(),
        start_in_rust: two.main.is_some(),
        replaced,
        files,
    })))
}
