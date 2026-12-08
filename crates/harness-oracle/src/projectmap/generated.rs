//! Headers the project's own build makes (docs/PROJECT-MAP-DESIGN.md, as
//! built 2026-12-08): a `.c` that stopped at a missing header whose name is
//! nowhere in the project. The evidence that the build makes it is read,
//! never run and never asked of a model: a template beside it
//! (`<name>.in`, `<name>.cmake`, `<name>.in.cmake`), else a build file whose
//! text names it (or, for a `<something>_export.h`, CMake's
//! `generate_export_header`). The other headers the build makes from a
//! template that no compile reached yet are listed too, so the person can
//! supply them all in one round.

use super::{Compiled, FileFacts, Reason};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A build file larger than this is not read for the evidence.
pub const MAX_BUILD_TEXT_BYTES: u64 = 4 << 20;

/// The suffixes a template of a header takes, longest first.
const TEMPLATE_SUFFIXES: &[&str] = &[".in.cmake", ".in", ".cmake"];

/// What says the project's build makes a header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MadeBy {
    /// A template of it, relative to the root.
    Template(String),
    /// A build file naming it, relative to the root.
    NamedIn(String),
}

/// What the map found of headers the build makes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Generated {
    /// Per missing header (as the include wrote it) that is nowhere in the
    /// project: the evidence the build makes it, when there is some.
    pub made_by: BTreeMap<String, MadeBy>,
    /// The headers named by a template that are nowhere in the project and
    /// that no compile reported missing: `(header, template)`, sorted by
    /// header. Left empty when no compile stopped at a header the project
    /// does not hold.
    pub build_made: Vec<(String, String)>,
}

/// A file's name, the last part of its path.
pub fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The header a template is for (`x.h.in` → `x.h`): a file name ending in
/// one of [`TEMPLATE_SUFFIXES`] whose rest has a dot.
pub fn template_of(name: &str) -> Option<&str> {
    TEMPLATE_SUFFIXES
        .iter()
        .find_map(|s| name.strip_suffix(s))
        .filter(|rest| rest.contains('.') && !rest.starts_with('.'))
}

/// A file read for the evidence: a build file by name, a CMake script, any
/// `Makefile…`, or `configure.in`.
pub fn is_build_text(name: &str) -> bool {
    super::evidence::is_build_file(name)
        || name.ends_with(".cmake")
        || name.starts_with("Makefile")
        || name == "configure.in"
}

/// The headers the compiles of `files` stopped at that no walked file's
/// name matches: each as the include wrote it (a clean relative name only).
pub fn not_in_project(files: &[FileFacts]) -> BTreeSet<String> {
    let present: BTreeSet<&str> = files.iter().map(|f| base(&f.path)).collect();
    files
        .iter()
        .filter_map(|f| match &f.compiled {
            Some(Compiled::Failed {
                reason: Reason::MissingHeader,
                header: Some(h),
                ..
            }) => Some(h),
            _ => None,
        })
        .filter(|h| super::mapfile::clean_header(h).is_some())
        .filter(|h| !present.contains(base(h)))
        .cloned()
        .collect()
}

/// The evidence for the missing headers of `files` under `root`, from
/// `templates` and `build_texts` (paths relative to the root, sorted).
pub fn find(
    root: &Path,
    files: &[FileFacts],
    templates: &[String],
    build_texts: &[String],
) -> Generated {
    let missing = not_in_project(files);
    if missing.is_empty() {
        return Generated::default();
    }
    let mut texts: BTreeMap<&str, Option<Vec<u8>>> = BTreeMap::new();
    let mut made_by = BTreeMap::new();
    for h in &missing {
        let name = base(h);
        if let Some(t) = templates
            .iter()
            .find(|t| template_of(base(t)) == Some(name))
        {
            made_by.insert(h.clone(), MadeBy::Template(t.clone()));
            continue;
        }
        let export = name.ends_with("_export.h");
        let named = build_texts.iter().find(|f| {
            let text = texts
                .entry(f.as_str())
                .or_insert_with(|| read_small(root, f));
            text.as_deref().is_some_and(|t| {
                contains(t, name.as_bytes()) || (export && contains(t, b"generate_export_header"))
            })
        });
        if let Some(f) = named {
            made_by.insert(h.clone(), MadeBy::NamedIn(f.clone()));
        }
    }
    let present: BTreeSet<&str> = files.iter().map(|f| base(&f.path)).collect();
    let reported: BTreeSet<&str> = missing.iter().map(|h| base(h)).collect();
    let mut build_made: BTreeMap<String, String> = BTreeMap::new();
    for t in templates {
        let Some(header) = template_of(base(t)) else {
            continue;
        };
        if header.ends_with(".h") && !present.contains(header) && !reported.contains(header) {
            build_made
                .entry(header.to_string())
                .or_insert_with(|| t.clone());
        }
    }
    Generated {
        made_by,
        build_made: build_made.into_iter().collect(),
    }
}

/// A regular file's bytes, when it is small enough to read.
fn read_small(root: &Path, rel: &str) -> Option<Vec<u8>> {
    let path = root.join(rel);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BUILD_TEXT_BYTES {
        return None;
    }
    std::fs::read(&path).ok()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_names_its_header() {
        assert_eq!(template_of("cmark_version.h.in"), Some("cmark_version.h"));
        assert_eq!(template_of("config.h.cmake"), Some("config.h"));
        assert_eq!(template_of("config.h.in.cmake"), Some("config.h"));
        assert_eq!(template_of("FindAsan.cmake"), None);
        assert_eq!(template_of(".in"), None);
        assert_eq!(template_of("a.c"), None);
    }

    #[test]
    fn build_texts_are_build_files_cmake_scripts_and_makefiles() {
        for name in [
            "CMakeLists.txt",
            "x.cmake",
            "Makefile.am",
            "configure.ac",
            "a.mk",
        ] {
            assert!(is_build_text(name), "{name}");
        }
        assert!(!is_build_text("README.md"));
    }
}
