//! The pieces a piece calls, as the program stands
//! (docs/BEYOND-LEAVES-DESIGN.md §1, §4): which units a unit's builds link
//! (what it calls and what it needs, [`transitive`]) and which it may call
//! ([`callees`]), in the plan's execution order; whether each one is linked
//! as its accepted Rust or as its C; and the digest a verdict records for
//! it, so that a changed callee makes its callers' verdicts out of date.
//!
//! Pure filesystem reads and hashing — never a subprocess — so `state
//! status`, the cockpit and the oracle compute the same list. The oracle
//! (`harness_oracle::deps`) builds the Rust ones and falls back to their C
//! when a crate does not build.

use crate::config::TargetContext;
use crate::error::Error;
use crate::facts::Facts;
use crate::hash;
use crate::ledger::Ledger;
use crate::plan::{Plan, Unit, UnitStatus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The digest recorded for an input that cannot be read: never equal to a
/// real digest, so it always reads as changed.
pub const UNREADABLE: &str = "blake3:unreadable";

/// How a dependency was linked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DependencyKind {
    /// Its C files (`replaces`, else its `.c` files).
    C,
    /// Its accepted Rust: the staticlib of its unit crate.
    Rust,
}

/// One piece a unit calls, as a build linked it: the verdict's and the
/// driver-validation record's `dependencies` entries (docs/SCHEMAS.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependency {
    /// The unit id of the piece.
    pub unit: String,
    /// `c` or `rust`.
    pub kind: DependencyKind,
    /// `c`: the file-set hash of its C files and what they include (as a
    /// verdict's `unit_source`); `rust`: its unit crate's digest (as a
    /// verdict's `rust_crate`) — sources, not the staticlib's bytes, so the
    /// record is the same on every machine and `state status` can compare it
    /// without building anything.
    pub digest: String,
}

/// Which form of each callee a build links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stand {
    /// The program as it stands: an accepted callee's Rust, else its C
    /// (verify's builds).
    AsItStands,
    /// Every callee's C (driver validation, which holds a test program to
    /// the ORIGINAL C program).
    OriginalC,
}

/// Every unit a build of `unit` links (docs/BEYOND-LEAVES-DESIGN.md, "a
/// piece's test links everything the piece needs"): starting from its
/// `depends_on` and `needs`, each member's own `depends_on` and `needs`
/// followed in turn, in the plan's execution order (leaves first, ties by
/// id). `unit` itself and any unit holding `main` are never in the list,
/// nor followed through: what calls back into the unit is answered by the
/// unit, as in the program. Terminates on cycles (`needs` may form them).
/// Empty — and the plan never read — when both lists are empty. An id the
/// plan does not hold is an invalid plan.
///
/// What the unit's Rust may CALL is narrower: [`callees`].
pub fn transitive<'p>(plan: &'p Plan, unit: &Unit) -> Result<Vec<&'p Unit>, Error> {
    if unit.depends_on.is_empty() && unit.needs.is_empty() {
        // Nothing to follow: no table made for it.
        return Ok(Vec::new());
    }
    closure(&Lookup::new(plan), unit, true)
}

/// [`transitive`] through a [`Lookup`] made once for a reading of every
/// piece: the same list, without walking the plan for each piece.
pub fn transitive_in<'p>(lookup: &Lookup<'p>, unit: &Unit) -> Result<Vec<&'p Unit>, Error> {
    closure(lookup, unit, true)
}

/// One file's include names, `(name, quoted)`, as
/// [`crate::sources::names_on_disk`] reads them.
type IncludeNames = Vec<(String, bool)>;

/// One reading of a plan, for a caller that asks something of every piece
/// (`state status`, the cockpit): each id found through one table made
/// once, the execution order worked out once, and for each piece its
/// accepted crate ([`linked_crate`]) looked for and its digest
/// ([`c_digest`], [`rust_digest`]) hashed once however many pieces link it;
/// for a file-list target, its include rule ([`crate::sources::Resolver`])
/// made once and each file's include names read once
/// ([`Lookup::unit_closure`]); the facts' files indexed once
/// ([`Lookup::include_closure`]); and each source file hashed once
/// ([`Lookup::file_set_hash_on_disk`]), however many pieces read it.
/// The plan is never changed and never re-read: a fresh read of the plan
/// takes a new `Lookup`. What it keeps is of one moment, so it lives as
/// long as one reading, under one target, one ledger and one facts.
pub struct Lookup<'p> {
    plan: &'p Plan,
    /// The target's include rule, made on first use: `None` for a folder
    /// target or one whose rule refuses (as [`crate::sources::unit_closure`]
    /// reads it).
    resolver: std::cell::OnceCell<Option<crate::sources::Resolver>>,
    /// Each file's include names ([`crate::sources::names_on_disk`]) by its
    /// root-relative path.
    names: std::cell::RefCell<std::collections::HashMap<String, Option<IncludeNames>>>,
    /// The facts' files, each path to its includes, made on first use.
    facts_files: std::cell::OnceCell<std::collections::HashMap<String, Vec<String>>>,
    /// Each file's [`hash::file_hash`] by its path, as read this reading.
    hashes: std::cell::RefCell<std::collections::HashMap<PathBuf, String>>,
    /// Each id to its unit: the first with that id, as [`Plan::unit`].
    by_id: std::collections::HashMap<&'p str, &'p Unit>,
    /// [`Plan::execution_order`] with each id's place in it, `None` when it
    /// fails (asked again then, for its error).
    order: std::cell::OnceCell<Option<Order<'p>>>,
    /// [`linked_crate`] by unit id.
    linked: std::cell::RefCell<std::collections::HashMap<String, Option<PathBuf>>>,
    /// [`c_digest`] by unit id.
    c_digests: std::cell::RefCell<std::collections::HashMap<String, String>>,
    /// Whether each cut file is still the one its record knew, by path
    /// ([`Lookup::stands_whole`]).
    whole: std::cell::RefCell<std::collections::HashMap<String, bool>>,
    /// What is wrong with the parts of each cut file, by path
    /// ([`Lookup::parts_now`]).
    parts: std::cell::RefCell<std::collections::HashMap<String, Option<crate::cut::PartsNow>>>,
    /// [`rust_digest`] by crate folder.
    rust_digests: std::cell::RefCell<std::collections::HashMap<PathBuf, String>>,
    /// Whether a scan would record what the facts hold
    /// ([`Lookup::scan_is_current`]).
    scan_current: std::cell::OnceCell<bool>,
    /// What leads to a thread ([`crate::threads::ToThreads`]), found on
    /// first use.
    to_threads: std::cell::OnceCell<crate::threads::ToThreads>,
}

