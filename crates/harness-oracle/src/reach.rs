//! How far the checks of a finished program reach, read from the ledger for
//! the README that [`crate::export`] writes: the facts of
//! [`harness_core::reach`], each from the record that holds it. A record that
//! is missing, cannot be read or is of another program than today's comes out
//! as not known, never as an error: the README says so, and the export goes
//! on.

use crate::{whole_program_args, REAL_INPUTS_CHECK};
use harness_core::allowed::{self, standing, Permission, Standing};
use harness_core::attempts::{self, AttemptRecord, Authorship};
use harness_core::driver::DriverValidation;
use harness_core::features::{self, FeatureSnapshot, MapInputs, MapState};
use harness_core::inputs_check as ic;
use harness_core::ledger::Ledger;
use harness_core::perf::{self, results, workloads};
use harness_core::reach::{
    Caught, Functions, Measure, Measures, NotCounted, OldReport, Reach, RealInputs, Scenarios,
    Seen, Speed, Start, Strength, UnsafeUses, Varied, Writer,
};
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
    Ok(Reach {
        scenarios: scenarios(&snapshot, verdict.as_ref()),
        real_inputs: real_inputs(from),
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
        functions: functions(from, &snapshot),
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
    (verdict?.inputs.features == snapshot.digest()).then(|| ic::shapes(flags, scenarios).0)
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
            Some(why) => why.words(),
            None => "no check of it is recorded for the program as it stands",
        };
        out.not_compared.push((s.clone(), why.to_string()));
    }
    out
}

/// The check on many real inputs, and whether it is of the program as it is.
fn real_inputs(from: &From<'_>) -> RealInputs {
    let report = ic::load(from.ledger);
    match (
        ic::state(report.as_ref(), &ic::pieces_now(from.target)),
        report,
    ) {
        (ic::State::Fresh, Some(report)) => RealInputs::Current(Box::new(report)),
        (_, Some(report)) => RealInputs::OutOfDate(Box::new(OldReport {
            when: report
                .ran_at
                .get(..10)
                .unwrap_or(&report.ran_at)
                .to_string(),
            did_not_link: report.mixed_link.is_some(),
            counts: report.counts,
        })),
        (_, None) => {
            // No report, or one that is there and says nothing.
            let path = ic::report_path(from.ledger);
            match std::fs::symlink_metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => RealInputs::NotRun,
                _ => RealInputs::Unreadable(shown(from, &path)),
            }
        }
    }
}

/// How much of the C the scenarios ran, from the features map when it is of
/// today's program and scenarios. Only the program's own files count: a scan
/// may know others.
fn functions(from: &From<'_>, snapshot: &FeatureSnapshot) -> Functions {
    let not = |why: &str| Functions::NotRecorded(why.to_string());
    let list = match snapshot {
        FeatureSnapshot::Valid { features, .. } if !features.scenarios.is_empty() => features,
        FeatureSnapshot::Invalid(_) => {
            return not("the file that describes the scenarios could not be read")
        }
        _ => return not("no scenario is described"),
    };
    let map = match features::load_map(from.ledger, from.facts) {
        MapState::None => {
            return not("no map of it was made (`harness features map` makes one)");
        }
        MapState::Unreadable(why) => {
            return not(&format!("the map of it could not be read ({why})"));
        }
        MapState::Loaded { map, .. } => map,
    };
    let Ok(facts) = features::facts_digest(from.facts) else {
        return not("the scan of the C could not be read");
    };
    let why = map.out_of_date(&MapInputs {
        facts,
        features: snapshot.digest().to_string(),
        program: features::program_digest_now(from.target, from.facts),
        platform: features::platform(),
        probe: features::MAP_PROBE.to_string(),
    });
    if !why.is_empty() {
        return not(&format!(
            "the map of it is out of date ({}; `harness features map` makes it again)",
            why.join(", ")
        ));
    }
    type Pair = (String, String);
    let program: BTreeSet<String> = features::program_paths(from.target, from.facts)
        .into_iter()
        .collect();
    let all: BTreeSet<Pair> = from
        .facts
        .symbols
        .iter()
        .filter(|s| s.is_function() && program.contains(&s.file))
        .map(|s| (s.file.clone(), s.name.clone()))
        .collect();
    let ran: BTreeSet<&Pair> = map
        .scenarios
        .iter()
        .flat_map(|r| &r.functions)
        .filter(|p| all.contains(*p))
        .collect();
    // One that ran was watched, whatever else the map says of it.
    let unwatched: BTreeSet<&Pair> = map
        .unwatched
        .iter()
        .filter(|p| all.contains(*p) && !ran.contains(*p))
        .collect();
    let whole = |s: &&features::Scenario| {
        map.scenarios.iter().any(|r| {
            r.feature == s.feature && r.scenario == s.id && r.noted == "complete" && r.probe_agrees
        })
    };
    let incomplete = list.scenarios.iter().filter(|s| !whole(s)).count();
    let (mut never_run, mut not_known, mut no_function) = (Vec::new(), Vec::new(), Vec::new());
    if incomplete == 0 {
        for (unit, folder) in &from.pieces {
            let own = || all.iter().filter(|p| unit.files.contains(&p.0));
            let list = if own().next().is_none() {
                &mut no_function
            } else if own().any(|p| ran.contains(p)) {
                continue;
            } else if own().any(|p| unwatched.contains(p)) {
                &mut not_known
            } else {
                &mut never_run
            };
            list.push(folder.clone());
        }
    }
    Functions::Recorded {
        ran: ran.len(),
        watched: all.len() - unwatched.len(),
        unwatched: unwatched.len(),
        incomplete,
        never_run,
        not_known,
        no_function,
    }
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
fn shown(from: &From<'_>, path: &std::path::Path) -> String {
    let path = path.strip_prefix(&from.target.root).unwrap_or(path);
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
        match harness_core::rust_varied::seen_of_crate(from.ledger, &unit.id, &dir) {
            Ok(found) => (out.seen).extend(found.into_iter().map(|(finding, certain)| {
                (
                    folder.to_string(),
                    Seen {
                        on: finding.on,
                        said: finding.detail,
                        certain,
                    },
                )
            })),
            Err(Error::Parse { path, .. } | Error::Io { path, .. }) => {
                out.unreadable.push(shown(from, &path))
            }
            Err(_) => {
                (out.unreadable).push(shown(from, &from.ledger.rust_found_to_vary_path(&unit.id)))
            }
        }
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
        let (main, add) = (piece("u-main", "src/main.c"), piece("u-add", "src/add.c"));
        let table = piece("u-table", "src/table.c");
        let plan: Plan = toml::from_str("schema_version = 1\n").expect("plan");
        let from = From {
            target: &target,
            ledger: &ledger,
            plan: &plan,
            facts: &facts,
            main: (&main, "p"),
            pieces: vec![(&add, "pieces/add".into()), (&table, "pieces/table".into())],
            unmeasured: BTreeSet::new(),
            rust: Vec::new(),
        };
        assert_eq!(
            functions(&from, &snapshot),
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
