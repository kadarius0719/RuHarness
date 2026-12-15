//! `harness export` (docs/SCHEMAS.md "`harness export`"): the folder the
//! person is handed once every piece and the program's start are in Rust —
//! the program as a cargo workspace of its own, outside the project
//! ([`harness_core::export`] holds its texts and rules).
//!
//! Refused, before anything is built and with nothing written, while the
//! program's start is not accepted, while a piece is behind (changed since
//! its last green check), when the program's name is not known or not one
//! cargo takes, and when the folder is not one the export may write
//! (inside the project, a link, not empty without an earlier export's
//! marker, or holding a file of its own where the export would write one).
//!
//! The export is first assembled in the ledger's build folder
//! ([`EXPORT_BUILD_DIR`], emptied first), built there by `cargo build
//! --release --offline` under the tool sandbox, and its program compared
//! with the all-C program on the judge's three samples exactly as the
//! whole-program check compares them ([`crate::sample_checks`]). Only when
//! it builds and every sample agrees is it copied to the folder: the
//! assembled files, never cargo's `target/` or `Cargo.lock`. Then, the
//! folder in place, the ledger's record of the export is written
//! ([`harness_core::export::ExportRecord`], `<ledger>/export.json`): where,
//! under which name, from which crates. Nothing else in the project or its
//! ledger changes.

use crate::confine::Confinement;
use crate::exec::Runner;
use crate::features::place;
use crate::sandbox::{self, HostDirs, ProfileSpec};
use crate::scrub::Scrubber;
use crate::{
    cargo_build_argv, extra_link_args, inside, irregular_c_file, load_facts, program_c_files_in,
    sample_checks, sandbox_mode, whole_program_args, Base, WholePrograms,
};
use harness_core::config::TargetContext;
use harness_core::error::Error;
use harness_core::export::{
    self as ex, Marker, MarkerCrate, ReadmeFacts, ReadmeNotes, ReadmePiece, RecordCrate,
};
use harness_core::features::FeatureSnapshot;
use harness_core::inputs_check as ic;
use harness_core::ledger::Ledger;
use harness_core::program::{self as core_program, Piece};
use harness_core::verdict::Check;
use harness_core::{Facts, Plan, Unit};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The export's scratch folder under the ledger's `build/`: a dotted name,
/// so no unit id can be it (as `.inputs-check` and `.features`).
pub const EXPORT_BUILD_DIR: &str = ".export";

/// The assembled export inside the scratch folder.
const TREE_DIR: &str = "tree";

/// The tools the export runs by name: the C compiler for the all-C
/// program, cargo and rustc for the export.
const EXPORT_TOOLS: [&str; 3] = ["cc", "cargo", "rustc"];

/// Finder's folder notes: an otherwise empty folder holding one is empty.
const DS_STORE: &str = ".DS_Store";

/// Most pieces a "behind" refusal names before "and N more".
const MAX_BEHIND_NAMED: usize = 5;

/// What [`export`] reports while it works.
pub trait ExportProgress {
    /// A line in words ("building the exported folder with cargo…").
    fn message(&mut self, text: &str);
}

/// What the person asked for.
#[derive(Debug, Clone, Copy)]
pub struct ExportRequest<'a> {
    /// The folder to write (`--to`), as given.
    pub to: &'a Path,
    /// The program's name (`--name`), when given.
    pub name: Option<&'a str>,
}

/// What the export came to.
#[derive(Debug)]
pub enum ExportOutcome {
    /// Nothing was built or written; the sentence says why and the way out.
    Refused(String),
    /// The assembled folder did not build, or its program did not behave
    /// like the C program: nothing was written to the folder.
    Failed(ExportFailed),
    /// The folder was written.
    Written(Box<Exported>),
}

/// Why the check before the hand-over failed.
#[derive(Debug)]
pub struct ExportFailed {
    /// What failed, in plain words.
    pub words: String,
    /// The sample checks, when the program built.
    pub checks: Vec<Check>,
}