impl<'p> Lookup<'p> {
    /// The look-ups of `plan`.
    pub fn new(plan: &'p Plan) -> Lookup<'p> {
        let mut by_id = std::collections::HashMap::with_capacity(plan.units.len());
        for u in &plan.units {
            by_id.entry(u.id.as_str()).or_insert(u);
        }
        Lookup {
            plan,
            resolver: std::cell::OnceCell::new(),
            names: Default::default(),
            facts_files: std::cell::OnceCell::new(),
            hashes: Default::default(),
            by_id,
            order: std::cell::OnceCell::new(),
            linked: Default::default(),
            c_digests: Default::default(),
            whole: Default::default(),
            parts: Default::default(),
            rust_digests: Default::default(),
            scan_current: std::cell::OnceCell::new(),
            to_threads: std::cell::OnceCell::new(),
        }
    }

    /// The plan read.
    pub fn plan(&self) -> &'p Plan {
        self.plan
    }

    /// What of the plan's pieces leads to a thread, by `facts`, worked out
    /// once.
    pub(crate) fn to_threads(&self, facts: &Facts) -> &crate::threads::ToThreads {
        self.to_threads
            .get_or_init(|| crate::threads::ToThreads::of(facts, self.plan))
    }

    /// `ctx`'s include rule, made once: what
    /// [`crate::sources::Resolver::of`] gives, `None` for a folder target
    /// or when it refuses.
    pub fn resolver(&self, ctx: &TargetContext) -> Option<&crate::sources::Resolver> {
        self.resolver
            .get_or_init(|| crate::sources::Resolver::of(ctx).ok().flatten())
            .as_ref()
    }

    /// [`crate::sources::unit_closure`] of `start`, with the rule made once
    /// and each file's include names read once for the whole reading.
    pub fn unit_closure(
        &self,
        ctx: &TargetContext,
        facts: &Facts,
        start: &[String],
    ) -> Vec<String> {
        let resolver = self.resolver(ctx);
        let mut names_of = |rel: &str| -> Option<Vec<(String, bool)>> {
            if let Some(names) = self.names.borrow().get(rel) {
                return names.clone();
            }
            let root = resolver.map(|r| r.root())?;
            let names = crate::sources::names_on_disk(root, rel);
            self.names
                .borrow_mut()
                .insert(rel.to_string(), names.clone());
            names
        };
        let recorded = self.include_closure(facts, start);
        match resolver {
            Some(resolver) => resolver.closure_from(recorded, start, &mut names_of),
            None => recorded,
        }
    }

    /// [`Facts::include_closure`] of `start`, through a table of the facts'
    /// files made once for the reading (the first record of a path wins,
    /// as there).
    pub fn include_closure(&self, facts: &Facts, start: &[String]) -> Vec<String> {
        let by_path = self.facts_files.get_or_init(|| {
            let mut by_path = std::collections::HashMap::with_capacity(facts.files.len());
            for f in &facts.files {
                by_path
                    .entry(f.path.clone())
                    .or_insert_with(|| f.includes.clone());
            }
            by_path
        });
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut stack: Vec<String> = start.to_vec();
        while let Some(p) = stack.pop() {
            if !seen.insert(p.clone()) {
                continue;
            }
            if let Some(includes) = by_path.get(p.as_str()) {
                stack.extend(includes.iter().cloned());
            }
        }
        seen.into_iter().collect()
    }

    /// [`hash::file_hash`] of `path`, each file hashed once for the
    /// reading (a file that cannot be read is tried again, for its error).
    pub fn file_hash(&self, path: &std::path::Path) -> Result<String, Error> {
        if let Some(h) = self.hashes.borrow().get(path) {
            return Ok(h.clone());
        }
        let h = hash::file_hash(path)?;
        self.hashes
            .borrow_mut()
            .insert(path.to_path_buf(), h.clone());
        Ok(h)
    }

    /// [`hash::file_set_hash_on_disk`], each file hashed once for the
    /// reading ([`Lookup::file_hash`]): the same digest, the same error.
    pub fn file_set_hash_on_disk(
        &self,
        root: &std::path::Path,
        paths: &[String],
    ) -> Result<String, Error> {
        let mut pairs = Vec::with_capacity(paths.len());
        for p in paths {
            pairs.push((p.clone(), self.file_hash(&root.join(p))?));
        }
        Ok(hash::file_set_hash(&pairs))
    }

