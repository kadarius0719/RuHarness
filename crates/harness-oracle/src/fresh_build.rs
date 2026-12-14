//! The judge never trusts cargo's timestamps (docs/SCHEMAS.md "The build
//! stamp"). Cargo rebuilds a crate only when a source file is NEWER than
//! its last build, so a file whose bytes changed but whose date is older
//! (put back with `cp -p`, `rsync -a`, a restore from a backup, an archive)
//! would leave the judge testing a build of other bytes than the ones its
//! verdict records. Every `cargo build` the judge makes goes through
//! [`cargo_build`]: before the build it compares the digest of each crate
//! about to be built with the stamp the harness left in that target folder
//! after its last successful build there, and has cargo clean every crate
//! whose digest differs (`cargo clean --release -p <package>`, cargo's own
//! command under the build's own sandbox profile) — never deleting a file
//! of cargo's by hand, never touching a source file's date.

use crate::exec::Runner;
use crate::path_str;
use harness_core::error::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The stamp's file name, inside the target folder it speaks for.
pub(crate) const STAMP_FILE: &str = ".ruharness-built";

/// The stamp's schema version; any other is read as no stamp.
const STAMP_SCHEMA: u32 = 1;

/// The most bytes a stamp is read from; a larger file is no stamp.
const MAX_STAMP_BYTES: u64 = 1 << 20;

/// The most crates followed through path dependencies from one manifest
/// (a cycle or a runaway manifest stops there, and nothing is stamped).
const MAX_MEMBERS: usize = 4096;

/// The stamp file (`<target-dir>/.ruharness-built`): for every crate built
/// into that target folder by the harness's last successful build of it,
/// the digest of the bytes that build was made from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stamp {
    /// [`STAMP_SCHEMA`].
    schema_version: u32,
    /// Per package name (what `cargo clean -p` takes): what was built.
    crates: BTreeMap<String, Built>,
}

/// One crate as the stamp records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Built {
    /// The crate's folder (canonical).
    folder: String,
    /// [`source_digest`] of the crate when it was built.
    digest: String,
}

/// One crate a build compiles: the crate built, or a crate it reaches
/// through a `path` dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Member {
    /// Its package name.
    package: String,
    /// What the stamp would record for it now.
    built: Built,
}

/// What [`cargo_build`] did besides the build.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Guarded {
    /// The packages cargo was told to clean first (none when every crate's
    /// digest matched the stamp).
    pub cleaned: Vec<String>,
    /// The build's output (what [`Runner::tool_with_profile`] returns).
    pub output: Vec<u8>,
}

/// The digest of what cargo builds of the crate at `crate_dir`: its
/// `Cargo.toml` and every file under `src/` (the closed file list of
/// [`harness_core::hash::crate_content_hash`], the one the verdict's
/// `rust_crate` digest is made of), without `Cargo.lock`, which cargo
/// itself may write during the build, and without `target/`.
fn source_digest(crate_dir: &Path) -> Result<String, Error> {
    harness_core::hash::crate_content_hash_without(crate_dir, &["Cargo.lock"])
}

/// Every crate the build of `crate_dir` compiles, the crate first, then
/// the ones reached through `path` dependencies (`[dependencies]` and
/// `[build-dependencies]`, transitively), each once; `None` when a
/// manifest cannot be read, has no package name, or a path dependency
/// cannot be resolved — cargo's own build then says what is wrong, and no
/// stamp is written.
fn members(crate_dir: &Path) -> Option<Vec<Member>> {
    let mut out: Vec<Member> = Vec::new();
    let mut todo: Vec<PathBuf> = vec![crate_dir.canonicalize().ok()?];
    while let Some(dir) = todo.pop() {
        let folder = dir.to_str()?.to_string();
        if out.iter().any(|m| m.built.folder == folder) {
            continue;
        }
        if out.len() >= MAX_MEMBERS {
            return None;
        }
        let manifest = harness_core::ledger::read_regular(
            &dir.join("Cargo.toml"),
            harness_core::sources::MAX_SOURCE_BYTES,
        )
        .ok()?;
        let table: toml::Table = std::str::from_utf8(&manifest).ok()?.parse().ok()?;
        let package = table
            .get("package")?
            .as_table()?
            .get("name")?
            .as_str()?
            .to_string();
        for key in ["dependencies", "build-dependencies"] {
            let Some(deps) = table.get(key).and_then(toml::Value::as_table) else {
                continue;
            };
            for dep in deps.values() {
                if let Some(path) = dep.as_table().and_then(|d| d.get("path")) {
                    todo.push(dir.join(path.as_str()?).canonicalize().ok()?);
                }
            }
        }
        let digest = source_digest(&dir).ok()?;
        out.push(Member {
            package,
            built: Built { folder, digest },
        });
    }
    Some(out)
}

