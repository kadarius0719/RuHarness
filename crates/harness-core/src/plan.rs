//! The plan contract (`migration/plan.toml`, docs/SCHEMAS.md): typed read,
//! topological execution order, and surgical mutation via `toml_edit` so
//! human comments and unknown fields survive every harness write.

use crate::error::Error;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Version of the plan schema written for a plan that holds no part of a cut
/// file: what every earlier harness reads.
pub const PLAN_SCHEMA_VERSION: u64 = 1;
/// Version written for a plan some of whose pieces are parts of a file the
/// harness cut ([`crate::cut`]). A harness from before the cuts takes the
/// parts for files that are gone and would set their pieces aside, accepted
/// ones too, so it must refuse the plan instead: a newer version is what it
/// refuses.
pub const PLAN_SCHEMA_VERSION_CUT: u64 = 2;
/// Newest version of the plan schema this build understands.
pub const PLAN_SCHEMA_MAX_READ: u64 = PLAN_SCHEMA_VERSION_CUT;

/// Migration status of a unit. This enum is CLOSED (docs/SCHEMAS.md): adding
/// a value is a breaking schema change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UnitStatus {
    /// Planned, not started.
    Pending,
    /// Translation attempted or underway; not currently proven green.
    InProgress,
    /// Latest oracle run on the recorded inputs was green.
    Verified,
    /// Verified and merged to the mainline.
    Merged,
    /// Cannot proceed (reason recorded in the unit's folder or a comment).
    Blocked,
}

impl UnitStatus {
    /// The kebab-case string used on disk.
    pub fn as_str(&self) -> &'static str {
        match self {
            UnitStatus::Pending => "pending",
            UnitStatus::InProgress => "in-progress",
            UnitStatus::Verified => "verified",
            UnitStatus::Merged => "merged",
            UnitStatus::Blocked => "blocked",
        }
    }
}

/// One `[[unit]]` entry. Unknown fields are tolerated (and preserved on disk
/// because mutation goes through `toml_edit`, never through this struct).
#[derive(Debug, Clone, Deserialize)]
pub struct Unit {
    /// Unit id (human slug, stable across replanning).
    pub id: String,
    /// Current status.
    pub status: UnitStatus,
    /// Source files this unit owns (repo-relative).
    #[serde(default)]
    pub files: Vec<String>,
    /// File-set hash of `files` plus their transitive project includes, at
    /// planning time.
    #[serde(default)]
    pub source_hash: String,
    /// Canonical ids of the public symbols the unit owns.
    #[serde(default)]
    pub symbols: Vec<String>,
    /// Informational display signatures (source-language syntax). The
    /// authoritative contract is the unit's contract.md plus its oracle.
    #[serde(default)]
    pub interface: Vec<String>,
    /// Functions the scan found in the source that this build does not
    /// compile (a function under an `#if` the build leaves out): kept out of
    /// `symbols`, so no driver is asked to call them.
    #[serde(default)]
    pub not_built: Vec<String>,
    /// Function names the build defines that the scan does not know and no
    /// one prefix explains (a build flag that renames them some other way):
    /// when this is non-empty, nothing was left out of `symbols`, since the
    /// build and the scan do not clearly agree, and no question about the
    /// unit or a unit calling it is posed ([`crate::deps::unfollowed_names`]).
    #[serde(default)]
    pub build_only: Vec<String>,
    /// The functions this build compiles under another name than the
    /// source's (a build flag that puts a prefix in front of each, lz4's
    /// `-DXXH_NAMESPACE=LZ4_`): source name to built name, for the renamed
    /// ones only. `symbols` keep the source's names; every place a name
    /// meets the linker asks [`Unit::link_name`].
    #[serde(default)]
    pub link_names: BTreeMap<String, String>,
    /// The exported variables the unit's files define (file-scope, external
    /// linkage: other files of the program use them by name, some through
    /// macros in the headers): the unit's Rust must export each under its
    /// C name, as the "same exports" check requires. Empty for most units.
    #[serde(default)]
    pub variables: Vec<String>,
    /// The C declaration of each of `variables`, in the same order; a bare
    /// name when the scan did not find its declaration (the build defines it
    /// through a macro).
    #[serde(default)]
    pub variable_interface: Vec<String>,
    /// Unit ids this unit's code depends on.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Unit ids of the other pieces that define a symbol this unit's
    /// compiled files need — a variable it reads, a function it names
    /// without calling — and that `depends_on`, followed through, does not
    /// already reach (docs/BEYOND-LEAVES-DESIGN.md, "what a piece needs
    /// that another piece defines"), or, in a cut call circle (`cut_with`),
    /// a function it calls in a piece that moves after it. Linked into every
    /// build the judge makes for the unit, never what its Rust may call,
    /// never an order: it may form cycles. Never the unit itself nor the piece holding
    /// `main`. Sorted; absent from the file when empty.
    #[serde(default)]
    pub needs: Vec<String>,
    /// The variables other pieces own (in their `variables`) that this
    /// unit's compiled files need: its test is linked with them, and its
    /// code uses them without defining them. Sorted; absent when empty.
    #[serde(default)]
    pub uses_variables: Vec<String>,
    /// The functions other pieces define that this unit's compiled files
    /// need and that the pieces it calls ([`crate::deps::callees`]) do not
    /// already make callable: its C names them through header macros the
    /// scan does not see, or calls them in a piece of the same cut call
    /// circle that moves after it (`cut_with`). Its Rust may declare and call
    /// them (or pass them as function pointers) as its C does ([`crate::deps::nameable`]).
    /// Link names, as the compiled objects spell them. Sorted; absent when
    /// empty.
    #[serde(default)]
    pub uses_functions: Vec<String>,
    /// The C library names the unit's compiled files need (the project
    /// map's undefined names, no piece defining them) that are in a
    /// capability class or in the memory list
    /// ([`crate::grants::CLASSES`], [`crate::grants::MEMORY_FNS`]) and that
    /// the facts do not show its files calling: what its C calls through a
    /// macro or a header helper the scan does not follow (zstd's pool.c
    /// starts threads through `ZSTD_pthread_create`)
    /// ([`crate::planner::keep_built_calls`]). The grants read them together
    /// with the facts ([`crate::grants::unit_classes`]), so the judge, the
    /// refusal before a question and the requests read one list. Sorted;
    /// absent when empty.
    #[serde(default)]
    pub built_calls: Vec<String>,
    /// The unit ids of the other pieces of the call circle this unit was cut
    /// from: their files call each other in a circle, too large together
    /// for one question when it was cut
    /// ([`crate::planner::compute_units_in`]). For the
    /// person reading the plan: it orders nothing and links nothing (the
    /// calls between them are in `depends_on` and `needs`). Sorted; absent
    /// when empty.
    #[serde(default)]
    pub cut_with: Vec<String>,
    /// The file this unit's one C file is a part of, when that file was too
    /// large for one question and the harness cut it ([`crate::cut`]). For
    /// the person reading the plan: the parts themselves say it to the
    /// harness. Absent when empty.
    #[serde(default)]
    pub cut_from: String,
    /// What the person allowed this unit's Rust beyond what follows from its
    /// C ([`crate::allowed::Permission`], by its word: `environment`).
    /// Written by `harness allow` alone ([`allow`]); a new plan keeps it.
    /// Absent when empty.
    #[serde(default)]
    pub allowed: Vec<String>,
    /// Those of `allowed` the person said on this computer
    /// ([`crate::adopt::say_yes`]): read from this computer's own record
    /// when the plan is loaded ([`Plan::load`]), never from the plan, and
    /// the only ones that count ([`crate::allowed::holds`]). Empty in a plan
    /// that was only parsed.
    #[serde(skip)]
    pub said_here: Vec<crate::allowed::Permission>,
    /// Those of `allowed` the person said on this computer for another text
    /// of this unit's C, which do not count ([`crate::allowed::Earlier`]).
    /// Read with `said_here`.
    #[serde(skip)]
    pub said_before: Vec<(crate::allowed::Permission, crate::allowed::Earlier)>,
    /// `harness plan` set the unit aside itself (its comment stands beside the
    /// status), and lifts that by itself. False for one a person set aside.
    /// Read from that comment when the plan is parsed.
    #[serde(skip)]
    pub blocked_by_plan: bool,
    /// Prose test strategy.
    #[serde(default)]
    pub test_strategy: String,
    /// Prose done-criteria.
    #[serde(default)]
    pub done_criteria: String,
    /// `[unit.oracle]`: `kind` is core-owned; all other keys belong to the
    /// named oracle kind and are handed over opaquely.
    #[serde(default)]
    pub oracle: Option<toml::Table>,
}

impl Unit {
    /// Mark `permission` as the person's yes, in the plan and on this
    /// computer: for a test that builds a unit without a project.
    #[doc(hidden)]
    pub fn say_yes(&mut self, permission: crate::allowed::Permission) {
        self.allowed.push(permission.word().to_string());
        self.said_here.push(permission);
    }

    /// What the function the source calls `source` is called at the link:
    /// its built name when this build renames it (`link_names`), else
    /// `source` itself.
    pub fn link_name<'a>(&'a self, source: &'a str) -> &'a str {
        self.link_names.get(source).map_or(source, String::as_str)
    }

    /// The unit's `symbols` as the linker and the compiled objects see
    /// them ([`Unit::link_name`] of each), in the plan's order.
    pub fn link_symbols(&self) -> Vec<String> {
        self.symbols
            .iter()
            .map(|s| self.link_name(s).to_string())
            .collect()
    }

