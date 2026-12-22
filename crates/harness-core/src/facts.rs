//! The language-neutral fact model and its canonical JSONL serialization
//! (docs/SCHEMAS.md "facts.jsonl"). Scanner-output-only: `store` regenerates
//! the whole file and is byte-idempotent for identical input.

use crate::error::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// Version of the facts schema this build reads and writes.
pub const FACTS_SCHEMA_VERSION: u64 = 1;
/// Value of the frozen `schema` preamble field.
pub const FACTS_SCHEMA_NAME: &str = "ruharness-facts";

/// A source file record. Field order is canonical.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileRecord {
    /// Repo-relative path (relative to the target root).
    pub path: String,
    /// Rendered content hash (`blake3:<hex>`).
    pub hash: String,
    /// Project-local includes, resolved repo-relative, sorted.
    pub includes: Vec<String>,
}

/// A symbol definition. Field order is canonical.
///
/// `name` is the frontend's canonical unique identifier (C: linkage name for
/// external symbols, `<file>::<name>` for statics). `kind` and `visibility`
/// are open string enums — readers must pass through unknown values.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SymbolRecord {
    /// Canonical unique identifier.
    pub name: String,
    /// Symbol kind: `function` ([`FUNCTION_KIND`]) or `global`
    /// ([`GLOBAL_KIND`], a file-scope variable a `.c` file defines with
    /// external linkage); `type|macro` reserved.
    pub kind: String,
    /// Defining file, repo-relative.
    pub file: String,
    /// `public` (reachable outside its defining file/module) or `internal`.
    pub visibility: String,
    /// Display signature in source-language syntax (informational).
    pub signature: String,
    /// 1-based (start_line, end_line) span in the defining file.
    pub span: (u32, u32),
}

/// The `kind` of a function's symbol record.
pub const FUNCTION_KIND: &str = "function";
/// The `kind` of a variable's symbol record: a file-scope variable a `.c`
/// file defines with external linkage (other files use it by name). Always
/// `public`; its `signature` is its C declaration without the initialiser.
pub const GLOBAL_KIND: &str = "global";

impl SymbolRecord {
    /// A function's record (`kind` is [`FUNCTION_KIND`]).
    pub fn is_function(&self) -> bool {
        self.kind == FUNCTION_KIND
    }

    /// A variable's record (`kind` is [`GLOBAL_KIND`]).
    pub fn is_global(&self) -> bool {
        self.kind == GLOBAL_KIND
    }
}

/// A reference edge. Field order is canonical.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RefRecord {
    /// Canonical id of the referencing symbol.
    pub from: String,
    /// File the reference occurs in, repo-relative.
    pub file: String,
    /// Canonical id of the target when `resolved`, else the raw source name.
    pub to: String,
    /// Reference kind (`call` at v1; others reserved).
    pub refkind: String,
    /// Whether `to` names a symbol defined in the project.
    pub resolved: bool,
}

/// The in-memory fact model: everything the scanner learned about a target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// Frontend that produced these facts (e.g. `c-tree-sitter`).
    pub frontend: String,
    /// Source files, sorted by path.
    pub files: Vec<FileRecord>,
    /// Symbols, sorted by (file, name).
    pub symbols: Vec<SymbolRecord>,
    /// Reference edges, sorted by (file, from, to, refkind).
    pub refs: Vec<RefRecord>,
}

#[derive(Serialize)]
struct HeaderOut<'a> {
    k: &'static str,
    schema: &'static str,
    schema_version: u64,
    frontend: &'a str,
}

#[derive(Serialize)]
struct RecordOut<'a, T: Serialize> {
    k: &'static str,
    #[serde(flatten)]
    record: &'a T,
}

