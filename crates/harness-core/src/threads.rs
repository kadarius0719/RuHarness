//! Which pieces' test programs run threads, and what the judge does about
//! it: where threads run, one run of a test program is one of several
//! possible results, so a result counts only when it is the same on every
//! one of [`RUNS`] runs (zstd's `u-zstdmt_compress`, 2026-12-21: accepted
//! on a lucky run, then red about one run in three).
//!
//! A piece may start threads when its own C calls `pthread_create`
//! ([`crate::grants::class_calls`]), or when something it calls does,
//! however far down: function by function, over the calls the scan
//! followed. By pieces (`depends_on`, `needs`) the answer would be too
//! wide: a piece that calls one harmless function of a file that also
//! starts threads would be run twenty times for nothing.

use crate::deps::Lookup;
use crate::facts::Facts;
use crate::plan::{Plan, Unit};
use std::collections::{HashMap, HashSet};

/// How many times each build of a threaded piece's test program is run.
/// A result wrong one run in three passes 20 runs three times in ten
/// thousand; one wrong one run in twenty passes them about one time in
/// three, and each check makes several such rounds (the C plainly and under
/// the memory checker, then the Rust in both ways). Sure of the second kind
/// (95 in 100) would take 59 runs of each.
pub const RUNS: usize = 20;

/// The entry a verdict's and a test program's record `inputs.toolchain`
/// holds when a threaded piece's runs were repeated. A green verdict of
/// such a piece without it rests on single runs, and is out of date
/// ([`accepted_on_one_run`]). No other piece's record has it, so theirs keep
/// their bytes.
pub const RUNS_TOOLCHAIN_ENTRY: &str =
    "threads: each build of the test program is run again and again, up to 20 times";

/// Whether `unit`'s test program may run threads (the module docs).
/// `plan` is the plan the unit is of; `None` for a piece that calls no
/// other (its own C is then all there is).
pub fn may_start(facts: &Facts, plan: Option<&Plan>, unit: &Unit) -> bool {
    match plan {
        Some(plan) => may_start_in(facts, &Lookup::new(plan), unit),
        None => starts_itself(facts, unit),
    }
}

/// [`may_start`] through a [`Lookup`] made once for a reading of every
/// piece: what leads to a thread is worked out once.
pub fn may_start_in(facts: &Facts, lookup: &Lookup<'_>, unit: &Unit) -> bool {
    let leading = lookup.to_threads(facts);
    leading.pieces.contains(&unit.id)
        || (!leading.functions.is_empty()
            && (unit
                .uses_functions
                .iter()
                .any(|f| leading.functions.contains(f))
                || facts.symbols.iter().any(|s| {
                    s.is_function()
                        && unit.files.contains(&s.file)
                        && leading.functions.contains(&s.name)
                })))
}

/// The unit's own C starts threads.
fn starts_itself(facts: &Facts, unit: &Unit) -> bool {
    !crate::grants::class_calls(facts, unit, "thread").is_empty()
}

/// What leads to a thread in one plan: both empty when no piece starts one.
#[derive(Debug, Default)]
pub(crate) struct ToThreads {
    /// The pieces whose own C starts threads, by id.
    pieces: HashSet<String>,
    /// Every function from which a function of one of those pieces can be
    /// reached, those functions included, by canonical name.
    functions: HashSet<String>,
}

impl ToThreads {
    /// Read from `facts` for the pieces of `plan`.
    pub(crate) fn of(facts: &Facts, plan: &Plan) -> ToThreads {
        let starting: Vec<&Unit> = plan
            .units
            .iter()
            .filter(|u| starts_itself(facts, u))
            .collect();
        if starting.is_empty() {
            return ToThreads::default();
        }
        let mut callers: HashMap<&str, Vec<&str>> = HashMap::new();
        for r in facts.refs.iter().filter(|r| r.resolved) {
            callers.entry(&r.to).or_default().push(&r.from);
        }
        let mut todo: Vec<&str> = facts
            .symbols
            .iter()
            .filter(|s| s.is_function() && starting.iter().any(|u| u.files.contains(&s.file)))
            .map(|s| s.name.as_str())
            .collect();
        let mut functions: HashSet<String> = todo.iter().map(|s| s.to_string()).collect();
        while let Some(name) = todo.pop() {
            for caller in callers.get(name).into_iter().flatten() {
                if functions.insert(caller.to_string()) {
                    todo.push(caller);
                }
            }
        }
        ToThreads {
            pieces: starting.iter().map(|u| u.id.clone()).collect(),
            functions,
        }
    }
}

/// Whether the runs a record's `toolchain` was made with were repeated.
pub fn repeated(toolchain: &[String]) -> bool {
    toolchain.iter().any(|t| t == RUNS_TOOLCHAIN_ENTRY)
}

