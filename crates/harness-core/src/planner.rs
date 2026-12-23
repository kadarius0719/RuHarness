//! The deterministic planner (M1): cluster files into migration units,
//! collapse dependency cycles, and propose a topological order. A plain
//! function rather than a trait until a second strategy exists (recorded in
//! DECISIONS.md). LLM refinement and the human approval gate operate on the
//! reconciled plan.toml, never here.

use crate::error::Error;
use crate::facts::Facts;
use crate::hash;
use crate::plan::{ComputedUnit, CutCircle, CutReason, Plan, UnitStatus};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Compute unit clusters from facts.
///
/// M1 granularity: one unit per source file that defines at least one public
/// symbol (C's natural translation unit); files in a mutual dependency cycle
/// merge into one unit. Header-defined internal symbols (e.g. static inline
/// functions) belong to no unit — their source still counts toward every
/// consuming unit's `source_hash` via the include closure.
///
/// Deterministic: identical facts yield identical clusters, ids, and order.
/// Never cuts a call circle, however large: that needs the files' sizes,
/// which facts do not hold ([`compute_units_in`]).
///
/// Each unit's `source_hash` covers the facts' include closure: right for a
/// folder target. `harness plan` calls [`compute_units_in`], which hashes a
/// file-list target's compile closure instead.
pub fn compute_units(facts: &Facts) -> Result<Vec<ComputedUnit>, Error> {
    compute_units_with(facts, &mut |files| facts.include_closure(files), None)
}

/// [`compute_units`] for the target `ctx`: each unit's `source_hash`
/// covers the files its compile reads ([`crate::sources::unit_closure`];
/// the 2026-10-08 triage, decision 11), so for a file-list target a header
/// an ambiguous include lands on is hashed too. A folder target's hashes
/// are [`compute_units`]'s, byte for byte.
///
/// Files that call each other in a circle are one unit only while their
/// sizes on disk add up to at most the target's `[plan]
/// cut_cycles_above_bytes`; a larger circle is cut, each file a unit of its
/// own ([`Cutting`]). `existing` is the plan as it stands: a circle someone
/// already worked on as one unit stays one, whatever its size, and one the
/// plan holds in several units stays apart, whatever the limit.
pub fn compute_units_in(
    ctx: &crate::TargetContext,
    facts: &Facts,
    existing: Option<&Plan>,
) -> Result<Vec<ComputedUnit>, Error> {
    let size_of = |rel: &str| -> Option<u64> {
        std::fs::metadata(ctx.root.join(rel))
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    };
    let cutting = Cutting {
        limit: ctx
            .config
            .cut_cycles_above_bytes()
            .map_err(Error::InvalidPlan)?,
        size_of: &size_of,
        is_part: &|rel| crate::cut::part_at(ctx, rel).is_some(),
        units: existing.map(held_units).unwrap_or_default(),
    };
    let mut units = compute_units_reading(ctx, facts, &cutting)?;
    for unit in &mut units {
        if let [file] = unit.files.as_slice() {
            unit.cut_from = crate::cut::part_at(ctx, file).map(|p| p.original.clone());
        }
    }
    Ok(units)
}

/// [`compute_units_in`] once it is known how a circle is cut: each unit's
/// files read by the target's include rule.
fn compute_units_reading(
    ctx: &crate::TargetContext,
    facts: &Facts,
    cutting: &Cutting<'_>,
) -> Result<Vec<ComputedUnit>, Error> {
    let Ok(Some(resolver)) = crate::sources::Resolver::of(ctx) else {
        return compute_units_with(
            facts,
            &mut |files| facts.include_closure(files),
            Some(cutting),
        );
    };
    let root = resolver.root().to_path_buf();
    // Each file's include names read once for every unit.
    let mut names: BTreeMap<String, Option<Vec<(String, bool)>>> = BTreeMap::new();
    compute_units_with(
        facts,
        &mut |files| {
            resolver.closure_with(facts, files, &mut |rel| {
                names
                    .entry(rel.to_string())
                    .or_insert_with(|| crate::sources::names_on_disk(&root, rel))
                    .clone()
            })
        },
        Some(cutting),
    )
}

/// The plan `harness plan` would write now ([`plan_in_memory`]).
#[derive(Debug)]
pub struct Planned {
    /// The plan on disk, when there is one.
    pub before: Option<Plan>,
    /// The plan it would become.
    pub plan: Plan,
    /// Its text.
    pub content: String,
    /// One line per change.
    pub changes: Vec<String>,
    /// The yeses that go with it ([`crate::plan::yeses_for_other_text`]).
    pub yeses_gone: Vec<crate::plan::YesGone>,
    /// How many units the C makes.
    pub units: usize,
    /// What the project map said of the C the plan is made from.
    pub map: MapRead,
}

/// What the project map gave a plan ([`built_symbols_in`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapRead {
    /// Read, but for these C files, whose size is not the one it was made
    /// with: the scan alone spoke of them.
    Read(BTreeSet<String>),
    /// There is none: planned from the scan alone.
    Missing,
    /// It could not be read (why, in a sentence): planned from the scan alone.
    Unread(String),
}

/// The plan of `ctx`'s target from its `facts`, which must be up to date, and
/// from the plan on disk: all `harness plan` does but cutting files that are
/// too large, which builds, and writing. Nothing is written. It reads the
/// project map and every file the pieces are made of.
pub fn plan_in_memory(ctx: &crate::TargetContext, facts: &Facts) -> Result<Planned, Error> {
    // The compiler has the last word on a unit's functions when it clearly
    // agrees with the scan: the project map (under the project root, which
    // `ctx.root` is for a mapped tool too) says what each file's object
    // defines. No map: plan from the scan alone, silently.
    // It is the authority on the names of a unit's exported variables too,
    // on what a unit's objects need that other units define, and on which C
    // file compiles the functions a header defines.
    let (built, map) = match built_symbols_in(ctx) {
        Ok(Some(built)) => {
            let changed = built.changed.clone();
            (Some(built), MapRead::Read(changed))
        }
        Ok(None) => (None, MapRead::Missing),
        Err(why) => (None, MapRead::Unread(why)),
    };
    // The plan as it stands: a call circle already worked on as one piece
    // stays one.
    let path = crate::ledger::Ledger::of(ctx).plan_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(Error::io(&path, e)),
    };
    let before = match &text {
        Some(text) => Some(Plan::parse_here(&path, text)?),
        None => None,
    };
    let mut computed = match &built {
        Some(built) => {
            let placed = header_functions(facts, &built.functions);
            let planning = placing_header_functions(facts, &placed);
            compute_units_in(ctx, &planning, before.as_ref())?
        }
        None => compute_units_in(ctx, facts, before.as_ref())?,
    };
    if let Some(built) = &built {
        keep_built(&mut computed, &built.functions);
        keep_built_variables(&mut computed, &built.variables, facts);
        keep_needed(&mut computed, built, facts);
        keep_built_calls(&mut computed, built, facts);
    }
    if let Some(before) = &before {
        crate::plan::adopt_existing_ids(&mut computed, before);
    }
    let (content, mut changes) = crate::plan::reconcile_to_string(
        &path,
        text.as_deref(),
        &ctx.config.target.name,
        &computed,
    )?;
    let (content, yeses_gone, lines) = crate::plan::yeses_for_other_text(&path, content, facts)?;
    changes.extend(lines);
    Ok(Planned {
        before,
        plan: Plan::parse(&path, &content)?,
        content,
        changes,
        yeses_gone,
        units: computed.len(),
        map,
    })
}

/// A unit the plan holds, as the cutting of circles sees it.
struct Held<'a> {
    files: BTreeSet<&'a str>,
    /// Someone worked on it: its status is not `pending`.
    worked_on: bool,
}

/// The units of `plan` that hold their files. Not one a re-plan set aside
/// because its circle was gone: it is `blocked`, and its files are those of
/// units added after it. It holds them again once those are deleted.
fn held_units(plan: &Plan) -> Vec<Held<'_>> {
    plan.units
        .iter()
        .enumerate()
        .filter(|(i, u)| {
            u.status != UnitStatus::Blocked
                || !plan.units[i + 1..]
                    .iter()
                    .any(|later| later.files.iter().any(|f| u.files.contains(f)))
        })
        .map(|(_, u)| Held {
            files: u.files.iter().map(String::as_str).collect(),
            worked_on: u.status != UnitStatus::Pending,
        })
        .collect()
}

/// When a call circle is cut into its files. A piece is one question to a
/// model, and a circle of large files is more than one question can carry
/// (zstd's compress library, 2026-12-19: six files, 596,933 bytes). Nothing
/// but the order needs the circle whole: pieces are linked together, so
/// they may call each other in both directions.
struct Cutting<'a> {
    /// The most bytes a circle left whole may hold; `0` = never cut.
    limit: u64,
    /// A file's size in bytes, by its path in the facts; `None` when it
    /// cannot be told.
    size_of: &'a dyn Fn(&str) -> Option<u64>,
    /// Whether a file is a part the harness cut a larger one into
    /// ([`crate::cut`]).
    is_part: &'a dyn Fn(&str) -> bool,
    /// The units the plan holds ([`held_units`]).
    units: Vec<Held<'a>>,
}

/// How a circle is cut: the files of each piece, and why.
struct Parts<'a> {
    parts: Vec<Vec<&'a str>>,
    why: CutReason,
}

impl Cutting<'_> {
    /// The pieces `circle` is cut into; `None` when it stays one.
    ///
    /// The plan holds its files in two units or more: they stay apart,
    /// whatever the limit, or the units but one would be lost (someone
    /// raised the limit after a cut, or the C now closes a circle through
    /// pieces that were apart). Else the limit decides, and it cuts only
    /// when every size is known and nobody worked on the circle as one unit.
    ///
    /// Each file is a piece of its own, but the files of a unit someone
    /// worked on stay together, and so do those of any unit when the limit
    /// alone would not cut the circle.
    ///
    /// The parts of a file cut because it was too large are always apart,
    /// whatever the limit: made one piece, they would be that file again.
    fn cuts<'f>(&self, circle: &[&'f str]) -> Option<Parts<'f>> {
        if circle.len() < 2 {
            return None;
        }
        let bytes = circle.iter().try_fold(0u64, |sum, f| {
            (self.size_of)(f).map(|n| sum.saturating_add(n))
        });
        let too_large = bytes.filter(|b| self.limit != 0 && *b > self.limit);
        let holder = |f: &str| self.units.iter().position(|u| u.files.contains(f));
        let holders: BTreeSet<usize> = circle.iter().filter_map(|f| holder(f)).collect();
        let parts_of_a_file = circle.iter().any(|f| (self.is_part)(f));
        if holders.len() < 2 && !parts_of_a_file {
            too_large?;
            let worked_on = self.units.iter().any(|u| {
                u.worked_on && circle.iter().filter(|f| u.files.contains(*f)).count() >= 2
            });
            if worked_on {
                return None;
            }
        }
        let mut parts: Vec<Vec<&'f str>> = Vec::new();
        let mut part_of: BTreeMap<usize, usize> = BTreeMap::new();
        for f in circle {
            let together = holder(f)
                .filter(|_| !(self.is_part)(f))
                .filter(|u| too_large.is_none() || self.units[*u].worked_on);
            match together.and_then(|u| part_of.get(&u)) {
                Some(&part) => parts[part].push(f),
                None => {
                    if let Some(u) = together {
                        part_of.insert(u, parts.len());
                    }
                    parts.push(vec![f]);
                }
            }
        }
        for part in &mut parts {
            part.sort_unstable();
        }
        Some(Parts {
            parts,
            why: match too_large {
                Some(bytes) => CutReason::TooLarge {
                    bytes,
                    limit: self.limit,
                },
                None if parts_of_a_file => CutReason::PartsOfAFile,
                None => CutReason::AlreadyApart,
            },
        })
    }
}

/// One call circle being cut: the files of its pieces, in the order the
/// pieces go, and why it is cut.
struct Cut<'a> {
    order: Vec<Vec<&'a str>>,
    why: CutReason,
}

/// The functions each file calls in each other file: calling file, then the
/// file called, then the names (canonical ids).
type Calls<'a> = BTreeMap<&'a str, BTreeMap<&'a str, BTreeSet<&'a str>>>;

/// The pieces of one call circle (each its files) in the order they go:
/// again and again, of the pieces not yet placed, the one that calls the
/// fewest distinct functions of the others not yet placed (the smaller first
/// path, in byte order, on a tie). A piece is best moved after the pieces it
/// calls; in a circle some call must go the other way, to a piece that moves
/// later, and this keeps such calls few.
fn circle_order<'a>(parts: Vec<Vec<&'a str>>, calls: &Calls<'a>) -> Vec<Vec<&'a str>> {
    // How many distinct functions one piece calls of another.
    let between = |from: &[&str], to: &[&str]| -> usize {
        to.iter()
            .map(|to| {
                from.iter()
                    .filter_map(|f| calls.get(f).and_then(|by_file| by_file.get(to)))
                    .flatten()
                    .collect::<BTreeSet<_>>()
                    .len()
            })
            .sum()
    };
    // Each piece not yet placed, with how many functions of the others not
    // yet placed it calls. A function is defined in one file, so the counts
    // per file add up.
    let mut left: Vec<(Vec<&str>, usize)> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let n = parts
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, q)| between(p, q))
                .sum();
            (p.clone(), n)
        })
        .collect();
    let mut order = Vec::with_capacity(parts.len());
    while let Some(at) = (0..left.len()).min_by_key(|&i| (left[i].1, left[i].0.clone())) {
        let (next, _) = left.remove(at);
        for (p, n) in left.iter_mut() {
            *n -= between(p, &next);
        }
        order.push(next);
    }
    order
}

