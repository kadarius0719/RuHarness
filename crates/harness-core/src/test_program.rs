//! Whether the check of a piece's test program counts today: the one answer
//! for everyone who asks (`state status`, `run`, `migrate`, `promote`,
//! `gen-driver`, the cockpit). Until 2026-12-21 each asked in its own way,
//! and on the zstd run `migrate` refused a piece's test-program check as out
//! of date while the status line called the piece fresh.

use crate::deps::{self, Dependency};
use crate::did_not_end::Note;
use crate::driver::DriverValidation;
use crate::found_to_vary::{checked_under, made_under, same_pieces, Finding};
use crate::ledger::Ledger;
use crate::memory_checker::{self, Switches};
use crate::plan::Unit;
use crate::ruled_out::Leaning;
use crate::{attempts, grants, status, Error, Facts, TargetContext};

/// A unit's test program, as its files say (the cockpit's `◇ no test
/// program` · `◐ test program ready` · `◐ test program out of date`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestProgramState {
    /// No driver configured, or its file is missing.
    None,
    /// The driver exists and the judge takes it: a generated one with a
    /// green validation of today's C and driver, or one written by hand (no
    /// validation record and no generation attempts, `migrate`'s own rule).
    Ready,
    /// A generated driver whose recorded check does not count today
    /// ([`Check::out_of_date`] says why): `migrate` refuses it until it is
    /// made or measured again.
    OutOfDate,
}

/// The binding of inputs that could not be read: no record carries it.
pub const UNREADABLE_DIGEST: &str = "blake3:unreadable";

/// What a check of a unit's test program would be made on today.
#[derive(Clone)]
pub struct Now<'a, 'p> {
    /// The digest of the unit's C.
    pub unit_source: String,
    /// The digest of the test program in place; empty when there is none.
    pub driver: String,
    /// The C of the pieces it is linked with ([`deps::Stand::OriginalC`]);
    /// `None` when they cannot be worked out.
    pub dependencies: Option<Vec<Dependency>>,
    /// The later rules a check must have been made under to count
    /// ([`grants::CheckedUnder::of`]): its streams made in memory, what it
    /// did with signals looked at.
    pub under: grants::CheckedUnder,
    /// What the builds with the memory checker are given today
    /// ([`memory_checker::SETTING`]): a check counts only when it held what
    /// the test program prints with the checker on to what it prints
    /// without, under these ([`Now::held_to_the_checker`]).
    pub switches: Switches,
    /// `__FILE__` is the full path in today's builds
    /// ([`crate::file_names::SETTING`]): a check counts only when it was so
    /// in its own.
    pub full_paths: bool,
    /// The piece's Rust is in use ([`deps::accepted_crate`]). It was held to
    /// the C byte for byte in the plain build, so the check of its test
    /// program does not stop counting for want of that comparison, nor when
    /// the switches change (the maintainer's decision, 2026-12-22): what goes
    /// out of date is its verdict ([`status::MEMORY_CHECKER`]).
    pub rust_in_use: bool,
    /// The project it was read from: a check made with a file whole still
    /// counts once the harness cut that file into parts, as long as the file
    /// is the same today ([`deps::only_a_cut_since`]). `None`: no file is
    /// cut.
    pub project: Option<Project<'a, 'p>>,
    /// Its functions that are written in a header
    /// ([`Facts::written_in_headers`]).
    pub in_headers: Vec<(String, (u32, u32))>,
    /// How long a run is given ([`crate::config::TargetConfig::run_limit_secs`]):
    /// no part of which files these are, but of what runs that were cut off
    /// say of them ([`Finding::holds`]).
    pub limit_secs: u64,
}

/// The project a [`Now`] was read from.
#[derive(Clone, Copy)]
pub struct Project<'a, 'p> {
    /// The target.
    pub ctx: &'a TargetContext,
    /// Its facts.
    pub facts: &'a Facts,
    /// The look-ups of its plan.
    pub lookup: &'a deps::Lookup<'p>,
}

impl<'a, 'p> Now<'a, 'p> {
    /// Read from the project as it is. A file that is gone reads as
    /// [`UNREADABLE_DIGEST`].
    pub fn read(
        ctx: &'a TargetContext,
        facts: &'a Facts,
        lookup: &'a deps::Lookup<'p>,
        unit: &Unit,
    ) -> Result<Now<'a, 'p>, Error> {
        let (unit_source, driver) = match attempts::current_binding_in(ctx, lookup, facts, unit) {
            Ok(binding) => binding,
            Err(e) if e.is_not_found() => (UNREADABLE_DIGEST.into(), UNREADABLE_DIGEST.into()),
            Err(e) => return Err(e),
        };
        Ok(Now {
            unit_source,
            driver,
            dependencies: deps::now_or_none_in(ctx, facts, lookup, unit, deps::Stand::OriginalC),
            under: grants::CheckedUnder::of(facts, unit),
            switches: Switches::of(&ctx.config).map_err(Error::InvalidPlan)?,
            full_paths: crate::file_names::full_paths(&ctx.config).map_err(Error::InvalidPlan)?,
            rust_in_use: deps::accepted_crate(&Ledger::of(ctx), unit).is_some(),
            project: Some(Project { ctx, facts, lookup }),
            in_headers: facts.written_in_headers(&unit.files, &unit.symbols),
            limit_secs: ctx.config.run_limit_secs(),
        })
    }

    /// The pieces to hold `recorded` against: today's, or `recorded` itself
    /// when all that changed is that a file was cut since. Every question
    /// about a check's pieces is asked here.
    fn linked(&self, recorded: &[Dependency]) -> Option<Vec<Dependency>> {
        let now = self.dependencies.as_deref()?;
        let same = self.project.is_some_and(|p| {
            let stand = deps::Stand::OriginalC;
            deps::only_a_cut_since(p.ctx, p.facts, p.lookup, stand, now, recorded)
        });
        Some(if same { recorded } else { now }.to_vec())
    }

    /// The pieces that differ from `recorded`, as a line names them.
    fn changed(&self, recorded: &[Dependency]) -> Vec<String> {
        let now = self.dependencies.as_deref();
        match self.project {
            Some(p) => {
                let stand = deps::Stand::OriginalC;
                deps::changed_since(p.ctx, p.facts, p.lookup, stand, now, recorded)
            }
            None => status::changed(now, recorded),
        }
    }

    /// Whether `record` was made by today's rule for the memory checker and
    /// under today's switches.
    fn held_to_the_checker(&self, record: &DriverValidation) -> bool {
        self.switches.compared(&record.inputs.toolchain)
    }

    /// Whether `__FILE__` was in `record`'s builds what it is in today's.
    fn same_file_names(&self, record: &DriverValidation) -> bool {
        !crate::file_names::changed(&record.inputs.toolchain, self.full_paths)
    }

