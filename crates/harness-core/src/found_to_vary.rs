//! What was once found not to print the same on every run
//! (docs/SCHEMAS.md "found-to-vary.jsonl"): a test program, on the C it was
//! run with. One check that passes proves nothing against such a finding, so
//! it stands for those files for good, whatever was measured of others in
//! between. The two records of a test program's checks hold only the newest,
//! so an edit that is undone would bring back a text no record knows.
//!
//! `units/<piece>/found-to-vary.jsonl` is only ever added to, one line per
//! set of files. [`crate::test_program::known_to_vary`] is the one place
//! that asks it.

use crate::deps::{Dependency, DependencyKind};
use crate::driver::DriverValidation;
use crate::error::Error;
use crate::ledger::Ledger;
use crate::memory_checker::{Switches, COMPARED_ENTRY};
use crate::verdict::{
    says_only_cut_off, says_test_changes_from_run_to_run, Check, Verdict, SANITIZERS_CHECK,
    SANITIZERS_RUST_CHECK,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The largest file read or written.
pub const MAX_FOUND_TO_VARY_BYTES: u64 = 4 * 1024 * 1024;

/// One line of the file: what was found, and of which files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// The digest of the piece's C.
    pub unit_source: String,
    /// The digest of the test program's text.
    pub driver: String,
    /// The pieces it was linked with, as C; their order says nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<Dependency>,
    /// Found on runs built with the memory checker: what those builds were
    /// given ([`Switches::compared_entry`]), since with other switches the
    /// program that ran is another one. Absent for the plain builds, which
    /// no switch changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_checker: Option<String>,
    /// The check that found it.
    pub check: String,
    /// What it said.
    pub detail: String,
    /// It was seen in two measures of these files. Asked of one that came
    /// from runs cut off alone ([`says_only_cut_off`]), which once proves
    /// nothing ([`crate::did_not_end`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seen_twice: bool,
    /// How long a run was given then, in seconds; only of one that came from
    /// runs cut off alone. With more time the same program may end well, so it
    /// says nothing under a longer limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_secs: Option<u64>,
    /// The day, `YYYY-MM-DD` (UTC).
    pub on: String,
}

impl Finding {
    /// What `record`, a check of a test program, found of that kind.
    pub fn of(record: &DriverValidation) -> Option<Finding> {
        let inputs = &record.inputs;
        Finding::among(
            &record.checks,
            [&inputs.unit_source, &inputs.driver],
            &inputs.dependencies,
            || checked_under(&inputs.toolchain),
        )
    }

    /// What `verdict`, a judge's of a piece, found of its test program.
    fn in_verdict(verdict: &Verdict) -> Option<Finding> {
        let inputs = &verdict.inputs;
        Finding::among(
            &verdict.checks,
            [&inputs.unit_source, &inputs.driver],
            &inputs.dependencies,
            || crate::memory_checker::as_compared(&inputs.toolchain),
        )
    }

    /// Every piece the test program was linked with was C, as in its own
    /// check, so that the finding is as good as one of that. Of one in Rust
    /// the fault may be that piece's.
    fn of_c_alone(&self) -> bool {
        all_c(&self.dependencies)
    }

    fn among(
        checks: &[Check],
        [unit_source, driver]: [&String; 2],
        dependencies: &[Dependency],
        checked_under: impl Fn() -> String,
    ) -> Option<Finding> {
        let check =
            (checks.iter()).find(|c| !c.passed && says_test_changes_from_run_to_run(&c.detail))?;
        Some(Finding {
            unit_source: unit_source.clone(),
            driver: driver.clone(),
            dependencies: dependencies.to_vec(),
            memory_checker: [SANITIZERS_CHECK, SANITIZERS_RUST_CHECK]
                .contains(&check.name.as_str())
                .then(checked_under),
            check: check.name.clone(),
            detail: check.detail.clone(),
            seen_twice: false,
            limit_secs: None,
            on: crate::ledger::now_utc().chars().take(10).collect(),
        })
    }

