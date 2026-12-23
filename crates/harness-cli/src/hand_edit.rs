//! `harness override <UNIT> <DIR>` — a hand edit's only way into the ledger
//! (docs/TUI-DESIGN.md §5.2): exactly `src/logic.rs` and `src/ffi.rs` of DIR,
//! judged by the migrate stage's one judge and recorded as a labelled
//! `human` attempt that the benchmark never counts as the pipeline's.

use crate::{lock_ledger, out, promote, report, require_sandbox, TargetArg, EXIT_ORACLE_RED};
use anyhow::{bail, Context, Result};
use harness_core::attempts;
use harness_core::ledger::Ledger;
use harness_core::{Plan, TargetContext, Unit};
use std::path::{Path, PathBuf};

/// Largest file of a hand edit that is read.
const MAX_EDIT_FILE_BYTES: u64 = 1024 * 1024;

/// `harness override`.
pub(crate) fn cmd_override(
    unit_id: String,
    dir: PathBuf,
    note: Option<String>,
    target: TargetArg,
    allow_unsandboxed: bool,
) -> Result<u8> {
    require_sandbox(allow_unsandboxed, "harness override")?;
    let ctx = target.load()?;
    let ledger = Ledger::of(&ctx);
    let _lock = lock_ledger(&ledger, &format!("override {unit_id}"))?;
    let plan_doc = Plan::load(&ledger.plan_path())?;
    plan_doc
        .execution_order()
        .context("plan.toml is structurally invalid; fix it first")?;
    let unit = plan_doc.unit(&unit_id)?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    // As `harness promote`, before anything can be accepted.
    crate::may_be_accepted_first(&ctx, &facts, &plan_doc, unit)?;
    promote::recover_promotion(&ctx, &ledger, unit)?;
    promote::migrate_preconditions(&ctx, &ledger, &facts, unit, "recording a hand edit")?;
    let tables_rs = harness_llm::unit_tables_rs(&ctx, &facts, unit)?;
    // The piece holding `main`: its crate is the program, whose Cargo.toml
    // and src/main.rs are the harness's (no file grant: its Rust uses the
    // standard library's files and streams; the harness's module over C's
    // library only where the person allowed it something of it).
    let program = unit.holds_main();
    let memory = !program && harness_core::grants::memory_grant(&facts, unit);
    let file = !program && harness_core::grants::file_grant(&facts, unit);
    // What its C is in this build, as a model's attempt is told it.
    let in_build = match program {
        true => None,
        false => harness_oracle::in_build(&ctx, unit)?,
    };
    let library = !file && harness_llm::library_module(&facts, &plan_doc, unit, in_build.as_ref());
    // The C compiler's numbers for the types its C uses, as a model's
    // attempt gets them.
    let layout_rs = match program {
        true => None,
        false => harness_oracle::layouts(&ctx, unit)?
            .as_ref()
            .and_then(harness_llm::layouts::module),
    };
    let (logic, ffi, mut entries) = read_hand_edit(
        &ctx,
        unit,
        &dir,
        Grants {
            file,
            library,
            memory,
            layout: layout_rs.is_some(),
        },
        tables_rs.as_deref(),
    )?;
    // An edit without a lib.rs (the cockpit's holds only its two files) is
    // made on the piece's crate in use: it keeps that crate's shape.
    if memory && !entries.has_lib {
        entries.without_cmem = crate_in_use_without(&ledger, unit, "cmem.rs");
    }
    if library && !entries.has_lib {
        entries.without_sys = crate_in_use_without(&ledger, unit, "sys.rs");
    }
    if layout_rs.is_some() && !entries.has_lib {
        entries.without_layout = crate_in_use_without(&ledger, unit, "layout.rs");
    }
    if entries.without_layout {
        out(
            "override: this piece's Rust was made before the harness compared its structs with \
             the C compiler's sizes; the edit is judged as that crate was, without src/layout.rs"
                .to_string(),
        );
    } else if entries.layout_differs {
        out(
            "override: the harness wrote its own src/layout.rs; the copy in the edit is not used"
                .to_string(),
        );
    }
    if entries.without_sys {
        out(
            "override: this piece's Rust was made without the harness's module over C's own \
             library; the edit is judged as that crate was, without src/sys.rs"
                .to_string(),
        );
    } else if entries.sys_differs {
        out(
            "override: the harness wrote its own src/sys.rs; the copy in the edit is not used"
                .to_string(),
        );
    }
    if entries.without_cmem {
        out(
            "override: this piece's Rust was made before the harness's module over C's \
             allocator; the edit is judged as that crate was, without src/cmem.rs"
                .to_string(),
        );
    } else if entries.cmem_differs {
        out(
            "override: the harness wrote its own src/cmem.rs; the copy in the edit is not used"
                .to_string(),
        );
    }
    if program {
        out(
            "override: the harness writes the program's Cargo.toml and src/main.rs itself; the \
             copies in the edit, if any, are not used"
                .to_string(),
        );
    }

    // A no-op edit would file a second attempt with an existing candidate's
    // digest and make the crate's provenance ambiguous (R-5).
    let (unit_source, driver) = attempts::current_binding(&ctx, &facts, unit)?;
    for rec in attempts::load_unit_attempts(&ledger, &unit_id)? {
        if rec.unit_source != unit_source || rec.driver != driver {
            continue;
        }
        // An unfinished HUMAN record is an override killed mid-judge (this
        // command holds the writer lock): `record_human_attempt` reclaims it
        // when it is this edit. An unfinished MODEL attempt still counts —
        // resumed, it would finish with this digest.
        if rec.provider_kind == attempts::HUMAN_KIND && rec.outcome == "in-progress" {
            continue;
        }
        let candidate = attempts::attempt_dir(&ledger, &unit_id, &rec.id).join("candidate");
        let same = |rel: &str, text: &str| {
            std::fs::read_to_string(candidate.join(rel)).is_ok_and(|on_disk| on_disk == text)
        };
        if same("src/logic.rs", &logic) && same("src/ffi.rs", &ffi) {
            let limit = ctx.config.run_limit_secs();
            if harness_llm::judged_again(&ledger, &rec, limit) {
                out(format!(
                    "override: the same edit is recorded as attempt {}, red only for runs that \
                     were cut off, when a run was given less time than now: it is judged again",
                    harness_llm::printable(&rec.id, 64)
                ));
                continue;
            }
            // A model's answer stays one, and is judged again as one.
            let dir = attempts::attempt_dir(&ledger, &unit_id, &rec.id);
            let again = harness_core::rust_varied::lapsed_try(&ledger, &unit_id, &dir, limit);
            bail!(
                "identical to attempt {} ({}); nothing to record{}",
                harness_llm::printable(&rec.id, 64),
                harness_llm::printable(&rec.outcome, 32),
                if again {
                    let retry = crate::hint(&ctx, &format!("migrate {unit_id} --retry"));
                    format!(
                        ". Only runs that were cut off were wrong with it, and a run is given \
                         longer now: `{retry}` judges it again"
                    )
                } else {
                    String::new()
                }
            );
        }
    }

    let oracle = crate::oracle_for(unit, &ledger);
    let edit = harness_llm::HumanEdit {
        logic: &logic,
        ffi: &ffi,
        note: note.as_deref(),
        recorded_without_cmem: entries.without_cmem,
        recorded_without_sys: entries.without_sys,
        layout_rs: layout_rs.as_deref().filter(|_| !entries.without_layout),
        in_build: in_build.as_ref(),
    };
    let outcome =
        harness_llm::record_human_attempt(&*oracle, &ctx, &facts, &plan_doc, unit, &edit)?;
    let record = &outcome.record;
    if let Some(v) = &outcome.verdict {
        report::verdict(
            &unit_id,
            v,
            &outcome.attempt_dir.join("attempt-verdict.json"),
        );
    }
    // A red the judge stored no verdict for (the deny scan): say why.
    for line in outcome.failure_evidence.as_deref().unwrap_or("").lines() {
        out(format!(
            "override: deny scan: {}",
            harness_llm::printable(line.trim_start_matches("- "), 300)
        ));
    }
    let turn = record.turns.last().map_or("", |t| t.result.as_str());
    out(format!(
        "override: {unit_id} human attempt {} -> {} ({turn})",
        record.id,
        record.outcome.to_uppercase()
    ));
    report::event(&report::AttemptEvent {
        k: "attempt",
        unit: &unit_id,
        id: &record.id,
        outcome: &record.outcome,
        provider: &record.provider,
        model: &record.model,
        promoted: false,
        promotion: "not promoted: override never promotes",
    });
    if record.outcome == "green" {
        out(format!(
            "override: recorded, not promoted — `{}` promotes it",
            crate::hint(&ctx, &format!("promote {unit_id} {}", record.id))
        ));
        Ok(0)
    } else {
        Ok(EXIT_ORACLE_RED)
    }
}