fn compute_units_with(
    facts: &Facts,
    closure_of: &mut dyn FnMut(&[String]) -> Vec<String>,
    cutting: Option<&Cutting<'_>>,
) -> Result<Vec<ComputedUnit>, Error> {
    // Which file defines each function (canonical id -> file). A variable
    // (a `global` record) is no call's target and cuts no piece.
    let sym_file: BTreeMap<&str, &str> = facts
        .symbols
        .iter()
        .filter(|s| s.is_function())
        .map(|s| (s.name.as_str(), s.file.as_str()))
        .collect();

    // Unit-seed files: those defining >= 1 public function — never a
    // header, which no compile builds on its own: a function written in one
    // is a copy in every file that includes it
    // (docs/HEADER-FUNCTIONS-DESIGN.md §3), and a piece cut from the header
    // alone has nothing to test. A file that defines variables and no
    // function is no piece either: its test program would call nothing.
    let unit_files: BTreeSet<&str> = facts
        .symbols
        .iter()
        .filter(|s| s.is_function() && s.visibility == "public" && !is_header(&s.file))
        .map(|s| s.file.as_str())
        .collect();

    // File-level dependency edges between unit-seed files.
    let mut edges: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for f in &unit_files {
        edges.entry(f).or_default();
    }
    for r in &facts.refs {
        if !r.resolved {
            continue;
        }
        let from_file = r.file.as_str();
        if let Some(&to_file) = sym_file.get(r.to.as_str()) {
            if from_file != to_file
                && unit_files.contains(from_file)
                && unit_files.contains(to_file)
            {
                edges.entry(from_file).or_default().insert(to_file);
            }
        }
    }

    // Strongly connected components (iterative Tarjan), so cyclic file groups
    // become a single unit — but for a circle too large for one question,
    // or one the plan holds in several units ([`Cutting::cuts`]).
    let mut sccs: Vec<Vec<&str>> = Vec::new();
    let mut apart: Vec<Parts<'_>> = Vec::new();
    for scc in tarjan_sccs(&edges) {
        // The piece holding `main` is tested as the whole program and is
        // never linked into another piece's test: a file of its circle,
        // cut from it, would call functions no test of it could link.
        let holds_main = facts.symbols.iter().any(|s| {
            s.name == "main"
                && s.is_function()
                && s.visibility == "public"
                && scc.contains(&s.file.as_str())
        });
        match cutting.and_then(|c| c.cuts(&scc)).filter(|_| !holds_main) {
            Some(cut) => {
                sccs.extend(cut.parts.iter().cloned());
                apart.push(cut);
            }
            None => sccs.push(scc),
        }
    }
    sccs.sort();
    let cuts = cut_circles(facts, &sym_file, apart);
    // Each file of a cut circle: which one, and its piece's place in it.
    let place: BTreeMap<&str, (usize, usize)> = cuts
        .iter()
        .enumerate()
        .flat_map(|(i, c)| {
            let pieces = c.order.iter().enumerate();
            pieces.flat_map(move |(at, files)| files.iter().map(move |f| (*f, (i, at))))
        })
        .collect();
    // A call from one file of a cut circle to a piece placed after its own.
    let goes_back = |from: &str, to: &str| match (place.get(from), place.get(to)) {
        (Some((a, from)), Some((b, to))) => a == b && from < to,
        _ => false,
    };

    // Build units per SCC.
    let mut file_to_unit: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, scc) in sccs.iter().enumerate() {
        for f in scc {
            file_to_unit.insert(f, i);
        }
    }
    // Stem-derived ids, made collision-proof: any id shared by two SCCs is
    // regenerated from full paths (silently dropping a unit is the one thing
    // a planner must never do).
    let mut ids: Vec<String> = sccs
        .iter()
        .map(|scc| unit_id(scc, /* full_paths= */ false))
        .collect();
    {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for id in &ids {
            *counts.entry(id.as_str()).or_insert(0) += 1;
        }
        let colliding: BTreeSet<String> = counts
            .into_iter()
            .filter(|(_, n)| *n > 1)
            .map(|(id, _)| id.to_string())
            .collect();
        for (i, scc) in sccs.iter().enumerate() {
            if colliding.contains(&ids[i]) {
                ids[i] = unit_id(scc, /* full_paths= */ true);
            }
        }
        let unique: BTreeSet<&String> = ids.iter().collect();
        if unique.len() != ids.len() {
            return Err(Error::Invariant(format!(
                "planner id collision even with path-derived ids: {}",
                ids.join(", ")
            )));
        }
    }

    let mut units: Vec<ComputedUnit> = Vec::with_capacity(sccs.len());
    for (scc, id) in sccs.iter().zip(ids) {
        let files: Vec<String> = scc.iter().map(|f| f.to_string()).collect();
        let mut symbols = Vec::new();
        let mut interface = Vec::new();
        let mut variables = Vec::new();
        let mut variable_interface = Vec::new();
        for s in &facts.symbols {
            if s.visibility != "public" || !scc.iter().any(|f| *f == s.file) {
                continue;
            }
            if s.is_function() {
                symbols.push(s.name.clone());
                interface.push(s.signature.clone());
            } else if s.is_global() {
                variables.push(s.name.clone());
                variable_interface.push(s.signature.clone());
            }
        }
        let closure = closure_of(&files);
        let pairs: Vec<(String, String)> = closure
            .iter()
            .filter_map(|p| {
                facts
                    .files
                    .iter()
                    .find(|f| &f.path == p)
                    .map(|f| (f.path.clone(), f.hash.clone()))
            })
            .collect();
        units.push(ComputedUnit {
            id,
            files,
            symbols,
            interface,
            not_built: Vec::new(),
            build_only: Vec::new(),
            link_names: BTreeMap::new(),
            variables,
            variable_interface,
            depends_on: Vec::new(), // filled below once all ids exist
            needs: Vec::new(),
            uses_variables: Vec::new(),
            uses_functions: Vec::new(),
            built_calls: Vec::new(),
            cut: None,
            cut_from: None,
            source_hash: hash::file_set_hash(&pairs),
        });
    }

    // Unit-level depends_on from file-level edges. A call inside a cut
    // circle to a file placed later orders nothing (`needs`, below).
    for (i, scc) in sccs.iter().enumerate() {
        let mut deps: BTreeSet<String> = BTreeSet::new();
        for f in scc {
            if let Some(tos) = edges.get(f) {
                for to in tos {
                    if goes_back(f, to) {
                        continue;
                    }
                    let j = file_to_unit[to];
                    if j != i {
                        deps.insert(units[j].id.clone());
                    }
                }
            }
        }
        units[i].depends_on = deps.into_iter().collect();
    }

    // What each piece of a cut circle calls in the pieces placed after it:
    // those pieces are linked with it, and its Rust may call those functions
    // (but for a `static` one, which no other file can link to).
    if !cuts.is_empty() {
        let public: BTreeSet<&str> = facts
            .symbols
            .iter()
            .filter(|s| s.is_function() && s.visibility == "public")
            .map(|s| s.name.as_str())
            .collect();
        let mut back: BTreeMap<usize, (BTreeSet<usize>, BTreeSet<&str>)> = BTreeMap::new();
        for r in facts.refs.iter().filter(|r| r.resolved) {
            let from = r.file.as_str();
            let Some(&to) = sym_file.get(r.to.as_str()) else {
                continue;
            };
            if goes_back(from, to) {
                let (needs, names) = back.entry(file_to_unit[from]).or_default();
                needs.insert(file_to_unit[to]);
                if public.contains(r.to.as_str()) {
                    names.insert(r.to.as_str());
                }
            }
        }
        for (i, (needs, names)) in back {
            let needs: BTreeSet<String> = needs.into_iter().map(|j| units[j].id.clone()).collect();
            units[i].needs = needs.into_iter().collect();
            units[i].uses_functions = names.into_iter().map(str::to_string).collect();
        }
        for c in &cuts {
            let pieces: Vec<usize> = c.order.iter().map(|p| file_to_unit[p[0]]).collect();
            for &i in &pieces {
                let with: BTreeSet<String> = pieces
                    .iter()
                    .filter(|j| **j != i)
                    .map(|&j| units[j].id.clone())
                    .collect();
                units[i].cut = Some(CutCircle {
                    with: with.into_iter().collect(),
                    why: c.why,
                });
            }
        }
    }

    // Advisory order: topological (deps first), unit-id tiebreak.
    topo_sort(units)
}

/// Each circle of `apart` with its pieces in the order they go
/// ([`circle_order`]), from the calls the scan saw between their files.
fn cut_circles<'a>(
    facts: &'a Facts,
    sym_file: &BTreeMap<&'a str, &'a str>,
    apart: Vec<Parts<'a>>,
) -> Vec<Cut<'a>> {
    let circle_of: BTreeMap<&str, usize> = apart
        .iter()
        .enumerate()
        .flat_map(|(i, c)| c.parts.iter().flatten().map(move |f| (*f, i)))
        .collect();
    let mut calls: Calls<'a> = BTreeMap::new();
    if !circle_of.is_empty() {
        for r in facts.refs.iter().filter(|r| r.resolved) {
            let from = r.file.as_str();
            let Some(&to) = sym_file.get(r.to.as_str()) else {
                continue;
            };
            if from != to
                && circle_of.contains_key(from)
                && circle_of.get(from) == circle_of.get(to)
            {
                calls
                    .entry(from)
                    .or_default()
                    .entry(to)
                    .or_default()
                    .insert(r.to.as_str());
            }
        }
    }
    apart
        .into_iter()
        .map(|c| Cut {
            order: circle_order(c.parts, &calls),
            why: c.why,
        })
        .collect()
}

/// Let the build have the last word on a unit's functions, but only when it
/// clearly agrees with the scan. The scan reads the C without preprocessing,
/// so a function under an `#if` the build leaves out is planned yet never
/// compiled, and a driver asked to call it can never be written.
///
/// `built` maps a file path to the function names its compiled object
/// defines, holding only files that compiled ([`built_functions`]). A unit is
/// looked at only when every one of its files is in `built`. Then, with `S`
/// its planned symbols and `D` the functions its files' objects define:
/// planned names the build lacks are moved from `symbols` (and the matching
/// `interface` lines) to `not_built`, in their planned order, when the build
/// defines no name the plan does not know and shares at least one with it;
/// when the build does define names the plan does not know (a build flag
/// that renames them), nothing is removed: when one prefix explains them all
/// ([`prefix_rename`]) the rename goes to `link_names`, else the names go to
/// `build_only`, sorted. A build that defines none of the unit's functions
/// changes nothing.
pub fn keep_built(units: &mut [ComputedUnit], built: &BTreeMap<String, BTreeSet<String>>) {
    for unit in units.iter_mut() {
        let mut defined: BTreeSet<&str> = BTreeSet::new();
        let mut all_built = !unit.files.is_empty();
        for f in &unit.files {
            match built.get(f) {
                Some(names) => defined.extend(names.iter().map(String::as_str)),
                None => all_built = false,
            }
        }
        if !all_built {
            continue;
        }
        let planned: BTreeSet<&str> = unit.symbols.iter().map(String::as_str).collect();
        let build_only: Vec<String> = defined
            .iter()
            .filter(|n| !planned.contains(*n))
            .map(|n| n.to_string())
            .collect();
        if !build_only.is_empty() {
            match prefix_rename(&unit.symbols, &defined, &build_only) {
                Some(link_names) => unit.link_names = link_names,
                None => unit.build_only = build_only,
            }
            continue;
        }
        let shared = unit.symbols.iter().any(|s| defined.contains(s.as_str()));
        if !shared {
            continue;
        }
        let keep: Vec<bool> = unit
            .symbols
            .iter()
            .map(|s| defined.contains(s.as_str()))
            .collect();
        let mut symbols = Vec::with_capacity(unit.symbols.len());
        let mut interface = Vec::with_capacity(unit.interface.len());
        let mut not_built = Vec::new();
        let mut lines = std::mem::take(&mut unit.interface).into_iter();
        for (name, kept) in std::mem::take(&mut unit.symbols).into_iter().zip(keep) {
            let line = lines.next();
            if kept {
                symbols.push(name);
                interface.extend(line);
            } else {
                not_built.push(name);
            }
        }
        interface.extend(lines);
        unit.symbols = symbols;
        unit.interface = interface;
        unit.not_built = not_built;
    }
}

/// The functions one compiled file defines (`built`, the project map's
/// word) that the scan did not find among its external functions
/// (`scanned`), sorted — unless one prefix the build puts in front of the
/// scanned names explains them all, as [`keep_built`] reads it (those get
/// their piece under the built name). A name the scan found that the
/// compiler did not make is not one (code under an inactive `#if`).
pub fn not_scanned(scanned: &[String], built: &BTreeSet<String>) -> Vec<String> {
    let known: BTreeSet<&str> = scanned.iter().map(String::as_str).collect();
    let missing: Vec<String> = built
        .iter()
        .filter(|n| !known.contains(n.as_str()))
        .cloned()
        .collect();
    if missing.is_empty() {
        return missing;
    }
    let defined: BTreeSet<&str> = built.iter().map(String::as_str).collect();
    if prefix_rename(scanned, &defined, &missing).is_some() {
        return Vec::new();
    }
    missing
}

/// A function written in a header that the build compiles into one C file
/// ([`header_functions`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeaderFunction {
    /// The C file whose object defines it.
    pub file: String,
    /// The header the scan found its definition in.
    pub header: String,
    /// Its name in the source (the scan's).
    pub name: String,
    /// Its name in the build: the source name, or one prefix and it.
    pub built: String,
}

