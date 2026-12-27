//! How far the checks of a finished program reach, read from the ledger for
//! the README that [`crate::export`] writes: the facts of
//! [`harness_core::reach`], each from the record that holds it. A record that
//! is missing, cannot be read or is of another program than today's comes out
//! as not known, never as an error: the README says so, and the export goes
//! on.

use crate::{whole_program_args, REAL_INPUTS_CHECK};
use harness_core::adopt::Made;
use harness_core::allowed::{self, standing, Permission, Standing};
use harness_core::attempts::{self, AttemptRecord, Authorship};
use harness_core::driver::DriverValidation;
use harness_core::features::{self, FeatureSnapshot, MapInputs, MapState};
use harness_core::inputs_check as ic;
use harness_core::ledger::Ledger;
use harness_core::own_tests as ot;
use harness_core::perf::{self, results, workloads};
use harness_core::program::MAX_REAL_INPUTS;
use harness_core::reach::{
    BesideScenarios, Caught, Functions, Measure, Measures, NoLonger, NotCounted, NothingWatched,
    OldWatched, OwnTests, Reach, RealInputs, Scenarios, Seen, Speed, Start, Strength, UnsafeUses,
    Varied, Watched, WatchedRuns, Writer,
};
use harness_core::watched;
use harness_core::{Error, Facts, Plan, TargetContext, Unit, Verdict};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What [`gather`] reads.
pub(crate) struct From<'a> {
    /// The target.
    pub target: &'a TargetContext,
    /// Its ledger.
    pub ledger: &'a Ledger,
    /// Its plan.
    pub plan: &'a Plan,
    /// Its facts, of today's scan.
    pub facts: &'a Facts,
    /// The program's start, and its folder in the README.
    pub main: (&'a Unit, &'a str),
    /// Every other piece, in the plan's order, and its folder.
    pub pieces: Vec<(&'a Unit, String)>,
    /// The pieces whose test program's own check does not count, or could not
    /// say how strong it is, by unit id.
    pub unmeasured: BTreeSet<&'a str>,
    /// Every Rust file written out: its name in its crate's `src/`, its text.
    pub rust: Vec<(&'a str, &'a [u8])>,
}

/// The facts of the README's section.
pub(crate) fn gather(from: &From<'_>) -> Result<Reach, Error> {
    let snapshot = FeatureSnapshot::load(from.target);
    let verdict = Verdict::load(&from.ledger.verdict_latest_path(&from.main.0.id)).ok();
    let flags = whole_program_args(from.target)?.unwrap_or_default();
    let mut unsafe_uses = UnsafeUses::default();
    for (name, bytes) in &from.rust {
        unsafe_uses.add(name, &String::from_utf8_lossy(bytes));
    }
    // Both checks of the whole program are held to one reading of the pieces.
    let now = ic::pieces_now(from.target);
    let rel = from.target.ledger_rel();
    let start = Some(from.main.0.id.as_str());
    let real_inputs = RealInputs::of(ic::today(from.target, &now), start, &rel);
    let own_tests = OwnTests::of(
        &ot::today(from.target, &now),
        ot::suites_file(from.ledger),
        &rel,
    );
    let (functions, watched) = what_ran(&Ran {
        target: from.target,
        ledger: from.ledger,
        facts: from.facts,
        snapshot: &snapshot,
        real_inputs: &real_inputs,
        pieces: &from.pieces,
        flags: &flags,
    });
    Ok(Reach {
        scenarios: scenarios(&snapshot, verdict.as_ref()),
        real_inputs,
        own_tests,
        start: Start {
            test_program: from.main.0.oracle_param_str("driver").is_some(),
            real_inputs: verdict.as_ref().and_then(|v| {
                v.checks
                    .iter()
                    .find(|c| c.name == REAL_INPUTS_CHECK && c.passed)
                    .map(|c| c.detail.clone())
            }),
            forms: start_forms(&flags, &snapshot, verdict.as_ref()),
        },
        functions,
        watched,
        watch_command: harness_core::runtime_view::command_in_project(
            "inputs check",
            from.target.tool.as_deref(),
        ),
        test_programs: from
            .pieces
            .iter()
            .map(|(unit, folder)| {
                let strength = match from.unmeasured.contains(unit.id.as_str()) {
                    true => Strength::NotKnown,
                    false => strength(from.ledger, unit),
                };
                (folder.clone(), strength)
            })
            .collect(),
        unsafe_uses,
        speed: speed(from),
        varied: varied(from),
        writers: std::iter::once((from.main.0, from.main.1))
            .chain(
                from.pieces
                    .iter()
                    .map(|(unit, folder)| (*unit, folder.as_str())),
            )
            .map(|(unit, folder)| (folder.to_string(), writer(from.ledger, unit)))
            .collect(),
        reads_environment: std::iter::once((from.main.0, from.main.1))
            .chain(
                from.pieces
                    .iter()
                    .map(|(unit, folder)| (*unit, folder.as_str())),
            )
            .filter(|(unit, _)| may_read_environment(from.facts, unit))
            .map(|(_, folder)| folder.to_string())
            .collect(),
        flags,
    })
}

/// The forms of the command that the last check of the program's start ran on
/// real inputs, had it any: those it made of the scenarios it was made under,
/// when they are today's. The flags may have changed since, which makes no
/// verdict old: the first form is made of today's, and is not to be shown as
/// one that ran. Each scenario's did, whatever the flags were: a features file
/// holds no more scenarios than fit beside that form.
fn start_forms(
    flags: &[String],
    snapshot: &FeatureSnapshot,
    verdict: Option<&Verdict>,
) -> Option<Vec<ic::Shape>> {
    let scenarios = match snapshot {
        FeatureSnapshot::Invalid(_) => return None,
        FeatureSnapshot::None => &[],
        FeatureSnapshot::Valid { features, .. } => features.scenarios.as_slice(),
    };
    (verdict?.inputs.features == snapshot.digest())
        .then(|| ic::shapes(flags, scenarios).0)
        .map(|mut forms| {
            // A form with a file that cannot be used is not run.
            forms.retain(|f| f.files.iter().all(|file| file.unusable().is_none()));
            forms
        })
}

/// The scenarios as the last check of the program's start left them: one
/// counts as compared only when that check holds its own green line, made
/// under today's scenarios.
fn scenarios(snapshot: &FeatureSnapshot, verdict: Option<&Verdict>) -> Scenarios {
    let mut out = Scenarios::default();
    let list = match snapshot {
        FeatureSnapshot::None => return out,
        FeatureSnapshot::Invalid(why) => {
            out.unreadable = Some(why.clone());
            return out;
        }
        FeatureSnapshot::Valid { features, .. } => features,
    };
    let todays = verdict.filter(|v| v.inputs.features == snapshot.digest());
    let skips: BTreeMap<(String, String), features::SkipReason> = todays
        .iter()
        .flat_map(|v| &v.inputs.features_skipped)
        .filter_map(|entry| features::parse_skip(entry))
        .map(|(feature, scenario, why)| ((feature, scenario), why))
        .collect();
    for s in &list.scenarios {
        let compared = todays.is_some_and(|v| {
            let name = s.check_name();
            v.checks.iter().any(|c| c.name == name && c.passed)
        });
        if compared {
            out.compared.push(s.clone());
            continue;
        }
        let why = match skips.get(&(s.feature.clone(), s.id.clone())) {
            // Which file: the scenarios are today's, their files as well.
            Some(why @ features::SkipReason::FileUnusable) => match list.unusable(s) {
                Some(unusable) => unusable.words(),
                None => why.words().to_string(),
            },
            Some(why) => why.words().to_string(),
            None => "no check of it is recorded for the program as it stands".to_string(),
        };
        out.not_compared.push((s.clone(), why));
    }
    out
}