    /// Why `record`, green or not, does not describe this; `None` when it
    /// does ([`Now::describes`]). The one place that says so.
    pub fn otherwise(&self, record: &DriverValidation) -> Option<Otherwise> {
        // A measure more would be made by today's rules and look at no
        // stream and no signal either: the test program itself has to ask
        // for them.
        let anew = |why: &str| {
            Some(Otherwise {
                why: why.to_string(),
                asks_for_a_new_one: true,
                only_the_checker: false,
            })
        };
        if self.under.streams && !record.made_streams_in_memory() {
            return anew(status::MADE_BEFORE_STREAMS);
        }
        // The person allowed the piece to handle signals after the check was
        // made.
        if self.under.signals && !record.looked_at_signals() {
            return anew(status::MADE_BEFORE_SIGNALS);
        }
        let why = if record.inputs.unit_source != self.unit_source {
            "it was checked on other C than the piece has now".to_string()
        } else if record.inputs.driver != self.driver {
            "its check is of another test program than the one in place".to_string()
        } else {
            match self.linked(&record.inputs.dependencies).as_deref() {
                Some(linked) if linked == record.inputs.dependencies.as_slice() => {
                    if !self.rust_in_use && !self.same_file_names(record) {
                        return Some(Otherwise {
                            why: format!(
                                "it was checked with __FILE__ given to the C another way than {} \
                                 gives it now",
                                crate::file_names::SETTING
                            ),
                            asks_for_a_new_one: false,
                            only_the_checker: false,
                        });
                    }
                    if self.rust_in_use || self.held_to_the_checker(record) {
                        return None;
                    }
                    return Some(Otherwise {
                        why: not_held_to_the_checker(record),
                        asks_for_a_new_one: false,
                        only_the_checker: true,
                    });
                }
                Some(_) => linked_changed(&self.changed(&record.inputs.dependencies)),
                None => "the pieces it is linked with cannot be worked out from the plan".into(),
            }
        };
        Some(Otherwise {
            why,
            asks_for_a_new_one: false,
            only_the_checker: false,
        })
    }

    /// Whether a check of `source` and `driver`, linked with `pieces`, was
    /// of these very files: the piece's C, its test program's text and the
    /// pieces that is linked with, in whatever order a plan lists them.
    fn same_files(&self, source: &str, driver: &str, pieces: &[Dependency]) -> bool {
        self.unit_source == source
            && self.driver == driver
            && (self.linked(pieces)).is_some_and(|now| same_pieces(&now, pieces))
    }

    /// Whether `record`, green or not, is of these very files.
    pub fn is_of_these_files(&self, record: &DriverValidation) -> bool {
        let i = &record.inputs;
        self.same_files(&i.unit_source, &i.driver, &i.dependencies)
    }

    /// What was found of these files in an earlier check: that finding, when
    /// it is of them.
    fn found(&self, finding: Finding) -> Option<Finding> {
        let same = self.same_files(&finding.unit_source, &finding.driver, &finding.dependencies)
            && finding.holds_under(&self.switches);
        same.then_some(finding)
    }

    /// What was noted of a measure of these files ([`Note`]), when it is of
    /// them.
    fn noted(&self, note: Note) -> Option<Note> {
        let same = self.same_files(&note.unit_source, &note.driver, &note.dependencies)
            && made_under(note.memory_checker.as_deref(), &self.switches);
        same.then_some(note)
    }

    /// `record` did not pass a check made with the memory checker, of these
    /// very files, whose builds were given something else than today's: that
    /// is no more a finding about today's than one about other C.
    fn failed_under_other_switches(&self, record: &DriverValidation) -> bool {
        (record.checks.iter()).any(|c| !c.passed && c.name == crate::verdict::SANITIZERS_CHECK)
            && self.is_of_these_files(record)
            && checked_under(&record.inputs.toolchain) != self.switches.compared_entry()
    }

    /// Whether `record` was made on exactly this, green or not
    /// ([`DriverValidation::is_fresh`]).
    pub fn describes(&self, record: &DriverValidation) -> bool {
        (self.rust_in_use || (self.held_to_the_checker(record) && self.same_file_names(record)))
            && record.is_fresh(
                &self.unit_source,
                &self.driver,
                self.linked(&record.inputs.dependencies).as_deref(),
                self.under,
            )
    }
}

/// Why a record of a test program's check does not describe today's inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Otherwise {
    /// In a few words, for after a colon.
    pub why: String,
    /// Only a new test program helps; else a measure of the one in place.
    pub asks_for_a_new_one: bool,
    /// All that is wrong with it is the memory checker: what the test
    /// program prints was never compared with it on, or under other switches
    /// than today's. Its C, test program and pieces are today's.
    pub only_the_checker: bool,
}

/// Why `record` was made without today's rule for the memory checker, or
/// under other switches than today's.
fn not_held_to_the_checker(record: &DriverValidation) -> String {
    if memory_checker::was_compared(&record.inputs.toolchain) {
        format!(
            "it was checked with other switches for the memory checker than {} gives now",
            memory_checker::SETTING
        )
    } else {
        "what it prints was never held to what it prints with the memory checker on, which an \
         earlier harness did not do"
            .to_string()
    }
}

/// What the recorded check of a unit's test program says today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// The state of the test program.
    pub state: TestProgramState,
    /// Why its check does not count, and what to do: there exactly when
    /// `state` is [`TestProgramState::OutOfDate`].
    pub out_of_date: Option<Leaning>,
    /// Its check counts, and how strong it is could not be measured, or not
    /// for all of the piece's code: a fault of the harness that another
    /// measure would only meet again, so none is asked for.
    pub unmeasured: Option<Unmeasured>,
    /// Its check counts, and its newest measure ended as a note, since some
    /// runs did not end in time ([`crate::did_not_end`]): that, and the
    /// command that measures again. It holds nothing up. One whose check
    /// does not count says it in [`Self::out_of_date`].
    pub not_ended: Option<String>,
}

impl Check {
    /// Why no Rust may be made, accepted, replaced or steered by this test
    /// program, with what to do: its check does not count, or it is a note
    /// that nobody could measure it ([`Unmeasured::is_a_note`]), which lets
    /// the Rust in use be checked and run, and nothing more. `None` when
    /// there is no such reason (nor when there is no test program,
    /// [`Self::state`]).
    pub fn judges_no_new_rust(&self) -> Option<String> {
        judges_no_new_rust(self.out_of_date.as_ref(), self.unmeasured.as_ref())
    }
}

/// [`Check::judges_no_new_rust`], of a check's two answers.
pub(crate) fn judges_no_new_rust(
    out_of_date: Option<&Leaning>,
    unmeasured: Option<&Unmeasured>,
) -> Option<String> {
    let note = unmeasured.filter(|u| u.is_a_note());
    (out_of_date.map(Leaning::words)).or_else(|| note.map(Unmeasured::words))
}

/// What the measure of a test program whose check counts says nothing of.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Unmeasured {
    /// Why, in a sentence.
    pub why: String,
    /// The command that tries again, for once the harness can.
    pub way_out: String,
    /// The rest of the piece's code was measured: only what a header it
    /// left out holds was not
    /// ([`crate::driver::MutationStats::headers_left_out`]). Else nothing
    /// was ([`crate::driver::MutationStats::could_not_be_measured`]).
    pub in_part: bool,
}

impl Unmeasured {
    /// Of `record`'s, a check of `unit`'s test program that counts.
    fn of(record: &DriverValidation, unit: &str, tool: Option<&str>) -> Option<Unmeasured> {
        let stats = record.mutation.as_ref()?;
        let (why, in_part) = match &stats.could_not_be_measured {
            Some(why) => (why.clone(), false),
            None if stats.headers_left_out.is_empty() => return None,
            None => (crate::driver::left_out_words(&stats.headers_left_out), true),
        };
        let again = format!("gen-driver {unit} --measure-again");
        Some(Unmeasured {
            why,
            way_out: format!(
                "`{}` tries again",
                crate::runtime_view::command_line(&again, tool)
            ),
            in_part,
        })
    }

    /// Why and what to do, in one sentence.
    pub fn words(&self) -> String {
        format!("{}; {}", self.why, self.way_out)
    }