/// The functions written in headers that the build compiles into a C file
/// of its own (zstd's xxhash.c, the run of 2026-12-19: three lines that
/// define `XXH_IMPLEMENTATION` and include xxhash.h, whose public functions
/// the build names `ZSTD_XXH32`… under `-DXXH_NAMESPACE=ZSTD_`). The scan
/// records them under the header, which no compile builds on its own, so no
/// piece held them and the pieces calling them could never be tested.
///
/// For each compiled C file `F` (`built`, as [`keep_built`] takes it), with
/// `D` the functions its object defines and `own` the public functions the
/// scan found in `F`: a public function the scan found in a header of `F`'s
/// include closure is `F`'s when `D` holds its name, or, for the names `D`
/// holds that neither `own` nor those explain, when exactly one prefix `P`
/// puts it in `D` as `P` + its name and the whole of `D` is then explained
/// as [`not_scanned`] reads it (one prefix for the file, as
/// [`prefix_rename`]). A header function more than one C file would take is
/// nobody's: two objects defining one name is a build this cannot tell
/// apart. Sorted by file, then name; empty with no map.
pub fn header_functions(
    facts: &Facts,
    built: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<HeaderFunction> {
    let mut found: Vec<HeaderFunction> = Vec::new();
    for file in facts.files.iter().filter(|f| !is_header(&f.path)) {
        let Some(defined) = built.get(&file.path) else {
            continue;
        };
        let own: Vec<String> = facts
            .symbols
            .iter()
            .filter(|s| s.is_function() && s.visibility == "public" && s.file == file.path)
            .map(|s| s.name.clone())
            .collect();
        let missing = not_scanned(&own, defined);
        if missing.is_empty() {
            continue;
        }
        // Each public header function of the closure, by name: the first
        // header (in the closure's order) that defines it.
        let headers: BTreeSet<String> = facts
            .include_closure(std::slice::from_ref(&file.path))
            .into_iter()
            .filter(|h| is_header(h))
            .collect();
        let mut in_headers: BTreeMap<&str, &str> = BTreeMap::new();
        for s in &facts.symbols {
            if s.is_function()
                && s.visibility == "public"
                && headers.contains(&s.file)
                && !own.contains(&s.name)
            {
                in_headers.entry(s.name.as_str()).or_insert(s.file.as_str());
            }
        }
        let direct: BTreeSet<&str> = in_headers
            .keys()
            .copied()
            .filter(|h| defined.contains(*h))
            .collect();
        let mut taken: BTreeMap<&str, String> =
            direct.iter().map(|h| (*h, h.to_string())).collect();
        let rest: Vec<&String> = missing
            .iter()
            .filter(|m| !direct.contains(m.as_str()))
            .collect();
        if !rest.is_empty() {
            let prefixes: BTreeSet<&str> = rest
                .iter()
                .flat_map(|m| {
                    in_headers
                        .keys()
                        .filter_map(move |h| m.strip_suffix(*h).filter(|p| !p.is_empty()))
                })
                .collect();
            let fits: Vec<BTreeMap<&str, String>> = prefixes
                .into_iter()
                .filter_map(|p| {
                    let renamed: BTreeMap<&str, String> = in_headers
                        .keys()
                        .filter(|h| !direct.contains(*h))
                        .map(|h| (*h, format!("{p}{h}")))
                        .filter(|(_, b)| defined.contains(b))
                        .collect();
                    let names: Vec<String> = own
                        .iter()
                        .cloned()
                        .chain(direct.iter().map(|h| h.to_string()))
                        .chain(renamed.keys().map(|h| h.to_string()))
                        .collect();
                    not_scanned(&names, defined).is_empty().then_some(renamed)
                })
                .collect();
            if let [renamed] = fits.as_slice() {
                taken.extend(renamed.iter().map(|(h, b)| (*h, b.clone())));
            }
        }
        found.extend(taken.into_iter().map(|(name, built)| HeaderFunction {
            file: file.path.clone(),
            header: in_headers[name].to_string(),
            name: name.to_string(),
            built,
        }));
    }
    // A header function two C files would take is nobody's.
    let mut takers: BTreeMap<(String, String), usize> = BTreeMap::new();
    for f in &found {
        *takers
            .entry((f.header.clone(), f.name.clone()))
            .or_insert(0) += 1;
    }
    found.retain(|f| takers[&(f.header.clone(), f.name.clone())] == 1);
    found.sort();
    found
}

/// `facts` as the planner reads them once [`header_functions`] has placed
/// the header functions the build compiles into C files: each one's symbol
/// record, and the calls it makes, under the C file whose object defines
/// it, so the file is cut into a piece holding them and the pieces calling
/// them depend on it. Only for planning: `facts.jsonl` keeps the source's
/// own record (the definition is in the header).
pub fn placing_header_functions(facts: &Facts, placed: &[HeaderFunction]) -> Facts {
    let mut out = facts.clone();
    if placed.is_empty() {
        return out;
    }
    let to: BTreeMap<(&str, &str), &str> = placed
        .iter()
        .map(|p| ((p.header.as_str(), p.name.as_str()), p.file.as_str()))
        .collect();
    for s in &mut out.symbols {
        if let Some(file) = to.get(&(s.file.as_str(), s.name.as_str())) {
            s.file = file.to_string();
        }
    }
    for r in &mut out.refs {
        if let Some(file) = to.get(&(r.file.as_str(), r.from.as_str())) {
            r.file = file.to_string();
        }
    }
    out
}

/// The rename a build flag makes certain (lz4's `-DXXH_NAMESPACE=LZ4_`
/// puts `LZ4_` in front of every xxhash function): source name to built
/// name, for the renamed functions only, when exactly one prefix `P`
/// explains the build. With `symbols` the unit's source names, `defined`
/// what its objects define and `build_only` the defined names the plan does
/// not know: every source name is built as itself or as `P` + itself (and
/// then that built name is no source name of the unit: two functions never
/// share one name at the link), at least one is renamed, and every
/// build-only name is `P` + a renamed source name. `None` otherwise, and the
/// names stay unexplained in `build_only`.
///
/// Only a prefix: a suffix or any other macro rename is left unexplained
/// until one is seen. Under these rules two prefixes cannot both fit (each
/// would rename exactly the source names the build lacks onto exactly the
/// build-only names, so both are as long as each other and equal); the
/// count is kept as a guard all the same.
fn prefix_rename(
    symbols: &[String],
    defined: &BTreeSet<&str>,
    build_only: &[String],
) -> Option<BTreeMap<String, String>> {
    let planned: BTreeSet<&str> = symbols.iter().map(String::as_str).collect();
    let candidates: BTreeSet<&str> = build_only
        .iter()
        .flat_map(|b| {
            symbols
                .iter()
                .filter_map(move |s| b.strip_suffix(s.as_str()).filter(|p| !p.is_empty()))
        })
        .collect();
    let with = |prefix: &str| -> Option<BTreeMap<String, String>> {
        let mut renamed = BTreeMap::new();
        for s in symbols {
            if defined.contains(s.as_str()) {
                continue;
            }
            let built = format!("{prefix}{s}");
            if !defined.contains(built.as_str()) || planned.contains(built.as_str()) {
                return None;
            }
            renamed.insert(s.clone(), built);
        }
        let explained: BTreeSet<&str> = renamed.values().map(String::as_str).collect();
        (!renamed.is_empty() && build_only.iter().all(|b| explained.contains(b.as_str())))
            .then_some(renamed)
    };
    let mut fits = candidates.into_iter().filter_map(with);
    let first = fits.next()?;
    fits.next().is_none().then_some(first)
}

/// One symbol a compiled file defines, as the project map records it.
#[derive(Deserialize)]
struct Defined {
    name: String,
    kind: String,
}

/// The largest project map [`built_functions`] reads.
const MAX_BUILT_MAP_BYTES: u64 = 256 << 20;

/// The function names each compiled file of the project map defines, for
/// [`keep_built`]: file path to names, holding only files the map records as
/// compiled `"ok"` and whose size on disk still matches the map's (a file
/// changed since the map could define a function the map does not know, so
/// it is left out and its unit planned from the scan alone). `Ok(None)` when
/// `root` has no map; `Err` with one line when the map cannot be read.
pub fn built_functions(root: &Path) -> Result<Option<BTreeMap<String, BTreeSet<String>>>, String> {
    built_symbols(root).map(|b| b.map(|b| b.functions))
}

/// What the project map says each compiled file defines, split as the plan
/// needs it ([`built_symbols`]): file path to names, for the same files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Built {
    /// The function names each file's object defines ([`keep_built`]).
    pub functions: BTreeMap<String, BTreeSet<String>>,
    /// The other names each file's object defines — kinds `data`,
    /// `read-only`, `bss`, `common`: its exported variables
    /// ([`keep_built_variables`]).
    pub variables: BTreeMap<String, BTreeSet<String>>,
    /// The names each file's object needs from elsewhere (its undefined
    /// symbols), weak references left out ([`keep_needed`]).
    pub needed: BTreeMap<String, BTreeSet<String>>,
    /// The files the map compiled whose size is another today: it says
    /// nothing of them.
    pub changed: BTreeSet<String>,
}

/// [`built_symbols`] for the target `ctx`: what the map says of a file the
/// harness cut into parts is given to the parts instead, as the compiler
/// said it of each when the cut was checked ([`crate::cut`]). A file the map
/// did not hold (changed since, never compiled there) has its parts all the
/// same: the cut was checked on the C as it was cut.
pub fn built_symbols_in(ctx: &crate::TargetContext) -> Result<Option<Built>, String> {
    let Some(mut built) = built_symbols(&ctx.root)? else {
        return Ok(None);
    };
    for part in crate::cut::parts(ctx) {
        built.functions.remove(&part.original);
        built.variables.remove(&part.original);
        built.needed.remove(&part.original);
        let names = |names: &[String]| names.iter().cloned().collect();
        let path = part.part.path.clone();
        built
            .functions
            .insert(path.clone(), names(&part.part.defines));
        built
            .variables
            .insert(path.clone(), names(&part.part.variables));
        built.needed.insert(path, names(&part.part.needs));
    }
    Ok(Some(built))
}

/// [`built_functions`], with the variables each compiled file defines
/// beside its functions and the names it needs, from one read of the map.
pub fn built_symbols(root: &Path) -> Result<Option<Built>, String> {
    #[derive(Deserialize)]
    struct Needed {
        name: String,
        #[serde(default)]
        weak: bool,
    }
    #[derive(Deserialize)]
    struct File {
        path: String,
        #[serde(default)]
        compiled: Option<serde_json::Value>,
        bytes: u64,
        #[serde(default)]
        defined_symbols: Vec<Defined>,
        #[serde(default)]
        needed_symbols: Vec<Needed>,
    }
    #[derive(Deserialize)]
    struct Map {
        files: Vec<File>,
    }
    let path = root.join(crate::ledger::PROJECT_MAP_FILE);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => {}
    }
    let unreadable = |why: String| {
        format!(
            "the project map ({}) could not be read ({why}): run `harness project map` again",
            crate::ledger::PROJECT_MAP_FILE
        )
    };
    let bytes = crate::ledger::read_regular(&path, MAX_BUILT_MAP_BYTES)
        .map_err(|e| unreadable(e.to_string()))?;
    let map: Map = serde_json::from_slice(&bytes).map_err(|e| unreadable(e.to_string()))?;
    let mut built = Built::default();
    for file in map.files {
        if file.compiled.as_ref().and_then(|c| c.as_str()) != Some("ok") {
            continue;
        }
        let on_disk = std::fs::symlink_metadata(root.join(&file.path)).map(|m| m.len());
        if on_disk.ok() != Some(file.bytes) {
            built.changed.insert(file.path);
            continue;
        }
        let (functions, variables): (Vec<Defined>, Vec<Defined>) = file
            .defined_symbols
            .into_iter()
            .partition(|d| d.kind == "function");
        let variables: BTreeSet<String> = variables
            .into_iter()
            .filter(|d| matches!(d.kind.as_str(), "data" | "read-only" | "bss" | "common"))
            .map(|d| d.name)
            .collect();
        built.functions.insert(
            file.path.clone(),
            functions.into_iter().map(|d| d.name).collect(),
        );
        built.needed.insert(
            file.path.clone(),
            file.needed_symbols
                .into_iter()
                .filter(|n| !n.weak)
                .map(|n| n.name)
                .collect(),
        );
        built.variables.insert(file.path, variables);
    }
    Ok(Some(built))
}

/// What each unit's compiled files need that other units define
/// (docs/BEYOND-LEAVES-DESIGN.md, "what a piece needs that another piece
/// defines"), from the project map ([`built_symbols`]). Run after
/// [`keep_built_variables`], so `variables` are final.
///
/// For a unit whose files are all in the map, with `N` the names its files
/// need (weak references left out) that none of its own files defines:
/// - `needs`: every other unit one of whose files the map says defines a
///   name of `N` (a function or a variable; each such unit when two define
///   it, as the program's own link takes both), unless `depends_on`,
///   followed through every unit's `depends_on`, already reaches it. Never
///   the unit itself, never the unit holding `main` (a name only that unit
///   defines records nothing). A name no unit defines (libc's) is left
///   out. Sorted.
/// - `uses_variables`: the names of `N` that are in another unit's
///   `variables` — whether or not `depends_on` reaches that unit — never
///   one of the unit holding `main`. Sorted.
/// - `uses_functions`: the names of `N` that the map says a file of another
///   unit defines as a function (never the unit holding `main`), and that
///   the request for its Rust would not otherwise list as callable: either
///   not the link name of a function in the `symbols` of a unit
///   `depends_on`, followed through, reaches ([`crate::deps::callees`]), or
///   one that is but that `facts` show no file of its include closure
///   calling (a resolved `call` ref, its name taken to the link's
///   spelling): the request lists only the calls the scan saw. What the
///   unit's C names through header macros the scan does not see (zstd's
///   dibio.c calls u-timefn's `UTIL_getTime` only inside `DISPLAYUPDATE`).
///   Link names, as the map spells them. Sorted.
///
/// `facts` are the scan's own, as the request reads them (not the ones
/// [`placing_header_functions`] moved). For a unit of a call circle cut
/// apart these are the calls back the planner recorded from the scan, now
/// as the build has them (a call under an `#if` it leaves out is gone). A
/// unit with a file the map does not hold keeps what the planner recorded,
/// its `uses_functions` taken to the link's spelling, and gets no
/// `uses_variables`; `depends_on`, the order and the merging of call cycles
/// are never changed.
pub fn keep_needed(units: &mut [ComputedUnit], built: &Built, facts: &Facts) {
    let holds_main = |u: &ComputedUnit| u.symbols.iter().any(|s| s == "main");
    // Which units define each name, per the map.
    let mut definers: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for (i, u) in units.iter().enumerate() {
        if holds_main(u) {
            continue;
        }
        for f in &u.files {
            for names in [built.functions.get(f), built.variables.get(f)]
                .into_iter()
                .flatten()
            {
                for n in names {
                    definers.entry(n.as_str()).or_default().insert(i);
                }
            }
        }
    }
    // Which units define each name as a function, per the map.
    let mut function_definers: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for (i, u) in units.iter().enumerate() {
        if holds_main(u) {
            continue;
        }
        for f in &u.files {
            for n in built.functions.get(f).into_iter().flatten() {
                function_definers.entry(n.as_str()).or_default().insert(i);
            }
        }
    }
    // Which unit owns each variable (the plan's `variables`).
    let mut owners: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for (i, u) in units.iter().enumerate() {
        if holds_main(u) {
            continue;
        }
        for v in &u.variables {
            owners.entry(v.as_str()).or_default().insert(i);
        }
    }
    let index: BTreeMap<&str, usize> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.id.as_str(), i))
        .collect();
    // Each source name this build renames, to its link name.
    let link_of: BTreeMap<&str, &str> = units
        .iter()
        .flat_map(|u| u.link_names.iter())
        .map(|(source, built)| (source.as_str(), built.as_str()))
        .collect();
    let mut results: Vec<(Vec<String>, Vec<String>, Vec<String>)> = Vec::with_capacity(units.len());
    for (i, u) in units.iter().enumerate() {
        let mut needed: BTreeSet<&str> = BTreeSet::new();
        let mut own: BTreeSet<&str> = BTreeSet::new();
        let mut all_built = !u.files.is_empty();
        for f in &u.files {
            match built.needed.get(f) {
                Some(names) => needed.extend(names.iter().map(String::as_str)),
                None => all_built = false,
            }
            for names in [built.functions.get(f), built.variables.get(f)]
                .into_iter()
                .flatten()
            {
                own.extend(names.iter().map(String::as_str));
            }
        }
        if !all_built {
            let names: BTreeSet<&str> = u
                .uses_functions
                .iter()
                .map(|n| link_of.get(n.as_str()).copied().unwrap_or(n.as_str()))
                .collect();
            results.push((
                u.needs.clone(),
                Vec::new(),
                names.into_iter().map(str::to_string).collect(),
            ));
            continue;
        }
        // What `depends_on` already reaches, followed through.
        let mut reached: BTreeSet<usize> = BTreeSet::new();
        let mut stack: Vec<usize> = u
            .depends_on
            .iter()
            .filter_map(|d| index.get(d.as_str()).copied())
            .collect();
        while let Some(j) = stack.pop() {
            if reached.insert(j) {
                stack.extend(
                    units[j]
                        .depends_on
                        .iter()
                        .filter_map(|d| index.get(d.as_str()).copied()),
                );
            }
        }
        // What the unit's Rust may already call: the link names of the
        // functions of every unit `depends_on` reaches.
        let callable: BTreeSet<&str> = reached
            .iter()
            .flat_map(|&j| {
                let r = &units[j];
                r.symbols
                    .iter()
                    .map(|s| r.link_names.get(s).map_or(s.as_str(), String::as_str))
            })
            .collect();
        // What the request for its Rust lists as callable: the calls the
        // scan saw from its files and the headers they include, under the
        // link's spelling.
        let closure: BTreeSet<String> = facts.include_closure(&u.files).into_iter().collect();
        let seen: BTreeSet<&str> = facts
            .refs
            .iter()
            .filter(|r| r.resolved && r.refkind == "call" && closure.contains(&r.file))
            .map(|r| link_of.get(r.to.as_str()).copied().unwrap_or(r.to.as_str()))
            .collect();
        let mut needs: BTreeSet<&str> = BTreeSet::new();
        let mut uses: BTreeSet<&str> = BTreeSet::new();
        let mut uses_functions: BTreeSet<&str> = BTreeSet::new();
        for name in needed.difference(&own) {
            for &j in definers.get(name).into_iter().flatten() {
                if j != i && !reached.contains(&j) {
                    needs.insert(units[j].id.as_str());
                }
            }
            if owners
                .get(name)
                .is_some_and(|by| by.iter().any(|&j| j != i))
            {
                uses.insert(name);
            }
            if (!callable.contains(name) || !seen.contains(name))
                && function_definers
                    .get(name)
                    .is_some_and(|by| by.iter().any(|&j| j != i))
            {
                uses_functions.insert(name);
            }
        }
        results.push((
            needs.into_iter().map(str::to_string).collect(),
            uses.into_iter().map(str::to_string).collect(),
            uses_functions.into_iter().map(str::to_string).collect(),
        ));
    }
    for (u, (needs, uses, functions)) in units.iter_mut().zip(results) {
        u.needs = needs;
        u.uses_variables = uses;
        u.uses_functions = functions;
    }
}