/// What the two records of what runs, the features map and the one of the
/// runs on real inputs, are held to.
pub(crate) struct Ran<'a> {
    /// The target.
    pub target: &'a TargetContext,
    /// Its ledger.
    pub ledger: &'a Ledger,
    /// Its facts, of today's scan.
    pub facts: &'a Facts,
    /// Its scenarios.
    pub snapshot: &'a FeatureSnapshot,
    /// What the README tells of the check whose runs were watched: one value
    /// for both, so that they cannot disagree.
    pub real_inputs: &'a RealInputs,
    /// Every piece but the program's start, and the name it is told by.
    pub pieces: &'a [(&'a Unit, String)],
    /// `[oracle.whole_program] args`.
    pub flags: &'a [String],
}

/// A function: its file and its canonical id.
type Pair = (String, String);

/// What the features map tells of the program as it is.
struct Mapped {
    /// The functions a scenario ran.
    ran: BTreeSet<Pair>,
    /// Those that could not be watched, none of them seen to run.
    unwatched: BTreeSet<Pair>,
    /// How many scenarios have no whole record.
    incomplete: usize,
}

/// How much of the C the scenarios ran, and the runs on real inputs that were
/// watched.
pub(crate) fn what_ran(of: &Ran<'_>) -> (Functions, Watched) {
    // Only the program's own files count: a scan may know others.
    let program: BTreeSet<String> = features::program_paths(of.target, of.facts)
        .into_iter()
        .collect();
    let all: BTreeSet<Pair> = (of.facts.symbols.iter())
        .filter(|s| s.is_function() && program.contains(&s.file))
        .map(|s| (s.file.clone(), s.name.clone()))
        .collect();
    let mapped = mapped(of, &all);
    let functions = match &mapped {
        Err(why) => Functions::NotRecorded(why.clone()),
        Ok(map) => {
            let (mut never_run, mut not_known, mut no_function) =
                (Vec::new(), Vec::new(), Vec::new());
            if map.incomplete == 0 {
                for (unit, name) in of.pieces {
                    let list = match seen(unit, &all, &[&map.ran], &[&map.unwatched]) {
                        InPiece::NoFunction => &mut no_function,
                        InPiece::Ran => continue,
                        InPiece::NotKnown => &mut not_known,
                        InPiece::NoneRan => &mut never_run,
                    };
                    list.push(name.clone());
                }
            }
            Functions::Recorded {
                ran: map.ran.len(),
                watched: all.len() - map.unwatched.len(),
                unwatched: map.unwatched.len(),
                incomplete: map.incomplete,
                never_run,
                not_known,
                no_function,
            }
        }
    };
    (functions, watched(of, &all, mapped.as_ref().ok()))
}

/// What is seen of a piece's own functions.
#[derive(PartialEq, Eq)]
enum InPiece {
    /// It has none in its own files.
    NoFunction,
    /// One ran.
    Ran,
    /// None was seen to, and one could not be watched.
    NotKnown,
    /// None did.
    NoneRan,
}

/// What is seen of `unit`'s own functions, of `all` the program's, where each
/// of `ran` holds some that ran and each of `unwatched` some that could not
/// be watched.
fn seen(
    unit: &Unit,
    all: &BTreeSet<Pair>,
    ran: &[&BTreeSet<Pair>],
    unwatched: &[&BTreeSet<Pair>],
) -> InPiece {
    let own = || all.iter().filter(|p| unit.files.contains(&p.0));
    let in_one = |sets: &[&BTreeSet<Pair>]| own().any(|p| sets.iter().any(|set| set.contains(p)));
    if own().next().is_none() {
        InPiece::NoFunction
    } else if in_one(ran) {
        InPiece::Ran
    } else if in_one(unwatched) {
        InPiece::NotKnown
    } else {
        InPiece::NoneRan
    }
}

/// The features map, when it is of today's program and scenarios; else why it
/// tells nothing. `all` are the program's functions.
fn mapped(of: &Ran<'_>, all: &BTreeSet<Pair>) -> Result<Mapped, String> {
    let list = match of.snapshot {
        FeatureSnapshot::Valid { features, .. } if !features.scenarios.is_empty() => features,
        FeatureSnapshot::Invalid(_) => {
            return Err("the file that describes the scenarios could not be read".into())
        }
        _ => return Err("no scenario is described".into()),
    };
    let map = match features::load_map(of.ledger, of.facts) {
        MapState::None => {
            return Err("no map of it was made (`harness features map` makes one)".into());
        }
        MapState::Unreadable(why) => {
            return Err(format!("the map of it could not be read ({why})"));
        }
        MapState::Loaded { map, .. } => map,
    };
    let Ok(facts) = features::facts_digest(of.facts) else {
        return Err("the scan of the C could not be read".into());
    };
    let why = map.out_of_date(&MapInputs {
        facts,
        features: of.snapshot.digest().to_string(),
        program: features::program_digest_now(of.target, of.facts),
        platform: features::platform(),
        probe: features::MAP_PROBE.to_string(),
    });
    if !why.is_empty() {
        return Err(format!(
            "the map of it is out of date ({}; `harness features map` makes it again)",
            why.join(", ")
        ));
    }
    let ran: BTreeSet<Pair> = (map.scenarios.iter())
        .flat_map(|r| &r.functions)
        .filter(|p| all.contains(*p))
        .cloned()
        .collect();
    // One that ran was watched, whatever else the map says of it.
    let unwatched = (map.unwatched.iter())
        .filter(|p| all.contains(*p) && !ran.contains(*p))
        .cloned()
        .collect();
    let whole = |s: &&features::Scenario| {
        map.scenarios.iter().any(|r| {
            r.feature == s.feature && r.scenario == s.id && r.noted == "complete" && r.probe_agrees
        })
    };
    Ok(Mapped {
        ran,
        unwatched,
        incomplete: list.scenarios.iter().filter(|s| !whole(s)).count(),
    })
}