    /// Nothing was measured: the record is a note, never a pass. `run`,
    /// `build`, `export` and `verify` go on and say so; no other Rust is
    /// made or accepted on it, and any real measure rules over it.
    pub fn is_a_note(&self) -> bool {
        !self.in_part
    }
}

/// The test program of `unit` as `now` finds it, by its recorded check
/// `record` (`None` when there is none, or it cannot be read). `tool` is the
/// mapped tool open, spelled into the commands.
pub fn check(
    ledger: &Ledger,
    unit: &Unit,
    now: &Now<'_, '_>,
    record: Option<&DriverValidation>,
    tool: Option<&str>,
) -> Check {
    let of = |state| Check {
        state,
        out_of_date: None,
        unmeasured: None,
        not_ended: None,
    };
    let complete = unit.oracle_kind() == Some("c-abi-differential")
        && unit.oracle_param_str("driver").is_some()
        && unit.oracle_param_str("rust_crate").is_some();
    if !complete || now.driver.is_empty() || now.driver == UNREADABLE_DIGEST {
        return of(TestProgramState::None);
    }
    if !the_harness_wrote_it(ledger, &unit.id) {
        return of(TestProgramState::Ready);
    }
    let noted = runs_did_not_end(ledger, &unit.id, now)
        .filter(|note| note.is_the_newest(ledger, &unit.id))
        .map(|note| note.words());
    match why_not(ledger, unit, now, record, noted.as_deref(), tool) {
        None => Check {
            not_ended: noted.map(|noted| {
                let cmd = |flag: &str| {
                    let command = format!("gen-driver {} {flag}", unit.id);
                    crate::runtime_view::command_line(&command, tool)
                };
                let again = crate::ruled_out::way_out(&cmd, false);
                format!("{noted}; its earlier check still counts; {again}")
            }),
            unmeasured: record.and_then(|r| Unmeasured::of(r, &unit.id, tool)),
            ..of(TestProgramState::Ready)
        },
        why => Check {
            out_of_date: why,
            ..of(TestProgramState::OutOfDate)
        },
    }
}

/// [`check`] of the project as it is.
pub fn check_now(
    ctx: &TargetContext,
    ledger: &Ledger,
    facts: &Facts,
    lookup: &deps::Lookup<'_>,
    unit: &Unit,
) -> Result<Check, Error> {
    let now = Now::read(ctx, facts, lookup, unit)?;
    let record = DriverValidation::load(&ledger.driver_validation_path(&unit.id)).ok();
    Ok(check(
        ledger,
        unit,
        &now,
        record.as_ref(),
        ctx.tool.as_deref(),
    ))
}

/// Whether a measure that could not plant one bug may take the place of what
/// is recorded of `unit`'s test program ([`crate::driver::not_measurable`]).
/// Only for a piece that is in Rust and whose record does not count
/// (`check`, [`check_now`]), and never over a measure that did not pass, nor
/// over one that planted bugs: those say more than it does. A piece still C
/// stays C, as one whose test program is not made yet.
pub fn may_be_settled(ledger: &Ledger, unit: &Unit, check: &Check) -> bool {
    let says_nothing = |path: std::path::PathBuf| {
        DriverValidation::load(&path)
            .map_or(true, |v| v.green && v.mutation.is_none_or(|m| m.sites == 0))
    };
    crate::allowed::in_rust(unit)
        && check.out_of_date.is_some()
        && says_nothing(ledger.driver_validation_path(&unit.id))
        && says_nothing(ledger.driver_measure_path(&unit.id))
}

/// The harness wrote the test program of the piece `unit`: its record is
/// there, or its tries are. Else a person did.
pub fn the_harness_wrote_it(ledger: &Ledger, unit: &str) -> bool {
    ledger.driver_validation_path(unit).exists()
        || ledger.unit_dir(unit).join("driver-attempts").exists()
}

/// The piece `unit` has a test program the harness wrote, and the record of
/// its check is gone: why nothing can go by it, and what to do. Without a
/// record the file could be a person's own, so no command of the harness
/// takes it over. `None` when the record is there, and when a person wrote
/// the test program. Asked of a test program that is there.
pub fn record_gone(ledger: &Ledger, unit: &str, tool: Option<&str>) -> Option<Leaning> {
    let gone = the_harness_wrote_it(ledger, unit) && !ledger.driver_validation_path(unit).exists();
    gone.then(|| Leaning {
        why: "the record of its check is gone (driver-validation.json)".into(),
        way_out: format!(
            "put that file back (git), or take its driver.c away and run `{}`",
            crate::runtime_view::command_line(&format!("gen-driver {unit}"), tool)
        ),
        not_passed_since: false,
        of_other_inputs: true,
    })
}

/// What was once found of the test program `now` tells of, on the files it
/// tells of: that it does not print the same on every run. Asked of the two
/// records of its checks and of the list of every such finding
/// ([`crate::found_to_vary`]), here and nowhere else: a check of those files
/// that passes proves nothing against it, whatever was measured in between.
/// Only other files clear it, most often a new test program's, or, of runs
/// that were only cut off, a longer time limit. A list that cannot be read is an error that says how to put it right.
pub fn known_to_vary(
    ledger: &Ledger,
    unit: &str,
    now: &Now<'_, '_>,
) -> Result<Option<Finding>, Error> {
    let record = DriverValidation::load(&ledger.driver_validation_path(unit)).ok();
    known_with(ledger, unit, now, record.as_ref())
        .map_err(|e| crate::found_to_vary::unreadable(unit, &e))
}

/// [`known_to_vary`] of a reader that holds the `record` already.
fn known_with(
    ledger: &Ledger,
    unit: &str,
    now: &Now<'_, '_>,
    record: Option<&DriverValidation>,
) -> Result<Option<Finding>, Error> {
    let of = |v: &DriverValidation| {
        (Finding::of(v).filter(|f| f.holds(now.limit_secs))).and_then(|found| now.found(found))
    };
    if let Some(found) = record.and_then(of) {
        return Ok(Some(found));
    }
    let newest = DriverValidation::load(&ledger.driver_measure_path(unit)).ok();
    if let Some(found) = newest.as_ref().and_then(of) {
        return Ok(Some(found));
    }
    let listed = crate::found_to_vary::load(ledger, unit)?;
    // What a longer limit does not end comes first, and of that what is
    // certain; of equals, the first.
    Ok((listed.into_iter().filter(|f| f.holds(now.limit_secs)))
        .filter_map(|found| now.found(found))
        .min_by_key(|found| (found.ends_with_a_longer_limit(), !found.certain())))
}

/// The note of a measure of `unit`'s test program whose runs did not end in
/// time ([`crate::did_not_end`]), when it is of the files `now` tells of:
/// a second such measure of them is a result, unless runs are given longer
/// since ([`Note::counts_under`]).
pub fn runs_did_not_end(ledger: &Ledger, unit: &str, now: &Now<'_, '_>) -> Option<Note> {
    Note::load(ledger, unit).and_then(|note| now.noted(note))
}