/// What each unit's compiled files call in C's library that the scan does
/// not see, from the project map ([`built_symbols`]): for a unit whose
/// files are all in the map, `built_calls` is the names its files need
/// that are in a capability class or the memory list
/// ([`crate::grants::granted_name`], a `$…` variant suffix stripped), that
/// no file of any unit defines (the project's own `open` is not the
/// library's), and that `facts` do not already show one of its files
/// calling (an unresolved ref). A call made through a macro (zstd's
/// `ZSTD_pthread_create`) or a helper a header defines then counts for the
/// unit's grants as one the scan follows. `facts` are the scan's own, as
/// the grants read them, not the ones [`placing_header_functions`] moved.
/// Sorted; a unit with a file the map does not hold gets none.
pub fn keep_built_calls(units: &mut [ComputedUnit], built: &Built, facts: &Facts) {
    let defined: BTreeSet<&str> = built
        .functions
        .values()
        .chain(built.variables.values())
        .flatten()
        .map(String::as_str)
        .collect();
    for unit in units.iter_mut() {
        let mut needed: BTreeSet<&str> = BTreeSet::new();
        let mut all_built = !unit.files.is_empty();
        for f in &unit.files {
            match built.needed.get(f) {
                Some(names) => needed.extend(names.iter().map(String::as_str)),
                None => all_built = false,
            }
        }
        if !all_built {
            unit.built_calls = Vec::new();
            continue;
        }
        let base = |name: &str| name.split('$').next().unwrap_or(name).to_string();
        let seen: BTreeSet<String> = facts
            .refs
            .iter()
            .filter(|r| !r.resolved && unit.files.contains(&r.file))
            .map(|r| base(&r.to))
            .collect();
        let calls: BTreeSet<String> = needed
            .into_iter()
            .filter(|n| !defined.contains(n) && crate::grants::granted_name(n))
            .map(base)
            .filter(|n| !seen.contains(n))
            .collect();
        unit.built_calls = calls.into_iter().collect();
    }
}

/// Let the build be the authority on a unit's exported variables: for a
/// unit whose files all compiled ([`built_symbols`]), its `variables` are
/// the non-function names its files' objects define — the scan's order
/// first, then any name the scan did not find (one a macro makes), sorted —
/// each with the scan's declaration when the scan found it among the unit's
/// files, else the bare name. A unit with a file the map does not hold
/// keeps the scan's public globals.
pub fn keep_built_variables(
    units: &mut [ComputedUnit],
    built: &BTreeMap<String, BTreeSet<String>>,
    facts: &Facts,
) {
    for unit in units.iter_mut() {
        let mut defined: BTreeSet<&str> = BTreeSet::new();
        let mut all_built = !unit.files.is_empty();
        for f in &unit.files {
            match built.get(f) {
                Some(names) => defined.extend(names.iter().map(String::as_str)),
                None => all_built = false,
            }
        }
        if !all_built {
            continue;
        }
        let scanned: Vec<(&str, &str)> = facts
            .symbols
            .iter()
            .filter(|s| s.is_global() && unit.files.contains(&s.file))
            .map(|s| (s.name.as_str(), s.signature.as_str()))
            .collect();
        let mut variables = Vec::new();
        let mut lines = Vec::new();
        for (name, line) in &scanned {
            if defined.remove(name) && !variables.iter().any(|v| v == name) {
                variables.push(name.to_string());
                lines.push(line.to_string());
            }
        }
        for name in defined {
            variables.push(name.to_string());
            lines.push(name.to_string());
        }
        unit.variables = variables;
        unit.variable_interface = lines;
    }
}

/// A header by its extension (`.h`, `.hh`, `.hpp`, `.hxx`): a file no
/// compile builds on its own.
pub fn is_header(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e, "h" | "hh" | "hpp" | "hxx"))
}

/// Deterministic unit id from its file cluster: `u-<stem>` for a single
/// file, stems joined by `-` (sorted) for merged cycles. With `full_paths`
/// (the collision fallback), each file contributes its full repo-relative
/// path slug (extension dropped, separators to `-`) instead of the bare
/// stem, e.g. `u-src-x-util` vs `u-src-y-util`.
fn unit_id(files: &[&str], full_paths: bool) -> String {
    let mut parts: Vec<String> = files
        .iter()
        .map(|f| {
            if full_paths {
                let no_ext = std::path::Path::new(f)
                    .with_extension("")
                    .to_string_lossy()
                    .into_owned();
                no_ext.replace(['/', '\\'], "-")
            } else {
                std::path::Path::new(f)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| (*f).to_string())
            }
        })
        .collect();
    parts.sort();
    format!("u-{}", parts.join("-"))
}

fn topo_sort(units: Vec<ComputedUnit>) -> Result<Vec<ComputedUnit>, Error> {
    let mut by_id: BTreeMap<String, ComputedUnit> =
        units.into_iter().map(|u| (u.id.clone(), u)).collect();
    let mut indegree: BTreeMap<String, usize> = by_id.keys().map(|id| (id.clone(), 0)).collect();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for u in by_id.values() {
        for d in &u.depends_on {
            *indegree.entry(u.id.clone()).or_insert(0) += 1;
            dependents.entry(d.clone()).or_default().push(u.id.clone());
        }
    }
    let mut ready: BTreeSet<String> = indegree
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(id, _)| id.clone())
        .collect();
    let mut order: Vec<ComputedUnit> = Vec::with_capacity(by_id.len());
    while let Some(id) = ready.iter().next().cloned() {
        ready.remove(&id);
        for dep in dependents.get(&id).cloned().unwrap_or_default() {
            let e = indegree
                .get_mut(&dep)
                .ok_or_else(|| Error::Invariant(format!("missing indegree for {dep}")))?;
            *e -= 1;
            if *e == 0 {
                ready.insert(dep);
            }
        }
        let unit = by_id
            .remove(&id)
            .ok_or_else(|| Error::Invariant(format!("missing unit {id}")))?;
        order.push(unit);
    }
    if !by_id.is_empty() {
        // SCC collapse precedes this sort, so a cycle here is a planner bug.
        return Err(Error::Invariant(format!(
            "internal planner cycle among: {}",
            by_id.keys().cloned().collect::<Vec<_>>().join(", ")
        )));
    }
    Ok(order)
}