/// What the record of the watched runs on real inputs tells, `mapped` beside
/// it when the features map tells of the program as it is.
fn watched(of: &Ran<'_>, all: &BTreeSet<Pair>, mapped: Option<&Mapped>) -> Watched {
    let record = match watched::load(of.ledger) {
        watched::Loaded::None => return Watched::NotRecorded,
        watched::Loaded::Unreadable => {
            let path = watched::path(of.ledger);
            return Watched::Unreadable(in_project(of.target, &path));
        }
        watched::Loaded::Record(record) => record,
    };
    let forms = crate::watched::forms_now(of.flags, of.snapshot);
    let changed = match crate::watched::made_from(
        of.target,
        of.ledger,
        of.facts,
        &forms,
        record.made_from.at_most.min(MAX_REAL_INPUTS),
    ) {
        Ok(now) => {
            (record.made_from).changed(&now, !matches!(of.snapshot, FeatureSnapshot::Invalid(_)))
        }
        Err(_) => vec!["the scan of the C cannot be read"],
    };
    let changed = changed.join(" and ");
    // Before what changed since: a try that came to nothing watched no run.
    if let Some(why) = record.could_not {
        return Watched::CouldNot(Box::new(NothingWatched {
            when: record.ran_at.chars().take(10).collect(),
            why,
            changed,
        }));
    }
    // Then the report: a piece is one that a watched run reached only where
    // that report compared those very runs.
    let no_longer = match of.real_inputs {
        _ if !changed.is_empty() => Some(NoLonger::Changed(changed)),
        RealInputs::NotRun => Some(NoLonger::NoReport),
        RealInputs::OutOfDate(old) => Some(NoLonger::ReportOlder(old.changed.clone())),
        RealInputs::Elsewhere(made, _) => Some(NoLonger::ReportElsewhere(*made)),
        RealInputs::Unreadable(_) => Some(NoLonger::ReportUnreadable),
        RealInputs::Current(report, _) => {
            // The totals too: two of them would stand in one README.
            let it = watched::Of {
                ran_at: report.ran_at.clone(),
                runs: report.counts.runs,
                files: report.counts.inputs_run as u64,
            };
            let its_own = report.counts.runs > 0 && record.of == it;
            (!its_own).then_some(NoLonger::AnotherRun)
        }
    };
    if let Some(why) = no_longer {
        return Watched::Older(Box::new(OldWatched {
            when: record.day().to_string(),
            why,
            watched: record.watched,
            functions: record.functions.len(),
        }));
    }
    let ran: BTreeSet<Pair> = (record.functions.iter())
        .filter(|p| all.contains(*p))
        .cloned()
        .collect();
    let unwatched: BTreeSet<Pair> = (record.unwatched.iter())
        .filter(|p| all.contains(*p) && !ran.contains(*p))
        .cloned()
        .collect();
    let (mut reached, mut not_reached, mut not_known) = (Vec::new(), Vec::new(), Vec::new());
    // Beside a map with a scenario missing, which pieces no scenario runs is
    // not known.
    if mapped.is_none_or(|map| map.incomplete == 0) {
        for (unit, name) in of.pieces {
            let (by_scenario, not_seen) = match mapped {
                Some(map) => (vec![&map.ran], vec![&map.unwatched, &unwatched]),
                None => (Vec::new(), vec![&unwatched]),
            };
            let list = match seen(unit, all, &by_scenario, &[]) {
                InPiece::NoFunction | InPiece::Ran => continue,
                _ => match seen(unit, all, &[&ran], &not_seen) {
                    // "No scenario ran it" is the map's to say.
                    InPiece::Ran if mapped.is_none() => continue,
                    InPiece::Ran => &mut reached,
                    InPiece::NotKnown => &mut not_known,
                    _ => &mut not_reached,
                },
            };
            list.push(name.clone());
        }
    }
    let not_counted = (watched::NotCounted::ALL.iter())
        .filter_map(|why| {
            Some((
                why.words(record.run_timeout_secs),
                *record.not_counted.get(why.token())?,
            ))
        })
        .collect();
    let ran_at = &record.of.ran_at;
    Watched::Current(Box::new(WatchedRuns {
        when: ran_at.get(..10).unwrap_or(ran_at).to_string(),
        of: record.of,
        files: record.files,
        watched: record.watched,
        not_counted,
        ran: ran.len(),
        could_be_watched: all.len() - unwatched.len(),
        unwatched: unwatched.len(),
        unknown: record.functions.len() - ran.len(),
        beside: mapped.map(|map| BesideScenarios {
            by_none: (map.incomplete == 0).then(|| {
                ran.iter()
                    .filter(|p| !map.ran.contains(*p) && !map.unwatched.contains(*p))
                    .count()
            }),
            not_known: ran.intersection(&map.unwatched).count(),
            either: ran.union(&map.ran).count(),
        }),
        reached,
        not_reached,
        not_known,
    }))
}

/// What `harness inputs check` says at its end of the runs it watched: from
/// the record it just wrote and the features map, as the README of the
/// finished program tells them. The pieces are those in Rust.
pub fn watched_lines(target: &TargetContext) -> Result<Vec<String>, Error> {
    let ledger = Ledger::of(target);
    // One that says nothing could be watched is told without the scan: that
    // may be what was missing.
    if let watched::Loaded::Record(record) = watched::load(&ledger) {
        if let Some(why) = record.could_not {
            return Ok(vec![harness_core::reach::could_not_be_watched(&why)]);
        }
    }
    let facts = crate::load_facts(target)?;
    let plan = Plan::load(&ledger.plan_path())?;
    let snapshot = FeatureSnapshot::load(target);
    let flags = whole_program_args(target)?.unwrap_or_default();
    let pieces: Vec<(&Unit, String)> = (plan.units.iter())
        .filter(|u| !harness_core::program::is_program_unit(u))
        .filter(|u| harness_core::deps::accepted_crate(&ledger, u).is_some())
        .map(|u| (u, u.id.clone()))
        .collect();
    // The report is the one this command has just written, whether or not it
    // could be noted that it did.
    let mut today = ic::today(target, &ic::pieces_now(target));
    if let ic::Today::Read(read) = &mut today {
        read.made = Made::Here;
    }
    let (functions, watched) = what_ran(&Ran {
        target,
        ledger: &ledger,
        facts: &facts,
        snapshot: &snapshot,
        real_inputs: &RealInputs::of(today, None, &target.ledger_rel()),
        pieces: &pieces,
        flags: &flags,
    });
    Ok(harness_core::reach::watched_lines(&functions, &watched))
}

/// Whether the plan allows `unit` to read the environment and its C does. A
/// yes said on another computer counts here: the README tells what the plan
/// holds, and gives nothing.
fn may_read_environment(facts: &Facts, unit: &Unit) -> bool {
    standing(unit, Permission::Environment) != Standing::NotSaid
        && allowed::needed(facts, unit)
            .iter()
            .any(|(p, _)| *p == Permission::Environment)
}

/// How strong `unit`'s test program was found to be, from the record of the
/// mistakes planted in its C; its caller knows that the record counts today.
fn strength(ledger: &Ledger, unit: &Unit) -> Strength {
    let path = ledger.driver_validation_path(&unit.id);
    let Ok(record) = DriverValidation::load(&path) else {
        return match harness_core::driver::written_by_hand(ledger, unit) {
            Some(_) => Strength::ByHand,
            None => Strength::NotKnown,
        };
    };
    let Some(m) = record.mutation.filter(|_| record.green) else {
        return Strength::NotKnown;
    };
    if m.nothing_to_plant {
        return Strength::NothingToPlant;
    }
    if m.compiled == 0 || m.could_not_be_measured.is_some() {
        return Strength::NotKnown;
    }
    Strength::Measured(Caught {
        caught: m.killed,
        counted: m.compiled,
        tried: m.sampled,
        places: m.sites,
        ruled_out: m.ruled_out.len() as u32,
        permille: record.policy.min_kill_permille,
        extra: m.drawn_on.iter().map(|f| f.tried).sum(),
        headers_left_out: m.headers_left_out.len() as u32,
    })
}

/// `path` as the README names it: from the project's folder on.
fn shown(from: &From<'_>, path: &Path) -> String {
    in_project(from.target, path)
}

/// `path` from the folder of `target` on.
fn in_project(target: &TargetContext, path: &Path) -> String {
    let path = path.strip_prefix(&target.root).unwrap_or(path);
    path.display().to_string()
}