    /// Everything the unit's Rust exports, as the linker names it: its
    /// functions ([`Unit::link_symbols`]) then its `variables`.
    pub fn link_exports(&self) -> Vec<String> {
        let mut all = self.link_symbols();
        all.extend(self.variables.iter().cloned());
        all
    }

    /// Each of the unit's `variables` with its C declaration (the bare
    /// name when `variable_interface` holds none for it).
    pub fn variable_declarations(&self) -> Vec<(&str, &str)> {
        self.variables
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let line = self
                    .variable_interface
                    .get(i)
                    .map(String::as_str)
                    .filter(|l| !l.trim().is_empty())
                    .unwrap_or(name.as_str());
                (name.as_str(), line)
            })
            .collect()
    }

    /// The configured oracle kind, if any.
    pub fn oracle_kind(&self) -> Option<&str> {
        self.oracle.as_ref()?.get("kind")?.as_str()
    }

    /// A kind-owned oracle parameter as a string.
    pub fn oracle_param_str(&self, key: &str) -> Option<&str> {
        self.oracle.as_ref()?.get(key)?.as_str()
    }

    /// A kind-owned oracle parameter as a boolean (`None` when absent or not
    /// a boolean — the kind decides whether that is an error).
    pub fn oracle_param_bool(&self, key: &str) -> Option<bool> {
        self.oracle.as_ref()?.get(key)?.as_bool()
    }

    /// A kind-owned oracle parameter as a list of strings.
    pub fn oracle_param_list(&self, key: &str) -> Vec<String> {
        self.oracle
            .as_ref()
            .and_then(|t| t.get(key))
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The parsed plan.
#[derive(Debug, Clone, Deserialize)]
pub struct Plan {
    /// Schema version of the file.
    pub schema_version: u64,
    /// Human label of the target.
    #[serde(default)]
    pub target: String,
    /// Units, in file (advisory) order.
    #[serde(default, rename = "unit")]
    pub units: Vec<Unit>,
}

impl Plan {
    /// Load and validate plan.toml.
    pub fn load(path: &Path) -> Result<Plan, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        Plan::parse_here(path, &text)
    }

    /// [`Plan::parse`] of the plan that is, or is about to be, at `path`:
    /// each yes in it marked where the person said it on this computer.
    pub fn parse_here(path: &Path, text: &str) -> Result<Plan, Error> {
        let mut plan = Plan::parse(path, text)?;
        if plan.units.iter().any(|u| !u.allowed.is_empty()) {
            for (id, p, counts) in crate::adopt::said_here(path, &plan.units) {
                let unit = (plan.units.iter_mut())
                    .find(|u| u.id == id && u.allowed.iter().any(|w| w == p.word()));
                match (unit, counts) {
                    (Some(u), Ok(())) => u.said_here.push(p),
                    (Some(u), Err(earlier)) => u.said_before.push((p, earlier)),
                    (None, _) => {}
                }
            }
        }
        Ok(plan)
    }

    /// Parse plan content (version-checked); `path` is for error messages.
    pub fn parse(path: &Path, text: &str) -> Result<Plan, Error> {
        let mut plan: Plan = toml::from_str(text).map_err(|e| Error::parse(path, e.to_string()))?;
        if plan.schema_version > PLAN_SCHEMA_MAX_READ {
            return Err(Error::SchemaTooNew {
                path: path.into(),
                found: plan.schema_version,
                supported: PLAN_SCHEMA_MAX_READ,
            });
        }
        plan.validate_paths()?;
        plan.mark_blocked_by_plan(text);
        Ok(plan)
    }

    /// [`Unit::blocked_by_plan`], from the comments of the plan's `text`,
    /// which is read for them only when one of them is there.
    fn mark_blocked_by_plan(&mut self, text: &str) {
        let notes = [PLANNER_BLOCK_NOTE, SET_ASIDE_NOTE];
        if !notes.iter().any(|note| text.contains(note)) {
            return;
        }
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return;
        };
        let Some(units) = doc.get("unit").and_then(|u| u.as_array_of_tables()) else {
            return;
        };
        // The same tables, in the same order.
        for (unit, table) in self.units.iter_mut().zip(units.iter()) {
            unit.blocked_by_plan = notes.iter().any(|note| blocked_with(table, note));
        }
    }

    /// plan.toml is target-owned, hostile input (docs/SCHEMAS.md M3 trust
    /// boundaries): every field that becomes a path component is validated
    /// here, once, at load — `id` and `rust_crate` as single clean segments;
    /// `files`, `driver`, `replaces` as clean relative paths; and
    /// `link_names`, whose names reach prompts, as pairs of C names.
    fn validate_paths(&self) -> Result<(), Error> {
        for u in &self.units {
            if !is_clean_segment(&u.id) {
                return Err(Error::InvalidPlan(format!(
                    "unit id {:?} is not a clean path segment (expected ^[A-Za-z0-9][A-Za-z0-9._-]*$)",
                    u.id
                )));
            }
            for f in &u.files {
                if !is_clean_relative_path(f) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: file {:?} is not a clean relative path",
                        u.id, f
                    )));
                }
            }
            if let Some(c) = u.oracle_param_str("rust_crate") {
                if !is_clean_segment(c) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: rust_crate {:?} is not a clean path segment",
                        u.id, c
                    )));
                }
            }
            if let Some(d) = u.oracle_param_str("driver") {
                if !is_clean_relative_path(d) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: driver {:?} is not a clean relative path",
                        u.id, d
                    )));
                }
            }
            for (source, built) in &u.link_names {
                if !is_c_identifier(source) || !is_c_identifier(built) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: link_names entry {:?} = {:?} is not a pair of C names",
                        u.id, source, built
                    )));
                }
            }
            for name in &u.variables {
                if !is_c_identifier(name) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: variables entry {:?} is not a C name",
                        u.id, name
                    )));
                }
            }
            for name in &u.uses_variables {
                if !is_c_identifier(name) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: uses_variables entry {:?} is not a C name",
                        u.id, name
                    )));
                }
            }
            for name in &u.uses_functions {
                if !is_c_identifier(name) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: uses_functions entry {:?} is not a C name",
                        u.id, name
                    )));
                }
            }
            for name in &u.built_calls {
                if !is_c_identifier(name) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: built_calls entry {:?} is not a C name",
                        u.id, name
                    )));
                }
            }
            for word in &u.allowed {
                if crate::allowed::Permission::from_word(word).is_none() {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: allowed entry {:?} is not something that can be allowed \
                         (written by `harness allow`: {})",
                        u.id,
                        word,
                        crate::allowed::PERMISSIONS
                            .map(crate::allowed::Permission::word)
                            .join(", ")
                    )));
                }
            }
            for id in &u.needs {
                if !is_clean_segment(id) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: needs entry {:?} is not a unit id",
                        u.id, id
                    )));
                }
            }
            for id in &u.cut_with {
                if !is_clean_segment(id) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: cut_with entry {:?} is not a unit id",
                        u.id, id
                    )));
                }
            }
            if !u.cut_from.is_empty() && !is_clean_relative_path(&u.cut_from) {
                return Err(Error::InvalidPlan(format!(
                    "unit `{}`: cut_from {:?} is not a clean relative path",
                    u.id, u.cut_from
                )));
            }
            for r in u.oracle_param_list("replaces") {
                if !is_clean_relative_path(&r) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}`: replaces entry {:?} is not a clean relative path",
                        u.id, r
                    )));
                }
            }
        }
        Ok(())
    }

    /// Find a unit by id.
    pub fn unit(&self, id: &str) -> Result<&Unit, Error> {
        self.units
            .iter()
            .find(|u| u.id == id)
            .ok_or_else(|| Error::UnknownUnit(id.to_string()))
    }

    /// Topologically derived execution order (docs/SCHEMAS.md: block order is
    /// advisory). Deterministic Kahn's algorithm with unit-id tiebreak.
    /// Hard-fails on a `depends_on` or `needs` reference to a missing unit,
    /// or a cycle of `depends_on` (`needs` orders nothing and may form one).
    pub fn execution_order(&self) -> Result<Vec<&Unit>, Error> {
        let ids: BTreeSet<&str> = self.units.iter().map(|u| u.id.as_str()).collect();
        if ids.len() != self.units.len() {
            return Err(Error::InvalidPlan("duplicate unit ids".into()));
        }
        for u in &self.units {
            if let Some(n) = u.needs.iter().find(|n| !ids.contains(n.as_str())) {
                return Err(Error::InvalidPlan(format!(
                    "unit `{}` needs unknown unit `{n}`",
                    u.id
                )));
            }
        }
        let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for u in &self.units {
            indegree.entry(u.id.as_str()).or_insert(0);
            for dep in &u.depends_on {
                if !ids.contains(dep.as_str()) {
                    return Err(Error::InvalidPlan(format!(
                        "unit `{}` depends on unknown unit `{dep}`",
                        u.id
                    )));
                }
                *indegree.entry(u.id.as_str()).or_insert(0) += 1;
                dependents
                    .entry(dep.as_str())
                    .or_default()
                    .insert(u.id.as_str());
            }
        }
        // Each id to its unit, once: the ids are unique (checked above), so
        // this finds what `Plan::unit` would, without a walk per unit.
        let by_id: BTreeMap<&str, &Unit> = self.units.iter().map(|u| (u.id.as_str(), u)).collect();
        let mut ready: BTreeSet<&str> = indegree
            .iter()
            .filter(|(_, &d)| d == 0)
            .map(|(&id, _)| id)
            .collect();
        let mut order: Vec<&Unit> = Vec::with_capacity(self.units.len());
        while let Some(&id) = ready.iter().next() {
            ready.remove(id);
            order.push(
                by_id
                    .get(id)
                    .copied()
                    .ok_or_else(|| Error::UnknownUnit(id.to_string()))?,
            );
            if let Some(deps) = dependents.get(id) {
                for &d in deps {
                    let e = indegree.get_mut(d).ok_or_else(|| {
                        Error::InvalidPlan(format!("internal: missing indegree for `{d}`"))
                    })?;
                    *e -= 1;
                    if *e == 0 {
                        ready.insert(d);
                    }
                }
            }
        }
        if order.len() != self.units.len() {
            let placed: BTreeSet<&str> = order.iter().map(|u| u.id.as_str()).collect();
            let stuck: Vec<&str> = self
                .units
                .iter()
                .map(|u| u.id.as_str())
                .filter(|id| !placed.contains(id))
                .collect();
            return Err(Error::InvalidPlan(format!(
                "dependency cycle among units: {}",
                stuck.join(", ")
            )));
        }
        Ok(order)
    }
}

/// The prefix every entry of a `link_names` map puts in front of its source
/// name, when they all put the same one; `None` for an empty map or any
/// other shape (a hand-edited plan).
pub fn link_prefix(link_names: &BTreeMap<String, String>) -> Option<&str> {
    let mut prefix: Option<&str> = None;
    for (source, built) in link_names {
        let p = built
            .strip_suffix(source.as_str())
            .filter(|p| !p.is_empty())?;
        match prefix {
            Some(q) if q != p => return None,
            _ => prefix = Some(p),
        }
    }
    prefix
}

/// The plain words for a rename, `LZ4_ in front of its 19 function names
/// (XXH32 is built as LZ4_XXH32)`: `of` is how many functions the unit has,
/// so a partial rename reads `in front of 3 of its 5 function names`. The
/// example is the first renamed name. `None` when the map has no one prefix
/// ([`link_prefix`]).
pub fn rename_words(link_names: &BTreeMap<String, String>, of: usize) -> Option<String> {
    let prefix = link_prefix(link_names)?;
    let (source, built) = link_names.iter().next()?;
    let n = link_names.len();
    let count = match (n == of, n) {
        (true, 1) => "its one function name".to_string(),
        (true, _) => format!("its {n} function names"),
        (false, _) => format!("{n} of its {of} function names"),
    };
    Some(format!(
        "{prefix} in front of {count} ({source} is built as {built})"
    ))
}