impl Facts {
    /// Serialize to canonical JSONL bytes: header line, then `file`, `symbol`,
    /// `ref` records, each group sorted by its per-kind key with the full
    /// canonical line as the final tiebreak. Trailing newline. Byte-identical
    /// for identical input.
    pub fn to_canonical_bytes(&self) -> Result<Vec<u8>, Error> {
        fn lines<T: Serialize, K: Ord>(
            kind: &'static str,
            records: &[T],
            key: impl Fn(&T) -> K,
        ) -> Result<Vec<String>, Error> {
            let mut out: Vec<(K, String)> = Vec::with_capacity(records.len());
            for r in records {
                let line = serde_json::to_string(&RecordOut { k: kind, record: r })
                    .map_err(|e| Error::Invariant(format!("serialize {kind}: {e}")))?;
                out.push((key(r), line));
            }
            out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            Ok(out.into_iter().map(|(_, l)| l).collect())
        }

        let header = serde_json::to_string(&HeaderOut {
            k: "header",
            schema: FACTS_SCHEMA_NAME,
            schema_version: FACTS_SCHEMA_VERSION,
            frontend: &self.frontend,
        })
        .map_err(|e| Error::Invariant(format!("serialize header: {e}")))?;

        let mut all = vec![header];
        all.extend(lines("file", &self.files, |f| f.path.clone())?);
        all.extend(lines("symbol", &self.symbols, |s| {
            (s.file.clone(), s.name.clone())
        })?);
        all.extend(lines("ref", &self.refs, |r| {
            (
                r.file.clone(),
                r.from.clone(),
                r.to.clone(),
                r.refkind.clone(),
            )
        })?);
        let mut bytes = all.join("\n").into_bytes();
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// Write canonical JSONL to `path` (atomic whole-file replace).
    pub fn store(&self, path: &Path) -> Result<(), Error> {
        let bytes = self.to_canonical_bytes()?;
        crate::ledger::write_atomic(path, &bytes)
    }

    /// Load facts from JSONL. Unknown record kinds and unknown fields are
    /// skipped per the open-schema rules; a newer `schema_version` is refused.
    pub fn load(path: &Path) -> Result<Facts, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        let mut lines = text.lines();
        let header_line = lines
            .next()
            .ok_or_else(|| Error::parse(path, "empty facts file"))?;
        let header: serde_json::Value = serde_json::from_str(header_line)
            .map_err(|e| Error::parse(path, format!("header: {e}")))?;
        if header.get("schema").and_then(|v| v.as_str()) != Some(FACTS_SCHEMA_NAME) {
            return Err(Error::parse(path, "not a ruharness-facts file"));
        }
        let version = header
            .get("schema_version")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| Error::parse(path, "header missing schema_version"))?;
        if version > FACTS_SCHEMA_VERSION {
            return Err(Error::SchemaTooNew {
                path: path.into(),
                found: version,
                supported: FACTS_SCHEMA_VERSION,
            });
        }
        let mut facts = Facts {
            frontend: header
                .get("frontend")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            ..Facts::default()
        };
        for (i, line) in lines.enumerate() {
            if line.is_empty() {
                continue;
            }
            let value: serde_json::Value = serde_json::from_str(line)
                .map_err(|e| Error::parse(path, format!("line {}: {e}", i + 2)))?;
            let parse = |e: serde_json::Error| Error::parse(path, format!("line {}: {e}", i + 2));
            match value.get("k").and_then(|v| v.as_str()) {
                Some("file") => facts
                    .files
                    .push(serde_json::from_value(value).map_err(parse)?),
                Some("symbol") => facts
                    .symbols
                    .push(serde_json::from_value(value).map_err(parse)?),
                Some("ref") => facts
                    .refs
                    .push(serde_json::from_value(value).map_err(parse)?),
                _ => {} // unknown kind: pass over (open schema)
            }
        }
        Ok(facts)
    }

    /// The helpers written in headers that the functions of `files` call
    /// (docs/HEADER-FUNCTIONS-DESIGN.md §4): every `internal` symbol defined
    /// outside `files` that a resolved call from `files` reaches, and every
    /// one those reach in turn (a helper calling a helper), grouped by its
    /// defining file, sorted. Each is a private copy in the including file:
    /// a piece's Rust carries its own translation of the ones it uses.
    pub fn header_helpers(&self, files: &[String]) -> Vec<(String, Vec<String>)> {
        let outside_internal: std::collections::BTreeMap<&str, &str> = self
            .symbols
            .iter()
            .filter(|s| s.visibility == "internal" && !files.contains(&s.file))
            .map(|s| (s.name.as_str(), s.file.as_str()))
            .collect();
        let mut found: std::collections::BTreeMap<&str, &str> = std::collections::BTreeMap::new();
        let mut from_files: BTreeSet<&str> = files.iter().map(String::as_str).collect();
        let mut from_symbols: BTreeSet<&str> = BTreeSet::new();
        loop {
            let mut grew = false;
            for r in &self.refs {
                if !r.resolved || r.refkind != "call" {
                    continue;
                }
                let from_here =
                    from_files.contains(r.file.as_str()) || from_symbols.contains(r.from.as_str());
                if !from_here {
                    continue;
                }
                if let Some(&file) = outside_internal.get(r.to.as_str()) {
                    if found.insert(r.to.as_str(), file).is_none() {
                        from_symbols.insert(r.to.as_str());
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
            // A helper's own file never counts as a caller as a whole: only
            // the helpers reached do (`from_symbols`).
            from_files.retain(|f| files.iter().any(|x| x == f));
        }
        let mut grouped: std::collections::BTreeMap<&str, Vec<String>> =
            std::collections::BTreeMap::new();
        for (name, file) in found {
            grouped.entry(file).or_default().push(name.to_string());
        }
        grouped
            .into_iter()
            .map(|(file, mut names)| {
                names.sort();
                (file.to_string(), names)
            })
            .collect()
    }

    /// Where the functions `symbols` of a unit are written, when that is in
    /// a header and not in one of its `files` (zstd's xxhash.c only includes
    /// xxhash.h): each header and the lines of the function there.
    pub fn written_in_headers(
        &self,
        files: &[String],
        symbols: &[String],
    ) -> Vec<(String, (u32, u32))> {
        let wanted: BTreeSet<&str> = symbols.iter().map(String::as_str).collect();
        let mut in_its_files: BTreeSet<&str> = BTreeSet::new();
        let mut elsewhere: Vec<&SymbolRecord> = Vec::new();
        for s in &self.symbols {
            if s.kind != FUNCTION_KIND || !wanted.contains(s.name.as_str()) {
                continue;
            }
            if files.contains(&s.file) {
                in_its_files.insert(&s.name);
            } else if !s.file.ends_with(".c") {
                elsewhere.push(s);
            }
        }
        elsewhere.retain(|s| !in_its_files.contains(s.name.as_str()));
        if elsewhere.is_empty() {
            return Vec::new();
        }
        let closure = self.include_closure(files);
        (elsewhere.into_iter())
            .filter(|s| closure.contains(&s.file))
            .map(|s| (s.file.clone(), s.span))
            .collect()
    }

    /// Transitive project-local include closure of `start` files (paths are
    /// repo-relative). The result includes the start files themselves, sorted.
    pub fn include_closure(&self, start: &[String]) -> Vec<String> {
        // Indexed once per call: linear in the facts, not quadratic (the
        // first record of a path wins, as the former linear search did).
        let mut by_path: std::collections::HashMap<&str, &FileRecord> =
            std::collections::HashMap::with_capacity(self.files.len());
        for f in &self.files {
            by_path.entry(f.path.as_str()).or_insert(f);
        }
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut stack: Vec<String> = start.to_vec();
        while let Some(p) = stack.pop() {
            if !seen.insert(p.clone()) {
                continue;
            }
            if let Some(f) = by_path.get(p.as_str()) {
                stack.extend(f.includes.iter().cloned());
            }
        }
        seen.into_iter().collect()
    }
}