/// The folder written.
#[derive(Debug)]
pub struct Exported {
    /// The folder, absolute and resolved.
    pub dir: PathBuf,
    /// The program's name.
    pub name: String,
    /// How many pieces besides the program's start.
    pub pieces: usize,
    /// Every file written, relative to the folder (the marker aside).
    pub files: Vec<String>,
    /// How many files of an earlier export were removed first.
    pub replaced: usize,
    /// How many crates (the program's start among them) have something
    /// worth knowing, which the README lists
    /// ([`harness_core::worth_knowing`]).
    pub worth_knowing: usize,
    /// The sample checks it passed.
    pub checks: Vec<Check>,
}

/// Export the program of `target` as `request` asks; see the module. Every
/// error, and every word that came from a tool, is scrubbed of this
/// machine's paths.
pub fn export(
    target: &TargetContext,
    request: &ExportRequest<'_>,
    progress: &mut dyn ExportProgress,
) -> Result<ExportOutcome, Error> {
    let scrubber = Scrubber::from_env(&target.root);
    export_inner(target, request, progress, &scrubber).map_err(|e| scrubber.scrub_error(e))
}

/// Early return of a refusal.
macro_rules! refuse {
    ($($arg:tt)*) => {
        return Ok(ExportOutcome::Refused(format!($($arg)*)))
    };
}