/// A C signature with the declared function's name replaced: the first
/// `source` that stands as a whole identifier right before a `(` (blanks
/// between allowed) becomes `built`. A signature that is the bare name (the
/// facts held none) becomes `built`; any other is returned as it was.
pub fn link_signature(signature: &str, source: &str, built: &str) -> String {
    if source.is_empty() {
        return signature.to_string();
    }
    if signature.trim() == source {
        return built.to_string();
    }
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut from = 0;
    while let Some(at) = signature[from..].find(source).map(|i| i + from) {
        let end = at + source.len();
        let before_ok = signature[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !ident(c));
        let after_ok = signature[end..].trim_start().starts_with('(');
        if before_ok && after_ok {
            return format!("{}{built}{}", &signature[..at], &signature[end..]);
        }
        from = end;
    }
    signature.to_string()
}

/// A C identifier of at most 255 bytes: what a `link_names` entry must be
/// on both sides (plan.toml is hostile input; the names reach prompts).
fn is_c_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && s.len() <= 255
}

/// A single clean path segment: `^[A-Za-z0-9][A-Za-z0-9._-]*$` (so no
/// separators, no `..`, no leading dot, no control characters).
pub fn is_clean_segment(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && s != ".."
}

/// A clean relative path: non-empty, `/`-separated clean components (each a
/// [`is_clean_segment`] — which also rules out `.`/`..`, leading dots,
/// backslashes, rooted paths, and control characters).
pub fn is_clean_relative_path(p: &str) -> bool {
    !p.is_empty() && p.split('/').all(is_clean_segment)
}

/// A planner-derived unit proposal, fed into [`reconcile`].
#[derive(Debug, Clone)]
pub struct ComputedUnit {
    /// Proposed id (existing id when the planner matched an existing unit).
    pub id: String,
    /// Source files of the cluster.
    pub files: Vec<String>,
    /// Canonical ids of owned public symbols.
    pub symbols: Vec<String>,
    /// Display signatures for `interface` (rewritten with `symbols` on every
    /// reconcile: the two lists describe the same functions).
    pub interface: Vec<String>,
    /// Functions in the source this build does not compile, left out of
    /// `symbols` and `interface` ([`crate::planner::keep_built`]).
    pub not_built: Vec<String>,
    /// Function names the build defines that the scan does not know, sorted;
    /// when non-empty, nothing was left out.
    pub build_only: Vec<String>,
    /// The functions the build compiles under a prefixed name, source name
    /// to built name ([`crate::planner::keep_built`]'s rename rule).
    pub link_names: BTreeMap<String, String>,
    /// The exported variables the cluster's files define: the scan's public
    /// globals, or, with the built map, the non-function symbols the
    /// compiled files define ([`crate::planner::keep_built_variables`]).
    pub variables: Vec<String>,
    /// The C declaration of each of `variables`, same order (the bare name
    /// when the scan did not find it).
    pub variable_interface: Vec<String>,
    /// Unit ids this cluster depends on.
    pub depends_on: Vec<String>,
    /// Unit ids of the other clusters defining a symbol its compiled files
    /// need that `depends_on` does not reach, sorted
    /// ([`crate::planner::keep_needed`]); before that, the clusters of its
    /// cut call circle it calls back into.
    pub needs: Vec<String>,
    /// The variables other clusters own that its compiled files need,
    /// sorted ([`crate::planner::keep_needed`]).
    pub uses_variables: Vec<String>,
    /// The functions other clusters define that its compiled files need and
    /// that its `depends_on` closure does not make callable, sorted
    /// ([`crate::planner::keep_needed`]).
    pub uses_functions: Vec<String>,
    /// The C library names in a capability class or the memory list that
    /// its compiled files need and the facts do not show, sorted
    /// ([`crate::planner::keep_built_calls`]).
    pub built_calls: Vec<String>,
    /// The call circle this cluster was cut from; `None` for every other.
    pub cut: Option<CutCircle>,
    /// The file its one file is a part of ([`Unit::cut_from`]).
    pub cut_from: Option<String>,
    /// File-set hash of files + transitive includes.
    pub source_hash: String,
}

/// A call circle that is several units, as one of the clusters cut from it
/// knows it ([`crate::planner::compute_units_in`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutCircle {
    /// Unit ids of the other clusters cut from it, sorted.
    pub with: Vec<String>,
    /// Why it is not one unit.
    pub why: CutReason,
}

/// Why a call circle is not one unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutReason {
    /// Its files are too large together for one question.
    TooLarge {
        /// What they hold, in bytes.
        bytes: u64,
        /// The size they had to stay within (`[plan]
        /// cut_cycles_above_bytes`).
        limit: u64,
    },
    /// The limit would leave it one unit, but the plan already holds its
    /// files in several, and making them one would lose all but one.
    AlreadyApart,
    /// Some of its files are parts of one file cut because it was too large
    /// ([`crate::cut`]).
    PartsOfAFile,
}

impl ComputedUnit {
    /// Whether `file`, as a unit planned before names it, is this unit's
    /// now: one of its files, or the larger file its own is a part of.
    fn holds(&self, file: &str) -> bool {
        self.files.iter().any(|f| f == file) || self.cut_from.as_deref() == Some(file)
    }
}

fn str_array(values: &[String]) -> toml_edit::Value {
    let mut arr = toml_edit::Array::new();
    for v in values {
        arr.push(v.as_str());
    }
    arr.into()
}

/// Map planner-proposed unit ids onto existing plan ids by their files, and
/// rewrite `depends_on` accordingly. Run before [`reconcile`] so that a
/// re-plan updates existing units in place instead of duplicating them under
/// fresh ids.
///
/// An existing id is claimed only by a cluster that has that very id or
/// holds every file of that unit, and by at most one (first, in computed
/// order, wins): when a merged unit is split into several clusters, none of
/// them is that unit any more, so each keeps its fresh planner id.
/// Self-dependencies that a rename would create are dropped; `needs` and the
/// ids of a cut circle are renamed the same way and stay sorted.
pub fn adopt_existing_ids(computed: &mut [ComputedUnit], existing: &Plan) {
    let mut rename: BTreeMap<String, String> = BTreeMap::new();
    let mut claimed: BTreeSet<String> = BTreeSet::new();
    for cu in computed.iter_mut() {
        if let Some(existing_unit) = existing.units.iter().find(|u| {
            !claimed.contains(&u.id)
                && (u.id == cu.id
                    || (!u.files.is_empty() && u.files.iter().all(|f| cu.files.contains(f))))
        }) {
            claimed.insert(existing_unit.id.clone());
            if existing_unit.id != cu.id {
                rename.insert(cu.id.clone(), existing_unit.id.clone());
                cu.id = existing_unit.id.clone();
            }
        }
    }
    let renamed = |ids: &mut Vec<String>| {
        for id in ids.iter_mut() {
            if let Some(new) = rename.get(id) {
                *id = new.clone();
            }
        }
    };
    for cu in computed.iter_mut() {
        let own = cu.id.clone();
        renamed(&mut cu.depends_on);
        cu.depends_on.retain(|d| *d != own);
        cu.depends_on.dedup();
        renamed(&mut cu.needs);
        cu.needs.retain(|d| *d != own);
        cu.needs.sort();
        cu.needs.dedup();
        if let Some(cut) = &mut cu.cut {
            renamed(&mut cut.with);
            cut.with.sort();
        }
    }
}