/// Read the two files of a hand edit, refusing anything else the harness
/// would otherwise silently drop or trust: DIR inside the target's ledger;
/// any `src/` entry but `logic.rs`, `ffi.rs` and a `lib.rs` equal to the
/// harness-owned one (for a unit with the file grant, the one that declares
/// `mod sys;`; for one whose C calls what that module stands for without
/// opening files, with or without that line; and its `sys.rs` is never
/// taken: the harness writes its own, whatever copy DIR holds; for a unit
/// whose C has tables the harness carries, `tables_rs`, a `tables.rs` other
/// than that text); a
/// `Cargo.toml` that differs from the
/// harness-owned manifest; a symlink, a non-regular file, or a file over
/// 1 MiB. For a unit with the memory grant, `lib.rs` may be the one with or
/// without the `mod cmem;` line, and its `cmem.rs` is never taken either; the
/// same of `layout.rs` and its line for a unit whose C uses structs.
/// The flags: what [`EditEntries`] says of DIR's `src/`.
fn read_hand_edit(
    ctx: &TargetContext,
    unit: &Unit,
    dir: &Path,
    grants: Grants,
    tables_rs: Option<&str>,
) -> Result<(String, String, EditEntries)> {
    let dir = dir
        .canonicalize()
        .with_context(|| format!("reading {}", dir.display()))?;
    let ledger_dir = Ledger::of(ctx).dir();
    if let Ok(ledger_dir) = ledger_dir.canonicalize() {
        if dir.starts_with(&ledger_dir) {
            bail!(
                "{} is inside the target's migration/ ledger; edit a copy elsewhere",
                dir.display()
            );
        }
    }
    let crate_name = unit
        .oracle_param_str("rust_crate")
        .context("unit has no rust_crate oracle param")?;
    let program = unit.holds_main();
    let entries = check_entries(&dir.join("src"), grants, tables_rs, program)?;
    let manifest = dir.join("Cargo.toml");
    // The program crate's manifest names the pieces by where it stands: any
    // copy is taken as the harness's and never used.
    if !program
        && manifest.exists()
        && !harness_llm::is_harness_manifest(&read_edit_file(&manifest)?, crate_name)
    {
        bail!(
            "Cargo.toml differs from the harness-owned manifest: a hand edit is exactly \
             src/logic.rs and src/ffi.rs (no dependencies, no build script)"
        );
    }
    let src = dir.join("src");
    Ok((
        read_edit_file(&src.join("logic.rs"))?,
        read_edit_file(&src.join("ffi.rs"))?,
        entries,
    ))
}