/// The stamp in `target_dir`, or an empty one when it is missing,
/// unreadable, too large, not the schema or not a regular file.
fn read_stamp(target_dir: &Path) -> Stamp {
    harness_core::ledger::read_regular(&target_dir.join(STAMP_FILE), MAX_STAMP_BYTES)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Stamp>(&bytes).ok())
        .filter(|s| s.schema_version == STAMP_SCHEMA)
        .unwrap_or_default()
}

/// Write `stamp` into `target_dir` atomically, or remove the file when it
/// names no crate.
fn write_stamp(target_dir: &Path, stamp: &Stamp) -> Result<(), Error> {
    let path = target_dir.join(STAMP_FILE);
    if stamp.crates.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&path, e)),
            _ => Ok(()),
        };
    }
    let mut text = serde_json::to_string_pretty(stamp)
        .map_err(|e| Error::Invariant(format!("the build stamp does not serialize: {e}")))?;
    text.push('\n');
    harness_core::ledger::write_atomic(&path, text.as_bytes())
}

/// `cargo clean --release --offline --manifest-path <crate>/Cargo.toml
/// --target-dir <target_dir> -p <package>…`: cargo's own way to make it
/// rebuild those packages whatever the files' dates; with no package, the
/// whole release profile of that target folder.
fn cargo_clean_argv(
    crate_dir: &Path,
    target_dir: &Path,
    packages: &[String],
) -> Result<Vec<String>, Error> {
    let mut argv: Vec<String> = [
        "cargo",
        "clean",
        "--release",
        "--offline",
        "--manifest-path",
        path_str(&crate_dir.join("Cargo.toml"))?,
        "--target-dir",
        path_str(target_dir)?,
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    for package in packages {
        argv.push("-p".to_string());
        argv.push(package.clone());
    }
    Ok(argv)
}

/// Run `build_argv` (a `cargo build` of the crate at `crate_dir` into
/// `target_dir`) under `profile`, never trusting cargo's timestamps: every
/// crate it compiles whose [`source_digest`] differs from the stamp in
/// `target_dir` (or every one, when there is no readable stamp) is cleaned
/// with cargo first, under the same profile (the whole release profile
/// when the crates cannot be named). After a successful build the
/// stamp names every crate with the digest taken before the build; after a
/// failed one it keeps only the crates whose digest already matched (their
/// builds are of those bytes), never the crate built itself.
pub(crate) fn cargo_build(
    runner: &Runner,
    profile: Option<&str>,
    crate_dir: &Path,
    target_dir: &Path,
    build_argv: &[String],
) -> Result<Guarded, Error> {
    let old = read_stamp(target_dir);
    let members = members(crate_dir);
    let fresh = |m: &Member| old.crates.get(&m.package) == Some(&m.built);
    // The crates to clean by name; when the crates cannot be named (a
    // manifest the guard cannot read), the whole release profile.
    let cleaned: Vec<String> = match &members {
        Some(members) => members
            .iter()
            .filter(|m| !fresh(m))
            .map(|m| m.package.clone())
            .collect(),
        None => Vec::new(),
    };
    // No stamp stands while cargo rebuilds what changed: an interrupted run
    // leaves none. With nothing to clean the stamp stays: a second harness
    // run building the same crate at the same moment must not read it as
    // missing and clean the library this one is about to link.
    if members.is_none() || !cleaned.is_empty() {
        write_stamp(target_dir, &Stamp::default())?;
    }
    let clean = match &members {
        Some(_) if cleaned.is_empty() => Ok(Vec::new()),
        _ => runner.tool_with_profile(&cargo_clean_argv(crate_dir, target_dir, &cleaned)?, profile),
    };
    let built = clean.and_then(|_| runner.tool_with_profile(build_argv, profile));
    // The first member is the crate built: a failed build never keeps it.
    let crates = members
        .iter()
        .flatten()
        .enumerate()
        .filter(|(i, m)| built.is_ok() || (*i > 0 && fresh(m)))
        .map(|(_, m)| (m.package.clone(), m.built.clone()))
        .collect();
    write_stamp(
        target_dir,
        &Stamp {
            schema_version: STAMP_SCHEMA,
            crates,
        },
    )?;
    Ok(Guarded {
        cleaned,
        output: built?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{fixture_crate, ToolBench};

    /// A correct staticlib body.
    const LIB_RS: &str = "#[no_mangle]\npub extern \"C\" fn f(x: i32) -> i32 { x + 1 }\n";

    /// Build `dir` the way verify does, through the guard.
    fn build(bench: &ToolBench, dir: &Path) -> Result<Guarded, Error> {
        let target_dir = crate::prepare_target_dir(dir).expect("target dir");
        let argv = crate::cargo_build_argv(dir, &target_dir).expect("argv");
        cargo_build(
            bench.runner(),
            bench.runner().tool_profile.as_deref(),
            dir,
            &target_dir,
            &argv,
        )
    }

    #[test]
    fn the_stamp_after_a_green_build_and_no_clean_for_an_unchanged_crate() {
        let bench = ToolBench::new("stamp-green");
        let dir = fixture_crate(bench.root(), "stamp_ok", true, LIB_RS);
        let first = build(&bench, &dir).expect("builds");
        assert_eq!(first.cleaned, ["stamp_ok"], "no stamp yet: cleaned once");
        let stamp = read_stamp(&dir.join("target"));
        assert_eq!(stamp.schema_version, STAMP_SCHEMA);
        let built = stamp.crates.get("stamp_ok").expect("stamped");
        assert_eq!(built.digest, source_digest(&dir).expect("digest"));
        assert_eq!(built.folder, dir.to_str().expect("utf-8"));

        let lib = dir.join("target/release/libstamp_ok.a");
        let before = std::fs::metadata(&lib)
            .and_then(|m| m.modified())
            .expect("lib");
        let second = build(&bench, &dir).expect("builds again");
        assert!(second.cleaned.is_empty(), "{:?}", second.cleaned);
        let after = std::fs::metadata(&lib)
            .and_then(|m| m.modified())
            .expect("lib");
        assert_eq!(before, after, "an unchanged crate is not rebuilt");
        assert_eq!(read_stamp(&dir.join("target")), stamp);
    }

    #[test]
    fn a_corrupted_stamp_is_no_stamp() {
        let bench = ToolBench::new("stamp-corrupt");
        let dir = fixture_crate(bench.root(), "stamp_bad", true, LIB_RS);
        build(&bench, &dir).expect("builds");
        let path = dir.join("target").join(STAMP_FILE);
        for corrupt in [
            "not json".to_string(),
            "{\"schema_version\": 2, \"crates\": {}}".to_string(),
            std::fs::read_to_string(&path)
                .expect("stamp")
                .replace("blake3:", "blake3:0"),
        ] {
            std::fs::write(&path, corrupt).expect("corrupt the stamp");
            let again = build(&bench, &dir).expect("builds");
            assert_eq!(again.cleaned, ["stamp_bad"]);
            assert!(read_stamp(&dir.join("target"))
                .crates
                .contains_key("stamp_bad"));
        }
    }

    #[test]
    fn a_failed_build_leaves_no_stamp() {
        let bench = ToolBench::new("stamp-failed");
        let dir = fixture_crate(bench.root(), "stamp_fail", true, LIB_RS);
        build(&bench, &dir).expect("builds");
        std::fs::write(dir.join("src/lib.rs"), "fn broken( {\n").expect("break it");
        assert!(
            build(&bench, &dir).is_err(),
            "a broken crate does not build"
        );
        assert!(!dir.join("target").join(STAMP_FILE).exists());
        // Fixed again: cleaned (no stamp), built, stamped.
        std::fs::write(dir.join("src/lib.rs"), LIB_RS).expect("fix it");
        let fixed = build(&bench, &dir).expect("builds");
        assert_eq!(fixed.cleaned, ["stamp_fail"]);
        assert!(dir.join("target").join(STAMP_FILE).exists());
    }

    #[test]
    fn the_members_follow_path_dependencies_and_skip_the_lock() {
        let bench = ToolBench::new("stamp-members");
        let piece = fixture_crate(bench.root(), "piece_a", true, LIB_RS);
        let top = bench.root().join("top");
        std::fs::create_dir_all(top.join("src")).expect("dirs");
        std::fs::write(
            top.join("Cargo.toml"),
            "[package]\nname = \"top\"\nversion = \"0.1.0\"\n\n[dependencies]\n\
             piece_a = { path = \"../fixtures/piece_a\" }\nregistry = \"1\"\n",
        )
        .expect("manifest");
        std::fs::write(top.join("src/main.rs"), "fn main() {}\n").expect("main");
        let found = members(&top).expect("members");
        let names: Vec<&str> = found.iter().map(|m| m.package.as_str()).collect();
        assert_eq!(names, ["top", "piece_a"]);
        assert_eq!(found[1].built.folder, piece.to_str().expect("utf-8"));
        // Cargo.lock is not a source: writing one changes no digest.
        let digest = source_digest(&piece).expect("digest");
        std::fs::write(piece.join("Cargo.lock"), "version = 4\n").expect("lock");
        assert_eq!(source_digest(&piece).expect("digest"), digest);
        // A manifest without a package name: no members, nothing stamped.
        std::fs::write(top.join("Cargo.toml"), "[workspace]\n").expect("manifest");
        assert!(members(&top).is_none());
    }

    #[test]
    fn the_clean_is_cargos_own_command() {
        let argv = cargo_clean_argv(
            Path::new("/p/u_rs"),
            Path::new("/p/u_rs/target"),
            &["u_rs".to_string(), "piece".to_string()],
        )
        .expect("argv");
        assert_eq!(
            argv,
            [
                "cargo",
                "clean",
                "--release",
                "--offline",
                "--manifest-path",
                "/p/u_rs/Cargo.toml",
                "--target-dir",
                "/p/u_rs/target",
                "-p",
                "u_rs",
                "-p",
                "piece"
            ]
        );
    }
}