/// The strings of the list under `key`; empty when there is none.
fn list_in(t: &toml_edit::Table, key: &str) -> Vec<String> {
    t.get(key)
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The string under `key`; empty when there is none.
fn str_in<'t>(t: &'t toml_edit::Table, key: &str) -> &'t str {
    t.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

/// Say, one line each, which call circles this plan cuts apart that the
/// plan before did not, and which it keeps apart though the limit would not
/// cut them (every time: nothing in the plan says it was told before). Drop
/// from `units` every pending piece such a cut
/// replaces: its files are the new pieces' now, and blocking it as if they
/// were gone would leave the person a piece nothing can ever move. A piece
/// no longer computed that names a dropped one (as a dependency) is given
/// the pieces that replaced it, so the plan still loads.
fn cut_circles(
    units: &mut toml_edit::ArrayOfTables,
    computed: &[ComputedUnit],
    changes: &mut Vec<String>,
) {
    let mut said: BTreeSet<&str> = BTreeSet::new();
    for cu in computed {
        let Some(cut) = &cu.cut else { continue };
        if said.contains(cu.id.as_str()) {
            continue;
        }
        // The circle's pieces, in the order they move.
        let circle: Vec<&ComputedUnit> = computed
            .iter()
            .filter(|c| c.id == cu.id || cut.with.contains(&c.id))
            .collect();
        said.extend(circle.iter().map(|c| c.id.as_str()));
        // A piece that is a part of a file cut since has its own line, and
        // makes the circle no other than it was.
        let cut_file = circle.iter().any(|c| c.cut_from.is_some());
        let known = circle.iter().filter(|c| c.cut_from.is_none()).all(|c| {
            let with = c.cut.as_ref().map_or(&[][..], |c| c.with.as_slice());
            units.iter().any(|t| {
                let had = list_in(t, "cut_with");
                str_in(t, "id") == c.id && (had == with || cut_file && !had.is_empty())
            })
        });
        let ids: Vec<&str> = circle.iter().map(|c| c.id.as_str()).collect();
        let ids = ids.join(", ");
        // A unit set aside when this circle was gone: the circle is back,
        // and what is to be done to have the unit back is said.
        let before: Vec<&str> = units
            .iter()
            .filter(|t| blocked_with(t, SET_ASIDE_NOTE))
            .filter(|t| {
                let files = list_in(t, "files");
                files.len() > 1
                    && files
                        .iter()
                        .all(|f| circle.iter().any(|c| c.files.contains(f)))
            })
            .map(|t| str_in(t, "id"))
            .collect();
        let before = before.join(", ");
        match cut.why {
            CutReason::TooLarge { .. } | CutReason::AlreadyApart if known && cut_file => {}
            CutReason::PartsOfAFile => {}
            CutReason::TooLarge { .. } if known => {}
            CutReason::TooLarge { bytes, limit } => {
                let back = if before.is_empty() {
                    String::new()
                } else {
                    format!(
                        ". {before}, set aside when they no longer did, stays set aside; delete \
                         {ids} from plan.toml to have it back as one piece"
                    )
                };
                changes.push(format!(
                    "units {ids}: cut apart. Their files call each other in a circle and hold {} \
                     bytes together, more than one question can carry (the limit is {}; [plan] \
                     cut_cycles_above_bytes in harness.toml changes it){back}",
                    crate::inputs_check::thousands(bytes),
                    crate::inputs_check::thousands(limit)
                ));
            }
            CutReason::AlreadyApart => {
                let back = if before.is_empty() {
                    String::new()
                } else {
                    format!(" ({before}, set aside before, is then that piece again)")
                };
                changes.push(format!(
                    "units {ids}: kept apart. Their files call each other in a circle and would \
                     be one piece under the present limit, but the plan already holds them apart; \
                     delete those units from plan.toml to plan them as one{back}"
                ));
            }
        }
    }
    let mut at = 0;
    while let Some(t) = units.get(at) {
        let id = str_in(t, "id").to_string();
        let files = list_in(t, "files");
        let holders: Vec<&ComputedUnit> = computed
            .iter()
            .filter(|cu| files.iter().any(|f| cu.holds(f)))
            .collect();
        let replaced = str_in(t, "status") == UnitStatus::Pending.as_str()
            && !computed.iter().any(|cu| cu.id == id)
            && holders.len() >= 2
            && holders
                .iter()
                .all(|cu| cu.cut.is_some() || cu.cut_from.is_some());
        if !replaced {
            at += 1;
            continue;
        }
        let mut by: Vec<String> = holders.iter().map(|cu| cu.id.clone()).collect();
        if holders.iter().all(|cu| cu.cut_from.is_some()) {
            // The parts of one file by number, 10 after 9: the pieces are
            // computed in the order they can move in.
            by.sort_by_key(|id| (id.len(), id.clone()));
        }
        changes.push(format!(
            "unit {id}: replaced by {} (cut apart)",
            by.join(", ")
        ));
        // A yes is one piece's, said for what that piece does: it never
        // reaches the pieces cut out of it.
        let allowed = list_in(t, "allowed");
        if !allowed.is_empty() {
            changes.push(format!(
                "unit {id}: the yes it had ({}) was for its C as one piece and went with it. A \
                 piece cut out of it whose C does that stays in C until you allow it too",
                allowed.join(", ")
            ));
        }
        units.remove(at);
        for t in units.iter_mut() {
            if computed.iter().any(|cu| cu.id == str_in(t, "id")) {
                // Its lists are about to be written from the computed ones.
                continue;
            }
            for key in ["depends_on", "needs"] {
                let mut ids = list_in(t, key);
                if ids.contains(&id) {
                    ids.retain(|d| *d != id);
                    ids.extend(by.iter().cloned());
                    ids.sort();
                    ids.dedup();
                    t[key] = toml_edit::value(str_array(&ids));
                }
            }
        }
    }
}

/// Write a unit's `cut_with` (the other pieces of the call circle it was cut
/// from): written when there are any, the key removed when there are none, so
/// a plan with no cut circle stays byte for byte as it was. A cut has its one
/// line for the whole circle ([`cut_circles`]); here a line says that the
/// unit is no longer part of one.
fn cut_with_field(t: &mut toml_edit::Table, cu: &ComputedUnit, changes: &mut Vec<String>) {
    match &cu.cut_from {
        Some(file) => t["cut_from"] = toml_edit::value(file.as_str()),
        None => {
            t.remove("cut_from");
        }
    }
    match &cu.cut {
        Some(cut) => t["cut_with"] = toml_edit::value(str_array(&cut.with)),
        None => {
            if t.remove("cut_with").is_some() {
                changes.push(format!(
                    "unit {}: no longer one of a call circle cut apart",
                    cu.id
                ));
            }
        }
    }
}

/// Write a unit's `not_built` and `build_only` (what the build said about
/// its functions, [`crate::planner::keep_built`]): each is written when
/// non-empty and its key removed when empty, so a plan with neither stays
/// as it was. A value that differs from the plan's gets a change line, and
/// so does a `not_built` that goes back to empty (its functions are in
/// `symbols` again).
fn build_fields(t: &mut toml_edit::Table, cu: &ComputedUnit, changes: &mut Vec<String>) {
    for (key, now) in [("not_built", &cu.not_built), ("build_only", &cu.build_only)] {
        let before = list_in(t, key);
        if now.is_empty() {
            // A function that was left out is in the piece again: said, so
            // its return to `symbols` is never silent.
            if key == "not_built" && !before.is_empty() {
                changes.push(format!(
                    "unit {}: no longer leaves out {}",
                    cu.id,
                    before.join(", ")
                ));
            }
            t.remove(key);
            continue;
        }
        if before != *now {
            changes.push(if key == "not_built" {
                format!(
                    "unit {}: left out {} — in the source, not compiled in this build",
                    cu.id,
                    now.join(", ")
                )
            } else {
                format!(
                    "unit {}: the build's function names differ from the source's ({} the scan \
                     does not know) — nothing left out",
                    cu.id,
                    now.len()
                )
            });
        }
        t[key] = toml_edit::value(str_array(now));
    }
    link_names_field(t, cu, changes);
    variable_fields(t, cu, changes);
}

/// Write a unit's `variables` and `variable_interface` (the exported
/// variables its files define): written when the unit has any, both keys
/// removed when it has none, so a plan without variables stays byte for
/// byte as it was. A change of the names gets a change line in words.
fn variable_fields(t: &mut toml_edit::Table, cu: &ComputedUnit, changes: &mut Vec<String>) {
    let before = list_in(t, "variables");
    if before != cu.variables {
        changes.push(if cu.variables.is_empty() {
            format!(
                "unit {}: no longer owns exported variables ({} before)",
                cu.id,
                before.join(", ")
            )
        } else {
            format!(
                "unit {}: owns the exported variable(s) {} — its Rust must export them too",
                cu.id,
                cu.variables.join(", ")
            )
        });
    }
    if cu.variables.is_empty() {
        t.remove("variables");
        t.remove("variable_interface");
        return;
    }
    t["variables"] = toml_edit::value(str_array(&cu.variables));
    t["variable_interface"] = toml_edit::value(str_array(&cu.variable_interface));
}