/// Iterative Tarjan SCC over a BTreeMap adjacency (deterministic order).
/// Returns SCCs, each sorted, in deterministic order.
fn tarjan_sccs<'a>(edges: &BTreeMap<&'a str, BTreeSet<&'a str>>) -> Vec<Vec<&'a str>> {
    struct Frame<'a> {
        node: &'a str,
        neighbors: Vec<&'a str>,
        next: usize,
    }
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    let mut lowlink: BTreeMap<&str, usize> = BTreeMap::new();
    let mut on_stack: BTreeSet<&str> = BTreeSet::new();
    let mut stack: Vec<&str> = Vec::new();
    let mut counter = 0usize;
    let mut sccs: Vec<Vec<&str>> = Vec::new();

    for &start in edges.keys() {
        if index.contains_key(start) {
            continue;
        }
        let mut call_stack: Vec<Frame> = vec![Frame {
            node: start,
            neighbors: edges
                .get(start)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default(),
            next: 0,
        }];
        index.insert(start, counter);
        lowlink.insert(start, counter);
        counter += 1;
        stack.push(start);
        on_stack.insert(start);

        while let Some(frame) = call_stack.last_mut() {
            if frame.next < frame.neighbors.len() {
                let w = frame.neighbors[frame.next];
                frame.next += 1;
                if !index.contains_key(w) {
                    index.insert(w, counter);
                    lowlink.insert(w, counter);
                    counter += 1;
                    stack.push(w);
                    on_stack.insert(w);
                    call_stack.push(Frame {
                        node: w,
                        neighbors: edges
                            .get(w)
                            .map(|s| s.iter().copied().collect())
                            .unwrap_or_default(),
                        next: 0,
                    });
                } else if on_stack.contains(w) {
                    let wl = index[w];
                    let v = frame.node;
                    let cur = lowlink[v];
                    lowlink.insert(v, cur.min(wl));
                }
            } else {
                let v = frame.node;
                call_stack.pop();
                if let Some(parent) = call_stack.last() {
                    let vl = lowlink[v];
                    let p = parent.node;
                    let cur = lowlink[p];
                    lowlink.insert(p, cur.min(vl));
                }
                if lowlink[v] == index[v] {
                    let mut scc = Vec::new();
                    while let Some(w) = stack.pop() {
                        on_stack.remove(w);
                        scc.push(w);
                        if w == v {
                            break;
                        }
                    }
                    scc.sort();
                    sccs.push(scc);
                }
            }
        }
    }
    sccs.sort();
    sccs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(files: &[&str], symbols: &[&str]) -> ComputedUnit {
        ComputedUnit {
            id: "u-a".into(),
            files: files.iter().map(|f| f.to_string()).collect(),
            symbols: symbols.iter().map(|s| s.to_string()).collect(),
            interface: symbols.iter().map(|s| format!("int {s}(void)")).collect(),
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
            source_hash: String::new(),
        }
    }

    fn built(entries: &[(&str, &[&str])]) -> BTreeMap<String, BTreeSet<String>> {
        entries
            .iter()
            .map(|(f, names)| (f.to_string(), names.iter().map(|n| n.to_string()).collect()))
            .collect()
    }

    /// A build that defines exactly the planned functions changes nothing.
    #[test]
    fn keep_built_leaves_a_matching_unit_alone() {
        let mut units = vec![unit(&["a.c"], &["b", "a"])];
        let before = units[0].clone();
        keep_built(&mut units, &built(&[("a.c", &["a", "b"])]));
        assert_eq!(units[0].symbols, before.symbols);
        assert_eq!(units[0].interface, before.interface);
        assert!(units[0].not_built.is_empty() && units[0].build_only.is_empty());
    }

    /// A planned function the build does not compile leaves `symbols` with
    /// its `interface` line, and the rest keep their order.
    #[test]
    fn keep_built_leaves_out_a_function_the_build_lacks() {
        let mut units = vec![unit(&["a.c"], &["c", "hexOut", "a"])];
        keep_built(&mut units, &built(&[("a.c", &["a", "c"])]));
        assert_eq!(units[0].symbols, ["c", "a"]);
        assert_eq!(units[0].interface, ["int c(void)", "int a(void)"]);
        assert_eq!(units[0].not_built, ["hexOut"]);
        assert!(units[0].build_only.is_empty());
    }

    /// Names the build defines that the plan does not know mean the two do
    /// not clearly agree: nothing is removed, the names are recorded sorted.
    #[test]
    fn keep_built_removes_nothing_when_the_build_has_unknown_names() {
        let mut units = vec![unit(&["x.c"], &["XXH32", "XXH64"])];
        keep_built(
            &mut units,
            &built(&[("x.c", &["LZ4_XXH64", "LZ4_XXH32", "XXH32"])]),
        );
        assert_eq!(units[0].symbols, ["XXH32", "XXH64"]);
        assert_eq!(units[0].interface.len(), 2);
        assert!(units[0].not_built.is_empty());
        assert_eq!(units[0].build_only, ["LZ4_XXH32", "LZ4_XXH64"]);
    }

    fn names(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(s, b)| (s.to_string(), b.to_string()))
            .collect()
    }

    /// lz4's xxhash.c built with `-DXXH_NAMESPACE=LZ4_`: every function is
    /// built as `LZ4_` + its source name. The rename is recorded; `symbols`
    /// and `interface` keep the source's names and nothing is unexplained.
    #[test]
    fn keep_built_records_a_prefix_every_name_is_built_under() {
        let mut units = vec![unit(&["x.c"], &["XXH32", "XXH32_update", "XXH64"])];
        let before = units[0].clone();
        keep_built(
            &mut units,
            &built(&[("x.c", &["LZ4_XXH32", "LZ4_XXH32_update", "LZ4_XXH64"])]),
        );
        assert_eq!(units[0].symbols, before.symbols);
        assert_eq!(units[0].interface, before.interface);
        assert!(units[0].not_built.is_empty() && units[0].build_only.is_empty());
        assert_eq!(
            units[0].link_names,
            names(&[
                ("XXH32", "LZ4_XXH32"),
                ("XXH32_update", "LZ4_XXH32_update"),
                ("XXH64", "LZ4_XXH64"),
            ])
        );
    }

    /// Some functions built as themselves, the others under the prefix:
    /// only the renamed ones are recorded.
    #[test]
    fn keep_built_records_only_the_renamed_functions() {
        let mut units = vec![unit(&["a.c"], &["a", "b", "c"])];
        keep_built(&mut units, &built(&[("a.c", &["a", "NS_b", "NS_c"])]));
        assert_eq!(units[0].link_names, names(&[("b", "NS_b"), ("c", "NS_c")]));
        assert!(units[0].build_only.is_empty());
    }

    /// A build that matches the scan renames nothing.
    #[test]
    fn keep_built_records_no_rename_when_the_names_match() {
        let mut units = vec![unit(&["a.c"], &["a", "b"])];
        keep_built(&mut units, &built(&[("a.c", &["a", "b"])]));
        assert!(units[0].link_names.is_empty());
    }

    /// A build-only name that no renamed source name explains: the rename
    /// is not certain, so nothing is recorded but the unexplained names.
    #[test]
    fn keep_built_records_no_rename_when_a_build_name_is_unexplained() {
        let mut units = vec![unit(&["a.c"], &["a", "b"])];
        keep_built(
            &mut units,
            &built(&[("a.c", &["NS_a", "NS_b", "NS_extra"])]),
        );
        assert!(units[0].link_names.is_empty());
        assert_eq!(units[0].build_only, ["NS_a", "NS_b", "NS_extra"]);
        // A source name built neither as itself nor under the prefix.
        let mut units = vec![unit(&["a.c"], &["a", "b", "gone"])];
        keep_built(&mut units, &built(&[("a.c", &["NS_a", "NS_b"])]));
        assert!(units[0].link_names.is_empty());
        assert_eq!(units[0].build_only, ["NS_a", "NS_b"]);
    }

    /// Two prefixes that each read the build's one unknown name as a source
    /// name renamed (`p_w_x` is `p_` + `w_x` and `p_w_` + `x`): neither is
    /// certain, so nothing is recorded. Each would also give a renamed
    /// function the name of another of the unit's functions, which no build
    /// can do; under the rule two prefixes can never both fit.
    #[test]
    fn keep_built_records_no_rename_when_two_prefixes_could_explain_it() {
        let mut units = vec![unit(&["a.c"], &["x", "w_x", "p_x", "p_w_w_x"])];
        keep_built(&mut units, &built(&[("a.c", &["p_x", "p_w_x", "p_w_w_x"])]));
        assert!(units[0].link_names.is_empty());
        assert_eq!(units[0].build_only, ["p_w_x"]);
    }

    /// The scanner's misread of xxhash.c's `_update` heads (a function named
    /// `XXH_errorcode`, no `XXH32_update`) left a source name the build
    /// lacks and a build name no source name explains: no rename. With the
    /// heads read right, the rename is certain.
    #[test]
    fn keep_built_finds_the_rename_once_the_scan_reads_every_head() {
        let build = built(&[("x.c", &["LZ4_XXH32", "LZ4_XXH32_update"])]);
        let mut misread = vec![unit(&["x.c"], &["XXH32", "XXH_errorcode"])];
        keep_built(&mut misread, &build);
        assert!(misread[0].link_names.is_empty());
        assert_eq!(misread[0].build_only, ["LZ4_XXH32", "LZ4_XXH32_update"]);
        let mut read = vec![unit(&["x.c"], &["XXH32", "XXH32_update"])];
        keep_built(&mut read, &build);
        assert_eq!(read[0].link_names.len(), 2);
        assert!(read[0].build_only.is_empty());
    }

    /// A unit with a file the map does not hold as compiled is untouched.
    #[test]
    fn keep_built_skips_a_unit_with_a_file_not_built() {
        let mut units = vec![unit(&["a.c", "b.c"], &["a", "b"])];
        keep_built(&mut units, &built(&[("a.c", &["a"])]));
        assert_eq!(units[0].symbols, ["a", "b"]);
        assert!(units[0].not_built.is_empty() && units[0].build_only.is_empty());
    }

    /// A build that defines none of the unit's functions changes nothing.
    #[test]
    fn keep_built_skips_a_unit_whose_build_defines_no_function() {
        let mut units = vec![unit(&["a.c"], &["a", "b"])];
        keep_built(&mut units, &built(&[("a.c", &[])]));
        assert_eq!(units[0].symbols, ["a", "b"]);
        assert!(units[0].not_built.is_empty() && units[0].build_only.is_empty());
    }

    /// A merged unit compares its planned functions with every file's build:
    /// a function built by its other file is not left out.
    #[test]
    fn keep_built_takes_the_union_of_a_units_files() {
        let mut units = vec![unit(&["a.c", "b.c"], &["a", "b", "gone"])];
        keep_built(&mut units, &built(&[("a.c", &["a"]), ("b.c", &["b"])]));
        assert_eq!(units[0].symbols, ["a", "b"]);
        assert_eq!(units[0].not_built, ["gone"]);
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let root =
            std::env::temp_dir().join(format!("ruharness-built-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("migration/map")).unwrap();
        root
    }

    /// The reader keeps a file compiled "ok" with its function names only,
    /// skips one not compiled (either form) or changed in size since the
    /// map, says nothing without a map and refuses one it cannot parse.
    #[test]
    fn built_functions_reads_only_compiled_files_functions() {
        let root = scratch("read");
        assert_eq!(built_functions(&root), Ok(None));
        for (name, body) in [("a.c", "12345"), ("b.c", "1"), ("c.c", "1"), ("d.c", "123")] {
            std::fs::write(root.join(name), body).unwrap();
        }
        let map = r#"{"schema": "ruharness-project-map", "files": [
            {"path": "a.c", "compiled": "ok", "bytes": 5, "extra": 1,
             "defined_symbols": [{"name": "fa", "kind": "function"},
                                 {"name": "table", "kind": "read-only"}]},
            {"path": "b.c", "compiled": null, "bytes": 1, "defined_symbols": []},
            {"path": "c.c", "compiled": {"reason": "syntax"}, "bytes": 1,
             "defined_symbols": [{"name": "fc", "kind": "function"}]},
            {"path": "d.c", "compiled": "ok", "bytes": 99,
             "defined_symbols": [{"name": "fd", "kind": "function"}]}
        ]}"#;
        std::fs::write(root.join(crate::ledger::PROJECT_MAP_FILE), map).unwrap();
        let got = built_functions(&root).unwrap().unwrap();
        let want: BTreeMap<String, BTreeSet<String>> =
            [("a.c".to_string(), ["fa".to_string()].into_iter().collect())]
                .into_iter()
                .collect();
        assert_eq!(got, want);
        std::fs::write(root.join(crate::ledger::PROJECT_MAP_FILE), "not json").unwrap();
        let err = built_functions(&root).unwrap_err();
        assert!(err.contains("could not be read"), "{err}");
        assert!(!err.contains('\n'), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn record(name: &str, kind: &str, file: &str, signature: &str) -> crate::facts::SymbolRecord {
        crate::facts::SymbolRecord {
            name: name.into(),
            kind: kind.into(),
            file: file.into(),
            visibility: "public".into(),
            signature: signature.into(),
            span: (1, 1),
        }
    }

    /// cmark's shape (the run of 2026-12-08): buffer.c defines a variable
    /// and functions, blocks.c calls them. The variable is the unit's, in
    /// `variables` with its declaration; it is never in `symbols`, never
    /// cuts a piece of its own and never makes a dependency.
    fn shared_facts() -> Facts {
        Facts {
            frontend: "test".into(),
            files: ["buffer.c", "blocks.c", "data.c"]
                .iter()
                .map(|p| crate::facts::FileRecord {
                    path: (*p).into(),
                    hash: String::new(),
                    includes: Vec::new(),
                })
                .collect(),
            symbols: vec![
                record("buf_init", "function", "buffer.c", "void buf_init(void)"),
                record("initbuf", "global", "buffer.c", "unsigned char initbuf[1]"),
                record("parse", "function", "blocks.c", "int parse(void)"),
                // A file with variables and no function cuts no piece.
                record("table", "global", "data.c", "const int table[4]"),
            ],
            refs: vec![crate::facts::RefRecord {
                from: "parse".into(),
                file: "blocks.c".into(),
                to: "buf_init".into(),
                refkind: "call".into(),
                resolved: true,
            }],
        }
    }

    #[test]
    fn a_unit_gets_the_variables_its_files_define_and_never_in_symbols() {
        let units = compute_units(&shared_facts()).unwrap();
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-buffer", "u-blocks"]);
        let buffer = &units[0];
        assert_eq!(buffer.symbols, ["buf_init"]);
        assert_eq!(buffer.interface, ["void buf_init(void)"]);
        assert_eq!(buffer.variables, ["initbuf"]);
        assert_eq!(buffer.variable_interface, ["unsigned char initbuf[1]"]);
        let blocks = &units[1];
        assert_eq!(blocks.symbols, ["parse"]);
        assert!(blocks.variables.is_empty());
        assert_eq!(blocks.depends_on, ["u-buffer"]);
        for u in &units {
            assert!(!u.symbols.iter().any(|s| s == "initbuf" || s == "table"));
        }
    }

    /// With the built map, the build names a unit's variables: a scanned
    /// variable the build does not define goes, one only the build defines
    /// (made through a macro) comes with its bare name; the scan's
    /// declarations are kept for the rest. A unit with a file the map does
    /// not hold keeps the scan's.
    #[test]
    fn the_built_map_filters_and_adds_a_units_variables() {
        let facts = Facts {
            symbols: {
                let mut s = shared_facts().symbols;
                s.push(record("unbuilt", "global", "buffer.c", "int unbuilt"));
                s
            },
            ..shared_facts()
        };
        let mut units = compute_units(&facts).unwrap();
        assert_eq!(units[0].variables, ["initbuf", "unbuilt"]);
        keep_built_variables(
            &mut units,
            &built(&[("buffer.c", &["initbuf", "MACRO_made"])]),
            &facts,
        );
        assert_eq!(units[0].variables, ["initbuf", "MACRO_made"]);
        assert_eq!(
            units[0].variable_interface,
            ["unsigned char initbuf[1]", "MACRO_made"]
        );
        // blocks.c is not in the map: the scan's (none) stay.
        assert!(units[1].variables.is_empty());
        let mut lone = compute_units(&facts).unwrap();
        keep_built_variables(&mut lone, &built(&[]), &facts);
        assert_eq!(lone[0].variables, ["initbuf", "unbuilt"]);
    }

    /// The map's reader puts every data kind with the variables, never a
    /// function; [`built_functions`] reads the same functions as before.
    #[test]
    fn built_symbols_splits_functions_from_variables() {
        let root = scratch("vars");
        std::fs::write(root.join("a.c"), "12345").unwrap();
        let map = r#"{"schema": "ruharness-project-map", "files": [
            {"path": "a.c", "compiled": "ok", "bytes": 5,
             "defined_symbols": [{"name": "fa", "kind": "function"},
                                 {"name": "table", "kind": "read-only"},
                                 {"name": "counter", "kind": "data"},
                                 {"name": "zeroed", "kind": "bss"},
                                 {"name": "shared", "kind": "common"}]}
        ]}"#;
        std::fs::write(root.join(crate::ledger::PROJECT_MAP_FILE), map).unwrap();
        let got = built_symbols(&root).unwrap().unwrap();
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|n| (*n).to_string()).collect()
        };
        assert_eq!(got.functions["a.c"], set(&["fa"]));
        assert_eq!(
            got.variables["a.c"],
            set(&["counter", "shared", "table", "zeroed"])
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// cmark's `u-node` shape (the plan run of 2026-12-09): `a.c` reads
    /// `shared`, which `b.c` defines; `b.c` calls `a_get`; `c.c` holds
    /// `main` and calls `b.c`. A cycle through a variable only.
    fn cycle_facts() -> Facts {
        let call = |from: &str, file: &str, to: &str| crate::facts::RefRecord {
            from: from.into(),
            file: file.into(),
            to: to.into(),
            refkind: "call".into(),
            resolved: true,
        };
        Facts {
            frontend: "test".into(),
            files: ["a.c", "b.c", "c.c", "d.c"]
                .iter()
                .map(|p| crate::facts::FileRecord {
                    path: (*p).into(),
                    hash: String::new(),
                    includes: Vec::new(),
                })
                .collect(),
            symbols: vec![
                record("a_get", "function", "a.c", "int a_get(int x)"),
                record("shared", "global", "b.c", "int shared"),
                record("b_use", "function", "b.c", "int b_use(int n)"),
                record("main", "function", "c.c", "int main(void)"),
                record("d_cb", "function", "d.c", "int d_cb(int x)"),
            ],
            refs: vec![call("b_use", "b.c", "a_get"), call("main", "c.c", "b_use")],
        }
    }

    /// The map of [`cycle_facts`]: what each object defines and needs.
    /// `a.c` also needs `printf` (no unit defines it); `c.c` needs
    /// `shared` too. (Weak needs never reach this far: the map's reader
    /// drops them, [`built_symbols_reads_strong_needs_only`].)
    fn cycle_map() -> Built {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|n| (*n).to_string()).collect()
        };
        let map = |entries: &[(&str, &[&str])]| -> BTreeMap<String, BTreeSet<String>> {
            entries
                .iter()
                .map(|(f, n)| (f.to_string(), set(n)))
                .collect()
        };
        Built {
            changed: BTreeSet::new(),
            functions: map(&[
                ("a.c", &["a_get"]),
                ("b.c", &["b_use"]),
                ("c.c", &["main"]),
                ("d.c", &["d_cb"]),
            ]),
            variables: map(&[
                ("a.c", &[]),
                ("b.c", &["shared"]),
                ("c.c", &[]),
                ("d.c", &[]),
            ]),
            needed: map(&[
                ("a.c", &["shared", "printf"]),
                ("b.c", &["a_get"]),
                ("c.c", &["b_use", "shared", "printf"]),
                ("d.c", &[]),
            ]),
        }
    }

    /// The planning steps `harness plan` runs with a map.
    fn plan_with(facts: &Facts, built: Option<&Built>) -> Vec<ComputedUnit> {
        let mut units = compute_units(facts).unwrap();
        if let Some(built) = built {
            keep_built(&mut units, &built.functions);
            keep_built_variables(&mut units, &built.variables, facts);
            keep_needed(&mut units, built, facts);
        }
        units
    }

    fn by_id<'u>(units: &'u [ComputedUnit], id: &str) -> &'u ComputedUnit {
        units.iter().find(|u| u.id == id).expect(id)
    }

    /// What a piece's object calls in C's library through a macro the scan
    /// does not follow (zstd's pool.c and `ZSTD_pthread_create`) is kept in
    /// `built_calls`: only names the grants read, never one the facts
    /// already show, never one a piece of the project defines, `$…` suffix
    /// stripped; nothing for a piece with a file the map does not hold.
    #[test]
    fn library_calls_the_scan_does_not_see_are_kept_from_the_map() {
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|n| (*n).to_string()).collect()
        };
        let built = Built {
            changed: BTreeSet::new(),
            functions: [
                ("pool.c".to_string(), set(&["POOL_create"])),
                ("own.c".to_string(), set(&["open"])),
            ]
            .into_iter()
            .collect(),
            variables: BTreeMap::new(),
            needed: [
                (
                    "pool.c".to_string(),
                    set(&[
                        "pthread_create",
                        "pthread_join",
                        "calloc",
                        "free",
                        "memcpy",
                        "open",
                        "fopen$DARWIN_EXTSN",
                    ]),
                ),
                ("own.c".to_string(), set(&[])),
            ]
            .into_iter()
            .collect(),
        };
        let facts = Facts {
            frontend: "t".into(),
            refs: vec![crate::facts::RefRecord {
                from: "POOL_create".into(),
                file: "pool.c".into(),
                to: "free".into(),
                refkind: "call".into(),
                resolved: false,
            }],
            ..Facts::default()
        };
        let mut units = vec![
            unit(&["pool.c"], &["POOL_create"]),
            ComputedUnit {
                id: "u-unmapped".into(),
                ..unit(&["pool.c", "gone.c"], &[])
            },
        ];
        keep_built_calls(&mut units, &built, &facts);
        // Not `free` (the facts show it), `memcpy` or `pthread_join` (no
        // grant reads them), nor `open` (the project's own).
        assert_eq!(units[0].built_calls, ["calloc", "fopen", "pthread_create"]);
        assert!(units[1].built_calls.is_empty());
    }

    /// The variable cycle merges nothing: `a.c` and `b.c` stay two pieces,
    /// `a`'s needs `b` and uses its variable, `b` depends on `a` and needs
    /// nothing more; `main`'s unit reaches `b` through its calls, so it
    /// needs nothing, yet uses the variable. Libc's names add nothing.
    #[test]
    fn a_variable_cycle_merges_nothing_and_the_reader_needs_the_definer() {
        let facts = cycle_facts();
        let units = plan_with(&facts, Some(&cycle_map()));
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-a", "u-b", "u-c", "u-d"]);
        let a = by_id(&units, "u-a");
        assert!(a.depends_on.is_empty());
        assert_eq!(a.needs, ["u-b"]);
        assert_eq!(a.uses_variables, ["shared"]);
        let b = by_id(&units, "u-b");
        assert_eq!(b.depends_on, ["u-a"]);
        assert!(b.needs.is_empty());
        assert!(b.uses_variables.is_empty());
        assert_eq!(b.variables, ["shared"]);
        let c = by_id(&units, "u-c");
        assert_eq!(c.depends_on, ["u-b"]);
        assert!(c.needs.is_empty());
        assert_eq!(c.uses_variables, ["shared"]);
        assert!(by_id(&units, "u-d").needs.is_empty());
        // Every function named is a call the scan saw, or none at all.
        assert!(units.iter().all(|u| u.uses_functions.is_empty()));
    }

    /// Written, planned again and adopted onto the plan just written: the
    /// same bytes. The plan loads and orders; `needs` is read back.
    #[test]
    fn a_replan_with_needs_is_stable() {
        let facts = cycle_facts();
        let path = Path::new("plan.toml");
        let first = plan_with(&facts, Some(&cycle_map()));
        let (text, _) = crate::plan::reconcile_to_string(path, None, "t", &first).unwrap();
        let plan = crate::Plan::parse(path, &text).unwrap();
        plan.execution_order().unwrap();
        assert_eq!(plan.unit("u-a").unwrap().needs, ["u-b"]);
        assert_eq!(plan.unit("u-a").unwrap().uses_variables, ["shared"]);
        let mut again = plan_with(&facts, Some(&cycle_map()));
        crate::plan::adopt_existing_ids(&mut again, &plan);
        let (twice, changes) =
            crate::plan::reconcile_to_string(path, Some(&text), "t", &again).unwrap();
        assert_eq!(twice, text);
        assert!(changes.is_empty(), "{changes:?}");
    }

    /// With no map nothing is known: both lists empty, no key written.
    #[test]
    fn with_no_map_neither_list_is_written() {
        let facts = cycle_facts();
        let units = plan_with(&facts, None);
        assert!(units
            .iter()
            .all(|u| u.needs.is_empty() && u.uses_variables.is_empty()));
        let (text, _) =
            crate::plan::reconcile_to_string(Path::new("plan.toml"), None, "t", &units).unwrap();
        assert!(!text.contains("needs"), "{text}");
        assert!(!text.contains("uses_variables"), "{text}");
    }

    /// A unit with a file the map does not hold gets neither list.
    #[test]
    fn a_unit_with_a_file_the_map_lacks_gets_neither_list() {
        let facts = cycle_facts();
        let mut map = cycle_map();
        map.needed.remove("a.c");
        let units = plan_with(&facts, Some(&map));
        let a = by_id(&units, "u-a");
        assert!(a.needs.is_empty() && a.uses_variables.is_empty());
    }

    /// A variable only the `main` unit defines adds nothing: the unit
    /// holding `main` is never linked into another's test.
    #[test]
    fn a_variable_only_main_defines_adds_nothing() {
        let mut facts = cycle_facts();
        for s in facts.symbols.iter_mut().filter(|s| s.name == "shared") {
            s.file = "c.c".into();
        }
        let mut map = cycle_map();
        map.variables.insert("b.c".into(), BTreeSet::new());
        map.variables
            .insert("c.c".into(), ["shared".to_string()].into_iter().collect());
        map.needed.insert(
            "b.c".into(),
            ["a_get", "shared"].iter().map(|s| s.to_string()).collect(),
        );
        let units = plan_with(&facts, Some(&map));
        assert_eq!(by_id(&units, "u-c").variables, ["shared"]);
        for id in ["u-a", "u-b", "u-d"] {
            let u = by_id(&units, id);
            assert!(u.needs.is_empty(), "{id}: {:?}", u.needs);
            assert!(u.uses_variables.is_empty(), "{id}: {:?}", u.uses_variables);
        }
    }

    /// A function named without a call (its address taken: the scan saw
    /// no call, the object needs it) lands in `needs`; a name two units
    /// define brings both.
    #[test]
    fn a_function_named_without_a_call_lands_in_needs() {
        let facts = cycle_facts();
        let mut map = cycle_map();
        let before = plan_with(&facts, Some(&map));
        assert_eq!(by_id(&before, "u-a").needs, ["u-b"]);
        map.needed
            .get_mut("a.c")
            .unwrap()
            .insert("d_cb".to_string());
        let units = plan_with(&facts, Some(&map));
        let a = by_id(&units, "u-a");
        assert!(a.depends_on.is_empty());
        assert_eq!(a.needs, ["u-b", "u-d"]);
        assert_eq!(a.uses_variables, ["shared"]);
        assert_eq!(a.uses_functions, ["d_cb"]);
        // `shared` defined by d.c as well: both definers are needed.
        map.variables
            .insert("d.c".into(), ["shared".to_string()].into_iter().collect());
        map.needed.get_mut("a.c").unwrap().remove("d_cb");
        let units = plan_with(&facts, Some(&map));
        assert_eq!(by_id(&units, "u-a").needs, ["u-b", "u-d"]);
    }

    /// cmark's scanners (2026-12-09): `a.c` calls `d_cb` only through a
    /// header macro, so the scan gives it no dependency and the map says
    /// its object needs `d_cb`: the function is in `uses_functions`. A
    /// function the unit may already call (`c.c` calls `b_use`, `b.c`
    /// calls `a_get`) is not; nor is one only the unit holding `main`
    /// defines; nor a name of the unit's own; nor a variable.
    #[test]
    fn a_function_named_through_a_macro_is_one_the_unit_uses() {
        let facts = cycle_facts();
        let mut map = cycle_map();
        map.functions
            .get_mut("c.c")
            .unwrap()
            .insert("c_only".to_string());
        for name in ["d_cb", "c_only", "a_get"] {
            map.needed.get_mut("a.c").unwrap().insert(name.to_string());
        }
        let units = plan_with(&facts, Some(&map));
        let a = by_id(&units, "u-a");
        assert!(a.depends_on.is_empty());
        assert_eq!(a.uses_functions, ["d_cb"]);
        assert_eq!(a.uses_variables, ["shared"]);
        assert_eq!(a.needs, ["u-b", "u-d"]);
        for id in ["u-b", "u-c", "u-d"] {
            let u = by_id(&units, id);
            assert!(u.uses_functions.is_empty(), "{id}: {:?}", u.uses_functions);
        }
        // Written and planned again: the same bytes, the list read back.
        let path = Path::new("plan.toml");
        let (text, _) = crate::plan::reconcile_to_string(path, None, "t", &units).unwrap();
        assert!(text.contains("uses_functions = [\"d_cb\"]"), "{text}");
        let plan = crate::Plan::parse(path, &text).unwrap();
        assert_eq!(plan.unit("u-a").unwrap().uses_functions, ["d_cb"]);
        let mut again = plan_with(&facts, Some(&map));
        crate::plan::adopt_existing_ids(&mut again, &plan);
        let (twice, changes) =
            crate::plan::reconcile_to_string(path, Some(&text), "t", &again).unwrap();
        assert_eq!(twice, text);
        assert!(changes.is_empty(), "{changes:?}");
        // With no map, nothing is known and no key is written.
        let bare = plan_with(&facts, None);
        assert!(bare.iter().all(|u| u.uses_functions.is_empty()));
        let (text, _) = crate::plan::reconcile_to_string(path, None, "t", &bare).unwrap();
        assert!(!text.contains("uses_functions"), "{text}");
    }

    /// Callable names and the map's names meet in one spelling, the link's:
    /// a build that renames `b_use` to `NS_b_use` gives `u-c` (which calls
    /// it) nothing to use, as its object needs `NS_b_use`, the name its Rust
    /// may already call; a unit that names it only through a macro uses
    /// `NS_b_use`, never the source's name.
    #[test]
    fn a_renamed_function_is_compared_by_its_link_name() {
        let facts = cycle_facts();
        let mut map = cycle_map();
        map.functions
            .insert("b.c".into(), ["NS_b_use".to_string()].into_iter().collect());
        map.needed.insert(
            "c.c".into(),
            ["NS_b_use", "shared", "printf"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        );
        map.needed
            .get_mut("d.c")
            .unwrap()
            .insert("NS_b_use".to_string());
        let units = plan_with(&facts, Some(&map));
        let b = by_id(&units, "u-b");
        assert_eq!(
            b.link_names.get("b_use").map(String::as_str),
            Some("NS_b_use")
        );
        assert!(by_id(&units, "u-c").uses_functions.is_empty());
        assert_eq!(by_id(&units, "u-d").uses_functions, ["NS_b_use"]);
    }

    /// zstd's dibio.c (2026-12-19): it reaches u-timefn through what it
    /// calls, yet calls `UTIL_getTime` only inside a macro, so the request
    /// for its Rust, which lists the calls the scan saw, left it out. Here
    /// `c.c` reaches `u-a` through `u-b` and its object needs `a_get`, which
    /// the scan never saw it call: `a_get` is in its `uses_functions`. A
    /// call the scan sees from a header `c.c` includes is listed already,
    /// so it adds nothing; nor does `b_use`, which `c.c` calls itself.
    #[test]
    fn a_reachable_function_called_only_through_a_macro_is_one_the_unit_uses() {
        let mut facts = cycle_facts();
        let mut map = cycle_map();
        map.needed
            .get_mut("c.c")
            .unwrap()
            .insert("a_get".to_string());
        let units = plan_with(&facts, Some(&map));
        let c = by_id(&units, "u-c");
        assert_eq!(c.depends_on, ["u-b"]);
        assert!(c.needs.is_empty());
        assert_eq!(c.uses_functions, ["a_get"]);
        // The call seen in a header of its include closure.
        facts.files.push(crate::facts::FileRecord {
            path: "c.h".into(),
            hash: String::new(),
            includes: Vec::new(),
        });
        facts
            .files
            .iter_mut()
            .find(|f| f.path == "c.c")
            .unwrap()
            .includes
            .push("c.h".into());
        facts.refs.push(crate::facts::RefRecord {
            from: "c_inline".into(),
            file: "c.h".into(),
            to: "a_get".into(),
            refkind: "call".into(),
            resolved: true,
        });
        let units = plan_with(&facts, Some(&map));
        assert!(by_id(&units, "u-c").uses_functions.is_empty());
    }

    /// The map's reader keeps a file's strong needs and drops its weak
    /// ones; a map written before `needed_symbols` reads as needing nothing.
    #[test]
    fn built_symbols_reads_strong_needs_only() {
        let root = scratch("needs");
        std::fs::write(root.join("a.c"), "12345").unwrap();
        std::fs::write(root.join("b.c"), "1").unwrap();
        let map = r#"{"schema": "ruharness-project-map", "files": [
            {"path": "a.c", "compiled": "ok", "bytes": 5,
             "defined_symbols": [{"name": "fa", "kind": "function"}],
             "needed_symbols": [{"name": "shared"}, {"name": "maybe", "weak": true},
                                {"name": "printf", "weak": false}]},
            {"path": "b.c", "compiled": "ok", "bytes": 1, "defined_symbols": []}
        ]}"#;
        std::fs::write(root.join(crate::ledger::PROJECT_MAP_FILE), map).unwrap();
        let got = built_symbols(&root).unwrap().unwrap();
        let want: BTreeSet<String> = ["printf", "shared"].iter().map(|s| s.to_string()).collect();
        assert_eq!(got.needed["a.c"], want);
        assert!(got.needed["b.c"].is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The scan's cross-check against the compiler: what the object defines
    /// and the scan did not find, sorted; a name only the scan has is no
    /// gap; a prefix the build puts on every renamed name explains them.
    #[test]
    fn what_the_compiler_made_and_the_scan_did_not_find() {
        let names = |v: &[&str]| -> Vec<String> { v.iter().map(|s| s.to_string()).collect() };
        let set = |v: &[&str]| -> BTreeSet<String> { v.iter().map(|s| s.to_string()).collect() };
        assert_eq!(
            not_scanned(&names(&["helper"]), &set(&["main", "helper"])),
            ["main"]
        );
        assert!(not_scanned(&names(&["a", "only_under_if"]), &set(&["a"])).is_empty());
        assert!(not_scanned(
            &names(&["XXH32", "XXH64"]),
            &set(&["LZ4_XXH32", "LZ4_XXH64"])
        )
        .is_empty());
        assert_eq!(not_scanned(&names(&[]), &set(&["b", "a"])), ["a", "b"]);
    }

    /// The facts of a header-implemented library (zstd's xxhash, the run of
    /// 2026-12-19): `impl.c` only includes `hash.h`, where the scan found
    /// the public `hash_once` and `hash_more` (and `hash_wide`, under an
    /// `#if` the build leaves out); `user.c` calls `hash_more`.
    fn header_library() -> Facts {
        let file = |path: &str, includes: &[&str]| crate::facts::FileRecord {
            path: path.into(),
            hash: String::new(),
            includes: includes.iter().map(|s| s.to_string()).collect(),
        };
        let call = |from: &str, file: &str, to: &str| crate::facts::RefRecord {
            from: from.into(),
            file: file.into(),
            to: to.into(),
            refkind: "call".into(),
            resolved: true,
        };
        Facts {
            frontend: "test".into(),
            files: vec![
                file("hash.h", &[]),
                file("impl.c", &["hash.h"]),
                file("user.c", &["hash.h"]),
            ],
            symbols: vec![
                record(
                    "hash_once",
                    "function",
                    "hash.h",
                    "unsigned hash_once(unsigned x)",
                ),
                record(
                    "hash_more",
                    "function",
                    "hash.h",
                    "unsigned hash_more(unsigned x)",
                ),
                record(
                    "hash_wide",
                    "function",
                    "hash.h",
                    "unsigned hash_wide(unsigned x)",
                ),
                record("user", "function", "user.c", "int user(int x)"),
            ],
            refs: vec![
                call("hash_more", "hash.h", "hash_once"),
                call("user", "user.c", "hash_more"),
            ],
        }
    }

    /// A header's functions that the build compiles into one C file, under
    /// a name a `-D` flag and a macro put a prefix on (`-DNS=my_`): that
    /// file's, under the built name; the file gets a piece holding them,
    /// the piece calling them depends on it, and the scan's cross-check has
    /// nothing left to say. The facts themselves are not changed.
    #[test]
    fn a_header_function_the_build_compiles_into_a_c_file_is_that_files() {
        let facts = header_library();
        let made = built(&[
            ("impl.c", &["my_hash_more", "my_hash_once"]),
            ("user.c", &["user"]),
        ]);
        let placed = header_functions(&facts, &made);
        let got: Vec<(&str, &str, &str, &str)> = placed
            .iter()
            .map(|p| {
                (
                    p.file.as_str(),
                    p.header.as_str(),
                    p.name.as_str(),
                    p.built.as_str(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("impl.c", "hash.h", "hash_more", "my_hash_more"),
                ("impl.c", "hash.h", "hash_once", "my_hash_once"),
            ]
        );
        let planning = placing_header_functions(&facts, &placed);
        assert_eq!(
            facts,
            header_library(),
            "the facts themselves are untouched"
        );
        let mut units = compute_units(&planning).unwrap();
        keep_built(&mut units, &made);
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-impl", "u-user"]);
        assert_eq!(units[0].files, ["impl.c"]);
        assert_eq!(units[0].symbols, ["hash_once", "hash_more"]);
        assert_eq!(
            units[0].interface,
            [
                "unsigned hash_once(unsigned x)",
                "unsigned hash_more(unsigned x)"
            ]
        );
        assert_eq!(
            units[0].link_names,
            names(&[("hash_more", "my_hash_more"), ("hash_once", "my_hash_once")])
        );
        assert!(units[0].build_only.is_empty() && units[0].not_built.is_empty());
        assert_eq!(units[1].depends_on, ["u-impl"]);
        // The scan's cross-check reads the file's own names and the placed.
        let scanned: Vec<String> = placed.iter().map(|p| p.name.clone()).collect();
        assert!(not_scanned(&scanned, &made["impl.c"]).is_empty());

        // Built under their own names: the same, with no rename.
        let plain = built(&[
            ("impl.c", &["hash_more", "hash_once"]),
            ("user.c", &["user"]),
        ]);
        let placed = header_functions(&facts, &plain);
        assert_eq!(placed.len(), 2);
        assert!(placed
            .iter()
            .all(|p| p.name == p.built && p.file == "impl.c"));
    }

    /// Nothing is placed that the build does not clearly say: a header
    /// function two C files define, a name no single prefix explains, a
    /// header the file does not include, a file the map lacks.
    #[test]
    fn a_header_function_is_placed_only_where_the_build_is_clear() {
        let facts = header_library();
        // Two objects define it: nobody's.
        let both = built(&[
            ("impl.c", &["hash_once"]),
            ("user.c", &["user", "hash_once"]),
        ]);
        assert!(header_functions(&facts, &both).is_empty());
        // Names no single prefix explains: nothing renamed is placed.
        let odd = built(&[
            ("impl.c", &["my_hash_once", "other_hash_more"]),
            ("user.c", &["user"]),
        ]);
        assert!(header_functions(&facts, &odd).is_empty());
        // A header the file does not include.
        let mut apart = header_library();
        apart.files[1].includes.clear();
        let made = built(&[("impl.c", &["my_hash_once"]), ("user.c", &["user"])]);
        assert!(header_functions(&apart, &made).is_empty());
        // No word on the file.
        assert!(header_functions(&facts, &built(&[("user.c", &["user"])])).is_empty());
    }

    /// A program of `files` (path, size on disk), each defining the public
    /// functions of `defines`, with `calls` (from file, to function).
    fn program(defines: &[(&str, &[&str])], calls: &[(&str, &str)]) -> Facts {
        Facts {
            frontend: "test".into(),
            files: defines
                .iter()
                .map(|(path, _)| crate::facts::FileRecord {
                    path: (*path).into(),
                    hash: format!("blake3:{path}"),
                    includes: Vec::new(),
                })
                .collect(),
            symbols: defines
                .iter()
                .flat_map(|(path, names)| {
                    names
                        .iter()
                        .map(|n| record(n, "function", path, &format!("int {n}(int x)")))
                })
                .collect(),
            refs: calls
                .iter()
                .map(|(file, to)| crate::facts::RefRecord {
                    from: format!("in_{file}"),
                    file: (*file).into(),
                    to: (*to).into(),
                    refkind: "call".into(),
                    resolved: true,
                })
                .collect(),
        }
    }

    /// The pieces of `facts` when every file is `size` bytes long and a
    /// circle may hold `limit`, the files of `worked_on` being units already
    /// worked on.
    fn cut_at(
        facts: &Facts,
        size: Option<u64>,
        limit: u64,
        worked_on: &[&[&str]],
    ) -> Vec<ComputedUnit> {
        let cutting = Cutting {
            limit,
            size_of: &|_| size,
            is_part: &|_| false,
            units: worked_on
                .iter()
                .map(|files| Held {
                    files: files.iter().copied().collect(),
                    worked_on: true,
                })
                .collect(),
        };
        compute_units_with(
            facts,
            &mut |files| facts.include_closure(files),
            Some(&cutting),
        )
        .unwrap()
    }

    /// The plan file of `units`, planned for the first time.
    fn written(units: &[ComputedUnit]) -> (String, Vec<String>) {
        crate::plan::reconcile_to_string(Path::new("plan.toml"), None, "t", units).unwrap()
    }

    fn list(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    /// `u.c` calls `leaf.c`; `a.c` and `b.c` call each other; `top.c` calls
    /// `a.c`; `b.c` calls `leaf.c`.
    fn two_in_a_circle() -> Facts {
        program(
            &[
                ("a.c", &["a_one", "a_two"]),
                ("b.c", &["b_one"]),
                ("leaf.c", &["leaf"]),
                ("top.c", &["top"]),
            ],
            &[
                ("a.c", "b_one"),
                ("b.c", "a_one"),
                ("b.c", "a_two"),
                ("b.c", "leaf"),
                ("top.c", "a_one"),
            ],
        )
    }

    /// A hub that calls four outer files, each of which calls one function
    /// of it back (zstd's compress library, nearly). `hub` is the hub's path.
    fn star(hub: &str) -> Facts {
        program(
            &[
                (hub, &["hub", "back_1", "back_2", "back_3"]),
                ("src/w.c", &["w"]),
                ("src/x.c", &["x"]),
                ("src/y.c", &["y"]),
                ("src/z.c", &["z"]),
            ],
            &[
                (hub, "w"),
                (hub, "x"),
                (hub, "y"),
                (hub, "z"),
                ("src/w.c", "back_1"),
                ("src/x.c", "back_2"),
                ("src/y.c", "back_3"),
                ("src/z.c", "back_1"),
            ],
        )
    }

    /// A circle that fits, one whose files cannot be sized, one that is
    /// never to be cut (`0`), one already worked on as one piece and one
    /// that holds `main`: one piece, and the plan file is byte for byte the
    /// one the facts alone give.
    #[test]
    fn a_circle_that_is_not_to_be_cut_stays_one_piece() {
        let facts = two_in_a_circle();
        let whole = compute_units(&facts).unwrap();
        let ids: Vec<&str> = whole.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-leaf", "u-a-b", "u-top"]);
        let before = written(&whole);
        assert!(!before.0.contains("cut_with"), "{}", before.0);
        // Exactly the limit still fits.
        assert_eq!(written(&cut_at(&facts, Some(50_000), 100_000, &[])), before);
        assert_eq!(written(&cut_at(&facts, Some(50_000), 0, &[])), before);
        assert_eq!(written(&cut_at(&facts, None, 10_000, &[])), before);
        let worked_on: &[&[&str]] = &[&["leaf.c"], &["a.c", "b.c"]];
        let kept = cut_at(&facts, Some(50_000), 10_000, worked_on);
        assert_eq!(written(&kept), before);
        // Two units that hold one file each are no piece worked on whole.
        let apart = cut_at(&facts, Some(50_000), 10_000, &[&["a.c"], &["b.c"]]);
        assert_eq!(apart.len(), 4);

        let mut start = two_in_a_circle();
        start
            .symbols
            .push(record("main", "function", "a.c", "int main(void)"));
        let kept = cut_at(&start, Some(50_000), 10_000, &[]);
        assert_eq!(written(&kept), written(&compute_units(&start).unwrap()));
    }

    /// A circle over the limit: one piece per file. Of `a.c` (which calls
    /// one function of `b.c`) and `b.c` (two of `a.c`), `a.c` goes first;
    /// its call to `b.c` is in `needs` and `uses_functions`, not in
    /// `depends_on`; calls to and from the rest of the program order the
    /// pieces as ever, each through the file that makes them.
    #[test]
    fn a_circle_over_the_limit_is_cut_into_its_files() {
        let facts = two_in_a_circle();
        let units = cut_at(&facts, Some(50_001), 100_000, &[]);
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-a", "u-leaf", "u-b", "u-top"]);
        let a = by_id(&units, "u-a");
        assert_eq!(a.files, ["a.c"]);
        assert_eq!(a.symbols, ["a_one", "a_two"]);
        assert!(a.depends_on.is_empty());
        assert_eq!(a.needs, ["u-b"]);
        assert_eq!(a.uses_functions, ["b_one"]);
        let cut = a.cut.as_ref().unwrap();
        assert_eq!(cut.with, ["u-b"]);
        assert_eq!(
            cut.why,
            CutReason::TooLarge {
                bytes: 100_002,
                limit: 100_000
            }
        );
        let b = by_id(&units, "u-b");
        assert_eq!(b.depends_on, ["u-a", "u-leaf"]);
        assert!(b.needs.is_empty() && b.uses_functions.is_empty());
        assert_eq!(b.cut.as_ref().unwrap().with, ["u-a"]);
        assert_eq!(by_id(&units, "u-top").depends_on, ["u-a"]);
        for id in ["u-leaf", "u-top"] {
            assert!(by_id(&units, id).cut.is_none());
        }
        let (text, said) = written(&units);
        assert_eq!(
            said[0],
            "units u-a, u-b: cut apart. Their files call each other in a circle and hold 100,002 \
             bytes together, more than one question can carry (the limit is 100,000; [plan] \
             cut_cycles_above_bytes in harness.toml changes it)"
        );
        let plan = Plan::parse(Path::new("plan.toml"), &text).unwrap();
        plan.execution_order().unwrap();
        assert_eq!(plan.unit("u-a").unwrap().cut_with, ["u-b"]);
        // Its test links what it calls back into, and its Rust may call it.
        let a = plan.unit("u-a").unwrap();
        let linked: Vec<&str> = crate::deps::transitive(&plan, a)
            .unwrap()
            .into_iter()
            .map(|u| u.id.as_str())
            .collect();
        assert_eq!(linked, ["u-leaf", "u-b"]);
        assert_eq!(
            crate::deps::nameable(Some(&plan), a).unwrap().functions,
            ["b_one"]
        );
    }

    /// The outer files of a star go first, in path order, and the hub last:
    /// it calls four of them, each of them one function of it. With one
    /// outer file left the two call one function of each other, and the
    /// smaller path goes first: a hub whose path sorts before that file's
    /// goes before it.
    #[test]
    fn a_star_is_cut_with_its_hub_last() {
        let units = cut_at(&star("src/zhub.c"), Some(30_000), 100_000, &[]);
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-w", "u-x", "u-y", "u-z", "u-zhub"]);
        for (id, back) in [
            ("u-w", "back_1"),
            ("u-x", "back_2"),
            ("u-y", "back_3"),
            ("u-z", "back_1"),
        ] {
            let u = by_id(&units, id);
            assert!(u.depends_on.is_empty(), "{id}");
            assert_eq!(u.needs, ["u-zhub"], "{id}");
            assert_eq!(u.uses_functions, [back], "{id}");
            assert_eq!(u.cut.as_ref().unwrap().with.len(), 4, "{id}");
        }
        let hub = by_id(&units, "u-zhub");
        assert_eq!(hub.depends_on, ["u-w", "u-x", "u-y", "u-z"]);
        assert!(hub.needs.is_empty() && hub.uses_functions.is_empty());
        assert_eq!(hub.cut.as_ref().unwrap().with, ["u-w", "u-x", "u-y", "u-z"]);
        let (text, _) = written(&units);
        let plan = Plan::parse(Path::new("plan.toml"), &text).unwrap();
        plan.execution_order().unwrap();

        let units = cut_at(&star("src/hub.c"), Some(30_000), 100_000, &[]);
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-w", "u-x", "u-y", "u-hub", "u-z"]);
        assert_eq!(by_id(&units, "u-hub").needs, ["u-z"]);
        assert_eq!(by_id(&units, "u-z").depends_on, ["u-hub"]);
    }

    /// The order counts distinct functions, not calls, and only of the files
    /// not yet placed: once `c.c` (one call) is placed, `a.c`, which calls
    /// three functions of it and one of `b.c`, goes before `b.c`, which
    /// calls two of `a.c`.
    #[test]
    fn the_order_in_a_circle_counts_functions_of_the_files_still_to_place() {
        let facts = program(
            &[
                ("a.c", &["a_1", "a_2"]),
                ("b.c", &["b_1"]),
                ("c.c", &["c_1", "c_2", "c_3"]),
            ],
            &[
                ("a.c", "c_1"),
                ("a.c", "c_2"),
                ("a.c", "c_3"),
                ("a.c", "b_1"),
                ("b.c", "a_1"),
                ("b.c", "a_2"),
                ("c.c", "a_1"),
                ("c.c", "a_1"),
            ],
        );
        let units = cut_at(&facts, Some(50_000), 100_000, &[]);
        let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
        assert_eq!(ids, ["u-c", "u-a", "u-b"]);
        assert_eq!(by_id(&units, "u-c").needs, ["u-a"]);
        assert_eq!(by_id(&units, "u-a").depends_on, ["u-c"]);
        assert_eq!(by_id(&units, "u-a").needs, ["u-b"]);
        assert_eq!(by_id(&units, "u-b").depends_on, ["u-a"]);
    }

    /// The same facts in another order give the same pieces, order and
    /// lists.
    #[test]
    fn a_cut_does_not_depend_on_the_order_of_the_facts() {
        let shown = |facts: &Facts| -> Vec<String> {
            cut_at(facts, Some(50_000), 60_000, &[])
                .into_iter()
                .map(|mut u| {
                    // The plan lists functions as the facts do.
                    u.symbols.sort();
                    u.interface.sort();
                    format!("{u:?}")
                })
                .collect()
        };
        for facts in [star("src/hub.c"), two_in_a_circle()] {
            let mut turned = facts.clone();
            turned.files.reverse();
            turned.symbols.reverse();
            turned.refs.reverse();
            assert_eq!(shown(&turned), shown(&facts));
            turned.refs.rotate_left(2);
            turned.symbols.rotate_left(1);
            assert_eq!(shown(&turned), shown(&facts));
        }
    }

    /// What the build says replaces the calls back the scan saw, for a piece
    /// the map holds: `a.c`'s call to `b_one` is under an `#if` the build
    /// leaves out, and its object names `b_two`. A piece the map does not
    /// hold keeps the scan's, a renamed function under its built name.
    #[test]
    fn the_build_replaces_the_calls_back_only_where_the_map_holds_the_piece() {
        let facts = program(
            &[("a.c", &["a_one"]), ("b.c", &["b_one", "b_two"])],
            &[("a.c", "b_one"), ("b.c", "a_one")],
        );
        let units = cut_at(&facts, Some(50_000), 60_000, &[]);
        assert_eq!(by_id(&units, "u-a").needs, ["u-b"]);
        assert_eq!(by_id(&units, "u-a").uses_functions, ["b_one"]);
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|n| (*n).to_string()).collect()
        };
        let map = |a_needs: Option<&[&str]>, b_defines: &[&str]| {
            let mut map = Built {
                changed: BTreeSet::new(),
                functions: built(&[("b.c", b_defines)]),
                variables: built(&[("b.c", &[])]),
                needed: built(&[("b.c", &["a_one"])]),
            };
            if let Some(names) = a_needs {
                map.functions.insert("a.c".into(), set(&["a_one"]));
                map.variables.insert("a.c".into(), set(&[]));
                map.needed.insert("a.c".into(), set(names));
            }
            map
        };
        let judged = |map: &Built| {
            let mut units = units.clone();
            keep_built(&mut units, &map.functions);
            keep_needed(&mut units, map, &facts);
            units
        };
        // Held: the build's word.
        let held = judged(&map(Some(&["b_two"]), &["b_one", "b_two"]));
        assert_eq!(by_id(&held, "u-a").needs, ["u-b"]);
        assert_eq!(by_id(&held, "u-a").uses_functions, ["b_two"]);
        let gone = judged(&map(Some(&["printf"]), &["b_one", "b_two"]));
        assert!(by_id(&gone, "u-a").needs.is_empty());
        assert!(by_id(&gone, "u-a").uses_functions.is_empty());
        // Not held: the scan's.
        let kept = judged(&map(None, &["b_one", "b_two"]));
        assert_eq!(by_id(&kept, "u-a").needs, ["u-b"]);
        assert_eq!(by_id(&kept, "u-a").uses_functions, ["b_one"]);
        assert!(by_id(&kept, "u-a").uses_variables.is_empty());
        let renamed = judged(&map(None, &["NS_b_one", "NS_b_two"]));
        assert_eq!(by_id(&renamed, "u-a").uses_functions, ["NS_b_one"]);
        // `b.c` calls nothing back, whoever says so.
        assert_eq!(by_id(&kept, "u-b").depends_on, ["u-a"]);
        assert!(by_id(&kept, "u-b").needs.is_empty());
    }

    /// A pending piece whose circle is cut goes from the plan, and the
    /// change lines say why and what replaced it; none of the new pieces
    /// takes its id. A piece the plan set aside that names it is given the
    /// new ones, so the plan still loads. Planned again: no change. Cut no
    /// more: one line for each piece that says so.
    #[test]
    fn a_pending_merged_piece_is_replaced_by_the_pieces_cut_from_it() {
        let path = Path::new("plan.toml");
        let facts = two_in_a_circle();
        let (merged, _) = written(&compute_units(&facts).unwrap());
        let merged = format!(
            "{merged}\n[[unit]]\nid = \"u-old\"\nstatus = \"blocked\"\nfiles = [\"old.c\"]\n\
             depends_on = [\"u-a-b\", \"u-leaf\"]\nneeds = [\"u-a-b\"]\n"
        );
        let plan = Plan::parse(path, &merged).unwrap();
        plan.execution_order().unwrap();
        let mut units = cut_at(&facts, Some(50_001), 100_000, &[]);
        crate::plan::adopt_existing_ids(&mut units, &plan);
        let (text, said) =
            crate::plan::reconcile_to_string(path, Some(&merged), "t", &units).unwrap();
        assert_eq!(
            said,
            [
                "units u-a, u-b: cut apart. Their files call each other in a circle and hold \
                 100,002 bytes together, more than one question can carry (the limit is 100,000; \
                 [plan] cut_cycles_above_bytes in harness.toml changes it)",
                "unit u-a-b: replaced by u-a, u-b (cut apart)",
                "unit u-a: added (pending)",
                "unit u-b: added (pending)",
            ]
        );
        let cut = Plan::parse(path, &text).unwrap();
        cut.execution_order().unwrap();
        assert!(cut.unit("u-a-b").is_err(), "{text}");
        assert!(text.contains("cut_with = [\"u-b\"]"), "{text}");
        let old = cut.unit("u-old").unwrap();
        assert_eq!(old.depends_on, list(&["u-a", "u-b", "u-leaf"]));
        assert_eq!(old.needs, list(&["u-a", "u-b"]));
        // Again: nothing to say, the same bytes.
        let mut again = cut_at(&facts, Some(50_001), 100_000, &[]);
        crate::plan::adopt_existing_ids(&mut again, &cut);
        let (twice, said) =
            crate::plan::reconcile_to_string(path, Some(&text), "t", &again).unwrap();
        assert_eq!(twice, text);
        assert!(said.is_empty(), "{said:?}");
        // The circle is broken in the C itself (`a.c` calls `b.c` no more).
        let mut open = two_in_a_circle();
        open.refs.retain(|r| r.to != "b_one");
        let mut units = cut_at(&open, Some(50_001), 100_000, &[]);
        crate::plan::adopt_existing_ids(&mut units, &cut);
        let (text, said) =
            crate::plan::reconcile_to_string(path, Some(&text), "t", &units).unwrap();
        assert!(!text.contains("cut_with"), "{text}");
        for id in ["u-a", "u-b"] {
            let line = format!("unit {id}: no longer one of a call circle cut apart");
            assert!(said.contains(&line), "{said:?}");
        }
    }

    /// `text` planned again as `harness plan` does it, every file `size`
    /// bytes long and a circle holding at most `limit`: the new plan and the
    /// change lines.
    fn replan(facts: &Facts, size: u64, limit: u64, text: &str) -> (String, Vec<String>) {
        let path = Path::new("plan.toml");
        let plan = Plan::parse(path, text).unwrap();
        let cutting = Cutting {
            limit,
            size_of: &|_| Some(size),
            is_part: &|_| false,
            units: held_units(&plan),
        };
        let mut units = compute_units_with(
            facts,
            &mut |files| facts.include_closure(files),
            Some(&cutting),
        )
        .unwrap();
        crate::plan::adopt_existing_ids(&mut units, &plan);
        let (text, said) = crate::plan::reconcile_to_string(path, Some(text), "t", &units).unwrap();
        Plan::parse(path, &text).unwrap().execution_order().unwrap();
        (text, said)
    }

    /// Every unit of a plan with its status, in the plan's order.
    fn statuses(text: &str) -> Vec<(String, &'static str)> {
        let plan = Plan::parse(Path::new("plan.toml"), text).unwrap();
        plan.units
            .iter()
            .map(|u| (u.id.clone(), u.status.as_str()))
            .collect()
    }

    /// `text` with the table of `id` taken out, as a person deletes it.
    fn without(text: &str, id: &str) -> String {
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        let units = doc["unit"].as_array_of_tables_mut().unwrap();
        units.retain(|t| t["id"].as_str() != Some(id));
        doc.to_string()
    }

    const KEPT_APART: &str = "units u-a, u-b: kept apart. Their files call each other in a circle \
        and would be one piece under the present limit, but the plan already holds them apart; \
        delete those units from plan.toml to plan them as one";

    /// A cut once made stays: with the limit raised, or `0`, no piece is
    /// merged, renamed or blocked, pending or verified, and the plan says
    /// why each time. Deleting the pieces plans the circle as one.
    #[test]
    fn a_circle_the_plan_holds_apart_stays_apart_whatever_the_limit() {
        let facts = two_in_a_circle();
        let (pending, _) = written(&cut_at(&facts, Some(50_001), 100_000, &[]));
        let verified = pending.replace("status = \"pending\"", "status = \"verified\"");
        let one = pending.replacen("status = \"pending\"", "status = \"verified\"", 1);
        for text in [&pending, &verified, &one] {
            for limit in [200_000, 0] {
                let (now, said) = replan(&facts, 50_001, limit, text);
                assert_eq!(said, [KEPT_APART], "{limit}");
                assert_eq!(&now, text, "{limit}");
                assert_eq!(replan(&facts, 50_001, limit, &now).1, [KEPT_APART]);
            }
            // Back under the first limit: nothing to say.
            assert!(replan(&facts, 50_001, 100_000, text).1.is_empty());
        }
        let deleted = without(&without(&verified, "u-a"), "u-b");
        let (now, _) = replan(&facts, 50_001, 0, &deleted);
        assert_eq!(
            statuses(&now),
            [
                ("u-leaf".to_string(), "verified"),
                ("u-top".to_string(), "verified"),
                ("u-a-b".to_string(), "pending"),
            ]
        );
    }

    /// A circle the C closes through pieces the plan holds apart: each unit
    /// stays the piece it is, one of two files too, within the limit (none
    /// would survive a merge but one). Over the limit only a unit someone
    /// worked on keeps its two files.
    #[test]
    fn a_circle_closed_through_existing_units_keeps_each_of_them() {
        let mut facts = two_in_a_circle();
        let (text, _) = written(&compute_units(&facts).unwrap());
        // `a.c` calls `top.c` now: `a.c`, `b.c` and `top.c` are a circle.
        facts.refs.push(crate::facts::RefRecord {
            from: "a_one".into(),
            file: "a.c".into(),
            to: "top".into(),
            refkind: "call".into(),
            resolved: true,
        });
        let kept = "units u-a-b, u-top: kept apart. Their files call each other in a circle and \
            would be one piece under the present limit, but the plan already holds them apart; \
            delete those units from plan.toml to plan them as one";
        let (now, said) = replan(&facts, 1_000, 100_000, &text);
        assert_eq!(said[0], kept);
        assert!(said.iter().all(|l| !l.contains("blocked")), "{said:?}");
        let ids =
            |text: &str| -> Vec<String> { statuses(text).into_iter().map(|(id, _)| id).collect() };
        assert_eq!(ids(&now), ["u-leaf", "u-a-b", "u-top"]);
        let plan = Plan::parse(Path::new("plan.toml"), &now).unwrap();
        let ab = plan.unit("u-a-b").unwrap();
        assert_eq!(ab.files, ["a.c", "b.c"]);
        assert_eq!(ab.depends_on, ["u-leaf"]);
        assert_eq!(ab.needs, ["u-top"]);
        assert_eq!(ab.uses_functions, ["top"]);
        assert_eq!(plan.unit("u-top").unwrap().depends_on, ["u-a-b"]);

        let worked = text.replace("status = \"pending\"", "status = \"verified\"");
        let (now, said) = replan(&facts, 50_000, 100_000, &worked);
        assert!(
            said[0].starts_with("units u-a-b, u-top: cut apart."),
            "{said:?}"
        );
        assert_eq!(statuses(&now), statuses(&worked));
        let (now, _) = replan(&facts, 50_000, 100_000, &text);
        assert_eq!(ids(&now), ["u-leaf", "u-top", "u-a", "u-b"]);
    }

    /// A piece someone worked on whose files no longer call each other in a
    /// circle is set aside, in words that say so. When the circle comes
    /// back, the pieces its files became stay, whatever the limit, and the
    /// plan says how to have the old piece back; when they are deleted it
    /// is pending again.
    #[test]
    fn a_piece_whose_circle_is_gone_is_set_aside_and_can_come_back() {
        let facts = two_in_a_circle();
        let (text, _) = written(&compute_units(&facts).unwrap());
        let text = text.replace("status = \"pending\"", "status = \"verified\"");
        let mut open = facts.clone();
        open.refs.retain(|r| r.to != "b_one");
        let (gone, said) = replan(&open, 1_000, 100_000, &text);
        let aside = "unit u-a-b: set aside (blocked). Its files no longer call each other in a \
            circle, so each is now a piece of its own: u-a, u-b. The work done on it as one piece \
            stays in its folder and no longer counts";
        assert!(said.iter().any(|l| l == aside), "{said:?}");
        // Not as one whose files are gone, in either of the words of that.
        let gone_words = "no longer among the program's files";
        assert!(!said.iter().any(|l| l.contains(gone_words)), "{said:?}");
        assert!(
            !said.contains(&crate::plan::set_aside_line("u-a-b")),
            "{said:?}"
        );
        assert!(
            gone.contains("status = \"blocked\" # planner: its files are other pieces now"),
            "{gone}"
        );
        let after = [
            ("u-leaf".to_string(), "verified"),
            ("u-a-b".to_string(), "blocked"),
            ("u-top".to_string(), "verified"),
            ("u-a".to_string(), "pending"),
            ("u-b".to_string(), "pending"),
        ];
        assert_eq!(statuses(&gone), after);
        // It is no piece of the program any more: its files' pieces are.
        let why = |text: &str, id: &str| {
            let plan = Plan::parse(Path::new("plan.toml"), text).unwrap();
            crate::program::no_piece(Some(&open), &plan, plan.unit(id).unwrap()).map(|n| n.words())
        };
        assert_eq!(
            why(&gone, "u-a-b").as_deref(),
            Some("its C now belongs to other pieces: u-a and u-b")
        );
        assert_eq!(why(&gone, "u-a"), None);
        // Nothing changed: nothing to say, and the old piece stays aside.
        let (again, said) = replan(&open, 1_000, 100_000, &gone);
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(again, gone);

        // The circle is back, within the limit and over it.
        let (back, said) = replan(&facts, 1_000, 100_000, &gone);
        assert_eq!(statuses(&back), after);
        assert_eq!(
            said[0],
            format!("{KEPT_APART} (u-a-b, set aside before, is then that piece again)")
        );
        let (back, said) = replan(&facts, 50_001, 100_000, &gone);
        assert_eq!(statuses(&back), after);
        assert!(
            said[0].starts_with("units u-a, u-b: cut apart.")
                && said[0].ends_with(
                    ". u-a-b, set aside when they no longer did, stays set aside; delete u-a, \
                     u-b from plan.toml to have it back as one piece"
                ),
            "{said:?}"
        );
        let deleted = without(&without(&back, "u-a"), "u-b");
        for size in [1_000, 50_001] {
            let (whole, said) = replan(&facts, size, 100_000, &deleted);
            assert!(
                said.contains(
                    &"unit u-a-b: pending again (its files are one piece again)".to_string()
                ),
                "{said:?}"
            );
            assert_eq!(statuses(&whole)[1], ("u-a-b".to_string(), "pending"));
            assert_eq!(statuses(&whole).len(), 3);
            assert!(!whole.contains("# planner"), "{whole}");
        }
    }

    /// The other ways a unit goes while files of it stay: one file gone from
    /// the program; all of them now in one other unit; and a unit a person
    /// blocked is left as it is.
    #[test]
    fn a_unit_set_aside_says_where_its_files_are() {
        let facts = two_in_a_circle();
        let (text, _) = written(&compute_units(&facts).unwrap());
        let mut less = facts.clone();
        less.files.retain(|f| f.path != "b.c");
        less.symbols.retain(|s| s.file != "b.c");
        less.refs.retain(|r| r.file != "b.c" && r.to != "b_one");
        let (now, said) = replan(&less, 1_000, 100_000, &text);
        // Nothing of it is C of its own any more.
        let plan = Plan::parse(Path::new("plan.toml"), &now).unwrap();
        assert_eq!(
            crate::program::no_piece(Some(&less), &plan, plan.unit("u-a-b").unwrap())
                .map(|n| n.words())
                .as_deref(),
            Some(
                "one of its files is no longer among the program's files, and the rest now belongs to \
                 another piece: u-a"
            )
        );
        assert!(
            said.contains(
                &"unit u-a-b: set aside (blocked). Some of its files are no longer among the \
                 program's files; \
                  the others are now in u-a. The work done on it as one piece stays in its folder \
                  and no longer counts"
                    .to_string()
            ),
            "{said:?}"
        );
        // `main` in `top.c`, which `a.c` now calls: that circle is one piece.
        let mut main = facts.clone();
        main.symbols
            .push(record("main", "function", "top.c", "int main(void)"));
        let (text, _) = written(&compute_units(&main).unwrap());
        main.refs.push(crate::facts::RefRecord {
            from: "a_one".into(),
            file: "a.c".into(),
            to: "top".into(),
            refkind: "call".into(),
            resolved: true,
        });
        let (now, said) = replan(&main, 1_000, 100_000, &text);
        assert!(
            said.iter().any(|l| l
                .starts_with("unit u-top: set aside (blocked). Its files are now part of u-a-b.")),
            "{said:?}"
        );
        assert!(now.contains("# planner: its files are other pieces now"));

        let by_hand = text.replacen(
            "status = \"pending\"",
            "status = \"blocked\" # waits for a decision",
            1,
        );
        let (now, _) = replan(&main, 1_000, 100_000, &by_hand);
        assert!(now.contains("status = \"blocked\" # waits for a decision"));
    }

    /// The plan refuses a `cut_with` entry that is no unit id, and loads a
    /// plan written before the field.
    #[test]
    fn cut_with_holds_unit_ids() {
        let path = Path::new("plan.toml");
        let text = |line: &str| {
            format!("schema_version = 1\n\n[[unit]]\nid = \"u-a\"\nstatus = \"pending\"\n{line}")
        };
        assert!(Plan::parse(path, &text("")).unwrap().units[0]
            .cut_with
            .is_empty());
        let err = Plan::parse(path, &text("cut_with = [\"../x\"]\n"))
            .expect_err("refused")
            .to_string();
        assert!(
            err.contains("cut_with entry \"../x\" is not a unit id"),
            "{err}"
        );
    }
}