    /// [`Plan::unit`], from the table.
    pub fn unit(&self, id: &str) -> Result<&'p Unit, Error> {
        self.by_id
            .get(id)
            .copied()
            .ok_or_else(|| Error::UnknownUnit(id.to_string()))
    }

    /// [`Plan::execution_order`], worked out once; a plan whose order
    /// cannot be worked out gives the same error each time.
    pub fn execution_order(&self) -> Result<Vec<&'p Unit>, Error> {
        Ok(self.order()?.units.clone())
    }

    /// The order and each id's place in it, worked out once.
    fn order(&self) -> Result<&Order<'p>, Error> {
        let order = self.order.get_or_init(|| {
            self.plan.execution_order().ok().map(|units| Order {
                place: units
                    .iter()
                    .enumerate()
                    .map(|(i, u)| (u.id.as_str(), i))
                    .collect(),
                units,
            })
        });
        match order {
            Some(order) => Ok(order),
            None => {
                Err(self.plan.execution_order().err().unwrap_or_else(|| {
                    Error::Invariant("internal: the plan's order changed".into())
                }))
            }
        }
    }

    /// The units of `ids` in the execution order: what filtering the order
    /// down to `ids` gives, without a walk of the whole order.
    fn in_order(&self, ids: &BTreeSet<&str>) -> Result<Vec<&'p Unit>, Error> {
        let order = self.order()?;
        let mut places: Vec<usize> = ids
            .iter()
            .filter_map(|id| order.place.get(id).copied())
            .collect();
        places.sort_unstable();
        Ok(places.into_iter().map(|i| order.units[i]).collect())
    }

    /// [`linked_crate`] of `dep`, looked for once.
    pub fn linked_crate(&self, ledger: &Ledger, dep: &Unit) -> Option<PathBuf> {
        if let Some(found) = self.linked.borrow().get(&dep.id) {
            return found.clone();
        }
        let found = linked_crate(ledger, dep);
        self.linked
            .borrow_mut()
            .insert(dep.id.clone(), found.clone());
        found
    }

    /// [`c_digest`] of `dep`, hashed once.
    pub fn c_digest(&self, ctx: &TargetContext, facts: &Facts, dep: &Unit) -> String {
        if let Some(d) = self.c_digests.borrow().get(&dep.id) {
            return d.clone();
        }
        // As [`c_digest`], through the reading's include rule.
        let closure = self.unit_closure(ctx, facts, &c_files(dep));
        let d = self
            .file_set_hash_on_disk(&ctx.root, &closure)
            .unwrap_or_else(|_| UNREADABLE.into());
        self.c_digests
            .borrow_mut()
            .insert(dep.id.clone(), d.clone());
        d
    }

    /// Whether what was judged with `cut`'s file whole was judged with the
    /// program as it is today: the file and what it includes, read from disk
    /// now, have the digest the record holds, and the parts are as the
    /// harness wrote them.
    pub fn stands_whole(
        &self,
        ctx: &TargetContext,
        facts: &Facts,
        cut: &crate::cut::CutFile,
    ) -> bool {
        if cut.whole.is_empty() {
            return false;
        }
        if let Some(known) = self.whole.borrow().get(&cut.file) {
            return *known;
        }
        let whole = crate::cut::uncut(ctx);
        let files = [cut.file.clone()];
        let closure = crate::sources::unit_closure(&whole, facts, &files);
        let stands = hash::file_set_hash_on_disk(&ctx.root, &closure)
            .is_ok_and(|now| now == cut.whole)
            && crate::cut::intact(&ctx.root, cut);
        self.whole.borrow_mut().insert(cut.file.clone(), stands);
        stands
    }

    /// What is wrong with the parts the harness cut `file` into, worked out
    /// once; `None` when they are still the file's.
    pub(crate) fn parts_now(
        &self,
        ctx: &TargetContext,
        file: &str,
    ) -> Option<crate::cut::PartsNow> {
        if let Some(known) = self.parts.borrow().get(file) {
            return *known;
        }
        let now = crate::cut::parts_of_file_now(ctx, file);
        self.parts.borrow_mut().insert(file.to_string(), now);
        now
    }

    /// Whether a scan would record what `facts` hold
    /// ([`crate::features::since_scan`]), asked once.
    pub(crate) fn scan_is_current(&self, ctx: &TargetContext, facts: &Facts) -> bool {
        *self
            .scan_current
            .get_or_init(|| crate::features::since_scan(ctx, facts).is_empty())
    }

    /// [`rust_digest`] of `crate_dir`, hashed once.
    pub fn rust_digest(&self, ctx: &TargetContext, crate_dir: &std::path::Path) -> String {
        if let Some(d) = self.rust_digests.borrow().get(crate_dir) {
            return d.clone();
        }
        let d = rust_digest(ctx, crate_dir);
        self.rust_digests
            .borrow_mut()
            .insert(crate_dir.to_path_buf(), d.clone());
        d
    }
}

/// Every unit `unit` calls, transitively — its `depends_on` followed
/// through each member's `depends_on` only — in the plan's execution
/// order. `unit` itself is never in the list. What its Rust may call and
/// declare ([`symbols`]); never widened by `needs`.
pub fn callees<'p>(plan: &'p Plan, unit: &Unit) -> Result<Vec<&'p Unit>, Error> {
    if unit.depends_on.is_empty() {
        // Nothing to follow: no table made for it.
        return Ok(Vec::new());
    }
    closure(&Lookup::new(plan), unit, false)
}

/// [`transitive`] (`with_needs`) or [`callees`].
fn closure<'p>(plan: &Lookup<'p>, unit: &Unit, with_needs: bool) -> Result<Vec<&'p Unit>, Error> {
    /// A unit's outgoing ids, each with the words of its kind.
    fn edges(u: &Unit, with_needs: bool) -> impl Iterator<Item = (&str, &'static str)> {
        let needs: &[String] = if with_needs { &u.needs } else { &[] };
        u.depends_on
            .iter()
            .map(|d| (d.as_str(), "depends on"))
            .chain(needs.iter().map(|d| (d.as_str(), "needs")))
    }
    let mut wanted: BTreeSet<&str> = BTreeSet::new();
    let mut stack: Vec<(&str, &str)> = edges(unit, with_needs).collect();
    while let Some((id, how)) = stack.pop() {
        if id == unit.id || wanted.contains(id) {
            continue;
        }
        let dep = plan.unit(id).map_err(|_| {
            Error::InvalidPlan(format!("unit `{}` {how} unknown unit `{id}`", unit.id))
        })?;
        if with_needs && dep.holds_main() {
            continue;
        }
        wanted.insert(id);
        stack.extend(edges(dep, with_needs));
    }
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    plan.in_order(&wanted)
}

/// A plan's execution order, and each id's place in it.
struct Order<'p> {
    units: Vec<&'p Unit>,
    place: std::collections::HashMap<&'p str, usize>,
}

/// The plan `unit`'s dependencies are read from: `None` for a unit that
/// neither depends on nor needs anything (the plan is then never read).
pub fn plan_for(ledger: &Ledger, unit: &Unit) -> Result<Option<Plan>, Error> {
    if unit.depends_on.is_empty() && unit.needs.is_empty() {
        return Ok(None);
    }
    Plan::load(&ledger.plan_path()).map(Some)
}

/// The C files linked for `dep` when its C is linked: its `replaces`
/// entries, else the `.c` files it owns (a pending unit with no
/// `[unit.oracle]` yet).
pub fn c_files(dep: &Unit) -> Vec<String> {
    let replaces = dep.oracle_param_list("replaces");
    if !replaces.is_empty() {
        return replaces;
    }
    dep.files
        .iter()
        .filter(|f| f.ends_with(".c"))
        .cloned()
        .collect()
}

/// `dep`'s accepted Rust: its unit crate folder when its status is
/// `verified` or `merged` and the folder exists. Whether the crate builds
/// is the oracle's to find out.
pub fn accepted_crate(ledger: &Ledger, dep: &Unit) -> Option<PathBuf> {
    if !matches!(dep.status, UnitStatus::Verified | UnitStatus::Merged) {
        return None;
    }
    let name = dep.oracle_param_str("rust_crate")?;
    let dir = ledger.unit_dir(&dep.id).join(name);
    dir.is_dir().then_some(dir)
}