/// Write a unit's `needs`, `uses_variables` and `uses_functions` (what its
/// compiled files need that other pieces define,
/// [`crate::planner::keep_needed`]): each written when non-empty and its key
/// removed when empty, so a plan with none stays byte for byte as it was. A
/// list that changed gets a change line in words: these lists decide what a
/// piece's test links and what its Rust may name, so a Plan that changed
/// only them must not read "no changes".
fn needs_fields(t: &mut toml_edit::Table, cu: &ComputedUnit, changes: &mut Vec<String>) {
    for (key, now) in [
        ("needs", &cu.needs),
        ("uses_variables", &cu.uses_variables),
        ("uses_functions", &cu.uses_functions),
        ("built_calls", &cu.built_calls),
    ] {
        let before = list_in(t, key);
        if &before != now {
            changes.push(needs_change_words(cu, key, now));
        }
        if now.is_empty() {
            t.remove(key);
        } else {
            t[key] = toml_edit::value(str_array(now));
        }
    }
}

/// The change line of one of [`needs_fields`]'s lists, in words.
fn needs_change_words(cu: &ComputedUnit, key: &str, now: &[String]) -> String {
    let id = &cu.id;
    let names = now.join(", ");
    match (key, now.is_empty()) {
        ("needs", false) => format!(
            "unit {id}: its C needs a name that {names} define(s) — its test and its Rust are \
             linked with it"
        ),
        ("needs", true) => format!("unit {id}: its C no longer needs another piece linked in"),
        ("uses_variables", false) => format!(
            "unit {id}: its C uses the variable(s) {names} of other pieces — its Rust may name \
             them"
        ),
        ("uses_variables", true) => {
            format!("unit {id}: its C no longer uses a variable of another piece")
        }
        ("built_calls", false) => format!(
            "unit {id}: its compiled C calls {names}, which the scan does not see — what its \
             Rust may use counts them"
        ),
        ("built_calls", true) => format!(
            "unit {id}: its compiled C no longer calls a library function the scan does not see"
        ),
        // Most of a cut circle's are plain calls to its later pieces.
        (_, false) if cu.cut.is_some() => format!(
            "unit {id}: its C uses function(s) of pieces that move after it, or uses them \
             without a call the scan sees ({names}) — its Rust may call them"
        ),
        (_, false) => format!(
            "unit {id}: its C uses function(s) of other pieces without a call the scan sees, \
             through a macro or as a function pointer ({names}) — its Rust may call them"
        ),
        (_, true) => format!(
            "unit {id}: its C no longer uses a function of another piece without a call the \
             scan sees"
        ),
    }
}

/// Write a unit's `link_names` (the functions the build compiles under a
/// prefixed name): written when non-empty, the key removed when empty, so a
/// plan without a rename stays byte for byte as it was. A rename recorded
/// or changed gets a change line in words, and so does one that goes away.
fn link_names_field(t: &mut toml_edit::Table, cu: &ComputedUnit, changes: &mut Vec<String>) {
    let before: BTreeMap<String, String> = t
        .get("link_names")
        .and_then(|v| v.as_table_like())
        .map(|tbl| {
            tbl.iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k.to_string(), v.to_string())))
                .collect()
        })
        .unwrap_or_default();
    if cu.link_names.is_empty() {
        if !before.is_empty() {
            changes.push(format!(
                "unit {}: the build no longer renames its functions",
                cu.id
            ));
        }
        t.remove("link_names");
        return;
    }
    if before != cu.link_names {
        let words = rename_words(&cu.link_names, cu.symbols.len()).map_or_else(
            || format!("gives {} of its functions other names", cu.link_names.len()),
            |w| format!("puts {w}"),
        );
        changes.push(format!("unit {}: this build {words} — recorded", cu.id));
    }
    let mut tbl = toml_edit::InlineTable::new();
    for (source, built) in &cu.link_names {
        tbl.insert(source, built.as_str().into());
    }
    t["link_names"] = toml_edit::value(tbl);
}

/// The comment pass 2 of [`reconcile`] leaves on a `status = "blocked"` it
/// set itself; pass 1 reads it to know the block is the planner's to lift.
const PLANNER_BLOCK_NOTE: &str = "planner: files no longer present in facts";

/// Its twin, for a unit whose files are in the facts but belong to other
/// units now: the call circle that made them one is gone.
const SET_ASIDE_NOTE: &str = "planner: its files are other pieces now";

/// The change line's words for a unit set aside with [`PLANNER_BLOCK_NOTE`].
const SET_ASIDE: &str = "set aside (blocked)";

/// The change line of a unit [`reconcile_to_string`] set aside because the
/// planner makes no piece of its files, without the reason: `harness plan`
/// puts the reason after it.
pub fn set_aside_line(id: &str) -> String {
    format!("unit {id}: {SET_ASIDE}")
}

/// Whether a unit is `blocked` with `note` in the comment beside it.
fn blocked_with(t: &toml_edit::Table, note: &str) -> bool {
    t.get("status").is_some_and(|v| {
        v.as_str() == Some(UnitStatus::Blocked.as_str())
            && v.as_value().is_some_and(|val| {
                val.decor()
                    .suffix()
                    .and_then(|d| d.as_str())
                    .is_some_and(|d| d.contains(note))
            })
    })
}

/// Why a unit no longer computed is set aside, when files of it are in
/// `computed` all the same: the change line's words after its id. `None`
/// when none is (its files are gone from the facts).
fn set_aside_words(files: &[String], computed: &[ComputedUnit]) -> Option<String> {
    let holders: Vec<&ComputedUnit> = computed
        .iter()
        .filter(|cu| files.iter().any(|f| cu.holds(f)))
        .collect();
    if holders.is_empty() {
        return None;
    }
    let ids: Vec<&str> = holders.iter().map(|cu| cu.id.as_str()).collect();
    let ids = ids.join(", ");
    let held = |f: &String| holders.iter().any(|cu| cu.holds(f));
    let why = if holders.iter().any(|cu| cu.cut_from.is_some()) {
        format!("Its C was too large for one question and is cut into parts, now in {ids}")
    } else if !files.iter().all(held) {
        format!("Some of its files are no longer among the program's files; the others are now in {ids}")
    } else if holders.len() == 1 {
        format!("Its files are now part of {ids}")
    } else if holders.iter().all(|cu| cu.files.len() == 1) {
        format!(
            "Its files no longer call each other in a circle, so each is now a piece of its own: \
             {ids}"
        )
    } else {
        format!("Its files no longer all call each other in a circle, so they are now in {ids}")
    };
    Some(format!(
        "set aside (blocked). {why}. The work done on it as one piece stays in its folder and no \
         longer counts"
    ))
}

/// Reconcile plan.toml with planner output (docs/SCHEMAS.md): keyed by unit
/// id (or its files, for a renamed cluster: [`adopt_existing_ids`]);
/// existing units keep `status`, comments, and every field the planner
/// doesn't own; new units append as `pending`; units no longer computed are
/// marked `blocked`, with why in a comment and in the change line, but for a
/// pending one whose call circle was cut apart, which goes: the pieces cut
/// from it replace it. Creates the file if absent. Returns a human-readable
/// change summary.
pub fn reconcile(
    path: &Path,
    target_name: &str,
    computed: &[ComputedUnit],
) -> Result<Vec<String>, Error> {
    let existing_text = if path.exists() {
        Some(std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?)
    } else {
        None
    };
    let (content, changes) =
        reconcile_to_string(path, existing_text.as_deref(), target_name, computed)?;
    crate::ledger::write_atomic(path, content.as_bytes())?;
    Ok(changes)
}