/// The grants of the unit a hand edit is for, which decide what its `src/`
/// may hold besides its two files.
#[derive(Debug, Clone, Copy, Default)]
struct Grants {
    /// The file grant ([`harness_core::grants::file_grant`]): a `sys.rs`.
    file: bool,
    /// Without the file grant, its C calls what the harness's module stands
    /// for ([`harness_core::grants::library_calls`]): a `sys.rs`, and a
    /// `lib.rs` with or without its line.
    library: bool,
    /// The memory grant ([`harness_core::grants::memory_grant`]): a
    /// `cmem.rs`, and a `lib.rs` with or without its line.
    memory: bool,
    /// The C compiler gave sizes for the types its C uses
    /// ([`harness_oracle::layouts`]): a `layout.rs`, and a `lib.rs` with or
    /// without its line.
    layout: bool,
}

/// What a hand edit's `src/` says beyond its two files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct EditEntries {
    /// It holds a `sys.rs` other than the harness's current one (an older
    /// harness-written copy, or one edited by hand); never taken.
    sys_differs: bool,
    /// It holds a `cmem.rs` that is none of the harness's texts (an older
    /// harness-written copy is the harness's module, not an edit); never
    /// taken: the candidate gets the current text either way.
    cmem_differs: bool,
    /// For a unit with the memory grant: its `lib.rs` is the harness's text
    /// WITHOUT the `mod cmem;` line, the one of a crate recorded before the
    /// grant. The edit is then judged as that crate was, without the
    /// module: an accepted piece stays as it is.
    without_cmem: bool,
    /// The same for a unit whose C calls what the harness's `src/sys.rs`
    /// stands for, without the file grant: its `lib.rs` is the harness's
    /// text without the `mod sys;` line.
    without_sys: bool,
    /// It holds a `layout.rs` the harness did not write; never taken.
    layout_differs: bool,
    /// The same for a unit whose C uses structs: its `lib.rs` has no
    /// `mod layout;` line, the one of a crate recorded before the harness
    /// compared structs with the C compiler's numbers.
    without_layout: bool,
    /// It holds a `lib.rs` (one of the harness's texts): that decides the
    /// shape. Without one, the crate in use does
    /// ([`crate_in_use_without`]).
    has_lib: bool,
}