/// Why the recorded check of a generated test program does not count, `None`
/// when it does. `noted`: what the newest measure ended as, when that is a
/// note ([`Note::words`]): then another measure comes first wherever one can
/// help, whatever an earlier one said.
fn why_not(
    ledger: &Ledger,
    unit: &Unit,
    now: &Now<'_, '_>,
    record: Option<&DriverValidation>,
    noted: Option<&str>,
    tool: Option<&str>,
) -> Option<Leaning> {
    let id = unit.id.as_str();
    let cmd =
        |flag: &str| crate::runtime_view::command_line(&format!("gen-driver {id} {flag}"), tool);
    let measured_first = |l: Leaning| match noted {
        Some(noted) => Leaning {
            why: format!("{}, and {noted}", l.why),
            way_out: crate::ruled_out::way_out(&cmd, false),
            not_passed_since: false,
            ..l
        },
        None => l,
    };
    let of_other_inputs = |why: String, way_out: String, not_passed_since: bool| {
        Some(Leaning {
            why,
            way_out,
            not_passed_since,
            of_other_inputs: true,
        })
    };
    let anew = || format!("`{}` asks for a new one", cmd("--promote"));
    // One that failed by other rules for the memory checker says nothing of
    // today's, whether the piece's Rust is in use or not.
    let of_today = |v: &DriverValidation| now.describes(v) && now.held_to_the_checker(v);
    if let (None, Some(gone)) = (record, record_gone(ledger, id, tool)) {
        return Some(gone);
    }
    // Before all that is asked of a record: what was found of these files
    // stands, whatever it says.
    match known_with(ledger, id, now, record) {
        Ok(None) => {}
        Ok(Some(found)) => {
            let longer = found.or_give_longer();
            return of_other_inputs(
                "it does not print the same on every run".into(),
                format!("{}{longer}", anew()),
                true,
            );
        }
        Err(e) => {
            return Some(Leaning {
                why: format!(
                    "whether it was once found not to print the same on every run cannot be \
                     read: {}",
                    crate::text::safe_line(&e.to_string())
                ),
                way_out: "put that file back as it was (git)".into(),
                not_passed_since: false,
                of_other_inputs: false,
            })
        }
    }
    let Some(record) = record else {
        let not_passed_since = crate::ruled_out::not_passed_since(ledger, id, &of_today);
        return of_other_inputs(
            "the record of its check cannot be read".into(),
            crate::ruled_out::way_out(&cmd, not_passed_since),
            not_passed_since,
        )
        .map(measured_first);
    };
    if !record.green {
        if let Some(l) = differs_with_the_checker(ledger, unit, now, record, &of_today, tool) {
            // Under the same switches a measure would say the same.
            return Some(match now.held_to_the_checker(record) {
                true => l,
                false => measured_first(l),
            });
        }
        // Runs that were cut off, as a harness before 2026-12-22 recorded
        // them: nothing certain, so it is measured again.
        if Finding::of(record).is_some_and(|f| !f.holds(now.limit_secs) && now.found(f).is_some()) {
            return of_other_inputs(
                "a run of its last check did not end in time or could not be started, which a \
                 busy machine does too"
                    .into(),
                crate::ruled_out::way_out(&cmd, false),
                false,
            )
            .map(measured_first);
        }
        let said =
            |what: fn(&str) -> bool| record.checks.iter().any(|c| !c.passed && what(&c.detail));
        let varies = said(crate::verdict::says_test_changes_from_run_to_run);
        let folder = said(crate::file_names::says_the_folder);
        // A check that did not pass says nothing of other files than its own:
        // of those in place now, the measure is made first, which asks no
        // model. One made with the memory checker says nothing of what other
        // switches build either; in any other they change nothing.
        let otherwise = now.otherwise(record);
        let anew_only = otherwise.as_ref().is_some_and(|o| o.asks_for_a_new_one);
        let since = match otherwise {
            Some(o) if o.asks_for_a_new_one => None,
            Some(o) if !o.only_the_checker => Some(o.why),
            _ => (now.failed_under_other_switches(record))
                .then(|| format!("{} was changed since", memory_checker::SETTING)),
        };
        if let Some(since) = since {
            let not_passed_since = crate::ruled_out::not_passed_since(ledger, id, &of_today);
            return of_other_inputs(
                format!(
                    "{}, and {since}",
                    match (varies, folder) {
                        (true, _) => "it did not print the same on every run",
                        (_, true) => "what it printed held the project's folder on this computer",
                        _ => "its last check did not pass",
                    }
                ),
                crate::ruled_out::way_out(&cmd, not_passed_since),
                not_passed_since,
            )
            .map(measured_first);
        }
        let failed = of_other_inputs(
            if varies {
                "it does not print the same on every run".into()
            } else if folder {
                "what it prints holds the project's folder on this computer".into()
            } else {
                "its last check did not pass".into()
            },
            anew(),
            true,
        );
        return match anew_only {
            true => failed,
            false => failed.map(measured_first),
        };
    }
    if let Some(otherwise) = now.otherwise(record) {
        if otherwise.asks_for_a_new_one {
            return of_other_inputs(otherwise.why, anew(), false);
        }
        let not_passed_since = crate::ruled_out::not_passed_since(ledger, id, &of_today);
        return Some(measured_first(Leaning {
            why: otherwise.why,
            way_out: crate::ruled_out::way_out(&cmd, not_passed_since),
            not_passed_since,
            // The test program is of today's C: it is measured, not made
            // again.
            of_other_inputs: !otherwise.only_the_checker,
        }));
    }
    // A note that nobody could measure it. A measure made since rules over
    // it: one that passed took its place, and one that did not says that the
    // note is no longer true. Settled while the piece was in Rust, it does
    // not count of a piece that is C again either, whose next Rust would be
    // accepted on it.
    if let Some(u) = Unmeasured::of(record, id, tool).filter(Unmeasured::is_a_note) {
        if crate::ruled_out::not_passed_since(ledger, id, &of_today) {
            return Some(measured_first(Leaning {
                why: "how strong it is could not be measured when its check was recorded, and \
                      it was measured since and did not pass"
                    .into(),
                way_out: crate::ruled_out::a_stronger_one(&cmd),
                not_passed_since: true,
                of_other_inputs: false,
            }));
        }
        if !crate::allowed::in_rust(unit) {
            return Some(measured_first(Leaning {
                why: u.why,
                way_out: u.way_out,
                not_passed_since: false,
                of_other_inputs: false,
            }));
        }
    }
    crate::ruled_out::leaning(ledger, unit, &now.in_headers, record, &of_today, tool)
        .map(measured_first)
}

/// Of a record that did not pass because the test program prints something
/// else with the memory checker on: made under other switches than today's,
/// it is measured again, with no model; made under today's, the switch the C
/// seems to offer comes before a repair that a model writes. `None` for
/// every other record, and for one of other C, test program or pieces than
/// today's.
fn differs_with_the_checker(
    ledger: &Ledger,
    unit: &Unit,
    now: &Now<'_, '_>,
    record: &DriverValidation,
    of_today: &dyn Fn(&DriverValidation) -> bool,
    tool: Option<&str>,
) -> Option<Leaning> {
    (record.checks.iter())
        .find(|c| !c.passed && crate::verdict::says_checked_differs(&c.detail))?;
    let id = unit.id.as_str();
    let cmd =
        |flag: &str| crate::runtime_view::command_line(&format!("gen-driver {id} {flag}"), tool);
    let otherwise = now.otherwise(record);
    if otherwise.as_ref().is_some_and(|o| !o.only_the_checker) {
        return None;
    }
    if !now.held_to_the_checker(record) {
        let not_passed_since = crate::ruled_out::not_passed_since(ledger, id, of_today);
        return Some(Leaning {
            why: format!(
                "it printed something else with the memory checker on, and {} was changed since",
                memory_checker::SETTING
            ),
            way_out: crate::ruled_out::way_out(&cmd, not_passed_since),
            not_passed_since,
            of_other_inputs: false,
        });
    }
    let repair = format!(
        "`{}` asks for a repair of it, told what differed",
        cmd("--promote")
    );
    let switch =
        (now.project).and_then(|p| memory_checker::switch_against_it(p.ctx, p.facts, unit));
    Some(Leaning {
        why: "it prints something else with the memory checker on".into(),
        // A measure would say the same before the switch is there: it is
        // named once it is.
        way_out: match &switch {
            Some(offered) => format!(
                "the C it reads {offered}, after which it is measured again first, with no \
                 model; or {repair}"
            ),
            None => repair,
        },
        // With a switch to decide about, no model is asked by itself.
        not_passed_since: switch.is_none(),
        of_other_inputs: switch.is_none(),
    })
}