/// [`reconcile`] without the filesystem: takes the current file text (if
/// any), returns the new content and change summary. Callers that must
/// validate the result before persisting (the CLI does — docs/SCHEMAS.md)
/// use this and write only after validation. `path` is for error messages.
pub fn reconcile_to_string(
    path: &Path,
    existing_text: Option<&str>,
    target_name: &str,
    computed: &[ComputedUnit],
) -> Result<(String, Vec<String>), Error> {
    {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for cu in computed {
            if !seen.insert(cu.id.as_str()) {
                return Err(Error::InvalidPlan(format!(
                    "planner produced duplicate unit id `{}` (a split cluster \
                     collided with an existing unit — resolve ids before reconciling)",
                    cu.id
                )));
            }
        }
    }
    let mut doc: toml_edit::DocumentMut = if let Some(text) = existing_text {
        let doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e| Error::parse(path, format!("{e}")))?;
        let version = doc
            .get("schema_version")
            .and_then(|v| v.as_integer())
            .unwrap_or(1) as u64;
        if version > PLAN_SCHEMA_MAX_READ {
            return Err(Error::SchemaTooNew {
                path: path.into(),
                found: version,
                supported: PLAN_SCHEMA_MAX_READ,
            });
        }
        doc
    } else {
        let mut doc = toml_edit::DocumentMut::new();
        doc["schema_version"] = toml_edit::value(PLAN_SCHEMA_VERSION as i64);
        doc["target"] = toml_edit::value(target_name);
        doc
    };

    if doc.get("unit").is_none() {
        doc["unit"] = toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new());
    }
    let mut changes: Vec<String> = Vec::new();

    // A call circle cut apart, first: it explains the lines that follow.
    cut_circles(
        doc["unit"]
            .as_array_of_tables_mut()
            .ok_or_else(|| Error::parse(path, "`unit` is not an array of tables"))?,
        computed,
        &mut changes,
    );

    // Pass 1: update existing units / append new ones.
    for cu in computed {
        let units = doc["unit"]
            .as_array_of_tables_mut()
            .ok_or_else(|| Error::parse(path, "`unit` is not an array of tables"))?;
        let existing = units
            .iter_mut()
            .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(cu.id.as_str()));
        match existing {
            Some(t) => {
                // Planner-owned fields only; status/comments/unknowns untouched
                // — except a block the planner itself set (pass 2's comment
                // marks it): computed again, the unit is pending again. The
                // lz4 run of 2026-11-08: a scanner fix made xxhash's functions
                // public again, and the piece would have stayed blocked for
                // good.
                let back = if blocked_with(t, PLANNER_BLOCK_NOTE) {
                    Some("its files are back in the facts")
                } else if blocked_with(t, SET_ASIDE_NOTE) {
                    Some("its files are one piece again")
                } else {
                    None
                };
                if let Some(why) = back {
                    t["status"] = toml_edit::value("pending");
                    changes.push(format!("unit {}: pending again ({why})", cu.id));
                }
                let old_hash = t.get("source_hash").and_then(|v| v.as_str()).unwrap_or("");
                if old_hash != cu.source_hash {
                    changes.push(format!("unit {}: source changed (hash updated)", cu.id));
                }
                t["files"] = toml_edit::value(str_array(&cu.files));
                t["symbols"] = toml_edit::value(str_array(&cu.symbols));
                // The signatures travel with the symbols: the driver
                // contract shows `interface` as the unit's external
                // functions, so a refresh that dropped a symbol (a helper
                // the scanner now knows is static, the lz4 run of
                // 2026-11-08) must drop its signature too.
                t["interface"] = toml_edit::value(str_array(&cu.interface));
                build_fields(t, cu, &mut changes);
                t["depends_on"] = toml_edit::value(str_array(&cu.depends_on));
                needs_fields(t, cu, &mut changes);
                cut_with_field(t, cu, &mut changes);
                t["source_hash"] = toml_edit::value(cu.source_hash.as_str());
            }
            None => {
                let mut t = toml_edit::Table::new();
                t["id"] = toml_edit::value(cu.id.as_str());
                t["status"] = toml_edit::value("pending");
                t["files"] = toml_edit::value(str_array(&cu.files));
                t["source_hash"] = toml_edit::value(cu.source_hash.as_str());
                t["symbols"] = toml_edit::value(str_array(&cu.symbols));
                t["interface"] = toml_edit::value(str_array(&cu.interface));
                build_fields(&mut t, cu, &mut changes);
                t["depends_on"] = toml_edit::value(str_array(&cu.depends_on));
                // A new unit's one line is "added": its lists are not news.
                needs_fields(&mut t, cu, &mut Vec::new());
                cut_with_field(&mut t, cu, &mut Vec::new());
                t["test_strategy"] = toml_edit::value("");
                t["done_criteria"] = toml_edit::value("");
                changes.push(format!("unit {}: added (pending)", cu.id));
                let units = doc["unit"]
                    .as_array_of_tables_mut()
                    .ok_or_else(|| Error::parse(path, "`unit` is not an array of tables"))?;
                units.push(t);
            }
        }
    }

    // Pass 2: block units the planner no longer computes.
    {
        let units = doc["unit"]
            .as_array_of_tables_mut()
            .ok_or_else(|| Error::parse(path, "`unit` is not an array of tables"))?;
        for t in units.iter_mut() {
            let id = t
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let still = computed.iter().any(|cu| cu.id == id);
            if !still {
                // No longer a part of anything: its file is one piece again,
                // or is cut into fewer. Kept, the line would read as a cut
                // whose record was lost ([`crate::cut::parts_without_a_record`]).
                t.remove("cut_from");
            }
            if !still && t.get("status").and_then(|v| v.as_str()) != Some("blocked") {
                let (note, words) = match set_aside_words(&list_in(t, "files"), computed) {
                    Some(words) => (SET_ASIDE_NOTE, words),
                    None => (
                        PLANNER_BLOCK_NOTE,
                        // Why, and what helps, is said by whoever has the
                        // facts and the tree ([`set_aside_line`]).
                        SET_ASIDE.to_string(),
                    ),
                };
                t["status"] = toml_edit::value("blocked");
                if let Some(v) = t.get_mut("status") {
                    if let Some(item) = v.as_value_mut() {
                        item.decor_mut().set_suffix(format!(" # {note}"));
                    }
                }
                changes.push(format!("unit {id}: {words}"));
            }
        }
    }

    // The version last: it says whether an older harness may read what was
    // just written ([`PLAN_SCHEMA_VERSION_CUT`]). A person's own lines around
    // it stay.
    let holds_parts = doc["unit"]
        .as_array_of_tables()
        .is_some_and(|units| units.iter().any(|t| !str_in(t, "cut_from").is_empty()));
    let wanted = match holds_parts {
        true => PLAN_SCHEMA_VERSION_CUT,
        false => PLAN_SCHEMA_VERSION,
    } as i64;
    let held = doc.get("schema_version").and_then(|v| v.as_integer());
    if held.unwrap_or(PLAN_SCHEMA_VERSION as i64) != wanted {
        let decor = doc
            .get("schema_version")
            .and_then(|v| v.as_value())
            .map(|v| v.decor().clone());
        let mut value = toml_edit::Value::from(wanted);
        if let Some(decor) = decor {
            *value.decor_mut() = decor;
        }
        doc["schema_version"] = toml_edit::Item::Value(value);
    }

    Ok((doc.to_string(), changes))
}

/// Set a unit's status (the `harness verify` writer path). Surgical edit;
/// everything else in the file is preserved.
pub fn set_status(path: &Path, unit_id: &str, status: UnitStatus) -> Result<(), Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| Error::parse(path, format!("{e}")))?;
    let units = doc
        .get_mut("unit")
        .and_then(|i| i.as_array_of_tables_mut())
        .ok_or_else(|| Error::parse(path, "`unit` is not an array of tables"))?;
    let t = units
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(unit_id))
        .ok_or_else(|| Error::UnknownUnit(unit_id.to_string()))?;
    t["status"] = toml_edit::value(status.as_str());
    crate::ledger::write_atomic(path, doc.to_string().as_bytes())
}

/// Record the person's yes to `permission` for a unit (`harness allow`), or
/// take it back when `yes` is false. Returns whether the plan changed.
/// Surgical edit; everything else in the file is preserved, and the key goes
/// when nothing is allowed any more.
pub fn allow(
    path: &Path,
    unit_id: &str,
    permission: crate::allowed::Permission,
    yes: bool,
) -> Result<bool, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    match allow_in(path, &text, unit_id, permission, yes)? {
        Some(new) => crate::ledger::write_atomic(path, new.as_bytes()).map(|()| true),
        None => Ok(false),
    }
}

/// [`allow`] on the plan's text: what it becomes, `None` when it already
/// says so.
fn allow_in(
    path: &Path,
    text: &str,
    unit_id: &str,
    permission: crate::allowed::Permission,
    yes: bool,
) -> Result<Option<String>, Error> {
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| Error::parse(path, format!("{e}")))?;
    let units = doc
        .get_mut("unit")
        .and_then(|i| i.as_array_of_tables_mut())
        .ok_or_else(|| Error::parse(path, "`unit` is not an array of tables"))?;
    let t = units
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(unit_id))
        .ok_or_else(|| Error::UnknownUnit(unit_id.to_string()))?;
    let mut words = list_in(t, "allowed");
    let before = words.clone();
    words.retain(|w| w != permission.word());
    if yes {
        words.push(permission.word().to_string());
        words.sort();
    }
    if words == before {
        return Ok(None);
    }
    if words.is_empty() {
        t.remove("allowed");
    } else {
        t["allowed"] = toml_edit::value(str_array(&words));
    }
    Ok(Some(doc.to_string()))
}

/// A yes this plan holds that was not for its unit's C as it is now
/// ([`yeses_for_other_text`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YesGone {
    /// The unit.
    pub unit: String,
    /// What was allowed.
    pub permission: crate::allowed::Permission,
}

/// `text`, the plan that is about to be at `path`, without the yeses the
/// person said on this computer for another text of a unit's C: a part of a
/// file that was cut again holds other functions now, and nobody was asked
/// about those. With each yes that went, which the caller takes out of this
/// computer's record too ([`crate::adopt::say_yes`]) once the plan is
/// written, and one line for each. A yes of a part whose text the new cut
/// left alone stays, and so does one the plan alone holds: it never counted.
/// Nothing for a unit set aside.
pub fn yeses_for_other_text(
    path: &Path,
    text: String,
    facts: &crate::Facts,
) -> Result<(String, Vec<YesGone>, Vec<String>), Error> {
    use crate::allowed::Earlier;
    let plan = Plan::parse_here(path, &text)?;
    let (mut text, mut gone, mut lines) = (text, Vec::new(), Vec::new());
    for unit in plan
        .units
        .iter()
        .filter(|u| u.status != UnitStatus::Blocked)
    {
        for (permission, earlier) in &unit.said_before {
            let (id, word) = (&unit.id, permission.word());
            if let Some(new) = allow_in(path, &text, id, *permission, false)? {
                text = new;
            }
            let was = match earlier {
                Earlier::OtherText => {
                    "was for its C as it was then, and its C is another now that its file was cut \
                     again"
                }
                Earlier::NoText => {
                    "was recorded before the harness kept which C a yes to a part of a file was \
                     for, so you are asked once more"
                }
            };
            let needed = (crate::allowed::needed(facts, unit).iter()).any(|(p, _)| p == permission);
            let now = match (needed, crate::allowed::in_rust(unit)) {
                (false, _) => "Its C does not do that now",
                (true, false) => "It stays in C until you allow it too",
                (true, true) => {
                    "Its Rust stays in use, and while it does that too it is not checked again \
                     until you allow it"
                }
            };
            lines.push(format!("unit {id}: the yes it had ({word}) {was}. {now}"));
            gone.push(YesGone {
                unit: id.clone(),
                permission: *permission,
            });
        }
    }
    Ok((text, gone, lines))
}