/// `dep`'s accepted Rust as a mixed build links it in place of its C
/// ([`accepted_crate`]): never for the piece holding `main`, whose crate is
/// the program itself — every build that judges the other pieces keeps the
/// C `main` (DECISIONS 2026-12-13, "The program's start in Rust: the
/// design", 5).
pub fn linked_crate(ledger: &Ledger, dep: &Unit) -> Option<PathBuf> {
    if dep.holds_main() {
        return None;
    }
    accepted_crate(ledger, dep)
}

/// The `c` digest of `dep`: the file-set hash of its C files and their
/// include closure, [`UNREADABLE`] when a file cannot be read.
pub fn c_digest(ctx: &TargetContext, facts: &Facts, dep: &Unit) -> String {
    let closure = crate::sources::unit_closure(ctx, facts, &c_files(dep));
    hash::file_set_hash_on_disk(&ctx.root, &closure).unwrap_or_else(|_| UNREADABLE.into())
}

/// The `rust` digest of a crate folder ([`hash::unit_crate_file_set_hash`]),
/// [`UNREADABLE`] when it cannot be read.
pub fn rust_digest(ctx: &TargetContext, crate_dir: &std::path::Path) -> String {
    hash::unit_crate_file_set_hash(&ctx.root, crate_dir).unwrap_or_else(|_| UNREADABLE.into())
}

/// The dependencies of `unit` as `stand` links them today, from the files
/// on disk: what a build made now would record (assuming every accepted
/// crate builds). The piece holding `main`, judged as the program
/// ([`crate::program::is_program_unit`]), depends on every other accepted
/// piece's Rust ([`crate::program::pieces`]): its verdict goes out of date
/// when any of them changes.
pub fn now(
    ctx: &TargetContext,
    facts: &Facts,
    plan: &Plan,
    unit: &Unit,
    stand: Stand,
) -> Result<Vec<Dependency>, Error> {
    now_in(ctx, facts, &Lookup::new(plan), unit, stand)
}

/// [`now`] through a [`Lookup`] made once for a reading of every piece:
/// the same list, each digest hashed once for the whole reading.
pub fn now_in(
    ctx: &TargetContext,
    facts: &Facts,
    lookup: &Lookup<'_>,
    unit: &Unit,
    stand: Stand,
) -> Result<Vec<Dependency>, Error> {
    let ledger = Ledger::of(ctx);
    if stand == Stand::AsItStands && crate::program::is_program_unit(unit) {
        return Ok(crate::program::pieces(&ledger, lookup.plan(), unit)?
            .into_iter()
            .map(|piece| Dependency {
                digest: lookup.rust_digest(ctx, &piece.crate_dir),
                unit: piece.unit,
                kind: DependencyKind::Rust,
            })
            .collect());
    }
    Ok(transitive_in(lookup, unit)?
        .into_iter()
        .map(|dep| one_now(ctx, facts, lookup, &ledger, dep, stand))
        .collect())
}

/// One piece as `stand` links it today.
fn one_now(
    ctx: &TargetContext,
    facts: &Facts,
    lookup: &Lookup<'_>,
    ledger: &Ledger,
    dep: &Unit,
    stand: Stand,
) -> Dependency {
    match (stand, lookup.linked_crate(ledger, dep)) {
        (Stand::AsItStands, Some(dir)) => Dependency {
            unit: dep.id.clone(),
            kind: DependencyKind::Rust,
            digest: lookup.rust_digest(ctx, &dir),
        },
        _ => Dependency {
            unit: dep.id.clone(),
            kind: DependencyKind::C,
            digest: lookup.c_digest(ctx, facts, dep),
        },
    }
}

/// Today's list ([`now_or_none_in`]) to hold a recorded one against: the
/// recorded one itself when all that changed is that a file it was linked
/// with whole was cut into parts since ([`crate::cut`]). The parts were
/// proven to be the same program as the file, so what was judged with the
/// file was judged with its parts, as long as the file is still that one:
/// one edited since is no longer what anything was judged with.
pub fn as_recorded(
    ctx: &TargetContext,
    facts: &Facts,
    lookup: &Lookup<'_>,
    unit: &Unit,
    stand: Stand,
    recorded: &[Dependency],
) -> Option<Vec<Dependency>> {
    let now = now_or_none_in(ctx, facts, lookup, unit, stand)?;
    Some(
        if only_a_cut_since(ctx, facts, lookup, stand, &now, recorded) {
            recorded.to_vec()
        } else {
            now
        },
    )
}

/// Whether all that sets `recorded` apart from `now`, today's list, is that
/// a file was cut into parts since ([`as_recorded`]).
pub fn only_a_cut_since(
    ctx: &TargetContext,
    facts: &Facts,
    lookup: &Lookup<'_>,
    stand: Stand,
    now: &[Dependency],
    recorded: &[Dependency],
) -> bool {
    if now == recorded || crate::cut::parts(ctx).next().is_none() {
        return false;
    }
    let Ok(cuts) = crate::cut::read(&ctx.ledger) else {
        return false;
    };
    let cuts: Vec<_> = cuts
        .files
        .into_iter()
        .filter(|cut| lookup.stands_whole(ctx, facts, cut))
        .collect();
    let ledger = Ledger::of(ctx);
    let digest_now = |id: &str| {
        let dep = lookup.unit(id).ok()?;
        Some(one_now(ctx, facts, lookup, &ledger, dep, stand))
    };
    crate::cut::stands(&cuts, lookup.plan(), recorded, now, &digest_now)
}