/// Whether the piece's crate in use (`units/<id>/<rust_crate>/`) was made
/// before the harness wrote `module` (`cmem.rs`, `sys.rs`) for such a
/// piece: it is there, with its `src/lib.rs`, and holds no such file. Every
/// candidate the module is for holds it since, so a crate without it is one
/// an accepted piece kept as it was.
fn crate_in_use_without(ledger: &Ledger, unit: &Unit, module: &str) -> bool {
    let Some(name) = unit.oracle_param_str("rust_crate") else {
        return false;
    };
    let src = ledger.unit_dir(&unit.id).join(name).join("src");
    src.join("lib.rs").is_file() && !src.join(module).exists()
}

/// One file of a hand edit: a regular file (symlinks are refused) of at
/// most [`MAX_EDIT_FILE_BYTES`].
fn read_edit_file(path: &Path) -> Result<String> {
    let meta =
        std::fs::symlink_metadata(path).with_context(|| format!("reading {}", path.display()))?;
    if !meta.file_type().is_file() {
        bail!(
            "{} is not a regular file (symlinks are refused)",
            path.display()
        );
    }
    if meta.len() > MAX_EDIT_FILE_BYTES {
        bail!(
            "{} is larger than {MAX_EDIT_FILE_BYTES} bytes",
            path.display()
        );
    }
    std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

/// The entries of a hand edit's `src/`: `logic.rs`, `ffi.rs`, a `lib.rs`
/// equal to the harness-owned one and — for a unit with the file grant — a
/// `sys.rs` of any content, which is never read into the candidate (the
/// harness owns that file and writes its current text itself, so a crate
/// holding an older harness-written copy is never refused for it). For a
/// unit whose C has tables the harness carries (`tables_rs`, the text it
/// writes today): a `tables.rs` equal to that text, and a `lib.rs` with or
/// without the line that declares it (a crate accepted before the harness
/// carried tables has the old one and no `tables.rs`). Anything else is
/// refused. True when that `sys.rs` is there and is not the harness's
/// current text.
#[cfg(test)]
fn check_src_entries(src: &Path, file_grant: bool, tables_rs: Option<&str>) -> Result<bool> {
    let grants = Grants {
        file: file_grant,
        ..Grants::default()
    };
    check_entries(src, grants, tables_rs, false).map(|e| e.sys_differs)
}

/// [`check_src_entries`], and for the piece holding `main` (`program`) its
/// own: the harness's `main.rs` of any content (written fresh before every
/// build, never taken from the edit) instead of a `lib.rs`, which its crate
/// does not have. For a unit with the memory grant: a `cmem.rs` of any
/// content, never read into the candidate (as `sys.rs`), and a `lib.rs`
/// with or without the `mod cmem;` line (a crate recorded before the grant
/// has the one without, and no `cmem.rs`). For a unit whose C calls what
/// `src/sys.rs` stands for, without the file grant: the same of `sys.rs` and
/// its line.
fn check_entries(
    src: &Path,
    grants: Grants,
    tables_rs: Option<&str>,
    program: bool,
) -> Result<EditEntries> {
    let meta =
        std::fs::symlink_metadata(src).with_context(|| format!("reading {}", src.display()))?;
    if !meta.file_type().is_dir() {
        bail!(
            "{} is not a directory (symlinks are refused)",
            src.display()
        );
    }
    let mut entries = EditEntries::default();
    for entry in std::fs::read_dir(src).with_context(|| format!("reading {}", src.display()))? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        match name.as_str() {
            "logic.rs" | "ffi.rs" => {}
            "main.rs" if program => {}
            "lib.rs" if !program => {
                let lib = read_edit_file(&src.join("lib.rs"))?;
                // The shapes a crate of this unit may have, today's first.
                let sys_lines: &[bool] = match (grants.file, grants.library) {
                    (true, _) => &[true],
                    (false, true) => &[true, false],
                    (false, false) => &[false],
                };
                let cmem_lines: &[bool] = if grants.memory {
                    &[true, false]
                } else {
                    &[false]
                };
                let table_lines: &[bool] = if tables_rs.is_some() {
                    &[false, true]
                } else {
                    &[false]
                };
                let (bare, layout) = match lib.strip_suffix(harness_llm::layouts::LAYOUT_LIB_LINE) {
                    Some(bare) if grants.layout => (bare, true),
                    _ => (lib.as_str(), false),
                };
                let owned = sys_lines
                    .iter()
                    .flat_map(|&sys| cmem_lines.iter().map(move |&cmem| (sys, cmem)))
                    .find(|&(sys, cmem)| {
                        table_lines
                            .iter()
                            .any(|&tables| bare == harness_llm::candidate_lib_rs(sys, cmem, tables))
                    });
                match owned {
                    Some((sys, cmem)) => {
                        entries.has_lib = true;
                        entries.without_sys = grants.library && !sys;
                        entries.without_cmem = grants.memory && !cmem;
                        entries.without_layout = grants.layout && !layout;
                    }
                    None => bail!(
                        "src/lib.rs differs from the harness-owned one: a hand edit is exactly \
                         src/logic.rs and src/ffi.rs (the harness owns Cargo.toml and src/lib.rs)"
                    ),
                }
            }
            // The module over C's allocator, as `sys.rs`: the harness's,
            // written anew into the candidate when the edit has its shape.
            // Only a copy that is none of the harness's texts is noted.
            "cmem.rs" if grants.memory && !program => {
                entries.cmem_differs = read_edit_file(&src.join("cmem.rs"))
                    .map_or(true, |text| !harness_llm::is_harness_cmem_rs(&text));
            }
            // The C compiler's numbers, as `cmem.rs`.
            "layout.rs" if grants.layout && !program => {
                entries.layout_differs = read_edit_file(&src.join("layout.rs"))
                    .map_or(true, |text| !harness_llm::layouts::is_harness_module(&text));
            }
            // A crate that holds the module, copied as it is: it is the
            // harness's, written anew into the candidate; only whether this
            // copy is the current text is noted (a symlink or an unreadable
            // file counts as different, and is never followed into the edit).
            "sys.rs" if grants.file || grants.library => {
                entries.sys_differs = read_edit_file(&src.join("sys.rs"))
                    .map_or(true, |text| text != harness_llm::SYS_RS);
            }
            // The harness's own copy of the C's tables: taken as it is
            // written today, never as edited (the candidate gets the
            // harness's text either way; a changed one is refused, so the
            // person is not misled into thinking an edit to it counts).
            "tables.rs" if tables_rs.is_some() => {
                if read_edit_file(&src.join("tables.rs"))?.as_str() != tables_rs.unwrap_or("") {
                    bail!(
                        "src/tables.rs is the harness's own copy of the C's tables and is not \
                         edited: put it back as it was (or remove it; the harness writes it \
                         itself)"
                    );
                }
            }
            other => bail!(
                "src/{} is not accepted: a hand edit is exactly src/logic.rs and src/ffi.rs",
                harness_llm::printable(other, 64)
            ),
        }
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh `src/` of a hand edit with the given files.
    fn edit_src(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "harness-cli-hand-edit-{name}-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        harness_core::test_folders::register(&dir);
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        for (file, text) in files {
            std::fs::write(src.join(file), text).unwrap();
        }
        src
    }

    /// What a crate accepted before `stdout_seek` existed holds: the
    /// harness's module as it was then.
    const OLDER_SYS_RS: &str = include_str!("../../harness-llm/tests/fixtures/sys-first.rs");

    /// The harness owns `src/sys.rs`: a granted crate holding an older
    /// harness-written copy (or any other copy) is never refused for it —
    /// the copy is noted and not taken. The current copy is not noted.
    #[test]
    fn a_sys_rs_of_any_copy_is_not_refused_and_never_taken() {
        let lib = harness_llm::candidate_lib_rs(true, false, false);
        let base = [("logic.rs", "x"), ("ffi.rs", "y"), ("lib.rs", lib.as_str())];
        for (name, sys, differs) in [
            ("current", harness_llm::SYS_RS, false),
            ("older", OLDER_SYS_RS, true),
            ("edited", "pub fn mine() {}\n", true),
        ] {
            let mut files = base.to_vec();
            files.push(("sys.rs", sys));
            let src = edit_src(name, &files);
            assert_eq!(
                check_src_entries(&src, true, None).unwrap(),
                differs,
                "{name}"
            );
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
        // No sys.rs at all: nothing to say.
        let src = edit_src("none", &base);
        assert!(!check_src_entries(&src, true, None).unwrap());
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
    }

    /// A unit with the memory grant: an edit made on a crate recorded
    /// before the grant (its `lib.rs` without the `mod cmem;` line, no
    /// `cmem.rs`) is accepted and keeps that shape; one made on a new crate
    /// (the line, and a `cmem.rs` of any content, never taken) gets the
    /// module, and only a `cmem.rs` that is none of the harness's texts is
    /// noted (the first text is the harness's too); with both grants and
    /// tables, each line in its place. Without the grant, a `cmem.rs` or
    /// the line is refused as before.
    #[test]
    fn a_memory_units_edit_keeps_the_shape_of_its_crate() {
        let memory = Grants {
            memory: true,
            ..Grants::default()
        };
        let old_lib = harness_llm::candidate_lib_rs(false, false, false);
        let new_lib = harness_llm::candidate_lib_rs(false, true, false);
        let two = [("logic.rs", "x"), ("ffi.rs", "y")];
        type Files<'a> = Vec<(&'a str, &'a str)>;
        // The module's first text, which crates made before its second
        // version hold: still the harness's own.
        let first_cmem = include_str!("../../harness-llm/tests/fixtures/cmem-first.rs");
        assert_ne!(first_cmem, harness_llm::CMEM_RS);
        let cases: [(&str, Files, EditEntries); 6] = [
            ("two-files", two.to_vec(), EditEntries::default()),
            (
                "old-crate",
                [two.as_slice(), &[("lib.rs", old_lib.as_str())]].concat(),
                EditEntries {
                    without_cmem: true,
                    has_lib: true,
                    ..EditEntries::default()
                },
            ),
            (
                "new-crate",
                [
                    two.as_slice(),
                    &[
                        ("lib.rs", new_lib.as_str()),
                        ("cmem.rs", harness_llm::CMEM_RS),
                    ],
                ]
                .concat(),
                EditEntries {
                    has_lib: true,
                    ..EditEntries::default()
                },
            ),
            (
                "first-module",
                [
                    two.as_slice(),
                    &[("lib.rs", new_lib.as_str()), ("cmem.rs", first_cmem)],
                ]
                .concat(),
                EditEntries {
                    has_lib: true,
                    ..EditEntries::default()
                },
            ),
            (
                "edited-module",
                [
                    two.as_slice(),
                    &[
                        ("lib.rs", new_lib.as_str()),
                        ("cmem.rs", "pub fn mine() {}\n"),
                    ],
                ]
                .concat(),
                EditEntries {
                    cmem_differs: true,
                    has_lib: true,
                    ..EditEntries::default()
                },
            ),
            (
                "module-only",
                [two.as_slice(), &[("cmem.rs", harness_llm::CMEM_RS)]].concat(),
                EditEntries::default(),
            ),
        ];
        for (name, files, want) in cases {
            let src = edit_src(name, &files);
            assert_eq!(
                check_entries(&src, memory, None, false).unwrap(),
                want,
                "{name}"
            );
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }

        // Both grants and a carried table: every harness text is accepted,
        // the old one says so.
        let tables = table_text();
        let both = Grants {
            file: true,
            memory: true,
            ..Grants::default()
        };
        for (cmem, tables_line) in [(false, false), (false, true), (true, false), (true, true)] {
            let lib = harness_llm::candidate_lib_rs(true, cmem, tables_line);
            let src = edit_src("both", &[("lib.rs", lib.as_str())]);
            assert_eq!(
                check_entries(&src, both, Some(&tables), false)
                    .unwrap()
                    .without_cmem,
                !cmem,
                "{lib}"
            );
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }

        // Without the grant: the line and the module are refused.
        let plain = Grants::default();
        let src = edit_src("plain-lib", &[("lib.rs", new_lib.as_str())]);
        let err = check_entries(&src, plain, None, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("src/lib.rs differs"), "{err}");
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        let src = edit_src("plain-cmem", &[("cmem.rs", harness_llm::CMEM_RS)]);
        let err = check_entries(&src, plain, None, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("src/cmem.rs is not accepted"), "{err}");
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        // The piece holding `main` has no lib.rs and no module.
        let src = edit_src("program-cmem", &[("cmem.rs", harness_llm::CMEM_RS)]);
        assert!(check_entries(&src, memory, None, true).is_err());
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
    }

    /// A unit whose C calls what the harness's `src/sys.rs` stands for,
    /// without opening files: an edit made on a crate recorded before the
    /// module was for it (no `mod sys;` line, no `sys.rs`) keeps that shape;
    /// one made on a new crate gets the module, whose copy is never taken.
    #[test]
    fn a_library_units_edit_keeps_the_shape_of_its_crate() {
        let library = Grants {
            library: true,
            memory: true,
            ..Grants::default()
        };
        for (sys, cmem) in [(false, false), (false, true), (true, false), (true, true)] {
            let lib = harness_llm::candidate_lib_rs(sys, cmem, false);
            let src = edit_src("library", &[("lib.rs", lib.as_str())]);
            assert_eq!(
                check_entries(&src, library, None, false).unwrap(),
                EditEntries {
                    without_sys: !sys,
                    without_cmem: !cmem,
                    has_lib: true,
                    ..EditEntries::default()
                },
                "{lib}"
            );
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
        for (text, differs) in [(harness_llm::SYS_RS, false), (OLDER_SYS_RS, true)] {
            let src = edit_src("library-sys", &[("sys.rs", text)]);
            let entries = check_entries(&src, library, None, false).unwrap();
            assert_eq!(entries.sys_differs, differs);
            // The piece holding `main` has the module only where the person
            // allowed it something of it.
            let entries = check_entries(&src, library, None, true).unwrap();
            assert_eq!(entries.sys_differs, differs);
            assert!(check_entries(&src, Grants::default(), None, true).is_err());
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
    }

    /// A unit whose C uses structs: the same of `layout.rs`, whose copy is
    /// never taken; without the numbers, both it and its line are refused.
    #[test]
    fn a_layout_units_edit_keeps_the_shape_of_its_crate() {
        let layout = Grants {
            layout: true,
            ..Grants::default()
        };
        let plain = harness_llm::candidate_lib_rs(false, false, false);
        let with = format!("{plain}{}", harness_llm::layouts::LAYOUT_LIB_LINE);
        let numbers = harness_llm::layouts::module(&harness_core::layouts::Layouts {
            types: vec![harness_core::layouts::TypeLayout {
                name: "Pair".into(),
                c_words: None,
                aliases: vec![],
                size: 8,
                align: 4,
                fields: None,
            }],
            ..Default::default()
        })
        .unwrap();
        for (files, without_layout, layout_differs) in [
            (vec![("lib.rs", plain.as_str())], true, false),
            (
                vec![("lib.rs", with.as_str()), ("layout.rs", numbers.as_str())],
                false,
                false,
            ),
            (
                vec![("lib.rs", with.as_str()), ("layout.rs", "fn mine() {}\n")],
                false,
                true,
            ),
        ] {
            let src = edit_src("layout", &files);
            assert_eq!(
                check_entries(&src, layout, None, false).unwrap(),
                EditEntries {
                    without_layout,
                    layout_differs,
                    has_lib: true,
                    ..EditEntries::default()
                }
            );
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
        for file in [("lib.rs", with.as_str()), ("layout.rs", numbers.as_str())] {
            let src = edit_src("layout-none", &[file]);
            assert!(check_entries(&src, Grants::default(), None, false).is_err());
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
    }

    /// An edit without a `lib.rs` (the cockpit's) keeps the shape of the
    /// crate in use: one made before the grant has no `cmem.rs`.
    #[test]
    fn an_edit_without_a_lib_rs_keeps_the_crate_in_uses_shape() {
        let root = std::env::temp_dir().join(format!(
            "harness-cli-hand-edit-in-use-{}-{}",
            std::process::id(),
            harness_core::hash::random_hex(4)
        ));
        harness_core::test_folders::register(&root);
        let ledger = Ledger::new(root.clone());
        let plan = Plan::parse(
            Path::new("plan.toml"),
            "schema_version = 1\ntarget = \"t\"\n\n[[unit]]\nid = \"u-x\"\nstatus = \"verified\"\n\
             files = [\"src/x.c\"]\nsymbols = [\"f\"]\n\n[unit.oracle]\n\
             kind = \"c-abi-differential\"\nrust_crate = \"x_rs\"\n",
        )
        .unwrap();
        let unit = plan.unit("u-x").unwrap();
        // No crate in use: the edit is a new crate.
        assert!(!crate_in_use_without(&ledger, unit, "cmem.rs"));
        let src = ledger.unit_dir("u-x").join("x_rs/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("lib.rs"), harness_llm::CANDIDATE_LIB_RS).unwrap();
        assert!(crate_in_use_without(&ledger, unit, "cmem.rs"));
        std::fs::write(src.join("cmem.rs"), harness_llm::CMEM_RS).unwrap();
        assert!(!crate_in_use_without(&ledger, unit, "cmem.rs"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Every other file is still refused: one the edit adds, a `sys.rs` in
    /// a crate without the grant, a changed `lib.rs`.
    #[test]
    fn other_files_of_a_hand_edit_are_still_refused() {
        let granted = harness_llm::candidate_lib_rs(true, false, false);
        let plain = harness_llm::candidate_lib_rs(false, false, false);
        let (granted, plain) = (granted.as_str(), plain.as_str());
        for (name, grant, files, says) in [
            (
                "extra",
                true,
                vec![("logic.rs", "x"), ("lib.rs", granted), ("extra.rs", "z")],
                "src/extra.rs is not accepted",
            ),
            (
                "ungranted-sys",
                false,
                vec![("lib.rs", plain), ("sys.rs", harness_llm::SYS_RS)],
                "src/sys.rs is not accepted",
            ),
            (
                "lib",
                true,
                vec![("lib.rs", plain)],
                "src/lib.rs differs from the harness-owned one",
            ),
        ] {
            let src = edit_src(name, &files);
            let err = check_src_entries(&src, grant, None)
                .unwrap_err()
                .to_string();
            assert!(err.contains(says), "{name}: {err}");
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
    }

    /// The `src/tables.rs` of a unit with one carried table, as the harness
    /// writes it.
    fn table_text() -> String {
        let values: Vec<String> = (0..520).map(|i| i.to_string()).collect();
        let c = format!("static const int tab[] = {{ {} }};\n", values.join(", "));
        let tables = harness_scan::carried_tables(&[("src/t.c", c.as_bytes())]);
        assert_eq!(tables.len(), 1);
        harness_scan::tables_rs(&tables)
    }

    /// A unit whose C has a table the harness carries: the harness's own
    /// `tables.rs` is accepted beside either `lib.rs` (a crate accepted
    /// before tables were carried has the old one and no `tables.rs`); a
    /// changed `tables.rs` is refused in words that say the way out; and a
    /// unit without carried tables refuses a `tables.rs` as any extra file.
    #[test]
    fn a_table_units_edit_takes_the_harness_tables_and_either_lib() {
        let tables = table_text();
        let new_lib = harness_llm::candidate_lib_rs(false, false, true);
        let old_lib = harness_llm::candidate_lib_rs(false, false, false);
        for (name, files) in [
            (
                "tables-new-lib",
                vec![
                    ("logic.rs", "x"),
                    ("ffi.rs", "y"),
                    ("lib.rs", new_lib.as_str()),
                    ("tables.rs", tables.as_str()),
                ],
            ),
            (
                "tables-old-lib",
                vec![
                    ("logic.rs", "x"),
                    ("ffi.rs", "y"),
                    ("lib.rs", old_lib.as_str()),
                ],
            ),
        ] {
            let src = edit_src(name, &files);
            assert!(
                !check_src_entries(&src, false, Some(&tables)).unwrap(),
                "{name}"
            );
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
        let changed = tables.replacen("519,", "520,", 1);
        assert_ne!(changed, tables);
        let src = edit_src(
            "tables-changed",
            &[
                ("lib.rs", new_lib.as_str()),
                ("tables.rs", changed.as_str()),
            ],
        );
        let err = check_src_entries(&src, false, Some(&tables))
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "src/tables.rs is the harness's own copy of the C's tables and is not edited: put it \
             back as it was (or remove it; the harness writes it itself)"
        );
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        // No carried table: the new lib.rs and a tables.rs are refused.
        let src = edit_src("no-tables", &[("tables.rs", tables.as_str())]);
        let err = check_src_entries(&src, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("src/tables.rs is not accepted"), "{err}");
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        let src = edit_src("no-tables-lib", &[("lib.rs", new_lib.as_str())]);
        let err = check_src_entries(&src, false, None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("src/lib.rs differs"), "{err}");
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
    }
}