/// What the record of the speed holds: every row of the program as it stood
/// and every row of every single piece, a figure or not, and whether it is of
/// today's. Speed is measured with the start in C, so only the other pieces
/// are held to it; which computer and compilers it was measured with is not
/// looked at.
fn speed(from: &From<'_>) -> Speed {
    let dir = perf::perf_dir(from.ledger);
    let path = results::program_path(&dir);
    let (program, unusable) = match results::read_program(&path) {
        Ok(program) => (program.unwrap_or_default(), None),
        Err(_) => (Default::default(), Some(shown(from, &path))),
    };
    let (files, pieces_unusable) = piece_files(from, &dir);
    let rows = &program.as_it_stands;
    let c_alone = (program.c_alone.iter())
        .filter(|c| !rows.iter().any(|row| row.workload == c.workload))
        .count();
    if rows.is_empty()
        && c_alone == 0
        && unusable.is_none()
        && files.iter().all(|file| file.rows.is_empty())
        && pieces_unusable.is_empty()
    {
        return Speed::NotMeasured;
    }
    let today = Today::of(from);
    Speed::Recorded(Box::new(Measures {
        rows: (rows.iter())
            .map(|row| Measure::of(row, today.program_row(row)))
            .collect(),
        c_alone,
        unusable,
        pieces: (files.iter())
            .flat_map(|file| file.rows.iter().map(move |row| (file, row)))
            .map(|(file, row)| today.piece_row(&file.unit, row))
            .collect(),
        pieces_unusable,
        workloads_file: today.workloads_file,
        command: harness_core::runtime_view::command_line("perf show", from.target.tool.as_deref()),
    }))
}

/// The results files of single pieces under the perf folder `dir`, in the
/// order of their names, and those that are there and cannot be used: the
/// folder itself when it cannot be read, or is a link.
fn piece_files(from: &From<'_>, dir: &Path) -> (Vec<results::UnitResults>, Vec<String>) {
    let units = dir.join(results::UNITS_DIR);
    let mut files = Vec::new();
    let mut unusable = Vec::new();
    let entries = match std::fs::symlink_metadata(&units) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (files, unusable),
        Ok(meta) if meta.is_dir() => std::fs::read_dir(&units)
            .and_then(|entries| entries.collect::<Result<Vec<_>, _>>())
            .ok(),
        _ => None,
    };
    let Some(entries) = entries else {
        return (files, vec![shown(from, &units)]);
    };
    let mut paths: Vec<PathBuf> = entries.iter().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        // As perf names them: one still being written is no such file.
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let unit = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        match results::read_unit(&path, &unit.unwrap_or_default()) {
            Ok(Some(file)) => files.push(file),
            Ok(None) => {}
            Err(_) => unusable.push(shown(from, &path)),
        }
    }
    (files, unusable)
}

/// What a row of the record of the speed is held to.
struct Today<'a> {
    from: &'a From<'a>,
    /// The digest today of each workload that is listed and whose input can be
    /// read.
    workloads: BTreeMap<String, String>,
    /// [`Measures::workloads_file`].
    workloads_file: Option<(String, &'static str)>,
    /// The pieces the program as it stands would hold.
    measurable: Option<Vec<String>>,
    /// The C program's digest, and its name.
    program: (String, String),
    /// The digest of each piece's crate, by its unit's id.
    crates: BTreeMap<String, String>,
}

impl<'a> Today<'a> {
    fn of(from: &'a From<'a>) -> Today<'a> {
        let root = &from.target.root;
        let unusable = |what| Some((shown(from, &workloads::workloads_path(from.ledger)), what));
        let (list, workloads_file) = match workloads::load(from.ledger) {
            Ok(workloads::WorkloadsState::Ready(list)) => (list.workloads, None),
            Ok(workloads::WorkloadsState::NoFile | workloads::WorkloadsState::NoWorkload) => {
                (Vec::new(), None)
            }
            Ok(workloads::WorkloadsState::Invalid(_)) | Err(Error::SchemaTooNew { .. }) => {
                (Vec::new(), unusable("used"))
            }
            Err(_) => (Vec::new(), unusable("read")),
        };
        let digest = |w: &workloads::Workload| match &w.input {
            Some(rel) => {
                let bytes = workloads::read_input(root, rel).ok()?;
                Some(workloads::digest(w, Some(&bytes)))
            }
            None => Some(workloads::digest(w, None)),
        };
        let crate_digest = |unit: &Unit| {
            let krate = unit.oracle_param_str("rust_crate")?;
            let dir = from.ledger.unit_dir(&unit.id).join(krate);
            harness_core::hash::unit_crate_file_set_hash(root, &dir).ok()
        };
        Today {
            from,
            workloads: (list.iter())
                .filter_map(|w| Some((w.id.clone(), digest(w)?)))
                .collect(),
            workloads_file,
            measurable: crate::perf_measurable_for_currency(from.target, from.plan, from.facts)
                .ok(),
            program: (
                features::program_digest_now(from.target, from.facts),
                features::program_name(&from.target.config),
            ),
            crates: (from.plan.units.iter())
                .filter_map(|unit| Some((unit.id.clone(), crate_digest(unit)?)))
                .collect(),
        }
    }

    /// Why `row` is not of the program as it stands.
    fn program_row(&self, row: &results::Row) -> Option<NotCounted> {
        let Some(held) = &row.inputs.units else {
            return Some(NotCounted::NotKnown);
        };
        // A row may leave an accepted piece out: then the C was measured in
        // its place, and it is not a measure of this program.
        let as_c = (self.from.pieces.iter())
            .filter(|(piece, _)| !held.iter().any(|u| u.id == piece.id))
            .count();
        if as_c > 0 {
            return Some(NotCounted::AsC(as_c));
        }
        self.older(row, results::RowKind::AsItStands, None)
            .or_else(|| self.measurable.is_none().then_some(NotCounted::NotKnown))
    }

    /// The row of the piece `id` alone, under the piece's folder; under its
    /// file when the program has no such piece.
    fn piece_row(&self, id: &str, row: &results::Row) -> (String, Measure) {
        let from = self.from;
        let known = std::iter::once((from.main.0, from.main.1))
            .chain(
                from.pieces
                    .iter()
                    .map(|(unit, folder)| (*unit, folder.as_str())),
            )
            .find(|(unit, _)| unit.id == id);
        let Some((unit, folder)) = known else {
            let path = results::unit_path(&perf::perf_dir(from.ledger), id);
            let gone = vec!["the program has no such piece".to_string()];
            let row = Measure::of(row, Some(NotCounted::Older(gone)));
            return (shown(from, &path), row);
        };
        let replaces = unit.oracle_param_list("replaces");
        // A row that does not say which Rust it measured is of no known one.
        let not_counted = match &row.inputs.crates {
            Some(crates) if crates.iter().any(|c| c.id == id) => {
                self.older(row, results::RowKind::Unit, Some(&replaces))
            }
            _ => Some(NotCounted::NotKnown),
        };
        (folder.to_string(), Measure::of(row, not_counted))
    }

    /// What changed since `row` was measured, by the tool's own test, or that
    /// it could not be worked out.
    fn older(
        &self,
        row: &results::Row,
        kind: results::RowKind,
        replaces: Option<&[String]>,
    ) -> Option<NotCounted> {
        let today = perf::currency::Today {
            // Gone with its workload, or with the input it is run on.
            workload: self.workloads.get(&row.workload).map(String::as_str),
            program: &self.program.0,
            crate_digest: &|id| self.crates.get(id).cloned(),
            replaces,
            program_name: &self.program.1,
            measurable: self.measurable.as_deref(),
            computer: None,
            compilers: None,
        };
        let mut changed: Vec<String> = Vec::new();
        for why in perf::currency::reasons(row, kind, &today) {
            // The README names pieces by their folder: no unit id here.
            let words = match why.token {
                // Not known to be gone: the list could not be gone by.
                "workload-gone" if self.workloads_file.is_some() => continue,
                "rust" => "the Rust changed".to_string(),
                "workload" => "the workload changed".to_string(),
                "left-out" | "accepted" | "verified" => "the pieces in Rust changed".to_string(),
                _ => why.words,
            };
            if !changed.contains(&words) {
                changed.push(words);
            }
        }
        if !changed.is_empty() {
            return Some(NotCounted::Older(changed));
        }
        self.workloads_file
            .is_some()
            .then_some(NotCounted::NotKnown)
    }
}