/// The pieces that differ between today's list `now` and `recorded`, each
/// once, as a line names them: by unit id, today's order first, then any
/// the plan no longer holds. A file cut into parts since `recorded` was
/// made ([`crate::cut`]) is no other program: while it is the file it was,
/// its parts are named only where Rust took their place, and once it
/// changed it is named as what it is, `src/big.c now cut into u-big-1 to
/// u-big-3`. When every part of a file differs, one entry says so: `all 3
/// parts of src/big.c`.
pub fn changed_since(
    ctx: &TargetContext,
    facts: &Facts,
    lookup: &Lookup<'_>,
    stand: Stand,
    now: Option<&[Dependency]>,
    recorded: &[Dependency],
) -> Vec<String> {
    let mut ids = crate::status::changed(now, recorded);
    let (Some(now), true) = (now, crate::cut::parts(ctx).next().is_some()) else {
        return ids;
    };
    let cuts = crate::cut::read(&ctx.ledger).unwrap_or_default().files;
    let ledger = Ledger::of(ctx);
    let mut same: BTreeSet<&str> = BTreeSet::new();
    for cut in &cuts {
        let judged_whole = recorded
            .iter()
            .any(|d| d.kind == DependencyKind::C && d.unit == cut.piece && d.digest == cut.whole);
        if judged_whole && lookup.stands_whole(ctx, facts, cut) {
            same.insert(cut.piece.as_str());
            same.extend((crate::cut::pieces(lookup.plan(), cut).iter()).map(|u| u.id.as_str()));
        }
    }
    if !same.is_empty() {
        ids.retain(|id| match now.iter().find(|d| d.unit == *id) {
            Some(today) => !(same.contains(id.as_str()) && today.kind == DependencyKind::C),
            // What the file alone needed is no longer linked for every part.
            None => {
                !same.contains(id.as_str())
                    && lookup.unit(id).map_or(true, |dep| {
                        !recorded.contains(&one_now(ctx, facts, lookup, &ledger, dep, stand))
                    })
            }
        });
    }
    // The parts of a file that `recorded` knew whole, as the piece `u-big`
    // of `u-big-2`, are named by the file, and that piece with them.
    let was_whole = |part: &str| {
        recorded.iter().map(|d| d.unit.as_str()).find(|whole| {
            lookup.unit(whole).is_err()
                && (part.strip_prefix(whole).and_then(|n| n.strip_prefix('-')))
                    .is_some_and(|n| n.parse::<usize>().is_ok())
        })
    };
    let cut_from = |id: &str| {
        let unit = lookup.unit(id).ok()?;
        let new = !unit.cut_from.is_empty() && !same.contains(id) && was_whole(id).is_some();
        new.then_some(unit.cut_from.as_str())
    };
    let gone: BTreeSet<&str> = (ids.iter())
        .filter(|id| cut_from(id).is_some())
        .filter_map(|id| was_whole(id))
        .collect();
    // How many parts the file of `id` has, when each of them differs.
    let all_parts = |id: &str| {
        let file = lookup.unit(id).ok()?.cut_from.as_str();
        let mut parts = (lookup.plan().units.iter()).filter(|u| u.cut_from == file);
        let count = parts.clone().count();
        let all = !file.is_empty() && count > 1 && parts.all(|u| ids.contains(&u.id));
        all.then_some((file, count))
    };
    let mut out: Vec<String> = Vec::new();
    let mut said: BTreeSet<&str> = BTreeSet::new();
    for id in &ids {
        let Some(file) = cut_from(id) else {
            match all_parts(id) {
                Some((file, count)) if said.insert(file) => out.push(format!(
                    "all {count} parts of {}",
                    crate::text::safe_line(file)
                )),
                Some(_) => {}
                None if gone.contains(id.as_str()) => {}
                None => out.push(id.clone()),
            }
            continue;
        };
        if said.insert(file) {
            out.push(format!(
                "{} now cut into {}",
                crate::text::safe_line(file),
                crate::cut::span(lookup.plan(), file)
            ));
        }
    }
    out
}

/// [`now`] for a unit whose plan may not be readable: `None` when it cannot
/// be computed (a missing or broken plan, an unknown dependency) — a
/// recorded list then never reads as current.
pub fn now_or_none(
    ctx: &TargetContext,
    facts: &Facts,
    unit: &Unit,
    stand: Stand,
) -> Option<Vec<Dependency>> {
    if crate::program::is_program_unit(unit) {
        let plan = Plan::load(&Ledger::of(ctx).plan_path()).ok()?;
        return now(ctx, facts, &plan, unit, stand).ok();
    }
    match plan_for(&Ledger::of(ctx), unit) {
        Ok(None) => Some(Vec::new()),
        Ok(Some(plan)) => now(ctx, facts, &plan, unit, stand).ok(),
        Err(_) => None,
    }
}

/// [`now_or_none`] for a caller that already holds the plan, read once for
/// every piece (`lookup`): the plan file is not read again. `None` when the
/// list cannot be computed (an unknown dependency, a plan whose order
/// cannot be worked out), as there.
pub fn now_or_none_in(
    ctx: &TargetContext,
    facts: &Facts,
    lookup: &Lookup<'_>,
    unit: &Unit,
    stand: Stand,
) -> Option<Vec<Dependency>> {
    now_in(ctx, facts, lookup, unit, stand).ok()
}

/// The symbols of every unit `unit` depends on, transitively
/// ([`callees`]: never a unit reached only through `needs`), as the
/// linker names them ([`Unit::link_symbols`]): what its Rust may declare in
/// an `extern "C"` block and import (docs/BEYOND-LEAVES-DESIGN.md §3).
/// Sorted, without duplicates.
pub fn symbols(plan: &Plan, unit: &Unit) -> Result<Vec<String>, Error> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for dep in callees(plan, unit)? {
        out.extend(dep.link_symbols());
    }
    Ok(out.into_iter().collect())
}

/// What a unit's Rust may name of the rest of the program
/// (docs/BEYOND-LEAVES-DESIGN.md, "a piece's Rust may name what its C
/// names"): the one answer the capabilities check, the source rule and the
/// request for the Rust all read, so they cannot drift apart. Link names,
/// as the compiled objects spell them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nameable {
    /// The functions it may declare in a foreign block and call (or pass as
    /// function pointers): every function of the pieces it calls
    /// ([`symbols`]) and its `uses_functions`. Sorted, without duplicates.
    pub functions: Vec<String>,
    /// The variables of other pieces it may declare as foreign statics and
    /// use, never define: its `uses_variables`. Sorted, without duplicates.
    pub variables: Vec<String>,
}

/// [`Nameable`] for `unit`. `plan` is `None` only for a unit that depends on
/// nothing (no plan is read for it, [`plan_for`]): its own lists are then
/// the whole answer.
pub fn nameable(plan: Option<&Plan>, unit: &Unit) -> Result<Nameable, Error> {
    let mut functions: BTreeSet<String> = BTreeSet::new();
    match plan {
        Some(plan) => functions.extend(symbols(plan, unit)?),
        None if !unit.depends_on.is_empty() => {
            return Err(Error::Invariant(format!(
                "internal: what `{}`'s Rust may name was asked without the plan",
                unit.id
            )))
        }
        None => {}
    }
    functions.extend(unit.uses_functions.iter().cloned());
    let variables: BTreeSet<String> = unit.uses_variables.iter().cloned().collect();
    Ok(Nameable {
        functions: functions.into_iter().collect(),
        variables: variables.into_iter().collect(),
    })
}