    /// This, seen for the second time, on runs given `limit_secs`; one that is
    /// certain needs neither.
    fn seen_again(self, limit_secs: u64) -> Finding {
        if self.certain() {
            return self;
        }
        Finding {
            seen_twice: true,
            limit_secs: Some(limit_secs),
            ..self
        }
    }

    /// It holds against the files it was made on where runs are given
    /// `limit_secs`. One made of runs that did not end or could not be started
    /// holds once it was seen twice (until then a busy machine may be all
    /// there was to it), and not once they are given longer.
    pub fn holds(&self, limit_secs: u64) -> bool {
        self.certain() || self.seen_twice && counts_under(self.limit_secs, limit_secs)
    }

    /// Runs that ended differed: no busy machine does that, and no time limit
    /// had a part in it.
    pub fn certain(&self) -> bool {
        !says_only_cut_off(&self.detail)
    }

    /// It says nothing any more once a run is given longer: it came of runs
    /// that were cut off, and says how long each was given. One without that,
    /// of an earlier harness, holds under any limit ([`counts_under`]).
    pub fn ends_with_a_longer_limit(&self) -> bool {
        !self.certain() && self.limit_secs.is_some()
    }

    /// What to say beside the way to mend the test program: where it is one,
    /// that a longer limit is the other way. Empty for every other finding.
    pub fn or_give_longer(&self) -> &'static str {
        match self.ends_with_a_longer_limit() {
            true => {
                ". If it only needs longer than a run is given, raise `timeout_secs` under \
                 [oracle] in harness.toml instead: what runs that were cut off said of it holds \
                 no longer then"
            }
            false => "",
        }
    }

    /// `<check>: <detail>`.
    pub fn words(&self) -> String {
        format!("{}: {}", self.check, self.detail)
    }

    /// Found by a check that `switches` changes nothing in.
    pub(crate) fn holds_under(&self, switches: &Switches) -> bool {
        made_under(self.memory_checker.as_deref(), switches)
    }

    /// `passed`, a check of these very files that passed, as it is to be
    /// taken: red, with what was found.
    pub fn stands_against(&self, passed: DriverValidation) -> DriverValidation {
        let mut checks = passed.checks;
        let at = (checks.iter().position(|c| c.name == self.check)).unwrap_or(checks.len());
        checks.truncate(at);
        checks.push(crate::verdict::Check {
            name: self.check.clone(),
            passed: false,
            detail: self.detail.clone(),
        });
        DriverValidation::new(passed.unit, passed.inputs, passed.policy, checks, None)
    }

    fn same_files(&self, other: &Finding) -> bool {
        self.unit_source == other.unit_source
            && self.driver == other.driver
            && self.memory_checker == other.memory_checker
            && same_pieces(&self.dependencies, &other.dependencies)
    }
}

/// Whether runs that were cut off when each was given `then` seconds (`None`:
/// an earlier harness did not say) say anything where one is given `now`: only
/// when that is no longer. The one rule for the test program, the C and the
/// Rust.
pub fn counts_under(then: Option<u64>, now: u64) -> bool {
    then.is_none_or(|then| now <= then)
}

/// Whether the judge ran the test program of `verdict` on nothing but C, as
/// its own check does: no piece it was linked with was in Rust.
pub fn as_the_test_program_is_checked(verdict: &Verdict) -> bool {
    all_c(&verdict.inputs.dependencies)
}

fn all_c(pieces: &[Dependency]) -> bool {
    pieces.iter().all(|d| d.kind == DependencyKind::C)
}

/// The refusal to go on with a try at the Rust of `unit` when its test
/// program varies with the C, as `said`. It ends in [`to_mend`], which a
/// caller that knows how the test program was made can put in better words.
pub fn while_judging(unit: &str, said: &str) -> String {
    format!(
        "{unit}'s test program does not give the same result on every run with the C itself, so \
         no Rust can be judged by it, and the attempt was left as it was. {}. The judge said: {said}",
        to_mend(unit)
    )
}

/// The command [`while_judging`] names, in its words.
pub fn to_mend(unit: &str) -> String {
    format!(
        "The test program is what must be mended, not the Rust: `harness gen-driver {unit} \
         --promote`"
    )
}