/// The body of [`export`].
fn export_inner(
    target: &TargetContext,
    request: &ExportRequest<'_>,
    progress: &mut dyn ExportProgress,
    scrubber: &Scrubber,
) -> Result<ExportOutcome, Error> {
    let root = target
        .root
        .canonicalize()
        .map_err(|e| Error::io(&target.root, e))?;
    let ledger = Ledger::of_under(target, root.clone());
    let plan = Plan::load(&ledger.plan_path())?;
    plan.execution_order()?;
    let hint = |cmd: &str| harness_core::runtime_view::command_line(cmd, target.tool.as_deref());

    // 1. The program's start, accepted, and every piece in Rust.
    let Some(main) = plan.units.iter().find(|u| u.holds_main()) else {
        refuse!(
            "no piece of the plan holds main, so there is no program to hand over (export \
             hands over a program, not a library)"
        );
    };
    if !core_program::is_program_unit(main) {
        refuse!(
            "the program's start is not in Rust yet: {} holds main, and its [unit.oracle] kind \
             is not \"{}\" (give it that kind, move it to Rust, then export again)",
            main.id,
            core_program::PROGRAM_DIFFERENTIAL_KIND
        );
    }
    let still = core_program::still_c(&ledger, &plan, main)?;
    if !still.is_empty() {
        refuse!(
            "{}; the program can be handed over once every piece and its start are in Rust",
            core_program::still_c_refusal(&main.id, &still)
        );
    }
    let Some(main_raw) = harness_core::deps::accepted_crate(&ledger, main) else {
        refuse!(
            "the program's start is not in Rust yet: {} is not accepted — run `{}` once its \
             Rust is in place, then export again",
            main.id,
            hint(&format!("verify {}", main.id))
        );
    };
    let Some(args) = whole_program_args(target)? else {
        refuse!(
            "the program cannot be checked before it is handed over: {}",
            crate::inputs_check::not_configured(target)
        );
    };

    // 2. Nothing behind.
    let facts = load_facts(target)?;
    let behind = behind(target, &facts, &plan)?;
    if !behind.is_empty() {
        let shown: Vec<&str> = behind
            .iter()
            .take(MAX_BEHIND_NAMED)
            .map(String::as_str)
            .collect();
        let more = behind.len().saturating_sub(MAX_BEHIND_NAMED);
        let tail = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        let (them, are, their) = if behind.len() == 1 {
            (shown.join(", "), "is", "its")
        } else {
            (format!("{}{tail}", shown.join(", ")), "are", "their")
        };
        refuse!(
            "re-check first: {them} {are} behind (changed since {their} last green check) — run \
             `{}` for each, then export again",
            hint("verify <piece>")
        );
    }

    // 3. The pieces besides the start, and the licence files: the name may
    // be none of them.
    let pieces = core_program::pieces(&ledger, &plan, main)?;
    let licences = licence_files(&root)?;

    // 4. The program's name.
    let name = match request.name {
        Some(name) => name.to_string(),
        None => match default_name(&facts, main, &root, target) {
            Ok(name) => name,
            Err(words) => return Ok(ExportOutcome::Refused(words)),
        },
    };
    if let Some(problem) = ex::name_problem(&name) {
        refuse!("{problem}: give another with --name");
    }
    if let Some(piece) = pieces
        .iter()
        .find(|p| ex::normalized(&p.crate_name) == ex::normalized(&name))
    {
        refuse!(
            "the program's name {name:?} is also the name of {}'s crate, and cargo cannot hold \
             both: give another with --name",
            piece.unit
        );
    }
    if let Some((file, _)) = licences.iter().find(|(f, _)| f.eq_ignore_ascii_case(&name)) {
        refuse!(
            "the program's name {name:?} is the name of the licence file {file} the export \
             copies: give another with --name"
        );
    }

    // 5. The folder.
    let dest = match destination(request.to, &root)? {
        Ok(dest) => dest,
        Err(words) => return Ok(ExportOutcome::Refused(words)),
    };

    // 6. The export, assembled in the scratch folder.
    let base = Base::resolve(target, EXPORT_BUILD_DIR, &EXPORT_TOOLS)?;
    let (_, build) = base.build_dirs(EXPORT_BUILD_DIR)?;
    empty(&build)?;
    let tree = build.join(TREE_DIR);
    let assembled = match assemble(&Assembly {
        target,
        root: &root,
        ledger: &ledger,
        plan: &plan,
        main,
        main_raw: &main_raw,
        pieces: &pieces,
        name: &name,
        licences: &licences,
    })? {
        Ok(assembled) => assembled,
        Err(words) => return Ok(ExportOutcome::Refused(words)),
    };
    for (rel, bytes) in &assembled.files {
        let path = tree.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        std::fs::write(&path, bytes).map_err(|e| Error::io(&path, e))?;
    }
    let new_files: BTreeSet<String> = assembled.files.iter().map(|(r, _)| r.clone()).collect();
    if let Some(words) = collision(&dest, &new_files, request.to) {
        return Ok(ExportOutcome::Refused(words));
    }

    // 7. Built and checked before it is handed over.
    let host = match sandbox_mode() {
        "sandbox-exec" => Some(HostDirs::from_env()?),
        _ => None,
    };
    let tool_profile = match &host {
        Some(host) => Some(sandbox::render_profile(&ProfileSpec {
            host,
            target_root: &root,
            toolchain: true,
            write_dirs: std::slice::from_ref(&build),
            write_files: &[],
        })?),
        None => None,
    };
    let runner = Runner::new(&root, base.allowlist.clone(), base.timeout, tool_profile)?;
    let target_dir = build.join("target");
    std::fs::create_dir_all(&target_dir).map_err(|e| Error::io(&target_dir, e))?;
    progress.message("building the exported folder with cargo…");
    // Not through the judge's stamp guard (fresh_build): this folder is
    // emptied before every export, so cargo has no older build to trust.
    let built = runner.tool_with_profile(
        &cargo_build_argv(&tree, &target_dir)?,
        runner.tool_profile.as_deref(),
    );
    match built {
        Ok(_) => {}
        Err(Error::Interrupted) => return Err(Error::Interrupted),
        Err(e) => {
            return Ok(ExportOutcome::Failed(ExportFailed {
                words: format!(
                    "the exported folder does not build with cargo, so nothing was written: {}",
                    scrubber.apply(&e.to_string())
                ),
                checks: Vec::new(),
            }))
        }
    }
    let bin = target_dir.join("release").join(&name);
    if !std::fs::symlink_metadata(&bin).is_ok_and(|m| m.file_type().is_file()) {
        return Ok(ExportOutcome::Failed(ExportFailed {
            words: format!(
                "cargo built no program named {name} from the exported folder, so nothing was \
                 written"
            ),
            checks: Vec::new(),
        }));
    }
    progress.message("building the C program…");
    let c_files = program_c_files_in(&base, EXPORT_BUILD_DIR)?;
    if let Some(odd) = irregular_c_file(&c_files) {
        return Err(Error::Invariant(format!(
            "{} is not a regular file, so the C program cannot be built from it",
            odd.strip_prefix(&root).unwrap_or(odd).display()
        )));
    }
    let link_args = extra_link_args(target)?;
    let c = build.join("whole_c");
    crate::perf::build::whole_cc_into(&base, &link_args, &runner, &c, &c_files)
        .map_err(|e| Error::Invariant(format!("the C program does not build: {e}")))?;
    let c_digest = harness_core::hash::file_hash(&c)?;
    let mixed = build.join("whole_mixed");
    place(&bin, &mixed)?;
    let whole = WholePrograms {
        c,
        mixed: Some(mixed.clone()),
        c_digest,
    };
    let confined = Confinement {
        runner: &runner,
        host: host.as_ref(),
        target_root: &root,
    };
    progress.message("comparing it with the C program on the judge's three samples…");
    let mut checks = sample_checks(&build, &confined, &args, &whole, &mixed)?;
    for check in &mut checks {
        scrubber.scrub_check(check);
    }
    if checks.iter().any(|c| !c.passed) {
        return Ok(ExportOutcome::Failed(ExportFailed {
            words: "the exported program does not behave like the C program on the judge's \
                    samples, so nothing was written"
                .to_string(),
            checks,
        }));
    }

    // 8. Handed over: an earlier export's files out, the new ones in, the
    // marker last.
    let replaced = remove_previous(&dest)?;
    std::fs::create_dir_all(&dest.dir).map_err(|e| Error::io(&dest.dir, e))?;
    for (rel, bytes) in &assembled.files {
        let path = dest.dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        std::fs::write(&path, bytes).map_err(|e| Error::io(&path, e))?;
    }
    let files: Vec<String> = new_files.into_iter().collect();
    let marker = Marker {
        schema: ex::SCHEMA_NAME.to_string(),
        schema_version: ex::SCHEMA_VERSION,
        written_at: harness_core::ledger::now_utc(),
        tool: target.tool.clone(),
        program: name.clone(),
        program_crate: assembled.program_crate,
        pieces: assembled.pieces,
        files: files.clone(),
    };
    let marker_path = dest.dir.join(ex::MARKER_FILE);
    std::fs::write(&marker_path, marker.to_bytes()?).map_err(|e| Error::io(&marker_path, e))?;

    // 9. The record in the ledger, once the folder is in place: where it
    // was written, under which name, from which crates.
    let dir = dest.dir.canonicalize().unwrap_or(dest.dir);
    if let Some(to) = dir.to_str() {
        let record = ex::ExportRecord {
            schema: ex::RECORD_SCHEMA_NAME.to_string(),
            schema_version: ex::RECORD_SCHEMA_VERSION,
            to: to.to_string(),
            name: name.clone(),
            written_at: marker.written_at.clone(),
            program: assembled.record_program,
            pieces: assembled.record_pieces,
            files: files.len(),
        };
        harness_core::ledger::write_atomic(&ex::record_path(&ledger), &record.to_bytes()?)?;
    }
    Ok(ExportOutcome::Written(Box::new(Exported {
        dir,
        name,
        pieces: pieces.len(),
        files,
        replaced,
        checks,
        worth_knowing: assembled.worth_knowing,
    })))
}