/// The first piece, `unit` itself or one it depends on (in execution
/// order), whose build defines function names the harness could not match
/// to its source's (`build_only`: a rename the plan step could not
/// explain). No question about `unit` is posed while one exists: the model
/// would be told names the link does not have (the lz4 run of 2026-11-27).
pub fn unfollowed_names<'p>(plan: &'p Plan, unit: &'p Unit) -> Result<Option<&'p Unit>, Error> {
    if !unit.build_only.is_empty() {
        return Ok(Some(unit));
    }
    Ok(callees(plan, unit)?
        .into_iter()
        .find(|dep| !dep.build_only.is_empty()))
}

/// The refusal for [`unfollowed_names`]: one plain sentence naming the
/// piece, for `harness migrate` and `harness gen-driver`.
pub fn unfollowed_names_refusal(unit: &Unit, blocked_by: &Unit) -> Error {
    let n = blocked_by.build_only.len();
    let names = if n == 1 { "name" } else { "names" };
    let which = if blocked_by.id == unit.id {
        format!("{}'s build", unit.id)
    } else {
        format!("{} calls {}, whose build", unit.id, blocked_by.id)
    };
    Error::InvalidPlan(format!(
        "{which} gives its functions names the harness cannot follow yet ({n} {names} the \
         source does not have), so no question is posed"
    ))
}

/// Every renamed function of the plan, source name to built name
/// (each unit's `link_names`): what the import rule needs to know a built
/// name as the program's own.
pub fn program_link_names(plan: &Plan) -> std::collections::BTreeMap<String, String> {
    plan.units
        .iter()
        .flat_map(|u| u.link_names.iter())
        .map(|(s, b)| (s.clone(), b.clone()))
        .collect()
}