/// Whether runs whose builds with the memory checker were given `made`
/// (`None`: plain builds) are runs of what `switches` build.
pub(crate) fn made_under(made: Option<&str>, switches: &Switches) -> bool {
    made.is_none_or(|made| made == switches.compared_entry())
}

/// What the builds with the memory checker of the check that recorded
/// `toolchain` were given, as [`Switches::compared_entry`] says it. An
/// earlier harness, which gave them nothing, recorded nothing.
pub(crate) fn checked_under(toolchain: &[String]) -> String {
    (toolchain.iter())
        .find(|t| t.starts_with(COMPARED_ENTRY))
        .cloned()
        .unwrap_or_else(|| COMPARED_ENTRY.to_string())
}

/// The same pieces, in whatever order: a new plan may list them in another,
/// and the program linked from them is the same.
pub(crate) fn same_pieces(a: &[Dependency], b: &[Dependency]) -> bool {
    let sorted = |pieces: &[Dependency]| {
        let mut all: Vec<(String, bool, String)> = (pieces.iter())
            .map(|d| {
                let rust = d.kind == crate::deps::DependencyKind::Rust;
                (d.unit.clone(), rust, d.digest.clone())
            })
            .collect();
        all.sort();
        all
    };
    sorted(a) == sorted(b)
}

/// The findings of `unit`'s test programs, the oldest first; no file is
/// none. A link, a file over [`MAX_FOUND_TO_VARY_BYTES`] or a line that
/// cannot be read is an error that names the file and the line: a finding is
/// never dropped in silence.
pub fn load(ledger: &Ledger, unit: &str) -> Result<Vec<Finding>, Error> {
    Ok(read(&ledger.found_to_vary_path(unit))?.1)
}

/// `e`, which kept the list of `unit` from being read, as every command says
/// it: with the way out.
pub(crate) fn unreadable(unit: &str, e: &Error) -> Error {
    Error::Invariant(format!(
        "whether {unit}'s test program was once found not to print the same on every run cannot \
         be read, so nothing is judged by it and no model is asked: {}. Put that file back as it \
         was (git)",
        crate::text::safe_line(&e.to_string())
    ))
}

/// The file's text and its lines.
fn read(path: &Path) -> Result<(String, Vec<Finding>), Error> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(Error::io(path, e)),
        Ok(_) => {}
    }
    let bytes = crate::ledger::read_regular(path, MAX_FOUND_TO_VARY_BYTES)?;
    let text = String::from_utf8(bytes).map_err(|_| Error::parse(path, "not UTF-8 text"))?;
    let found = (text.lines().enumerate())
        .map(|(n, line)| {
            serde_json::from_str(line)
                .map_err(|e| Error::parse(path, format!("line {}: {e}", n + 1)))
        })
        .collect::<Result<_, _>>()?;
    Ok((text, found))
}

/// Add what `record`, a check of `unit`'s test program, found of that kind,
/// every earlier line kept as it is; nothing when it found none that holds
/// ([`Finding::holds`]), or when the file holds a finding of the same files
/// already: a certain one is added beside one of runs that were cut off, and
/// one of those beside one that has lapsed.
pub fn add(ledger: &Ledger, unit: &str, record: &DriverValidation) -> Result<(), Error> {
    Finding::of(record).map_or(Ok(()), |found| add_finding(ledger, unit, found))
}

fn add_finding(ledger: &Ledger, unit: &str, new: Finding) -> Result<(), Error> {
    let limit = new.limit_secs.unwrap_or_default();
    if !new.holds(limit) {
        return Ok(());
    }
    let path = ledger.found_to_vary_path(unit);
    let (mut text, found) = read(&path).map_err(|e| unreadable(unit, &e))?;
    let as_good = |f: &Finding| f.certain() || !new.certain() && f.holds(limit);
    if found.iter().any(|f| as_good(f) && f.same_files(&new)) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let line = serde_json::to_string(&new)
        .map_err(|e| Error::Invariant(format!("serialize a finding of varying: {e}")))?;
    text.push_str(&line);
    text.push('\n');
    if text.len() as u64 > MAX_FOUND_TO_VARY_BYTES {
        return Err(Error::Invariant(format!(
            "{} would grow past {MAX_FOUND_TO_VARY_BYTES} bytes",
            path.display()
        )));
    }
    crate::ledger::write_atomic(&path, text.as_bytes())
}