/// The green verdict `inputs` was read from says a threaded piece's Rust
/// matches the C on the word of one run of each build: the judge could not
/// know then that a result can vary. A red verdict is not doubted (one bad
/// run is proof enough), nor one that judged no Rust, nor the piece holding
/// `main`, which has no test program.
pub fn accepted_on_one_run(
    facts: &Facts,
    lookup: &Lookup<'_>,
    unit: &Unit,
    green: bool,
    inputs: &crate::verdict::VerdictInputs,
) -> bool {
    green
        && !inputs.rust_crate.is_empty()
        && !inputs.driver.is_empty()
        && !unit.holds_main()
        && !repeated(&inputs.toolchain)
        && may_start_in(facts, lookup, unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{RefRecord, SymbolRecord, FUNCTION_KIND};

    fn function(name: &str, file: &str) -> SymbolRecord {
        SymbolRecord {
            name: name.into(),
            kind: FUNCTION_KIND.into(),
            file: file.into(),
            visibility: "public".into(),
            signature: String::new(),
            span: (1, 2),
        }
    }

    fn call(from: &str, file: &str, to: &str, resolved: bool) -> RefRecord {
        RefRecord {
            from: from.into(),
            file: file.into(),
            to: to.into(),
            refkind: "call".into(),
            resolved,
        }
    }

    /// Four pieces: `pool` starts threads; `user` reaches it through a
    /// static function of `mid`; `mid` itself does; `near` calls the other
    /// function of `mid`, which starts nothing: by pieces it would count,
    /// by functions it does not.
    #[test]
    fn threads_are_followed_function_by_function() {
        let plan = Plan::parse(
            std::path::Path::new("plan.toml"),
            "schema_version = 1\n\
             [[unit]]\nid = \"u-pool\"\nstatus = \"pending\"\nfiles = [\"pool.c\"]\n\
             symbols = [\"pool_new\"]\ndepends_on = []\nsource_hash = \"x\"\n\
             [[unit]]\nid = \"u-mid\"\nstatus = \"pending\"\nfiles = [\"mid.c\"]\n\
             symbols = [\"mid_far\"]\ndepends_on = [\"u-pool\"]\nsource_hash = \"x\"\n\
             [[unit]]\nid = \"u-user\"\nstatus = \"pending\"\nfiles = [\"user.c\"]\n\
             symbols = [\"user\"]\ndepends_on = [\"u-mid\"]\nsource_hash = \"x\"\n\
             [[unit]]\nid = \"u-near\"\nstatus = \"pending\"\nfiles = [\"near.c\"]\n\
             symbols = [\"near\"]\ndepends_on = [\"u-mid\"]\nsource_hash = \"x\"\n",
        )
        .expect("plan");
        let mut facts = Facts {
            symbols: vec![
                function("pool_new", "pool.c"),
                function("mid.c::inner", "mid.c"),
                function("mid_far", "mid.c"),
                function("mid_plain", "mid.c"),
                function("user", "user.c"),
                function("near", "near.c"),
            ],
            refs: vec![
                call("pool_new", "pool.c", "pthread_create", false),
                call("mid.c::inner", "mid.c", "pool_new", true),
                call("mid_far", "mid.c", "mid.c::inner", true),
                call("user", "user.c", "mid_far", true),
                call("near", "near.c", "mid_plain", true),
            ],
            ..Facts::default()
        };
        let threaded = |facts: &Facts| -> Vec<&str> {
            plan.units
                .iter()
                .filter(|u| may_start(facts, Some(&plan), u))
                .map(|u| u.id.as_str())
                .collect()
        };
        assert_eq!(threaded(&facts), ["u-pool", "u-mid", "u-user"]);
        // A green record made on single runs goes out of date for exactly
        // those; a red one, one that judged no Rust and one made on
        // repeated runs do not.
        let once = |facts: &Facts, green: bool, inputs: &crate::verdict::VerdictInputs| {
            let lookup = Lookup::new(&plan);
            plan.units
                .iter()
                .filter(|u| accepted_on_one_run(facts, &lookup, u, green, inputs))
                .map(|u| u.id.clone())
                .collect::<Vec<_>>()
        };
        let mut inputs = crate::verdict::VerdictInputs {
            driver: "blake3:d".into(),
            rust_crate: "blake3:r".into(),
            toolchain: vec!["cc".into()],
            ..Default::default()
        };
        assert_eq!(once(&facts, true, &inputs), ["u-pool", "u-mid", "u-user"]);
        assert!(once(&facts, false, &inputs).is_empty());
        inputs.toolchain.push(RUNS_TOOLCHAIN_ENTRY.into());
        assert!(once(&facts, true, &inputs).is_empty());
        inputs.toolchain.pop();
        inputs.rust_crate.clear();
        assert!(once(&facts, true, &inputs).is_empty());
        // Without a plan, the piece's own C is what is read.
        assert!(may_start(&facts, None, &plan.units[0]));
        assert!(!may_start(&facts, None, &plan.units[1]));
        // A program that starts none: no piece is threaded.
        facts.refs.remove(0);
        assert_eq!(threaded(&facts), Vec::<&str>::new());
    }
}