/// The pieces of the plan that are behind, in the plan's order: each one
/// whose verdict is missing, red or out of date (its C, its Rust, its test
/// program, its configuration or a piece it is checked with changed since —
/// the staleness `state status` reads), whose status contradicts its
/// verdict, or that `harness verify --behind` would re-check
/// ([`harness_core::status::needs_recheck`]).
fn behind(target: &TargetContext, facts: &Facts, plan: &Plan) -> Result<Vec<String>, Error> {
    let ledger = Ledger::of(target);
    let now =
        harness_core::features::FeaturesNow::compute(target, facts, &FeatureSnapshot::load(target));
    let mut out = Vec::new();
    for unit in plan.execution_order()? {
        let report =
            harness_core::status::unit_report(target, &ledger, facts, plan, unit, now.as_ref())?;
        let behind = report.contradiction
            || report.verdict.green != Some(true)
            || !report.verdict.stale.is_empty()
            || harness_core::status::needs_recheck(&ledger, unit, &report);
        if behind {
            out.push(unit.id.clone());
        }
    }
    Ok(out)
}

/// The program's name when `--name` is not given: the stem of the file
/// that holds `main` (the facts' `main` among the unit's files, else its
/// only file), unless that stem is `main` or not a name cargo takes — then
/// the refusal that asks for `--name`.
fn default_name(
    facts: &Facts,
    main: &Unit,
    root: &Path,
    target: &TargetContext,
) -> Result<String, String> {
    let file = ex::main_file(facts, main).unwrap_or_default();
    let path = Path::new(&file);
    let shown = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "the file that holds main".to_string());
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if stem == "main" || stem.is_empty() {
        let example = [
            root.file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default(),
            target.config.target.name.clone(),
        ]
        .into_iter()
        .find(|n| ex::name_problem(n).is_none())
        .unwrap_or_else(|| "myprogram".to_string());
        return Err(format!(
            "the program's name is not known: {} does not say it. Give it with --name, for \
             example --name {example}",
            harness_core::text::safe_line(&shown)
        ));
    }
    match ex::name_problem(&stem) {
        None => Ok(stem),
        Some(problem) => Err(format!(
            "{problem} (taken from {}): give the name with --name",
            harness_core::text::safe_line(&shown)
        )),
    }
}