/// Add what the judge found of `unit`'s test program while it judged the
/// piece's Rust with nothing but C beside it, `verdict`, and what `earlier`,
/// the verdict it takes the place of, had found.
pub fn add_judged(
    ledger: &Ledger,
    unit: &str,
    verdict: &Verdict,
    earlier: Option<&Verdict>,
) -> Result<(), Error> {
    let found = [earlier, Some(verdict)].into_iter().flatten();
    for found in found.filter_map(Finding::in_verdict) {
        if found.of_c_alone() {
            add_finding(ledger, unit, found)?;
        }
    }
    Ok(())
}

/// Add what `verdict`, which is none since runs of the C were cut off
/// ([`Verdict::only_cut_off`]), saw for the second time in a row, each run
/// given `limit_secs`, and answer whether it could: only of runs of which
/// others ended, and with nothing but C linked. Otherwise a program that never
/// ends, or the Rust of another piece, may be all there is to it, and a measure
/// settles that.
pub(crate) fn add_seen_twice(
    ledger: &Ledger,
    verdict: &Verdict,
    limit_secs: u64,
) -> Result<bool, Error> {
    let mut seen = verdict.clone();
    for check in &mut seen.checks {
        if let Some(words) = check.seen_when_cut_off() {
            check.detail = words.to_string();
        }
    }
    match Finding::in_verdict(&seen).filter(Finding::of_c_alone) {
        Some(found) => {
            add_finding(ledger, &verdict.unit, found.seen_again(limit_secs))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Keep `check`, a check of the test program of `unit` where it lives, as
/// the newest measure, and, when it `counts`, as the record too. What it
/// found of varying is added to the list first, and so is what the records
/// it takes the place of had found (one an earlier harness made is on no
/// list). One that passed takes the note of a measure whose runs did not end
/// away ([`crate::did_not_end`]). `seen_again`: runs of it were cut off, and
/// so they were in an earlier measure of the same files; then how long each
/// was given, in seconds.
///
/// `Some`: one line for the person, that a record it took the place of could
/// not be read, so that what it had found is lost. That stops nothing: a new
/// measure is the way out of such a record.
pub fn keep(
    ledger: &Ledger,
    unit: &str,
    check: &DriverValidation,
    counts: bool,
    seen_again: Option<u64>,
) -> Result<Option<String>, Error> {
    let record = ledger.driver_validation_path(unit);
    let newest = ledger.driver_measure_path(unit);
    let mut lost = Vec::new();
    for path in [&record, &newest] {
        match DriverValidation::load(path) {
            Ok(old) => add(ledger, unit, &old)?,
            Err(e) if e.is_not_found() => {}
            Err(e) => lost.push(crate::text::safe_line(&e.to_string())),
        }
    }
    if let Some(found) = Finding::of(check) {
        let found = match seen_again {
            Some(limit) => found.seen_again(limit),
            None => found,
        };
        add_finding(ledger, unit, found)?;
    }
    if counts {
        check.store(&record)?;
    }
    check.store(&newest)?;
    if check.green {
        crate::did_not_end::settle(ledger, unit)?;
        crate::not_judged::ended_with_c_alone(ledger, unit, &check.inputs)?;
    }
    Ok((!lost.is_empty()).then(|| {
        format!(
            "what an earlier check had found of {unit}'s test program could not be read, and is \
             not kept: {}",
            lost.join("; ")
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::VerdictInputs;

    fn verdict(kind: DependencyKind, detail: &str) -> Verdict {
        let inputs = VerdictInputs {
            unit_source: "blake3:c".into(),
            driver: "blake3:d".into(),
            dependencies: vec![Dependency {
                unit: "u-a".into(),
                kind,
                digest: "blake3:a".into(),
            }],
            ..VerdictInputs::default()
        };
        let check = Check {
            name: "differential-driver".into(),
            passed: detail.is_empty(),
            detail: detail.into(),
        };
        Verdict::new("u", inputs, vec![check])
    }

    /// What the judge finds of a test program goes on the list when every
    /// piece beside it was C, as in the test program's own check, and what
    /// the verdict before had found with it. Runs that were cut off count
    /// the second time they are seen on the same files.
    #[test]
    fn what_the_judge_finds_goes_on_the_list_when_every_piece_was_c() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-found-by-the-judge-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&root).ok();
        let ledger = Ledger::new(&root);
        std::fs::create_dir_all(ledger.unit_dir("u")).expect("folder");
        let lines = || load(&ledger, "u").expect("the list").len();
        let varies = format!(
            "{}4 of 20 runs differed",
            crate::verdict::TEST_VARIES_LEAD_IN
        );
        let cut_off = format!(
            "{}1 of 9 runs differed from the others. The first difference: most runs exited 0, \
             one run timed out (timed out after 9s)",
            crate::verdict::TEST_VARIES_LEAD_IN
        );
        let add = |now: &Verdict, then: Option<&Verdict>| {
            add_judged(&ledger, "u", now, then).expect("added")
        };
        let of = verdict;
        let (c, rust) = (DependencyKind::C, DependencyKind::Rust);
        add(&of(rust, &varies), Some(&of(rust, &varies)));
        add(&of(c, ""), None);
        assert_eq!(lines(), 0);
        add(&of(c, &cut_off), Some(&of(c, &cut_off)));
        let seen_twice = |now: &Verdict| {
            let mut now = now.clone();
            now.checks[0] = Check::cut_off("differential-driver", &now.checks[0].detail);
            add_seen_twice(&ledger, &now, 9).expect("added")
        };
        assert!(!seen_twice(&of(rust, &cut_off)));
        assert!(!seen_twice(&of(c, "C-side run failed: timed out after 9s")));
        assert_eq!(lines(), 0);
        assert!(seen_twice(&of(c, &cut_off)));
        assert_eq!(lines(), 1);
        // One that is certain is written beside it, once, and not the other
        // way round.
        add(&of(c, &varies), None);
        add(&of(c, &varies), None);
        assert!(seen_twice(&of(c, &cut_off)));
        assert_eq!(lines(), 2);
        // One of runs that were cut off lapses where a run is given longer, and
        // the next is written beside it; what is certain holds under any limit.
        std::fs::write(ledger.found_to_vary_path("u"), "").expect("emptied");
        assert!(seen_twice(&of(c, &cut_off)) && seen_twice(&of(c, &cut_off)));
        let found = load(&ledger, "u").expect("the list");
        assert_eq!((found.len(), found[0].limit_secs), (1, Some(9)));
        assert!(found[0].holds(9) && found[0].holds(3) && !found[0].holds(10));
        let longer = Finding::in_verdict(&of(c, &cut_off)).expect("found");
        add_finding(&ledger, "u", longer.seen_again(10)).expect("added");
        assert_eq!(lines(), 2);
        let certain = Finding::in_verdict(&of(c, &varies)).expect("found");
        assert!(certain.holds(1_000_000) && certain.clone().seen_again(9) == certain);
        std::fs::write(ledger.found_to_vary_path("u"), "").expect("emptied");
        add(&of(c, "red for another reason"), Some(&of(c, &varies)));
        assert_eq!(lines(), 1, "what the verdict before it had found is kept");
        add(&of(c, &varies), None);
        assert_eq!(lines(), 1, "the same files once");
        // Seen on runs with the memory checker, of either build: other
        // switches make it another program.
        for check in ["sanitizers", "sanitizers-rust"] {
            let mut seen = of(c, &varies);
            seen.checks[0].name = check.into();
            let found = Finding::in_verdict(&seen).expect("found");
            assert_eq!(
                found.memory_checker.as_deref(),
                Some(COMPARED_ENTRY),
                "{check}"
            );
        }
        std::fs::remove_dir_all(&root).ok();
    }
}