/// What checks saw the Rust in use do otherwise from run to run, the start's
/// too.
fn varied(from: &From<'_>) -> Varied {
    let mut out = Varied::default();
    let all = std::iter::once((from.main.0, from.main.1)).chain(
        from.pieces
            .iter()
            .map(|(unit, folder)| (*unit, folder.as_str())),
    );
    for (unit, folder) in all {
        let Some(krate) = unit.oracle_param_str("rust_crate") else {
            continue;
        };
        let dir = from.ledger.unit_dir(&unit.id).join(krate);
        let limit = from.target.config.run_limit_secs();
        let seen = harness_core::rust_varied::seen_of_crate(from.ledger, &unit.id, &dir, limit);
        for (finding, weight) in seen.found {
            let seen = Seen {
                on: finding.on,
                said: finding.detail,
                weight,
            };
            out.seen.push((folder.to_string(), seen));
        }
        (out.unreadable).extend(seen.unreadable.iter().map(|path| shown(from, path)));
    }
    out
}

/// Who wrote the Rust `unit` has in use: the try whose answer it is, an
/// accepted one before others and then the last. A try that began from a
/// person's own edit is a person's.
fn writer(ledger: &Ledger, unit: &Unit) -> Writer {
    let (Ok(tries), Ok(Some(in_use))) = (
        attempts::load_unit_attempts(ledger, &unit.id),
        attempts::unit_crate_digest(ledger, unit),
    ) else {
        return Writer::NotRecorded;
    };
    let made: Option<&AttemptRecord> = tries
        .iter()
        .filter(|r| r.stage.is_none() && r.outcome == "green" && r.candidate_digest == in_use)
        .max_by_key(|r| (r.promoted, r.step));
    match made {
        None => Writer::NotRecorded,
        Some(r) if matches!(attempts::authorship(&tries, r), Authorship::Human(_)) => {
            Writer::ByHand
        }
        Some(r) => Writer::Model {
            name: r.model.clone(),
            asked: attempts::Asked::of(&r.provider_kind),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use harness_core::config::DriverPolicy;
    use harness_core::driver::{
        DriverValidationInputs, FunctionDrawn, HeaderLeftOut, MutationStats, RuledOutBug,
    };
    use harness_core::verdict::Check;
    use harness_core::watched::{MadeFrom, Of, Record};

    fn unit(more: &str) -> Unit {
        toml::from_str(&format!(
            "id = \"u1\"\nstatus = \"verified\"\nfiles = [\"src/u.c\"]\nsymbols = [\"u\"]\n{more}\
             [oracle]\nkind = \"c-abi-differential\"\n\
             driver = \"migration/units/u1/driver.c\"\nrust_crate = \"u_rs\"\n"
        ))
        .expect("unit")
    }

    #[test]
    fn a_test_programs_strength_is_what_its_record_counts() {
        let tmp = TempDir::new("reach-strength");
        let ledger = Ledger::new(tmp.path());
        let unit = unit("");
        // No test program at all, then a person's, never measured.
        assert_eq!(strength(&ledger, &unit), Strength::NotKnown);
        let dir = ledger.unit_dir("u1");
        std::fs::create_dir_all(&dir).expect("folder");
        std::fs::write(dir.join("driver.c"), "int main(void) { return 0; }\n").expect("driver");
        assert_eq!(strength(&ledger, &unit), Strength::ByHand);
        let store = |passed: bool, mutation: Option<MutationStats>| {
            let check = Check {
                name: "mutation".into(),
                passed,
                detail: String::new(),
            };
            let inputs = DriverValidationInputs {
                unit_source: String::new(),
                driver: String::new(),
                toolchain: Vec::new(),
                dependencies: Vec::new(),
            };
            let policy = DriverPolicy {
                max_mutants: 24,
                min_kill_permille: 600,
            };
            let record = DriverValidation::new("u1", inputs, policy, vec![check], mutation);
            record
                .store(&ledger.driver_validation_path("u1"))
                .expect("stored");
        };
        // 24 tried (and 7 in two functions after them): one gone for changing nothing, one ruled out by a
        // person, 22 counted and 20 caught.
        let ruled: RuledOutBug = serde_json::from_str(
            r#"{"file": "src/u.c", "line": 3, "function": "u", "operator": "+ to -", "original": "+",
                "replacement": "-", "reason": "never read"}"#,
        )
        .expect("a ruled out one");
        let stats = MutationStats {
            sites: 300,
            sampled: 24,
            compiled: 22,
            equivalent: 1,
            killed: 20,
            ruled_out: vec![ruled],
            drawn_on: [3, 4]
                .map(|tried| FunctionDrawn {
                    function: "u".into(),
                    tried,
                    ..FunctionDrawn::default()
                })
                .into(),
            headers_left_out: vec![HeaderLeftOut {
                file: "src/u.h".into(),
                why: "a copy does not compile".into(),
            }],
            ..MutationStats::default()
        };
        store(true, Some(stats.clone()));
        assert_eq!(
            strength(&ledger, &unit),
            Strength::Measured(Caught {
                caught: 20,
                counted: 22,
                tried: 24,
                places: 300,
                ruled_out: 1,
                permille: 600,
                extra: 7,
                headers_left_out: 1,
            })
        );
        // A red one, one that holds no measure, one that counted nothing.
        store(false, Some(stats.clone()));
        assert_eq!(strength(&ledger, &unit), Strength::NotKnown);
        store(true, None);
        assert_eq!(strength(&ledger, &unit), Strength::NotKnown);
        store(true, Some(MutationStats::default()));
        assert_eq!(strength(&ledger, &unit), Strength::NotKnown);
        store(
            true,
            Some(MutationStats {
                nothing_to_plant: true,
                ..MutationStats::default()
            }),
        );
        assert_eq!(strength(&ledger, &unit), Strength::NothingToPlant);
    }

    /// A program of three files: `main` calls `add`, and `table.c` holds data
    /// alone. Its scenario ran both functions, and the map says so.
    #[test]
    fn a_piece_of_data_alone_is_not_counted_as_one_that_was_run() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let tmp = TempDir::new("reach-data-alone");
        let root = tmp.path();
        let put = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
            std::fs::write(path, text).expect("written");
        };
        put(
            "harness.toml",
            "schema_version = 1\n[target]\nname = \"p\"\nsource_dir = \"src\"\n",
        );
        put(
            "src/main.c",
            "int add(int);\nint main(void) { return add(0); }\n",
        );
        put("src/add.c", "int add(int a) { return a; }\n");
        put("src/table.c", "const int table[2] = {1, 2};\n");
        // Before its results are there: they would be somebody else's.
        let target = TargetContext::load(root).expect("the target");
        put(
            "migration/features/features.toml",
            "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n[[scenario]]\n\
             feature = \"f\"\nid = \"s\"\nargs = [\"-c\"]\n",
        );
        let symbol = |name: &str, file: &str, kind: &str| harness_core::facts::SymbolRecord {
            name: name.into(),
            kind: kind.into(),
            file: file.into(),
            visibility: "extern".into(),
            signature: String::new(),
            span: (1, 1),
        };
        let file = |path: &str| harness_core::facts::FileRecord {
            path: path.into(),
            hash: harness_core::hash::file_hash(&root.join(path)).expect("hash"),
            includes: Vec::new(),
        };
        let facts = Facts {
            frontend: "t".into(),
            files: ["src/add.c", "src/main.c", "src/table.c"].map(file).into(),
            symbols: vec![
                symbol("main", "src/main.c", "function"),
                symbol("add", "src/add.c", "function"),
                symbol("table", "src/table.c", "global"),
            ],
            ..Facts::default()
        };
        let ledger = Ledger::of(&target);
        let snapshot = FeatureSnapshot::load(&target);
        let pair = |file: &str, name: &str| (file.to_string(), name.to_string());
        let map = features::FeatureMap {
            schema: features::MAP_SCHEMA_NAME.into(),
            schema_version: features::MAP_SCHEMA_VERSION,
            inputs: MapInputs {
                facts: features::facts_digest(&facts).expect("digest"),
                features: snapshot.digest().to_string(),
                program: features::program_digest_now(&target, &facts),
                platform: features::platform(),
                probe: features::MAP_PROBE.to_string(),
            },
            unwatched: Vec::new(),
            unwatched_reasons: Vec::new(),
            scenarios: vec![features::ScenarioRecord {
                feature: "f".into(),
                scenario: "s".into(),
                end: "exit 0".into(),
                stdout_bytes: 0,
                stderr_bytes: 0,
                stderr_head: String::new(),
                stable: true,
                probe_agrees: true,
                noted: "complete".into(),
                reason: None,
                functions: vec![pair("src/add.c", "add"), pair("src/main.c", "main")],
                files_left: 0,
            }],
        };
        std::fs::write(features::map_path(&ledger), map.to_bytes().expect("bytes"))
            .expect("the map");
        let piece = |id: &str, file: &str| -> Unit {
            toml::from_str(&format!(
                "id = \"{id}\"\nstatus = \"verified\"\nfiles = [\"{file}\"]\nsymbols = [\"x\"]\n"
            ))
            .expect("unit")
        };
        let add = piece("u-add", "src/add.c");
        let table = piece("u-table", "src/table.c");
        let pieces = [(&add, "pieces/add".into()), (&table, "pieces/table".into())];
        // The report of 9 runs on real inputs, of this program.
        let report: ic::Report = serde_json::from_str(
            r#"{"schema": "ruharness-inputs-check", "schema_version": 1,
                "ran_at": "2026-12-22T23:59:58Z",
                "programs": {"c": "blake3:c", "mixed": "blake3:m"},
                "pieces": [], "mixed_link": null, "run_timeout_secs": 10,
                "shapes": [], "shapes_left_out": 0,
                "counts": {"inputs_found": 9, "inputs_run": 9, "inputs_left_out": 0,
                           "inputs_too_large": 0, "inputs_count_stopped": false,
                           "runs": 9, "identical": 9, "identical_both_error": 0,
                           "skipped": {}, "different": 0},
                "differences": [], "named": null}"#,
        )
        .expect("a report");
        let real = |report: ic::Report, since: ic::Since, made: Made| {
            let read = ic::ReportToday {
                report,
                state: ic::State::Fresh,
                since,
                files: ic::FilesSince::default(),
                made,
            };
            RealInputs::of(ic::Today::Read(Box::new(read)), None, "migration")
        };
        let real_inputs = real(report.clone(), ic::Since::default(), Made::Here);
        let ran = || {
            what_ran(&Ran {
                target: &target,
                ledger: &ledger,
                facts: &facts,
                snapshot: &snapshot,
                real_inputs: &real_inputs,
                pieces: &pieces,
                flags: &[],
            })
        };
        assert_eq!(
            ran().0,
            Functions::Recorded {
                ran: 2,
                watched: 2,
                unwatched: 0,
                incomplete: 0,
                never_run: Vec::new(),
                not_known: Vec::new(),
                no_function: vec!["pieces/table".into()],
            }
        );

        // The record of the watched runs beside it. No scenario runs `add`
        // now, and `sub`, of a third piece, is watched too.
        put("src/sub.c", "int sub(int a) { return a; }\n");
        put("migration/inputs/one.txt", "1");
        let mut facts = facts.clone();
        facts.files.push(file("src/sub.c"));
        facts.symbols.push(symbol("sub", "src/sub.c", "function"));
        let sub = piece("u-sub", "src/sub.c");
        let pieces = [
            (&add, "pieces/add".into()),
            (&sub, "pieces/sub".into()),
            (&table, "pieces/table".into()),
        ];
        let store_map = |scenario: Vec<Pair>, unwatched: Vec<Pair>, facts: &Facts| {
            let mut map = map.clone();
            map.inputs.facts = features::facts_digest(facts).expect("digest");
            map.inputs.program = features::program_digest_now(&target, facts);
            map.scenarios[0].functions = scenario;
            map.unwatched = unwatched;
            std::fs::write(features::map_path(&ledger), map.to_bytes().expect("bytes"))
                .expect("the map");
        };
        let forms = crate::watched::forms_now(&[], &snapshot);
        let its = Of {
            ran_at: report.ran_at.clone(),
            runs: 9,
            files: 9,
        };
        let record = Record {
            ran_at: "2026-12-23T00:00:10Z".into(),
            // Not what a run is given today.
            run_timeout_secs: 7,
            watched: 3,
            not_counted: [("c-timed-out".to_string(), 1)].into(),
            functions: vec![pair("src/add.c", "add"), pair("src/main.c", "main")],
            ..Record::new(
                crate::watched::made_from(&target, &ledger, &facts, &forms, 4).expect("made"),
                its.clone(),
                4,
            )
        };
        let store = |record: &Record| {
            std::fs::write(
                watched::path(&ledger),
                record.to_bytes().expect("the bytes"),
            )
            .expect("the record");
        };
        let beside = |real_inputs: &RealInputs, facts: &Facts, snapshot: &FeatureSnapshot| {
            let of = Ran {
                target: &target,
                ledger: &ledger,
                facts,
                snapshot,
                real_inputs,
                pieces: &pieces,
                flags: &[],
            };
            what_ran(&of).1
        };
        let now = |facts: &Facts, snapshot: &FeatureSnapshot| beside(&real_inputs, facts, snapshot);
        let current = |facts: &Facts| match now(facts, &snapshot) {
            Watched::Current(runs) => *runs,
            other => panic!("not current: {other:?}"),
        };
        store_map(vec![pair("src/main.c", "main")], Vec::new(), &facts);
        assert_eq!(now(&facts, &snapshot), Watched::NotRecorded);
        store(&record);
        let expected = WatchedRuns {
            // The day of the comparison, and not of the watching after it.
            when: "2026-12-22".into(),
            of: its,
            files: 4,
            watched: 3,
            not_counted: vec![("the C program did not finish in 7 s".into(), 1)],
            ran: 2,
            could_be_watched: 3,
            unwatched: 0,
            unknown: 0,
            beside: Some(BesideScenarios {
                by_none: Some(1),
                not_known: 0,
                either: 2,
            }),
            reached: vec!["pieces/add".into()],
            not_reached: vec!["pieces/sub".into()],
            not_known: Vec::new(),
        };
        assert_eq!(current(&facts), expected);

        // Where the two disagree on what could be watched, less is claimed.
        store_map(
            vec![pair("src/main.c", "main")],
            vec![pair("src/sub.c", "sub")],
            &facts,
        );
        let less = WatchedRuns {
            not_reached: Vec::new(),
            not_known: vec!["pieces/sub".into()],
            ..expected.clone()
        };
        assert_eq!(current(&facts), less);
        // What the map could not watch a scenario may well run: a watched run
        // that ran it does not make it one that no scenario ran.
        store_map(
            vec![pair("src/main.c", "main")],
            vec![pair("src/add.c", "add")],
            &facts,
        );
        let perhaps = WatchedRuns {
            beside: Some(BesideScenarios {
                by_none: Some(0),
                not_known: 1,
                either: 2,
            }),
            ..expected.clone()
        };
        assert_eq!(current(&facts), perhaps);
        store_map(vec![pair("src/main.c", "main")], Vec::new(), &facts);
        store(&Record {
            unwatched: vec![pair("src/sub.c", "sub")],
            ..record.clone()
        });
        let unwatched = WatchedRuns {
            could_be_watched: 2,
            unwatched: 1,
            ..less
        };
        assert_eq!(current(&facts), unwatched);

        // A function the program does not have is counted as that alone.
        store(&Record {
            functions: vec![
                pair("src/add.c", "add"),
                pair("src/gone.c", "gone"),
                pair("src/main.c", "main"),
            ],
            ..record.clone()
        });
        let unknown = WatchedRuns {
            unknown: 1,
            ..expected.clone()
        };
        assert_eq!(current(&facts), unknown);
        store(&record);

        // Without a map the watched runs stand alone; beside one that lacks
        // a scenario no piece is named.
        std::fs::remove_file(features::map_path(&ledger)).expect("the test's own file");
        let alone = WatchedRuns {
            beside: None,
            reached: Vec::new(),
            ..expected.clone()
        };
        assert_eq!(current(&facts), alone);
        let mut part = map.clone();
        part.inputs.facts = features::facts_digest(&facts).expect("digest");
        part.inputs.program = features::program_digest_now(&target, &facts);
        part.scenarios[0].probe_agrees = false;
        std::fs::write(features::map_path(&ledger), part.to_bytes().expect("bytes"))
            .expect("the map");
        let in_part = WatchedRuns {
            beside: Some(BesideScenarios {
                by_none: None,
                not_known: 0,
                either: 2,
            }),
            reached: Vec::new(),
            not_reached: Vec::new(),
            ..expected
        };
        assert_eq!(current(&facts), in_part);

        // It holds while what it was made from is as it was.
        let older = |real_inputs: &RealInputs| match beside(real_inputs, &facts, &snapshot) {
            Watched::Older(old) => {
                assert_eq!(
                    (old.when.as_str(), old.watched, old.functions),
                    ("2026-12-23", 3, 2)
                );
                old.why
            }
            other => panic!("not older: {other:?}"),
        };
        let changed = || match older(&real_inputs) {
            NoLonger::Changed(changed) => changed,
            other => panic!("nothing changed: {other:?}"),
        };
        // And only beside the report of its own runs: with none there, one
        // that is out of date, one from elsewhere, one that cannot be read, one of another run,
        // or one of a program that did not link, no piece is named.
        let of_another = |change: fn(&mut ic::Report)| {
            let mut other = report.clone();
            change(&mut other);
            real(other, ic::Since::default(), Made::Here)
        };
        let states = [
            (RealInputs::NotRun, NoLonger::NoReport),
            (
                real(
                    report.clone(),
                    ic::Since {
                        only_order: true,
                        ..ic::Since::default()
                    },
                    Made::Here,
                ),
                NoLonger::ReportOlder("the plan's order changed".into()),
            ),
            (
                real(report.clone(), ic::Since::default(), Made::CameWith),
                NoLonger::ReportElsewhere(Made::CameWith),
            ),
            (
                RealInputs::Unreadable("migration/inputs-check.json".into()),
                NoLonger::ReportUnreadable,
            ),
            (
                of_another(|r| r.ran_at = "2026-12-23T08:00:00Z".into()),
                NoLonger::AnotherRun,
            ),
            (
                of_another(|r| r.counts = ic::Counts::default()),
                NoLonger::AnotherRun,
            ),
            // The same second and other totals: not the same run either.
            (of_another(|r| r.counts.runs = 10), NoLonger::AnotherRun),
            (
                of_another(|r| r.counts.inputs_run = 10),
                NoLonger::AnotherRun,
            ),
        ];
        for (real_inputs, why) in &states {
            assert_eq!(older(real_inputs), *why);
        }
        put("migration/inputs/one.txt", "2");
        assert_eq!(changed(), "the files it runs on changed");
        put("migration/inputs/one.txt", "1");
        store(&Record {
            made_from: MadeFrom {
                program: "another".into(),
                ..record.made_from.clone()
            },
            ..record.clone()
        });
        assert_eq!(changed(), "the program's C, or how it is built, changed");
        // The same program under another name may run other functions.
        store(&Record {
            made_from: MadeFrom {
                name: "q".into(),
                ..record.made_from.clone()
            },
            ..record.clone()
        });
        assert_eq!(changed(), "the name the program runs under changed");

        // One of a copy that did not build, and one that cannot be read.
        // The first is told as that, whatever changed since: it held no run.
        store(&record.could_not("the scratch copy does not build"));
        let could_not = |changed: &str| {
            Watched::CouldNot(Box::new(NothingWatched {
                when: "2026-12-23".into(),
                why: "the scratch copy does not build".into(),
                changed: changed.into(),
            }))
        };
        assert_eq!(now(&facts, &snapshot), could_not(""));
        for (real_inputs, _) in &states {
            assert_eq!(beside(real_inputs, &facts, &snapshot), could_not(""));
        }
        put("migration/inputs/one.txt", "2");
        assert_eq!(
            now(&facts, &snapshot),
            could_not("the files it runs on changed")
        );
        put("migration/features/real-inputs.json", "{");
        assert_eq!(
            now(&facts, &snapshot),
            Watched::Unreadable("migration/features/real-inputs.json".into())
        );
    }

    /// The forms of the start's check are known while it is of today's
    /// scenarios, and those of scenarios that name no input are not among them.
    #[test]
    fn the_forms_of_the_starts_check_are_known_only_of_todays_scenarios() {
        let features = features::parse(
            "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
             [[scenario]]\nfeature = \"f\"\nid = \"a\"\nargs = [\"-a\", \"{input}\"]\n\
             input = \"sample:text\"\nenv = { LEVEL = \"9\" }\n\
             [[scenario]]\nfeature = \"f\"\nid = \"b\"\nargs = [\"-b\"]\nenv = { OTHER = \"1\" }\n",
            std::path::Path::new("features.toml"),
            "migration",
        )
        .expect("features");
        let today = FeatureSnapshot::Valid {
            features,
            digest: "blake3:today".into(),
        };
        let of = |digest: &str| {
            let inputs = harness_core::verdict::VerdictInputs {
                features: digest.into(),
                ..Default::default()
            };
            Verdict::new("u-main", inputs, Vec::new())
        };
        let forms = |snapshot, verdict: Option<&Verdict>| {
            start_forms(&["-c".to_string()], snapshot, verdict)
                .map(|forms| forms.iter().map(ic::Shape::words).collect::<Vec<_>>())
        };
        let known = Some(vec!["-c".to_string(), "LEVEL=9 -a".to_string()]);
        assert_eq!(forms(&today, Some(&of("blake3:today"))), known);
        assert_eq!(forms(&today, Some(&of("blake3:before"))), None);
        assert_eq!(forms(&today, None), None);
        let invalid = FeatureSnapshot::Invalid("no".into());
        assert_eq!(forms(&invalid, Some(&of(invalid.digest()))), None);
    }

    /// A scenario with a file that cannot be used was not run by the start's
    /// check either, in no form of it, and its line says which file.
    #[test]
    fn a_scenario_without_one_of_its_files_was_run_in_no_form() {
        let features = features::parse(
            "schema_version = 1\n[[feature]]\nid = \"f\"\nname = \"F\"\n\
             [[scenario]]\nfeature = \"f\"\nid = \"a\"\nargs = [\"-a\", \"{input}\"]\n\
             input = \"sample:text\"\nfiles = [\"d/x\"]\n\
             [[scenario]]\nfeature = \"f\"\nid = \"b\"\nargs = [\"-b\", \"{input}\"]\n\
             input = \"sample:text\"\nfiles = [\"sample:rand\"]\n",
            std::path::Path::new("features.toml"),
            "migration",
        )
        .expect("features");
        let today = FeatureSnapshot::Valid {
            features,
            digest: "blake3:today".into(),
        };
        let inputs = harness_core::verdict::VerdictInputs {
            features: "blake3:today".into(),
            features_skipped: vec!["f/a: file-unusable".into()],
            ..Default::default()
        };
        let verdict = Verdict::new("u-main", inputs, Vec::new());
        let forms = start_forms(&[], &today, Some(&verdict)).expect("known");
        assert_eq!(
            forms.iter().map(ic::Shape::words).collect::<Vec<_>>(),
            [
                "no flags",
                "-b (with the sample sample_rand.bin in its folder)"
            ]
        );
        let why: Vec<String> = scenarios(&today, Some(&verdict))
            .not_compared
            .into_iter()
            .map(|(_, why)| why)
            .collect();
        assert_eq!(
            why,
            [
                "its file d/x is not here — put the file back or change the scenario",
                "no check of it is recorded for the program as it stands"
            ]
        );
    }

    /// The report on disk is of the files its runs put beside the inputs: one
    /// that changed since, or is gone, makes it an older one, and that is what
    /// the README is told.
    #[test]
    fn a_report_on_disk_is_older_than_a_changed_file_beside_the_inputs() {
        // The test process's own adoption file, never the person's.
        harness_core::adopt::testing::adoption_file();
        let tmp = TempDir::new("reach-older-file");
        let root = tmp.path();
        std::fs::create_dir_all(root.join("d")).expect("folder");
        std::fs::create_dir_all(root.join("migration")).expect("folder");
        std::fs::write(
            root.join("harness.toml"),
            "schema_version = 1\n[target]\nname = \"p\"\nsource_dir = \"src\"\n",
        )
        .expect("written");
        let dict = root.join("d/x.dict");
        std::fs::write(&dict, "one").expect("written");
        let target = TargetContext::load(root).expect("the target");
        let ledger = Ledger::of(&target);
        // Made after the project was adopted: on this computer.
        harness_core::adopt::testing::adopt(root);
        let ran_at = harness_core::ledger::now_utc();
        let hash = harness_core::hash::bytes_hash(b"one");
        std::fs::write(
            ic::report_path(&ledger),
            format!(
                r#"{{"schema": "ruharness-inputs-check", "schema_version": 1,
                    "ran_at": "{ran_at}",
                    "programs": {{"c": "blake3:c", "mixed": "blake3:m"}},
                    "pieces": [], "mixed_link": null, "run_timeout_secs": 10,
                    "shapes": [{{"args": ["-c", "{{input}}"], "stdout": "pipe",
                                "files": [{{"file": "d/x.dict", "hash": "{hash}"}}],
                                "from": ["f/a"]}}],
                    "shapes_left_out": 0,
                    "counts": {{"inputs_found": 9, "inputs_run": 9, "inputs_left_out": 0,
                               "inputs_too_large": 0, "inputs_count_stopped": false,
                               "runs": 9, "identical": 9, "identical_both_error": 0,
                               "skipped": {{}}, "different": 0}},
                    "differences": [], "named": null}}"#
            ),
        )
        .expect("written");
        let now = || {
            let today = ic::today(&target, &ic::pieces_now(&target));
            RealInputs::of(today, None, &target.ledger_rel())
        };
        assert!(matches!(now(), RealInputs::Current(..)), "{:?}", now());
        let is_older = |became: &str| match now() {
            RealInputs::OutOfDate(old) => {
                let changed = format!("1 file to stand beside the inputs {became}");
                assert_eq!((old.changed, old.counts.runs), (changed, 9));
            }
            other => panic!("{other:?}"),
        };
        std::fs::write(&dict, "two").expect("written");
        is_older("changed");
        std::fs::remove_file(&dict).expect("gone");
        is_older("went missing");
        let said = harness_core::reach::section(
            "p",
            &Reach {
                flags: Vec::new(),
                scenarios: Scenarios::default(),
                real_inputs: now(),
                own_tests: OwnTests::NoReport(ot::SuitesFile::Missing),
                start: Start::default(),
                functions: Functions::NotRecorded("none".into()),
                watched: Watched::default(),
                watch_command: String::new(),
                test_programs: Vec::new(),
                unsafe_uses: UnsafeUses::default(),
                speed: Speed::NotMeasured,
                varied: Varied::default(),
                writers: Vec::new(),
                reads_environment: Vec::new(),
            },
        );
        assert!(
            said.contains(&format!(
                "**The real inputs.** The check of the whole program on many real inputs: its last \
                 result ({} UTC) is from before 1 file to stand beside the inputs went missing. \
                 That result does not count for the program as it stands.\n",
                &ran_at[..10]
            )),
            "{said}"
        );
    }

    #[test]
    fn a_piece_may_read_the_environment_when_the_plan_says_so_and_its_c_does() {
        let calls = |name: &str| Facts {
            frontend: "t".into(),
            refs: vec![harness_core::facts::RefRecord {
                from: "u".into(),
                file: "src/u.c".into(),
                to: name.into(),
                refkind: "call".into(),
                resolved: false,
            }],
            ..Facts::default()
        };
        let allowed = unit("allowed = [\"environment\"]\n");
        assert!(may_read_environment(&calls("getenv"), &allowed));
        assert!(!may_read_environment(&calls("puts"), &allowed));
        assert!(!may_read_environment(&calls("getenv"), &unit("")));
    }
}