/// The licence files of the project's root ([`ex::is_licence_name`]):
/// regular files only, at most [`ex::MAX_LICENCE_BYTES`] each, by name.
fn licence_files(root: &Path) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).map_err(|e| Error::io(root, e))? {
        let entry = entry.map_err(|e| Error::io(root, e))?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !ex::is_licence_name(&name) || !ex::is_listable(&name) {
            continue;
        }
        let path = entry.path();
        let regular = std::fs::symlink_metadata(&path)
            .is_ok_and(|m| m.file_type().is_file() && m.len() <= ex::MAX_LICENCE_BYTES);
        if !regular {
            continue;
        }
        let bytes = harness_core::ledger::read_regular(&path, ex::MAX_LICENCE_BYTES)?;
        out.push((name, bytes));
    }
    out.sort();
    Ok(out)
}

/// The folder the export writes.
#[derive(Debug)]
struct Destination {
    /// Absolute and resolved (its existing part canonical).
    dir: PathBuf,
    /// The earlier export's marker, when the folder holds one.
    previous: Option<Marker>,
}

/// Resolve `to` and refuse a folder the export may not write, in plain
/// words (`Ok(Err)`): inside the project (`root`, canonical), a link, not
/// a folder, or not empty without an earlier export's marker (a marker
/// that cannot be read too).
fn destination(to: &Path, root: &Path) -> Result<Result<Destination, String>, Error> {
    let shown = to.display();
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
                "{shown} is a link: export to a real folder (where it points, for example)"
            )));
        }
        if !meta.is_dir() {
            return Ok(Err(format!(
                "{shown} is a file, not a folder: export to a new folder"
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
                    return Ok(Err(format!(
                        "{shown} cannot be made: export to another folder"
                    )));
                };
                tail.push(last);
                if !existing.pop() {
                    return Ok(Err(format!(
                        "{shown} cannot be made: export to another folder"
                    )));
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
            "{shown} is inside the project, where the harness reads every file: export to a \
             folder outside it"
        )));
    }
    if root.starts_with(&dir) {
        return Ok(Err(format!(
            "{shown} holds the project: export to a folder of its own outside it"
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
    if !names.iter().any(|n| n == ex::MARKER_FILE) {
        return Ok(Err(format!(
            "{shown} is not empty and holds no earlier export: export to an empty folder, or to \
             a new one"
        )));
    }
    let marker_path = dir.join(ex::MARKER_FILE);
    let read = harness_core::ledger::read_regular(&marker_path, ex::MAX_MARKER_BYTES)
        .map_err(|e| e.to_string())
        .and_then(|bytes| Marker::parse(&bytes));
    match read {
        Ok(marker) => Ok(Ok(Destination {
            dir,
            previous: Some(marker),
        })),
        Err(why) => Ok(Err(format!(
            "{shown} holds a {} that cannot be read ({why}): export to an empty folder, or to a \
             new one",
            ex::MARKER_FILE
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

/// Every folder above `rel` inside the export (`a`, `a/b` for `a/b/c`).
fn ancestors(rel: &str) -> Vec<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    (1..parts.len()).map(|n| parts[..n].join("/")).collect()
}

/// The refusal when the folder holds something of its own where the
/// export would write (`new`): a file the earlier export did not list, or a
/// link or a file where a folder goes. `None` when the way is clear.
fn collision(dest: &Destination, new: &BTreeSet<String>, to: &Path) -> Option<String> {
    let listed: BTreeSet<&str> = dest
        .previous
        .as_ref()
        .map(|m| m.files.iter().map(String::as_str).collect())
        .unwrap_or_default();
    for rel in new {
        for folder in ancestors(rel) {
            match entry_kind(&dest.dir, &folder) {
                None => break,
                Some(t) if t.is_dir() => {}
                Some(_) if listed.contains(folder.as_str()) => break,
                Some(_) => {
                    return Some(format!(
                        "{} holds {folder}, which is not a folder, where this export writes \
                         {rel}: move it away, or export to another folder",
                        to.display()
                    ))
                }
            }
        }
        if entry_kind(&dest.dir, rel).is_some() && !listed.contains(rel.as_str()) {
            return Some(format!(
                "{} holds {rel}, which this export would write and the earlier export did not: \
                 move it away, or export to another folder",
                to.display()
            ));
        }
    }
    None
}

/// Remove the files the earlier export listed (a file or a link, never
/// through a link: a listed path under a folder that is now a link is left
/// alone), then each folder they leave empty; the count removed.
fn remove_previous(dest: &Destination) -> Result<usize, Error> {
    let Some(marker) = &dest.previous else {
        return Ok(0);
    };
    let mut removed = 0;
    let mut folders: BTreeSet<String> = BTreeSet::new();
    for rel in &marker.files {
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
    let marker_path = dest.dir.join(ex::MARKER_FILE);
    std::fs::remove_file(&marker_path).map_err(|e| Error::io(&marker_path, e))?;
    Ok(removed)
}

/// Empty the scratch folder `dir` (it stays).
fn empty(dir: &Path) -> Result<(), Error> {
    for entry in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
        let entry = entry.map_err(|e| Error::io(dir, e))?;
        let path = entry.path();
        let is_dir = entry.file_type().map_err(|e| Error::io(&path, e))?.is_dir();
        if is_dir {
            std::fs::remove_dir_all(&path).map_err(|e| Error::io(&path, e))?;
        } else {
            std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
        }
    }
    Ok(())
}

/// What the export is assembled from.
struct Assembly<'a> {
    /// The target.
    target: &'a TargetContext,
    /// Canonical project root.
    root: &'a Path,
    /// The ledger under the canonical root.
    ledger: &'a Ledger,
    /// The plan.
    plan: &'a Plan,
    /// The piece holding `main`.
    main: &'a Unit,
    /// Its accepted crate, as the plan places it.
    main_raw: &'a Path,
    /// Every other piece, in the plan's order.
    pieces: &'a [Piece],
    /// The program's name.
    name: &'a str,
    /// The licence files, by name.
    licences: &'a [(String, Vec<u8>)],
}

/// The export's files and what the marker records of its crates.
struct Assembled {
    /// Every file, relative to the folder, with its bytes.
    files: Vec<(String, Vec<u8>)>,
    /// The program crate as the marker records it.
    program_crate: MarkerCrate,
    /// Every piece's crate as the marker records it.
    pieces: Vec<MarkerCrate>,
    /// The program crate as the ledger's record holds it.
    record_program: RecordCrate,
    /// Every piece's crate as the ledger's record holds it, in the plan's
    /// order.
    record_pieces: Vec<RecordCrate>,
    /// How many crates have something worth knowing.
    worth_knowing: usize,
}

/// Read a crate's source file, never through a link.
fn read_source(path: &Path) -> Result<Vec<u8>, Error> {
    harness_core::ledger::read_regular(path, harness_core::sources::MAX_SOURCE_BYTES)
}

/// Assemble the export's files from the accepted crates; a crate the
/// export cannot take is refused in plain words (`Ok(Err)`).
fn assemble(a: &Assembly<'_>) -> Result<Result<Assembled, String>, Error> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    // The program's start.
    let main_unit_dir = a.ledger.unit_dir(&a.main.id);
    let main_unit_dir = main_unit_dir
        .canonicalize()
        .map_err(|e| Error::io(&main_unit_dir, e))?;
    let main_dir = inside(&a.main.id, "rust_crate", a.main_raw, &main_unit_dir)?;
    for rel in [core_program::LOGIC_PATH, core_program::FFI_PATH] {
        if !std::fs::symlink_metadata(main_dir.join(rel)).is_ok_and(|m| m.file_type().is_file()) {
            return Ok(Err(format!(
                "{}'s program crate is not complete: {rel} is missing — verify {} again, then \
                 export",
                a.main.id, a.main.id
            )));
        }
    }
    let tables = std::fs::symlink_metadata(main_dir.join(core_program::TABLES_PATH))
        .is_ok_and(|m| m.file_type().is_file());
    crate::unit_crate::check_program_crate(&a.main.id, &main_dir, tables)?;
    let crates: Vec<String> = a.pieces.iter().map(|p| p.crate_name.clone()).collect();
    let manifest = match ex::program_manifest(a.name, &crates) {
        Ok(text) => text,
        Err(words) => return Ok(Err(words)),
    };
    let program = |rel: &str| format!("{}/{rel}", a.name);
    files.push((program("Cargo.toml"), manifest.into_bytes()));
    files.push((
        program(core_program::ROOT_PATH),
        core_program::root_text(a.pieces, tables)?.into_bytes(),
    ));
    let mut copied = vec![core_program::LOGIC_PATH, core_program::FFI_PATH];
    if tables {
        copied.push(core_program::TABLES_PATH);
    }
    // What is worth knowing of each crate, from the very files the export
    // copies (named from the crate's `src/`).
    let mut worth_knowing: Vec<ReadmeNotes> = Vec::new();
    let mut texts: Vec<(String, String)> = Vec::new();
    for rel in copied {
        let bytes = read_source(&main_dir.join(rel))?;
        texts.push((
            rel.strip_prefix("src/").unwrap_or(rel).to_string(),
            String::from_utf8_lossy(&bytes).into_owned(),
        ));
        files.push((program(rel), bytes));
    }
    let notes = harness_core::worth_knowing::notes(&texts);
    if !notes.is_empty() {
        worth_knowing.push(ReadmeNotes {
            folder: a.name.to_string(),
            notes,
        });
    }
    let program_crate = MarkerCrate {
        unit: a.main.id.clone(),
        crate_name: a
            .main
            .oracle_param_str("rust_crate")
            .unwrap_or_default()
            .to_string(),
        digest: harness_core::hash::unit_crate_file_set_hash(a.root, &main_dir)?,
    };
    let record_program = RecordCrate {
        unit: a.main.id.clone(),
        digest: core_program::crate_digest_of(a.main, &main_dir)?,
    };

    // Every other piece.
    let mut record_pieces = Vec::new();
    let mut marker_pieces = Vec::new();
    let mut readme_pieces = Vec::new();
    for piece in a.pieces {
        let unit_dir = a.ledger.unit_dir(&piece.unit);
        let unit_dir = unit_dir
            .canonicalize()
            .map_err(|e| Error::io(&unit_dir, e))?;
        let dir = inside(&piece.unit, "rust_crate", &piece.crate_dir, &unit_dir)?;
        crate::unit_crate::check_unit_crate(&piece.unit, &dir)?;
        let own = read_source(&dir.join("Cargo.toml"))?;
        let package = match ex::piece_package(&String::from_utf8_lossy(&own)) {
            Ok(package) => package,
            Err(why) => {
                return Ok(Err(format!(
                    "{}'s crate cannot be exported: {why}",
                    piece.unit
                )))
            }
        };
        if package.name != piece.crate_name {
            return Ok(Err(format!(
                "{}'s crate cannot be exported: its Cargo.toml names the package {:?}, the plan \
                 names its crate {:?}",
                piece.unit, package.name, piece.crate_name
            )));
        }
        let folder = format!("{}/{}", ex::PIECES_DIR, piece.crate_name);
        files.push((
            format!("{folder}/Cargo.toml"),
            ex::piece_manifest(&package).into_bytes(),
        ));
        let src = dir.join("src");
        let mut sources: Vec<String> = Vec::new();
        for entry in std::fs::read_dir(&src).map_err(|e| Error::io(&src, e))? {
            let entry = entry.map_err(|e| Error::io(&src, e))?;
            let Some(file) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let regular = entry.file_type().is_ok_and(|t| t.is_file());
            if regular && file.ends_with(".rs") && ex::is_listable(&file) {
                sources.push(file);
            }
        }
        sources.sort();
        let mut texts: Vec<(String, String)> = Vec::new();
        for file in sources {
            let bytes = read_source(&src.join(&file))?;
            texts.push((file.clone(), String::from_utf8_lossy(&bytes).into_owned()));
            files.push((format!("{folder}/src/{file}"), bytes));
        }
        let notes = harness_core::worth_knowing::notes(&texts);
        if !notes.is_empty() {
            worth_knowing.push(ReadmeNotes {
                folder: folder.clone(),
                notes,
            });
        }
        marker_pieces.push(MarkerCrate {
            unit: piece.unit.clone(),
            crate_name: piece.crate_name.clone(),
            digest: harness_core::hash::unit_crate_file_set_hash(a.root, &dir)?,
        });
        let unit = a.plan.unit(&piece.unit)?;
        record_pieces.push(RecordCrate {
            unit: piece.unit.clone(),
            digest: core_program::crate_digest_of(unit, &dir)?,
        });
        readme_pieces.push(ReadmePiece {
            folder,
            files: a
                .plan
                .unit(&piece.unit)
                .map(|u| u.files.clone())
                .unwrap_or_default(),
        });
    }

    // The workspace, the licence files, the README.
    files.push((
        ex::MANIFEST_FILE.to_string(),
        ex::workspace_manifest(a.name).into_bytes(),
    ));
    for (file, bytes) in a.licences {
        files.push((file.clone(), bytes.clone()));
    }
    let scenarios = match FeatureSnapshot::load(a.target) {
        FeatureSnapshot::Valid { features, .. } => features.scenarios.len(),
        _ => 0,
    };
    let report = ic::load(&Ledger::of(a.target));
    let real_inputs = match ic::state(report.as_ref(), &ic::pieces_now(a.target)) {
        ic::State::Fresh => report.as_ref().map(ex::readme_real_inputs),
        _ => None,
    };
    let noted = worth_knowing.len();
    let now = harness_core::ledger::now_utc();
    let readme = ex::readme_text(&ReadmeFacts {
        name: a.name.to_string(),
        project: a
            .root
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default(),
        date: now.get(..10).unwrap_or(&now).to_string(),
        start: ReadmePiece {
            folder: a.name.to_string(),
            files: a.main.files.clone(),
        },
        pieces: readme_pieces,
        scenarios,
        real_inputs,
        worth_knowing,
        licence_files: a.licences.iter().map(|(f, _)| f.clone()).collect(),
    });
    files.push((ex::README_FILE.to_string(), readme.into_bytes()));
    files.sort_by(|x, y| x.0.cmp(&y.0));
    Ok(Ok(Assembled {
        files,
        program_crate,
        pieces: marker_pieces,
        record_program,
        record_pieces,
        worth_knowing: noted,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_above_a_file() {
        assert_eq!(ancestors("a/b/c"), ["a", "a/b"]);
        assert!(ancestors("README.md").is_empty());
    }
}