/// The `[unit.oracle]` writer used by `harness bench init` (docs/SCHEMAS.md
/// "M4 additions" writer table): when the unit has NO `oracle` table, create
/// one with `entries` (string or string-list values, in order) and return
/// `true`; an existing table is never touched (`false`). Surgical edit via
/// `toml_edit`; everything else in the file is preserved.
pub fn set_oracle_table_if_absent(
    path: &Path,
    unit_id: &str,
    entries: &[(&str, OracleValue)],
) -> Result<bool, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| Error::parse(path, format!("{e}")))?;
    let units = doc
        .get_mut("unit")
        .and_then(|i| i.as_array_of_tables_mut())
        .ok_or_else(|| Error::parse(path, "`unit` is not an array of tables"))?;
    let t = units
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(unit_id))
        .ok_or_else(|| Error::UnknownUnit(unit_id.to_string()))?;
    if t.contains_key("oracle") {
        return Ok(false);
    }
    let mut table = toml_edit::Table::new();
    for (key, value) in entries {
        let item = match value {
            OracleValue::Str(s) => toml_edit::value(s.as_str()),
            OracleValue::List(items) => {
                let mut array = toml_edit::Array::new();
                for s in items {
                    array.push(s.as_str());
                }
                toml_edit::value(array)
            }
        };
        table.insert(key, item);
    }
    t.insert("oracle", toml_edit::Item::Table(table));
    crate::ledger::write_atomic(path, doc.to_string().as_bytes())?;
    Ok(true)
}