impl Unit {
    /// The unit defines the program's `main` (its plan symbols name it):
    /// no test program can call it (docs/BEYOND-LEAVES-DESIGN.md §1), so it
    /// moves last and is judged as the whole program ([`crate::program`]).
    pub fn holds_main(&self) -> bool {
        self.symbols.iter().any(|s| s == "main")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(text: &str) -> Plan {
        Plan::parse(std::path::Path::new("plan.toml"), text).expect("plan parses")
    }

    fn unit_block(id: &str, deps: &[&str]) -> String {
        let deps: Vec<String> = deps.iter().map(|d| format!("{d:?}")).collect();
        format!(
            "[[unit]]\nid = \"{id}\"\nstatus = \"pending\"\nfiles = [\"src/{id}.c\"]\n\
             symbols = [\"{id}_fn\"]\ndepends_on = [{}]\n\n",
            deps.join(", ")
        )
    }

    fn ids(units: &[&Unit]) -> Vec<String> {
        units.iter().map(|u| u.id.clone()).collect()
    }

    #[test]
    fn a_chain_is_transitive_in_execution_order() {
        // c calls b calls a; listed out of order in the file.
        let p = plan(&format!(
            "schema_version = 1\n\n{}{}{}",
            unit_block("c", &["b"]),
            unit_block("a", &[]),
            unit_block("b", &["a"]),
        ));
        let c = p.unit("c").expect("c");
        assert_eq!(ids(&transitive(&p, c).expect("deps")), ["a", "b"]);
        let b = p.unit("b").expect("b");
        assert_eq!(ids(&transitive(&p, b).expect("deps")), ["a"]);
        let a = p.unit("a").expect("a");
        assert!(transitive(&p, a).expect("deps").is_empty());
        assert_eq!(symbols(&p, c).expect("symbols"), ["a_fn", "b_fn"]);
    }

    #[test]
    fn a_diamond_lists_each_piece_once() {
        // top calls left and right; both call base.
        let p = plan(&format!(
            "schema_version = 1\n\n{}{}{}{}",
            unit_block("top", &["left", "right"]),
            unit_block("right", &["base"]),
            unit_block("left", &["base"]),
            unit_block("base", &[]),
        ));
        let top = p.unit("top").expect("top");
        assert_eq!(
            ids(&transitive(&p, top).expect("deps")),
            ["base", "left", "right"]
        );
    }

    /// The closure as it was worked out before [`Lookup`]: each id found by
    /// a walk of the plan, the whole order filtered. Kept here to hold the
    /// look-up to the same answers.
    fn closure_by_walking<'p>(
        plan: &'p Plan,
        unit: &Unit,
        with_needs: bool,
    ) -> Result<Vec<&'p Unit>, Error> {
        let mut wanted: BTreeSet<&str> = BTreeSet::new();
        let edges = |u: &'p Unit| -> Vec<(&'p str, &'static str)> {
            let needs: &[String] = if with_needs { &u.needs } else { &[] };
            u.depends_on
                .iter()
                .map(|d| (d.as_str(), "depends on"))
                .chain(needs.iter().map(|d| (d.as_str(), "needs")))
                .collect()
        };
        let mut stack: Vec<(String, &str)> = {
            let needs: &[String] = if with_needs { &unit.needs } else { &[] };
            unit.depends_on
                .iter()
                .map(|d| (d.clone(), "depends on"))
                .chain(needs.iter().map(|d| (d.clone(), "needs")))
                .collect()
        };
        while let Some((id, how)) = stack.pop() {
            if id == unit.id || wanted.contains(id.as_str()) {
                continue;
            }
            let dep = plan.unit(&id).map_err(|_| {
                Error::InvalidPlan(format!("unit `{}` {how} unknown unit `{id}`", unit.id))
            })?;
            if with_needs && dep.holds_main() {
                continue;
            }
            wanted.insert(dep.id.as_str());
            stack.extend(edges(dep).into_iter().map(|(d, h)| (d.to_string(), h)));
        }
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        Ok(plan
            .execution_order()?
            .into_iter()
            .filter(|u| wanted.contains(u.id.as_str()))
            .collect())
    }

    /// One [`Lookup`] for a whole reading gives what each piece's own walk
    /// of the plan gives — lists, order and errors alike — on a made-up
    /// plan of chains and joins, on one with a `needs` cycle and `main`,
    /// on one whose order has a cycle and one naming an unknown piece.
    #[test]
    fn a_lookup_gives_what_walking_the_plan_gives() {
        let block = |id: &str, deps: &[&str], needs: &[&str], symbols: &[&str]| {
            let q = |l: &[&str]| {
                l.iter()
                    .map(|d| format!("{d:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            format!(
                "[[unit]]\nid = \"{id}\"\nstatus = \"pending\"\nsymbols = [{}]\n\
                 depends_on = [{}]\nneeds = [{}]\n\n",
                q(symbols),
                q(deps),
                q(needs)
            )
        };
        // Sixty pieces, listed backwards: each calls the one before, every
        // fifth also one ten back, every seventh needs one further on.
        let mut many = String::from("schema_version = 1\n\n");
        for i in (0..60).rev() {
            let id = format!("p{i:02}");
            let mut deps: Vec<String> = Vec::new();
            if i > 0 {
                deps.push(format!("p{:02}", i - 1));
            }
            if i % 5 == 0 && i >= 10 {
                deps.push(format!("p{:02}", i - 10));
            }
            let needs: Vec<String> = if i % 7 == 0 && i + 3 < 60 {
                vec![format!("p{:02}", i + 3)]
            } else {
                Vec::new()
            };
            let d: Vec<&str> = deps.iter().map(String::as_str).collect();
            let n: Vec<&str> = needs.iter().map(String::as_str).collect();
            many.push_str(&block(&id, &d, &n, &[&format!("{id}_fn")]));
        }
        let plans = [
            many,
            format!(
                "schema_version = 1\n\n{}{}{}{}",
                block("a", &[], &["b", "m"], &["a_fn"]),
                block("b", &["a"], &[], &["b_fn"]),
                block("c", &["b"], &[], &["c_fn"]),
                block("m", &["c"], &["a"], &["main"]),
            ),
            format!(
                "schema_version = 1\n\n{}{}{}",
                block("a", &["b"], &[], &["a_fn"]),
                block("b", &["a"], &[], &["b_fn"]),
                block("c", &[], &[], &["c_fn"]),
            ),
            format!(
                "schema_version = 1\n\n{}{}",
                block("a", &["nowhere"], &[], &["a_fn"]),
                block("b", &["a"], &[], &["b_fn"]),
            ),
        ];
        let shown = |r: Result<Vec<&Unit>, Error>| match r {
            Ok(units) => Ok(ids(&units)),
            Err(e) => Err(e.to_string()),
        };
        for text in &plans {
            let p = plan(text);
            let lookup = Lookup::new(&p);
            assert_eq!(shown(lookup.execution_order()), shown(p.execution_order()));
            for u in &p.units {
                for with_needs in [true, false] {
                    assert_eq!(
                        shown(closure(&lookup, u, with_needs)),
                        shown(closure_by_walking(&p, u, with_needs)),
                        "{} (needs: {with_needs})",
                        u.id
                    );
                }
                assert_eq!(shown(transitive_in(&lookup, u)), shown(transitive(&p, u)));
            }
        }
    }

    #[test]
    fn an_unknown_dependency_is_an_invalid_plan() {
        let p = plan(&format!("schema_version = 1\n\n{}", unit_block("a", &[])));
        let mut stray = p.unit("a").expect("a").clone();
        stray.id = "z".into();
        stray.depends_on = vec!["nowhere".into()];
        let err = transitive(&p, &stray).expect_err("refused");
        assert!(err.to_string().contains("unknown unit `nowhere`"), "{err}");
    }

    #[test]
    fn c_files_are_the_replaces_else_the_units_c() {
        let p = plan(
            "schema_version = 1\n\n[[unit]]\nid = \"a\"\nstatus = \"pending\"\n\
             files = [\"src/a.c\", \"src/a.h\"]\n\n[[unit]]\nid = \"b\"\nstatus = \"pending\"\n\
             files = [\"src/b.c\"]\n\n[unit.oracle]\nkind = \"c-abi-differential\"\n\
             replaces = [\"src/b_impl.c\"]\n",
        );
        assert_eq!(c_files(p.unit("a").expect("a")), ["src/a.c"]);
        assert_eq!(c_files(p.unit("b").expect("b")), ["src/b_impl.c"]);
    }

    #[test]
    fn the_piece_holding_main_is_known_by_its_symbols() {
        let p = plan(
            "schema_version = 1\n\n[[unit]]\nid = \"tool\"\nstatus = \"pending\"\n\
             symbols = [\"usage\", \"main\"]\n\n[[unit]]\nid = \"lib\"\nstatus = \"pending\"\n\
             symbols = [\"mainly\"]\n",
        );
        assert!(p.unit("tool").expect("tool").holds_main());
        assert!(!p.unit("lib").expect("lib").holds_main());
    }

    /// A callee whose build renames its functions: the caller may declare
    /// the built names, never the source's; the plan's symbols stay the
    /// source's.
    #[test]
    fn a_caller_may_declare_its_callees_built_names() {
        let p = plan(
            "schema_version = 1\n\n[[unit]]\nid = \"frame\"\nstatus = \"pending\"\n\
             symbols = [\"F_go\"]\ndepends_on = [\"xx\"]\n\n[[unit]]\nid = \"xx\"\n\
             status = \"pending\"\nsymbols = [\"XXH32\", \"XXH_plain\"]\n\
             link_names = { XXH32 = \"LZ4_XXH32\" }\n",
        );
        let frame = p.unit("frame").expect("frame");
        assert_eq!(
            symbols(&p, frame).expect("symbols"),
            ["LZ4_XXH32", "XXH_plain"]
        );
        assert_eq!(p.unit("xx").expect("xx").symbols, ["XXH32", "XXH_plain"]);
        assert_eq!(
            program_link_names(&p).get("XXH32").map(String::as_str),
            Some("LZ4_XXH32")
        );
    }

    /// No question is posed about a piece whose build has names the plan
    /// step could not explain, nor about one that calls such a piece.
    #[test]
    fn a_build_with_unfollowed_names_is_found_on_the_piece_and_its_callers() {
        let p = plan(
            "schema_version = 1\n\n[[unit]]\nid = \"top\"\nstatus = \"pending\"\n\
             depends_on = [\"frame\"]\n\n[[unit]]\nid = \"frame\"\nstatus = \"pending\"\n\
             depends_on = [\"xx\"]\n\n[[unit]]\nid = \"xx\"\nstatus = \"pending\"\n\
             symbols = [\"XXH32\"]\nbuild_only = [\"NS_XXH32\", \"NS_other\"]\n\n\
             [[unit]]\nid = \"alone\"\nstatus = \"pending\"\n",
        );
        let xx = p.unit("xx").expect("xx");
        let top = p.unit("top").expect("top");
        assert_eq!(
            unfollowed_names(&p, xx).expect("read").map(|u| &u.id),
            Some(&xx.id)
        );
        assert_eq!(
            unfollowed_names(&p, top).expect("read").map(|u| &u.id),
            Some(&xx.id)
        );
        assert!(unfollowed_names(&p, p.unit("alone").expect("alone"))
            .expect("read")
            .is_none());
        assert_eq!(
            unfollowed_names_refusal(top, xx).to_string(),
            "invalid plan: top calls xx, whose build gives its functions names the harness \
             cannot follow yet (2 names the source does not have), so no question is posed"
        );
        assert!(unfollowed_names_refusal(xx, xx)
            .to_string()
            .contains("xx's build gives its functions names"));
    }

    /// What is linked follows `depends_on` and `needs`, through each
    /// member's both lists, in execution order; never the unit itself,
    /// never the unit holding `main`; a cycle through `needs` terminates.
    /// What may be called follows `depends_on` alone.
    #[test]
    fn the_link_set_follows_needs_and_the_callable_set_does_not() {
        let block = |id: &str, deps: &[&str], needs: &[&str], symbols: &[&str]| {
            let q = |l: &[&str]| {
                l.iter()
                    .map(|d| format!("{d:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            format!(
                "[[unit]]\nid = \"{id}\"\nstatus = \"pending\"\nsymbols = [{}]\n\
                 depends_on = [{}]\nneeds = [{}]\n\n",
                q(symbols),
                q(deps),
                q(needs)
            )
        };
        let p = plan(&format!(
            "schema_version = 1\n\n{}{}{}{}{}{}",
            // a reads b's variable, b calls a: a cycle through `needs`.
            block("a", &[], &["b", "m"], &["a_fn"]),
            block("b", &["a"], &[], &["b_fn"]),
            block("c", &["b"], &[], &["c_fn"]),
            block("d", &[], &["b"], &["d_fn"]),
            block("e", &[], &["m"], &["e_fn"]),
            block("m", &["c"], &["a"], &["main"]),
        ));
        p.execution_order().expect("a needs cycle is a valid plan");
        let link = |id: &str| ids(&transitive(&p, p.unit(id).expect(id)).expect("link"));
        let call = |id: &str| ids(&callees(&p, p.unit(id).expect(id)).expect("calls"));
        assert_eq!(link("a"), ["b"]);
        assert_eq!(link("b"), ["a"]);
        assert_eq!(link("c"), ["a", "b"]);
        assert_eq!(link("d"), ["a", "b"]);
        assert!(link("e").is_empty());
        assert_eq!(link("m"), ["a", "b", "c"]);
        assert!(call("a").is_empty());
        assert!(call("d").is_empty());
        assert_eq!(call("c"), ["a", "b"]);
        // What may be called is unchanged by `needs`.
        assert!(symbols(&p, p.unit("d").expect("d"))
            .expect("syms")
            .is_empty());
        assert!(symbols(&p, p.unit("a").expect("a"))
            .expect("syms")
            .is_empty());
        assert_eq!(
            symbols(&p, p.unit("c").expect("c")).expect("syms"),
            ["a_fn", "b_fn"]
        );
        // Deterministic: the same list every time.
        assert_eq!(link("d"), link("d"));
    }

    /// `plan_for` reads the plan for a unit that only needs, and a
    /// `needs` naming no unit is an invalid plan.
    #[test]
    fn a_unit_that_only_needs_reads_the_plan_and_an_unknown_need_is_refused() {
        let p = plan(
            "schema_version = 1\n\n[[unit]]\nid = \"a\"\nstatus = \"pending\"\n\
             needs = [\"ghost\"]\n",
        );
        let err = p.execution_order().expect_err("refused").to_string();
        assert!(err.contains("unit `a` needs unknown unit `ghost`"), "{err}");
        let err = transitive(&p, p.unit("a").expect("a"))
            .expect_err("refused")
            .to_string();
        assert!(err.contains("unit `a` needs unknown unit `ghost`"), "{err}");
        let dir = std::env::temp_dir().join(format!("ruharness-deps-needs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let ledger = Ledger::at(&dir, dir.join("migration"));
        // No plan on disk: a unit with `needs` tries to read it.
        assert!(plan_for(&ledger, p.unit("a").expect("a")).is_err());
        let mut alone = p.unit("a").expect("a").clone();
        alone.needs.clear();
        assert!(plan_for(&ledger, &alone).expect("none").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a unit's Rust may name: the functions of the pieces it calls
    /// and its `uses_functions` (one sorted list), its `uses_variables`
    /// apart; never a function of a piece it only needs. Without a plan,
    /// a unit that calls nothing gets its own lists.
    #[test]
    fn what_the_rust_may_name_is_one_answer() {
        let p = plan(
            "schema_version = 1\n\n[[unit]]\nid = \"a\"\nstatus = \"pending\"\n\
             symbols = [\"a_get\"]\ndepends_on = [\"c\"]\nneeds = [\"b\"]\n\
             uses_variables = [\"shared\"]\nuses_functions = [\"b_scan\"]\n\n\
             [[unit]]\nid = \"b\"\nstatus = \"pending\"\n\
             symbols = [\"b_scan\", \"b_other\"]\nvariables = [\"shared\"]\n\n\
             [[unit]]\nid = \"c\"\nstatus = \"pending\"\nsymbols = [\"c_fn\"]\n\
             link_names = { c_fn = \"NS_c_fn\" }\n",
        );
        let a = p.unit("a").expect("a");
        let got = nameable(Some(&p), a).expect("nameable");
        assert_eq!(got.functions, ["NS_c_fn", "b_scan"]);
        assert_eq!(got.variables, ["shared"]);
        let mut alone = a.clone();
        alone.depends_on.clear();
        let got = nameable(None, &alone).expect("own lists");
        assert_eq!(got.functions, ["b_scan"]);
        assert_eq!(got.variables, ["shared"]);
        assert!(nameable(None, a).is_err());
        let b = p.unit("b").expect("b");
        assert_eq!(nameable(Some(&p), b).expect("none"), Nameable::default());
    }

    #[test]
    fn dependency_records_serialize_in_lowercase() {
        let d = Dependency {
            unit: "u-a".into(),
            kind: DependencyKind::Rust,
            digest: "blake3:00".into(),
        };
        assert_eq!(
            serde_json::to_string(&d).expect("json"),
            r#"{"unit":"u-a","kind":"rust","digest":"blake3:00"}"#
        );
    }
}
