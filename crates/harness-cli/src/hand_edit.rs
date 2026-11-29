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
    promote::recover_promotion(&ctx, &ledger, unit)?;
    let facts = crate::load_facts(&ctx, &ledger)?;
    promote::migrate_preconditions(&ctx, &ledger, &facts, unit, "recording a hand edit")?;
    let (logic, ffi, sys_differs) = read_hand_edit(
        &ctx,
        unit,
        &dir,
        harness_core::grants::file_grant(&facts, unit),
    )?;
    if sys_differs {
        out(
            "override: the harness wrote its own src/sys.rs; the copy in the edit is not used"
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
            bail!(
                "identical to attempt {} ({}); nothing to record",
                harness_llm::printable(&rec.id, 64),
                harness_llm::printable(&rec.outcome, 32)
            );
        }
    }

    let oracle = harness_oracle::CAbiDifferential;
    let edit = harness_llm::HumanEdit {
        logic: &logic,
        ffi: &ffi,
        note: note.as_deref(),
    };
    let outcome = harness_llm::record_human_attempt(&oracle, &ctx, &facts, &plan_doc, unit, &edit)?;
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
/// `mod sys;`; and its `sys.rs` is never taken: the harness writes its own,
/// whatever copy DIR holds); a `Cargo.toml` that differs from the
/// harness-owned manifest; a symlink, a non-regular file, or a file over
/// 1 MiB. The flag: DIR held a `sys.rs` other than the harness's current
/// one (an older harness-written copy, or one edited by hand).
fn read_hand_edit(
    ctx: &TargetContext,
    unit: &Unit,
    dir: &Path,
    file_grant: bool,
) -> Result<(String, String, bool)> {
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
    let sys_differs = check_src_entries(&dir.join("src"), file_grant)?;
    let manifest = dir.join("Cargo.toml");
    if manifest.exists()
        && read_edit_file(&manifest)? != harness_llm::candidate_manifest(crate_name)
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
        sys_differs,
    ))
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
/// holding an older harness-written copy is never refused for it). Anything
/// else is refused. True when that `sys.rs` is there and is not the
/// harness's current text.
fn check_src_entries(src: &Path, file_grant: bool) -> Result<bool> {
    let meta =
        std::fs::symlink_metadata(src).with_context(|| format!("reading {}", src.display()))?;
    if !meta.file_type().is_dir() {
        bail!(
            "{} is not a directory (symlinks are refused)",
            src.display()
        );
    }
    let mut sys_differs = false;
    for entry in std::fs::read_dir(src).with_context(|| format!("reading {}", src.display()))? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        match name.as_str() {
            "logic.rs" | "ffi.rs" => {}
            "lib.rs" => {
                if read_edit_file(&src.join("lib.rs"))? != harness_llm::candidate_lib_rs(file_grant)
                {
                    bail!(
                        "src/lib.rs differs from the harness-owned one: a hand edit is exactly \
                         src/logic.rs and src/ffi.rs (the harness owns Cargo.toml and src/lib.rs)"
                    );
                }
            }
            // A crate with the file grant, copied as it is: its module is the
            // harness's, written anew into the candidate; only whether this
            // copy is the current text is noted (a symlink or an unreadable
            // file counts as different, and is never followed into the edit).
            "sys.rs" if file_grant => {
                sys_differs = read_edit_file(&src.join("sys.rs"))
                    .map_or(true, |text| text != harness_llm::SYS_RS);
            }
            other => bail!(
                "src/{} is not accepted: a hand edit is exactly src/logic.rs and src/ffi.rs",
                harness_llm::printable(other, 64)
            ),
        }
    }
    Ok(sys_differs)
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
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        for (file, text) in files {
            std::fs::write(src.join(file), text).unwrap();
        }
        src
    }

    /// What a crate accepted before `stdout_seek` existed holds: the
    /// harness's module as it was then, without that function and the two
    /// C names it calls.
    fn older_sys_rs() -> String {
        let cut = |text: &str, from: &str, to: &str| {
            let start = text.find(from).unwrap();
            let end = start + text[start..].find(to).unwrap();
            format!("{}{}", &text[..start], &text[end..])
        };
        let older = cut(
            &cut(
                harness_llm::SYS_RS,
                "    /// C's `fseeko`",
                "    /// C's `getchar`",
            ),
            "\n/// Move the place",
            "\n/// Read up to",
        );
        assert!(!older.contains("stdout_seek") && !older.contains("fseeko"));
        older
    }

    /// The harness owns `src/sys.rs`: a granted crate holding an older
    /// harness-written copy (or any other copy) is never refused for it —
    /// the copy is noted and not taken. The current copy is not noted.
    #[test]
    fn a_sys_rs_of_any_copy_is_not_refused_and_never_taken() {
        let lib = harness_llm::candidate_lib_rs(true);
        let base = [("logic.rs", "x"), ("ffi.rs", "y"), ("lib.rs", lib)];
        let older = older_sys_rs();
        for (name, sys, differs) in [
            ("current", harness_llm::SYS_RS, false),
            ("older", older.as_str(), true),
            ("edited", "pub fn mine() {}\n", true),
        ] {
            let mut files = base.to_vec();
            files.push(("sys.rs", sys));
            let src = edit_src(name, &files);
            assert_eq!(check_src_entries(&src, true).unwrap(), differs, "{name}");
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
        // No sys.rs at all: nothing to say.
        let src = edit_src("none", &base);
        assert!(!check_src_entries(&src, true).unwrap());
        std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
    }

    /// Every other file is still refused: one the edit adds, a `sys.rs` in
    /// a crate without the grant, a changed `lib.rs`.
    #[test]
    fn other_files_of_a_hand_edit_are_still_refused() {
        let granted = harness_llm::candidate_lib_rs(true);
        let plain = harness_llm::candidate_lib_rs(false);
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
            let err = check_src_entries(&src, grant).unwrap_err().to_string();
            assert!(err.contains(says), "{name}: {err}");
            std::fs::remove_dir_all(src.parent().unwrap()).unwrap();
        }
    }
}