/// A value written by [`set_oracle_table_if_absent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OracleValue {
    /// A string value.
    Str(String),
    /// A list of strings.
    List(Vec<String>),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The declared name is replaced, never a longer name that starts with
    /// it, a type that holds it, or a parameter.
    #[test]
    fn a_signature_takes_the_built_name_of_the_function_it_declares() {
        let sig = "XXH_PUBLIC_API XXH_errorcode XXH32_update (XXH32_state_t* state_in, const \
                   void* input, size_t len)";
        assert_eq!(
            link_signature(sig, "XXH32_update", "LZ4_XXH32_update"),
            "XXH_PUBLIC_API XXH_errorcode LZ4_XXH32_update (XXH32_state_t* state_in, const \
             void* input, size_t len)"
        );
        assert_eq!(
            link_signature(
                "unsigned int XXH32_digest(const XXH32_state_t* s)",
                "XXH32",
                "LZ4_XXH32"
            ),
            "unsigned int XXH32_digest(const XXH32_state_t* s)"
        );
        assert_eq!(
            link_signature("unsigned int XXH32 (const void* p)", "XXH32", "LZ4_XXH32"),
            "unsigned int LZ4_XXH32 (const void* p)"
        );
        assert_eq!(link_signature("XXH32", "XXH32", "LZ4_XXH32"), "LZ4_XXH32");
        assert_eq!(
            link_signature("int f(int XXH32)", "XXH32", "LZ4_XXH32"),
            "int f(int XXH32)"
        );
    }

    /// A hand-edited `link_names` that is not a pair of C names never loads.
    #[test]
    fn link_names_must_be_c_names() {
        let text = |entry: &str| {
            format!(
                "schema_version = 1\n\n[[unit]]\nid = \"u\"\nstatus = \"pending\"\n\
                 symbols = [\"a\"]\nlink_names = {{ {entry} }}\n"
            )
        };
        let path = Path::new("plan.toml");
        let ok = Plan::parse(path, &text("a = \"NS_a\"")).expect("loads");
        assert_eq!(ok.units[0].link_name("a"), "NS_a");
        let err = Plan::parse(path, &text("a = \"NS a</abi>\"")).expect_err("refused");
        assert!(err.to_string().contains("not a pair of C names"), "{err}");
    }

    /// A unit's variables are written with their declarations and a change
    /// line, read back, and removed with both keys when it has none — so a
    /// plan without variables keeps its bytes. A variable that is not a C
    /// name never loads.
    #[test]
    fn reconcile_writes_and_clears_a_units_variables() {
        let path = Path::new("plan.toml");
        let mut cu = ComputedUnit {
            id: "u-buffer".into(),
            files: vec!["src/buffer.c".into()],
            symbols: vec!["buf_init".into()],
            interface: vec!["void buf_init(void)".into()],
            not_built: Vec::new(),
            build_only: Vec::new(),
            link_names: BTreeMap::new(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: Vec::new(),
            needs: Vec::new(),
            uses_variables: Vec::new(),
            uses_functions: Vec::new(),
            built_calls: Vec::new(),
            cut: None,
            cut_from: None,
            source_hash: "blake3:00".into(),
        };
        let (plain, _) = reconcile_to_string(path, None, "t", &[cu.clone()]).unwrap();
        assert!(!plain.contains("variable"), "{plain}");
        cu.variables = vec!["initbuf".into()];
        cu.variable_interface = vec!["unsigned char initbuf[1]".into()];
        let (text, changes) = reconcile_to_string(path, Some(&plain), "t", &[cu.clone()]).unwrap();
        assert_eq!(
            changes,
            ["unit u-buffer: owns the exported variable(s) initbuf — its Rust must export them too"]
        );
        let plan = Plan::parse(path, &text).unwrap();
        assert_eq!(plan.units[0].variables, ["initbuf"]);
        assert_eq!(
            plan.units[0].variable_declarations(),
            [("initbuf", "unsigned char initbuf[1]")]
        );
        assert_eq!(plan.units[0].link_exports(), ["buf_init", "initbuf"]);
        assert_eq!(plan.units[0].symbols, ["buf_init"]);
        cu.variables.clear();
        cu.variable_interface.clear();
        let (back, changes) = reconcile_to_string(path, Some(&text), "t", &[cu]).unwrap();
        assert_eq!(back, plain);
        assert_eq!(
            changes,
            ["unit u-buffer: no longer owns exported variables (initbuf before)"]
        );
        let bad = text.replace("variables = [\"initbuf\"]", "variables = [\"a b\"]");
        let err = Plan::parse(path, &bad).expect_err("refused").to_string();
        assert!(err.contains("is not a C name"), "{err}");
    }

    /// A plan that holds a part of a cut file is written in a version an
    /// older harness refuses (it takes the parts for files that are gone and
    /// would set their pieces aside); without one the version is the old one
    /// again, and the person's own words beside it stay.
    #[test]
    fn a_plan_with_parts_of_a_cut_file_is_one_an_older_harness_refuses() {
        let path = Path::new("plan.toml");
        let mut cu = ComputedUnit {
            id: "u-a-1".into(),
            files: vec!["migration/cut/a.c/a-1.c".into()],
            symbols: vec!["a_get".into()],
            interface: vec!["int a_get(int x)".into()],
            not_built: Vec::new(),
            build_only: Vec::new(),
            link_names: BTreeMap::new(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: Vec::new(),
            needs: Vec::new(),
            uses_variables: Vec::new(),
            uses_functions: Vec::new(),
            built_calls: Vec::new(),
            cut: None,
            cut_from: None,
            source_hash: "blake3:00".into(),
        };
        let (plain, _) = reconcile_to_string(path, None, "t", &[cu.clone()]).unwrap();
        assert!(plain.starts_with("schema_version = 1\n"), "{plain}");
        let own = plain.replacen("version = 1\n", "version = 1 # mine\n", 1);
        cu.cut_from = Some("a.c".into());
        let (cut, _) = reconcile_to_string(path, Some(&own), "t", &[cu.clone()]).unwrap();
        assert!(cut.starts_with("schema_version = 2 # mine\n"), "{cut}");
        assert_eq!(Plan::parse(path, &cut).unwrap().units[0].cut_from, "a.c");
        let (same, _) = reconcile_to_string(path, Some(&cut), "t", &[cu.clone()]).unwrap();
        assert_eq!(same, cut);
        cu.cut_from = None;
        let cu_whole = cu.clone();
        let (back, _) = reconcile_to_string(path, Some(&cut), "t", &[cu]).unwrap();
        assert_eq!(back, own);
        // A part the planner no longer computes is a part of nothing: set
        // aside, it keeps neither the line nor the version.
        let whole = ComputedUnit {
            id: "u-a".into(),
            files: vec!["a.c".into()],
            ..cu_whole
        };
        let (dropped, _) =
            reconcile_to_string(path, Some(&cut), "t", std::slice::from_ref(&whole)).unwrap();
        assert!(
            dropped.starts_with("schema_version = 1 # mine\n"),
            "{dropped}"
        );
        let units = Plan::parse(path, &dropped).unwrap().units;
        assert_eq!(units[0].status, UnitStatus::Blocked);
        assert!(units.iter().all(|u| u.cut_from.is_empty()), "{dropped}");
        // The other way round: a unit someone worked on whose file is cut now
        // is set aside, and is no piece of the program: its parts are.
        let (one, _) = reconcile_to_string(path, None, "t", std::slice::from_ref(&whole)).unwrap();
        let worked = one.replace("status = \"pending\"", "status = \"verified\"");
        let part = |n: usize| ComputedUnit {
            id: format!("u-a-{n}"),
            files: vec![format!("migration/cut/a.c/a-{n}.c")],
            cut_from: Some("a.c".into()),
            ..whole.clone()
        };
        let (apart, said) =
            reconcile_to_string(path, Some(&worked), "t", &[part(1), part(2)]).unwrap();
        assert!(
            said.iter()
                .any(|l| l.contains("is cut into parts, now in u-a-1, u-a-2")),
            "{said:?}"
        );
        let plan = Plan::parse(path, &apart).unwrap();
        let old = plan.unit("u-a").unwrap();
        assert_eq!(old.status, UnitStatus::Blocked);
        assert_eq!(
            crate::program::no_piece(None, &plan, old).map(|n| n.words()),
            Some("its C now belongs to other pieces: u-a-1 and u-a-2".into())
        );
        // One newer still is refused here as well.
        let newer = cut.replacen("version = 2", "version = 3", 1);
        let err = Plan::parse(path, &newer).expect_err("refused").to_string();
        assert!(err.contains("upgrade the harness"), "{err}");
    }

    /// An old plan (no `needs`, no `uses_variables`, no `uses_functions`)
    /// parses with all three empty and is written back byte for byte; the
    /// lists are written when the planner finds them and the keys go again
    /// when it does not. A `uses_variables` or `uses_functions` entry that
    /// is not a C name never loads.
    #[test]
    fn old_plans_keep_their_bytes_and_the_needs_lists_come_and_go() {
        let path = Path::new("plan.toml");
        let old = "schema_version = 1\ntarget = \"t\"\n\n[[unit]]\nid = \"u-a\"\n\
                   status = \"verified\"\nfiles = [\"a.c\"]\nsource_hash = \"blake3:00\"\n\
                   symbols = [\"a_get\"]\ninterface = [\"int a_get(int x)\"]\ndepends_on = []\n\
                   test_strategy = \"\"\ndone_criteria = \"\"\n";
        let plan = Plan::parse(path, old).unwrap();
        assert!(plan.units[0].needs.is_empty());
        assert!(plan.units[0].uses_variables.is_empty());
        assert!(plan.units[0].uses_functions.is_empty());
        let mut cu = ComputedUnit {
            id: "u-a".into(),
            files: vec!["a.c".into()],
            symbols: vec!["a_get".into()],
            interface: vec!["int a_get(int x)".into()],
            not_built: Vec::new(),
            build_only: Vec::new(),
            link_names: BTreeMap::new(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: Vec::new(),
            needs: Vec::new(),
            uses_variables: Vec::new(),
            uses_functions: Vec::new(),
            built_calls: Vec::new(),
            cut: None,
            cut_from: None,
            source_hash: "blake3:00".into(),
        };
        let other = ComputedUnit {
            id: "u-b".into(),
            files: vec!["b.c".into()],
            symbols: vec!["b_use".into()],
            interface: vec!["int b_use(int n)".into()],
            ..cu.clone()
        };
        // A plan written before the two lists, by the planner of the day.
        let (old, _) = reconcile_to_string(path, None, "t", &[cu.clone()]).unwrap();
        let old = old.as_str();
        let (same, changes) = reconcile_to_string(path, Some(old), "t", &[cu.clone()]).unwrap();
        assert_eq!(same, old);
        assert!(changes.is_empty(), "{changes:?}");
        cu.needs = vec!["u-b".into()];
        cu.uses_variables = vec!["shared".into()];
        cu.uses_functions = vec!["_b_scan".into()];
        let (text, said) =
            reconcile_to_string(path, Some(old), "t", &[cu.clone(), other.clone()]).unwrap();
        // A Plan that changed only these lists says so, in words.
        assert_eq!(
            said,
            [
                "unit u-a: its C needs a name that u-b define(s) — its test and its Rust are \
                 linked with it",
                "unit u-a: its C uses the variable(s) shared of other pieces — its Rust may \
                 name them",
                "unit u-a: its C uses function(s) of other pieces without a call the scan \
                 sees, through a macro or as a function pointer (_b_scan) — its Rust may call \
                 them",
                "unit u-b: added (pending)",
            ]
        );
        let (again, said) =
            reconcile_to_string(path, Some(&text), "t", &[cu.clone(), other.clone()]).unwrap();
        assert_eq!(again, text);
        assert!(said.is_empty(), "{said:?}");
        let plan = Plan::parse(path, &text).unwrap();
        assert_eq!(plan.units[0].needs, ["u-b"]);
        assert_eq!(plan.units[0].uses_variables, ["shared"]);
        assert_eq!(plan.units[0].uses_functions, ["_b_scan"]);
        plan.execution_order().unwrap();
        cu.needs.clear();
        cu.uses_variables.clear();
        cu.uses_functions.clear();
        let (back, said) = reconcile_to_string(path, Some(&text), "t", &[cu, other]).unwrap();
        assert_eq!(
            said,
            [
                "unit u-a: its C no longer needs another piece linked in",
                "unit u-a: its C no longer uses a variable of another piece",
                "unit u-a: its C no longer uses a function of another piece without a call the \
                 scan sees",
            ]
        );
        assert!(
            !back.contains("needs")
                && !back.contains("uses_variables")
                && !back.contains("uses_functions"),
            "{back}"
        );
        assert!(back.starts_with(old), "{back}");
        let bad = text.replace(
            "uses_variables = [\"shared\"]",
            "uses_variables = [\"a b\"]",
        );
        let err = Plan::parse(path, &bad).expect_err("refused").to_string();
        assert!(err.contains("uses_variables entry"), "{err}");
        let bad = text.replace(
            "uses_functions = [\"_b_scan\"]",
            "uses_functions = [\"b(\"]",
        );
        let err = Plan::parse(path, &bad).expect_err("refused").to_string();
        assert!(err.contains("uses_functions entry"), "{err}");
    }

    /// `built_calls` (what a piece's compiled C calls that the scan does not
    /// see): absent from an old plan, which reads and is written back byte
    /// for byte; written when found, with a change line in words; gone again
    /// when empty. An entry that is not a C name never loads.
    #[test]
    fn built_calls_come_and_go_and_an_old_plan_keeps_its_bytes() {
        let path = Path::new("plan.toml");
        let mut cu = ComputedUnit {
            id: "u-pool".into(),
            files: vec!["pool.c".into()],
            symbols: vec!["POOL_create".into()],
            interface: vec!["POOL_ctx* POOL_create(size_t n)".into()],
            not_built: Vec::new(),
            build_only: Vec::new(),
            link_names: BTreeMap::new(),
            variables: Vec::new(),
            variable_interface: Vec::new(),
            depends_on: Vec::new(),
            needs: Vec::new(),
            uses_variables: Vec::new(),
            uses_functions: Vec::new(),
            built_calls: Vec::new(),
            cut: None,
            cut_from: None,
            source_hash: "blake3:00".into(),
        };
        let (old, _) = reconcile_to_string(path, None, "t", &[cu.clone()]).unwrap();
        assert!(!old.contains("built_calls"), "{old}");
        assert!(Plan::parse(path, &old).unwrap().units[0]
            .built_calls
            .is_empty());
        let (same, said) = reconcile_to_string(path, Some(&old), "t", &[cu.clone()]).unwrap();
        assert_eq!(same, old);
        assert!(said.is_empty(), "{said:?}");
        cu.built_calls = vec!["calloc".into(), "pthread_create".into()];
        let (text, said) = reconcile_to_string(path, Some(&old), "t", &[cu.clone()]).unwrap();
        assert_eq!(
            said,
            ["unit u-pool: its compiled C calls calloc, pthread_create, which the scan does not \
              see — what its Rust may use counts them"]
        );
        assert!(
            text.contains("built_calls = [\"calloc\", \"pthread_create\"]"),
            "{text}"
        );
        assert_eq!(
            Plan::parse(path, &text).unwrap().units[0].built_calls,
            ["calloc", "pthread_create"]
        );
        let (again, said) = reconcile_to_string(path, Some(&text), "t", &[cu.clone()]).unwrap();
        assert_eq!(again, text);
        assert!(said.is_empty(), "{said:?}");
        let bad = text.replace("\"calloc\"", "\"call oc\"");
        let err = Plan::parse(path, &bad).expect_err("refused").to_string();
        assert!(err.contains("built_calls entry"), "{err}");
        cu.built_calls.clear();
        let (back, said) = reconcile_to_string(path, Some(&text), "t", &[cu]).unwrap();
        assert_eq!(
            said,
            ["unit u-pool: its compiled C no longer calls a library function the scan does not see"]
        );
        assert_eq!(back, old);
    }

    /// The words of a rename, for the change line and the piece card.
    #[test]
    fn a_rename_reads_in_words() {
        let map: BTreeMap<String, String> = [("XXH32", "LZ4_XXH32"), ("XXH64", "LZ4_XXH64")]
            .into_iter()
            .map(|(s, b)| (s.to_string(), b.to_string()))
            .collect();
        assert_eq!(
            rename_words(&map, 2).as_deref(),
            Some("LZ4_ in front of its 2 function names (XXH32 is built as LZ4_XXH32)")
        );
        let mut odd = map.clone();
        odd.insert("b".into(), "other".into());
        assert_eq!(link_prefix(&odd), None);
        assert_eq!(rename_words(&odd, 3), None);
    }
}