/// The most pieces a line names.
const NAMED: usize = 5;

/// "the pieces it is linked with changed since it was checked: u-a, u-b".
fn linked_changed(ids: &[String]) -> String {
    let what = "the pieces it is linked with changed since it was checked";
    let named: Vec<&str> = ids.iter().take(NAMED).map(String::as_str).collect();
    match (named.is_empty(), ids.len().saturating_sub(NAMED)) {
        // The same pieces in another order.
        (true, _) => what.to_string(),
        (_, 0) => format!("{what}: {}", crate::text::safe_line(&named.join(", "))),
        (_, more) => format!(
            "{what}: {} and {more} more",
            crate::text::safe_line(&named.join(", "))
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{DriverValidationInputs, MutationStats};
    use crate::ruled_out::First;
    use crate::verdict::Check as OneCheck;

    fn dep(unit: &str, digest: &str) -> Dependency {
        Dependency {
            unit: unit.into(),
            kind: deps::DependencyKind::C,
            digest: digest.into(),
        }
    }

    /// Every way a recorded check can fail to count, in words, each with the
    /// command that clears it; and the check that counts.
    #[test]
    fn one_answer_says_why_a_test_programs_check_does_not_count() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-test-program-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"verified\"\nfiles = [\"a.c\"]\nsymbols = [\"a\"]\n\
             [oracle]\nkind = \"c-abi-differential\"\ndriver = \"d.c\"\nrust_crate = \"u_rs\"\n",
        )
        .expect("unit");
        std::fs::create_dir_all(ledger.unit_dir("u").join("driver-attempts")).expect("dir");
        let now = Now {
            unit_source: "blake3:c".into(),
            driver: "blake3:d".into(),
            dependencies: Some(vec![dep("u-a", "blake3:1"), dep("u-b", "blake3:2")]),
            under: grants::CheckedUnder::default(),
            switches: Switches::default(),
            full_paths: false,
            rust_in_use: false,
            project: None,
            in_headers: Vec::new(),
            limit_secs: 9,
        };
        let good = DriverValidation::new(
            "u",
            DriverValidationInputs {
                unit_source: now.unit_source.clone(),
                driver: now.driver.clone(),
                toolchain: vec![Switches::default().compared_entry()],
                dependencies: now.dependencies.clone().unwrap(),
            },
            crate::config::DriverPolicy {
                max_mutants: 24,
                min_kill_permille: 600,
            },
            vec![OneCheck {
                name: "mutation".into(),
                passed: true,
                detail: String::new(),
            }],
            Some(MutationStats {
                sites: 9,
                ..MutationStats::default()
            }),
        );
        let path = ledger.driver_validation_path("u");
        let why = |now: &Now<'_, '_>, record: Option<&DriverValidation>| {
            let c = check(&ledger, &unit, now, record, Some("t-cli"));
            assert_eq!(
                c.state == TestProgramState::OutOfDate,
                c.out_of_date.is_some()
            );
            c.out_of_date.map(|l| l.words())
        };
        // Made by the harness, and no record of its check.
        assert_eq!(
            why(&now, None).as_deref(),
            Some(
                "the record of its check is gone (driver-validation.json); put that file back \
                 (git), or take its driver.c away and run `harness gen-driver u --tool t-cli`"
            )
        );
        good.store(&path).expect("stored");
        assert!(good.green && why(&now, Some(&good)).is_none());
        // What the words name comes first, for a piece still C as for one in
        // Rust: the free measure, and a new test program only once that was
        // made and did not pass.
        let mut failed = good.clone();
        failed.green = false;
        let measure = ledger.driver_measure_path("u");
        let other = Now {
            dependencies: Some(vec![dep("u-a", "blake3:1"), dep("u-b", "blake3:other")]),
            ..now.clone()
        };
        for (now, record, what) in [
            (&now, None, "the record of its check cannot be read"),
            (
                &other,
                Some(&good),
                "the pieces it is linked with changed since it was checked: u-b",
            ),
        ] {
            let of = || {
                check(&ledger, &unit, now, record, None)
                    .out_of_date
                    .unwrap()
            };
            assert_eq!(
                of().words(),
                format!("{what}; measure it again: `harness gen-driver u --measure-again`")
            );
            assert_eq!(of().comes_first(false), First::Measure);
            assert_eq!(of().comes_first(true), First::Measure);
            failed.inputs.dependencies = now.dependencies.clone().unwrap();
            failed.store(&measure).expect("stored");
            assert!(of()
                .way_out
                .starts_with("measured again since, it did not pass"));
            assert_eq!(of().comes_first(false), First::NewTestProgram);
            assert_eq!(of().comes_first(true), First::Person);
            std::fs::remove_file(&measure).unwrap();
        }
        // A check that did not pass speaks of the files it was made on. Of
        // others the measure comes first; of the same ones what it found
        // stands, and only a new test program helps.
        let mut varied = good.clone();
        varied.green = false;
        varied.checks[0].passed = false;
        let mut weak = varied.clone();
        varied.checks[0].detail = format!("{}x", crate::verdict::TEST_VARIES_LEAD_IN);
        weak.checks[0].detail = "caught 3 of 24".into();
        let mut placed = weak.clone();
        placed.checks[0].detail = format!("{}, on x", crate::file_names::FOLDER_LEAD_IN);
        let config: crate::config::TargetConfig = toml::from_str(
            "schema_version = 1\n[target]\nname = \"x\"\nsource_dir = \"src\"\n\
             [oracle]\nmemory_checker_defines = [\"OFF\"]\n",
        )
        .expect("config");
        let checked_otherwise = Switches::of(&config).expect("a switch");
        for (record, today, before) in [
            (
                &varied,
                "it does not print the same on every run",
                "it did not print the same on every run",
            ),
            (
                &weak,
                "its last check did not pass",
                "its last check did not pass",
            ),
            (
                &placed,
                "what it prints holds the project's folder on this computer",
                "what it printed held the project's folder on this computer",
            ),
        ] {
            let of = |now: &Now<'_, '_>| {
                (check(&ledger, &unit, now, Some(record), None).out_of_date).expect("no pass")
            };
            let anew = format!("{today}; `harness gen-driver u --promote` asks for a new one");
            assert!(now.is_of_these_files(record));
            assert_eq!(of(&now).words(), anew);
            assert_eq!(of(&now).comes_first(false), First::NewTestProgram);
            for (other, what) in [
                (
                    Now {
                        unit_source: "blake3:mended".into(),
                        ..now.clone()
                    },
                    "it was checked on other C than the piece has now",
                ),
                (
                    Now {
                        driver: "blake3:mended".into(),
                        ..now.clone()
                    },
                    "its check is of another test program than the one in place",
                ),
                (
                    other.clone(),
                    "the pieces it is linked with changed since it was checked: u-b",
                ),
            ] {
                assert!(!other.is_of_these_files(record));
                assert_eq!(
                    of(&other).words(),
                    format!(
                        "{before}, and {what}; measure it again: `harness gen-driver u \
                         --measure-again`"
                    )
                );
                assert_eq!(of(&other).comes_first(false), First::Measure);
            }
            // Other switches for the memory checker change nothing in it.
            let switched = Now {
                switches: checked_otherwise.clone(),
                ..now.clone()
            };
            assert_eq!(of(&switched).words(), anew);
        }
        // The list of what was found to vary is asked too, whatever the record
        // says; each set of files stands in it once.
        crate::found_to_vary::add(&ledger, "u", &varied).expect("added");
        crate::found_to_vary::add(&ledger, "u", &varied).expect("there already");
        crate::found_to_vary::add(&ledger, "u", &weak).expect("nothing of the kind");
        let list = ledger.found_to_vary_path("u");
        let kept = std::fs::read_to_string(&list).expect("list");
        assert_eq!(kept.lines().count(), 1, "{kept}");
        let new_one = "it does not print the same on every run; `harness gen-driver u --promote \
                       --tool t-cli` asks for a new one";
        for record in [Some(&good), Some(&weak), None] {
            assert_eq!(why(&now, record).as_deref(), Some(new_one));
        }
        // The same pieces in another order are the same files for that, and
        // no more than that: a record that passed is still of other inputs.
        let reordered = Now {
            dependencies: Some(vec![dep("u-b", "blake3:2"), dep("u-a", "blake3:1")]),
            ..now.clone()
        };
        assert_eq!(why(&reordered, Some(&good)).as_deref(), Some(new_one));
        std::fs::rename(&list, root.join("aside")).expect("aside");
        assert_eq!(why(&reordered, Some(&varied)).as_deref(), Some(new_one));
        assert!(why(&reordered, Some(&good))
            .expect("strict")
            .starts_with("the pieces it is linked with changed since"));
        assert_eq!(why(&now, Some(&good)), None);
        // What an older harness's record had found is not lost with it.
        varied.store(&path).expect("stored");
        crate::found_to_vary::keep(&ledger, "u", &good, true, None).expect("kept");
        assert_eq!(why(&now, Some(&good)).as_deref(), Some(new_one));
        assert!(DriverValidation::load(&path).expect("record").green);
        // A list that cannot be read is said, and stops at the person.
        std::fs::write(&list, format!("{kept}not a line\n")).expect("broken");
        let broken = check(&ledger, &unit, &now, Some(&good), None);
        let broken = broken.out_of_date.expect("says so");
        assert!(broken.words().contains("line 2"), "{}", broken.words());
        assert_eq!(broken.comes_first(false), First::Person);
        std::fs::rename(&list, root.join("aside")).expect("aside");
        std::fs::remove_file(&measure).expect("no measure");

        // One made of runs that were cut off, by an earlier harness: no
        // finding, whether a record or the list holds it. It is measured
        // again, and only a second time holds.
        let mut cut_off = varied.clone();
        cut_off.checks[0].detail = format!(
            "{}1 of 9 runs differed from the others. The first difference: most runs exited 0, \
             one run timed out (timed out after 9s)",
            crate::verdict::TEST_VARIES_LEAD_IN
        );
        let finding = Finding::of(&cut_off).expect("it says that it varies");
        assert!(!finding.holds(now.limit_secs));
        let line = serde_json::to_string(&finding).expect("a line");
        std::fs::write(&list, format!("{line}\n")).expect("an earlier list");
        assert_eq!(why(&now, Some(&good)), None);
        cut_off.store(&path).expect("stored");
        cut_off.store(&measure).expect("stored");
        let red = check(&ledger, &unit, &now, Some(&cut_off), None);
        let red = red.out_of_date.expect("it did not pass");
        assert!(
            red.why.contains("did not end in time or could not"),
            "{}",
            red.why
        );
        assert_eq!(red.comes_first(false), First::Measure);
        crate::found_to_vary::keep(&ledger, "u", &good, true, None).expect("kept");
        assert_eq!(why(&now, Some(&good)), None);
        let lines = || {
            std::fs::read_to_string(&list)
                .expect("list")
                .lines()
                .count()
        };
        assert_eq!(lines(), 1, "nothing carried over, nothing taken away");
        crate::found_to_vary::keep(&ledger, "u", &cut_off, true, Some(9)).expect("kept");
        // The way out names the time limit too, and with a longer one nothing
        // holds: it is measured again.
        let said = why(&now, Some(&cut_off)).expect("known");
        assert!(
            said.starts_with(new_one) && said.contains("raise `timeout_secs`"),
            "{said}"
        );
        let longer = Now {
            limit_secs: 10,
            ..now.clone()
        };
        assert!(known_to_vary(&ledger, "u", &now).expect("read").is_some());
        assert!(known_to_vary(&ledger, "u", &longer)
            .expect("read")
            .is_none());
        assert_eq!(why(&longer, Some(&good)), None);
        // One an earlier harness wrote says no limit: a longer one does not
        // end it, so nobody is told to raise it, whatever stands beside it.
        let listed = std::fs::read_to_string(&list).expect("list");
        let limited = listed.lines().last().expect("a line");
        let without = limited.replace(",\"limit_secs\":9", "");
        assert_ne!(without, limited);
        for lines in [format!("{without}\n"), format!("{limited}\n{without}\n")] {
            std::fs::write(&list, lines).expect("an earlier list");
            for now in [&now, &longer] {
                let said = why(now, Some(&good)).expect("still held");
                assert!(
                    said.starts_with(new_one) && !said.contains("timeout_secs"),
                    "{said}"
                );
            }
        }
        std::fs::write(&list, listed).expect("put back");
        let red = check(&ledger, &unit, &longer, Some(&cut_off), None);
        let red = red.out_of_date.expect("it did not pass");
        assert_eq!(red.comes_first(false), First::Measure);
        assert_eq!(lines(), 2);
        std::fs::rename(&list, root.join("aside")).expect("aside");
        std::fs::remove_file(&measure).expect("no measure");

        // Checks made with the memory checker speak of its switches too: one
        // that did not pass is made again under others, with no model, and so
        // is one that varied there. What varied without it is untouched.
        for (name, detail) in [
            ("sanitizers", "sanitizer reported errors: x".to_string()),
            ("sanitizers", varied.checks[0].detail.clone()),
        ] {
            let mut failed = varied.clone();
            failed.checks[0].name = name.into();
            failed.checks[0].detail = detail;
            let of = |now: &Now<'_, '_>| {
                (check(&ledger, &unit, now, Some(&failed), None).out_of_date).expect("red")
            };
            assert_eq!(of(&now).comes_first(false), First::NewTestProgram);
            let switched = Now {
                switches: checked_otherwise.clone(),
                ..now.clone()
            };
            let said = of(&switched);
            assert!(
                said.words().ends_with(
                    ", and memory_checker_defines was changed since; measure it again: `harness \
                     gen-driver u --measure-again`"
                ),
                "{}",
                said.words()
            );
            assert_eq!(said.comes_first(false), First::Measure);
        }
        // A measure whose runs did not end in time is a note: a record that
        // counts goes on counting, one that does not is measured again
        // first, whatever an earlier measure said, and once another measure
        // is there nobody is told of the note, which still stands for a
        // second time.
        let seen = crate::did_not_end::DidNotEnd {
            check: "determinism".into(),
            of: 3,
            not_ended: 1,
            secs: 1,
            not_started: 0,
            compiler: false,
        };
        let noted = |now: &Now<'_, '_>| runs_did_not_end(&ledger, "u", now).is_some();
        assert!(!noted(&now));
        Note::keep(&ledger, "u", &good.inputs, &seen, 9).expect("kept");
        assert!(noted(&now) && noted(&reordered));
        let c = check(&ledger, &unit, &now, Some(&good), None);
        assert!(c.out_of_date.is_none() && c.state == TestProgramState::Ready);
        let said = c.not_ended.expect("said");
        assert!(
            said.starts_with("in its last measure (")
                && said.contains("1 of 3 runs did not end within 1 second, which a busy machine")
                && said.ends_with(
                    "its earlier check still counts; measure it again: `harness gen-driver u \
                     --measure-again`"
                ),
            "{said}"
        );
        let first = |now: &Now<'_, '_>, record: &DriverValidation| {
            let c = check(&ledger, &unit, now, Some(record), None);
            assert!(c.not_ended.is_none());
            c.out_of_date.expect("does not count")
        };
        let mut failed = good.clone();
        failed.green = false;
        failed.checks = vec![OneCheck {
            name: "determinism".into(),
            passed: false,
            detail: "run 1 failed: timed out after 1s".into(),
        }];
        let l = first(&now, &failed);
        assert_eq!(l.comes_first(false), First::Measure);
        assert!(
            l.why
                .starts_with("its last check did not pass, and in its last measure ("),
            "{}",
            l.why
        );
        // What was found to vary is not measured again for a note.
        assert_eq!(
            first(&now, &varied).comes_first(false),
            First::NewTestProgram
        );
        failed.store(&measure).expect("a second time");
        assert_eq!(
            first(&now, &failed).comes_first(false),
            First::NewTestProgram
        );
        assert!(noted(&now), "a third time is one too");
        std::fs::remove_file(&measure).expect("no measure");
        // Of runs with the memory checker on: of its switches too.
        let checked = crate::did_not_end::DidNotEnd {
            check: "sanitizers".into(),
            ..seen
        };
        Note::keep(&ledger, "u", &good.inputs, &checked, 9).expect("kept");
        let switched = Now {
            switches: checked_otherwise.clone(),
            ..now.clone()
        };
        assert!(noted(&now) && !noted(&switched));
        // A measure that passes takes it away.
        crate::found_to_vary::keep(&ledger, "u", &good, true, None).expect("kept");
        assert!(!noted(&now) && Note::load(&ledger, "u").is_none());
        std::fs::remove_file(&measure).expect("no measure");
        // No test program in place: nothing to say of its check.
        let none = Now {
            driver: String::new(),
            ..now.clone()
        };
        assert_eq!(
            check(&ledger, &unit, &none, Some(&good), None).state,
            TestProgramState::None
        );
        let again = "measure it again: `harness gen-driver u --measure-again --tool t-cli`";
        let with = |f: &dyn Fn(&mut Now<'_, '_>)| {
            let mut other = now.clone();
            f(&mut other);
            why(&other, Some(&good)).expect("out of date")
        };
        for (said, what) in [
            (
                with(&|n| n.unit_source = "blake3:other".into()),
                "it was checked on other C than the piece has now",
            ),
            (
                with(&|n| n.driver = "blake3:other".into()),
                "its check is of another test program than the one in place",
            ),
            (
                // Cut apart since: one piece where there were two.
                with(&|n| n.dependencies = Some(vec![dep("u-a", "blake3:1"), dep("u-c", "")])),
                "the pieces it is linked with changed since it was checked: u-c, u-b",
            ),
            (
                with(&|n| n.dependencies = None),
                "the pieces it is linked with cannot be worked out from the plan",
            ),
        ] {
            assert_eq!(said, format!("{what}; {again}"));
        }
        assert_eq!(
            with(&|n| n.under.streams = true),
            "made before test programs could make streams; `harness gen-driver u --promote \
             --tool t-cli` asks for a new one"
        );
        // Allowed to handle signals after the check was made: the digests are
        // all the same, and it does not count.
        let allowed = |n: &mut Now<'_, '_>| n.under.signals = true;
        assert_eq!(
            with(&allowed),
            "made before signals were compared; `harness gen-driver u --promote --tool t-cli` \
             asks for a new one"
        );
        let mut after = now.clone();
        allowed(&mut after);
        assert!(
            !after.describes(&good),
            "and it is not of the piece as it is"
        );
        let mut looked = good.clone();
        (looked.inputs.toolchain).push(crate::driver::SIGNALS_TOOLCHAIN_ENTRY.into());
        assert_eq!(why(&after, Some(&looked)), None);
        // Who asks of a record alone hears the same reason, and that a
        // measure more would not help.
        let streams = Now {
            under: grants::CheckedUnder {
                streams: true,
                ..grants::CheckedUnder::default()
            },
            unit_source: "blake3:other".into(),
            ..now.clone()
        };
        let said = streams.otherwise(&good).expect("does not describe it");
        assert_eq!(said.why, "made before test programs could make streams");
        assert!(said.asks_for_a_new_one);
        assert_eq!(now.otherwise(&good), None);
        // The other way counts: a yes taken back asks nothing of the check.
        assert_eq!(why(&now, Some(&looked)), None);
        // Its strength could not be measured, by the harness's fault: that
        // is said, and no other measure is asked for.
        let mut fault = good.clone();
        let (stats, _) = crate::driver::not_measurable("the harness could not read a.c");
        fault.mutation = Some(stats);
        let c = check(&ledger, &unit, &now, Some(&fault), None);
        assert_eq!(c.state, TestProgramState::Ready);
        let words = |c: &Check| c.unmeasured.as_ref().map(Unmeasured::words);
        let again = "`harness gen-driver u --measure-again` tries again";
        assert_eq!(
            words(&c),
            Some(format!("the harness could not read a.c; {again}"))
        );
        // Of a piece that is C again it does not count: nobody measured the
        // test program its next Rust would be accepted by.
        let mut still_c = unit.clone();
        still_c.status = crate::UnitStatus::Pending;
        let c = check(&ledger, &still_c, &now, Some(&fault), None);
        assert_eq!(
            c.out_of_date.map(|l| l.words()),
            Some(format!("the harness could not read a.c; {again}"))
        );
        // In Rust, it is a note: said, and no other Rust is accepted on it.
        let c = check(&ledger, &unit, &now, Some(&fault), None);
        assert_eq!(
            c.judges_no_new_rust(),
            Some(format!("the harness could not read a.c; {again}"))
        );
        // Measured since on today's inputs, and it did not pass: that rules.
        let mut failed = good.clone();
        failed.green = false;
        (failed.store(&ledger.driver_measure_path("u"))).expect("stored");
        for unit in [&unit, &still_c] {
            let c = check(&ledger, unit, &now, Some(&fault), None);
            assert_eq!(c.unmeasured, None);
            let l = c.out_of_date.expect("does not count");
            assert!(l.not_passed_since && !l.measuring_clears());
            assert_eq!(
                l.words(),
                "how strong it is could not be measured when its check was recorded, and it was \
                 measured since and did not pass; `harness gen-driver u --missed` shows what it misses, \
                 and `harness gen-driver u --promote` asks for a stronger test program"
            );
        }
        // A measure of other C says nothing of today's.
        failed.inputs.unit_source = "blake3:other".into();
        (failed.store(&ledger.driver_measure_path("u"))).expect("stored");
        let c = check(&ledger, &unit, &now, Some(&fault), None);
        assert!(c.out_of_date.is_none() && c.unmeasured.is_some());
        // Only a header was left out: said too, of a check that counts.
        let mut part = good.clone();
        part.mutation.as_mut().unwrap().headers_left_out = vec![crate::driver::HeaderLeftOut {
            file: "a.h".into(),
            why: "why".into(),
        }];
        for unit in [&unit, &still_c] {
            let c = check(&ledger, unit, &now, Some(&part), None);
            assert_eq!(c.state, TestProgramState::Ready);
            assert!(c.unmeasured.as_ref().unwrap().in_part);
            assert_eq!(c.judges_no_new_rust(), None);
            assert_eq!(
                words(&c),
                Some(format!(
                    "no bug was planted in its code in a.h (why), so nothing is known of how \
                     well that code is tested; {again}"
                ))
            );
        }
        // What may take the place of a record: only of a piece in Rust, whose
        // record does not count, planted nothing and was not red.
        let settled = |unit: &Unit, record: &DriverValidation, measure: &DriverValidation| {
            record.store(&path).expect("stored");
            (measure.store(&ledger.driver_measure_path("u"))).expect("stored");
            may_be_settled(
                &ledger,
                unit,
                &check(&ledger, unit, &now, Some(record), None),
            )
        };
        let mut old = fault.clone();
        old.inputs.unit_source = "blake3:other".into();
        let mut red = old.clone();
        red.green = false;
        let mut real = old.clone();
        real.mutation = good.mutation.clone();
        assert!(settled(&unit, &old, &old));
        assert!(!settled(&still_c, &old, &old));
        assert!(!settled(&unit, &fault, &fault), "it counts already");
        for kept in [&red, &real] {
            assert!(!settled(&unit, kept, &old) && !settled(&unit, &old, kept));
        }
        // Measured on today's inputs and red: a measure more helps nothing.
        let mut red = good.clone();
        red.green = false;
        red.inputs.dependencies = Vec::new();
        red.store(&ledger.driver_measure_path("u")).expect("stored");
        assert!(with(&|n| n.dependencies = Some(Vec::new()))
            .contains("measured again since, it did not pass"));
        let alone = Now {
            dependencies: Some(Vec::new()),
            ..now.clone()
        };
        assert_eq!(
            why(&alone, Some(&red)).as_deref(),
            Some(
                "its last check did not pass; `harness gen-driver u --promote --tool t-cli` asks \
                 for a new one"
            )
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// What a test program prints was never compared with the memory checker
    /// on, or under other switches: its check does not count, the free
    /// measure clears it, and only a measure made by today's rule says that
    /// it would not. A piece whose Rust is in use keeps its check.
    #[test]
    fn a_check_counts_only_as_held_to_the_memory_checker_of_today() {
        let root = std::env::temp_dir().join(format!(
            "ruharness-test-program-checker-{}-{}",
            std::process::id(),
            crate::hash::random_hex(4)
        ));
        let ledger = Ledger::new(&root);
        let unit: Unit = toml::from_str(
            "id = \"u\"\nstatus = \"pending\"\nfiles = [\"a.c\"]\nsymbols = [\"a\"]\n\
             [oracle]\nkind = \"c-abi-differential\"\ndriver = \"d.c\"\nrust_crate = \"u_rs\"\n",
        )
        .expect("unit");
        std::fs::create_dir_all(ledger.unit_dir("u").join("driver-attempts")).expect("dir");
        let config = "schema_version = 1\n[target]\nname = \"t\"\nsource_dir = \"src\"\n\
                      [oracle]\nmemory_checker_defines = [\"NO_MARKS\"]\n";
        let set = Switches::of(&toml::from_str(config).unwrap()).unwrap();
        let none = Switches::default();
        let now = Now {
            unit_source: "blake3:c".into(),
            driver: "blake3:d".into(),
            dependencies: Some(Vec::new()),
            under: grants::CheckedUnder::default(),
            full_paths: false,
            switches: none.clone(),
            rust_in_use: false,
            project: None,
            in_headers: Vec::new(),
            limit_secs: 10,
        };
        let of = |toolchain: Vec<String>| {
            DriverValidation::new(
                "u",
                DriverValidationInputs {
                    unit_source: now.unit_source.clone(),
                    driver: now.driver.clone(),
                    toolchain,
                    dependencies: Vec::new(),
                },
                crate::config::DriverPolicy {
                    max_mutants: 24,
                    min_kill_permille: 600,
                },
                vec![OneCheck {
                    name: "sanitizers".into(),
                    passed: true,
                    detail: String::new(),
                }],
                None,
            )
        };
        let old = of(Vec::new());
        let today = of(vec![none.compared_entry()]);
        today.store(&ledger.driver_validation_path("u")).unwrap();
        let why = |now: &Now<'_, '_>, record: &DriverValidation| {
            check(&ledger, &unit, now, Some(record), None).out_of_date
        };
        assert_eq!(why(&now, &today), None);
        let with_set = Now {
            switches: set.clone(),
            ..now.clone()
        };
        let l = why(&with_set, &today).expect("other switches");
        assert_eq!(
            l.words(),
            "it was checked with other switches for the memory checker than \
             memory_checker_defines gives now; measure it again: `harness gen-driver u \
             --measure-again`"
        );
        assert!(l.measuring_clears() && !l.of_other_inputs && !l.not_passed_since);
        assert!(!with_set.describes(&today));
        // A red measure of before the rule, or under other switches, says
        // nothing of today; one made by today's rule does.
        let mut red = old.clone();
        red.green = false;
        for (toolchain, not_passed_since) in [
            (Vec::new(), false),
            (vec![set.compared_entry()], false),
            (vec![none.compared_entry()], true),
        ] {
            red.inputs.toolchain = toolchain;
            red.store(&ledger.driver_measure_path("u")).unwrap();
            let l = why(&now, &old).expect("never compared");
            assert!(l.why.starts_with("what it prints was never held to"));
            assert!(!l.of_other_inputs, "{l:?}");
            assert_eq!(l.not_passed_since, not_passed_since, "{l:?}");
            assert_eq!(l.measuring_clears(), !not_passed_since);
        }
        std::fs::remove_file(ledger.driver_measure_path("u")).unwrap();
        // One that printed something else with the checker on: by today's
        // switches only a repair helps (no switch is offered here), and
        // under others it is measured again, with no model.
        let mut differs = today.clone();
        differs.green = false;
        differs.checks[0].passed = false;
        differs.checks[0].detail = format!("{}x", crate::verdict::CHECKED_DIFFERS_LEAD_IN);
        let l = why(&now, &differs).expect("it did not pass");
        assert_eq!(
            l.words(),
            "it prints something else with the memory checker on; `harness gen-driver u \
             --promote` asks for a repair of it, told what differed"
        );
        assert_eq!(l.comes_first(false), First::NewTestProgram);
        assert_eq!(l.comes_first(true), First::Person);
        let l = why(&with_set, &differs).expect("it did not pass");
        assert_eq!(
            l.words(),
            "it printed something else with the memory checker on, and memory_checker_defines \
             was changed since; measure it again: `harness gen-driver u --measure-again`"
        );
        assert_eq!(l.comes_first(false), First::Measure);
        // A failure of a check made without the memory checker does not depend
        // on its switches.
        differs.checks[0].name = "mutation".into();
        differs.checks[0].detail = "missed bugs".into();
        let l = why(&with_set, &differs).expect("it did not pass");
        assert!(l.why == "its last check did not pass" && l.of_other_inputs);
        // Its Rust is in use: its verdict is what goes out of date.
        for switches in [none, set] {
            let used = Now {
                switches,
                rust_in_use: true,
                ..now.clone()
            };
            assert_eq!(why(&used, &old), None);
            assert!(used.describes(&old) && used.otherwise(&old).is_none());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
